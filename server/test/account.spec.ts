import { env } from "cloudflare:test";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { COOKIE, NOT_CURRENT, RESET_GAP, SESSION_SECONDS } from "../src/account";
import worker from "../src/index";
import { encode, encodeJson, sha256 } from "../src/jwt";

const ORIGIN = "https://api.test";
const WEB = "web.apps.googleusercontent.com";
const DESKTOP = "desktop.apps.googleusercontent.com";
const KID = "account-test-key";
const HOUR = 3600;
const DAY = 24 * HOUR;

interface Sent {
	to: string;
	subject: string;
	html: string;
	text: string;
}

let google: CryptoKeyPair;

beforeAll(async () => {
	google = (await crypto.subtle.generateKey(
		{ name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
		true,
		["sign", "verify"],
	)) as CryptoKeyPair;
	const jwk = { ...(await crypto.subtle.exportKey("jwk", google.publicKey)), kid: KID, alg: "RS256", use: "sig" };
	vi.spyOn(globalThis, "fetch").mockImplementation(async () => Response.json({ keys: [jwk] }, { headers: { "cache-control": "public, max-age=600" } }));
});

beforeEach(async () => {
	await env.DB.batch(["invites", "devices", "codes", "sessions"].map((table) => env.DB.prepare(`delete from ${table}`)));
	await invite("friend@example.com");
});

function now(): number {
	return Math.floor(Date.now() / 1000);
}

function random(): string {
	return encode(crypto.getRandomValues(new Uint8Array(32)));
}

async function invite(email: string, until: number | null = null): Promise<void> {
	await env.DB.prepare("insert into invites (email, access_until) values (?, ?)").bind(email, until).run();
}

function mailer(refuse = false): { sent: Sent[]; mail: SendEmail } {
	const sent: Sent[] = [];
	const mail = {
		send: async (message: Sent) => {
			if (refuse) {
				throw Object.assign(new Error("refused"), { code: "E_RECIPIENT_PLAN_RESTRICTED" });
			}
			sent.push(message);
			return { messageId: `m${sent.length}` };
		},
	} as unknown as SendEmail;
	return { sent, mail };
}

function get(path: string, cookie = "", web = WEB): Promise<Response> {
	const headers: Record<string, string> = {};
	if (cookie) {
		headers.cookie = `${COOKIE}=${cookie}`;
	}
	return worker.fetch(new Request(`${ORIGIN}${path}`, { headers, redirect: "manual" }), { ...env, GOOGLE_WEB_CLIENT_ID: web });
}

function post(path: string, fields: Record<string, string>, cookie = "", mail: SendEmail = mailer().mail): Promise<Response> {
	const headers: Record<string, string> = {};
	if (cookie) {
		headers.cookie = `theme=dark; ${COOKIE}=${cookie}`;
	}
	const request = new Request(`${ORIGIN}${path}`, { method: "POST", headers, body: new URLSearchParams(fields), redirect: "manual" });
	return worker.fetch(request, { ...env, EMAIL: mail });
}

async function setPassword(email: string, key: string): Promise<void> {
	const token = random();
	await env.DB.prepare("insert into codes (hash, kind, email, expires_at) values (?, 'setup', ?, ?)")
		.bind(await sha256(token), email, now() + DAY)
		.run();
	expect((await post(`/password/${token}`, { key })).status).toBe(200);
}

function cookieOf(response: Response): string {
	return /^__Host-account=([^;]*)/.exec(response.headers.get("set-cookie") ?? "")?.[1] ?? "";
}

async function idToken(overrides: Record<string, unknown> = {}): Promise<string> {
	const claims = {
		iss: "https://accounts.google.com",
		aud: WEB,
		sub: "1234567890",
		email: "friend@example.com",
		email_verified: true,
		iat: now(),
		exp: now() + HOUR,
		...overrides,
	};
	const signed = `${encodeJson({ alg: "RS256", kid: KID, typ: "JWT" })}.${encodeJson(claims)}`;
	const signature = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", google.privateKey, new TextEncoder().encode(signed));
	return `${signed}.${encode(new Uint8Array(signature))}`;
}

async function signedIn(email = "friend@example.com"): Promise<string> {
	const response = await post("/account/google", { credential: await idToken({ email }) });
	expect(response.status).toBe(303);
	return cookieOf(response);
}

async function devices(): Promise<string[]> {
	const rows = await env.DB.prepare("select id from devices order by id").all<{ id: string }>();
	return rows.results.map((row) => row.id);
}

async function addPc(id: string, email: string, name: string, seen: number): Promise<void> {
	await env.DB.prepare("insert into devices (id, email, token_hash, name, created_at, seen_at) values (?, ?, ?, ?, ?, ?)")
		.bind(id, email, random(), name, seen, seen)
		.run();
}

describe("signing in on the website", () => {
	it("signs in with email and password and keeps the browser in with a safe cookie", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const response = await post("/account", { email: " Friend@Example.com ", key });
		expect(response.status).toBe(303);
		expect(response.headers.get("location")).toBe("/account");
		const cookie = response.headers.get("set-cookie") ?? "";
		expect(cookie).toMatch(/^__Host-account=[\w-]{43}; /);
		for (const flag of ["Path=/", `Max-Age=${SESSION_SECONDS}`, "HttpOnly", "Secure", "SameSite=Lax"]) {
			expect(cookie.split("; ")).toContain(flag);
		}
		const token = cookieOf(response);
		const stored = await env.DB.prepare("select token_hash, email, expires_at from sessions").first<{ token_hash: string; email: string; expires_at: number }>();
		expect(stored?.token_hash).toBe(await sha256(token));
		expect(stored?.token_hash).not.toBe(token);
		expect(stored?.email).toBe("friend@example.com");
		const page = await get("/account", token);
		expect(page.status).toBe(200);
		expect(page.headers.get("cache-control")).toBe("no-store");
		expect(await page.text()).toContain("Signed in as friend@example.com.");
	});

	it("says the same thing for a wrong password, no password yet and an unknown email", async () => {
		await setPassword("friend@example.com", random());
		await invite("nopassword@example.com");
		for (const email of ["friend@example.com", "nopassword@example.com", "stranger@example.com"]) {
			const response = await post("/account", { email, key: random() });
			expect(response.status).toBe(401);
			expect(response.headers.get("set-cookie")).toBeNull();
			expect(await response.text()).toContain("That email and password don't match.");
		}
	});

	it("locks the email after 10 wrong passwords, counted across the app's sign-in page and this one", async () => {
		const key = random();
		await setPassword("friend@example.com", key);
		const loopback = { redirect: "http://127.0.0.1:5123", challenge: random(), state: "s1" };
		for (let i = 0; i < 5; i++) {
			expect((await post("/signin", { ...loopback, email: "friend@example.com", key: random() })).status).toBe(401);
			expect((await post("/account", { email: "friend@example.com", key: random() })).status).toBe(401);
		}
		const locked = await post("/account", { email: "friend@example.com", key });
		expect(locked.status).toBe(429);
		expect(await locked.text()).toContain("Wait 15 minutes");
		expect(locked.headers.get("set-cookie")).toBeNull();
		await env.DB.prepare("update invites set failed_at = ?").bind(now() - 16 * 60).run();
		expect((await post("/account", { email: "friend@example.com", key })).status).toBe(303);
	});

	it("signs in with Google through the website's own client", async () => {
		const response = await post("/account/google", { credential: await idToken() });
		expect(response.status).toBe(303);
		expect(response.headers.get("location")).toBe("/account");
		expect(await (await get("/account", cookieOf(response))).text()).toContain("Signed in as friend@example.com.");
	});

	it("refuses a Google token made for the app, a forged one and none", async () => {
		expect((await post("/account/google", { credential: await idToken({ aud: DESKTOP }) })).status).toBe(401);
		expect((await post("/account/google", { credential: "not.a.token" })).status).toBe(401);
		expect((await post("/account/google", {})).status).toBe(400);
		const sessions = await env.DB.prepare("select count(*) as n from sessions").first<{ n: number }>();
		expect(sessions?.n).toBe(0);
	});

	it("turns away a Google account that isn't invited, saying so", async () => {
		const response = await post("/account/google", { credential: await idToken({ email: "stranger@gmail.com" }) });
		expect(response.status).toBe(403);
		expect(response.headers.get("set-cookie")).toBeNull();
		expect(await response.text()).toContain("stranger@gmail.com isn't on the list yet");
	});

	it("shows Google sign-in only once the website has its own client ID", async () => {
		const page = await (await get("/account")).text();
		expect(page).toContain(`data-client_id="${WEB}"`);
		expect(page).toContain("accounts.google.com/gsi/client");
		const without = await (await get("/account", "", "")).text();
		expect(without).not.toContain("accounts.google.com/gsi/client");
		expect(without).toContain('<form class="task" method="post" action="/account" data-derive>');
	});

	it("links Forgot your password from both sign-in pages", async () => {
		expect(await (await get("/account")).text()).toContain('<a href="/forgot">Forgot your password?</a>');
		const loopback = await get(`/signin?redirect=${encodeURIComponent("http://127.0.0.1:5123")}&challenge=${random()}&state=s1`);
		expect(await loopback.text()).toContain('<a href="/forgot">Forgot your password?</a>');
	});
});

