import { env } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";
import worker from "../src/index";
import { encode } from "../src/jwt";
import { ANSWER_SECONDS, KEEP_SECONDS, LOG_LIMIT } from "../src/reports";

const TOKEN = "device-token-for-tests";

beforeEach(async () => {
	await env.DB.batch([env.DB.prepare("delete from reports"), env.DB.prepare("delete from devices"), env.DB.prepare("delete from invites")]);
	const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(TOKEN));
	await env.DB.batch([
		env.DB.prepare("insert into invites (email) values ('friend@gmail.com')"),
		env.DB.prepare("insert into devices (id, email, token_hash, name, created_at, seen_at) values ('pc-1', 'friend@gmail.com', ?, 'Desk PC', 0, 0)").bind(
			encode(new Uint8Array(digest)),
		),
	]);
});

function now(): number {
	return Math.floor(Date.now() / 1000);
}

function send(body: unknown, token: string | null = TOKEN): Promise<Response> {
	const headers: Record<string, string> = { "content-type": "application/json" };
	if (token) {
		headers.authorization = `Bearer ${token}`;
	}
	return worker.fetch(new Request("https://api.test/v1/report", { method: "POST", headers, body: JSON.stringify(body) }), env);
}

function page(path: string, fields?: Record<string, string>): Promise<Response> {
	if (!fields) {
		return worker.fetch(new Request(`https://api.test${path}`), env);
	}
	const body = new FormData();
	for (const [key, value] of Object.entries(fields)) {
		body.set(key, value);
	}
	return worker.fetch(new Request(`https://api.test${path}`, { method: "POST", body }), env);
}

async function stored(id: string): Promise<Record<string, unknown> | null> {
	return env.DB.prepare("select * from reports where id = ?").bind(id).first();
}

describe("crash reports", () => {
	it("keeps the log and the snapshot under the PC that sent them", async () => {
		const response = await send({ kind: "crash", version: "0.1.0", log: "0 session\n3989 crashed", dump: "TURNUA" });
		expect(response.status).toBe(201);
		const { id } = await response.json<{ id: string }>();
		const report = await stored(id);
		expect(report?.email).toBe("friend@gmail.com");
		expect(report?.device).toBe("pc-1");
		expect(report?.kind).toBe("crash");
		expect(report?.version).toBe("0.1.0");
		expect(report?.log).toBe("0 session\n3989 crashed");
		expect(report?.dump).toBe("TURNUA");
	});

	it("takes reports only from a signed-in PC", async () => {
		expect((await send({ kind: "crash" }, null)).status).toBe(401);
		expect((await send({ kind: "crash" }, "made-up")).status).toBe(401);
		await env.DB.prepare("delete from invites").run();
		expect((await send({ kind: "crash" })).status).toBe(401);
	});

	it("refuses an unknown kind and a log that is too long", async () => {
		expect((await send({ kind: "praise" })).status).toBe(400);
		expect((await send({ kind: "crash", log: "x".repeat(LOG_LIMIT + 1) })).status).toBe(413);
	});

	it("forgets reports after 90 days and unanswered feedback after a day", async () => {
		await env.DB.batch([
			env.DB.prepare("insert into reports (id, email, device, kind, created_at) values ('old', 'friend@gmail.com', 'pc-1', 'crash', ?)").bind(now() - KEEP_SECONDS - 60),
			env.DB.prepare("insert into reports (id, email, device, kind, created_at) values ('recent', 'friend@gmail.com', 'pc-1', 'crash', ?)").bind(now() - 3600),
			env.DB.prepare("insert into reports (id, email, device, kind, created_at) values ('abandoned', 'friend@gmail.com', 'pc-1', 'feedback', ?)").bind(now() - ANSWER_SECONDS - 60),
		]);
		await send({ kind: "crash" });
		expect(await stored("old")).toBeNull();
		expect(await stored("abandoned")).toBeNull();
		expect(await stored("recent")).not.toBeNull();
	});
});

describe("feedback", () => {
	async function started(): Promise<{ id: string; url: string }> {
		const response = await send({ kind: "feedback", version: "0.1.0", log: "the session log" });
		expect(response.status).toBe(201);
		return response.json<{ id: string; url: string }>();
	}

	it("gives a link to a page where the words are written", async () => {
		const { id, url } = await started();
		expect(url).toBe(`https://api.test/feedback/${id}`);
		const form = await page(`/feedback/${id}`);
		expect(form.status).toBe(200);
		expect(await form.text()).toContain('<textarea name="message"');
	});

	it("keeps the message with the log, once", async () => {
		const { id } = await started();
		const sent = await page(`/feedback/${id}`, { message: "  The marble vanished.  ", log: "on" });
		expect(sent.status).toBe(200);
		expect(await sent.text()).toContain("Your feedback reached us");
		const report = await stored(id);
		expect(report?.message).toBe("The marble vanished.");
		expect(report?.log).toBe("the session log");
		expect(report?.answered_at).not.toBeNull();
		expect((await page(`/feedback/${id}`, { message: "again" })).status).toBe(404);
		expect(await (await page(`/feedback/${id}`)).text()).toContain("Your feedback reached us");
	});

	it("drops the log when it is unticked", async () => {
		const { id } = await started();
		await page(`/feedback/${id}`, { message: "No log, please." });
		expect((await stored(id))?.log).toBe("");
	});

	it("asks for words when the message is empty", async () => {
		const { id } = await started();
		const sent = await page(`/feedback/${id}`, { message: "   " });
		expect(sent.status).toBe(400);
		expect(await sent.text()).toContain("Write a few words first.");
		expect((await stored(id))?.answered_at).toBeNull();
	});

	it("says a day-old or unknown link has expired", async () => {
		const { id } = await started();
		await env.DB.prepare("update reports set created_at = ? where id = ?").bind(now() - ANSWER_SECONDS - 60, id).run();
		expect((await page(`/feedback/${id}`)).status).toBe(404);
		expect((await page(`/feedback/${id}`, { message: "late" })).status).toBe(404);
		expect((await page(`/feedback/${crypto.randomUUID()}`)).status).toBe(404);
	});

	it("has no page for a crash report", async () => {
		const response = await send({ kind: "crash" });
		const { id } = await response.json<{ id: string }>();
		expect((await page(`/feedback/${id}`)).status).toBe(404);
	});
});
