import { reply } from "./respond";

export const LOG_LIMIT = 512 * 1024;
export const DUMP_LIMIT = 1_400_000;
export const SETUP_LIMIT = 32 * 1024;
export const MESSAGE_LIMIT = 2_000;
export const KEEP_SECONDS = 90 * 24 * 3600;
const VERSION_LIMIT = 32;
const KINDS = ["crash", "feedback"];

export interface Device {
	id: string;
	email: string;
}

export async function file(body: Record<string, unknown>, device: Device, db: D1Database, now: number): Promise<Response> {
	const kind = body.kind;
	if (typeof kind !== "string" || !KINDS.includes(kind)) {
		return reply(400, "bad_request", "Send kind: crash or feedback.");
	}
	const message = text(body.message).trim();
	if (kind === "feedback" && message.length === 0) {
		return reply(400, "empty", "Write a few words first.");
	}
	if (message.length > MESSAGE_LIMIT) {
		return reply(413, "too_large", "The message is too long to send.");
	}
	const log = text(body.log);
	if (log.length > LOG_LIMIT) {
		return reply(413, "too_large", "The log is too long to send.");
	}
	const dump = text(body.dump);
	if (dump.length > DUMP_LIMIT) {
		return reply(413, "too_large", "The crash snapshot is too large to send.");
	}
	const setup = json(body.setup);
	if (setup.length > SETUP_LIMIT) {
		return reply(413, "too_large", "The setup is too large to send.");
	}
	const id = crypto.randomUUID();
	await db.batch([
		db.prepare("delete from reports where created_at < ?").bind(now - KEEP_SECONDS),
		db
			.prepare("insert into reports (id, email, device, kind, version, message, log, dump, setup, created_at) values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
			.bind(id, device.email, device.id, kind, text(body.version).slice(0, VERSION_LIMIT), message, log, dump, setup, now),
	]);
	return Response.json({ id }, { status: 201 });
}

function text(value: unknown): string {
	if (typeof value !== "string") {
		return "";
	}
	return value;
}

function json(value: unknown): string {
	if (typeof value !== "object") {
		return "";
	}
	if (value === null) {
		return "";
	}
	return JSON.stringify(value);
}
