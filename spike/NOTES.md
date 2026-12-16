# spike

`spike/` is Marbles itself, the app that ships. This file keeps only what the code cannot tell you: the measured figures `PRODUCT.md` quotes, platform gotchas, the parked Codex approval work and what is still open. Commands are in `CLAUDE.md` and `marbles-cli help`. Old results tables, test logs and the refraction record are in git history.

## Run it

- `Marbles.exe demo` starts on the demo states, `show=<source>` with that source added.
- `fake-claude.sh <step>` posts fake Claude Code hooks to the real dock (usage on its second line).
- Windows Sandbox tries taskbar layouts without touching the PC: build, then `Start-Process spike\sandbox\island.wsb` and keep its window visible. `run.ps1` walks each layout, saves shots to `sandbox\out\` and shuts the Sandbox down; `sheet.ps1 -Dir spike\sandbox\out -Out spike\sandbox\out\sheet.png` joins them. Sandbox reports quiet time, so nothing pulses there.
- `shell.wsb` runs `shell.ps1` on the debug build (`cargo build` first): a test dock through three Explorer restarts, Win+D and back, Start open and closed, every option of Settings' smaller-icons and Taskbar size settings, and a taskbar filled with 40 windows. Each restart also checks that the marbles leave while there is no taskbar. Each check needs the island placed on the taskbar, its window above the taskbar and its pixels on the screen; each size step also checks the marbles' size against the taskbar's and that each shows something inside; PASS and FAIL lines, shots and the dock's log land in `sandbox\out\shell\`. The Sandbox runs Windows 11 build 26100, not the host's, and is a Remote Desktop session.
- `install.wsb` runs `install.ps1` on a release's installer: put the run's artifact in `spike\target\sandbox-install` (`gh run download <run> -n Marbles-X.Y.Z -D spike/target/sandbox-install`) first. It fakes Claude Code settings and a Microsoft Store Claude Desktop, installs with `Setup.exe --silent`, connects both from the card, disconnects Claude Desktop from the gear and connects it again, then uninstalls with Windows' own uninstall command and compares every settings file with what was there before. Results and shots land in `sandbox\out\install\`. It sets `SMART_DOCK_PORT` to the default port to skip sign-in, so the paths stay a real install's.

## Measured

Founder's PC, 3840 x 2160 at 125%, Windows 11 build 26300. A test dock on its own port unless it says the real dock.

| What | Figure | Date |
|---|---|---|
| Idle CPU, no sessions | 2 to 4 ms per 30 s, under 0.001% of 16 CPUs (`QueryProcessCycleTime`) | 2026-12-01 |
| Hidden by a fullscreen app, one working session | no timer fired in 31 s, about 0.1 ms CPU per 30 s | 2026-12-01 |
| Rest and economy mode with Dota 2 (borderless, 3840 x 2160), real dock | hidden while Dota is in front, also when the dock starts mid-game; back and faded within 0.1 s of each alt-tab, including a 0.8 s in-and-out | 2026-12-04 |
| Memory, island alone, WARP text | 7.5 to 8.6 MB private | 2026-12-01 |
| Memory, real dock, segment heap | 17.2 MB private bytes and 11.8 MB private working set 3 min after start; 18.0 and 16.6 MB at 10 min; 20.7 MB private bytes at 13 min, Claude sessions working | 2026-12-04 |
| CPU, two sessions taking turns | 0.20 to 0.47 s per 30 s | 2026-12-04 |
| Exe size | about 2.9 MB release, static C runtime | 2026-12-04 |
| Mixed display scale, 125% and 100% screens side by side | a marble is 40 px tall on the 125% taskbar and 32 px on the 100% one, its card 0.8 times as wide, and both are their first size again when moved back (`a_marble_and_its_card_take_the_scale_of_the_screen_they_are_on`) | 2026-12-04 |
| Explorer restart, Windows Sandbox (`shell.wsb`), three in a row | marbles back on the new taskbar, above it and drawn, 1.8 to 2.3 s after its window appears (Windows announces it about 1 s after creating it), and still there 8 s later | 2026-12-04 |
| Win+D, Windows Sandbox (`shell.wsb`) | marbles stay drawn above the taskbar through Show desktop and back | 2026-12-04 |
| Remote Desktop session (Windows Sandbox, `SM_REMOTESESSION` 1) | marbles on the taskbar 1.1 s after start; `marbles-cli state` answers in 0.7 s at start and under 0.21 s through every restart | 2026-12-04 |
| Waking from sleep and getting back online, with Windows' messages posted by the test | a fetch that failed goes out again within 0.1 s of each (`a_failed_fetch_is_tried_again_when_the_pc_wakes_or_gets_back_online`) | 2026-12-04 |
| A real sleep and wake, real dock | Windows' wake message came while the PC was still locked; every fetch went out 0.1 to 0.8 s after the founder signed back in | 2026-12-05 |
| Explorer restart while the taskbar is gone, Windows Sandbox (`shell.wsb`), three in a row | marbles leave 0.03 to 0.04 s after Explorer is killed (the taskbar's destroy event) and come back 0.4 s after Windows announces the new taskbar, drawn | 2026-12-05 |
| The main screen turned off and on, real dock, two taskbars | marbles on the other screen with their text 1.6 s after Windows reported the change, back home when the screen came on; no frame failed. Before the 2026-12-05 shell fix they lost their text | 2026-12-05 |
| Start open, Windows Sandbox (`shell.wsb`), windows owned by the taskbar | marbles stay drawn above the taskbar while Start is open; real clicks open the card in 0.03 s and the menu takes Down and Escape, without taking focus from the app in front | 2026-12-05 |
| Explorer frozen, Windows Sandbox (`shell.wsb`) | the dock answers nothing and a click waits until Explorer goes on, then the card opens within 0.1 s; the same with the old unowned windows | 2026-12-05 |
| Explorer restarted from Task Manager, real dock, two taskbars | marbles gone within 1 ms of the taskbar closing, back 0.6 s after Windows announced the new one (2.7 s in all) | 2026-12-05 |
| Start open, real dock on the founder's PC, two taskbars, windows owned by the taskbar | the founder saw the marbles stay on the taskbar while Start was open | 2026-12-05 |
| Start open, real dock on the founder's PC (build 26300), 0.1.0-dev.7 build of 73487d3 after 15 min | the main taskbar's windows had no owner by the first z-order drop, 33 s after start, with no Explorer restart or relayout logged; Start covered every marble. A test dock beside it stayed owned through Start, and a stand-in window owned again with `GWLP_HWNDPARENT` stayed on the taskbar under Start. Cause not found | 2026-12-08 |
| "Show smaller app icons" set to Always, When taskbar is full, Never and Always again, Windows Sandbox (`shell.wsb`) | the taskbar stays 60 px and only its buttons move; the marbles follow the new free space within 0.1 s, drawn with their text. 0.1.0-dev.3 passed this too | 2026-12-05 |
| "Taskbar size" Small and back to Default, Windows Sandbox (`shell.wsb`), 125% | the taskbar goes from 60 to 40 px and the marbles from 40 to 30 px within 0.1 s, drawn with their text, and back. On 0.1.0-dev.3 the marble stayed an empty bubble even after Default, until the dock restarted (the shell fix of 2026-12-05) | 2026-12-05 |
| 40 windows that never combine, "When taskbar is full", Windows Sandbox (`shell.wsb`) | the taskbar stays 60 px and overflows into its `...` button; the clock marble goes round in the last 45 px beside the tray, and is back with its text when the windows close | 2026-12-05 |
| Install, connect and uninstall 0.1.0-dev.11, Windows Sandbox (`install.wsb`), Claude Desktop faked in a Store package folder | Setup.exe in 0.7 s, the dock answers 0.6 s after it starts; the card offers Connect Claude Code and Connect Claude Desktop, both connect, the gear's Disconnect Claude Desktop puts its settings back as they were; uninstall stops the dock and removes it in 0.3 s, then Claude Code's and Claude Desktop's settings match what was there before Marbles and the skill is gone. Velopack then shows "The application has been successfully removed" with OK | 2026-12-16 |
| Update 0.1.0-dev.9 to dev.10 on the founder's install while `marbles-cli mcp` runs from it, standing in for Claude Desktop (`Update.exe apply --package`) | applied in 3.5 s; Velopack's force-stop check matched no process, so the server kept running the old CLI and answering; the old `current` folder stays in `packages\VelopackTemp` (Access is denied) until that process exits | 2026-12-10 |
| Update 0.1.0-dev.10 to dev.11 on its own, on the founder's install, started minutes after dev.11 was published | the update check downloaded dev.11 5.7 s after the start, the dock faded out at the next quiet moment and closed at 6.5 s, and Velopack started dev.11 10 s after the first start; dev.11 moved all 14 saved spots from `\\.\DISPLAY2` to the 4K's monitor path and showed every marble on the 4K | 2026-12-16 |
| Real dock 3 h after start, 0.1.0-dev.7, eight marbles and three custom ones | 100 to 114 ms CPU per minute; 20.6 MB private bytes (peak 26.1), 15.6 MB private working set, 7.7 MB GPU committed, all WARP | 2026-12-07 |

### Cost per marble

`bench/bench.ps1`, two runs on 2026-12-07 at `4865c98`, nobody at the PC, both screens kept on. A test dock shows one marble at a time, warms up 20 s and is measured for 60 s. CPU is the process's cycles at 4.2 GHz; wakeups are context switches of threads alive at a 1 s sample. The plain dock shows the Simulator marble, which never changes. The main screen left Windows halfway through the second run (last point below), so that run's rows from Feedback on are left out and the tables after this one are the first run only.

| Marble | CPU, ms per minute | Wakeups per minute | Private bytes |
|---|---|---|---|
| Plain dock | 1.6 to 1.9 | 57 to 64 | 10.4 to 10.5 MB |
| Clocks, three cities | 94 to 99 | 1,340 | 11.1 MB |
| Markets, BTC and EUR/BRL | 26 to 28 | 463 to 481 | 12.3 to 12.4 MB |
| Now playing, nothing playing | 2.0 | 53 to 70 | 10.1 MB |
| Weather, animated badge | 1.9 to 2.1 | 79 to 80 | 11.8 to 12.0 MB |
| Calendar, no Google account | 1.6 | 60 to 64 | 10.9 MB |
| Feedback | 1.7 | 61 | 9.6 MB |
| Claude Code, no session | 1.7 | 56 to 67 | 9.9 MB |
| Codex and Antigravity, not running, so hidden | 0.5 (29 once) | 7 to 25 | 6.3 to 6.4 MB |

| All eight marbles, and Quick settings (since removed) | CPU, ms per minute | Wakeups per minute | Private bytes |
|---|---|---|---|
| Awake | 136 | 1,665 | 13.9 MB |
| Economy mode, the game behind | 2.3 | 100 | 12.8 MB |
| The game in front | 2.2 | 69 | 12.8 MB |
| First 30 s after the game closes | 116 | 1,359 | 13.8 MB |

- Antigravity's 29 was one burst inside a single scheduler tick, with no wakeups behind it; the other run read 0.5. Quick settings, an audio-device and keep-awake marble removed on 2026-12-08, read 1.7 alone, the same as the plain dock, with the same kind of burst once.
- Clocks redraws its text on WARP at every 5 s swap: about 8 ms and 110 wakeups a swap, about 70% of the awake dock. Economy mode stops the swap, which is most of its saving.
- A Claude Code session working, a tool call every 5 s: 15 ms per minute. Finished, showing "done": 6.
- One weather card open (rise, 6 s linger, sink): 121 to 132 ms CPU. Private bytes peak at 14.0 to 14.7 MB and fall back to 10.8 MB.
- The real dock on the founder's PC for 3 minutes (Claude Code with Codex and Antigravity, Clocks with Calendar, Weather, Markets, a package marble, Now playing, Quick settings): 50 ms per minute, 537 wakeups, 16.1 MB private bytes.
- A taskbar button that keeps changing width, 2026-12-07, `bench.ps1 -Parts alone -Marbles clocks`: a window shown and hidden every 2.5 s under its own app ID stood in for a blinking label, since labels are off on the founder's PC. `taskbar_changes` counts the bench dock's `free space on` lines in each row. Before: 76 to 84 ms and 2,600 to 3,000 wakeups a change, 1.3 to 1.9 s per minute at 14 to 25 changes, most of it the whole-taskbar scan asking the dock's own windows about themselves (`MISTAKES.md`). After scanning only the buttons' XAML content and taking freed space once it has stayed free 4 s: 24 to 25 ms and 830 to 960 wakeups a change, 0.6 to 0.8 s per minute at 24 changes, and the marbles beside the button stay still.
- A screen that leaves Windows can make the dock spin, 2026-12-07 23:17: the 4K main screen went off with the bench holding the display on, so it was turned off or slept by itself, and Windows dropped it. The dock kept the dead taskbar (`Invalid window handle`) and flipped between "resting: fullscreen" and "awake after resting" about 30 times a second, on the real dock and on every test dock started meanwhile: 10 to 11 s of CPU and 200,000 wakeups a minute, for almost 5 minutes, until the bench's stand-in game made the dock rebuild its taskbars. Fixed 2026-12-08: every hide and show asked for a layout and pushed the one already waiting back by 300 ms, so the layout that drops the dead taskbar never came. A layout already due now keeps its time, and `display_changes_that_keep_coming_never_hold_back_the_layout` in `tests/dock.rs` fails without that.

Yesterday's dock against today's, 2026-12-09 22:37 to 2026-12-10 01:13, nobody at the PC: `bench.ps1 -Parts alone,economy,busy` on `ad90b4d` (the last commit of 2026-12-08) and `0358332`, in the order old, new, old, new. Then the dock's CPU second by second around one weather card, and Clocks alone, twice each on two builds in between: `c7fda47`, after the compositor eye candy (`5b2cb6b`), and `0adf561`, after the springs (`cbb1195`).

| CPU, ms per minute | `ad90b4d` | `0358332` |
|---|---|---|
| Plain dock | 1.7 to 2.1 | 1.8 to 2.1 |
| Clocks alone | 126 to 144 | 159 to 176 |
| Hardware alone | | 133 to 168, 1,040 to 1,340 wakeups |
| The eight marbles awake | 192 to 200, 3,400 to 3,560 wakeups, 14.0 MB | 218 to 238, 3,690 to 3,970 wakeups, 13.3 to 14.3 MB |
| Economy mode | 3.0 to 3.2 | 2.7 |
| The game in front | 3.0 | 2.3 to 2.6 |
| A weather card opened, 15 s window | 533 to 609 | 964 to 1,021 |

- One weather card opened: 155 ms of the dock's CPU at `ad90b4d`, 170 after the eye candy, 220 to 235 after the springs, 260 to 300 at `0358332`. The springs keep the card moving about a second longer: 60 to 80 ms in the second after the rise, where the older builds read 0. A card that has settled costs 1.5 to 2 ms a second on every build, and DWM's CPU during the rise and while open was the same on old and new.
- Clocks alone was highest on the springs build (192 and 207) and between the two at `0358332`. Its city swap is the extra 30 ms a minute of the awake dock: about 2.5 ms more per swap.
- Private bytes and GPU memory did not move: 4.8 MB committed on every row.
- Hardware samples every 3 s, so 7 to 8 ms and 50 to 65 wakeups a sample, sampling and redraw together.
- DWM per row swings by 2,500 to 5,500 ms a minute with nothing of the dock on screen (Codex hidden), so only large changes show there. Weather alone read 11,900 new against 6,800 to 7,300 old in both rounds, with Calendar and Markets beside it 2,000 up: not settled. From 00:35, after a session-unlock event with nobody at the PC, the Logitech Options+ agent held a full core and DWM 1.26 cores for at least 40 minutes, so the in-between runs leave DWM out.
- The founder's PC (Ryzen 7 5800X, 16 threads, 64 GB) the same night, apps idle, ms per minute and private MB: Chrome 19,500 and 8.2 GB, Unity Hub 1,710, Discord 760 and 910 MB, Steam 550, Windows Defender 530, Claude Desktop 370, Logitech Options+ 280, Explorer 97.

## Gotchas

- Windows raises no event when a window moves above the dock, and the taskbar rises with no click. So the dock walks the z-order `TOP_SOON_MS` after every foreground and taskbar event, `TOP_RISE_MS` after a foreground change, and every `TOP_FALLBACK_MS` as a fallback (`main.rs`). Keep all three.
- Do Not Disturb shows only in the shell's undocumented Focus Assist WNF profile (`quiet.rs`). `SHQueryUserNotificationState` and `FocusSessionManager.IsFocusActive` do not change.
- A Composition `ExpressionAnimation` copies scalar parameters when it starts: reference a visual's live `Size` and a `CompositionPropertySet`, not a number. A spring's `Period` is 1/omega; the mock's response is 2*pi/omega (`glass.rs`).
- Composition will not transform a backdrop brush, so the glass cannot bend what is behind it. Screen-capture refraction did, and was removed on 2026-12-02: open cards lagged, idle CPU rose from 0 to about 110 ms per 20 s, and it held 113 MB of GPU memory.
- Hook events sent while the dock is closed are lost; a session comes back on its next event.
- Now playing (`media.rs`, `pick`): Windows' current session counts only while it plays; otherwise take the one the watcher last saw stop. The current session can sit on a tab paused long ago, and Spotify refreshes its timeline while paused, so neither shows which pause is newest.
- `claude://code/continue?session=local_<id>` is undocumented (found in Claude Desktop's link handler), accepts only `local_` ids and reads only `session` and `source`, so a closing-question pick is pasted by `paste.rs`. `claude-cli://open` has no resume form. A pick from `marbles-cli press` has no click behind it, so Claude does not come forward and nothing is pasted.
- While Explorer restarts, the dock logs `Invalid window handle` for the dead taskbar until Windows announces the new one with `TaskbarCreated` (about 1.5 s), and the shell may report the dock itself as a fullscreen app for a moment. Both are harmless; judge a restart by what follows the new taskbar.
- Opening Start lifts the taskbar above every topmost window. The dock's windows are owned by their taskbar so they rise with it (`Rail::open`), and every z-order check owns them again if they have lost it (`App::lift`). While Start is open, `GW_OWNER` reads empty on those windows and they leave `EnumWindows`; `GA_ROOTOWNER` still names the taskbar. Windows then shares the dock's input with the taskbar's thread (`shell.ps1` checks it), and every Explorer restart gives the dock new windows (`relayout`).
- Windows renumbers `\\.\DISPLAYn` between boots: on 2026-12-16 the 4K main screen was `DISPLAY1` one boot and `DISPLAY2` the next, and every marble followed the old name to the other screen. A taskbar is known by its monitor's device path (`EnumDisplayDevicesW` with `EDD_GET_DEVICE_INTERFACE_NAME`, `taskbar.rs`), which holds the monitor's model and its port. Spots saved under a `DISPLAYn` name move to that screen's path once, at start (`spot::rename`).
- PowerShell passes `$null` to a .NET string parameter as an empty string: give `FindWindow` `[NullString]::Value` for "any title".
- Antigravity's `PreToolUse` hook denies on `{}`, forces prompts over Auto mode on `{"decision":"ask"}`, and auto-allows on `{"decision":"allow"}`, so `setup.rs` scopes `PreToolUse` (`allow`) to non-privileged UI/question/plan/subagent tools (`ANTIGRAVITY_PRE_MATCHER`) and keeps `PostToolUse` (`{}`) on `*`.

