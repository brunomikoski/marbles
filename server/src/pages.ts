const CONTACT = "badawe@gmail.com";
export const PASSWORD_ROUNDS = 600_000;
export const PASSWORD_SALT = "marbles:";

export interface Loopback {
	redirect: string;
	challenge: string;
	state: string;
}

export function page(title: string, body: string, style = ""): string {
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<style>
body { font: 16px/1.6 system-ui, sans-serif; max-width: 40rem; margin: 3rem auto; padding: 0 1.25rem; color: #1d1d1f; background: #fbfbfd; }
h1 { font-size: 2rem; margin-bottom: 0.25rem; }
h2 { font-size: 1.15rem; margin-top: 2rem; }
a { color: #0a66d8; }
.muted { color: #6e6e73; }
textarea { box-sizing: border-box; width: 100%; min-height: 10rem; padding: 0.75rem 0.9rem; font: inherit; color: inherit; background: #fff; border: 1px solid #d2d2d7; border-radius: 12px; resize: vertical; }
textarea:focus { outline: none; border-color: #0a66d8; box-shadow: 0 0 0 3px rgba(10, 102, 216, 0.2); }
label { display: flex; gap: 0.5rem; align-items: center; margin: 0.75rem 0 1.25rem; }
button { font: inherit; font-weight: 600; color: #fff; background: #0a66d8; border: 0; border-radius: 980px; padding: 0.6rem 1.4rem; cursor: pointer; }
button:hover { background: #0857b8; }
button:disabled { opacity: 0.6; cursor: default; }
.error { color: #c4271c; }
.error:empty { display: none; }
.field { display: block; margin: 0 0 1rem; font-weight: 600; }
.field input { display: block; box-sizing: border-box; width: 100%; margin-top: 0.35rem; padding: 0.7rem 0.9rem; font: inherit; font-weight: 400; color: inherit; background: #fff; border: 1px solid #d2d2d7; border-radius: 12px; }
.field input:focus { outline: none; border-color: #0a66d8; box-shadow: 0 0 0 3px rgba(10, 102, 216, 0.2); }
${style}</style>
</head>
<body>
${body}
</body>
</html>`;
}

function escape(text: string): string {
	return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

const derive = `<script>
const form = document.querySelector("form[data-derive]");
const button = form.querySelector("button");
const said = document.querySelector(".error");
const label = button.textContent;
addEventListener("pageshow", () => {
	button.disabled = false;
	button.textContent = label;
});
form.addEventListener("submit", async (event) => {
	event.preventDefault();
	const password = form.querySelector("#password").value.normalize("NFC");
	const again = form.querySelector("#again");
	if (again && again.value.normalize("NFC") !== password) {
		said.textContent = "The two passwords are different. Type the same one twice.";
		return;
	}
	const email = (form.dataset.email || form.querySelector("#email").value).trim().toLowerCase();
	button.disabled = true;
	button.textContent = "One moment…";
	const encoder = new TextEncoder();
	const material = await crypto.subtle.importKey("raw", encoder.encode(password), "PBKDF2", false, ["deriveBits"]);
	const salt = encoder.encode("${PASSWORD_SALT}" + email);
	const bits = await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt, iterations: ${PASSWORD_ROUNDS} }, material, 256);
	const key = btoa(String.fromCharCode(...new Uint8Array(bits))).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
	form.elements.key.value = key;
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
		`<h1>Sign in to Marbles</h1>
<p class="muted">With your email and the password you set from your invite.</p>
<p class="error" role="alert">${escape(error)}</p>
<form method="post" action="/signin" data-derive>
<input type="hidden" name="redirect" value="${to.redirect}">
<input type="hidden" name="challenge" value="${to.challenge}">
<input type="hidden" name="state" value="${to.state}">
<input type="hidden" name="key">
<label class="field">Email<input type="email" id="email" name="email" value="${escape(email)}" autocomplete="username" required ${focus[0]}></label>
<label class="field">Password<input type="password" id="password" autocomplete="current-password" required ${focus[1]}></label>
<button type="submit">Sign in</button>
</form>
<p class="muted">Forgot your password? Reply to your invite and ask for a new link. You can also go back to Marbles and pick Sign in with Google.</p>
${derive}`,
	);
}

export function passwordForm(email: string, error: string): string {
	const shown = escape(email);
	return page(
		"Set your Marbles password",
		`<h1>Set your password</h1>
<p class="muted">For ${shown}. You sign in to Marbles with it on each of your PCs.</p>
<p class="error" role="alert">${escape(error)}</p>
<form method="post" data-derive data-email="${shown}">
<input type="hidden" name="key">
<input type="email" value="${shown}" autocomplete="username" hidden readonly>
<label class="field">Password<input type="password" id="password" autocomplete="new-password" minlength="8" required autofocus></label>
<label class="field">Type it again<input type="password" id="again" autocomplete="new-password" minlength="8" required></label>
<button type="submit">Set password</button>
</form>
<p class="muted">At least 8 characters. This link works once.</p>
${derive}`,
	);
}

export function passwordSet(email: string): string {
	return page(
		"Password set",
		`<h1>Your password is set</h1>
<p>Go back to Marbles, pick Sign in with email, and use ${escape(email)} with this password. You can close this tab.</p>`,
	);
}

export const linkExpired = page(
	"Link expired",
	`<h1>This link has expired</h1>
<p>A password link works once, for 7 days. Reply to your invite and ask for a new one.</p>`,
);

export const brokenSignIn = page(
	"Sign-in link broken",
	`<h1>This sign-in page didn't open right</h1>
<p>Go back to Marbles and pick Sign in with email again.</p>`,
);

export const home = page(
	"Marbles",
	`<h1>Marbles</h1>
<p>Small live widgets for the empty space in the Windows 11 taskbar: your calendar, what's playing, timers and the AI agents you run.</p>
<p>Marbles is in a private, invite-only beta.</p>
<p><a href="/guide">Getting started</a> · <a href="/privacy">Privacy policy</a></p>`,
);

export function showcaseGate(error: string): string {
	return page(
		"Marbles showcase",
		`<h1>Marbles showcase</h1>
<p class="muted">A first look at Marbles, shared with friends. Type the password that came with the link.</p>
<p class="error" role="alert">${escape(error)}</p>
<form method="post" action="/showcase">
<label class="field">Password<input type="password" name="password" autocomplete="current-password" required autofocus></label>
<button type="submit">Show me</button>
</form>`,
	);
}

export function feedback(error: string): string {
	let said = "";
	if (error) {
		said = `<p class="error">${error}</p>`;
	}
	return page(
		"Send feedback to Marbles",
		`<h1>Send feedback</h1>
<p class="muted">What happened, what you expected, or what you would like Marbles to do. We read every message.</p>
${said}<form method="post">
<textarea name="message" required maxlength="10000" autofocus placeholder="Tell us here"></textarea>
<label><input type="checkbox" name="log" checked> Attach the log of this Marbles session</label>
<button type="submit">Send feedback</button>
</form>
<p class="muted">The log shows what Marbles did and the names on your marbles, such as songs and AI sessions. It never includes your calendar. <a href="/privacy">Privacy policy</a></p>`,
	);
}

export const thanks = page(
	"Thanks",
	`<h1>Thanks</h1>
<p>Your feedback reached us. You can close this tab.</p>`,
);

export const expired = page(
	"Link expired",
	`<h1>This link has expired</h1>
<p>Feedback links work for a day. In Marbles, right-click a marble and pick Send feedback again.</p>`,
);

export const privacy = page(
	"Marbles privacy policy",
	`<h1>Privacy policy</h1>
<p class="muted">Last updated 3 December 2026</p>

<h2>What Marbles is</h2>
<p>Marbles is a Windows app that shows small widgets in the empty space of the taskbar. During the beta, only invited people can use it.</p>

<h2>What our server keeps</h2>
<p>You sign in with your email and a password, or with Google. Our server, which runs on Cloudflare, keeps:</p>
<ul>
<li>your email address, to check that it is on the invite list;</li>
<li>if you set a password, a scrambled form of it that cannot be turned back into your password: your browser scrambles it 600,000 times before it leaves your PC, and the server scrambles the result again;</li>
<li>one record for each PC you sign in on: a random ID, a one-way hash of that PC's sign-in token, the PC's name, when it signed in and when it last checked in.</li>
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

<h2>Crash reports and feedback</h2>
<p>If Marbles closes unexpectedly, it asks whether to send a report the next time it starts. When you pick Send feedback, a page opens where you write to us. Only then, our server keeps:</p>
<ul>
<li>your message, if you wrote one;</li>
<li>the log of that Marbles session, unless you untick it: what Marbles did, and the names on your marbles, such as songs and AI sessions;</li>
<li>for a crash, a snapshot of the memory Marbles was using at that moment;</li>
<li>your email, the PC's random ID and the Marbles version, so we can reply and match the report to a release.</li>
</ul>
<p>Marbles leaves your calendar out of its log, so a report never carries calendar data. Reports are read only to fix and improve Marbles, and deleted after 90 days.</p>

<h2>Who else sees your data</h2>
<p>Only the services that run Marbles: Cloudflare, which hosts the server, and Google, if you sign in with Google or connect your Google Calendar.</p>

<h2>Removing your data</h2>
<p>Signing out in Marbles deletes that PC's record. To delete everything, email <a href="mailto:${CONTACT}">${CONTACT}</a>: your invite, your password, every PC record and every report are deleted within 7 days. You can also remove Marbles' access to your Google account at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>

<p><a href="/">Marbles</a></p>`,
);
