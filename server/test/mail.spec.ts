import { env } from "cloudflare:test";
import { beforeEach, describe, expect, it, vi } from "vitest";
import worker from "../src/index";
import { sha256 } from "../src/jwt";
import { compose, headlines, SHOWN } from "../src/mail";
import { CONTACT } from "../src/pages";
import { due, GAP, LAPSED_AFTER, NEW_AFTER, NUDGES, Person, SETUP_URL } from "../src/release";

const ORIGIN = "https://api.test";
const DAY = 24 * 3600;
const NOTES = `### Added

- Game mode. While a game is fullscreen, Marbles rests.
- A Feedback marble, just a speech-bubble icon on the taskbar. Click it and write.
  - A sub-point that is not a headline.

### Fixed

- \`marbles-cli state\` says which marbles went round. More words here.`;

interface Sent {
	from: string;
	reply_to: string;
	to: string;
	subject: string;
	html: string;
	text: string;
	headers: Record<string, string>;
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

function announce(body: Record<string, unknown>, key: string = env.RELEASE_KEY): Promise<Response> {
	return worker.fetch(
		new Request(`${ORIGIN}/v1/release`, {
			method: "POST",
			headers: { "content-type": "application/json", authorization: `Bearer ${key}` },
			body: JSON.stringify(body),
		}),
		env,
	);
}

function get(path: string, init: RequestInit = {}): Promise<Response> {
	return worker.fetch(new Request(`${ORIGIN}${path}`, { redirect: "manual", ...init }), env);
}

async function invite(email: string, added: number, seen: number | null, password = ""): Promise<void> {
	await env.DB.prepare("insert into invites (email, added_at, seen_at, password) values (?, ?, ?, ?)").bind(email, added, seen, password).run();
}

function person(fields: Partial<Person>): Person {
	return { email: "friend@gmail.com", added_at: 0, seen_at: null, password: "", mail_token: null, last_mailed: null, nudges: 0, ...fields };
}

beforeEach(async () => {
	await env.DB.batch(["invites", "devices", "codes", "releases", "mailings"].map((table) => env.DB.prepare(`delete from ${table}`)));
});

describe("release headlines", () => {
	it("take the first sentence of each change and skip headings and sub-points", () => {
		expect(headlines(NOTES)).toEqual([
			"Game mode. While a game is fullscreen, Marbles rests.",
			"A Feedback marble, just a speech-bubble icon on the taskbar.",
			"`marbles-cli state` says which marbles went round.",
		]);
	});

	it("are only the highlights when a release has them", () => {
		expect(headlines(["### Highlights", "", "- A new weather marble.", "", NOTES].join(String.fromCharCode(10)))).toEqual(["A new weather marble."]);
	});

	it("cut a long first sentence at a word, with an ellipsis", () => {
		const [line] = headlines(`- ${"word ".repeat(60)}end.`);
		expect(line.length).toBeLessThanOrEqual(160);
		expect(line.endsWith("word…")).toBe(true);
	});
});

describe("who gets a release email", () => {
	const at = 1_000 * DAY;

	it("someone invited a while ago who never signed in gets the new-tester email", () => {
		expect(due(person({ added_at: at - NEW_AFTER - 1 }), at)).toBe("new");
	});

	it("someone invited in the last days gets nothing yet", () => {
		expect(due(person({ added_at: at - NEW_AFTER + 60 }), at)).toBeNull();
	});

	it("someone whose Marbles hasn't run for two weeks gets the welcome-back email", () => {
		expect(due(person({ seen_at: at - LAPSED_AFTER - 1 }), at)).toBe("back");
	});

	it("someone using Marbles gets nothing", () => {
		expect(due(person({ seen_at: at - DAY }), at)).toBeNull();
	});

	it("nobody gets two emails within a month", () => {
		expect(due(person({ seen_at: at - 60 * DAY, last_mailed: at - GAP + DAY }), at)).toBeNull();
		expect(due(person({ seen_at: at - 60 * DAY, last_mailed: at - GAP - DAY }), at)).toBe("back");
	});

	it("emails stop after three that went unanswered", () => {
		expect(due(person({ seen_at: at - 200 * DAY, nudges: NUDGES }), at)).toBeNull();
	});
});

describe("the email", () => {
	const base = { releases: [{ version: "0.3.0", notes: NOTES }], password: "", stop: `${ORIGIN}/mail/off/x`, origin: ORIGIN };

	it("walks a new tester through the install line, sign-in and the password link", () => {
		const mail = compose({ ...base, kind: "new", password: `${ORIGIN}/password/abc` });
		expect(mail.subject).toContain("0.3.0");
		expect(mail.html).toContain(`irm <a href="${ORIGIN}/install.ps1"`);
		expect(mail.html).not.toContain(`${ORIGIN}/download`);
		expect(mail.html).toContain(`href="${ORIGIN}/password/abc"`);
		expect(mail.html).toContain("Sign in to Marbles");
		expect(mail.text).toContain(`irm ${ORIGIN}/install.ps1 | iex`);
		expect(mail.text).toContain(`${ORIGIN}/password/abc`);
	});

	it("tells someone coming back that Marbles updates itself, with no steps", () => {
		const mail = compose({ ...base, kind: "back" });
		expect(mail.html).toContain("Updated to 0.3.0");
		expect(mail.html).not.toContain("/password/");
		expect(mail.text).not.toMatch(/^1\. /m);
	});

	it("lists at most six changes and links the rest", () => {
		const notes = Array.from({ length: SHOWN + 3 }, (_, index) => `- Change ${index}.`).join("\n");
		const mail = compose({ ...base, kind: "back", releases: [{ version: "0.3.0", notes }] });
		expect(mail.html).toContain("Change 5.");
		expect(mail.html).not.toContain("Change 6.");
		expect(mail.html).toContain("See all 9 changes");
		expect(mail.html).toContain(`${ORIGIN}/changelog#0.3.0`);
	});

	it("shows a release's highlights and links every change behind them", () => {
		const notes = ["### Highlights", "", "- A new weather marble.", "", "### Added", "", "- One.", "- Two.", "- Three."].join(String.fromCharCode(10));
		const mail = compose({ ...base, kind: "back", releases: [{ version: "0.3.0", notes }] });
		expect(mail.html).toContain("A new weather marble.");
		expect(mail.html).not.toContain("One.");
		expect(mail.html).toContain("See all 3 changes");
	});

	it("leaves out older releases without highlights once one has them", () => {
		const fresh = ["### Highlights", "", "- A new weather marble.", "", "### Added", "", "- One."].join(String.fromCharCode(10));
		const mail = compose({ ...base, kind: "back", releases: [{ version: "0.3.0", notes: fresh }, { version: "0.2.0", notes: "- An old change." }] });
		expect(mail.html).toContain("A new weather marble.");
		expect(mail.html).not.toContain("An old change.");
		expect(mail.html).toContain("See all 2 changes");
	});

	it("escapes what the release notes say", () => {
		const mail = compose({ ...base, kind: "back", releases: [{ version: "0.3.0", notes: "- A <script>alert(1)</script> change." }] });
		expect(mail.html).not.toContain("<script>");
		expect(mail.html).toContain("&lt;script&gt;");
	});

	it("invites a tester to a develop build as an alpha, with their password link and a feedback ask", () => {
		const mail = compose({ ...base, kind: "invite", releases: [{ version: "0.4.0-dev.2", notes: NOTES }], password: `${ORIGIN}/password/abc` });
		expect(mail.subject).toContain("alpha");
		expect(mail.subject).toContain("0.4.0-dev.2");
		for (const body of [mail.html, mail.text]) {
			expect(body).toContain("develop alpha");
			expect(body).toContain(`${ORIGIN}/password/abc`);
			expect(body).toContain(`${ORIGIN}/install.ps1`);
			expect(body).not.toContain(`${ORIGIN}/download`);
			expect(body).toContain("Send feedback");
			expect(body).toContain("What's in this build");
		}
	});

	it("doesn't call an invite to a stable build an alpha", () => {
		const mail = compose({ ...base, kind: "invite", password: `${ORIGIN}/password/abc` });
		expect(mail.subject).not.toContain("alpha");
		expect(mail.html).not.toContain("alpha");
	});

	it("carries the stop link in the footer of every kind", () => {
		for (const kind of ["new", "back", "invite"] as const) {
			const mail = compose({ ...base, kind });
			expect(mail.html).toContain(`href="${ORIGIN}/mail/off/x"`);
			expect(mail.text).toContain(`Stop these emails: ${ORIGIN}/mail/off/x`);
		}
	});
});

describe("announcing a release", () => {
	it("refuses a call without the release key", async () => {
		const { sent } = mailer();
		const response = await announce({ version: "0.3.0", notes: NOTES }, "wrong");
		expect(response.status).toBe(401);
		expect(sent).toHaveLength(0);
	});

	it("refuses a version that isn't X.Y.Z", async () => {
		mailer();
		expect((await announce({ version: "Unreleased", notes: NOTES })).status).toBe(400);
	});

	it("emails only the people it is due for, once per version", async () => {
		const at = now();
		await invite("new@gmail.com", at - 10 * DAY, null);
		await invite("back@gmail.com", at - 90 * DAY, at - 30 * DAY, "salt.hash");
		await invite("busy@gmail.com", at - 90 * DAY, at - DAY);
		await invite("fresh@gmail.com", at - DAY, null);
		const { sent } = mailer();
		const response = await announce({ version: "0.3.0", notes: NOTES });
		expect(response.status).toBe(200);
		expect(sent.map((message) => message.to).sort()).toEqual(["back@gmail.com", "new@gmail.com"]);
		const again = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		expect(again.sent).toHaveLength(0);
	});

	it("skips anyone whose access has ended", async () => {
		const at = now();
		await invite("gone@gmail.com", at - 90 * DAY, at - 30 * DAY);
		await env.DB.prepare("update invites set access_until = ?").bind(at - DAY).run();
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		expect(sent).toHaveLength(0);
	});

	it("gives a new tester without a password a link that sets one", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		const link = /\/password\/([A-Za-z0-9_-]{43})/.exec(sent[0].text);
		expect(link).not.toBeNull();
		expect((await get(`/password/${link?.[1]}`)).status).toBe(200);
	});

	it("sends through Resend from Marbles, with replies going to the founder", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		const [url, init] = vi.mocked(fetch).mock.lastCall ?? [];
		expect(String(url)).toBe("https://api.resend.com/emails");
		expect(new Headers(init?.headers).get("authorization")).toBe(`Bearer ${env.RESEND_API_KEY}`);
		expect(sent[0].from).toBe("Marbles <hello@marbles.bar>");
		expect(sent[0].reply_to).toBe(CONTACT);
	});

