import { env } from "cloudflare:test";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { COOKIE } from "../src/account";
import worker from "../src/index";
import { encode, sha256 } from "../src/jwt";
import { CONTACT } from "../src/pages";

const ORIGIN = "https://api.test";
const DAY = 24 * 3600;

interface Sent {
	to: string;
	subject: string;
	text: string;
}

function now(): number {
	return Math.floor(Date.now() / 1000);
}

function mailer(refuse: Record<string, string> = {}): { sent: Sent[] } {
	const sent: Sent[] = [];
	vi.spyOn(globalThis, "fetch").mockImplementation(async (_, init) => {
		const message = JSON.parse(String(init?.body)) as Sent;
		const name = refuse[message.to];
		if (name) {
			return Response.json({ statusCode: 429, name, message: "refused" }, { status: 429 });
		}
		sent.push(message);
		return Response.json({ id: `m${sent.length}` });
	});
	return { sent };
}

async function signedIn(email: string): Promise<string> {
	await env.DB.prepare("insert or ignore into invites (email) values (?)").bind(email).run();
	const token = encode(crypto.getRandomValues(new Uint8Array(32)));
	await env.DB.prepare("insert into sessions (token_hash, email, expires_at) values (?, ?, ?)")
		.bind(await sha256(token), email, now() + DAY)
		.run();
	return token;
}

function call(method: string, path: string, cookie = ""): Promise<Response> {
	const headers: Record<string, string> = {};
	if (cookie) {
		headers.cookie = `${COOKIE}=${cookie}`;
	}
	return worker.fetch(new Request(`${ORIGIN}${path}`, { method, headers, redirect: "manual" }), env);
}

async function waiting(...emails: string[]): Promise<void> {
	for (const [index, email] of emails.entries()) {
		await env.DB.prepare("insert into waitlist (email, added_at) values (?, ?)")
			.bind(email, now() - DAY + index)
			.run();
	}
}

async function invited(): Promise<string[]> {
	const rows = await env.DB.prepare("select email from invites where email != ? order by email").bind(CONTACT).all<{ email: string }>();
	return rows.results.map((row) => row.email);
}

beforeEach(async () => {
	await env.DB.batch(["invites", "devices", "codes", "sessions", "waitlist", "releases", "mailings", "checkins"].map((table) => env.DB.prepare(`delete from ${table}`)));
	await env.DB.prepare("insert into releases (version, notes, published_at) values ('0.1.0-dev.7', '- A change.', ?)").bind(now() - DAY).run();
});

