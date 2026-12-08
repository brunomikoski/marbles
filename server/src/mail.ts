import { installLine } from "./guide";
import { escape } from "./pages";

export const SHOWN = 6;
const HEADLINE_LIMIT = 160;
const TERSE = 24;

export type Kind = "new" | "back" | "invite";

export interface Release {
	version: string;
	notes: string;
}

export interface Letter {
	kind: Kind;
	releases: Release[];
	password: string;
	stop: string;
	origin: string;
}

export interface Mail {
	subject: string;
	html: string;
	text: string;
}

const UI = "'Segoe UI Variable Text','Segoe UI',Inter,-apple-system,Roboto,Helvetica,Arial,sans-serif";
const DISPLAY = "'Segoe UI Variable Display','Segoe UI',Inter,-apple-system,Roboto,Helvetica,Arial,sans-serif";
const MONO = "'Cascadia Mono',Consolas,Menlo,monospace";
const BG = "#111112";
const INK = "#ededed";
const INK2 = "#a1a1a6";
const INK3 = "#85858b";
const RULE = "#252527";
const ACC = "#f2f2f2";
const MARBLE = "#323232";
const DONE = "#30D158";

interface Parts {
	top: string[];
	rest: string[];
}

function parts(notes: string): Parts {
	const out: Parts = { top: [], rest: [] };
	let top = false;
	for (const line of notes.split("\n")) {
		if (line.startsWith("### ")) {
			top = line.slice(4).trim() === "Highlights";
			continue;
		}
		if (!line.startsWith("- ")) {
			continue;
		}
		const text = headline(line.slice(2).trim());
		if (text.length === 0) {
			continue;
		}
		if (top) {
			out.top.push(text);
			continue;
		}
		out.rest.push(text);
	}
	return out;
}

export function headlines(notes: string): string[] {
	const { top, rest } = parts(notes);
	if (top.length > 0) {
		return top;
	}
	return rest;
}

function headline(item: string): string {
	let sentence = first(item);
	if (sentence.length < TERSE) {
		sentence = `${sentence} ${first(item.slice(sentence.length).trim())}`.trim();
	}
	if (sentence.length <= HEADLINE_LIMIT) {
		return sentence;
	}
	const cut = sentence.slice(0, HEADLINE_LIMIT - 1);
	return `${cut.slice(0, cut.lastIndexOf(" "))}…`;
}

function first(text: string): string {
	return (/^(.+?[.!?])(?=\s)/.exec(text)?.[1] ?? text).replace(/:$/, ".");
}

function inline(md: string): string {
	return escape(md)
		.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
		.replace(/\*\*([^*]+)\*\*/g, "$1")
		.replace(/`([^`]+)`/g, `<span style="font-family:${MONO};font-size:14px;color:${INK};">$1</span>`);
}

function plain(md: string): string {
	return md
		.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
		.replace(/\*\*([^*]+)\*\*/g, "$1")
		.replace(/`([^`]+)`/g, "$1");
}

interface News {
	title: string;
	lines: string[];
	total: number;
	link: string;
}

function news(releases: Release[], kind: Kind, origin: string): News {
	const split = releases.map((release) => parts(release.notes));
	const lit = split.filter((part) => part.top.length > 0);
	let lines = split.flatMap((part) => part.rest);
	if (lit.length > 0) {
		lines = lit.flatMap((part) => part.top);
	}
	const total = split.reduce((sum, part) => sum + part.rest.length, 0);
	let title = `What's new in ${releases[0].version}`;
	let link = `${origin}/changelog#${releases[0].version}`;
	if (releases.length > 1) {
		title = "What's new since you last used Marbles";
		link = `${origin}/changelog`;
	}
	if (kind === "invite") {
		title = "What's in this build";
	}
	return { title, lines: lines.slice(0, SHOWN), total, link };
}

export function develop(version: string): boolean {
	return version.includes("-dev");
}

interface Words {
	subject: string;
	title: string;
	lede: string;
	why: string;
	marble: string;
}

const SIGN_IN = `<b style="font-weight:600;">Sign in to Marbles</b>`;

