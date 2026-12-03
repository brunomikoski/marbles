const CONTACT = "badawe@gmail.com";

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
.error { color: #c4271c; }
</style>
</head>
<body>
${body}
</body>
</html>`;
}

export const home = page(
	"Marbles",
	`<h1>Marbles</h1>
<p>Small live widgets for the empty space in the Windows 11 taskbar: your calendar, what's playing, timers and the AI agents you run.</p>
<p>Marbles is in a private, invite-only beta.</p>
<p><a href="/privacy">Privacy policy</a></p>`,
);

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
<p>When you sign in with Google, our server, which runs on Cloudflare, checks your Google sign-in and keeps:</p>
<ul>
<li>your email address, to check that it is on the invite list;</li>
<li>one record for each PC you sign in on: a random ID, a one-way hash of that PC's sign-in token, the PC's name, when it signed in and when it last checked in.</li>
</ul>
<p>It does not keep your name, photo, password or any Google token. It keeps more only when you send a crash report or feedback, below.</p>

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
<p>Only the services that run Marbles: Cloudflare, which hosts the server, and Google, for sign-in and your calendar.</p>

<h2>Removing your data</h2>
<p>Signing out in Marbles deletes that PC's record. To delete everything, email <a href="mailto:${CONTACT}">${CONTACT}</a>: your invite, every PC record and every report are deleted within 7 days. You can also remove Marbles' access to your Google account at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>

<p><a href="/">Marbles</a></p>`,
);
