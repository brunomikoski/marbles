import { verify } from "./google";
import { icon, style } from "./guide";
import { EMAIL } from "./home";
import { encode, sha256 } from "./jwt";
import { reset } from "./mail";
import { CONTACT, derive, escape } from "./pages";
import { BROKEN_FORM, check, EMAIL_LIMIT, LOCKED, matching, MISMATCH, text, TOKEN } from "./password";
import { failure, FROM, setupLink } from "./release";
import { html } from "./respond";

export const COOKIE = "__Host-account";
export const SESSION_SECONDS = 30 * 24 * 3600;
export const RESET_GAP = 10 * 60;
const CLEAR = `${COOKIE}=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax`;
const MINUTE = 60;
const HOUR = 3600;
const DAY = 24 * HOUR;
const GOOGLE_FAILED = "Google sign-in didn't go through. Try again.";
const OWNER = "select sessions.email from sessions join invites on invites.email = sessions.email where sessions.token_hash = ? and sessions.expires_at > ?";
const HOLDER =
	"select invites.email as email, invites.access_until as access_until, invites.mail_off as mail_off from sessions join invites on invites.email = sessions.email where sessions.token_hash = ? and sessions.expires_at > ?";
const PCS =
	"select devices.id as id, devices.name as name, devices.seen_at as seen_at from devices join sessions on sessions.email = devices.email where sessions.token_hash = ? and sessions.expires_at > ? order by devices.seen_at desc";

interface Holder {
	email: string;
	access_until: number | null;
	mail_off: number;
}

interface Pc {
	id: string;
	name: string;
	seen_at: number;
}

const look = `
.nav .out{margin-left:auto}
.out button{font:15px var(--ui);color:var(--ink2);background:none;border:0;padding:16px 0;cursor:pointer}
.out button:hover{color:var(--ink)}
.acct{max-width:640px}
.acct h1{font-size:clamp(44px,7vw,72px)}
.acct h2{margin:44px 0 14px;font-size:24px}
.access{display:flex;flex-wrap:wrap;align-items:center;gap:12px 16px;margin-top:24px}
.access .mb{height:40px;padding:0 18px;border-radius:20px;font-size:15px}
.access p{margin:0;color:var(--ink2)}
.get{margin:0 0 10px}
.rows{list-style:none;margin:0;padding:0;border-top:1px solid var(--rule)}
.rows li{display:grid;grid-template-columns:16px minmax(0,1fr) auto;align-items:center;gap:10px 16px;padding:14px 0;border-bottom:1px solid var(--rule)}
.toggle{display:flex;align-items:center;gap:16px;padding:14px 0;border-top:1px solid var(--rule);border-bottom:1px solid var(--rule)}
@media (max-width:520px){.rows li{grid-template-columns:16px minmax(0,1fr)}.rows li form{grid-column:2}}
.rows .g{color:var(--ink2)}
.what{flex:1 1 200px;display:flex;flex-direction:column}
.what b{color:var(--ink);font-weight:600;overflow-wrap:anywhere}
.what span{color:var(--ink3);font-size:14px}
.rows+.note{margin-top:12px}
.ghost{height:36px;padding:0 16px;font:600 14px var(--ui);color:var(--ink);background:var(--glass);border:0;border-radius:18px;box-shadow:inset 0 1px 0 rgba(255,255,255,.14);cursor:pointer;transition:background .2s,transform .2s}
.ghost:hover{background:#262f42}
.ghost:active{transform:scale(.97)}
.ghost:disabled{opacity:.6;cursor:default}
.switch{position:relative;flex:none;width:52px;height:32px;padding:0;border:0;border-radius:16px;background:#2a3142;box-shadow:inset 0 0 0 1px var(--rule);cursor:pointer;transition:background .25s}
.switch[aria-checked=true]{background:var(--done)}
.switch i{position:absolute;top:3px;left:3px;width:26px;height:26px;border-radius:13px;background:#fff;box-shadow:0 2px 6px rgba(0,0,0,.35);transition:transform .3s cubic-bezier(.34,1.56,.64,1)}
.switch[aria-checked=true] i{transform:translateX(20px)}
.signin{display:flex;flex-direction:column;gap:14px;max-width:340px;margin-top:8px}
.field{display:flex;flex-direction:column;gap:6px;color:var(--ink2);font-size:15px}
.field input{height:48px;padding:0 20px;font:17px var(--ui);color:var(--ink);background:#0f1522;border:0;border-radius:24px;box-shadow:inset 0 0 0 1px var(--rule);transition:box-shadow .2s}
.field input:focus{outline:none;box-shadow:inset 0 0 0 1px var(--acc),0 0 0 4px rgba(159,212,255,.18)}
.signin button{align-self:flex-start;height:48px;margin-top:6px;padding:0 28px;font:600 16px var(--ui);color:#0b111d;background:var(--acc);border:0;border-radius:24px;cursor:pointer;transition:background .2s,transform .2s}
.signin button:hover{background:#c4e4ff}
.signin button:active{transform:scale(.97)}
.signin button:disabled{opacity:.6;cursor:default}
.signin+.note{margin-top:22px}
.error{margin:18px 0 0;color:var(--red)}
.error:empty{display:none}
.google{min-height:44px;margin-top:26px}
.or{display:flex;align-items:center;gap:14px;max-width:340px;margin:22px 0 6px;color:var(--ink3);font-size:14px}
.or::before,.or::after{content:"";flex:1;height:1px;background:var(--rule)}
@media (prefers-reduced-motion:no-preference){.access .mb{animation:pop .6s cubic-bezier(.34,1.56,.64,1) both}.swapped .access .mb{animation:none}}
@keyframes pop{from{opacity:0;transform:scale(.6)}}
::view-transition-group(*){animation-duration:.35s;animation-timing-function:cubic-bezier(.22,1,.36,1)}
`;

