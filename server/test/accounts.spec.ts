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
	await env.DB.batch(["devices", "invites", "checkins"].map((table) => env.DB.prepare(`delete from ${table}`)));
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

async function invite(email: string, until: number | null = null): Promise<void> {
	await env.DB.prepare("insert into invites (email, access_until) values (?, ?)").bind(email, until).run();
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

async function signIn(token: string, version = "0.1.0-dev.8"): Promise<Response> {
	return call("POST", "/v1/session", { body: { id_token: token, device: "Desk PC", version } });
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

	it("lets in an invite whose access runs to a later date", async () => {
		await invite("friend@gmail.com", now() + HOUR);
		expect((await signIn(await idToken())).status).toBe(200);
	});

	it("refuses an invite whose access has ended, saying when", async () => {
		const ended = now() - HOUR;
		await invite("friend@gmail.com", ended);
		const response = await signIn(await idToken());
		expect(response.status).toBe(401);
		const body = await response.json<{ error: string; message: string }>();
		expect(body.error).toBe("access_ended");
		expect(body.message).toContain(String(new Date(ended * 1000).getUTCFullYear()));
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

	it("signs the device out once its access ends", async () => {
		const token = await signedIn();
		await env.DB.prepare("update invites set access_until = ? where email = ?").bind(now() - 1, "friend@gmail.com").run();
		const response = await call("POST", "/v1/pass", { token });
		expect(response.status).toBe(401);
		expect((await response.json<{ error: string }>()).error).toBe("access_ended");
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

	it("notes the PC's Marbles version and each day it checked in, once a day", async () => {
		const token = await signedIn();
		expect((await call("POST", "/v1/pass", { token, body: { version: "0.1.0-dev.9" } })).status).toBe(200);
		expect((await call("POST", "/v1/pass", { token, body: { version: "0.1.0-dev.9" } })).status).toBe(200);
		const device = await env.DB.prepare("select version from devices").first<{ version: string }>();
		expect(device?.version).toBe("0.1.0-dev.9");
		const days = await env.DB.prepare("select email, day from checkins").all();
		expect(days.results).toEqual([{ email: "friend@gmail.com", day: Math.floor(now() / (24 * HOUR)) }]);
	});

	it("keeps the version it has when a check-in sends none or a broken one", async () => {
		const token = await signedIn();
		expect((await call("POST", "/v1/pass", { token })).status).toBe(200);
		expect((await call("POST", "/v1/pass", { token, body: { version: "<b>9</b>" } })).status).toBe(200);
		expect((await call("POST", "/v1/pass", { token, body: { version: `1.2.3-${"x".repeat(40)}` } })).status).toBe(200);
		const device = await env.DB.prepare("select version from devices").first<{ version: string }>();
		expect(device?.version).toBe("0.1.0-dev.8");
	});

	it("forgets check-in days older than 90 days", async () => {
		const today = Math.floor(now() / (24 * HOUR));
		await env.DB.prepare("insert into checkins (email, day) values ('friend@gmail.com', ?), ('friend@gmail.com', ?)").bind(today - 91, today - 89).run();
		const token = await signedIn();
		expect((await call("POST", "/v1/pass", { token })).status).toBe(200);
		const days = await env.DB.prepare("select day from checkins order by day").all<{ day: number }>();
		expect(days.results.map((row) => row.day)).toEqual([today - 89, today]);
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

describe("email and password", () => {
	const REDIRECT = "http://127.0.0.1:5123";

	function random(): string {
		return encode(crypto.getRandomValues(new Uint8Array(32)));
	}

	async function sha(text: string): Promise<string> {
		return encode(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))));
	}

	async function setupLink(email: string, expires = now() + 7 * 24 * HOUR): Promise<string> {
		const token = random();
		await env.DB.prepare("insert into codes (hash, kind, email, expires_at) values (?, 'setup', ?, ?)").bind(await sha(token), email, expires).run();
		return token;
	}

	function post(path: string, fields: Record<string, string>): Promise<Response> {
		const request = new Request(`https://api.test${path}`, { method: "POST", body: new URLSearchParams(fields), redirect: "manual" });
		return worker.fetch(request, env);
	}

	async function setPassword(email: string, key: string): Promise<Response> {
		return post(`/password/${await setupLink(email)}`, { key });
	}

	async function pkce(): Promise<{ verifier: string; challenge: string }> {
		const verifier = random();
		return { verifier, challenge: await sha(verifier) };
	}

	function signInForm(email: string, key: string, challenge: string, redirect = REDIRECT): Promise<Response> {
		return post("/signin", { email, key, redirect, challenge, state: "state-1" });
	}

	async function code(email: string, key: string, challenge: string): Promise<string> {
		const response = await signInForm(email, key, challenge);
		expect(response.status).toBe(303);
		const location = new URL(response.headers.get("location") ?? "");
		expect(location.origin).toBe(REDIRECT);
		expect(location.searchParams.get("state")).toBe("state-1");
		return location.searchParams.get("code") ?? "";
	}

	beforeEach(async () => {
		await env.DB.prepare("delete from codes").run();
		await invite("friend@example.com");
	});

	it("sets a password from the invite link, once", async () => {
		const token = await setupLink("friend@example.com");
		const page = await call("GET", `/password/${token}`);
		expect(page.status).toBe(200);
		expect(await page.text()).toContain("For friend@example.com.");
		expect((await post(`/password/${token}`, { key: random() })).status).toBe(200);
		const stored = await env.DB.prepare("select password from invites").first<{ password: string }>();
		expect(stored?.password).toMatch(/^[\w-]{22}\.[\w-]{43}$/);
		expect((await call("GET", `/password/${token}`)).status).toBe(404);
		expect((await post(`/password/${token}`, { key: random() })).status).toBe(404);
	});

	it("refuses an expired password link", async () => {
		const token = await setupLink("friend@example.com", now() - 1);
		expect((await call("GET", `/password/${token}`)).status).toBe(404);
	});

	it("signs in with the right password and trades the code for a pass", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const { verifier, challenge } = await pkce();
		const given = await code("Friend@Example.com", key, challenge);
		const response = await call("POST", "/v1/session", { body: { code: given, verifier, device: "Laptop" } });
		expect(response.status).toBe(200);
		const body = await response.json<{ email: string; device_token: string; pass: string }>();
		expect(body.email).toBe("friend@example.com");
		expect((await passClaims(body.pass)).sub).toBe("friend@example.com");
		const device = await env.DB.prepare("select name from devices").first<{ name: string }>();
		expect(device?.name).toBe("Laptop");
		const again = await call("POST", "/v1/session", { body: { code: given, verifier } });
		expect(again.status).toBe(401);
	});

	it("refuses a code without the verifier that asked for it", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const { challenge } = await pkce();
		const given = await code("friend@example.com", key, challenge);
		const response = await call("POST", "/v1/session", { body: { code: given, verifier: random() } });
		expect(response.status).toBe(401);
		expect((await response.json<{ error: string }>()).error).toBe("bad_code");
	});

	it("refuses a code once the invite is removed", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const { verifier, challenge } = await pkce();
		const given = await code("friend@example.com", key, challenge);
		await env.DB.prepare("delete from invites").run();
		expect((await call("POST", "/v1/session", { body: { code: given, verifier } })).status).toBe(403);
	});

	it("says the same thing for a wrong password, no password yet and an unknown email", async () => {
		await setPassword("friend@example.com", random());
		await invite("nopassword@example.com");
		const { challenge } = await pkce();
		for (const email of ["friend@example.com", "nopassword@example.com", "stranger@example.com"]) {
			const response = await signInForm(email, random(), challenge);
			expect(response.status).toBe(401);
			expect(await response.text()).toContain("That email and password don't match.");
		}
	});

	it("waits 15 minutes after 10 wrong passwords, even for the right one", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const { challenge } = await pkce();
		for (let i = 0; i < 10; i++) {
			expect((await signInForm("friend@example.com", random(), challenge)).status).toBe(401);
		}
		const locked = await signInForm("friend@example.com", key, challenge);
		expect(locked.status).toBe(429);
		expect(await locked.text()).toContain("Wait 15 minutes");
		await env.DB.prepare("update invites set failed_at = ?").bind(now() - 16 * 60).run();
		expect((await signInForm("friend@example.com", key, challenge)).status).toBe(303);
	});

	it.each([
		["a web address", "https://evil.example"],
		["another host", "http://localhost:5000"],
		["a path", "http://127.0.0.1:5000/steal"],
	])("never sends a code to %s", async (_, redirect) => {
		const key = random();
		await setPassword("friend@example.com", key);
		const { challenge } = await pkce();
		const response = await signInForm("friend@example.com", key, challenge, redirect);
		expect(response.status).toBe(400);
		expect(response.headers.get("location")).toBeNull();
		expect((await call("GET", `/signin?redirect=${encodeURIComponent(redirect)}&challenge=${challenge}&state=s`)).status).toBe(400);
	});

	it("shows the sign-in page with the email escaped and no password field name", async () => {
		const { challenge } = await pkce();
		const page = await call("GET", `/signin?redirect=${encodeURIComponent(REDIRECT)}&challenge=${challenge}&state=s1`);
		expect(page.status).toBe(200);
		const text = await page.text();
		expect(text).toContain(`value="${challenge}"`);
		expect(text).toContain('<input type="password" id="password" autocomplete="current-password"');
		expect(text).not.toContain('name="password"');
		const echoed = await signInForm('<b>"x"</b>@example.com', random(), challenge);
		expect(await echoed.text()).toContain("&lt;b&gt;&quot;x&quot;&lt;/b&gt;@example.com");
	});
});
