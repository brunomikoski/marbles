import skill from "../../skills/marbles/SKILL.md";
import { page } from "./pages";

const style = `
code { font: 0.88em ui-monospace, "Cascadia Mono", Consolas, monospace; background: #ececf0; padding: 0.1rem 0.35rem; border-radius: 6px; }
.command { position: relative; margin: 0.5rem 0 0; }
.command pre { margin: 0; padding: 0.9rem 6rem 0.9rem 1rem; overflow-x: auto; background: #1d1d1f; color: #f5f5f7; border-radius: 12px; font: 0.82rem/1.55 ui-monospace, "Cascadia Mono", Consolas, monospace; white-space: pre-wrap; overflow-wrap: anywhere; }
.command button { position: absolute; top: 0.55rem; right: 0.55rem; padding: 0.3rem 0.9rem; font-size: 0.85rem; background: #3a3a3c; }
.command button:hover { background: #48484a; }
ol, ul { padding-left: 1.3rem; }
li { margin: 0.35rem 0; }
.bar { display: flex; align-items: center; gap: 8px; margin: 1.75rem 0 0.5rem; padding: 7px 10px; background: #202022; border-radius: 12px; overflow: hidden; }
.marble { display: inline-flex; align-items: center; gap: 7px; flex: none; height: 32px; padding: 0 13px; border-radius: 16px; background: rgba(255, 255, 255, 0.1); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.14); color: rgba(245, 245, 247, 0.72); font-size: 13px; white-space: nowrap; font-variant-numeric: tabular-nums; }
.marble b { color: #f5f5f7; font-weight: 600; }
.marble i { width: 8px; height: 8px; border-radius: 50%; background: #9fd4ff; }
.marble .claude { background: #d97757; }
.marble.wait { background: rgba(255, 212, 92, 0.2); box-shadow: inset 0 0 0 1px rgba(255, 212, 92, 0.55); }
.marble.wait i { background: #ffd45c; }
.marble .split { width: 1px; height: 14px; border-radius: 0; background: rgba(255, 255, 255, 0.25); }
.apps { display: flex; justify-content: center; gap: 6px; flex: 1 1 0; min-width: 0; overflow: hidden; }
.apps span { flex: none; width: 26px; height: 26px; border-radius: 6px; background: rgba(255, 255, 255, 0.13); }
.caption { margin-top: 0; font-size: 0.9rem; }
.ask li { font-style: italic; }
`;

const copy = `<script>
for (const button of document.querySelectorAll(".command button")) {
	button.addEventListener("click", async () => {
		await navigator.clipboard.writeText(button.previousElementSibling.textContent);
		button.textContent = "Copied";
		setTimeout(() => (button.textContent = "Copy"), 2000);
	});
}
</script>`;

