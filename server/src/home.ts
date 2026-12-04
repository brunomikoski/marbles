import { desk, icon, style } from "./guide";
import { escape } from "./pages";
import { html } from "./respond";

export const EMAIL = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;
const EMAIL_LIMIT = 254;

const look = `
.hero{padding-top:clamp(64px,14vh,150px)}
.corner{position:absolute;top:0;right:0;z-index:5;padding:18px max(5vw,16px)}
.corner a{display:inline-flex;align-items:center;height:36px;padding:0 16px;border-radius:18px;background:var(--glass);color:var(--ink);font:600 14px var(--ui);text-decoration:none;box-shadow:inset 0 1px 0 rgba(255,255,255,.14);transition:background .2s}
.corner a:hover{background:#262f42}
.desk{view-transition-name:desk}
.join{margin-top:28px}
.join form{display:flex;flex-wrap:wrap;gap:10px;max-width:520px}
.join input{flex:1 1 240px;height:48px;padding:0 20px;font:17px var(--ui);color:var(--ink);background:#0f1522;border:0;border-radius:24px;box-shadow:inset 0 0 0 1px var(--rule);transition:box-shadow .2s}
.join input::placeholder{color:var(--ink3)}
.join input:focus{outline:none;box-shadow:inset 0 0 0 1px var(--acc),0 0 0 4px rgba(159,212,255,.18)}
.join button{flex:none;height:48px;padding:0 24px;font:600 16px var(--ui);color:#0b111d;background:var(--acc);border:0;border-radius:24px;cursor:pointer;transition:background .2s,transform .2s}
.join button:hover{background:#c4e4ff}
.join button:active{transform:scale(.97)}
.join button:disabled{opacity:.6;cursor:default}
.join .trap{position:absolute;left:-9999px;width:1px;height:1px;opacity:0}
.join .error{margin:12px 0 0;color:var(--red)}
.join .error:empty{display:none}
.join .note{margin-top:14px}
.joined{display:flex;align-items:center;gap:14px}
.joined .mb{height:40px;padding:0 18px;border-radius:20px;font-size:15px}
.joined p{margin:0}
@media (prefers-reduced-motion:no-preference){
.hero .desk .mb{animation:pop .7s cubic-bezier(.34,1.56,.64,1) both}
.hero .desk .mb:nth-child(3){animation-delay:.12s}
.hero .desk .mb:nth-child(4){animation-delay:.24s}
.joined{animation:rise .5s cubic-bezier(.22,1,.36,1) both}
}
@keyframes pop{from{opacity:0;transform:scale(.6)}}
@keyframes rise{from{opacity:0;transform:translateY(10px) scale(.98)}}
`;

const check = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8.5l3 3 6-7"/></svg>`;

const send = `<script>
document.addEventListener("submit", async (event) => {
	const form = event.target.closest(".join form");
	if (!form) return;
	event.preventDefault();
	const button = form.querySelector("button");
	button.disabled = true;
	try {
		const response = await fetch("/", { method: "POST", body: new URLSearchParams(new FormData(form)) });
		const page = new DOMParser().parseFromString(await response.text(), "text/html");
		const swap = () => document.querySelector(".join").replaceWith(page.querySelector(".join"));
		if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) {
			swap();
			return;
		}
		document.startViewTransition(swap);
	} catch {
		button.disabled = false;
		form.parentElement.querySelector(".error").textContent = "Couldn't reach Marbles. Check your connection and try again.";
	}
});
</script>`;

function shell(join: string): string {
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Marbles</title>
<meta name="description" content="Small glass widgets for the empty space in your Windows 11 taskbar. In private beta.">
<link rel="icon" href="${icon}">
<style>${style}${look}</style>
</head>
<body>
<header class="corner"><a href="/account">Sign in</a></header>
<section class="band hero"><div class="wrap">
<h1>Marbles</h1>
<p class="lede">Small glass widgets for the empty space in your Windows 11 taskbar: your next meeting, the time in other cities, prices, what's playing and the AI agents you run.</p>
${join}
${desk}
</div></section>
<footer><div class="wrap note"><a href="/guide">Getting started</a> · <a href="/download">Download</a> · <a href="/privacy">Privacy policy</a></div></footer>
${send}
</body>
</html>`;
}

function form(email: string, error: string): string {
	return `<div class="join">
<p class="say">Marbles is in private beta. Leave your email and we'll send you an invite when there's a spot.</p>
<form method="post" action="/">
<input type="email" name="email" value="${escape(email)}" placeholder="you@example.com" aria-label="Your email" autocomplete="email" maxlength="${EMAIL_LIMIT}" required>
<input class="trap" name="website" tabindex="-1" autocomplete="off" aria-hidden="true">
<button type="submit">Request an invite</button>
</form>
<p class="error" role="alert">${escape(error)}</p>
<p class="note">We keep only your email, only to invite you. <a href="/privacy">Privacy policy</a></p>
</div>`;
}

function joined(email: string): string {
	return `<div class="join"><div class="joined" role="status">
<span class="mb done">${check}<b>You're on the list</b></span>
<p class="say">We'll email ${escape(email)} when there's a spot.</p>
</div></div>`;
}

export const home = shell(form("", ""));

export async function join(request: Request, db: D1Database, now: number): Promise<Response> {
	const fields = await request.formData().catch(() => new FormData());
	const typed = fields.get("email");
	if (typeof typed !== "string") {
		return refuse("", "Type your email to get on the list.");
	}
	const email = typed.trim().toLowerCase();
	if (email.length > EMAIL_LIMIT) {
		return refuse("", "That email is too long. Try a shorter one.");
	}
	if (!EMAIL.test(email)) {
		return refuse(email, "That doesn't look like an email. Check it and try again.");
	}
	if (fields.get("website")) {
		return html(shell(joined(email)));
	}
	await db.prepare("insert or ignore into waitlist (email, added_at) values (?, ?)").bind(email, now).run();
	return html(shell(joined(email)));
}

function refuse(email: string, error: string): Response {
	return html(shell(form(email, error)), 400);
}
