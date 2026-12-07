import { verify } from "./google";
import { check as checkmark } from "./guide";
import { EMAIL } from "./home";
import { encode, sha256 } from "./jwt";
import { reset } from "./mail";
import { CONTACT, derive, escape, guideLink, monitor, shell } from "./pages";
import { BROKEN_FORM, check, EMAIL_LIMIT, LOCKED, matching, MISMATCH, seal, text, TOKEN } from "./password";
import { setupLink } from "./release";
import { send } from "./resend";
import { html } from "./respond";

export const COOKIE = "__Host-account";
export const SESSION_SECONDS = 30 * 24 * 3600;
export const RESET_GAP = 10 * 60;
export const NOT_CURRENT = "That's not your current password.";
const CLEAR = `${COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax`;
const MINUTE = 60;
const HOUR = 3600;
const DAY = 24 * HOUR;
const GOOGLE_FAILED = "Google sign-in didn't go through. Try again.";
const OWNER = "select sessions.email from sessions join invites on invites.email = sessions.email where sessions.token_hash = ? and sessions.expires_at > ?";
const HOLDER =
	"select invites.email as email, invites.access_until as access_until, invites.mail_off as mail_off, invites.password != '' as has_password from sessions join invites on invites.email = sessions.email where sessions.token_hash = ? and sessions.expires_at > ?";
const PCS =
	"select devices.id as id, devices.name as name, devices.seen_at as seen_at from devices join sessions on sessions.email = devices.email where sessions.token_hash = ? and sessions.expires_at > ? order by devices.seen_at desc";

interface Holder {
	email: string;
	access_until: number | null;
	mail_off: number;
	has_password: number;
}

interface Pc {
	id: string;
	name: string;
	seen_at: number;
}

interface Change {
	error: string;
	done: string;
}

const CLOSED: Change = { error: "", done: "" };

const swap = `<script>
async function send(form) {
	const button = form.querySelector("button");
	const flip = form.querySelector("[role=switch]");
	let slide = 0;
	if (flip) {
		flip.setAttribute("aria-checked", String(flip.getAttribute("aria-checked") !== "true"));
		slide = 350;
	} else {
		button.disabled = true;
	}
	const settled = new Promise((done) => setTimeout(done, slide));
	try {
		const response = await fetch(form.action, { method: "POST", body: new URLSearchParams(new FormData(form)) });
		const next = new DOMParser().parseFromString(await response.text(), "text/html").getElementById("account");
		await settled;
		if (!next) {
			location.reload();
			return;
		}
		next.classList.add("swapped");
		const change = () => {
			document.getElementById("account").replaceWith(next);
			next.querySelector("[autofocus]")?.focus();
		};
		if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) {
			change();
			return;
		}
		document.startViewTransition(change);
	} catch {
		location.reload();
	}
}
document.addEventListener("submit", (event) => {
	const form = event.target.closest("form[data-swap]");
	if (!form) return;
	if (form.hasAttribute("data-derive")) return;
	event.preventDefault();
	send(form);
});
function reveal(details) {
	if (!details.open) return;
	if (details.contains(document.activeElement) && document.activeElement.tagName === "INPUT") return;
	details.querySelector("input:not([type=hidden]):not([hidden])")?.focus();
}
document.addEventListener("toggle", (event) => reveal(event.target), true);
// While the open transition starts, the panel is still content-visibility: hidden, so focus waits for its end.
document.addEventListener("transitionend", (event) => {
	if (event.target.tagName !== "DETAILS") return;
	reveal(event.target);
}, true);
</script>`;

export async function accountPage(request: Request, db: D1Database, clientId: string, now: number): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return page(signInView(clientId, "", ""));
	}
	const shown = await show(hash, db, now, CLOSED, 200);
	if (!shown) {
		return page(signInView(clientId, "", ""), 200, { "set-cookie": CLEAR });
	}
	return shown;
}

