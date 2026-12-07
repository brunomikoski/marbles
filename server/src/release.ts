import { encode, sha256 } from "./jwt";
import { compose, Kind, Release } from "./mail";
import { mailLinkBroken, mailOff, mailStopped } from "./pages";
import { send } from "./resend";
import { html, reply } from "./respond";

export const SETUP_URL = "https://github.com/brunomikoski/marbles-releases/releases/latest/download/Marbles-win-Setup.exe";
export const OFF = /^\/mail\/off\/([A-Za-z0-9_-]{22})$/;
const DAY = 24 * 3600;
export const NEW_AFTER = 3 * DAY;
export const LAPSED_AFTER = 14 * DAY;
export const GAP = 30 * DAY;
export const NUDGES = 3;
const LINK_SECONDS = 7 * DAY;
const NOTES_LIMIT = 100_000;
export const INVITE_BATCH = 40;
export const VERSION = /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/;

export interface Person {
	email: string;
	added_at: number;
	seen_at: number | null;
	password: string;
	mail_token: string | null;
	last_mailed: number | null;
	nudges: number;
}

export interface Invited {
	sent: string[];
	failed: { email: string; error: string }[];
	released: boolean;
}

interface Stored extends Release {
	published_at: number;
}

interface Run {
	version: string;
	invite: boolean;
	history: Stored[];
	db: D1Database;
	key: string | undefined;
	now: number;
	origin: string;
}

const PEOPLE = `select invites.email as email, invites.added_at as added_at, invites.seen_at as seen_at, invites.password as password, invites.mail_token as mail_token,
(select max(sent_at) from mailings where mailings.email = invites.email) as last_mailed,
(select count(*) from mailings where mailings.email = invites.email and mailings.sent_at > coalesce(invites.seen_at, invites.added_at)) as nudges
from invites`;

export async function announce(body: Record<string, unknown>, db: D1Database, key: string | undefined, now: number, origin: string): Promise<Response> {
	const version = body.version;
	if (typeof version !== "string" || !VERSION.test(version)) {
		return reply(400, "bad_request", "Send version as X.Y.Z.");
	}
	const notes = body.notes;
	if (typeof notes !== "string" || notes.trim().length === 0) {
		return reply(400, "bad_request", "Send the version's release notes as notes.");
	}
	if (notes.length > NOTES_LIMIT) {
		return reply(413, "too_large", "The release notes are too long.");
	}
	if (body.kind !== undefined && body.kind !== "invite") {
		return reply(400, "bad_request", "Send kind as invite, or leave it out.");
	}
	const older = await db
		.prepare("select version, notes, published_at from releases where version != ? order by published_at desc")
		.bind(version)
		.all<Stored>();
	const run: Run = {
		version,
		invite: body.kind === "invite",
		history: [{ version, notes, published_at: now }, ...older.results],
		db,
		key,
		now,
		origin,
	};
	if (body.dry === true) {
		return preview(run);
	}
	if (typeof body.to === "string") {
		return tryOne(body.to.trim().toLowerCase(), run);
	}
	await db
		.prepare("insert into releases (version, notes, published_at) values (?, ?, ?) on conflict (version) do update set notes = excluded.notes")
		.bind(version, notes, now)
		.run();
	const sent: string[] = [];
	const failed: { email: string; error: string }[] = [];
	for (const [person, kind] of await audience(run)) {
		const error = await deliver(person, kind, run);
		if (error) {
			failed.push({ email: person.email, error });
			continue;
		}
		await db
			.prepare("insert into mailings (email, version, kind, sent_at) values (?, ?, ?, ?)")
			.bind(person.email, version, kind, now)
			.run();
		sent.push(person.email);
	}
	return Response.json({ version, sent, failed });
}

export async function inviteWaiting(db: D1Database, key: string | undefined, now: number, origin: string): Promise<Invited> {
	const history = await db.prepare("select version, notes, published_at from releases order by published_at desc").all<Stored>();
	if (history.results.length === 0) {
		return { sent: [], failed: [], released: false };
	}
	const run: Run = { version: history.results[0].version, invite: true, history: history.results, db, key, now, origin };
	const waiting = await db
		.prepare(`select email from waitlist where not exists (select 1 from invites where invites.email = waitlist.email) order by added_at limit ${INVITE_BATCH}`)
		.all<{ email: string }>();
	const sent: string[] = [];
	const failed: { email: string; error: string }[] = [];
	for (const { email } of waiting.results) {
		const person = await db
			.prepare(
				"insert into invites (email, added_at) values (?, ?) on conflict (email) do nothing returning email, added_at, seen_at, password, mail_token, null as last_mailed, 0 as nudges",
			)
			.bind(email, now)
			.first<Person>();
		if (!person) {
			continue;
		}
		const error = await deliver(person, "invite", run);
		if (error) {
			await db.batch([db.prepare("delete from codes where email = ?").bind(email), db.prepare("delete from invites where email = ?").bind(email)]);
			failed.push({ email, error });
			continue;
		}
		await db.prepare("insert into mailings (email, version, kind, sent_at) values (?, ?, 'invite', ?)").bind(email, run.version, now).run();
		sent.push(email);
	}
	return { sent, failed, released: true };
}