export function guide(origin: string): string {
	const install = `$dir = "$HOME/.claude/skills/marbles"; New-Item -ItemType Directory -Force $dir | Out-Null; Invoke-WebRequest ${origin}/skills/marbles/SKILL.md -UseBasicParsing -OutFile "$dir/SKILL.md"`;
	return page(
		"Getting started with Marbles",
		`<h1>Getting started</h1>
<p class="muted">Marbles puts small glass widgets, called marbles, in the empty space of your Windows 11 taskbar: your next meeting, the time in other cities, prices, what's playing and the AI agents you run.</p>

<div class="bar" role="img" aria-label="A Windows taskbar with three marbles beside the app icons">
<span class="marble"><i></i>Lisbon <b>14:02</b><i class="split"></i>Tokyo <b>22:02</b></span>
<span class="apps"><span></span><span></span><span></span></span>
<span class="marble"><i class="claude"></i><b>my-project</b>working 3m</span>
<span class="marble wait"><i></i><b>Standup</b>in 4m</span>
</div>
<p class="muted caption">Example marbles. The yellow one has something for you.</p>

<h2>Before you install</h2>
<ul>
<li><b>Windows 11.</b> Marbles lives in the Windows 11 taskbar.</li>
<li><b>The email your invite went to.</b> Sign in with Google if it's a Google account, or with the password link in your invite.</li>
<li><b>Some free room on the taskbar.</b> Marbles uses the empty space beside your app icons and never covers them.</li>
</ul>

<h2>Install</h2>
<ol>
<li>Run <b>Marbles-win-Setup.exe</b> from your invite.</li>
<li>If Windows says "Windows protected your PC", click <b>More info</b>, then <b>Run anyway</b>. Marbles isn't signed with a certificate yet during the beta.</li>
<li>Click the <b>Sign in to Marbles</b> marble on the taskbar and pick Google or email. With Google, allow calendar access to see your meetings on the taskbar.</li>
</ol>
<p>Marbles starts with Windows from then on, and updates itself in the background. To stop it starting with Windows, open Marbles Settings, General.</p>

<h2>Use your marbles</h2>
<ul>
<li><b>Hover</b> a marble and its card rises with more: every city, the day's meetings, your Claude sessions.</li>
<li><b>Click</b> to open what it shows: the meeting's link, the Claude session, the price page.</li>
<li><b>Drag</b> a marble along the taskbar to move it, even to another screen. Drop it on another marble to merge the two; press and hold a merged one for half a second to pull one back out.</li>
<li><b>The gear</b> at the top right of a card holds that marble's settings: the cities, the coins and currencies, which calendars show.</li>
<li><b>Right-click</b> a marble for Show (add or hide marbles), Pause alerts, How Marbles works (this page), Send feedback and Quit.</li>
<li><b>The Marbles icon</b> next to the clock opens Marbles Settings, with every marble Marbles has.</li>
</ul>

<h2>What the colours mean</h2>
<ul>
<li><b>Yellow:</b> something needs you. Claude is waiting for your answer, or a meeting starts in 5 minutes.</li>
<li><b>Red:</b> something is stuck, like a usage limit reached.</li>
<li><b>Green:</b> something you started just finished.</li>
</ul>
<p>Everything else stays plain glass. Prices never turn green or red: a ▲ or ▼ shows the direction. While Do Not Disturb or Focus is on, colours still show, but nothing pulses or pops up. Marbles hides while a game or another fullscreen app is open.</p>

<h2>Ask Claude for a new marble</h2>
<p>Want the dollar in reais instead of the euro, a price you follow for work, or the day's top AI stories? Ask Claude in your own words. A small skill teaches Claude how Marbles works.</p>
<ol>
<li>Use <b>Claude Code</b>, or the <b>Code</b> tab of the Claude Desktop app: those can run commands on your PC. A chat on claude.ai can't reach your PC.</li>
<li>Install the skill: open PowerShell, paste this line and press Enter.
<div class="command"><pre>${install}</pre><button type="button">Copy</button></div></li>
<li>Start a new Claude session and ask, for example:
<ul class="ask">
<li>"Show the dollar in reais on my taskbar instead of the euro."</li>
<li>"Every evening, show me the price of the arroba do boi and whether it went up or down."</li>
<li>"Show the top 5 AI and tech stories on my taskbar, updated a few times a day."</li>
</ul></li>
</ol>
<p>Claude first checks whether a marble you already have can do it. It asks you before it sets up anything that runs on a schedule. A marble that Claude itself refreshes uses a little of your Claude usage each time it runs.</p>

<h2>If something looks wrong</h2>
<ul>
<li><b>No marbles on the taskbar.</b> Close any fullscreen app or game. If they're still missing, Marbles is closed: open it from the Start menu.</li>
<li><b>The marbles turned into small circles.</b> The taskbar ran out of room. Close a few apps, or drag a marble to the other side of the taskbar.</li>
<li><b>"isn't on the list yet" when you sign in.</b> That email wasn't invited. Pick Switch account and use the email your invite went to.</li>
<li><b>The Claude marble stays empty while Claude Code works.</b> Claude Code needs a small setup to talk to Marbles, which Marbles can't do by itself yet. Reply to your invite and we'll help.</li>
<li><b>Anything else.</b> Right-click a marble and pick Send feedback. It tells us what happened, with the log of this session unless you untick it.</li>
</ul>

<p><a href="/">Marbles</a> · <a href="/privacy">Privacy policy</a></p>
${copy}`,
		style,
	);
}

export function skillFile(): Response {
	return new Response(skill, { headers: { "content-type": "text/markdown; charset=utf-8" } });
}