export async function signInToAccount(request: Request, db: D1Database, clientId: string, now: number): Promise<Response> {
	const fields = await form(request);
	const email = text(fields.get("email")).trim().toLowerCase().slice(0, EMAIL_LIMIT);
	const key = matching(fields.get("key"), TOKEN);
	if (key === null) {
		return page(signInView(clientId, email, BROKEN_FORM), 400);
	}
	const checked = await check(email, key, db, now);
	if (checked === "locked") {
		return page(signInView(clientId, email, LOCKED), 429);
	}
	if (checked === "mismatch") {
		return page(signInView(clientId, email, MISMATCH), 401);
	}
	return open(email, db, now);
}

export async function signInWithGoogle(request: Request, db: D1Database, clientId: string, now: number): Promise<Response> {
	const fields = await form(request);
	const credential = fields.get("credential");
	if (typeof credential !== "string") {
		return page(signInView(clientId, "", GOOGLE_FAILED), 400);
	}
	const email = await verify(credential, [clientId], now);
	if (!email) {
		return page(signInView(clientId, "", GOOGLE_FAILED), 401);
	}
	const invited = await db.prepare("select email from invites where email = ?").bind(email).first();
	if (!invited) {
		return page(signInView(clientId, "", `Marbles is invite-only for now. ${email} isn't on the list yet.`), 403);
	}
	return open(email, db, now);
}

export async function signOutOfAccount(request: Request, db: D1Database): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return back(CLEAR);
	}
	await db.prepare("delete from sessions where token_hash = ?").bind(hash).run();
	return back(CLEAR);
}

export async function signOutPc(request: Request, db: D1Database, now: number): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return back();
	}
	const fields = await form(request);
	await db
		.prepare(`delete from devices where id = ? and email = (${OWNER})`)
		.bind(text(fields.get("id")), hash, now)
		.run();
	return back();
}

export async function setMail(request: Request, db: D1Database, now: number): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return back();
	}
	const fields = await form(request);
	let off = 1;
	if (fields.get("mail") === "on") {
		off = 0;
	}
	await db.prepare(`update invites set mail_off = ? where email = (${OWNER})`).bind(off, hash, now).run();
	return back();
}

export async function changePassword(request: Request, db: D1Database, now: number): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return back();
	}
	const holder = await db.prepare(HOLDER).bind(hash, now).first<Holder>();
	if (!holder) {
		return back(CLEAR);
	}
	const fields = await form(request);
	const key = matching(fields.get("key"), TOKEN);
	if (key === null) {
		return answer(hash, db, now, { error: BROKEN_FORM, done: "" }, 400);
	}
	let done = "Password set";
	if (holder.has_password) {
		const old = matching(fields.get("old"), TOKEN);
		if (old === null) {
			return answer(hash, db, now, { error: BROKEN_FORM, done: "" }, 400);
		}
		const checked = await check(holder.email, old, db, now);
		if (checked === "locked") {
			return answer(hash, db, now, { error: LOCKED, done: "" }, 429);
		}
		if (checked === "mismatch") {
			return answer(hash, db, now, { error: NOT_CURRENT, done: "" }, 401);
		}
		done = "Password changed";
	}
	await db.batch([
		db.prepare("update invites set password = ?, failed = 0 where email = ?").bind(await seal(key), holder.email),
		db.prepare("delete from sessions where email = ? and token_hash <> ?").bind(holder.email, hash),
	]);
	return answer(hash, db, now, { error: "", done }, 200);
}

export function forgotPage(): Response {
	return page(forgotView("", ""));
}

