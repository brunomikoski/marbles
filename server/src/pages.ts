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

export const privacy = page(
	"Marbles privacy policy",
	`<h1>Privacy policy</h1>
<p class="muted">Last updated 2 December 2026</p>

<h2>What Marbles is</h2>
<p>Marbles is a Windows app that shows small widgets in the empty space of the taskbar. During the beta, only invited people can use it.</p>

<h2>What our server keeps</h2>
<p>When you sign in with Google, our server, which runs on Cloudflare, checks your Google sign-in and keeps:</p>
<ul>
<li>your email address, to check that it is on the invite list;</li>
<li>one record for each PC you sign in on: a random ID, a one-way hash of that PC's sign-in token, the PC's name, when it signed in and when it last checked in.</li>
</ul>
<p>That is all. It does not keep your name, photo, password or any Google token.</p>

<h2>Your Google Calendar</h2>
<p>If you allow it, Marbles reads your list of calendars and their events to show them on your taskbar. It asks Google for read-only access only.</p>
<ul>
<li>Calendar data goes straight from Google to the Marbles app on your PC. It never passes through our server and is never stored there.</li>
<li>The Google tokens that allow this stay on your PC, encrypted for your Windows user.</li>
<li>Calendar data is not sold, not shared, not used for ads, and not read by any person.</li>
</ul>
<p>Marbles' use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy">Google API Services User Data Policy</a>, including the Limited Use requirements.</p>

<h2>Who else sees your data</h2>
<p>Only the services that run Marbles: Cloudflare, which hosts the server, and Google, for sign-in and your calendar.</p>

<h2>Removing your data</h2>
<p>Signing out in Marbles deletes that PC's record. To delete everything, email <a href="mailto:${CONTACT}">${CONTACT}</a>: your invite and every PC record are deleted within 7 days. You can also remove Marbles' access to your Google account at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>

<p><a href="/">Marbles</a></p>`,
);