describe("the account page", () => {
	it("shows access for life, until a date, or ended", async () => {
		const cookie = await signedIn();
		expect(await (await get("/account", cookie)).text()).toContain("Access for life");
		const later = now() + 400 * DAY;
		await env.DB.prepare("update invites set access_until = ?").bind(later).run();
		const until = await (await get("/account", cookie)).text();
		expect(until).toContain("Access until");
		expect(until).toContain(String(new Date(later * 1000).getUTCFullYear()));
		await env.DB.prepare("update invites set access_until = ?").bind(now() - DAY).run();
		const ended = await (await get("/account", cookie)).text();
		expect(ended).toContain('<span class="mb red"><b>Access ended');
	});

	it("offers the download and the guide", async () => {
		const page = await (await get("/account", await signedIn())).text();
		expect(page).toContain('<a class="get" href="/download">Download Marbles</a>');
		expect(page).toContain('<a href="/guide">Getting started</a>');
	});

	it("lists the PCs signed in, most recent first, with names escaped", async () => {
		await addPc("pc-old", "friend@example.com", "Old <laptop>", now() - 40 * DAY);
		await addPc("pc-desk", "friend@example.com", "Desk PC", now() - 3 * HOUR);
		await invite("other@example.com");
		await addPc("pc-other", "other@example.com", "Someone else's PC", now());
		const page = await (await get("/account", await signedIn())).text();
		expect(page).toContain("<b>Desk PC</b><span>Last seen 3 hours ago</span>");
		expect(page).toContain("Old &lt;laptop&gt;");
		expect(page.indexOf("Desk PC")).toBeLessThan(page.indexOf("Old &lt;laptop&gt;"));
		expect(page).not.toContain("Someone else's PC");
	});

	it("says when no PC is signed in yet", async () => {
		expect(await (await get("/account", await signedIn())).text()).toContain("No PC is signed in yet.");
	});

	it("signs out one PC, and never another person's", async () => {
		await addPc("pc-desk", "friend@example.com", "Desk PC", now());
		await addPc("pc-laptop", "friend@example.com", "Laptop", now());
		await invite("other@example.com");
		await addPc("pc-other", "other@example.com", "Other PC", now());
		const cookie = await signedIn();
		const response = await post("/account/pc", { id: "pc-desk" }, cookie);
		expect(response.status).toBe(303);
		expect(response.headers.get("location")).toBe("/account");
		expect(await devices()).toEqual(["pc-laptop", "pc-other"]);
		await post("/account/pc", { id: "pc-other" }, cookie);
		expect(await devices()).toEqual(["pc-laptop", "pc-other"]);
	});

	it("does nothing for a visitor who isn't signed in", async () => {
		await addPc("pc-desk", "friend@example.com", "Desk PC", now());
		const response = await post("/account/pc", { id: "pc-desk" });
		expect(response.status).toBe(303);
		expect(await devices()).toEqual(["pc-desk"]);
		expect((await post("/account/pc", { id: "pc-desk" }, random())).status).toBe(303);
		expect(await devices()).toEqual(["pc-desk"]);
	});

	it("turns release emails off and back on", async () => {
		const cookie = await signedIn();
		expect(await (await get("/account", cookie)).text()).toContain('role="switch" aria-checked="true"');
		await post("/account/mail", { mail: "off" }, cookie);
		const off = await env.DB.prepare("select mail_off from invites").first<{ mail_off: number }>();
		expect(off?.mail_off).toBe(1);
		expect(await (await get("/account", cookie)).text()).toContain('role="switch" aria-checked="false"');
		await post("/account/mail", { mail: "on" }, cookie);
		const on = await env.DB.prepare("select mail_off from invites").first<{ mail_off: number }>();
		expect(on?.mail_off).toBe(0);
	});

	it("signs the browser out: the cookie is cleared and stops working", async () => {
		const cookie = await signedIn();
		const response = await post("/account/signout", {}, cookie);
		expect(response.status).toBe(303);
		expect(response.headers.get("set-cookie")).toContain(`${COOKIE}=; Path=/; Max-Age=0`);
		const sessions = await env.DB.prepare("select count(*) as n from sessions").first<{ n: number }>();
		expect(sessions?.n).toBe(0);
		expect(await (await get("/account", cookie)).text()).toContain('action="/account" data-derive');
	});

	it("asks to sign in again once the session is 30 days old or the invite is removed", async () => {
		const cookie = await signedIn();
		await env.DB.prepare("update sessions set expires_at = ?").bind(now() - 1).run();
		const expired = await get("/account", cookie);
		expect(await expired.text()).not.toContain("Signed in as");
		expect(expired.headers.get("set-cookie")).toContain("Max-Age=0");
		const again = await signedIn();
		await env.DB.prepare("delete from invites").run();
		expect(await (await get("/account", again)).text()).not.toContain("Signed in as");
	});
});

