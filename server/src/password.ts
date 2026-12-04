import { encode, sha256 } from "./jwt";
import { brokenSignIn, linkExpired, Loopback, passwordForm, passwordSet, signInForm } from "./pages";
import { html } from "./respond";

export const CODE_SECONDS = 5 * 60;
export const TRIES = 10;
export const LOCK_SECONDS = 15 * 60;
const LOOPBACK = /^http:\/\/127\.0\.0\.1:\d{1,5}$/;
export const TOKEN = /^[A-Za-z0-9_-]{43}$/;
const STATE = /^[A-Za-z0-9_-]{1,64}$/;
export const EMAIL_LIMIT = 254;
export const MISMATCH = "That email and password don't match. Forgot it, or never set one? Pick Forgot your password below.";
export const LOCKED = `Too many wrong passwords. Wait ${LOCK_SECONDS / 60} minutes, then try again.`;
export const BROKEN_FORM = "Something went wrong on this page. Reload it and try again.";

export type Check = "match" | "mismatch" | "locked";

interface Account {
	password: string;
	failed: number;
	failed_at: number;
}

interface Setup {
	hash: string;
	email: string;
}

export function signInPage(url: URL): Response {
	const to = loopback((name) => url.searchParams.get(name));
	if (!to) {
		return html(brokenSignIn, 400);
	}
	return html(signInForm(to, "", ""));
}

export async function signInWithPassword(request: Request, db: D1Database, now: number): Promise<Response> {
	const fields = await request.formData().catch(() => new FormData());
	const to = loopback((name) => fields.get(name));
	if (!to) {
		return html(brokenSignIn, 400);
	}
	const email = text(fields.get("email")).trim().toLowerCase().slice(0, EMAIL_LIMIT);
	const key = matching(fields.get("key"), TOKEN);
	if (key === null) {
		return html(signInForm(to, email, BROKEN_FORM), 400);
	}
	const checked = await check(email, key, db, now);
	if (checked === "locked") {
		return html(signInForm(to, email, LOCKED), 429);
	}
	if (checked === "mismatch") {
		return html(signInForm(to, email, MISMATCH), 401);
	}
	const code = encode(crypto.getRandomValues(new Uint8Array(32)));
	await db.batch([
		db.prepare("delete from codes where expires_at < ?").bind(now),
		db
			.prepare("insert into codes (hash, kind, email, challenge, expires_at) values (?, 'signin', ?, ?, ?)")
			.bind(await sha256(code), email, to.challenge, now + CODE_SECONDS),
	]);
	const query = new URLSearchParams({ code, state: to.state });
	return new Response(null, { status: 303, headers: { location: `${to.redirect}/?${query}` } });
}

export async function check(email: string, key: string, db: D1Database, now: number): Promise<Check> {
	const account = await db.prepare("select password, failed, failed_at from invites where email = ?").bind(email).first<Account>();
	if (!account) {
		return "mismatch";
	}
	if (locked(account, now)) {
		return "locked";
	}
	if (!(await matches(account.password, key))) {
		await db
			.prepare("update invites set failed = case when failed_at + ? < ? then 1 else failed + 1 end, failed_at = ? where email = ?")
			.bind(LOCK_SECONDS, now, now, email)
			.run();
		return "mismatch";
	}
	if (account.failed > 0) {
		await db.prepare("update invites set failed = 0 where email = ?").bind(email).run();
	}
	return "match";
}

export async function redeem(code: string, verifier: unknown, db: D1Database, now: number): Promise<string | null> {
	if (typeof verifier !== "string") {
		return null;
	}
	const found = await db
		.prepare("delete from codes where hash = ? and kind = 'signin' returning email, challenge, expires_at")
		.bind(await sha256(code))
		.first<{ email: string; challenge: string; expires_at: number }>();
	if (!found) {
		return null;
	}
	if (found.expires_at < now) {
		return null;
	}
	if ((await sha256(verifier)) !== found.challenge) {
		return null;
	}
	return found.email;
}

export async function passwordPage(token: string, db: D1Database, now: number): Promise<Response> {
	const setup = await find(token, db, now);
	if (!setup) {
		return html(linkExpired, 404);
	}
	return html(passwordForm(setup.email, ""));
}

export async function setPassword(token: string, request: Request, db: D1Database, now: number): Promise<Response> {
	const setup = await find(token, db, now);
	if (!setup) {
		return html(linkExpired, 404);
	}
	const fields = await request.formData().catch(() => new FormData());
	const key = matching(fields.get("key"), TOKEN);
	if (key === null) {
		return html(passwordForm(setup.email, BROKEN_FORM), 400);
	}
	const [, updated] = await db.batch([
		db.prepare("delete from codes where hash = ?").bind(setup.hash),
		db.prepare("update invites set password = ?, failed = 0 where email = ?").bind(await seal(key), setup.email),
	]);
	if (updated.meta.changes === 0) {
		return html(linkExpired, 404);
	}
	return html(passwordSet(setup.email));
}

async function find(token: string, db: D1Database, now: number): Promise<Setup | null> {
	const hash = await sha256(token);
	const found = await db
		.prepare("select email from codes where hash = ? and kind = 'setup' and expires_at >= ?")
		.bind(hash, now)
		.first<{ email: string }>();
	if (!found) {
		return null;
	}
	return { hash, email: found.email };
}

export async function seal(key: string): Promise<string> {
	const salt = encode(crypto.getRandomValues(new Uint8Array(16)));
	return `${salt}.${await sha256(`${salt}.${key}`)}`;
}

async function matches(stored: string, key: string): Promise<boolean> {
	const [salt, hash] = stored.split(".");
	if (!hash) {
		return false;
	}
	return (await sha256(`${salt}.${key}`)) === hash;
}

function locked(account: Account, now: number): boolean {
	if (account.failed < TRIES) {
		return false;
	}
	return account.failed_at + LOCK_SECONDS > now;
}

function loopback(get: (name: string) => unknown): Loopback | null {
	const redirect = matching(get("redirect"), LOOPBACK);
	const challenge = matching(get("challenge"), TOKEN);
	const state = matching(get("state"), STATE);
	if (redirect === null) {
		return null;
	}
	if (challenge === null) {
		return null;
	}
	if (state === null) {
		return null;
	}
	return { redirect, challenge, state };
}

export function matching(value: unknown, pattern: RegExp): string | null {
	if (typeof value !== "string") {
		return null;
	}
	if (!pattern.test(value)) {
		return null;
	}
	return value;
}

export function text(value: unknown): string {
	if (typeof value !== "string") {
		return "";
	}
	return value;
}