function invite(version: string): Words {
	const why = "You get this because you're on the Marbles beta invite list.";
	if (develop(version)) {
		return {
			subject: `Your invite to the Marbles alpha (${version})`,
			title: "The Marbles alpha is ready",
			lede: `You're on the Marbles beta list, and the first build is out: ${version}, a develop alpha. Expect rough edges: some things will break or look unfinished, and we're looking for your feedback on all of it. Installing takes about two minutes, and you'll see the marble below on your taskbar.`,
			why,
			marble: SIGN_IN,
		};
	}
	return {
		subject: `Your invite to Marbles ${version}`,
		title: `Marbles ${version} is ready`,
		lede: "You're on the Marbles beta list, and your spot is ready. Installing takes about two minutes, and you'll see the marble below on your taskbar.",
		why,
		marble: SIGN_IN,
	};
}

function words(letter: Letter): Words {
	const version = letter.releases[0].version;
	if (letter.kind === "invite") {
		return invite(version);
	}
	if (letter.kind === "new") {
		return {
			subject: `Marbles ${version} is out, and your spot is waiting`,
			title: `Marbles ${version} is out`,
			lede: "Your invite to the Marbles beta is still open. Installing takes about two minutes, and you'll see the marble below on your taskbar.",
			why: "You get this because you're invited to the Marbles beta and haven't signed in yet.",
			marble: SIGN_IN,
		};
	}
	return {
		subject: `What's new in Marbles ${version}`,
		title: `Marbles ${version} is out`,
		lede: `Marbles hasn't run on your PC for a while. It updates itself when it starts: open it from the Start menu and ${version} arrives on its own. Removed it? Install it again with the line below.`,
		why: "You get this because you're invited to the Marbles beta and Marbles hasn't run on your PC lately.",
		marble: `<span style="color:${DONE};font-weight:700;">&#10003;</span>&nbsp;&nbsp;<b style="font-weight:600;">Updated to ${escape(version)}</b>&nbsp;&nbsp;<span style="color:#bcc0c8;">What's new</span>`,
	};
}

interface Step {
	lead: string;
	rest: string;
	text: string;
}

function steps(letter: Letter): Step[] {
	if (letter.kind === "back") {
		return [];
	}
	let password = "";
	let passwordText = "";
	if (letter.password) {
		password = ` No password yet? <a href="${letter.password}" style="color:${ACC};">Set one</a>. The link works once, for 7 days.`;
		passwordText = ` No password yet? Set one, once, within 7 days: ${letter.password}`;
	}
	if (letter.password && letter.kind === "invite") {
		password = ` To use email, <a href="${letter.password}" style="color:${ACC};">set your password</a> first. The link is yours alone and works once, for 7 days.`;
		passwordText = ` To use email, set your password first. The link is yours alone and works once, for 7 days: ${letter.password}`;
	}
	const guide = `${letter.origin}/guide`;
	const listed = [
		{
			lead: "Click Sign in to Marbles",
			rest: ` on your taskbar and pick Google or email.${password}`,
			text: `Click Sign in to Marbles on your taskbar and pick Google or email.${passwordText}`,
		},
		{
			lead: "Hover a marble",
			rest: ` to see more, and drag it to move it. <a href="${guide}" style="color:${ACC};">Getting started</a> shows the rest.`,
			text: `Hover a marble to see more, and drag it to move it. Getting started shows the rest: ${guide}`,
		},
	];
	if (letter.kind !== "invite") {
		return listed;
	}
	listed.push({
		lead: "Tell us what you think",
		rest: `: click the Feedback marble, the speech bubble by the tray, or right-click the Marbles icon by the clock and pick Send feedback. Write what broke, what confused you or what you'd like Marbles to do; it sends Marbles' log along, so we see what you saw. Or just reply to this email.`,
		text: `Tell us what you think: click the Feedback marble, the speech bubble by the tray, or right-click the Marbles icon by the clock and pick Send feedback. Write what broke, what confused you or what you'd like Marbles to do; it sends Marbles' log along. Or just reply to this email.`,
	});
	return listed;
}

export function compose(letter: Letter): Mail {
	const said = words(letter);
	const told = news(letter.releases, letter.kind, letter.origin);
	const listed = steps(letter);
	return {
		subject: said.subject,
		html: page(said, told, listed, letter, said.title),
		text: text(said, told, listed, letter, said.title),
	};
}