## Codex approvals (parked)

`src/codex_approval.rs` tracks command approvals for a future live connection; no running code feeds it. Codex's session files show no live approval and no way to answer one. Before anyone wires it up:

- Never start, restart or reconfigure a Codex daemon while other chats run.
- A newly launched app-server does not own a desktop session. `thread/read` does not subscribe; `thread/resume` does.
- Keep one tracker per connection, and reply only on the connection that delivered the request.
- Handle resolution elsewhere, reconnects, simultaneous prompts and replay with no duplicate or misrouted answer.
- Never attach a response capability to the unauthenticated inbox. Never guess or auto-approve.
- Test in a disposable Codex chat with a real manual approval.

## Still to test

- Left and right taskbars on the real PC; arranging on side and auto-hide taskbars; does hovering keep an auto-hide bar up?
- Drag, merge, hold-split, pull-off and the Now playing sliders with the real mouse. `marbles-cli pointer` and `slide` skip `WM_LBUTTONDOWN` and capture.
- A real Desktop Bash permission answered Allow, Always allow and Deny from the card.
- Idle cost with islands on two taskbars.
- Taskbar size Small on the founder's PC (build 26300).
- Connecting and disconnecting a real Remote Desktop client. Remote Desktop is off on the founder's PC, and the Sandbox session never disconnects.
- An uninstall that disconnects Antigravity. The Sandbox run covers Claude Code and Claude Desktop only.
- Claude Desktop installed fresh from the Microsoft Store, which keeps its files in its package. The founder's Store build writes to the old `%APPDATA%\Claude`, and the Sandbox, which has no Store, only fakes the package folder.
- Real calls; apps that always hold a mic (OBS, Voicemeeter) would read as a call that never ends.
- A refresher's 2-minute stop and CPU cap under load.
- Whether an open Antigravity App reads a changed `hooks.json` before it restarts.

## Known gaps

- Cloud routines fire no hooks on this PC.
- A prompt held past 590 s times out the hook; the card shows it until Claude moves on.
- The CLI's TaskCreate and TaskUpdate are not followed for activity.
- The calendar is parsed on the UI thread once per fetch.
- Claude Desktop's Chat tab shows no marble: chat fires no hooks and saves nothing readable on this PC. A UI Automation spike on 2026-12-07 could read it: a "Stop response" button while it answers, the screen-reader line "Claude finished the response", thinking steps as buttons, the chat's name in the page title ("<name> - Claude", where Code sessions end in "- Claude Code"). Up to 95 events per second, a full read in 25 to 60 ms. Dropped anyway: the tree froze for the 90 s Claude was minimized (the answer's end arrived only on restore), a chat behind the Code tab or another chat leaves the tree, and the dock would keep Chromium's accessibility on in Claude Desktop for good. A window covered by another app was not tested. Claude's first UI Automation query after it starts sees only the window frame; the page appears from the second.
