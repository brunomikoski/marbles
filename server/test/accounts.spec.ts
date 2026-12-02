import { env } from "cloudflare:test";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import worker from "../src/index";
import { decode, encode, encodeJson, split } from "../src/jwt";

const DESKTOP = "desktop.apps.googleusercontent.com";
const KID = "test-key";
const HOUR = 3600;

let google: CryptoKeyPair;

beforeAll(async () => {
	google = await rsa();
	const jwk = { ...(await crypto.subtle.exportKey("jwk", google.publicKey)), kid: KID, alg: "RS256", use: "sig" };
	vi.spyOn(globalThis, "fetch").mockImplementation(async () =>
		Response.json({ keys: [jwk] }, { headers: { "cache-control": "public, max-age=600" } }),
	);
});

beforeEach(async () => {
	await env.DB.batch([env.DB.prepare("delete from devices"), env.DB.prepare("delete from invites")]);
});

function rsa(): Promise<CryptoKeyPair> {
	return crypto.subtle.generateKey(
		{ name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
		true,
		["sign", "verify"],
	) as Promise<CryptoKeyPair>;
}

function now(): number {
	return Math.floor(Date.now() / 1000);
}

async function idToken(overrides: Record<string, unknown> = {}, key: CryptoKey = google.privateKey): Promise<string> {
	const claims = {
		iss: "https://accounts.google.com",
		aud: DESKTOP,
		sub: "1234567890",
		email: "friend@gmail.com",
		email_verified: true,
		iat: now(),
		exp: now() + HOUR,
		...overrides,
	};
	const signed = `${encodeJson({ alg: "RS256", kid: KID, typ: "JWT" })}.${encodeJson(claims)}`;
	const signature = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, new TextEncoder().encode(signed));
	return `${signed}.${encode(new Uint8Array(signature))}`;
}

async function invite(email: string): Promise<void> {
	await env.DB.prepare("insert into invites (email) values (?)").bind(email).run();
}

function call(method: string, path: string, init: { body?: unknown; token?: string } = {}): Promise<Response> {
	const headers: Record<string, string> = { "content-type": "application/json" };
	if (init.token) {
		headers.authorization = `Bearer ${init.token}`;
	}
	let body: string | undefined;
	if (init.body !== undefined) {
		body = JSON.stringify(init.body);
	}
	return worker.fetch(new Request(`https://api.test${path}`, { method, headers, body }), env);
}

async function signIn(token: string): Promise<Response> {
	return call("POST", "/v1/session", { body: { id_token: token, device: "Desk PC" } });
}

async function passClaims(pass: string): Promise<Record<string, unknown>> {
	const parts = split(pass);
	if (!parts) {
		throw new Error("pass is not a JWT");
	}
	const key = await crypto.subtle.importKey("raw", decode(env.TEST_PASS_PUBLIC), { name: "Ed25519" }, false, ["verify"]);
	const valid = await crypto.subtle.verify({ name: "Ed25519" }, key, parts.signature, parts.signed);
	expect(valid).toBe(true);
	expect(parts.header.alg).toBe("EdDSA");
	return parts.claims;
}

describe("sign in", () => {
	it("gives an invited email a device token and a signed 24-hour pass", async () => {
		await invite("friend@gmail.com");
		const response = await signIn(await idToken());
		expect(response.status).toBe(200);
		const body = await response.json<{ email: string; device_token: string; pass: string; expires_at: number }>();
		expect(body.email).toBe("friend@gmail.com");
		expect(body.device_token.length).toBeGreaterThan(30);
		const claims = await passClaims(body.pass);
		expect(claims.sub).toBe("friend@gmail.com");
		expect(claims.exp).toBe(body.expires_at);
		expect(body.expires_at - now()).toBeGreaterThan(24 * HOUR - 60);
		const device = await env.DB.prepare("select name, token_hash from devices").first<{ name: string; token_hash: string }>();
		expect(device?.name).toBe("Desk PC");
		expect(device?.token_hash).not.toBe(body.device_token);
	});

	it("matches the invite whatever the email's case", async () => {
		await invite("friend@gmail.com");
		const response = await signIn(await idToken({ email: "Friend@Gmail.com" }));
		expect(response.status).toBe(200);
	});

	it("refuses an email that is not invited, in plain words", async () => {
		const response = await signIn(await idToken({ email: "stranger@gmail.com" }));
		expect(response.status).toBe(403);
		const body = await response.json<{ error: string; message: string }>();
		expect(body.error).toBe("not_invited");
		expect(body.message).toBe("Marbles is invite-only for now. stranger@gmail.com isn't on the list yet.");
		const devices = await env.DB.prepare("select count(*) as n from devices").first<{ n: number }>();
		expect(devices?.n).toBe(0);
	});

	it.each([
		["another app's client ID", { aud: "someone-else.apps.googleusercontent.com" }],
		["an expired token", { exp: now() - HOUR, iat: now() - 2 * HOUR }],
		["a token from the future", { iat: now() + HOUR }],
		["an unverified email", { email_verified: false }],
		["a different issuer", { iss: "https://evil.example" }],
	])("refuses %s", async (_, overrides) => {
		await invite("friend@gmail.com");
		const response = await signIn(await idToken(overrides));
		expect(response.status).toBe(401);
	});

	it("refuses a token signed with another key", async () => {
		await invite("friend@gmail.com");
		const forger = await rsa();
		const response = await signIn(await idToken({}, forger.privateKey));
		expect(response.status).toBe(401);
	});

	it("refuses garbage", async () => {
		expect((await signIn("not.a.token")).status).toBe(401);
		expect((await call("POST", "/v1/session", { body: {} })).status).toBe(400);
	});
});

describe("pass", () => {
	async function signedIn(): Promise<string> {
		await invite("friend@gmail.com");
		const body = await (await signIn(await idToken())).json<{ device_token: string }>();
		return body.device_token;
	}

	it("renews the pass for a device that is still invited", async () => {
		const token = await signedIn();
		const response = await call("POST", "/v1/pass", { token });
		expect(response.status).toBe(200);
		const body = await response.json<{ pass: string }>();
		expect((await passClaims(body.pass)).sub).toBe("friend@gmail.com");
	});

	it("signs the device out once the invite is removed", async () => {
		const token = await signedIn();
		await env.DB.prepare("delete from invites where email = ?").bind("friend@gmail.com").run();
		const response = await call("POST", "/v1/pass", { token });
		expect(response.status).toBe(401);
		expect((await response.json<{ error: string }>()).error).toBe("removed");
	});

	it("forgets the device on sign out", async () => {
		const token = await signedIn();
		expect((await call("DELETE", "/v1/session", { token })).status).toBe(204);
		expect((await call("POST", "/v1/pass", { token })).status).toBe(401);
	});

	it("refuses an unknown or missing device token", async () => {
		expect((await call("POST", "/v1/pass", { token: "made-up" })).status).toBe(401);
		expect((await call("POST", "/v1/pass")).status).toBe(401);
	});
});

it("answers 404 elsewhere", async () => {
	expect((await call("GET", "/nothing")).status).toBe(404);
});

it("serves the homepage and the privacy policy Google's consent screen links to", async () => {
	const home = await call("GET", "/");
	expect(home.status).toBe(200);
	expect(home.headers.get("content-type")).toContain("text/html");
	expect(await home.text()).toContain('href="/privacy"');
	const privacy = await call("GET", "/privacy");
	expect(privacy.status).toBe(200);
	expect(await privacy.text()).toContain("Limited Use requirements");
});
