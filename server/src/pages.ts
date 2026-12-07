import { icon, style } from "./guide";
import { meta } from "./site";

export const CONTACT = "badawe@gmail.com";
export const PASSWORD_ROUNDS = 600_000;
export const PASSWORD_SALT = "marbles:";

export interface Loopback {
	redirect: string;
	challenge: string;
	state: string;
}

export const monitor = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="2.5" width="12.5" height="8.5" rx="1.5"/><path d="M5.5 13.75h5M8 11v2.75"/></svg>`;
const browser = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="2.5" width="12.5" height="11" rx="2"/><path d="M1.75 6h12.5"/></svg>`;

export const guideLink = `<nav class="scroll"><a href="/guide">Getting started</a></nav>`;

const look = `
.nav .out{margin-left:auto}
.out button{font:15px var(--ui);color:var(--ink2);background:none;border:0;padding:16px 0;cursor:pointer}
.out button:hover{color:var(--ink)}
.nav a.out{font:15px var(--ui);color:var(--ink2);text-decoration:none;padding:16px 0}
.nav a.out:hover{color:var(--ink)}
.nav .out+.out{margin-left:24px}
.narrow{max-width:640px}
.narrow h1{font-size:clamp(44px,7vw,72px)}
.narrow h2{margin:44px 0 14px;font-size:24px}
.narrow ul:not([class]){margin:0 0 14px;padding-left:1.25rem;max-width:62ch}
.narrow ul:not([class]) li{margin:6px 0}
.narrow h2+.get{margin:0 0 10px}
.access{display:flex;flex-wrap:wrap;align-items:center;gap:12px 16px;margin-top:24px}
.access .mb,.saved .mb{height:40px;padding:0 18px;border-radius:20px;font-size:15px}
.access p{margin:0;color:var(--ink2)}
.rows{list-style:none;margin:0;padding:0;border-top:1px solid var(--rule)}
.rows li{display:grid;grid-template-columns:16px minmax(0,1fr) auto;align-items:center;gap:10px 16px;padding:14px 0;border-bottom:1px solid var(--rule)}
.toggle{display:flex;align-items:center;gap:16px;padding:14px 0;border-top:1px solid var(--rule);border-bottom:1px solid var(--rule)}
@media (max-width:520px){.rows li{grid-template-columns:16px minmax(0,1fr)}.rows li>form,.rows li>.ghost{grid-column:2;justify-self:start}}
.rows .g{color:var(--ink2)}
.what{flex:1 1 200px;display:flex;flex-direction:column}
.what b{color:var(--ink);font-weight:600;overflow-wrap:anywhere}
.what span{color:var(--ink3);font-size:14px}
.rows+.note{margin-top:12px}
.ghost{flex:none;height:36px;padding:0 16px;font:600 14px var(--ui);color:var(--ink);background:var(--glass);border:0;border-radius:18px;cursor:pointer;transition:background .2s,transform .2s}
a.ghost,span.ghost{display:inline-flex;align-items:center;text-decoration:none}
.ghost:hover{background:#3d3d3f}
.ghost:active{transform:scale(.97)}
.ghost:disabled{opacity:.6;cursor:default}
.switch{position:relative;flex:none;width:52px;height:32px;padding:0;border:0;border-radius:16px;background:#3a3a3c;box-shadow:inset 0 0 0 1px var(--rule);cursor:pointer;transition:background .25s}
.switch[aria-checked=true]{background:var(--done)}
.switch i{position:absolute;top:3px;left:3px;width:26px;height:26px;border-radius:13px;background:#fff;box-shadow:0 2px 6px rgba(0,0,0,.35);transition:transform .25s cubic-bezier(.22,1,.36,1)}
.switch[aria-checked=true] i{transform:translateX(20px)}
.task{display:flex;flex-direction:column;gap:14px;max-width:340px;margin-top:24px}
.or+.task{margin-top:8px}
.field{display:flex;flex-direction:column;gap:6px;color:var(--ink2);font-size:15px}
.field input{height:48px;padding:0 20px;font:17px var(--ui);color:var(--ink);background:#1c1c1e;border:0;border-radius:24px;box-shadow:inset 0 0 0 1px var(--rule);transition:box-shadow .2s}
.field input:focus{outline:none;box-shadow:inset 0 0 0 1px var(--ink)}
.hint{color:var(--ink3);font-size:14px}
.task button{align-self:flex-start;height:48px;margin-top:6px;padding:0 28px;font:600 16px var(--ui);color:#141415;background:var(--acc);border:0;border-radius:24px;cursor:pointer;transition:background .2s,transform .2s}
.task button:hover{background:#dcdcdf}
.task button:active{transform:scale(.97)}
.task button:disabled{opacity:.6;cursor:default}
.task+.note{margin-top:22px}
.error{margin:18px 0 0;color:var(--red)}
.task .error{margin:0}
.error:empty{display:none}
.google{min-height:44px;margin-top:26px;color-scheme:light}
.or{display:flex;align-items:center;gap:14px;max-width:340px;margin:22px 0 6px;color:var(--ink3);font-size:14px}
.or::before,.or::after{content:"";flex:1;height:1px;background:var(--rule)}
.change{border-top:1px solid var(--rule);border-bottom:1px solid var(--rule)}
.change summary{display:flex;flex-wrap:wrap;align-items:center;gap:10px 16px;padding:14px 0;list-style:none;cursor:pointer}
.change summary::-webkit-details-marker{display:none}
.change summary:hover .ghost{background:#3d3d3f}
.change summary:focus-visible{outline-offset:6px;border-radius:12px}
.change[open] .closed,.change:not([open]) .opened{display:none}
.change .task{margin:4px 0 0;padding:0 0 24px}
.change .note{margin:0}
.saved{display:flex;flex-wrap:wrap;align-items:center;gap:10px 14px;margin:0 0 16px;color:var(--ink2)}
.saved span:last-child{flex:1 1 240px;font-size:15px}
:root{interpolate-size:allow-keywords}
.change::details-content{block-size:0;overflow:clip}
.change[open]::details-content{block-size:auto}
@media (prefers-reduced-motion:no-preference){
.access .mb,.saved .mb{animation:pop .6s cubic-bezier(.34,1.56,.64,1) both}
.swapped .access .mb{animation:none}
.change::details-content{transition:block-size .3s cubic-bezier(.22,1,.36,1),content-visibility .3s allow-discrete}
.error:not(:empty){animation:say .3s cubic-bezier(.22,1,.36,1)}
}
@keyframes pop{from{opacity:0;transform:scale(.6)}}
@keyframes say{from{opacity:0;transform:translateY(-4px)}}
::view-transition-group(*){animation-duration:.35s;animation-timing-function:cubic-bezier(.22,1,.36,1)}
`;

