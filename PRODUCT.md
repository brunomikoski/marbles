# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Shipping app: native Windows 11 desktop app in Rust (decided 2026-12-01 for lightness). The bar draws through the Windows compositor, with no browser engine in it. Design prototypes: single static HTML files opened in a browser (agreed for the first motion mock).

## Users

Two audiences, with agents as the hook:

- Developers on Windows who run AI coding agents (Claude Code, Codex) and want agent state, usage limits and their day at a glance without switching windows. The founder is user number one.
- Windows customizers who care how their desktop looks and want clocks, calendar, music and PC stats in the taskbar.

## Product Purpose

A widget system that lives in the empty space of the Windows 11 taskbar. Users arrange and size widgets (Claude Code status, world clocks, calendar, PC performance, crypto price and more), and anyone can build new widgets through the `marbles-cli` command-line tool and a local HTTP inbox. It is meant to be sold. Success: people pick it over the free rivals because it looks and moves better, and their agents can talk to it.

## Positioning

Headline: "Everything that needs you, in the taskbar. Nothing that doesn't."

The problem, in three facts. The Windows 11 taskbar is mostly empty glass: on the founder's 4K screen about 1,200 and 980 logical pixels sit unused either side of the app icons. Windows notifications get missed: a toast slides away after a few seconds into the Notification Center, and in Do Not Disturb it never pops up at all. And with several agents and tasks running at once, it is hard to know what needs you and when. Marbles puts the empty space to work: what needs you stays in the taskbar until you deal with it, without pulling you out of your work, so async work never sits waiting on you unseen. Selling points, in this order (set 2026-12-03):

