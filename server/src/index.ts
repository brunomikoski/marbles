import { accountPage, changePassword, day, forgot, forgotPage, setMail, signInToAccount, signInWithGoogle, signOutOfAccount, signOutPc } from "./account";
import { verify } from "./google";
import { guide, icon, installScript } from "./guide";
import og from "../../showcase/og.png";
import { home, join } from "./home";
import { encode, sha256 } from "./jwt";
import { privacy } from "./pages";
import { issue } from "./pass";
import { passwordPage, redeem, setPassword, signInPage, signInWithPassword } from "./password";
import { announce, OFF, SETUP_URL, stop, stopPage } from "./release";
import { Device, file } from "./reports";
import { html, reply } from "./respond";

export interface Env {
	DB: D1Database;
	GOOGLE_CLIENT_IDS: string;
	GOOGLE_WEB_CLIENT_ID?: string;
	PASS_KEY: string;
	RELEASE_KEY?: string;
	RESEND_API_KEY?: string;
}

interface Access {
	access_until: number | null;
}

const NAME_LIMIT = 64;
const PASSWORD = /^\/password\/([A-Za-z0-9_-]{43})$/;
const MARK = Uint8Array.from(atob(icon.slice(icon.indexOf(",") + 1)), (char) => char.charCodeAt(0));

export default {
	async fetch(request: Request, env: Env): Promise<Response> {
		const now = Math.floor(Date.now() / 1000);
		const url = new URL(request.url);
		const path = url.pathname;
		const password = PASSWORD.exec(path);
		if (password && request.method === "GET") {
			return passwordPage(password[1], env.DB, now);
		}
		if (password && request.method === "POST") {
			return setPassword(password[1], request, env.DB, now);
		}
		const off = OFF.exec(path);
		if (off && request.method === "GET") {
			return stopPage(off[1], env.DB);
		}
		if (off && request.method === "POST") {
			return stop(off[1], env.DB);
		}
		switch (`${request.method} ${path}`) {
			case "POST /v1/session":
				return signIn(request, env, now);
			case "POST /v1/pass":
				return renew(request, env, now);
			case "DELETE /v1/session":
				return signOut(request, env);
			case "POST /v1/report":
				return report(request, env, now);
			case "POST /v1/release":
				return release(request, env, now, url.origin);
			case "GET /signin":
				return signInPage(url);
			case "POST /signin":
				return signInWithPassword(request, env.DB, now);
			case "GET /account":
				return accountPage(request, env.DB, env.GOOGLE_WEB_CLIENT_ID ?? "", now);
			case "POST /account":
				return signInToAccount(request, env.DB, env.GOOGLE_WEB_CLIENT_ID ?? "", now);
			case "POST /account/google":
				return signInWithGoogle(request, env.DB, env.GOOGLE_WEB_CLIENT_ID ?? "", now);
			case "POST /account/signout":
				return signOutOfAccount(request, env.DB);
			case "POST /account/pc":
				return signOutPc(request, env.DB, now);
			case "POST /account/mail":
				return setMail(request, env.DB, now);
			case "POST /account/password":
				return changePassword(request, env.DB, now);
			case "GET /forgot":
				return forgotPage();
			case "POST /forgot":
				return forgot(request, env.DB, env.RESEND_API_KEY, now, url.origin);
			case "GET /":
				return html(home);
			case "POST /":
				return join(request, env.DB, now);
			case "GET /privacy":
				return html(privacy);
			case "GET /guide":
				return html(guide(url.origin));
			case "GET /install.ps1":
				return installScript(url.origin);
			case "GET /download":
				return Response.redirect(SETUP_URL, 302);
			case "GET /mark.png":
				return new Response(MARK, { headers: { "content-type": "image/png", "cache-control": "public, max-age=86400" } });
			case "GET /og.png":
				return new Response(og, { headers: { "content-type": "image/png", "cache-control": "public, max-age=86400" } });
			case "GET /showcase":
				return Response.redirect(`${url.origin}/`, 301);
			default:
				return reply(404, "not_found", "Nothing here.");
		}
	},
} satisfies ExportedHandler<Env>;