describe("the testers page", () => {
	it("sends someone signed out to sign in", async () => {
		const response = await call("GET", "/admin");
		expect(response.status).toBe(303);
		expect(response.headers.get("location")).toBe("/account");
	});

	it("is not there for a tester who isn't the founder, and invites nobody for them", async () => {
		mailer();
		await waiting("new@example.com");
		const cookie = await signedIn("friend@example.com");
		expect((await call("GET", "/admin", cookie)).status).toBe(404);
		expect((await call("POST", "/admin/invite", cookie)).status).toBe(404);
		expect(await invited()).toEqual(["friend@example.com"]);
	});

	it("shows the founder who is waiting, who opened Marbles and who hasn't, leaving the founder out", async () => {
		await waiting("new@example.com");
		await env.DB.prepare("insert into invites (email, added_at, seen_at) values ('using@example.com', ?, ?), ('quiet@example.com', ?, null)")
			.bind(now() - 9 * DAY, now() - 3600, now() - 9 * DAY)
			.run();
		const response = await call("GET", "/admin", await signedIn(CONTACT));
		expect(response.status).toBe(200);
		expect(response.headers.get("cache-control")).toBe("no-store");
		const page = await response.text();
		expect(page).toContain("new@example.com");
		expect(page).toContain(`action="/admin/invite"`);
		expect(page).toMatch(/using@example\.com<\/b><span>Last seen an hour ago/);
		expect(page).toMatch(/quiet@example\.com<\/b><span>Invited 9 days ago, hasn't opened Marbles yet/);
		expect(page).not.toContain(`<b>${CONTACT}</b>`);
		expect(page).toContain("2 invited · 1 opened Marbles · 1 used it in the last 7 days");
	});

	it("shows on how many of the last 7 days each tester used Marbles, and on which version", async () => {
		const today = Math.floor(now() / DAY);
		await env.DB.prepare("insert into invites (email, added_at, seen_at) values ('using@example.com', ?, ?)").bind(now() - 30 * DAY, now() - 3600).run();
		await env.DB.prepare("insert into devices (id, email, token_hash, name, created_at, seen_at, version) values ('pc', 'using@example.com', 'hash', 'Desk', ?, ?, '0.1.0-dev.8')")
			.bind(now() - 30 * DAY, now() - 3600)
			.run();
		await env.DB.prepare("insert into checkins (email, day) values ('using@example.com', ?), ('using@example.com', ?), ('using@example.com', ?)")
			.bind(today, today - 3, today - 8)
			.run();
		const page = await (await call("GET", "/admin", await signedIn(CONTACT))).text();
		expect(page).toContain("Last seen an hour ago · used 2 of the last 7 days · 1 PC on 0.1.0-dev.8");
	});

	it("links the founder's account page to it, and no one else's", async () => {
		expect(await (await call("GET", "/account", await signedIn(CONTACT))).text()).toContain(`href="/admin"`);
		expect(await (await call("GET", "/account", await signedIn("friend@example.com"))).text()).not.toContain(`href="/admin"`);
	});
});

describe("inviting everyone waiting", () => {
	it("invites each for life and emails each their own password link, once", async () => {
		const { sent } = mailer();
		await waiting("one@example.com", "two@example.com");
		await env.DB.prepare("insert into waitlist (email, added_at) values ('old@example.com', ?)").bind(now()).run();
		await env.DB.prepare("insert into invites (email) values ('old@example.com')").run();
		const cookie = await signedIn(CONTACT);

		const response = await call("POST", "/admin/invite", cookie);

		expect(response.status).toBe(200);
		expect(await response.text()).toContain("Invited 2");
		expect(sent.map((mail) => mail.to).sort()).toEqual(["one@example.com", "two@example.com"]);
		const links = sent.map((mail) => /\/password\/([A-Za-z0-9_-]{43})/.exec(mail.text)?.[1]);
		expect(new Set(links).size).toBe(2);
		const people = await env.DB.prepare("select email, access_until from invites where email in ('one@example.com', 'two@example.com')").all();
		expect(people.results).toEqual(expect.arrayContaining([{ email: "one@example.com", access_until: null }, { email: "two@example.com", access_until: null }]));
		const mailings = await env.DB.prepare("select email, version, kind from mailings order by email").all();
		expect(mailings.results).toEqual([
			{ email: "one@example.com", version: "0.1.0-dev.7", kind: "invite" },
			{ email: "two@example.com", version: "0.1.0-dev.7", kind: "invite" },
		]);

		await call("POST", "/admin/invite", cookie);
		expect(sent).toHaveLength(2);
	});

	it("leaves someone whose email Resend refused waiting, and says why", async () => {
		const { sent } = mailer({ "two@example.com": "daily_quota_exceeded" });
		await waiting("one@example.com", "two@example.com");

		const page = await (await call("POST", "/admin/invite", await signedIn(CONTACT))).text();

		expect(sent.map((mail) => mail.to)).toEqual(["one@example.com"]);
		expect(page).toContain("two@example.com (daily_quota_exceeded)");
		expect(await invited()).toEqual(["one@example.com"]);
		const codes = await env.DB.prepare("select count(*) as count from codes where email = 'two@example.com'").first<{ count: number }>();
		expect(codes?.count).toBe(0);
	});

	it("invites nobody before a version is out", async () => {
		const { sent } = mailer();
		await env.DB.prepare("delete from releases").run();
		await waiting("one@example.com");

		const page = await (await call("POST", "/admin/invite", await signedIn(CONTACT))).text();

		expect(page).toContain("No version is out yet");
		expect(sent).toHaveLength(0);
		expect(await invited()).toEqual([]);
	});
});
