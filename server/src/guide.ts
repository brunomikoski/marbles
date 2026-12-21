import showcase from "../../showcase/index.html";
import script from "./install.ps1";
import { meta } from "./site";

export const icon = /<link rel="icon" href="(data:[^"]+)"/.exec(showcase)?.[1] ?? "";

const clock = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><circle cx="8" cy="8" r="6.25"/><path d="M8 4.75V8l2.25 1.5"/></svg>`;
const calendar = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><rect x="2" y="3" width="12" height="11" rx="2.5"/><path d="M2 6.75h12M5.25 1.5v3M10.75 1.5v3"/></svg>`;
export const check = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 8.5l3 3 6-7"/></svg>`;
const chart = `<svg class="g" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12.5l4-4 3 2.5 5-6"/></svg>`;

export const style = `
:root{color-scheme:dark;--bg:#111112;--bg2:#161617;--ink:#ededed;--ink2:#a1a1a6;--ink3:#85858b;--rule:rgba(237,237,237,.08);--acc:#f2f2f2;--wait:#FFD45C;--done:#30D158;--red:#FF6961;--block:#D12A36;--claude:#D97757;--glass:#323232;--ui:"Segoe UI Variable Text","Segoe UI",Inter,system-ui,sans-serif;--disp:"Segoe UI Variable Display","Segoe UI",Inter,system-ui,sans-serif;--mono:"Cascadia Mono","Cascadia Code",Consolas,ui-monospace,monospace}
*{box-sizing:border-box;min-width:0}
html{scroll-padding-top:72px}
body{margin:0;background:var(--bg);color:var(--ink);font:17px/1.55 var(--ui);overflow-x:clip;-webkit-font-smoothing:antialiased}
a{color:var(--ink);text-decoration-color:rgba(237,237,237,.35);text-underline-offset:.2em}
a:hover{text-decoration-color:currentColor}
::selection{background:rgba(237,237,237,.22);color:#fff}
input{caret-color:var(--acc)}
:focus-visible{outline:2px solid var(--acc);outline-offset:3px}
p{margin:0 0 14px;max-width:62ch}
.top{position:sticky;top:0;z-index:20;background:rgba(7,11,20,.86);-webkit-backdrop-filter:blur(14px);backdrop-filter:blur(14px);border-bottom:1px solid var(--rule)}
.nav{display:flex;align-items:center;gap:24px;height:56px;padding:0 max(5vw,16px)}
.brand{display:flex;align-items:center;gap:10px;color:var(--ink);text-decoration:none;font:600 18px var(--disp);flex:none}
.brand img{width:24px;height:24px;display:block}
.scroll{display:flex;gap:22px;overflow-x:auto;scrollbar-width:none;margin-left:auto}
.scroll a{flex:none;color:var(--ink2);text-decoration:none;font-size:15px;padding:16px 0}
.scroll a:hover{color:var(--ink)}
.band{padding:clamp(44px,6vw,88px) max(5vw,16px)}
.band.alt{background:var(--bg2)}
.wrap{max-width:900px;margin:0 auto}
h1{margin:0 0 18px;font:600 clamp(48px,7vw,88px)/1 var(--disp);letter-spacing:-.03em}
h2{margin:0 0 16px;font:600 clamp(28px,3.4vw,40px)/1.08 var(--disp);letter-spacing:-.02em;text-wrap:balance}
.lede{font-size:clamp(18px,1.6vw,21px);color:var(--ink2)}
.say{color:var(--ink2)}
.note{color:var(--ink3);font-size:14px}
.facts{margin:20px 0 0;padding:0;list-style:none;border-top:1px solid var(--rule)}
.facts li{padding:12px 0;border-bottom:1px solid var(--rule);color:var(--ink2)}
.facts b{color:var(--ink);font-weight:600}
.steps{counter-reset:step;list-style:none;margin:22px 0 0;padding:0}
.steps>li{counter-increment:step;position:relative;padding:2px 0 20px 46px;color:var(--ink2)}
.steps>li::before{content:counter(step);position:absolute;left:0;top:0;width:30px;height:30px;border-radius:15px;display:grid;place-items:center;background:var(--glass);color:var(--ink);font:600 14px var(--disp)}
.steps b{color:var(--ink);font-weight:600}
.cmd{position:relative;margin:12px 0 4px;border-radius:12px;background:#1c1c1e;box-shadow:inset 0 0 0 1px var(--rule)}
.cmd pre{margin:0;padding:14px 100px 14px 16px;font:14px/1.6 var(--mono);color:var(--ink);white-space:pre-wrap;overflow-wrap:anywhere}
.cmd button{position:absolute;top:9px;right:9px;font:600 13px var(--ui);color:#141415;background:var(--acc);border:0;border-radius:980px;padding:6px 15px;cursor:pointer}
.cmd button:hover{background:#dcdcdf}
.get{display:inline-flex;align-items:center;height:48px;margin:20px 0 6px;padding:0 24px;border-radius:24px;background:var(--acc);color:#141415;font:600 16px var(--ui);text-decoration:none;transition:background .2s,transform .2s}
.get:hover{background:#dcdcdf}
.get:active{transform:scale(.97)}
h3{margin:32px 0 8px;font:600 20px/1.2 var(--disp);color:var(--ink)}
details{margin-top:18px;color:var(--ink2)}
summary{cursor:pointer;color:var(--ink);font-weight:600}
details ol{margin:12px 0 0;padding-left:1.3rem}
details li{margin:6px 0}
.ask{margin:10px 0 0;padding:0;list-style:none}
.ask li{margin:8px 0;padding:12px 16px;border-radius:14px;background:#1c1c1e;color:var(--ink);box-shadow:inset 0 0 0 1px var(--rule)}
.desk{position:relative;height:clamp(150px,20vw,210px);margin-top:clamp(28px,4vw,44px);border-radius:14px;overflow:hidden;background:linear-gradient(#0f2350,#3b5fa8 62%,#eaa181);box-shadow:0 0 0 1px var(--rule)}
.tb{position:absolute;left:0;right:0;bottom:0;height:48px;display:flex;align-items:center;gap:8px;padding:0 10px;background:rgba(32,32,34,.78);-webkit-backdrop-filter:blur(26px) saturate(1.5);backdrop-filter:blur(26px) saturate(1.5);border-top:1px solid rgba(255,255,255,.08)}
.apps{display:flex;justify-content:center;gap:4px;flex:1 1 0;min-width:0;overflow:hidden}
.apps span{flex:none;width:40px;height:40px;display:grid;place-items:center}
.apps span::after{content:"";width:22px;height:22px;border-radius:6px;background:rgba(255,255,255,.16)}
.apps span:nth-child(2)::after{background:#3b82c4}
.apps span:nth-child(4)::after{background:#d4a541}
.mb{position:relative;display:inline-flex;align-items:center;gap:7px;flex:none;height:32px;padding:0 14px;border-radius:16px;background:var(--glass);color:rgba(255,255,255,.95);font:13px/16px var(--ui);white-space:nowrap;font-variant-numeric:tabular-nums}
.mb b{font-weight:600}
.mb .lab{color:var(--lab,rgba(235,235,245,.74))}
.mb.wait{background:var(--wait);color:rgba(0,0,0,.86);--lab:rgba(0,0,0,.72)}
.mb.done{background:var(--done);color:rgba(0,0,0,.86);--lab:rgba(0,0,0,.72)}
.mb.red{background:var(--block);color:#fff;--lab:rgba(255,255,255,.88)}
.g{width:16px;height:16px;flex:none;display:block}
.sep{width:1px;height:14px;background:currentColor;opacity:.22;margin:0 3px}
.claude{width:9px;height:9px;border-radius:50%;background:var(--claude)}
.beacon{width:7px;height:7px;border-radius:50%;background:currentColor}
@media (prefers-reduced-motion:no-preference){.beacon{animation:pulse 1.5s ease-in-out 4}}
@keyframes pulse{0%,100%{opacity:1;transform:scale(1)}50%{opacity:.4;transform:scale(.72)}}
.legend{margin:22px 0 0;padding:0;list-style:none;border-top:1px solid var(--rule)}
.legend li{display:grid;grid-template-columns:minmax(0,230px) minmax(0,1fr);gap:20px;align-items:center;padding:14px 0;border-bottom:1px solid var(--rule);color:var(--ink2)}
.legend b{color:var(--ink);font-weight:600}
.legend .mb{justify-self:start}
@media (max-width:640px){.legend li{grid-template-columns:minmax(0,1fr);gap:8px}.cmd pre{padding-right:16px}.cmd button{position:static;margin:0 0 12px 16px}}
footer{padding:28px max(5vw,16px);border-top:1px solid var(--rule)}
`;

