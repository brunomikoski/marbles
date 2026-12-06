import log from "../../CHANGELOG.md";
import { icon, style } from "./guide";
import { escape } from "./pages";
import { meta } from "./site";

const VERSION = /^## \[([^\]]+)\](?: - (\d{4}-\d{2}-\d{2}))?/;
const HIGHLIGHTS = "Highlights";

interface Group {
	title: string;
	items: string[];
}

export interface Release {
	version: string;
	date: string;
	highlights: string[];
	groups: Group[];
}

export function releases(text: string): Release[] {
	const out: Release[] = [];
	let release: Release | null = null;
	let group: Group | null = null;
	for (const line of text.split("\n").map((raw) => raw.trimEnd())) {
		const heading = VERSION.exec(line);
		if (heading) {
			release = heading[1] === "Unreleased" ? null : { version: heading[1], date: heading[2] ?? "", highlights: [], groups: [] };
			group = null;
			if (release) {
				out.push(release);
			}
			continue;
		}
		if (!release) {
			continue;
		}
		if (line.startsWith("### ")) {
			group = { title: line.slice(4).trim(), items: [] };
			release.groups.push(group);
			continue;
		}
		if (!line.startsWith("- ") || !group) {
			continue;
		}
		group.items.push(line.slice(2).trim());
	}
	for (const each of out) {
		each.highlights = each.groups.find((g) => g.title === HIGHLIGHTS)?.items ?? [];
		each.groups = each.groups.filter((g) => g.title !== HIGHLIGHTS && g.items.length > 0);
	}
	return out.filter((each) => each.highlights.length > 0 || each.groups.length > 0);
}

function inline(text: string): string {
	return escape(text)
		.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, '<a href="$2">$1</a>')
		.replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>")
		.replace(/`([^`]+)`/g, "<code>$1</code>");
}

function when(date: string): string {
	if (!date) {
		return "";
	}
	const day = new Date(`${date}T12:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
	return `<time datetime="${date}">${day}</time>`;
}

function section(release: Release): string {
	const top = release.highlights.length > 0 ? `<ul class="facts">${release.highlights.map((item) => `<li>${inline(item)}</li>`).join("")}</ul>` : "";
	const rest = release.groups
		.map((group) => `<h3>${inline(group.title)}</h3><ul class="all">${group.items.map((item) => `<li>${inline(item)}</li>`).join("")}</ul>`)
		.join("");
	const details = release.highlights.length > 0 && rest ? `<details><summary>Everything that changed</summary>${rest}</details>` : rest;
	return `<article id="${escape(release.version)}"><h2><a href="#${escape(release.version)}">${escape(release.version)}</a></h2><p class="note">${when(release.date)}</p>${top}${details}</article>`;
}

const extra = `
article{padding:36px 0;border-top:1px solid var(--rule);scroll-margin-top:72px}
article:first-of-type{border-top:0;padding-top:8px}
article h2 a{text-decoration:none}
article h3{margin:22px 0 8px;font:600 15px var(--ui);color:var(--ink)}
.all{margin:0;padding-left:20px;color:var(--ink2)}
.all li{margin:0 0 10px;max-width:70ch}
details{margin:18px 0 0}
summary{cursor:pointer;color:var(--ink2);font-size:15px}
summary:hover{color:var(--ink)}
code{font:14px var(--mono);color:var(--ink)}
`;

export function changelog(text: string = log): string {
	const list = releases(text);
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>What's new in Marbles</title>
<link rel="icon" href="${icon}">
${meta("/changelog", "What's new in Marbles", "Every Marbles release, newest first: the highlights of each update, and every change behind them, from new marbles to fixes.")}
<style>${style}${extra}</style>
</head>
<body>
<header class="top"><div class="nav"><a class="brand" href="/"><img src="${icon}" alt="">Marbles</a><nav class="scroll"><a href="/guide">Getting started</a></nav></div></header>
<section class="band"><div class="wrap">
<h1>What's new</h1>
<p class="lede">Every Marbles update, newest first. Marbles updates itself, so you already have the latest.</p>
${list.map(section).join("\n")}
</div></section>
<footer><div class="wrap note"><a href="/">Marbles</a> · <a href="/guide">Getting started</a> · <a href="/privacy">Privacy policy</a></div></footer>
</body>
</html>`;
}