	it("sends a one-click stop header that points at the stop link", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		expect(sent[0].headers["List-Unsubscribe-Post"]).toBe("List-Unsubscribe=One-Click");
		expect(sent[0].headers["List-Unsubscribe"]).toMatch(new RegExp(`^<${ORIGIN}/mail/off/[A-Za-z0-9_-]{22}>$`));
	});

	it("reports a refused send and tries that person again next time", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const refused = mailer({ "new@gmail.com": "daily_quota_exceeded" });
		const body = await (await announce({ version: "0.3.0", notes: NOTES })).json<{ failed: { error: string }[] }>();
		expect(body.failed).toEqual([{ email: "new@gmail.com", error: "daily_quota_exceeded" }]);
		const retry = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		expect(retry.sent).toHaveLength(1);
	});

	it("shows who would get it and both emails on a dry run, sending and keeping nothing", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const { sent } = mailer();
		const body = await (await announce({ version: "0.3.0", notes: NOTES, dry: true })).json<{
			audience: { email: string; kind: string }[];
			previews: { kind: string; html: string }[];
		}>();
		expect(body.audience).toEqual([{ email: "new@gmail.com", kind: "new" }]);
		expect(body.previews.map((preview) => preview.kind)).toEqual(["new", "back"]);
		expect(sent).toHaveLength(0);
		const kept = await env.DB.prepare("select (select count(*) from releases) + (select count(*) from mailings) as n").first<{ n: number }>();
		expect(kept?.n).toBe(0);
	});

	it("sends a test to one invited address without counting it", async () => {
		await invite("me@gmail.com", now(), now());
		const { sent } = mailer();
		expect((await announce({ version: "0.3.0", notes: NOTES, to: "Me@Gmail.com" })).status).toBe(200);
		expect(sent.map((message) => message.to)).toEqual(["me@gmail.com"]);
		const mailings = await env.DB.prepare("select count(*) as n from mailings").first<{ n: number }>();
		expect(mailings?.n).toBe(0);
	});

	it("invites every tester whose access runs, once per version, each with their own password link", async () => {
		const at = now();
		await invite("busy@gmail.com", at - 90 * DAY, at - DAY, "salt.hash");
		await invite("fresh@gmail.com", at - DAY, null);
		await invite("gone@gmail.com", at - 90 * DAY, at - 30 * DAY);
		await invite("off@gmail.com", at - 90 * DAY, null);
		await env.DB.prepare("update invites set access_until = ? where email = 'gone@gmail.com'").bind(at - DAY).run();
		await env.DB.prepare("update invites set mail_off = 1 where email = 'off@gmail.com'").run();
		const { sent } = mailer();
		const response = await announce({ version: "0.4.0-dev.1", notes: NOTES, kind: "invite" });
		expect(response.status).toBe(200);
		expect(sent.map((message) => message.to).sort()).toEqual(["busy@gmail.com", "fresh@gmail.com"]);
		const links = sent.map((message) => /\/password\/([A-Za-z0-9_-]{43})/.exec(message.text)?.[1]);
		expect(new Set(links).size).toBe(2);
		for (const link of links) {
			expect((await get(`/password/${link}`)).status).toBe(200);
		}
		const again = mailer();
		await announce({ version: "0.4.0-dev.1", notes: NOTES, kind: "invite" });
		expect(again.sent).toHaveLength(0);
	});

	it("shows an invited tester the biggest changes of every version so far, newest first", async () => {
		await env.DB.prepare("insert into releases (version, notes, published_at) values ('0.4.0-dev.1', '- Older change.', ?)").bind(now() - DAY).run();
		await invite("new@gmail.com", now() - 10 * DAY, null);
		const { sent } = mailer();
		await announce({ version: "0.4.0-dev.2", notes: "- Newest change.", kind: "invite" });
		const text = sent[0].text;
		expect(text).toContain("Newest change.");
		expect(text).toContain("Older change.");
		expect(text.indexOf("Newest change.")).toBeLessThan(text.indexOf("Older change."));
	});

	it("leaves an invited tester out of the next release email for a month", async () => {
		await invite("new@gmail.com", now() - 10 * DAY, null);
		mailer();
		await announce({ version: "0.4.0-dev.1", notes: NOTES, kind: "invite" });
		const next = mailer();
		await announce({ version: "0.4.0-dev.2", notes: NOTES });
		expect(next.sent).toHaveLength(0);
	});

	it("refuses a kind it doesn't know", async () => {
		const { sent } = mailer();
		await invite("new@gmail.com", now() - 10 * DAY, null);
		expect((await announce({ version: "0.3.0", notes: NOTES, kind: "everyone" })).status).toBe(400);
		expect(sent).toHaveLength(0);
	});

	it("previews only the invite on an invite dry run", async () => {
		await invite("busy@gmail.com", now() - 90 * DAY, now() - DAY);
		const { sent } = mailer();
		const body = await (await announce({ version: "0.4.0-dev.1", notes: NOTES, kind: "invite", dry: true })).json<{
			audience: { email: string; kind: string }[];
			previews: { kind: string }[];
		}>();
		expect(body.audience).toEqual([{ email: "busy@gmail.com", kind: "invite" }]);
		expect(body.previews.map((preview) => preview.kind)).toEqual(["invite"]);
		expect(sent).toHaveLength(0);
	});

	it("tells someone coming back about every version since Marbles last ran", async () => {
		const at = now();
		await env.DB.prepare("insert into releases (version, notes, published_at) values ('0.2.0', '- Older change.', ?), ('0.1.0', '- Ancient change.', ?)")
			.bind(at - 10 * DAY, at - 60 * DAY)
			.run();
		await invite("back@gmail.com", at - 90 * DAY, at - 30 * DAY);
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		expect(sent[0].text).toContain("Older change.");
		expect(sent[0].text).not.toContain("Ancient change.");
		expect(sent[0].text).toContain("What's new since you last used Marbles");
	});
});

