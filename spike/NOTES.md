# Island spike

Throwaway. It answers one question and then gets deleted or parked on a branch; the real app starts fresh.

**Question:** can native Rust with Windows.UI.Composition draw the mock's glass Claude island over the real taskbar, cheaply, on every taskbar form, while respecting auto-hide, fullscreen apps and Do Not Disturb?

## Run it

```powershell
cargo run --release
```

- It starts on the Claude Code source. `cargo run --release -- demo` starts on the demo states instead.
- Rest the pointer on the island for 300 ms to open the card: one row per item, and a click on a row opens it. The card closes 400 ms after the pointer leaves it and the island. It rises out of the island as one glass shape and sinks back into it. A click-through stage window (`stage.rs`) draws both from `morph.rs`: the mock's springs drive a smooth-union outline that is traced every frame while it moves. The island and card windows above it are invisible and only take the pointer. The shadow is a blurred copy of that outline, 6 px toward the bar, stronger above the bar than on it. Card and island text blur in and out as they fade, as in the mock.
- Left-click the island opens the item it shows; with nothing showing, it opens the card. Demo cycles Idle → Needs you (yellow) → Done (green for 8 s, then neutral) → Limit reached (red) → Idle.
- Right-click the island, or click its tray icon, for the glass menu (`menu.rs` builds it, `popup.rs` draws it): the island's own settings, "Merge with" and "Split apart" for any island, "Show" to add or remove the sources (Claude Code, World clock, Calendar, Markets, Demo states, Simulator), Pause alerts, Glass refraction, Open log, Quit. `cargo run --release -- show=clocks` starts with the world clock added.
- Several islands: each source under Show gets its own capsule, side by side and 12 px apart. The stage draws the whole row as one smooth-union outline, so a new island grows out of a dot, a hidden one shrinks away and a merge melts two capsules into one. The card rises from the capsule under the pointer and glides to the next as the pointer moves along the row. A tint (needs you, done, failed) colours only its own capsule. `dock menu <island>` points at an island before printing its menu.
- Widgets: World clock (`clocks.rs`, 40 cities, zones and summer time from Windows' own ICU), Calendar (`calendar.rs`, any secret iCal link, parsed with repeats, exceptions and moved events) and Markets (`markets.rs`, CoinGecko for crypto and AwesomeAPI for currency pairs, both without a key). `fetch.rs` makes the web requests on a worker thread with WinHTTP: one per address, every 60 s for prices and every 10 min for the calendar, none while the island is hidden, doubling the wait after each failure up to 30 min. Settings are kept in `island-spike.settings.json` (`settings.rs`); the row of islands and its merges in the same file under `dock.lanes` (`group.rs`; an older `dock.groups` is brought over), and the glass refraction switch under `dock.refraction`.
- Control panel: open `http://127.0.0.1:47821/panel` while the island runs (served from `panel.html`, re-read on every load). It sends fake hook events to the Claude source, and whole bubble states (Slack, Grok, Unity, render, widgets, guideline edge cases, custom) to the Simulator source, which shows whatever was last posted to `/sim/state`.
- `cargo run --release -- owned` makes the taskbar the window's owner (second z-order strategy).
- `cargo run --release -- gpu` draws text on the GPU device instead of WARP.
- Log: `target/release/island-spike.log`. Each alert state logs the three Do Not Disturb readings and whether it went quiet.

## Results on the founder's PC

3840 x 2160 at 125%, Windows 11 build 26300.

| Check | Result |
|---|---|
| Glass in a no-activate tool window over the taskbar | Works. The host backdrop brush gives a live blur of the bar behind the capsule. |
| Finding the gap | Works. UI Automation found the gap between the app icons and the tray; the island sits right-aligned 12 px before the tray. |
| State glass | All four states render as in the mock: neutral, yellow with dark ink, green with dark ink, red with white ink. Yellow strength is 0.96 here (settles at #F5CE5D on this bar); the mock uses 0.88 plus a luminance lift the native mix lacks. |
| Spring timing | Composition's spring `Period` is 1/ω, while the mock's response is 2π/ω, so the first build ran every spring 6.3x slow. With period = response / 2π, the tint is half-risen at about 95 ms and 90% at about 200 ms, matching the mock. |
| Staying above the taskbar | Works without ownership. Nine taskbar clicks each fired the foreground re-raise and the island stayed visible (Bada watched). The taskbar also rises above the island without any click (caught twice in a minute), and Windows raises no event for a z-order change: a forced raise fired nothing in any WinEvent range. So the island walks the z-order 300 ms after every foreground change and taskbar event, and every 5 s as a fallback. Each drop is logged with the check that caught it. A forced raise with no event came back on the 5 s fallback (2.3 s in the test). `owned` mode stayed above the same raise with no check at all. |
| Do Not Disturb | With Windows 11 Do Not Disturb on, only the shell's Focus Assist WNF profile flips (0 → 1). `SHQueryUserNotificationState` stays 5 and `FocusSessionManager.IsFocusActive` stays false. Quiet mode engaged: colour shows, nothing pulses. The WNF reading is undocumented. |
| Fullscreen apps | Works. The appbar `ABN_FULLSCREENAPP` notice hid the island and brought it back, twice. |
| Top taskbar | Works on Bada's PC and in Sandbox. |
| Auto-hide | Sandbox: the island hides with the bar, shows when the bar slides in, and hides again when it leaves. |
| Small taskbar buttons | The bar shrinks from 60 to 40 px and the 40 px capsule filled it. Fixed: the capsule is now min(32, bar - 8) logical px, rebuilt when the bar or DPI changes. Sandbox shows the 30 px capsule inside the 40 px bar with room around it. |
| Left and right taskbars | Sandbox: the 32 px circle shows in the bottom-most gap on both, idle and yellow. On Bada's PC nothing showed on the left bar earlier, most likely because the taskbar rose above the island; the on-top check handles that (not re-checked on the PC yet). |
| Gap changes (tray icons, apps) | The Do Not Disturb bell widened the tray and the island covered the tray's arrow, because the gap was only rescanned when the bar moved. Fixed with events: Windows 11 still keeps the old taskbar child windows (`MSTaskSwWClass`, `ReBarWindow32`, `TrayNotifyWnd`) sized to the new buttons and tray, and each resize fires `EVENT_OBJECT_LOCATIONCHANGE`, which the island already hooks for explorer. A burst of them runs one UI Automation scan 200 ms after it ends (at most 1.2 s late), applied only when the gap changes. Opening and closing Character Map moved the gap start (2281 → 2308 → 2254 px, scan 25 to 45 ms); the tray narrowing by 40 px moved the island (scan 42 ms). No events in 30 s idle. UI Automation events were tried first: structure events missed a new app button, and property events crash windows-rs 0.61 (see `MISTAKES.md`). The Do Not Disturb bell itself is not yet seen. |
| Idle CPU | 30 s each, a test dock on its own port with no hooks, read with the process cycle counter (`QueryProcessCycleTime`, ms at 4.2 GHz). Polling build (3176d4b, 1.5 s gap scan and 250 ms on-top check): 671 M cycles, about 160 ms (0.033% of 16 CPUs; 125 ms by the 15.6 ms tick clock, which earlier gave 109 ms). Event build: 8 to 16 M cycles, about 2 to 4 ms (under 0.001%; 0 ms by the tick clock). One working Claude session: 79 M cycles, about 19 ms (the minute label and the 30 s liveness check). The only timer left at idle is the 5 s on-top fallback. Explorer's own cost of the old UI Automation scans is not in these numbers. |
| Hidden means still | A fullscreen notice hides the island and stops the wake, rotation and on-top timers; nothing is drawn, the inbox still listens and the sources still take events. With a working session, no timer fired in 31 s and the dock used 0.2 M cycles (about 0.1 ms) in 30 s. On show it caught up in one refresh ("working 1m"). Simulated by posting `ABN_FULLSCREENAPP` to a test dock, not with a real game. |
| Memory, GPU text device | 60 MB private, 64 MB working set, 29 threads. |
| Memory, WARP text device (default) | 7.5 to 8.6 MB private, 34 MB working set (mostly shared system DLLs), 15 to 18 threads; 9.5 to 9.9 MB private with one working session (2026-12-01, with the stage window). It was 10.2 MB and 36 MB before. Same pixels. Text only re-renders on a state change, so software rendering costs nothing at idle. |
| Clean Windows | The first Sandbox run failed: `VCRUNTIME140.dll` is not on a clean Windows. Linking the C runtime statically (`.cargo/config.toml`) fixed it; the exe now imports only system DLLs. |
| Light taskbar | Sandbox runs Windows light mode. The neutral glass reads as a grey pill and the white "5h" label nearly vanishes; yellow "Needs you" reads fine. Needs the light rendition, which is an open design question. |
| Exe size | 353 KB release with the static C runtime. |

## Claude Code integration

Integrations never touch windows. Each one turns what it hears into a `Status` (a tone plus at most four parts), and the dock enforces GUIDELINES.md on it in `Status::conform()`. Claude and Demo are the first two.

- **Inbox.** The island listens on `127.0.0.1:47821`. `POST /<integration>/<path>` goes to that integration on the UI thread; its answer is the HTTP reply. A request whose `Host` is not `127.0.0.1` or `localhost`, or whose `Origin` is not the dock's own `/panel`, gets 403, so web pages cannot reach the inbox. Port 39113 belongs to Galleon Deck's bridge, so it is not reused.
- **Hooks.** `~/.claude/settings.json` posts every hook payload to `/claude/event?entry=…&host=…&attended=…&pid=…` with an async curl (5 s timeout, errors swallowed, so a closed island costs nothing): SessionStart, SessionEnd, UserPromptSubmit, PreToolUse (every tool, since `settings.json.bak-smartdock4`), PermissionRequest, PostToolUse, PostToolUseFailure, Notification, Stop, StopFailure. The query carries `CLAUDE_CODE_ENTRYPOINT`, `CLAUDE_CODE_HOST_SESSION_ID`, `CLAUDE_CODE_SESSION_ATTENDED` and `CLAUDE_PID` from the hook's environment. Backups: `settings.json.bak-smartdock` (before the hooks), `settings.json.bak-smartdock2` (before the query) and `settings.json.bak-smartdock3` (before the ask hook).
- **Ask hook.** A second PermissionRequest hook is synchronous: `curl -s -m 590 --data-binary @- ".../claude/ask?<same query>" || true`, hook timeout 600 s. The island holds the connection and replies with the decision JSON when a card button is clicked. An empty reply (island closed, prompt answered elsewhere, a Routine nobody watches) leaves Claude's own dialog in charge.
- **Status line.** It posts its JSON to `/claude/status` with the same query and prints the island's reply: `Opus 5.5 · ctx 41% · 5h 62% until 15:18 · 7d 41%`. It is the only source of the 5-hour and 7-day usage.
- **Sessions.** One item per session, named after the conversation: the last `custom-title` line in the transcript at `transcript_path` (Claude Desktop names every session; the CLI writes one on `/rename`), else the folder the session was first seen in (a later `cd` does not rename it). The island reads the last 64 KB of the transcript, then 1 MB, then 4 MB, on the first event, on each prompt and on each stop; the title line repeats every turn, at most 1.4 MB apart in a 57 MB transcript. Desktop writes the first title a few seconds after the first prompt, so while a session has no title the island also reads the last 64 KB on each of its events. A tool event from a session not marked working marks it working, so sessions come back after an island restart.
- **Activity.** Line two of a working row. First choice: the plan step in progress, as "n/total · step", followed from PostToolUse of Desktop's `mcp__ccd_turn__update_plan` (full `items`, or `advance`, `done` and `start` deltas) and the CLI's `TodoWrite` (`activeForm`). Otherwise the running tool from PreToolUse: a Bash or PowerShell call's own `description`, "Editing card.rs", "Reading NOTES.md", "Searching for …", "Agent: …". Cleared on each prompt; the newer CLI task tools (TaskCreate, TaskUpdate) are not followed yet. Origin: `attended=0` is a Routine, entrypoint `claude-desktop` or a host id is Desktop, anything else is CLI. A session whose `CLAUDE_PID` has exited drops out (checked every 30 s while it works or waits).
- **What shows** per session, first match wins: needs you (yellow, beacon) → failed (red) → working, with minutes → waiting for you (yellow, beacon) → done (green for 8 s, then a calm "done in 4m 12s" for 30 min).
- **Waiting for you.** A turn that ends on a question: Desktop's `mcp__ccd_turn__wrap_up` call carries an `ask`, or the last line of the Stop hook's `last_assistant_message` ends with "?" (markdown stripped). The card row shows the question. Claude Desktop writes its own closing question and buttons about 3 s after the turn ends, as `answerBox` in `%APPDATA%\Claude\claude-code-sessions\<account>\<org>\local_<id>.json`; a thread in `desktop.rs` watches that folder with `ReadDirectoryChangesW` and posts a box to the Claude integration only when its `afterUuid` is the file's `lastAssistantUuid` (the app keeps the old box while the next turn runs). The box's `ask` replaces the question and its `actions` become buttons: `{"label"}` as written, the app's own actions (`commit`, `create_pr`, `verify` and the rest) with the app's label, and the app's prompt as the copied answer. `archive` is left out. A box that arrives while the session works is ignored. It does not expire; it clears on your next prompt, when the session starts a new turn, or when its `CLAUDE_PID` exits (checked every 30 s while it waits). Limit reached (red, until the reset) is its own item. With no item: the 5h usage ring, or the mark alone.
- **Several at once.** Items sort by rank: needs you, failed or limit, done, working, idle. Items of the top rank take 5 s turns on the island and "+N" counts the rest. Hovering the island or an open card pauses the turns.
- **Card.** Header: the Claude mark, "Claude Code", the 5h ring and "5h 62% · 7d 41%". Rows: a state dot (amber needs you, red failed, green done, breathing white working), the project, the detail and the source tag. Six rows, then "+N more". It opens by itself when an item starts needing you, never in quiet. A card with a prompt holds 7 s (`HOLD_TIMER`) unless the pointer is on it, then sinks and re-runs the island's beacon pulse (`Island::beckon`). That card is the question alone (`Content.asked`, built in `group::question`): the session name, a "Waiting m:ss" chip, the ask and its buttons, 376 px wide like the mock's permission card. Hovering brings the same card back while a held prompt waits; a closing question that has had its card goes back into the list. The chip redraws on a 1 s timer only while that card is open. Answering the last decision returns an `Outcome` from `Integration::answer`: the card dims (`morph.dim`), swaps to the result 110 ms later (`Card::resolve`, text + 88 px wide, 64 px tall, the check stroked in with `TrimEnd`), and closes 1.5 s after that, even under the pointer. An answer with no outcome closes the card at once, as before.
- **Answering prompts.** A waiting row shows the prompt and buttons. Permission: Allow (`behavior: allow`), Always allow (allow plus the payload's `permission_suggestions` as `updatedPermissions`, shown only when there are any) and Deny (`behavior: deny` with a message). AskUserQuestion: one button per option for a single, single-choice question, answered with `allow` and `updatedInput` = the original input plus `answers: {question: label}`. The island holds prompts from Desktop and CLI sessions; a Routine's prompt gets an empty reply at once, since nobody watches it. The terminal keeps showing its own dialog while the island holds, so whichever answers first wins. A click answers, then the card closes.
- **Opening a session.** Desktop rows run `claude://code/continue?session=local_<id>`. It is undocumented: found in the desktop app's link handler, which only accepts `local_` ids. CLI rows walk the parent processes of `CLAUDE_PID` up to the terminal window and bring it forward; Windows Terminal cannot be told which tab. `claude-cli://open` has no resume form.
- **Kept in memory only:** session id, project folder name, conversation title, origin, host id, pid, which agents are waiting, timings, the plan's step texts, the current tool's description (a file name, a command, a search) and the rate-limit numbers. No prompt text and no tool output. The tool input of a waiting prompt (a command, a file path, a question) is kept until it is answered, then dropped.
- **Saved across restarts.** On quit the island writes `island-spike.state.json` beside the exe (`island-spike.<port>.state.json` for a test dock) and reads it back at start: per session the id, project folder name, conversation title, transcript path, origin, host id, pid, which agents are waiting, whether a closing question waits (not its text), when it finished and how long it took, whether it failed, and the plan's step texts. Only sessions whose `CLAUDE_PID` still runs come back. A waiting session comes back as "needs you" without its prompt text; a working one comes back at its next tool event, with its timer restarted. The prompt's tool input and the current tool's description are never written. A crash loses the state; the island only saves on a clean quit.
- **Test without Claude:** `bash fake-claude.sh <step> [project] [cli|desktop|routine]`, steps `usage`, `prompt`, `ask`, `answer`, `stop`, `fail`, `limit`, `end`.
- **Command line.** `dock.exe` is a console program built beside the island. It posts to the inbox: `dock state` prints the island, the card and every item as JSON; `dock send <route> [body|@file]` posts any hook payload and prints the reply (it waits while a prompt is held); `dock card open|close`; `dock press <key> [answer]` opens a row or answers its prompt; `dock shot <file.png>` captures the island and the card; `dock quit`. The island answers `/dock/...` routes itself, after the refresh, so `state` shows the result of the command. `SMART_DOCK_PORT` moves the inbox and the log name, which is how the end-to-end tests run a dock on port 47831 beside the real one.

| Check | Result |
|---|---|
| Synthetic events | All seven states render on the real taskbar: mark only, 5h 62% white ring, 5h 86% red ring, yellow Needs you, green done, calm check, red Limit reached. |
| Live hooks | This session's PostToolUse reached the island 0.4 s after it started, with no Claude restart: settings reload while running. |
| Large bodies | curl holds a body over 1 KB until the server answers `100 Continue`; the inbox answers it. |
| Composition | An ExpressionAnimation copies scalar parameters when it starts, so a window-width parameter went stale and clipped the capsule. Fixed by referencing the root visual's live `Size` and a `CompositionPropertySet` for the anchor. |
| Hook environment | Desktop hooks carry `CLAUDE_CODE_ENTRYPOINT=claude-desktop`, `CLAUDE_CODE_HOST_SESSION_ID=local_<uuid>`, `CLAUDE_CODE_SESSION_ATTENDED=1` and `CLAUDE_PID`. Only `CLAUDE_PID` and the session id are documented. This session logs as Desktop with its pid. |
| Several sessions | Three fake sessions (CLI, Desktop, Routine) took 5 s turns on the island. Ask, stop and fail brought the right one forward as needs you, done and failed. Log only: the PC was locked. |
| Card | Driven with posted window messages while the PC was locked. A click on the empty island opened "Nothing running". Rows grew to 3, then to 6 plus "+2 more", while it was open (111, 197 and 369 px tall at 125%, sitting 10 px above the bar). A header click did nothing; a row click opened that session and closed the card. Bada has since seen it on the PC. |
| Prompt answers, fake | A held Desktop Bash permission answered Allow; a held question answered "Ship it" with `answers` filled in. A CLI ask got an empty reply in 78 ms. Posted test clicks must come from a DPI-aware process: Windows scaled an unaware script's (70, 142) to (87, 178). |
| Prompt answers, live | PermissionRequest fires for AskUserQuestion in Claude Desktop, and Desktop's own question UI still shows and still answers while the hook holds. Bada answered a question from the card: Claude got "Stay open (Recommended)" 0.1 s later. The card stayed open the 91 s the prompt waited. |
| Prompt answers, CLI live | A Claude Code 2.1.327 CLI session (Haiku, default permission mode, started with every `CLAUDE*` and `ANTHROPIC*` variable removed) asked "Which color?" through AskUserQuestion. The terminal showed its own picker while the island held the hook. `dock press` on Blue answered it: the CLI printed "Which color? → Blue" and "Allowed by PermissionRequest hook", then wrote Blue to a file. |
| Early close | The auto-opened card closed about 3 s in, before a prompt could be answered. Fixed: the close timer skips a card that holds buttons, and a card whose prompt is answered elsewhere closes 400 ms later. |
| Titles and activity | Screenshot on the PC, three rows: "Desktop · Magic Taskbar widget system · working" over "6/7 · Rebuild, test, check screenshot" (this session's plan), "Desktop · Dynamic bubble system with drag… · working" over "Run the stand-in inbox to preview the panel" (the other session's Bash description), and a fake "CLI · match-defense · needs you" with no line two. |

## Still to test (needs Bada at the PC)

1. Left taskbar on the real PC: does the circle show now? The log counts each time it fell below the taskbar.
2. Turn on Do Not Disturb so the tray grows: the island should step left within about 0.2 s, and the log should show `gap changed`.
3. Auto-hide: does hovering the island keep the bar up? (Sandbox cannot hover.)
4. Tray icon menu (in the hidden-icons flyout): Pause alerts, then Next state should stay calm (no pulse).
5. A second monitor, if one is around.
6. Hover the island with two or three sessions running: the card should open after 300 ms, highlight the row under the pointer and close 400 ms after you leave. Check the look.
7. Click a Desktop row: does `claude://code/continue` open that session? Click a CLI row: does its terminal come forward?
8. The next scheduled task run: does it show with the Routine tag (`attended=0`)?
9. A real permission prompt: in a Desktop session in Ask permissions mode, have Claude run a new Bash command, then click Allow, Always allow and Deny on the card (one run each). Does Desktop's own prompt clear when the card answers?
10. Right-click the island, Show, World clock. Hover it, click the gear at the card's top right, then Cities: tick a city in each region and check the island and the tiles on the card. Does the panel read well in light and dark mode?
11. Copy your Google Calendar's secret iCal address, then the calendar card's gear, Paste calendar link. Does the next event show within a few seconds, and do the card rows match Google Calendar for the next week?
12. Show, Markets: a second capsule should grow beside the clock. Then right-click the clock, Merge with, Markets: the two should melt into one, split by a thin line. Then Split apart.
13. Right-click the island: the glass menu should rise from the pointer, and hovering Show should bud its submenu out beside it after about a quarter second. Try the arrows, Enter and Esc, then a click off the menu. Does it read well over a bright and a dark window?
14. Right-click menu, Glass refraction: untick it over a striped or busy window. The edge bend should go at once, and the dock should show in a Snipping Tool capture. Tick it again: the bend comes back and the dock leaves captures.
15. Hand over: open the clock's card, then sweep the pointer fast onto the markets island. The clock card should sink into the clock and the markets card rise from the markets island, never slide across. Not seen: shots are too slow for the 170 ms between the two.
16. Two Desktop sessions asking at once (two new Bash commands in Ask mode): the card should open by itself on the first with "1 of 2", stay open after Allow, and show the second.
17. End a Desktop turn where Claude offers next steps: the island turns amber and the card shows each step as a button. A click should copy it and open the session; paste it with Ctrl+V and send.
18. Quit Claude Desktop with no session working: the Claude island should leave within a second. Open Claude again: it comes back in its old place. Then gear, "Keep on the dock when closed", and quit Claude: it stays.

## Sandbox tests

Windows Sandbox runs the same Windows build, clean, so taskbar settings can change there without touching the real PC.

1. `cargo build --release`
2. `Start-Process spike\sandbox\island.wsb`. Keep the Sandbox window visible; it closes itself after about 3 minutes.
3. `spike\sandbox\sheet.ps1 -Dir spike\sandbox\out -Out spike\sandbox\out\sheet.png` builds one image of every case.

`sandbox/run.ps1` sets `TaskbarLocation`, `TaskbarAl`, `TaskbarSize` and the auto-hide byte in `StuckRects3`, restarts Explorer, runs the spike, clicks once to "Needs you" and saves screenshots and logs to `sandbox/out/`. Cases: bottom centred, bottom left, top, left, right, small buttons, auto-hide. Sandbox reports quiet time (first hour of a new user), so it never pulses there.

## Refraction cost (tier 2)

Tier 2 captures the dock's monitor with Windows Graphics Capture on a hardware Direct3D 11 device and draws the glass body with the mock's lens in a pixel shader (`capture.rs`, `refract.rs`, `DESIGN.md` Native recipe tier 2). The stage window is excluded from capture. A captured frame only leads to work when one of its dirty rects touches the glass and does not stay inside the dock's own glass and shadow; the glass then repaints only if a 1/8-scale readback of the region behind it changed. Capture stops while the dock is hidden.

Measured 2026-12-01 on the founder's PC (3840 x 2160 at 125%), test dock on port 47841, real dock paused, 20 s per scene, same binary started with refraction off (tier 1) and on (tier 2). "Stripes" is a 60 fps animated window behind the card's area. Other apps on the monitor kept repainting during every scene.

| Scene | Dock CPU, tier 1 | Dock CPU, tier 2 | Dock GPU 3D | DWM GPU 3D, tier 1 → 2 |
|---|---|---|---|---|
| Idle, card closed | 1.3 M cycles, 0 ms | 430 M cycles, 109 ms | 0 → 0.02% | 0 → 1.0% |
| Stripes, card closed | 9.9 M cycles, 0 ms | 2,773 M cycles, 656 ms | 0 → 0.40% | 2.1 → 2.4% |
| Card open, still backdrop | 18 M cycles, 0 ms | 919 M cycles, 125 ms | 0 → 0.01% | 4.7 → 3.2% |
| Card open over stripes | 5.8 M cycles, 0 ms | 2,939 M cycles, 938 ms | 0 → 0.49% | 6.7 → 6.1% |

| Resource | Tier 1 | Tier 2 |
|---|---|---|
| Private memory | 10.3 to 11.4 MB | 63 to 71 MB (the hardware Direct3D device and its driver; not broken down) |
| GPU memory (dedicated) | 0 MB (WARP) | 113 to 115 MB; the two 4K capture buffers account for 66 MB of it |
| Start-up, "build" in the log (island, card, stage) | 58 ms | 326 ms (hardware device and shader compile) |

Before the own-rect filter and the readback gate, tier 2 repainted about 50 times a second at idle (`MISTAKES.md`). The readback costs 100 to 200 µs per check; most of the remaining CPU is receiving up to 60 capture frames a second whenever anything on the monitor moves.

Product costs beyond the numbers: the dock disappears from screenshots, recordings and screen shares (it is excluded so it never refracts itself), protected video behind it reads as black, and the backdrop under the glass should lag the real screen by about one frame (not measured).

Cheaper next steps, not tried: cap capture at 30 fps (`FRAME_INTERVAL` in `capture.rs`), refract only while the card is open and keep tier 1 for the island on the taskbar, copy the region on arrival and keep one capture buffer instead of two.

### Switching it off

"Glass refraction" in the right-click menu and `dock refraction on|off` switch tiers while the dock runs, and the choice is saved in `settings.json` under `dock`. Off drops the capture, the Direct3D device and the drawing surface, puts the tier 1 glass brush back and lets the stage show in captures again. Measured 2026-12-01 on the same PC, test dock on port 47841, 4 s per reading:

| State | Dock CPU | Private memory | GPU memory (dedicated) |
|---|---|---|---|
| Refraction on | 190 to 470 ms | 60 to 66 MB | 113 MB |
| Switched off while running | 0 ms | 15 to 18 MB | 32 MB for every capture session since the dock started |
| Started with refraction off | 0 ms | 8 to 9 MB | 0 MB |

## Known gaps in the spike

- The window is as wide as the widest state, so its invisible part eats clicks on the empty taskbar to the island's left.
- Primary monitor only.
- Tier 1 (refraction off) cannot bend the backdrop at the edge or fringe its colours: Composition will not transform a backdrop brush. A `CompositionVisualSurface` of a host-backdrop visual can be moved and scaled (tested), but that backdrop is blurred so wide that a 48 px checker behind it reads as one flat colour, so a bend shows nothing. Tier 2 bends it; see Refraction cost.
- Tier 2 does not see a change that stays entirely under the glass and its shadow (a blinking caret behind the card, say) until something larger changes, because the dock cannot tell such a rect from its own redraw. Protected video behind the glass reads as black. Right after `dock shot`, one captured frame may still contain the dock.
- Every capture session leaves one monitor-sized buffer of GPU memory behind when it closes: 31.9 MB at 3840 x 2160, measured as +32 MB per switch off and on, steady after 10 s. A session restarts each time refraction is switched on and, through the same code, each time the dock comes back after a fullscreen app (that path not measured), so GPU memory grows until the dock restarts. It still happens when the dock takes no frames at all, and changing the pool's buffer count, dirty-region mode, update interval, free-threaded pool, border, cursor or display affinity, reusing the capture item or reusing the Direct3D device does not stop it. A closed session's frame pool cannot start another one ("Catastrophic failure"). Seen on Windows 11 build 26300 (Insider) only, so it may be a Windows bug. Not fixed.
- Events sent while the island is closed are lost; a session reappears on its next event.
- Cloud routines are invisible: they fire no hooks on this PC.
- Questions with several parts or several choices show without buttons.
- A prompt left for 590 s lets the hook time out; the card keeps showing it until Claude moves on.
- The tray icon is the generic Windows application icon.
- The row has no overflow yet: when the islands are wider than the gap they all drop to their first part, and a row too long even for that runs past the gap. Islands cannot be dragged into a new order; the row keeps the order they were shown in.
- A Claude Code island taken off under Show stays off, even when a session needs you.
- Claude Desktop's closing question cannot be sent from the card: `claude://code/continue` reads only `session` and `source`. A pick copies the answer, opens the session, and `paste.rs` presses Ctrl+V once a `claude.exe` window is in front: on the next foreground event, or at once when Claude already is, then after 700 ms so the app has switched sessions. It gives up after 6 s. Keys alone are not enough: Desktop's keyboard focus can sit in the transcript or in its terminal panel ("Terminal input"), and then a paste and Enter go nowhere, or into a shell. So a worker thread finds the message box through UI Automation (an Edit whose class holds `ProseMirror`, named "Prompt", about 60 ms), skips it when it already holds a draft or when two sessions show side by side and neither box has focus, calls `SetFocus`, presses Ctrl+V, reads the box back, and presses Enter only when it holds exactly the answer. Anything else leaves the answer on the clipboard and says why in the log ("answer to Claude: ..."). Before opening a link the dock calls `AllowSetForegroundWindow(ASFW_ANY)`: the click gives the dock the right to change the foreground, and Claude only comes forward if the dock passes it on. A pick sent from `dock press` has no click behind it, so Claude stays behind and nothing is pasted. A CLI session still only copies.
- Pushed islands cannot add fields to the gear panel: the dock has no way to hand a changed value back to the program that pushed the island. Only "Keep on the dock when closed" shows for them, when they name an `app`.
- An app is noticed when one of its windows comes to the front, or at the next scan when the island list changes. An app started minimised, or with no window, is not seen until then.
- In a merged card, if two members both have a prompt waiting, the first one drawn opens its buttons, which may not be the first that arrived.
- The calendar is parsed on the UI thread, once per fetch (every 10 min). The log shows how long it took; a very large calendar could stall a frame.
- A settings change through the inbox that names several keys keeps the keys applied before the one refused.