const monitor = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="2.5" width="12.5" height="8.5" rx="1.5"/><path d="M5.5 13.75h5M8 11v2.75"/></svg>`;

const swap = `<script>
document.addEventListener("submit", async (event) => {
	const form = event.target.closest("form[data-swap]");
	if (!form) return;
	event.preventDefault();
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
		const change = () => document.getElementById("account").replaceWith(next);
		if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) {
			change();
			return;
		}
		document.startViewTransition(change);
	} catch {
		location.reload();
	}
});
</script>`;

export async function accountPage(request: Request, db: D1Database, clientId: string, now: number): Promise<Response> {
	const hash = await session(request);
	if (!hash) {
		return page(signInView(clientId, "", ""));
	}
	const [found, pcs] = await db.batch([db.prepare(HOLDER).bind(hash, now), db.prepare(PCS).bind(hash, now)]);
	const holder = found.results[0] as Holder | undefined;
	if (!holder) {
		return page(signInView(clientId, "", ""), 200, { "set-cookie": CLEAR });
	}
	return page(accountView(holder, pcs.results as Pc[], now));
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

export function forgotPage(): Response {
	return page(forgotView("", ""));
}

export async function forgot(request: Request, db: D1Database, mail: SendEmail, now: number, origin: string): Promise<Response> {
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
	try {
		await mail.send({ from: FROM, to: email, replyTo: CONTACT, subject: letter.subject, html: letter.html, text: letter.text });
	} catch (error) {
		console.error(`password email not sent: ${failure(error)}`);
	}
	return page(sentView(email));
}

export function day(seconds: number): string {
	return new Date(seconds * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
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

function shell(title: string, nav: string, main: string): string {
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>${title}</title>
<link rel="icon" href="${icon}">
<style>${style}${look}</style>
</head>
<body>
<header class="top"><div class="nav"><a class="brand" href="/"><img src="${icon}" alt="">Marbles</a>${nav}</div></header>
${main}
<footer><div class="wrap acct note"><a href="/">Marbles</a> · <a href="/guide">Getting started</a> · <a href="/privacy">Privacy policy</a></div></footer>
</body>
</html>`;
}

const guideLink = `<nav class="scroll"><a href="/guide">Getting started</a></nav>`;

function signInView(clientId: string, email: string, error: string): string {
	let focus = ["autofocus", ""];
	if (email) {
		focus = ["", "autofocus"];
	}
	return shell(
		"Sign in to your Marbles account",
		guideLink,
		`<main class="band" id="signin"><div class="wrap acct">
<h1>Your account</h1>
<p class="lede">Sign in to see your access and the PCs signed in to Marbles, sign one out, and download Marbles again.</p>
<p class="error" role="alert">${escape(error)}</p>
${google(clientId)}
<form class="signin" method="post" action="/account" data-derive>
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

function accountView(holder: Holder, pcs: Pc[], now: number): string {
	return shell(
		"Your Marbles account",
		`<form class="out" method="post" action="/account/signout"><button type="submit">Sign out</button></form>`,
		`<main class="band" id="account"><div class="wrap acct">
<h1>Your account</h1>
<p class="lede">Signed in as ${escape(holder.email)}.</p>
${access(holder.access_until, now)}
<h2>Download</h2>
<a class="get" href="/download">Download Marbles</a>
<p class="note">For Windows 11. It installs for you alone, with no admin rights. New to Marbles? <a href="/guide">Getting started</a> walks you through it.</p>
<h2>Your PCs</h2>
${pcList(pcs, now)}
<h2>Emails</h2>
${mailRow(holder.mail_off)}
</div></main>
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

function ago(then: number, now: number): string {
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
		`<main class="band" id="forgot"><div class="wrap acct">
<h1>Forgot your password?</h1>
<p class="lede">Type the email your invite went to, and we email you a link to set a new password.</p>
<p class="error" role="alert">${escape(error)}</p>
<form class="signin" method="post" action="/forgot">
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
		`<main class="band" id="sent"><div class="wrap acct">
<h1>Check your email</h1>
<p class="lede">If ${escape(email)} is invited to Marbles, a link to set a new password is on its way. It works once, for 7 days.</p>
<p class="say">Nothing after 10 minutes? Check your spam folder, then <a href="/forgot">try again</a>.</p>
</div></main>`,
	);
}