export async function forgot(request: Request, db: D1Database, key: string | undefined, now: number, origin: string): Promise<Response> {
	const fields = await form(request);
	const email = text(fields.get("email")).trim().toLowerCase();
	if (!email) {
		return page(forgotView("", "Type the email your invite went to."), 400);
	}
	if (email.length > EMAIL_LIMIT) {
		return page(forgotView("", "That email is too long. Check it and try again."), 400);
	}
	if (!EMAIL.test(email)) {
		return page(forgotView(email, "That doesn't look like an email. Check it and try again."), 400);
	}
	const due = await db
		.prepare("update invites set reset_at = ? where email = ? and (reset_at is null or reset_at <= ?) returning email")
		.bind(now, email, now - RESET_GAP)
		.first();
	if (!due) {
		return page(sentView(email));
	}
	const letter = reset(email, await setupLink(email, db, now, origin), origin);
	const error = await send(key, { to: email, subject: letter.subject, html: letter.html, text: letter.text });
	if (error) {
		console.error(`password email not sent: ${error}`);
	}
	return page(sentView(email));
}

export function day(seconds: number): string {
	return new Date(seconds * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
}

async function show(hash: string, db: D1Database, now: number, change: Change, status: number): Promise<Response | null> {
	const [found, pcs] = await db.batch([db.prepare(HOLDER).bind(hash, now), db.prepare(PCS).bind(hash, now)]);
	const holder = found.results[0] as Holder | undefined;
	if (!holder) {
		return null;
	}
	return page(accountView(holder, pcs.results as Pc[], now, change), status);
}

async function answer(hash: string, db: D1Database, now: number, change: Change, status: number): Promise<Response> {
	return (await show(hash, db, now, change, status)) ?? back(CLEAR);
}

async function open(email: string, db: D1Database, now: number): Promise<Response> {
	const token = encode(crypto.getRandomValues(new Uint8Array(32)));
	await db.batch([
		db.prepare("delete from sessions where expires_at <= ?").bind(now),
		db.prepare("insert into sessions (token_hash, email, expires_at) values (?, ?, ?)").bind(await sha256(token), email, now + SESSION_SECONDS),
	]);
	return back(`${COOKIE}=${token}; Path=/; Max-Age=${SESSION_SECONDS}; HttpOnly; Secure; SameSite=Lax`);
}

function back(cookie = ""): Response {
	const headers: Record<string, string> = { location: "/account" };
	if (cookie) {
		headers["set-cookie"] = cookie;
	}
	return new Response(null, { status: 303, headers });
}

export async function signedInAs(request: Request, db: D1Database, now: number): Promise<string | null> {
	const hash = await session(request);
	if (!hash) {
		return null;
	}
	const found = await db.prepare(OWNER).bind(hash, now).first<{ email: string }>();
	return found?.email ?? null;
}

async function session(request: Request): Promise<string | null> {
	for (const part of (request.headers.get("cookie") ?? "").split(";")) {
		const [name, value] = part.trim().split("=");
		if (name !== COOKIE) {
			continue;
		}
		const token = matching(value, TOKEN);
		if (token === null) {
			return null;
		}
		return sha256(token);
	}
	return null;
}

function form(request: Request): Promise<FormData> {
	return request.formData().catch(() => new FormData());
}

function page(body: string, status = 200, headers: Record<string, string> = {}): Response {
	return html(body, status, { "cache-control": "no-store", ...headers });
}

function signInView(clientId: string, email: string, error: string): string {
	let focus = ["autofocus", ""];
	if (email) {
		focus = ["", "autofocus"];
	}
	return shell(
		"Sign in to your Marbles account",
		guideLink,
		`<main class="band" id="signin"><div class="wrap narrow">
<h1>Your account</h1>
<p class="lede">Sign in to see your access and the PCs signed in to Marbles, sign one out, and download Marbles again.</p>
<p class="error" role="alert">${escape(error)}</p>
${google(clientId)}
<form class="task" method="post" action="/account" data-derive>
<input type="hidden" name="key">
<label class="field">Email<input type="email" id="email" name="email" value="${escape(email)}" autocomplete="username" maxlength="${EMAIL_LIMIT}" required ${focus[0]}></label>
<label class="field">Password<input type="password" id="password" autocomplete="current-password" required ${focus[1]}></label>
<button type="submit">Sign in</button>
</form>
<p class="note"><a href="/forgot">Forgot your password?</a> Not invited yet? <a href="/">Ask for an invite</a>.</p>
${derive}
</div></main>`,
	);
}

function google(clientId: string): string {
	if (!clientId) {
		return "";
	}
	return `<div class="google">
<div id="g_id_onload" data-client_id="${escape(clientId)}" data-callback="signInWithGoogle" data-auto_prompt="false"></div>
<div class="g_id_signin" data-type="standard" data-shape="pill" data-theme="filled_black" data-size="large" data-text="signin_with" data-logo_alignment="left" data-width="340" data-locale="en"></div>
</div>
<form class="credential" method="post" action="/account/google" hidden><input type="hidden" name="credential"></form>
<p class="or">or with your email</p>
<script>
function signInWithGoogle(response) {
	const form = document.querySelector("form.credential");
	form.elements.credential.value = response.credential;
	form.submit();
}
</script>
<script src="https://accounts.google.com/gsi/client" async></script>`;
}

function accountView(holder: Holder, pcs: Pc[], now: number, change: Change): string {
	let testers = "";
	if (holder.email.toLowerCase() === CONTACT) {
		testers = `<a class="out" href="/admin">Testers</a>`;
	}
	return shell(
		"Your Marbles account",
		`${testers}<form class="out" method="post" action="/account/signout"><button type="submit">Sign out</button></form>`,
		`<main class="band" id="account"><div class="wrap narrow">
<h1>Your account</h1>
<p class="lede">Signed in as ${escape(holder.email)}.</p>
${access(holder.access_until, now)}
<h2>Download</h2>
<a class="get" href="/download">Download Marbles</a>
<p class="note">For Windows 11. It installs for you alone, with no admin rights. New to Marbles? <a href="/guide">Getting started</a> walks you through it.</p>
<h2>Your PCs</h2>
${pcList(pcs, now)}
<h2>Password</h2>
${passwordRow(holder, change)}
<h2>Emails</h2>
${mailRow(holder.mail_off)}
</div></main>
${derive}
${swap}`,
	);
}

function access(until: number | null, now: number): string {
	if (until === null) {
		return `<div class="access"><span class="mb"><b>Access for life</b></span></div>`;
	}
	if (until > now) {
		return `<div class="access"><span class="mb"><b>Access until ${day(until)}</b></span><p>Reply to your invite to get more time.</p></div>`;
	}
	return `<div class="access"><span class="mb red"><b>Access ended ${day(until)}</b></span><p>Marbles is signed out on your PCs. Reply to your invite to get more time.</p></div>`;
}

function pcList(pcs: Pc[], now: number): string {
	if (pcs.length === 0) {
		return `<p class="say">No PC is signed in yet. Install Marbles, then click <b>Sign in to Marbles</b> on your taskbar.</p>`;
	}
	const rows = pcs
		.map(
			(pc) => `<li style="view-transition-name:pc-${escape(pc.id)}">${monitor}<span class="what"><b>${escape(pc.name || "A PC with no name")}</b><span>Last seen ${ago(pc.seen_at, now)}</span></span>
<form method="post" action="/account/pc" data-swap><input type="hidden" name="id" value="${escape(pc.id)}"><button class="ghost" type="submit" aria-label="Sign out ${escape(pc.name || "this PC")}">Sign out this PC</button></form></li>`,
		)
		.join("\n");
	return `<ul class="rows">
${rows}
</ul>
<p class="note">A PC you sign out shows the Sign in to Marbles marble within 6 hours, the next time it checks in. You can sign in on it again any time.</p>`;
}

function passwordRow(holder: Holder, change: Change): string {
	const email = escape(holder.email);
	let open = "";
	let focus = "";
	if (change.error) {
		open = " open";
		focus = " autofocus";
	}
	let what = `<b>Email and password</b><span>How you sign in to Marbles on your PCs and here.</span>`;
	let label = "Change password";
	let current = `<label class="field">Current password<input type="password" id="current" autocomplete="current-password" required${focus}></label>`;
	let named = "New password";
	let first = "";
	let forgotten = `<p class="note"><a href="/forgot">Forgot your current password?</a> We email you a link to set a new one.</p>`;
	if (!holder.has_password) {
		what = `<b>No password yet</b><span>You sign in with Google. Set one to sign in with your email too.</span>`;
		label = "Set a password";
		current = "";
		named = "Password";
		first = focus;
		forgotten = "";
	}
	let done = "";
	if (change.done) {
		done = `<p class="saved" role="status"><span class="mb done">${checkmark}<b>${change.done}</b></span><span>Other browsers signed in here are signed out. Your PCs stay signed in.</span></p>`;
	}
	return `${done}<details class="change" id="password"${open}>
<summary><span class="what">${what}</span><span class="ghost"><span class="closed">${label}</span><span class="opened">Cancel</span></span></summary>
<form class="task" method="post" action="/account/password" data-derive data-swap data-email="${email}">
<input type="hidden" name="old"><input type="hidden" name="key">
<input type="email" value="${email}" autocomplete="username" hidden readonly>
<p class="error" role="alert">${escape(change.error)}</p>
${current}
<label class="field">${named}<input type="password" id="password" autocomplete="new-password" minlength="8" required aria-describedby="rule"${first}><span class="hint" id="rule">At least 8 characters.</span></label>
<label class="field">Type it again<input type="password" id="again" autocomplete="new-password" minlength="8" required></label>
<button type="submit">${label}</button>
${forgotten}
</form>
</details>`;
}

function mailRow(off: number): string {
	let checked = "true";
	let next = "off";
	if (off) {
		checked = "false";
		next = "on";
	}
	return `<div class="toggle"><span class="what"><b>New versions</b><span>When a new version is out and you haven't used Marbles for two weeks. At most once a month.</span></span>
<form method="post" action="/account/mail" data-swap><input type="hidden" name="mail" value="${next}"><button class="switch" type="submit" role="switch" aria-checked="${checked}" aria-label="Email me about new versions"><i></i></button></form></div>`;
}

export function ago(then: number, now: number): string {
	const gone = Math.max(0, now - then);
	if (gone < 2 * MINUTE) {
		return "just now";
	}
	if (gone < HOUR) {
		return `${Math.floor(gone / MINUTE)} minutes ago`;
	}
	if (gone < 2 * HOUR) {
		return "an hour ago";
	}
	if (gone < DAY) {
		return `${Math.floor(gone / HOUR)} hours ago`;
	}
	if (gone < 2 * DAY) {
		return "yesterday";
	}
	if (gone < 30 * DAY) {
		return `${Math.floor(gone / DAY)} days ago`;
	}
	return `on ${day(then)}`;
}

function forgotView(email: string, error: string): string {
	return shell(
		"Forgot your Marbles password",
		guideLink,
		`<main class="band" id="forgot"><div class="wrap narrow">
<h1>Forgot your password?</h1>
<p class="lede">Type the email your invite went to, and we email you a link to set a new password.</p>
<p class="error" role="alert">${escape(error)}</p>
<form class="task" method="post" action="/forgot">
<label class="field">Email<input type="email" name="email" value="${escape(email)}" autocomplete="username" maxlength="${EMAIL_LIMIT}" required autofocus></label>
<button type="submit">Email me a link</button>
</form>
<p class="note">Remembered it? <a href="/account">Sign in</a>.</p>
</div></main>`,
	);
}

function sentView(email: string): string {
	return shell(
		"Check your email",
		guideLink,
		`<main class="band" id="sent"><div class="wrap narrow">
<h1>Check your email</h1>
<p class="lede">If ${escape(email)} is invited to Marbles, a link to set a new password is on its way. It works once, for 7 days.</p>
<p class="say">Nothing after 10 minutes? Check your spam folder, then <a href="/forgot">try again</a>.</p>
</div></main>`,
	);
}