export function shell(title: string, nav: string, main: string, head = ""): string {
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<link rel="icon" href="${icon}">${head}
<style>${style}${look}</style>
</head>
<body>
<header class="top"><div class="nav"><a class="brand" href="/"><img src="${icon}" alt="">Marbles</a>${nav}</div></header>
${main}
<footer><div class="wrap narrow note"><a href="/">Marbles</a> · <a href="/guide">Getting started</a> · <a href="/privacy">Privacy policy</a></div></footer>
</body>
</html>`;
}

function page(title: string, id: string, body: string, head = ""): string {
	return shell(
		title,
		guideLink,
		`<main class="band" id="${id}"><div class="wrap narrow">
${body}
</div></main>`,
		head,
	);
}

export function escape(text: string): string {
	return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

export const derive = `<script>
async function scramble(email, password) {
	const encoder = new TextEncoder();
	const material = await crypto.subtle.importKey("raw", encoder.encode(password.normalize("NFC")), "PBKDF2", false, ["deriveBits"]);
	const salt = encoder.encode("${PASSWORD_SALT}" + email);
	const bits = await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt, iterations: ${PASSWORD_ROUNDS} }, material, 256);
	return btoa(String.fromCharCode(...new Uint8Array(bits))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}
addEventListener("pageshow", () => {
	for (const button of document.querySelectorAll("form[data-derive] button[data-label]")) {
		button.disabled = false;
		button.textContent = button.dataset.label;
	}
});
document.addEventListener("submit", async (event) => {
	const form = event.target.closest("form[data-derive]");
	if (!form) return;
	event.preventDefault();
	const said = form.querySelector(".error") || document.querySelector(".error");
	const password = form.querySelector("#password").value;
	const again = form.querySelector("#again");
	if (again && again.value.normalize("NFC") !== password.normalize("NFC")) {
		said.textContent = "The two passwords are different. Type the same one twice.";
		again.focus();
		return;
	}
	const email = (form.dataset.email || form.querySelector("#email").value).trim().toLowerCase();
	const button = form.querySelector("button");
	button.dataset.label = button.textContent;
	button.disabled = true;
	button.textContent = "One moment…";
	const current = form.querySelector("#current");
	if (current) {
		form.elements.old.value = await scramble(email, current.value);
	}
	form.elements.key.value = await scramble(email, password);
	if (form.hasAttribute("data-swap")) {
		send(form);
		return;
	}
	form.submit();
});
</script>
<noscript><p class="error">Turn on JavaScript for this page, then reload it.</p></noscript>`;

export function signInForm(to: Loopback, email: string, error: string): string {
	let focus = ["autofocus", ""];
	if (email) {
		focus = ["", "autofocus"];
	}
	return page(
		"Sign in to Marbles",
		"signin",
		`<h1>Sign in to Marbles</h1>