describe("stopping the emails", () => {
	async function token(): Promise<string> {
		await invite("back@gmail.com", now() - 90 * DAY, now() - 30 * DAY);
		const { sent } = mailer();
		await announce({ version: "0.3.0", notes: NOTES });
		return /\/mail\/off\/([A-Za-z0-9_-]{22})/.exec(sent[0].text)?.[1] ?? "";
	}

	it("asks before stopping, so a link checker can't stop them", async () => {
		const response = await get(`/mail/off/${await token()}`);
		expect(response.status).toBe(200);
		expect(await response.text()).toContain("back@gmail.com");
		const row = await env.DB.prepare("select mail_off from invites").first<{ mail_off: number }>();
		expect(row?.mail_off).toBe(0);
	});

	it("stops them for good with one click from the mail app", async () => {
		const stop = await token();
		const response = await get(`/mail/off/${stop}`, { method: "POST", body: "List-Unsubscribe=One-Click" });
		expect(response.status).toBe(200);
		await env.DB.prepare("delete from mailings").run();
		const { sent } = mailer();
		await announce({ version: "0.4.0", notes: NOTES });
		expect(sent).toHaveLength(0);
	});

	it("says a broken link doesn't work", async () => {
		expect((await get(`/mail/off/${"a".repeat(22)}`)).status).toBe(404);
	});
});

describe("using Marbles", () => {
	it("counts each 6-hour check as the person using it", async () => {
		await invite("friend@gmail.com", now() - 90 * DAY, null);
		await env.DB.prepare("insert into devices (id, email, token_hash, created_at, seen_at) values ('d1', 'friend@gmail.com', ?, 0, 0)")
			.bind(await sha256("device-token"))
			.run();
		const response = await get("/v1/pass", { method: "POST", headers: { authorization: "Bearer device-token" } });
		expect(response.status).toBe(200);
		const row = await env.DB.prepare("select seen_at from invites").first<{ seen_at: number }>();
		expect(row?.seen_at).toBeGreaterThan(now() - 60);
	});
});

describe("download", () => {
	it("sends the browser straight to the latest installer", async () => {
		const response = await get("/download");
		expect(response.status).toBe(302);
		expect(response.headers.get("location")).toBe(SETUP_URL);
	});

	it("serves the Marbles mark as a PNG for emails", async () => {
		const response = await get("/mark.png");
		expect(response.headers.get("content-type")).toBe("image/png");
		const bytes = new Uint8Array(await response.arrayBuffer());
		expect([...bytes.slice(1, 4)]).toEqual([0x50, 0x4e, 0x47]);
	});
});
