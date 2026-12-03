import { env } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";
import worker from "../src/index";
import { encode } from "../src/jwt";
import { KEEP_SECONDS, LOG_LIMIT, MESSAGE_LIMIT, SETUP_LIMIT } from "../src/reports";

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

	it("forgets reports after 90 days", async () => {
		await env.DB.batch([
			env.DB.prepare("insert into reports (id, email, device, kind, created_at) values ('old', 'friend@gmail.com', 'pc-1', 'crash', ?)").bind(now() - KEEP_SECONDS - 60),
			env.DB.prepare("insert into reports (id, email, device, kind, created_at) values ('recent', 'friend@gmail.com', 'pc-1', 'feedback', ?)").bind(now() - 3600),
		]);
		await send({ kind: "crash" });
		expect(await stored("old")).toBeNull();
		expect(await stored("recent")).not.toBeNull();
	});
});

describe("feedback", () => {
	const SETUP = { version: "0.3.0-dev.4", windows: { build: "26100.2605" }, lanes: [["claude"], ["feedback"]] };

	it("keeps the message, the setup and the log in one go", async () => {
		const response = await send({ kind: "feedback", version: "0.3.0-dev.4", message: "  The marble vanished.  ", log: "the session log", setup: SETUP });
		expect(response.status).toBe(201);
		const { id } = await response.json<{ id: string }>();
		const report = await stored(id);
		expect(report?.kind).toBe("feedback");
		expect(report?.email).toBe("friend@gmail.com");
		expect(report?.message).toBe("The marble vanished.");
		expect(report?.log).toBe("the session log");
		expect(report?.dump).toBe("");
		expect(JSON.parse(String(report?.setup))).toEqual(SETUP);
	});

	it("carries a crash snapshot only when the PC sends one", async () => {
		const response = await send({ kind: "feedback", message: "It crashed when I dragged it.", dump: "TURNUA", setup: SETUP });
		const { id } = await response.json<{ id: string }>();
		expect((await stored(id))?.dump).toBe("TURNUA");
	});

	it("asks for words when the message is empty", async () => {
		const response = await send({ kind: "feedback", message: "   ", setup: SETUP });
		expect(response.status).toBe(400);
		expect((await response.json<{ message: string }>()).message).toBe("Write a few words first.");
		expect((await env.DB.prepare("select count(*) as count from reports").first<{ count: number }>())?.count).toBe(0);
	});

	it("refuses a message or a setup that is too long", async () => {
		expect((await send({ kind: "feedback", message: "x".repeat(MESSAGE_LIMIT + 1) })).status).toBe(413);
		expect((await send({ kind: "feedback", message: "ok", setup: { pad: "x".repeat(SETUP_LIMIT) } })).status).toBe(413);
	});

	it("keeps no setup that is not an object", async () => {
		const response = await send({ kind: "feedback", message: "ok", setup: "free text" });
		const { id } = await response.json<{ id: string }>();
		expect((await stored(id))?.setup).toBe("");
	});

	it("has no page in the browser anymore", async () => {
		const response = await send({ kind: "feedback", message: "ok" });
		const { id } = await response.json<{ id: string }>();
		expect((await worker.fetch(new Request(`https://api.test/feedback/${id}`), env)).status).toBe(404);
	});
});