export function due(person: Person, now: number): Kind | null {
	if (person.last_mailed !== null && person.last_mailed > now - GAP) {
		return null;
	}
	if (person.nudges >= NUDGES) {
		return null;
	}
	if (person.seen_at === null) {
		return fresh(person, now);
	}
	if (person.seen_at > now - LAPSED_AFTER) {
		return null;
	}
	return "back";
}

function fresh(person: Person, now: number): Kind | null {
	if (person.added_at > now - NEW_AFTER) {
		return null;
	}
	return "new";
}

async function audience(run: Run): Promise<[Person, Kind][]> {
	const people = await run.db
		.prepare(
			`${PEOPLE} where invites.mail_off = 0 and (invites.access_until is null or invites.access_until > ?) and not exists (select 1 from mailings where mailings.email = invites.email and mailings.version = ?) order by invites.email`,
		)
		.bind(run.now, run.version)
		.all<Person>();
	const picked: [Person, Kind][] = [];
	for (const person of people.results) {
		if (run.invite) {
			picked.push([person, "invite"]);
			continue;
		}
		const kind = due(person, run.now);
		if (kind) {
			picked.push([person, kind]);
		}
	}
	return picked;
}

async function preview(run: Run): Promise<Response> {
	const picked = await audience(run);
	let kinds: Kind[] = ["new", "back"];
	let releases: Release[] = [run.history[0]];
	if (run.invite) {
		kinds = ["invite"];
		releases = run.history;
	}
	const previews = kinds.map((kind) => ({
		kind,
		...compose({
			kind,
			releases,
			password: `${run.origin}/password/preview`,
			stop: `${run.origin}/mail/off/preview`,
			origin: run.origin,
		}),
	}));
	return Response.json({ version: run.version, audience: picked.map(([person, kind]) => ({ email: person.email, kind })), previews });
}

async function tryOne(email: string, run: Run): Promise<Response> {
	const person = await run.db.prepare(`${PEOPLE} where invites.email = ?`).bind(email).first<Person>();
	if (!person) {
		return reply(404, "not_invited", `${email} isn't invited, so it gets no Marbles email.`);
	}
	let kind: Kind = "back";
	if (person.seen_at === null) {
		kind = "new";
	}
	if (run.invite) {
		kind = "invite";
	}
	const error = await deliver(person, kind, run);
	if (error) {
		return reply(502, error, `Resend didn't send the email to ${email}: ${error}.`);
	}
	return Response.json({ version: run.version, sent: [email], failed: [] });
}

async function deliver(person: Person, kind: Kind, run: Run): Promise<string | null> {
	const stop = `${run.origin}/mail/off/${await mailToken(person, run.db)}`;
	let password = "";
	if (kind === "invite" || (kind === "new" && person.password === "")) {
		password = await setupLink(person.email, run.db, run.now, run.origin);
	}
	const letter = compose({ kind, releases: since(person, kind, run.history), password, stop, origin: run.origin });
	return send(run.key, {
		to: person.email,
		subject: letter.subject,
		html: letter.html,
		text: letter.text,
		headers: { "List-Unsubscribe": `<${stop}>`, "List-Unsubscribe-Post": "List-Unsubscribe=One-Click" },
	});
}

function since(person: Person, kind: Kind, history: Stored[]): Release[] {
	if (kind === "invite") {
		return history;
	}
	if (kind === "new") {
		return [history[0]];
	}
	const seen = person.seen_at ?? 0;
	return history.filter((release, index) => index === 0 || release.published_at > seen);
}

async function mailToken(person: Person, db: D1Database): Promise<string> {
	if (person.mail_token) {
		return person.mail_token;
	}
	const token = encode(crypto.getRandomValues(new Uint8Array(16)));
	await db.prepare("update invites set mail_token = ? where email = ?").bind(token, person.email).run();
	return token;
}

export async function setupLink(email: string, db: D1Database, now: number, origin: string): Promise<string> {
	const token = encode(crypto.getRandomValues(new Uint8Array(32)));
	await db
		.prepare("insert into codes (hash, kind, email, expires_at) values (?, 'setup', ?, ?)")
		.bind(await sha256(token), email, now + LINK_SECONDS)
		.run();
	return `${origin}/password/${token}`;
}

export async function stopPage(token: string, db: D1Database): Promise<Response> {
	const found = await db.prepare("select email from invites where mail_token = ?").bind(token).first<{ email: string }>();
	if (!found) {
		return html(mailLinkBroken, 404);
	}
	return html(mailOff(found.email));
}

export async function stop(token: string, db: D1Database): Promise<Response> {
	const done = await db.prepare("update invites set mail_off = 1 where mail_token = ?").bind(token).run();
	if (done.meta.changes === 0) {
		return html(mailLinkBroken, 404);
	}
	return html(mailStopped);
}