const desk = `<div class="desk" role="img" aria-label="A Windows taskbar with three marbles beside the app icons">
<div class="tb">
<span class="mb">${clock}<span class="lab">Lisbon</span><b>14:02</b><i class="sep"></i><span class="lab">Tokyo</span><b>22:02</b></span>
<span class="apps"><span></span><span></span><span></span><span></span><span></span></span>
<span class="mb"><i class="claude"></i><b>my-project</b><span class="lab">working 3m</span></span>
<span class="mb wait">${calendar}<b>Standup</b><span class="lab">in 4m</span></span>
</div>
</div>`;

const copy = `<script>
for (const button of document.querySelectorAll(".cmd button")) {
	button.addEventListener("click", async () => {
		const text = button.previousElementSibling;
		try {
			await navigator.clipboard.writeText(text.textContent);
			button.textContent = "Copied";
		} catch {
			getSelection().selectAllChildren(text);
			button.textContent = "Press Ctrl+C";
		}
		setTimeout(() => (button.textContent = "Copy"), 3000);
	});
}
</script>`;

function command(text: string): string {
	return `<div class="cmd"><pre>${text}</pre><button type="button">Copy</button></div>`;
}

export function installLine(origin: string): string {
	return `irm ${origin}/install.ps1 | iex`;
}

