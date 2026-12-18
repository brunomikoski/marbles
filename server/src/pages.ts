import { icon, style } from "./guide";
import { meta } from "./site";

export const CONTACT = "badawe@gmail.com";

export const guideLink = `<nav class="scroll"><a href="/guide">Getting started</a></nav>`;

const look = `
.narrow{max-width:640px}
.narrow h1{font-size:clamp(44px,7vw,72px)}
.narrow h2{margin:44px 0 14px;font-size:24px}
.narrow ul:not([class]){margin:0 0 14px;padding-left:1.25rem;max-width:62ch}
.narrow ul:not([class]) li{margin:6px 0}
.narrow h2+.get{margin:0 0 10px}
.narrow .cmd pre{padding-right:16px}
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

export function page(title: string, id: string, body: string, head = ""): string {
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
<p class="note">Last updated 18 December 2026</p>

<h2>What Marbles is</h2>
<p>Marbles is a free, open source Windows app that shows small widgets in the empty space of the taskbar. It has no accounts: you don't sign in, and we don't hold anything about you. The code is at <a href="https://github.com/brunomikoski/marbles">github.com/brunomikoski/marbles</a>.</p>

<h2>This website</h2>
<p>marbles.bar is served by Cloudflare, which keeps its usual request logs: the address of the page asked for, the time, the IP address and the browser. The website sets no cookies, runs no analytics and collects no email address.</p>

<h2>The app</h2>
<p>Marbles has no account. What leaves your PC goes straight from the app to the service that needs it, and none of it passes through marbles.bar:</p>
<ul>
<li>Google Calendar, only if you connect Google, as described below;</li>
<li>weather, from Open-Meteo, for the cities you pick. When you pick automatic location, GeoJS is asked for your approximate location from your IP address;</li>
<li>prices, from CoinGecko for coins and AwesomeAPI for currencies;</li>
<li>a check for a new version on GitHub, every 6 hours.</li>
</ul>
<p>Each of those services sees what any website sees when you ask it for something, such as your IP address, and has its own privacy policy. Marbles sends nothing for feedback: if you want to report a problem or share an idea, you open an issue on GitHub yourself, and what you post there is public.</p>

<h2>Your Google Calendar</h2>
<p>If you allow it, Marbles reads your list of calendars and their events to show them on your taskbar. It asks Google for two read-only scopes only: <code>calendar.calendarlist.readonly</code>, to list your calendars so you can pick which to show, and <code>calendar.events.readonly</code>, to read the events of those calendars. It cannot change anything in your calendar.</p>
<ul>
<li>Calendar data goes straight from Google to the Marbles app on your PC. It never passes through our server and is never stored there.</li>
<li>The Google tokens that allow this stay on your PC, encrypted for your Windows user.</li>
<li>Calendar data is not sold, not shared, not used for ads, and not read by any person.</li>
</ul>
<p>Marbles' use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy">Google API Services User Data Policy</a>, including the Limited Use requirements.</p>

<h2>Removing access</h2>
<p>You can remove Marbles' access to your Google account at any time at <a href="https://myaccount.google.com/permissions">myaccount.google.com/permissions</a>.</p>

<h2>Records from before</h2>
<p>Marbles used to have an invite list, a waitlist and accounts. Marbles no longer uses them. Everyone on them gets one last email saying Marbles is open, and then those records, with every PC, report and sign-in they held, are deleted.</p>

<h2>Questions</h2>
<p>Write to <a href="mailto:${CONTACT}">${CONTACT}</a>.</p>

<h2>Changes</h2>
<p>Changes to this policy appear on this page, with a new date at the top.</p>`,
	`
${meta(
		"/privacy",
		"Marbles privacy policy",
		"Marbles has no accounts. What the website logs, what the app sends and to whom, and how your Google Calendar stays on your PC.",
	)}`,
);
