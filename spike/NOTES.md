# spike

`spike/` is Marbles itself, the app that ships. This file keeps only what the code cannot tell you: the measured figures `PRODUCT.md` quotes, platform gotchas, the parked Codex approval work and what is still open. Commands are in `CLAUDE.md` and `marbles-cli help`. Old results tables, test logs and the refraction record are in git history.

## Run it

- `Marbles.exe demo` starts on the demo states, `show=<source>` with that source added.
- `fake-claude.sh <step>` posts fake Claude Code hooks to the real dock (usage on its second line).
- Windows Sandbox tries taskbar layouts without touching the PC: build, then `Start-Process spike\sandbox\island.wsb` and keep its window visible. `run.ps1` walks each layout, saves shots to `sandbox\out\` and shuts the Sandbox down; `sheet.ps1 -Dir spike\sandbox\out -Out spike\sandbox\out\sheet.png` joins them. Sandbox reports quiet time, so nothing pulses there.
- `shell.wsb` runs `shell.ps1` on the debug build (`cargo build` first): a test dock through three Explorer restarts, Win+D and back, Start open and closed, every option of Settings' smaller-icons and Taskbar size settings, and a taskbar filled with 40 windows. Each restart also checks that the marbles leave while there is no taskbar. Each check needs the island placed on the taskbar, its window above the taskbar and its pixels on the screen; each size step also checks the marbles' size against the taskbar's and that each shows something inside; PASS and FAIL lines, shots and the dock's log land in `sandbox\out\shell\`. The Sandbox runs Windows 11 build 26100, not the host's, and is a Remote Desktop session.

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
| "Show smaller app icons" set to Always, When taskbar is full, Never and Always again, Windows Sandbox (`shell.wsb`) | the taskbar stays 60 px and only its buttons move; the marbles follow the new free space within 0.1 s, drawn with their text. 0.1.0-dev.3 passed this too | 2026-12-05 |
| "Taskbar size" Small and back to Default, Windows Sandbox (`shell.wsb`), 125% | the taskbar goes from 60 to 40 px and the marbles from 40 to 30 px within 0.1 s, drawn with their text, and back. On 0.1.0-dev.3 the marble stayed an empty bubble even after Default, until the dock restarted (the shell fix of 2026-12-05) | 2026-12-05 |
| 40 windows that never combine, "When taskbar is full", Windows Sandbox (`shell.wsb`) | the taskbar stays 60 px and overflows into its `...` button; the clock marble goes round in the last 45 px beside the tray, and is back with its text when the windows close | 2026-12-05 |
| Real dock 3 h after start, 0.1.0-dev.7, eight marbles and three custom ones | 100 to 114 ms CPU per minute; 20.6 MB private bytes (peak 26.1), 15.6 MB private working set, 7.7 MB GPU committed, all WARP | 2026-12-07 |

### Cost per marble

`bench/bench.ps1`, two runs on 2026-12-07 at `eca9e29`. A test dock shows one marble at a time, warms up 20 s and is measured for 60 s. CPU is the process's cycles at 4.2 GHz; wakeups are context switches of threads alive at a 1 s sample, second run only. The plain dock shows the Simulator marble, which never changes.

| Marble | CPU, ms per minute | Wakeups per minute | Private bytes |
|---|---|---|---|
| Plain dock | 1.7 to 3.8 | 53 to 60 | 10.4 MB |
| Clocks, three cities | 123 to 125 | 1,790 | 11.1 MB |
| Markets, BTC and EUR/BRL | 25 to 41 | 1,417 | 11.5 to 12.3 MB |
| Now playing, Slack holding the mic | 10 to 22 | 1,471 | 11.1 MB |
| Calendar, no Google account | 4 to 12 | 239 | 10.1 to 11.0 MB |
| Feedback | 1.8 to 7.6 | 611 | 9.6 to 9.9 MB |
| Claude Code, no session | 1.8 to 3.8 | 129 | 9.2 to 9.9 MB |
| Weather, animated badge | 2.2 | 79 | 11.7 MB |
| Codex and Antigravity, not running, so hidden | 0.6 to 4.5 | 10 to 183 | 6.3 MB |

| All eight marbles | CPU, ms per minute | Wakeups per minute | Private bytes |
|---|---|---|---|
| Awake | 199 to 255 | 6,153 | 13.8 to 14.2 MB |
| Economy mode, the game behind | 7 to 44 | 845 | 13.7 to 14.1 MB |
| The game in front | 3.1 to 5.4 | 161 | 13.8 to 14.1 MB |
| First 30 s after the game closes | 151 to 158 | 1,975 | 14.2 MB |

- Clocks redraws its text on WARP at every 5 s swap: about 10 ms and 150 wakeups a swap, half or more of the awake dock. Economy mode stops the swap, which is most of its saving; Now playing's audio events still run in it (the 44 ms of the second run).
- A Claude Code session working, a tool call every 5 s: 16 to 20 ms per minute. Finished, showing "done": 6 to 18.
- One weather card open (rise, 6 s linger, sink): 129 to 138 ms CPU. Private bytes peak at 22 to 23 MB and settle 4 to 5 MB above where they were.
- A taskbar button that keeps changing width, 2026-12-07, `bench.ps1 -Parts alone -Marbles clocks`: a window shown and hidden every 2.5 s under its own app ID stood in for a blinking label, since labels are off on the founder's PC. `taskbar_changes` counts the bench dock's `free space on` lines in each row. Before: 76 to 84 ms and 2,600 to 3,000 wakeups a change, 1.3 to 1.9 s per minute at 14 to 25 changes, most of it the whole-taskbar scan asking the dock's own windows about themselves (`MISTAKES.md`). After scanning only the buttons' XAML content and taking freed space once it has stayed free 4 s: 24 to 25 ms and 830 to 960 wakeups a change, 0.6 to 0.8 s per minute at 24 changes, and the marbles beside the button stay still.

## Gotchas

- Windows raises no event when a window moves above the dock, and the taskbar rises with no click. So the dock walks the z-order `TOP_SOON_MS` after every foreground and taskbar event, `TOP_RISE_MS` after a foreground change, and every `TOP_FALLBACK_MS` as a fallback (`main.rs`). Keep all three.
- Do Not Disturb shows only in the shell's undocumented Focus Assist WNF profile (`quiet.rs`). `SHQueryUserNotificationState` and `FocusSessionManager.IsFocusActive` do not change.
- A Composition `ExpressionAnimation` copies scalar parameters when it starts: reference a visual's live `Size` and a `CompositionPropertySet`, not a number. A spring's `Period` is 1/omega; the mock's response is 2*pi/omega (`glass.rs`).
- Composition will not transform a backdrop brush, so the glass cannot bend what is behind it. Screen-capture refraction did, and was removed on 2026-12-02: open cards lagged, idle CPU rose from 0 to about 110 ms per 20 s, and it held 113 MB of GPU memory.
- Hook events sent while the dock is closed are lost; a session comes back on its next event.
- Now playing (`media.rs`, `pick`): Windows' current session counts only while it plays; otherwise take the one the watcher last saw stop. The current session can sit on a tab paused long ago, and Spotify refreshes its timeline while paused, so neither shows which pause is newest.
- `claude://code/continue?session=local_<id>` is undocumented (found in Claude Desktop's link handler), accepts only `local_` ids and reads only `session` and `source`, so a closing-question pick is pasted by `paste.rs`. `claude-cli://open` has no resume form. A pick from `marbles-cli press` has no click behind it, so Claude does not come forward and nothing is pasted.
- While Explorer restarts, the dock logs `Invalid window handle` for the dead taskbar until Windows announces the new one with `TaskbarCreated` (about 1.5 s), and the shell may report the dock itself as a fullscreen app for a moment. Both are harmless; judge a restart by what follows the new taskbar.
- Opening Start lifts the taskbar above every topmost window. The dock's windows are owned by their taskbar so they rise with it (`Rail::open`). Windows then shares the dock's input with the taskbar's thread (`shell.ps1` checks it), and every Explorer restart gives the dock new windows (`relayout`).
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
- A real update over an installed build.
- Real calls; apps that always hold a mic (OBS, Voicemeeter) would read as a call that never ends.
- A refresher's 2-minute stop and CPU cap under load.
- Whether an open Antigravity App reads a changed `hooks.json` before it restarts.

## Known gaps

- Cloud routines fire no hooks on this PC.
- A prompt held past 590 s times out the hook; the card shows it until Claude moves on.
- The CLI's TaskCreate and TaskUpdate are not followed for activity.
- The calendar is parsed on the UI thread once per fetch.
- Claude Desktop's Chat tab shows no marble: chat fires no hooks and saves nothing readable on this PC. A UI Automation spike on 2026-12-07 could read it: a "Stop response" button while it answers, the screen-reader line "Claude finished the response", thinking steps as buttons, the chat's name in the page title ("<name> - Claude", where Code sessions end in "- Claude Code"). Up to 95 events per second, a full read in 25 to 60 ms. Dropped anyway: the tree froze for the 90 s Claude was minimized (the answer's end arrived only on restore), a chat behind the Code tab or another chat leaves the tree, and the dock would keep Chromium's accessibility on in Claude Desktop for good. A window covered by another app was not tested. Claude's first UI Automation query after it starts sees only the window frame; the page appears from the second.