<p class="lede">With your email and the password you set from your invite.</p>
<p class="error" role="alert">${escape(error)}</p>
<form class="task" method="post" action="/signin" data-derive>
<input type="hidden" name="redirect" value="${to.redirect}">
<input type="hidden" name="challenge" value="${to.challenge}">
<input type="hidden" name="state" value="${to.state}">
<input type="hidden" name="key">
<label class="field">Email<input type="email" id="email" name="email" value="${escape(email)}" autocomplete="username" required ${focus[0]}></label>
<label class="field">Password<input type="password" id="password" autocomplete="current-password" required ${focus[1]}></label>
<button type="submit">Sign in</button>
</form>
<p class="note"><a href="/forgot">Forgot your password?</a> We email you a link to set a new one. You can also go back to Marbles and pick Sign in with Google.</p>
${derive}`,
	);
}

export function passwordForm(email: string, error: string): string {
	const shown = escape(email);
	return page(
		"Set your Marbles password",
		"password",
		`<h1>Set your password</h1>
<p class="lede">For ${shown}. You sign in to Marbles with it on each of your PCs.</p>
<p class="error" role="alert">${escape(error)}</p>
<form class="task" method="post" data-derive data-email="${shown}">
<input type="hidden" name="key">
<input type="email" value="${shown}" autocomplete="username" hidden readonly>
<label class="field">Password<input type="password" id="password" autocomplete="new-password" minlength="8" required autofocus aria-describedby="rule"><span class="hint" id="rule">At least 8 characters.</span></label>
<label class="field">Type it again<input type="password" id="again" autocomplete="new-password" minlength="8" required></label>
<button type="submit">Set password</button>
</form>
<p class="note">This link works once.</p>
${derive}`,
	);
}

export function passwordSet(email: string): string {
	return page(
		"Password set",
		"set",
		`<h1>Your password is set</h1>
<p class="lede">Sign in with ${escape(email)} and this password, in Marbles on each of your PCs or here on marbles.bar.</p>
<ul class="rows">
<li>${monitor}<span class="what"><b>In Marbles</b><span>Click Sign in to Marbles on your taskbar, then pick Sign in with email.</span></span></li>
<li>${browser}<span class="what"><b>On marbles.bar</b><span>See your access and your PCs, and download Marbles.</span></span><a class="ghost" href="/account">Open your account</a></li>
</ul>
<p class="note">You can close this tab.</p>`,
	);
}

export const linkExpired = page(
	"Link no longer works",
	"expired",
	`<h1>This link no longer works</h1>
<p class="lede">A password link works once, for 7 days. We can email you a new one.</p>
<a class="get" href="/forgot">Email me a new link</a>
<p class="note">Already set your password? <a href="/account">Sign in</a>.</p>`,
);

export const brokenSignIn = page(
	"Sign-in page broken",
	"broken",
	`<h1>This sign-in page didn't open right</h1>
<p class="lede">Go back to Marbles and pick Sign in with email again. It opens a fresh page.</p>
<p class="note">Signing in to your account on this website? <a href="/account">Sign in here</a>.</p>`,
);

export function mailOff(email: string): string {
	return page(
		"Stop Marbles emails",
		"mail",
		`<h1>Stop these emails?</h1>
<p class="lede">Marbles writes to ${escape(email)} when a new version is out and you haven't used Marbles in a while, at most once a month.</p>
<form class="task" method="post">
<button type="submit">Stop emails</button>
</form>
<p class="note">You can turn them back on from <a href="/account">your account</a>.</p>`,
	);
}

export const mailStopped = page(
	"Emails stopped",
	"mail",
	`<h1>Emails stopped</h1>
<p class="lede">Marbles won't email you about new versions anymore. Your invite and your marbles stay as they are.</p>
<p class="note">Changed your mind? Turn them back on from <a href="/account">your account</a>. You can close this tab.</p>`,
);

export const mailLinkBroken = page(
	"Link not found",
	"mail",
	`<h1>This link doesn't work</h1>
<p class="lede">It may have been cut short. Open it again from the email.</p>
<p class="note">Or turn the emails off from <a href="/account">your account</a>.</p>`,
);

export const notFound = page(
	"Page not found",
	"missing",
	`<h1>Nothing here</h1>