1. **Know what needs you, without leaving what you're doing.** The agent waiting on you shows in the taskbar and, unlike a toast, stays until you answer it. Nothing takes focus, and the dock goes quiet in Do Not Disturb, presentation mode and full-screen apps. Works with Claude Code, Codex and Antigravity.
2. **Shaped by your own agent.** Ask your AI client for what you want ("show my shop's sales today") and it builds the marble through `GUIDELINES.md` and `marbles-cli`. No store full of widgets that do not fit your workflow.
3. **Your tools, your subscriptions, your machine.** Not an AI app: no API key, no extra plan, no tokens spent to watch. It shows the tools you already pay for, and your prompts, code and agents' replies never leave your PC.
4. **Light enough to forget.** Native Rust, no browser engine. Nobody closes it to play a game or render a video. The full app measured 11.8 MB private working set (Task Manager's figure) 3 minutes after start and 16.6 MB at 10 minutes with Claude sessions working, on the founder's PC with five marbles on two screens on 2026-12-04, after the move to the segment heap (17.6 and 23.6 MB the day before). That is under the 20 MB target, though private bytes touched 20.7 MB (breakdown in `spike/NOTES.md`). WidBar, the only rival measured by outsiders, read about 200 MB ([JustGeek](https://www.justgeek.fr/widbar-widgets-barre-des-taches-windows-11-156153/)) and 290 MB ([Techno360](https://techno360.in/widbar-taskbar-widgets-windows-11/)), so "about a tenth of the memory" holds against WidBar alone, on different PCs; re-measure on a clean install before printing a number. Pulsar is native Rust too and claims about 20 MB, so never claim to be the lightest.
5. **The last 20%.** The answer to "Why pay when I could build it?", in the FAQ, not a headline. Anyone can get most of this from an agent; the rest is keeping up with tools that change every week (parity tests against all three agents), motion that feels right, and a UX that needs no manual. Built by a game developer with 30+ shipped titles. Never call the alternative "AI slop": the buyer builds with AI every day.

The widget bars, checked 2026-12-03: [WidBar](https://github.com/andelby/widbar), [Taskbar Widgets](https://github.com/pfcdev/TaskbarWidgets), [Pulsar](https://github.com/oMaN-Rod/Pulsar), [QiDock](https://github.com/qidock/qidock), [lumabar](https://lumabar.xyz), [Panels](https://www.lucinite.com).

- Only WidBar, Taskbar Widgets and Pulsar sit in the taskbar. QiDock, lumabar and Panels replace or hide it; Marbles keeps yours.
- Not all free: lumabar costs $5.99 once, and Panels sells a Pro tier.
- Most lead with everyday widgets (weather, music, calendar, clocks, stocks). Only Pulsar is all PC stats, and Taskbar Widgets mostly. Never say the rivals are "for programmers" or "heavy" as a group.
- AI is already on their shelves: lumabar and QiDock show AI usage limits, and Taskbar Widgets has a Codex Status widget. The difference has to be point 1 across every agent: which one is waiting on you, answered from the card, not only how much usage is left.
- They look like stock Fluent, gamer neon or Task Manager graphs. The wins are point 1 and the motion: the design-first bar that moves well.

Never write "nothing leaves your machine". What does leave it:

- Sign-in: the Google account goes to our server (`marbles.bar`), renewed every 6 hours.
- Calendar: from the PC straight to Google, never through our server.
- Prices: CoinGecko and AwesomeAPI.
- Feedback, only when the user presses Send: the message, the setup and, with "Attach Marbles' log" on (the default), the log. The log names projects, session titles, routines and tools, never prompt text, code or replies.

## Operating Context

- Lives in the gaps of the 48 logical px Windows 11 taskbar, left and right of the app icons. On the founder's centered taskbar (3840x2160 at 125%) the gaps are about 1200 and 980 logical px. Gaps shrink as apps open.
- Glanced at, not operated: the strip must read from across the desk in under a second. Detail opens on hover or click in a popover above the taskbar.
- Must work on every taskbar form Windows reports: bottom, top, left or right edge, centred or left-aligned icons, auto-hide, several monitors and any DPI scaling. Must sit with Windows light and dark mode and the accent colour.
- Respects the user's attention settings. In Do Not Disturb, Focus, presentation mode or quiet hours nothing rises or pulses by itself; the state colour still shows and detail still opens on hover or click. Islands hide during fullscreen apps and games.
- Claude Code data comes from hooks (Notification with permission_prompt or idle_prompt, PermissionRequest, Stop) and the status line JSON (rate_limits five_hour and seven_day, used_percentage and resets_at; Pro and Max plans only, and only while a session runs).

## Capabilities and Constraints

- First widgets: Claude Code status, world clocks, calendar next event, PC performance, BTC price.
- The Claude widget must show without opening anything: a session waiting on the user, a session that just finished, and usage limits. "Working" does not need to show in the strip.
- Fully arrangeable: users set order, size and spacing; lower-priority widgets fold away when space runs out.
- A command-line tool (`marbles-cli`) and a local HTTP inbox for third-party widgets, agents and tests. Chosen over an MCP server on 2026-12-01: every agent and shell can run a command with nothing to install, and the test suite drives the same surface. Cloud clients, which cannot run a command on the PC, get a remote MCP server instead (planned, `CLOUD.md`).
- A platform with house rules, like Apple's: users customise a little, but every integration shows through the same kinds of island, presentations, parts and tones, written in `GUIDELINES.md`. Each integration is a module behind one interface; the core never knows a source's specifics.
- Three kinds of island: a Main island holding calm widgets (calendar, Claude usage, BTC price, euro in reais), own islands for integrations that can need the user (Claude Code), and activity islands for tasks with a start and an end (Unity recompiling, a DaVinci Resolve render, a local video generation). A business dashboard cycling through numbers all day is a widget with pages.
- Accounts and profiles (planned): one sign-in keeps connections and setups; each PC picks a profile, so a home laptop and a work laptop differ without being set up twice.
- Undecided: product name (founder's favourite on 2026-12-01: Marbles; marbles.com and marbles.app are taken, marbleswin.com, .app and .dev were unregistered; trademark not checked. Rest of the shortlist: Perlage, Parison, Ahem, Taskbar Bubbles; advised against: "Magic Taskbar" and "Magic Bubbles" as too close to Magic Dock, "Dynamic Bubbles" for an Android Dynamic Bubble app and Apple's Dynamic Island), price, distribution (Microsoft Store or direct).

## Evidence on Hand

None yet: no users, testimonials, benchmarks or press. Memory and CPU figures are targets until measured; never present them as results.

## Pillars

Four pillars, set by the founder on 2026-12-01. Every feature, integration and pull request answers to all four. When two pull against each other, find the design that keeps both; if there is none, UX wins.

### 1. UX first

If it looks doable, it is doable. Simple to use, and human.

- Anything that looks like it can be clicked, dragged, resized, dismissed or answered can be. No decorative controls, no dead ends.
- Glance first, detail on demand: the strip reads in under a second; detail opens on hover or click.
- Human words: "Claude needs you", "in 12m", "done in 4m". Never an event name, an error code or a raw value.
- Never in the way: never cover a taskbar button, never steal focus, step aside for fullscreen.
- Check: someone who has never seen the dock does the thing without reading anything.

### 2. Eye candy

Smooth, animated and pretty. This is how we stand out from every free rival.

- Beauty is the product: every pixel of a 48 px strip is considered.
- Every state change moves: springs for size and position, crossfades for content. Nothing pops in, jumps or flickers.
- Motion holds the display's refresh rate. A dropped frame is a bug.
- Integrations get the look for free: they hand over statuses and the dock draws them, so an island someone else built is as pretty as ours.
- Check: a visual change is not done until it has been seen, in a `marbles-cli shot` or on screen.

### 3. Expandable

By us and by our users. A user asks their own AI client ("show my render progress", "show my shop's sales today") and gets a working island by following `GUIDELINES.md`.

- Each integration is a module behind one interface; the core never knows a source's specifics.
- Open to agents: anything a widget can show, an agent or script can push through the `marbles-cli` command and the local inbox, with nothing to install.
- The rules decide the look, so a user-built island still looks like ours. A need the rules cannot express changes `GUIDELINES.md` first, then the code.
- Our own integrations get no private shortcut that a user's integration could not use.
- Check: a new integration needs no change to the dock's core.

### 4. Blazing fast

Light, and smart about every call and update. Nobody should ever close the dock to play a game or render a video.

- Idle means near-zero CPU: events over polling, and a timer only where no event exists. Spike measured under 0.001% idle CPU (2 to 4 ms per 30 s) once both polls became events; the only idle timer left is a 5 s z-order check, because Windows has no event for it.
- Memory target under 20 MB private. Spike measured 7.5 to 8.6 MB with software text rendering.
- Animation runs in the compositor; text re-renders only when it changes.
- Hidden means still: during a fullscreen game or app the dock draws nothing and pauses calm widgets' network calls, keeps listening to the inbox, and catches up when it shows again.
- Smart calls: one fetch per source shared by every island that shows it, at most once a minute unless the user asks for more, backing off on errors. Updates faster than once a second merge. The dock enforces these limits; integrations do not have to.
- Check: run a game or a render with the dock open, then closed. The frame rate and render time do not change.