export function guide(origin: string): string {
	const line = installLine(origin);
	const prompt = `Install Marbles on this PC: run "${line}" in Windows PowerShell, then tell me what it printed.`;
	const suggest = "Suggest a few marbles for my taskbar that I'd use every day. Ask me what I check often first, and build only the ones I pick. Marbles is the widget bar in my Windows taskbar: run %LOCALAPPDATA%\\Marbles\\current\\marbles-cli.exe guide and read it before you build anything.";
	return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Getting started with Marbles</title>
<link rel="icon" href="${icon}">
${meta(
	"/guide",
	"Getting started with Marbles",
	"Install Marbles on Windows 11 with one line, learn what each marble and colour means, and ask your own AI to build a new marble for your taskbar.",
)}
<style>${style}</style>
</head>
<body>
<header class="top"><div class="nav"><a class="brand" href="/"><img src="${icon}" alt="">Marbles</a><nav class="scroll"><a href="#install">Install</a><a href="#use">Use</a><a href="#colours">Colours</a><a href="#claude">Ask your AI</a><a href="#help">Help</a></nav></div></header>

<section class="band"><div class="wrap">
<h1>Getting started</h1>
<p class="lede">Marbles puts small widgets, called marbles, in the empty space of your Windows 11 taskbar: your next meeting, the time in other cities, prices, what's playing and the AI agents you run.</p>
${desk}
</div></section>

<section class="band alt" id="install"><div class="wrap">
<h2>Install</h2>
<p class="say">You need Windows 11 and some free room on the taskbar beside your app icons. Marbles never covers them. There is no account and no invite: Marbles is free and open source.</p>
<p class="say">Press the Windows key, type PowerShell and press Enter. Paste this line and press Enter: it installs Marbles, and connects Claude Code and the Claude Desktop app if you use them. It's safe to run again, and you can <a href="/install.ps1">read what it runs</a>.</p>
${command(line)}
<ol class="steps">
<li>After setup, the taskbar shows the AI tools found on your PC, your calendar, what's playing and <b>Make it yours</b>. To add World clock, Weather, Markets or Hardware, right-click any marble and open <b>Marbles Settings</b>. Search for the marble by name and turn on its switch. Select its name to change what it shows.</li>
<li>To see your meetings, hover the <b>Calendar</b> marble. The installer’s version offers to connect Google. Allow both calendar permissions, or choose <b>Add a calendar</b> to paste an iCal link. The gear lets you add another account or choose which calendars appear.</li>
</ol>
<p class="say">Rather download it? <a href="/download">Download the installer</a> and run <b>Marbles-win-Setup.exe</b>. If Windows says "Windows protected your PC", click <b>More info</b>, then <b>Run anyway</b>: Marbles isn't signed with a certificate yet.</p>
<h3>Use Claude Code?</h3>
<p class="say">Installed from the download? The Claude marble on your taskbar says <b>Connect</b>. Hover it and pick <b>Connect Claude Code</b>: Marbles saves a backup of Claude's settings, then connects Claude Code and teaches Claude how to build marbles. Your sessions show on the marble from then on.</p>
<p class="say">Claude Code can also install Marbles for you. Paste this into Claude Code, or the Code tab of the Claude Desktop app:</p>
${command(prompt)}
<p class="note">Marbles starts with Windows from then on and updates itself in the background. To stop it starting with Windows, open Marbles Settings, General.</p>
</div></section>

<section class="band" id="use"><div class="wrap">
<h2>Use your marbles</h2>
<ul class="facts">
<li><b>Hover</b> a marble and its card rises with more: every city, the day's meetings, your Claude and Codex chats, a player for what's playing.</li>
<li><b>Click</b> to open what it shows: the meeting's link, the Claude session, the price page. With nothing to show, a click on Claude, OpenAI's Codex or Google's Antigravity brings that app to the front.</li>
<li><b>Drag</b> a marble along the taskbar to move it, even to another screen. Drop it on another marble to merge the two; a click on either half opens that one, and pressing and holding a merged one for half a second pulls one back out. Pull a marble up off the taskbar and let go to take it off. Turn it back on in Marbles Settings.</li>
<li><b>The gear</b> opens settings for the marble on the card. Changes apply as you make them. On an empty card, choose a city, price, calendar link or sensor to go straight to its list.</li>
<li><b>Search</b> in Marbles Settings or in a long list. Typing “sao paulo” finds São Paulo. Use Tab or the arrows to move and Enter to choose. Esc clears a search, goes back one level or closes Settings.</li>
<li><b>Long lists</b> have a page count. Use the wheel or the arrows by the count to see the rest. The arrows next to a date change the day or week. Click the date to return to today or the latest week.</li>
<li><b>Groups</b> can open on an overview or on the first marble. Use the arrows next to the page count to see more. A second pair of arrows controls the current marble, such as switching Hardware to History.</li>
<li><b>Weather</b> lets you type a place or paste coordinates in Location. Check the unit beside the temperature. “Last known” means the latest request failed and the card still has an earlier reading.</li>
<li><b>Hardware</b> lets you choose what appears on the taskbar. On the card, move from Overview to History to see recent CPU, GPU, memory and download readings.</li>
<li><b>Now playing</b> follows any app that plays: Spotify, a YouTube tab, VLC. While Meet, Teams, Zoom or any other app has your microphone on, it shows "On a call" instead.</li>
<li><b>Dismiss</b> clears a follow-up question, failed session or finished routine from the card. The chat stays in your app. Marbles sends no answer.</li>
<li><b>Several chats at once?</b> Use the arrows or the mouse wheel to see the next page. The card starts on the first page each time you open it.</li>
<li><b>Right-click</b> a marble for its Settings, Pause alerts and Marbles Settings, where you add or hide marbles. Right-click the Marbles icon by the clock (it may sit under the ^ arrow) for What's new, How Marbles works (this page), Send feedback (it opens a new issue on GitHub) and Quit.</li>
<li><b>The Marbles icon</b> next to the clock opens Marbles Settings, with every marble Marbles has.</li>
</ul>
</div></section>

<section class="band alt" id="colours"><div class="wrap">
<h2>What the colours mean</h2>
<ul class="legend">
<li><span class="mb wait"><i class="beacon"></i><b>my-project</b><span class="lab">needs you</span></span><span><b>Yellow:</b> something needs you. Claude, Codex or Antigravity is waiting for your answer, or a meeting starts in 5 minutes.</span></li>
<li><span class="mb red"><b>Limit reached</b><span class="lab">resets 14:15</span></span><span><b>Red:</b> something is stuck until it changes, like a usage limit.</span></li>
<li><span class="mb done">${check}<b>my-project</b><span class="lab">done in 4m</span></span><span><b>Green:</b> something you started just finished.</span></li>
<li><span class="mb">${chart}<b>BTC</b><span class="lab">$96,120 ▲</span></span><span><b>Plain:</b> everything else, in a shade of your taskbar's own colour. Prices never turn green or red: a ▲ or ▼ shows the direction.</span></li>
</ul>
<p class="note"><b>Needs you</b> means the agent is waiting for a decision. These requests come first. <b>Follow-up</b> means the agent finished with a question. Hover to see when it asked. Choose <b>Open chat</b> to reply in the app, or <b>Dismiss</b> to move on. Once shown, the question clears 30 minutes after the turn ended. A new turn brings the chat back.</p>
<p class="note">While Do Not Disturb, Focus or presentation mode is on, colours still show, but nothing pulses or pops up. While a game or another app is fullscreen, or the PC is locked, Marbles hides and rests: it fetches nothing until you're back. Alt-tab out of a game and the marbles come back faded, in economy mode: they wait for the game to close before they update, unless you right-click one and pick Refresh now.</p>
</div></section>

<section class="band" id="claude"><div class="wrap">
<h2>Ask your AI for a new marble</h2>
<p class="say">Want the dollar in reais instead of the euro, a price you follow for work, or the day's top AI stories? Ask in your own words, in a chat in the Claude Desktop app, in Claude Code, Codex or Antigravity. A chat on claude.ai in the browser or on chatgpt.com can't reach your PC.</p>
<ul class="ask">
<li>"Show the dollar in reais on my taskbar instead of the euro."</li>
<li>"Every evening, show me the price of the arroba do boi and whether it went up or down."</li>
<li>"Show the top 5 AI and tech stories on my taskbar, updated a few times a day."</li>
</ul>
<p class="say" style="margin-top:18px">Not sure what to ask for? Paste this and your AI suggests marbles for your day. The Make it yours marble copies the same kind of sentence.</p>
${command(suggest)}
<p class="say" style="margin-top:18px">Your AI first checks whether a marble you already have can do it. It asks you before it sets up anything that runs on a schedule, and <b>Keep up to date</b> under the marble's gear turns that on or off. Most marbles, like a price or a feed, are kept up to date by a small script that uses no AI at all. Only a marble your AI rewrites itself on a schedule, to pick the day's headlines or read a messy page, uses a little of your AI plan each time it runs, and your AI tells you before it sets one up.</p>
<p class="note">Claude Code learns about Marbles when you connect it from the Claude marble. The Claude Desktop app learns when the install line connects it, or when you hover the Claude marble and pick <b>Connect Claude Desktop</b>: then quit Claude from its icon by the clock and open it again. Codex and Antigravity learn from the sentence above, so start with it.</p>
<p class="say" style="margin-top:18px">Use another AI agent, such as OpenCode or Aider? Ask your AI to "connect OpenCode to Marbles". It gets a marble that works like Claude's, as far as the tool reports: working and done for most, and answer buttons on the taskbar when the tool can wait for your answer.</p>
</div></section>

<section class="band alt" id="help"><div class="wrap">
<h2>If something looks wrong</h2>
<ul class="facts">
<li><b>No marbles on the taskbar.</b> Close any fullscreen app or game. If they're still missing, open Marbles from the Start menu: if it's already running, a card rises to show where it is.</li>
<li><b>The marbles turned into small circles.</b> The stretch of taskbar they sit in ran out of room. Marbles never jump to another stretch by themselves, so drag one to an empty stretch, pull one you don't need up off the taskbar, or close a few apps.</li>
<li><b>The Claude marble stays empty while Claude Code works.</b> Hover it and pick <b>Connect Claude Code</b>. No button? Claude Code came after Marbles started: right-click the Marbles icon by the clock, pick Quit Marbles, and open Marbles again from the Start menu.</li>
<li><b>The Antigravity marble stays empty while Antigravity works.</b> Hover it and pick <b>Connect Antigravity</b>. Marbles saves a backup of Antigravity's hooks first, and Antigravity keeps asking for permission as before.</li>
<li><b>Where Marbles keeps its files.</b> The app is in %LOCALAPPDATA%\\Marbles\\current. Your settings, your own marbles and Marbles' log are in %LOCALAPPDATA%\\Marbles\\data; Marbles Settings, Browse has Open packages folder for your marbles.</li>
<li><b>Anything else.</b> Check <a href="https://github.com/brunomikoski/marbles/issues">GitHub issues</a> for a similar report. To start a new one, right-click the Marbles icon by the clock and pick <b>Send feedback</b>. Nothing is sent until you submit it.</li>
</ul>
</div></section>

<section class="band" id="remove"><div class="wrap">
<h2>Disconnect or uninstall</h2>
<ul class="facts">
<li><b>Disconnect one AI tool.</b> Hover its marble, click the gear and pick <b>Disconnect Claude Code</b>, <b>Disconnect Claude Desktop</b> or <b>Disconnect Antigravity</b>. Marbles backs up that tool's settings, then takes out only what it added. The marble says <b>Connect</b> until you connect it again.</li>
<li><b>Uninstall Marbles.</b> Open Windows <b>Settings</b>, <b>Apps</b>, <b>Installed apps</b>, click the three dots next to Marbles and pick <b>Uninstall</b>. It disconnects Claude Code, Claude Desktop and Antigravity the same way and stops Marbles starting with Windows. If %LOCALAPPDATA%\\Marbles is still there afterwards, delete it to remove your settings and your own marbles too.</li>
<li><b>An agent your AI connected,</b> such as OpenCode or Aider, keeps what your AI added to it. Ask your AI to remove it.</li>
<li><b>The backups</b> stay beside each tool's settings, named like settings.json.bak-smartdock1. Delete them once you no longer need them.</li>
</ul>
</div></section>

<section class="band alt" id="source"><div class="wrap">
<h2>Read the source, or add your own</h2>
<p class="say">Marbles is open source under the MIT licence. To read the code, build Marbles yourself or add a marble to the app, start at <a href="https://github.com/brunomikoski/marbles">github.com/brunomikoski/marbles</a>.</p>
</div></section>

<footer><div class="wrap note"><a href="/">Marbles</a> · <a href="https://github.com/brunomikoski/marbles">GitHub</a> · <a href="/privacy">Privacy policy</a></div></footer>
${copy}
</body>
</html>`;
}

export function installScript(origin: string): Response {
	return new Response(script.replaceAll("{{origin}}", origin), { headers: { "content-type": "text/plain; charset=utf-8" } });
}
