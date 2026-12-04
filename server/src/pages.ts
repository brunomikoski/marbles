export const CONTACT = "badawe@gmail.com";
export const PASSWORD_ROUNDS = 600_000;
export const PASSWORD_SALT = "marbles:";

export interface Loopback {
	redirect: string;
	challenge: string;
	state: string;
}

function page(title: string, body: string): string {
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
</style>
</head>
<body>
${body}
</body>
</html>`;
}

export function escape(text: string): string {
	return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

export const derive = `<script>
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
<p class="muted"><a href="/forgot">Forgot your password?</a> We email you a link to set a new one. You can also go back to Marbles and pick Sign in with Google.</p>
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
<p>Go back to Marbles, pick Sign in with email, and use ${escape(email)} with this password. You can close this tab.</p>
<p class="muted">Or <a href="/account">open your account</a> on marbles.bar to see your PCs and download Marbles.</p>`,
	);
}

export const linkExpired = page(
	"Link expired",
	`<h1>This link has expired</h1>
<p>A password link works once, for 7 days. <a href="/forgot">Ask for a new one</a> with your email.</p>`,
);

export const brokenSignIn = page(
	"Sign-in link broken",
	`<h1>This sign-in page didn't open right</h1>
<p>Go back to Marbles and pick Sign in with email again.</p>`,
);

export function mailOff(email: string): string {
	return page(
		"Stop Marbles emails",
		`<h1>Stop these emails?</h1>
<p class="muted">Marbles writes to ${escape(email)} when a new version is out and you haven't used Marbles in a while, at most once a month.</p>
<form method="post">
<button type="submit">Stop emails</button>
</form>`,
	);
}

export const mailStopped = page(
	"Emails stopped",
	`<h1>Done</h1>
<p>Marbles won't email you about new versions again. Your invite and your marbles stay as they are. You can close this tab.</p>`,
);

export const mailLinkBroken = page(
	"Link not found",
	`<h1>This link doesn't work</h1>
<p>It may have been cut short. Open it again from the email.</p>`,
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

export const privacy = page(
	"Marbles privacy policy",
	`<h1>Privacy policy</h1>
<p class="muted">Last updated 3 December 2026</p>

<h2>What Marbles is</h2>
<p>Marbles is a Windows app that shows small widgets in the empty space of the taskbar. During the beta, only invited people can use it.</p>

<h2>Asking for an invite</h2>
<p>If you leave your email on our homepage, our server keeps that email and when you left it, only to invite you to the beta. It is not shared, and not used for anything else.</p>

<h2>What our server keeps</h2>
<p>You sign in with your email and a password, or with Google, in Marbles or on your account page at marbles.bar. Our server, which runs on Cloudflare, keeps:</p>
<ul>
<li>your email address, to check that it is on the invite list;</li>
<li>if you set a password, a scrambled form of it that cannot be turned back into your password: your browser scrambles it 600,000 times before it leaves your PC, and the server scrambles the result again;</li>
<li>one record for each PC you sign in on: a random ID, a one-way hash of that PC's sign-in token, the PC's name, when it signed in and when it last checked in;</li>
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
<p>Our server notes when Marbles on any of your PCs last checked in. When a new version comes out and you haven't signed in yet, or Marbles hasn't run for two weeks, we email you what's new: at most once a month, and never again after three emails while you haven't used Marbles. Each email has a link that stops them for good. If you ask for a new password, we email you a link to set one, and note when, so nobody can send you more than one every 10 minutes. The emails are sent through Cloudflare.</p>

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
<p>Only the services that run Marbles: Cloudflare, which hosts the server and sends our emails, and Google, if you sign in with Google or connect your Google Calendar.</p>

<h2>Removing your data</h2>
<p>Signing out in Marbles, or "Sign out this PC" on your account page, deletes that PC's record; signing out of the account page deletes that browser's. Your account page also turns release emails off and on. To delete everything, email <a href="mailto:${CONTACT}">${CONTACT}</a>: your place on the invite list, your invite, your password, every PC and browser record and every report are deleted within 7 days. You can also remove Marbles' access to your Google account at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>

<p><a href="/">Marbles</a></p>`,
);
