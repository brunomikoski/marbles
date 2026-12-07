import { ago, day, signedInAs } from "./account";
import { check } from "./guide";
import { CONTACT, escape, monitor, notFound, shell } from "./pages";
import { inviteWaiting, Invited } from "./release";
import { html } from "./respond";

const DAY = 24 * 3600;
const WEEK = 7 * DAY;
const NOTHING: Invited = { sent: [], failed: [], released: true };
const envelope = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.75" y="3.25" width="12.5" height="9.5" rx="1.5"/><path d="M2.25 4l5.75 4.5L13.75 4"/></svg>`;

interface Waiting {
	email: string;
	added_at: number;
}

interface Tester {
	email: string;
	added_at: number;
	seen_at: number | null;
	access_until: number | null;
	pcs: number;
	days: number;
	versions: string | null;
}

export async function testersPage(request: Request, db: D1Database, now: number): Promise<Response> {
	const refused = await guard(request, db, now);
	if (refused) {
		return refused;
	}
	return page(await view(db, now, NOTHING));
}

export async function inviteAll(request: Request, db: D1Database, key: string | undefined, now: number, origin: string): Promise<Response> {
	const refused = await guard(request, db, now);
	if (refused) {
		return refused;
	}
	return page(await view(db, now, await inviteWaiting(db, key, now, origin)));
}

async function guard(request: Request, db: D1Database, now: number): Promise<Response | null> {
	const email = await signedInAs(request, db, now);
	if (!email) {
		return new Response(null, { status: 303, headers: { location: "/account" } });
	}
	if (email.toLowerCase() !== CONTACT) {
		return html(notFound, 404);
	}
	return null;
}

function page(body: string): Response {
	return html(body, 200, { "cache-control": "no-store" });
}

async function view(db: D1Database, now: number, invited: Invited): Promise<string> {
	const [waiting, testers] = await db.batch([
		db.prepare("select email, added_at from waitlist where not exists (select 1 from invites where invites.email = waitlist.email) order by added_at desc"),
		db.prepare(
			"select invites.email as email, invites.added_at as added_at, invites.seen_at as seen_at, invites.access_until as access_until, (select count(*) from devices where devices.email = invites.email) as pcs, (select count(*) from checkins where checkins.email = invites.email and checkins.day > ?) as days, (select group_concat(distinct devices.version) from devices where devices.email = invites.email and devices.version != '') as versions from invites where invites.email != ? order by invites.seen_at is null, invites.seen_at desc, invites.added_at desc",
		).bind(Math.floor(now / DAY) - 7, CONTACT),
	]);
	const people = testers.results as Tester[];
	const opened = people.filter((tester) => tester.seen_at !== null).length;
	const week = people.filter((tester) => tester.seen_at !== null && tester.seen_at > now - WEEK).length;
	return shell(
		"Marbles testers",
		`<a class="out" href="/account">Your account</a>`,
		`<main class="band" id="testers"><div class="wrap narrow">
<h1>Testers</h1>
<p class="lede">${people.length} invited · ${opened} opened Marbles · ${week} used it in the last 7 days.</p>
<h2>Waiting for an invite</h2>
${outcome(invited)}
${waitingList(waiting.results as Waiting[], now)}
<h2>Invited</h2>
${testerList(people, now)}
</div></main>`,
	);
}

function outcome(invited: Invited): string {
	if (!invited.released) {
		return `<p class="error" role="alert">No version is out yet, so there is no invite email to send.</p>`;
	}
	let out = "";
	if (invited.sent.length > 0) {
		out += `<p class="saved" role="status"><span class="mb done">${check}<b>Invited ${invited.sent.length}</b></span><span>Each got the invite email, with a link to set a password, and access for life.</span></p>`;
	}
	if (invited.failed.length > 0) {
		const names = invited.failed.map((failure) => `${escape(failure.email)} (${escape(failure.error)})`).join(", ");
		out += `<p class="error" role="alert">Resend didn't send to ${names}. They are still waiting: try again later.</p>`;
	}
	return out;
}

function waitingList(waiting: Waiting[], now: number): string {
	if (waiting.length === 0) {
		return `<p class="say">Nobody is waiting. New sign-ups from the homepage show here.</p>`;
	}
	const rows = waiting
		.map((person) => `<li>${envelope}<span class="what"><b>${escape(person.email)}</b><span>Asked ${ago(person.added_at, now)}</span></span></li>`)
		.join("\n");
	let label = `Invite all ${waiting.length}`;
	if (waiting.length === 1) {
		label = "Invite";
	}
	return `<form class="task" method="post" action="/admin/invite" onsubmit="this.querySelector('button').disabled = true"><button type="submit">${label}</button></form>
<p class="note">Each gets the invite email with a link to set a password, and access for life.</p>
<ul class="rows">
${rows}
</ul>`;
}

function testerList(people: Tester[], now: number): string {
	if (people.length === 0) {
		return `<p class="say">Nobody is invited yet.</p>`;
	}
	const rows = people.map((tester) => `<li>${monitor}<span class="what"><b>${escape(tester.email)}</b><span>${status(tester, now)}</span></span>${chip(tester, now)}</li>`).join("\n");
	return `<ul class="rows">
${rows}
</ul>
<p class="note">Marbles checks in when it starts and every 6 hours while it runs, so "last seen" is when it last ran, to within 6 hours. The days it ran are kept for 90 days.</p>`;
}

function status(tester: Tester, now: number): string {
	let said = `Invited ${ago(tester.added_at, now)}, hasn't opened Marbles yet`;
	if (tester.seen_at !== null) {
		said = `Last seen ${ago(tester.seen_at, now)} · used ${tester.days} of the last 7 days · ${pcs(tester.pcs)}${on(tester.versions)}`;
	}
	if (tester.access_until !== null && tester.access_until <= now) {
		said += ` · access ended ${day(tester.access_until)}`;
	}
	return said;
}

function pcs(count: number): string {
	if (count === 0) {
		return "signed out on every PC";
	}
	if (count === 1) {
		return "1 PC";
	}
	return `${count} PCs`;
}

function on(versions: string | null): string {
	if (!versions) {
		return "";
	}
	return ` on ${escape(versions.replaceAll(",", ", "))}`;
}

function chip(tester: Tester, now: number): string {
	if (tester.seen_at === null) {
		return `<span class="mb"><b>Not yet</b></span>`;
	}
	if (tester.seen_at > now - WEEK) {
		return `<span class="mb done"><b>Using</b></span>`;
	}
	return `<span class="mb"><b>Away</b></span>`;
}
