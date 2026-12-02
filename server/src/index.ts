import { verify } from "./google";
import { encode } from "./jwt";
import { home, privacy } from "./pages";
import { issue } from "./pass";

export interface Env {
	DB: D1Database;
	GOOGLE_CLIENT_IDS: string;
	PASS_KEY: string;
}

const NAME_LIMIT = 64;

export default {
	async fetch(request: Request, env: Env): Promise<Response> {
		const now = Math.floor(Date.now() / 1000);
		const path = new URL(request.url).pathname;
		switch (`${request.method} ${path}`) {
			case "POST /v1/session":
				return signIn(request, env, now);
			case "POST /v1/pass":
				return renew(request, env, now);
			case "DELETE /v1/session":
				return signOut(request, env);
			case "GET /":
				return html(home);
			case "GET /privacy":
				return html(privacy);
			default:
				return reply(404, "not_found", "Nothing here.");
		}
	},
} satisfies ExportedHandler<Env>;

async function signIn(request: Request, env: Env, now: number): Promise<Response> {
	const body = await read(request);
	if (typeof body.id_token !== "string") {
		return reply(400, "bad_request", "Send the Google ID token as id_token.");
	}
	const email = await verify(body.id_token, audiences(env), now);
	if (!email) {
		return reply(401, "bad_token", "Google sign-in didn't go through. Try again.");
	}
	const invited = await env.DB.prepare("select email from invites where email = ?").bind(email).first();
	if (!invited) {
		return reply(403, "not_invited", `Marbles is invite-only for now. ${email} isn't on the list yet.`, { email });
	}
	const id = crypto.randomUUID();
	const token = encode(crypto.getRandomValues(new Uint8Array(32)));
	let name = "";
	if (typeof body.device === "string") {
		name = body.device.slice(0, NAME_LIMIT);
	}
	await env.DB.prepare("insert into devices (id, email, token_hash, name, created_at, seen_at) values (?, ?, ?, ?, ?, ?)")
		.bind(id, email, await hash(token), name, now, now)
		.run();
	const pass = await issue(email, id, env.PASS_KEY, now);
	return Response.json({ email, device_token: token, pass: pass.token, expires_at: pass.expires });
}

async function renew(request: Request, env: Env, now: number): Promise<Response> {
	const token = bearer(request);
	if (!token) {
		return removed();
	}
	const device = await env.DB.prepare(
		"select devices.id as id, devices.email as email from devices join invites on invites.email = devices.email where devices.token_hash = ?",
	)
		.bind(await hash(token))
		.first<{ id: string; email: string }>();
	if (!device) {
		return removed();
	}
	await env.DB.prepare("update devices set seen_at = ? where id = ?").bind(now, device.id).run();
	const pass = await issue(device.email, device.id, env.PASS_KEY, now);
	return Response.json({ email: device.email, pass: pass.token, expires_at: pass.expires });
}

async function signOut(request: Request, env: Env): Promise<Response> {
	const token = bearer(request);
	if (!token) {
		return new Response(null, { status: 204 });
	}
	await env.DB.prepare("delete from devices where token_hash = ?").bind(await hash(token)).run();
	return new Response(null, { status: 204 });
}

function html(body: string): Response {
	return new Response(body, { headers: { "content-type": "text/html; charset=utf-8" } });
}

function removed(): Response {
	return reply(401, "removed", "This PC is no longer signed in to Marbles. Sign in again.");
}

function reply(status: number, error: string, message: string, extra: Record<string, unknown> = {}): Response {
	return Response.json({ error, message, ...extra }, { status });
}

async function read(request: Request): Promise<Record<string, unknown>> {
	try {
		const body = await request.json();
		if (typeof body !== "object") {
			return {};
		}
		if (body === null) {
			return {};
		}
		return body as Record<string, unknown>;
	} catch {
		return {};
	}
}

function bearer(request: Request): string | null {
	const header = request.headers.get("authorization") ?? "";
	const match = /^Bearer (\S+)$/.exec(header);
	if (!match) {
		return null;
	}
	return match[1];
}

function audiences(env: Env): string[] {
	return env.GOOGLE_CLIENT_IDS.split(",")
		.map((id) => id.trim())
		.filter((id) => id.length > 0);
}

async function hash(token: string): Promise<string> {
	const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(token));
	return encode(new Uint8Array(digest));
}