function page(said: Words, told: News, listed: Step[], letter: Letter, title: string): string {
	let preheader = plain(told.lines[0] ?? said.lede);
	if (letter.kind === "invite") {
		preheader = said.lede;
	}
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<meta name="supported-color-schemes" content="dark">
<title>${escape(said.subject)}</title>
</head>
<body style="margin:0;padding:0;background-color:${BG};">
<div style="display:none;max-height:0;overflow:hidden;opacity:0;">${escape(preheader)}</div>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="${BG}" style="background-color:${BG};background-image:linear-gradient(${BG},${BG});">
<tr><td align="center" style="padding:32px 16px 40px;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:560px;font-family:${UI};color:${INK};">
${brand(letter.origin)}
<tr><td style="padding:0 0 14px;font:600 36px/1.05 ${DISPLAY};letter-spacing:-0.02em;color:${INK};">${escape(title)}</td></tr>
<tr><td style="padding:0 0 24px;font:17px/1.55 ${UI};color:${INK2};">${escape(said.lede)}</td></tr>
<tr><td style="padding:0 0 28px;">${desk(said.marble)}</td></tr>
<tr><td style="padding:0 0 ${gap(listed)};">${install(letter.origin)}</td></tr>
${stepRows(listed)}
${newsRows(told)}
<tr><td style="padding:28px 0 0;border-top:1px solid ${RULE};font:13px/1.6 ${UI};color:${INK3};">${escape(said.why)} We write at most once a month, only when there's a new version. <a href="${letter.stop}" style="color:${INK3};">Stop these emails</a>. Questions? Reply to this email.</td></tr>
</table>
</td></tr>
</table>
</body>
</html>`;
}

function gap(listed: Step[]): string {
	if (listed.length === 0) {
		return "36px";
	}
	return "28px";
}

function desk(marble: string): string {
	const app = (colour: string) =>
		`<td width="22" height="22" bgcolor="${colour}" style="width:22px;height:22px;border-radius:6px;background-color:${colour};font-size:0;line-height:0;">&nbsp;</td><td width="12" style="width:12px;font-size:0;">&nbsp;</td>`;
	return `<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="#2a4a8a" style="border-radius:14px;background-color:#2a4a8a;background-image:linear-gradient(#0f2350,#3b5fa8 62%,#eaa181);">
<tr><td height="96" style="height:96px;font-size:0;line-height:0;">&nbsp;</td></tr>
<tr><td bgcolor="#202022" style="background-color:#202022;border-top:1px solid #34373d;border-radius:0 0 14px 14px;padding:8px 8px 8px 14px;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0"><tr>
<td style="width:102px;"><table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr>${app("#444446")}${app("#3b82c4")}${app("#d4a541")}</tr></table></td>
<td align="right"><table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td bgcolor="${MARBLE}" style="background-color:${MARBLE};border-radius:16px;padding:8px 14px;font:13px/16px ${UI};color:${INK};white-space:nowrap;">${marble}</td></tr></table></td>
</tr></table>
</td></tr>
</table>`;
}

const OPEN = "Press the Windows key, type PowerShell and press Enter. Paste this line and press Enter:";
const FINE = "For Windows 11. It installs for you alone, with no admin rights, and connects Claude Code and the Claude Desktop app if you use them.";

function install(origin: string): string {
	const script = `${origin}/install.ps1`;
	const line = installLine(origin).replace(script, `<a href="${script}" style="color:${INK};text-decoration:none;">${script}</a>`);
	return `<p style="margin:0 0 12px;font:16px/1.55 ${UI};color:${INK2};"><b style="font-weight:600;color:${INK};">Install with one line.</b> ${OPEN}</p>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0"><tr><td bgcolor="#1c1c1e" style="border-radius:12px;background-color:#1c1c1e;border:1px solid ${RULE};padding:14px 16px;font:15px/1.5 ${MONO};color:${INK};">${line}</td></tr></table>
<p style="margin:10px 0 0;font:13px/1.5 ${UI};color:${INK3};">${FINE} <a href="${script}" style="color:${INK3};">Read what it runs</a>.</p>`;
}

function button(href: string, label: string): string {
	return `<table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td bgcolor="${ACC}" style="border-radius:24px;background-color:${ACC};"><a href="${href}" style="display:inline-block;padding:14px 28px;font:600 16px/20px ${UI};color:#141415;text-decoration:none;border-radius:24px;">${label}</a></td></tr></table>`;
}

function stepRows(listed: Step[]): string {
	if (listed.length === 0) {
		return "";
	}
	const rows = listed
		.map(
			(step, index) =>
				`<tr><td width="30" valign="top" style="width:30px;padding:0 0 18px;"><table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr><td width="30" height="30" align="center" bgcolor="${MARBLE}" style="width:30px;height:30px;border-radius:15px;background-color:${MARBLE};font:600 14px/30px ${DISPLAY};color:${INK};">${index + 1}</td></tr></table></td><td valign="top" style="padding:4px 0 18px 16px;font:16px/1.55 ${UI};color:${INK2};"><b style="font-weight:600;color:${INK};">${step.lead}</b>${step.rest}</td></tr>`,
		)
		.join("\n");
	return `<tr><td style="padding:0 0 18px;"><table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0">
${rows}
</table></td></tr>`;
}

function newsRows(told: News): string {
	if (told.lines.length === 0) {
		return "";
	}
	const rows = told.lines
		.map((line) => `<tr><td style="padding:12px 0;border-top:1px solid ${RULE};font:15px/1.5 ${UI};color:${INK2};">${inline(line)}</td></tr>`)
		.join("\n");
	let more = "";
	if (told.total > told.lines.length) {
		more = `<tr><td style="padding:12px 0 0;border-top:1px solid ${RULE};font:15px/1.5 ${UI};"><a href="${told.link}" style="color:${ACC};">See all ${told.total} changes</a></td></tr>`;
	}
	return `<tr><td style="padding:0 0 36px;">
<p style="margin:0 0 12px;font:600 22px/1.15 ${DISPLAY};letter-spacing:-0.01em;color:${INK};">${escape(told.title)}</p>
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0">
${rows}
${more}
</table>
</td></tr>`;
}

function text(said: Words, told: News, listed: Step[], letter: Letter, title: string): string {
	const parts = [title, said.lede, `Install Marbles. ${OPEN}

${installLine(letter.origin)}

${FINE} Read what it runs: ${letter.origin}/install.ps1`];
	if (listed.length > 0) {
		parts.push(listed.map((step, index) => `${index + 1}. ${step.text}`).join("\n"));
	}
	if (told.lines.length > 0) {
		let list = `${told.title}\n${told.lines.map((line) => `- ${plain(line)}`).join("\n")}`;
		if (told.total > told.lines.length) {
			list += `\nSee all ${told.total} changes: ${told.link}`;
		}
		parts.push(list);
	}
	parts.push(`--\n${said.why} We write at most once a month, only when there's a new version.\nStop these emails: ${letter.stop}\nQuestions? Reply to this email.`);
	return `${parts.join("\n\n")}\n`;
}