<p class="lede">This page doesn't exist, or it has moved.</p>
<a class="get" href="/">Go to the homepage</a>
<p class="note">Setting up Marbles? <a href="/guide">Getting started</a> walks you through it.</p>`,
);

export const privacy = page(
	"Marbles privacy policy",
	"privacy",
	`<h1>Privacy policy</h1>
<p class="note">Last updated 4 December 2026</p>

<h2>What Marbles is</h2>
<p>Marbles is a Windows app that shows small widgets in the empty space of the taskbar. During the beta, only invited people can use it.</p>

<h2>Asking for an invite</h2>
<p>If you leave your email on our homepage, our server keeps that email and when you left it, only to invite you to the beta. It is not shared, and not used for anything else.</p>

<h2>What our server keeps</h2>
<p>You sign in with your email and a password, or with Google, in Marbles or on your account page at marbles.bar. Our server, which runs on Cloudflare, keeps:</p>
<ul>
<li>your email address, to check that it is on the invite list;</li>
<li>if you set a password, a scrambled form of it that cannot be turned back into your password: your browser scrambles it 600,000 times before it leaves your PC, and the server scrambles the result again;</li>
<li>one record for each PC you sign in on: a random ID, a one-way hash of that PC's sign-in token, the PC's name, the Marbles version it runs, when it signed in and when it last checked in;</li>
<li>the days Marbles checked in on any of your PCs, for 90 days, so we can see how often testers use it. Marbles checks in when it starts and every 6 hours while it runs, and says nothing about what you do with it;</li>
<li>one record for each browser you sign in to your account page on: a one-way hash of its sign-in token and when it ends, 30 days later. The browser keeps the token in a cookie, which is the only cookie the account page sets.</li>
</ul>
<p>It does not keep your name, photo, your password itself or any Google token. It keeps more only when you send a crash report or feedback, below.</p>

<h2>Your Google Calendar</h2>
<p>If you allow it, Marbles reads your list of calendars and their events to show them on your taskbar. It asks Google for read-only access only.</p>
<ul>
<li>Calendar data goes straight from Google to the Marbles app on your PC. It never passes through our server and is never stored there.</li>
<li>The Google tokens that allow this stay on your PC, encrypted for your Windows user.</li>
<li>Calendar data is not sold, not shared, not used for ads, and not read by any person.</li>
</ul>
<p>Marbles' use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy">Google API Services User Data Policy</a>, including the Limited Use requirements.</p>

<h2>Emails from Marbles</h2>
<p>Our server notes when Marbles on any of your PCs last checked in. When a new version comes out and you haven't signed in yet, or Marbles hasn't run for two weeks, we email you what's new: at most once a month, and never again after three emails while you haven't used Marbles. Each email has a link that stops them for good. If you ask for a new password, we email you a link to set one, and note when, so nobody can send you more than one every 10 minutes. The emails are sent through Resend.</p>

<h2>Crash reports and feedback</h2>
<p>If Marbles closes unexpectedly, it asks whether to send a report the next time it starts. The Feedback marble sends what you type in it when you pick Send. Only then, our server keeps:</p>
<ul>
<li>your message, if you wrote one;</li>
<li>your setup: which marbles you have and where they sit, your Windows version, processor, memory and screens, and which AI tools Marbles found running, never what your marbles show;</li>
<li>the log of this Marbles session, unless you untick it: what Marbles did, and the names on your marbles, such as songs and AI sessions;</li>
<li>for a crash, a snapshot of the memory Marbles was using at that moment, which feedback carries only when you tick it;</li>
<li>your email, the PC's random ID and the Marbles version, so we can reply and match the report to a release.</li>
</ul>
<p>Marbles leaves your calendar out of its log, so a report never carries calendar data. Reports are read only to fix and improve Marbles, and deleted after 90 days.</p>

<h2>Who else sees your data</h2>
<p>Only the services that run Marbles: Cloudflare, which hosts the server, Resend, which sends our emails, and Google, if you sign in with Google or connect your Google Calendar.</p>

<h2>Removing your data</h2>
<p>Signing out in Marbles, or "Sign out this PC" on your account page, deletes that PC's record; signing out of the account page deletes that browser's, and changing your password there deletes every other browser's. Your account page also turns release emails off and on. To delete everything, email <a href="mailto:${CONTACT}">${CONTACT}</a>: your place on the invite list, your invite, your password, every PC and browser record, the days Marbles checked in and every report are deleted within 7 days. You can also remove Marbles' access to your Google account at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>`,
	`
${meta(
		"/privacy",
		"Marbles privacy policy",
		"What the Marbles server keeps about you, why, and how to delete it. Your Google Calendar goes straight to your PC and never passes through our server.",
	)}`,
);
