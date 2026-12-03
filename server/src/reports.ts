import { expired, feedback, thanks } from "./pages";
import { html, reply } from "./respond";

export const LOG_LIMIT = 512 * 1024;
export const DUMP_LIMIT = 1_400_000;
export const KEEP_SECONDS = 90 * 24 * 3600;
export const ANSWER_SECONDS = 24 * 3600;
const MESSAGE_LIMIT = 10_000;
const VERSION_LIMIT = 32;
const KINDS = ["crash", "feedback"];

export interface Device {
	id: string;
	email: string;
}

export async function file(body: Record<string, unknown>, device: Device, db: D1Database, origin: string, now: number): Promise<Response> {
	const kind = body.kind;
	if (typeof kind !== "string" || !KINDS.includes(kind)) {
		return reply(400, "bad_request", "Send kind: crash or feedback.");
	}
	const log = text(body.log);
	if (log.length > LOG_LIMIT) {
		return reply(413, "too_large", "The log is too long to send.");
	}
	const dump = text(body.dump);
	if (dump.length > DUMP_LIMIT) {
		return reply(413, "too_large", "The crash snapshot is too large to send.");
	}
	const id = crypto.randomUUID();
	await db.batch([
		db.prepare("delete from reports where created_at < ?").bind(now - KEEP_SECONDS),
		db.prepare("delete from reports where kind = 'feedback' and answered_at is null and created_at < ?").bind(now - ANSWER_SECONDS),
		db.prepare("insert into reports (id, email, device, kind, version, log, dump, created_at) values (?, ?, ?, ?, ?, ?, ?, ?)").bind(
			id,
			device.email,
			device.id,
			kind,
			text(body.version).slice(0, VERSION_LIMIT),
			log,
			dump,
			now,
		),
	]);
	if (kind === "feedback") {
		return Response.json({ id, url: `${origin}/feedback/${id}` }, { status: 201 });
	}
	return Response.json({ id }, { status: 201 });
}

export async function form(id: string, db: D1Database, now: number): Promise<Response> {
	const report = await open(id, db, now);
	if (!report) {
		return html(expired, 404);
	}
	if (report.answered_at !== null) {
		return html(thanks);
	}
	return html(feedback(""));
}

export async function answer(id: string, request: Request, db: D1Database, now: number): Promise<Response> {
	const fields = await request.formData().catch(() => new FormData());
	const message = text(fields.get("message")).trim();
	if (message.length === 0) {
		return html(feedback("Write a few words first."), 400);
	}
	const keep = fields.get("log") === "on";
	const done = await db
		.prepare(
			"update reports set message = ?, answered_at = ?, log = case when ? then log else '' end where id = ? and kind = 'feedback' and answered_at is null and created_at >= ?",
		)
		.bind(message.slice(0, MESSAGE_LIMIT), now, keep ? 1 : 0, id, now - ANSWER_SECONDS)
		.run();
	if (done.meta.changes === 0) {
		return html(expired, 404);
	}
	return html(thanks);
}

async function open(id: string, db: D1Database, now: number): Promise<{ answered_at: number | null } | null> {
	return db
		.prepare("select answered_at from reports where id = ? and kind = 'feedback' and created_at >= ?")
		.bind(id, now - ANSWER_SECONDS)
		.first<{ answered_at: number | null }>();
}

function text(value: unknown): string {
	if (typeof value !== "string") {
		return "";
	}
	return value;
}