function brand(origin: string): string {
	return `<tr><td style="padding:0 0 28px;"><table role="presentation" cellpadding="0" cellspacing="0" border="0"><tr>
<td style="padding:0 10px 0 0;vertical-align:middle;"><img src="${origin}/mark.png" width="24" height="24" alt="" style="display:block;border:0;"></td>
<td style="vertical-align:middle;font:600 18px/24px ${DISPLAY};color:${INK};">Marbles</td>
</tr></table></td></tr>`;
}

export function reset(email: string, link: string, origin: string): Mail {
	const subject = "Set a new Marbles password";
	const lede = `Someone asked to set a new password for ${email} on marbles.bar. The link works once, for 7 days.`;
	const why = "Didn't ask? Ignore this email: your password stays as it is.";
	const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark">
<meta name="supported-color-schemes" content="dark">
<title>${subject}</title>
</head>
<body style="margin:0;padding:0;background-color:${BG};">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" bgcolor="${BG}" style="background-color:${BG};background-image:linear-gradient(${BG},${BG});">
<tr><td align="center" style="padding:32px 16px 40px;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0" style="max-width:560px;font-family:${UI};color:${INK};">
${brand(origin)}
<tr><td style="padding:0 0 14px;font:600 36px/1.05 ${DISPLAY};letter-spacing:-0.02em;color:${INK};">Set a new password</td></tr>
<tr><td style="padding:0 0 28px;font:17px/1.55 ${UI};color:${INK2};">${escape(lede)}</td></tr>
<tr><td style="padding:0 0 36px;">${button(link, "Set a new password")}</td></tr>
<tr><td style="padding:28px 0 0;border-top:1px solid ${RULE};font:13px/1.6 ${UI};color:${INK3};">${escape(why)} Questions? Reply to this email.</td></tr>
</table>
</td></tr>
</table>
</body>
</html>`;
	const text = `Set a new password

${lede}

Set a new password: ${link}

--
${why}
Questions? Reply to this email.
`;
	return { subject, html, text };
}