describe("forgot password", () => {
	it("emails an invited person a link that sets a new password", async () => {
		const { sent, mail } = mailer();
		const response = await post("/forgot", { email: " Friend@Example.com " }, "", mail);
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("If friend@example.com is invited to Marbles, a link to set a new password is on its way.");
		expect(sent).toHaveLength(1);
		expect(sent[0].to).toBe("friend@example.com");
		expect(sent[0].subject).toBe("Set a new Marbles password");
		const link = /https:\/\/api\.test\/password\/([\w-]{43})/.exec(sent[0].text)?.[1] ?? "";
		expect(sent[0].html).toContain(`href="${ORIGIN}/password/${link}"`);
		const form = await get(`/password/${link}`);
		expect(form.status).toBe(200);
		expect(await form.text()).toContain("For friend@example.com.");
	});

	it("gives an uninvited email the same answer and sends nothing", async () => {
		const { sent, mail } = mailer();
		const invited = await (await post("/forgot", { email: "friend@example.com" }, "", mail)).text();
		const stranger = await (await post("/forgot", { email: "stranger@example.com" }, "", mail)).text();
		expect(stranger.replace("stranger@example.com", "friend@example.com")).toBe(invited);
		expect(sent.map((message) => message.to)).toEqual(["friend@example.com"]);
	});

	it("sends one email per 10 minutes for the same address", async () => {
		const { sent, mail } = mailer();
		await post("/forgot", { email: "friend@example.com" }, "", mail);
		const again = await post("/forgot", { email: "friend@example.com" }, "", mail);
		expect(again.status).toBe(200);
		expect(sent).toHaveLength(1);
		await env.DB.prepare("update invites set reset_at = ?").bind(now() - RESET_GAP).run();
		await post("/forgot", { email: "friend@example.com" }, "", mail);
		expect(sent).toHaveLength(2);
	});

	it("answers the same when Cloudflare refuses to send", async () => {
		const quiet = vi.spyOn(console, "error").mockImplementation(() => {});
		const response = await post("/forgot", { email: "friend@example.com" }, "", mailer(true).mail);
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("Check your email");
		expect(quiet).toHaveBeenCalledWith("password email not sent: E_RECIPIENT_PLAN_RESTRICTED");
		quiet.mockRestore();
	});

	it("turns away what isn't an email, keeping what was typed", async () => {
		const { sent, mail } = mailer();
		const response = await post("/forgot", { email: '"><b>@x' }, "", mail);
		expect(response.status).toBe(400);
		const page = await response.text();
		expect(page).toContain("That doesn't look like an email.");
		expect(page).toContain('value="&quot;&gt;&lt;b&gt;@x"');
		expect((await post("/forgot", {}, "", mail)).status).toBe(400);
		expect(sent).toHaveLength(0);
	});

	it("shows the form", async () => {
		const page = await get("/forgot");
		expect(page.status).toBe(200);
		expect(await page.text()).toContain('<form class="task" method="post" action="/forgot">');
	});
});