async function signIn(request: Request, env: Env, now: number): Promise<Response> {
	const body = await read(request);
	if (typeof body.code === "string") {
		return signInWithCode(body, body.code, env, now);
	}
	if (typeof body.id_token !== "string") {
		return reply(400, "bad_request", "Send the Google ID token as id_token, or the sign-in code as code.");
	}
	const email = await verify(body.id_token, audiences(env), now);
	if (!email) {
		return reply(401, "bad_token", "Google sign-in didn't go through. Try again.");
	}
	return admit(email, body.device, env, now);
}

async function signInWithCode(body: Record<string, unknown>, code: string, env: Env, now: number): Promise<Response> {
	const email = await redeem(code, body.verifier, env.DB, now);
	if (!email) {
		return reply(401, "bad_code", "Sign-in took too long or didn't match. Try again.");
	}
	return admit(email, body.device, env, now);
}

async function admit(email: string, device: unknown, env: Env, now: number): Promise<Response> {
	const invite = await env.DB.prepare("select access_until from invites where email = ?").bind(email).first<Access>();
	if (!invite) {
		return reply(403, "not_invited", `Marbles is invite-only for now. ${email} isn't on the list yet.`, { email });
	}
	const ended = lapsed(invite.access_until, now, email);
	if (ended) {
		return ended;
	}
	const id = crypto.randomUUID();
	const token = encode(crypto.getRandomValues(new Uint8Array(32)));
	let name = "";
	if (typeof device === "string") {
		name = device.slice(0, NAME_LIMIT);
	}
	await env.DB.batch([
		env.DB.prepare("insert into devices (id, email, token_hash, name, created_at, seen_at) values (?, ?, ?, ?, ?, ?)").bind(
			id,
			email,
			await sha256(token),
			name,
			now,
			now,
		),
		env.DB.prepare("update invites set seen_at = ? where email = ?").bind(now, email),
	]);
	const pass = await issue(email, id, env.PASS_KEY, now);
	return Response.json({ email, device_token: token, pass: pass.token, expires_at: pass.expires });
}

async function renew(request: Request, env: Env, now: number): Promise<Response> {
	const device = await signedIn(request, env);
	if (!device) {
		return removed();
	}
	const ended = lapsed(device.access_until, now, device.email);
	if (ended) {
		return ended;
	}
	await env.DB.batch([
		env.DB.prepare("update devices set seen_at = ? where id = ?").bind(now, device.id),
		env.DB.prepare("update invites set seen_at = ? where email = ?").bind(now, device.email),
	]);
	const pass = await issue(device.email, device.id, env.PASS_KEY, now);
	return Response.json({ email: device.email, pass: pass.token, expires_at: pass.expires });
}

async function report(request: Request, env: Env, now: number): Promise<Response> {
	const device = await signedIn(request, env);
	if (!device) {
		return removed();
	}
	return file(await read(request), device, env.DB, now);
}

async function release(request: Request, env: Env, now: number, origin: string): Promise<Response> {
	if (!(await releaseKey(request, env))) {
		return reply(401, "bad_key", "Send the release key as a bearer token.");
	}
	return announce(await read(request), env.DB, env.RESEND_API_KEY, now, origin);
}

async function releaseKey(request: Request, env: Env): Promise<boolean> {
	const key = env.RELEASE_KEY ?? "";
	if (!key) {
		return false;
	}
	const token = bearer(request);
	if (!token) {
		return false;
	}
	return (await sha256(token)) === (await sha256(key));
}

async function signedIn(request: Request, env: Env): Promise<(Device & Access) | null> {
	const token = bearer(request);
	if (!token) {
		return null;
	}
	return env.DB.prepare(
		"select devices.id as id, devices.email as email, invites.access_until as access_until from devices join invites on invites.email = devices.email where devices.token_hash = ?",
	)
		.bind(await sha256(token))
		.first<Device & Access>();
}

function lapsed(until: number | null, now: number, email: string): Response | null {
	if (until === null) {
		return null;
	}
	if (until > now) {
		return null;
	}
	return reply(401, "access_ended", `Your Marbles access ended on ${day(until)}. Reply to your invite to get more time.`, { email });
}

async function signOut(request: Request, env: Env): Promise<Response> {
	const token = bearer(request);
	if (!token) {
		return new Response(null, { status: 204 });
	}
	await env.DB.prepare("delete from devices where token_hash = ?").bind(await sha256(token)).run();
	return new Response(null, { status: 204 });
}

function removed(): Response {
	return reply(401, "removed", "This PC is no longer signed in to Marbles. Sign in again.");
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