describe("changing the password", () => {
	async function stored(): Promise<string> {
		const row = await env.DB.prepare("select password from invites where email = 'friend@example.com'").first<{ password: string }>();
		return row?.password ?? "";
	}

	it("changes it with the current one, signs other browsers out and keeps the PCs", async () => {
		const old = random();
		await setPassword("friend@example.com", old);
		await addPc("pc-desk", "friend@example.com", "Desk PC", now());
		const other = await signedIn();
		const cookie = await signedIn();
		const fresh = random();
		const response = await post("/account/password", { old, key: fresh }, cookie);
		expect(response.status).toBe(200);
		const page = await response.text();
		expect(page).toContain('id="account"');
		expect(page).toContain("Password changed");
		expect(await (await get("/account", other)).text()).not.toContain("Signed in as");
		expect(await (await get("/account", cookie)).text()).toContain("Signed in as friend@example.com.");
		expect(await devices()).toEqual(["pc-desk"]);
		expect((await post("/account", { email: "friend@example.com", key: old })).status).toBe(401);
		expect((await post("/account", { email: "friend@example.com", key: fresh })).status).toBe(303);
	});

	it("refuses a wrong current password, keeps the form open and counts it toward the lockout", async () => {
		const old = random();
		await setPassword("friend@example.com", old);
		const cookie = await signedIn();
		const before = await stored();
		const wrong = await post("/account/password", { old: random(), key: random() }, cookie);
		expect(wrong.status).toBe(401);
		const page = await wrong.text();
		expect(page).toContain(NOT_CURRENT);
		expect(page).toMatch(/<details class="change"[^>]* open>/);
		for (let i = 0; i < 9; i++) {
			expect((await post("/account/password", { old: random(), key: random() }, cookie)).status).toBe(401);
		}
		const locked = await post("/account/password", { old, key: random() }, cookie);
		expect(locked.status).toBe(429);
		expect(await locked.text()).toContain("Wait 15 minutes");
		expect(await stored()).toBe(before);
	});

	it("asks for the current password once one is set, and never names a password field", async () => {
		await setPassword("friend@example.com", random());
		const page = await (await get("/account", await signedIn())).text();
		expect(page).toContain("Change password");
		expect(page).toContain('id="current" autocomplete="current-password"');
		expect(page).toContain('action="/account/password" data-derive data-swap');
		expect(page).not.toContain('name="password"');
		expect(page).not.toMatch(/<details class="change"[^>]* open>/);
	});

	it("lets someone who signs in with Google set a first password without a current one", async () => {
		const cookie = await signedIn();
		const page = await (await get("/account", cookie)).text();
		expect(page).toContain("Set a password");
		expect(page).not.toContain('id="current"');
		const key = random();
		const response = await post("/account/password", { key }, cookie);
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("Password set");
		expect((await post("/account", { email: "friend@example.com", key })).status).toBe(303);
	});

	it("changes nothing for a broken form or a visitor who isn't signed in", async () => {
		const old = random();
		await setPassword("friend@example.com", old);
		const before = await stored();
		const stranger = await post("/account/password", { old, key: random() });
		expect(stranger.status).toBe(303);
		const cookie = await signedIn();
		expect((await post("/account/password", { old, key: "short" }, cookie)).status).toBe(400);
		expect((await post("/account/password", { key: random() }, cookie)).status).toBe(400);
		expect(await stored()).toBe(before);
	});
});

describe("the website's pages", () => {
	it("all share the site's header and footer", async () => {
		const loopback = `/signin?redirect=${encodeURIComponent("http://127.0.0.1:5123")}&challenge=${random()}&state=s1`;
		for (const path of ["/privacy", "/signin", loopback, `/password/${random()}`, "/showcase", "/forgot", "/account", `/mail/off/${"a".repeat(22)}`]) {
			const page = await (await get(path)).text();
			expect(page).toContain('<header class="top">');
			expect(page).toContain('<a href="/privacy">Privacy policy</a>');
		}
	});

	it("offers a new link when a password link no longer works", async () => {
		const page = await get(`/password/${random()}`);
		expect(page.status).toBe(404);
		expect(await page.text()).toContain('<a class="get" href="/forgot">');
	});

	it("points a newly set password at Marbles and at the account page", async () => {
		const token = random();
		await env.DB.prepare("insert into codes (hash, kind, email, expires_at) values (?, 'setup', ?, ?)")
			.bind(await sha256(token), "friend@example.com", now() + DAY)
			.run();
		const page = await (await post(`/password/${token}`, { key: random() })).text();
		expect(page).toContain("Sign in with email");
		expect(page).toContain('href="/account"');
	});
});
