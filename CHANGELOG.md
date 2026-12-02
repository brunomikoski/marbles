# Changelog

Every change a user would notice goes here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/). Work in progress sits under Unreleased; a release moves it under its version and date.

## [Unreleased]

### Added

- The tray icon beside the clock is the Marbles mark instead of the generic Windows icon: light on a dark taskbar, dark on a light one, sized for the display scale, and it swaps when you change the Windows theme. Its tooltip reads "Marbles".
- Unified Liquid Glass Settings Popup (`sheet.rs`) replacing the small cascading context menu behind each card's gear and adding a full Marbles Settings view (accessible from the tray icon, right-click menu or "All settings"):
  - Per-integration settings popups stay open as you toggle switches, pick currencies or add/remove multiple cities and coins, with removable selected pills, group filter tabs, live type-to-filter search, smooth mouse-wheel scrolling and inline feedback banners.
  - Built-in integrations expanded with unified settings: Claude Code and Antigravity get "Show limits when idle" (with rate limits persisted across restarts), Antigravity adds "Show current step on bubble", Markets expands to 20 crypto coins & currency conversions and alternates across watched pairs on its bubble, and World Clock alternates across picked timezones on its bubble.
  - Marbles App Settings with `Integrations`, `Browse` and `General` tabs: toggle integrations on/off, jump straight into any integration's settings, auto-detect known apps installed on this PC (`catalog.rs`) with one-click setup, and load extensible custom integration packages from `packages/*.json` without rebuilding the app.
  - Custom pushed islands (`POST /island/<id>`) automatically render in the exact same Settings Popup and can now include optional `summary` and per-field `description`/`help` text.
  - CLI commands `dock settings open [target]`, `dock settings close` and `dock detect`.
- Antigravity integration on its own island: follows Antigravity (`Antigravity.exe`), shows the conversation title and live dynamic step, focus or running tool directly on the pill and card, opens that conversation when clicked, and handles questions needing you and finished runs from Antigravity lifecycle hooks (`POST /antigravity/event`), along with the `star` glyph available to pushed islands too.
- Claude Code sessions in a terminal get answer buttons on the island too: Allow once, Always allow and Deny on a permission, and one button per option when Claude asks a question. The terminal still shows its own dialog, so you can answer in either place.
- Your own pushed island can have settings: declare toggles, picks and links in its `fields`, and they show behind its gear like the built-in widgets' settings. The dock keeps what the user picks across your posts and its own restarts, and your program reads the values with `dock settings island/<id>`. See "Settings for your island" in `GUIDELINES.md`.
- Every card has a small gear at its top right. It opens the island's settings in a glass panel beside the card, and the card stays open under it. The right-click menu keeps what belongs to the whole dock (merge, show, pause, refraction, quit) and its "Settings" item opens the same panel. `dock gear <island>` and `dock gear open <island>` do the same from the command line.
- The Claude card always shows your usage under the session list: a "5-hour" and a "Weekly" bar with the percent and when it resets. A bar turns red from 80%.
- When several Claude prompts wait, they queue in the order they arrived. The first shows its buttons with "1 of 3"; answer it and the card stays open on the next one, then closes after the last.
- A card opens by itself when something needs you, such as Claude waiting on a permission or a question. As in the motion mock it holds for 7 s, or for as long as the pointer is on it, then sinks back and the island pulses again. The island stays amber until you answer, and a hover brings the question back. Pause alerts still stops it.
- Islands follow their app: the Claude island shows while Claude is running or a session is live, and leaves when you close Claude. "Keep on the dock when closed" in its gear panel keeps it there. Your own pushed island can name its program with `"app": "blender.exe"`.
- `dock card open <island>` opens a given island's card.
- Show as many islands as you like: tick them under Show in the right-click menu and each gets its own glass capsule beside the others in the taskbar gap. Hover one to open its card. A Claude session that needs you tints only its own capsule, and your own pushed activities join the row by themselves.
- Turn glass refraction off from the right-click menu ("Glass refraction") or with `dock refraction off`, for the lighter glass from before: the dock stops reading the screen, its CPU use drops to zero and it shows in screenshots again. It is on by default, and the dock remembers the choice.
- World clock widget: pick cities by region under the card's gear; the island shows two of them, the card shows every city as a tile with its time and how far ahead or behind it is. Starts with the Windows 12- or 24-hour setting; "24-hour time" under the gear switches it.
- Calendar widget: paste your calendar's secret iCal link (Google, Outlook, iCloud) under the card's gear. The island shows the next event and "in 12m", the card the coming week. Repeating events, cancelled dates and moved events are handled, and a link that is not a calendar says so.
- Markets widget: watch Bitcoin, Ether, Solana and currency pairs such as euro in reais, with ▲ or ▼ for the day, each as a tile on the card. Crypto can show in dollars, euros or reais. Prices refresh once a minute while the island shows, and never while it is hidden.
- Merge islands: "Merge with" in the right-click menu melts any two islands, Claude Code included, into one capsule, split by a thin line; "Split apart" undoes it. The merged card stacks each member's part under one header: the clock's tiles, then the markets' tiles, then the next events. Your own pushed islands can merge too, and a widget can show two values with `["divider"]`.
- Each island's settings (check marks, choices grouped in submenus, paste a link) are remembered across restarts. `dock settings`, `dock menu` and `dock pick` work with them from the command line.
- A Claude Code session that ends its turn with a question shows "waiting for you" in amber and stays on the dock until you reply. The card shows the question. Both Claude Desktop's closing question and a last line ending in "?" count.
- Put your own island on the dock: post an activity, an own island or a widget to `island/<id>` (`dock send island/<id> @file.json`). The dock checks every rule in `GUIDELINES.md` and refuses with a plain reason, merges updates faster than once a second, and shows the island while it is the most urgent one. See "Build an island" in `GUIDELINES.md`.
- `dock` command-line tool for agents, scripts and tests: `state`, `send`, `card open|close`, `press`, `shot` and `quit`. `SMART_DOCK_PORT` runs a test dock beside the real one.
- Unit tests, end-to-end tests that drive a real dock through `dock`, and CI on every push and pull request to `main` and `develop`.
- Card rows read environment, conversation name and status, with a second line for the current plan step or the running tool.
- Answer Claude Code permissions and questions from buttons on the card (Claude Desktop sessions).
- A card that lists every Claude Code session across projects. It opens on hover; a click on a row jumps to that session.
- A native island in the taskbar gap: glass capsule, spring motion, quiet mode, hidden for fullscreen apps, every taskbar edge.
- HTML motion mock and the product, design and platform docs.

### Changed

- Replaced Windows.Graphics.Capture with on-demand DXGI Desktop Duplication (`IDXGIOutputDuplication`) and precompiled single-pass HLSL refraction + SDF-normal bevel shaders: resting taskbar capsules stay on lightweight Tier 1 Optical Marble (0% idle CPU, 0 MB capture VRAM, visible in screenshots), while rising cards activate live cropped desktop refraction with zero VRAM leak on close or fullscreen return and no UI-thread GPU readback stalls.
- Upgraded the Optical Marble glass material across Tier 1 and Tier 2: added an outer definition hairline paired with a directional top-left Fresnel bevel, full-height internal dome shading, luminous enamel state glass underneath the dome highlights, tighter liquid-meniscus neck proportions, cursor-tracking hover light-catch, recessed glass wells for tiles and command boxes, dual-tone icon fills, and automatic Windows Light Mode ("Alabaster Frost") detection via `SystemUsesLightTheme`.
- A Claude question now rises out of the island as its own card, as in the motion mock: the session name, an amber "Waiting 0:12" chip that counts up, the question or command, and its buttons. The session list no longer comes with it. While Claude holds a permission or question, hovering the island shows that card again; an older closing question goes back into the session list once its card has closed.
- Answering the last question on the card now shows what happened before the card sinks, as in the motion mock: a drawn green check with "Allowed" and what Claude is doing now, a cross with "Denied" and "Claude will try another way", or your pick and where it went. The card shrinks to fit, holds for 1.5 s, then sinks into the island.
- Moving the pointer from one island to the next no longer drags the open card along: it sinks into the island you left and a fresh card rises from the one you are on.
- Refined the glass across islands, cards and menus with a softer layered highlight and a more defined light-catching rim.
- The right-click menu is drawn in the island's glass instead of the plain Windows menu. It rises from the pointer, submenus bud out beside their item, the highlight glides under the pointer, and arrows, Enter and Esc work. A setting the dock refuses ("Copy the link first, then pick Paste again.") shows in a small glass note beside the item instead of a Windows message box. `dock menu open|close` and `dock menu key <key>` drive it from the command line.
- A Claude permission on the card looks like the motion mock: "Claude wants to run" with the command in a code box, then Deny, Always allow and Allow once on the right. The buttons press in under the pointer.
- The glass bends what sits behind it near the edge, with a faint colour fringe, and shapes behind it stay readable through a lighter frost, as in the motion mock. To do this the dock reads the screen behind it, so the dock no longer appears in screenshots, recordings or screen shares (`dock shot` still shows it).
- The island and its card read as glass: they keep the colour of what sits behind them, a brighter band of glass runs along the edge, and a thin rim catches light from the top left. Card text is also easier to read over bright windows.
- The dock follows taskbar changes and stays above the taskbar through Windows events instead of polling. Idle CPU dropped from about 160 ms to 2 to 4 ms every 30 s, and while a fullscreen app runs the dock runs no timers at all.
- The card rises out of the island as one glass shape joined by a neck, and sinks back into it when it closes, with the motion mock's springs. It springs to its new size when rows come and go, and the island's colour crossfades between states.
- The island and its card cast a soft shadow, and their text blurs in and out as it changes, as in the motion mock.

### Fixed

- An open card no longer stays up after you move on to another app. Switching apps closes it unless the pointer is on it, and a lost mouse-leave message from Windows can no longer keep it open until the next hover.
- Neighbouring islands stay optically separate in both glass tiers (per-island smooth union instead of blending across islands) and Tier 2 refraction now supports up to 16 shapes instead of dropping shapes past 4.
- Empty taskbar space beside or between capsules passes clicks straight through to the Windows taskbar instead of being eaten by the invisible hit-test window.
- Taking a screenshot with Win+Shift+S or the Snipping Tool no longer hides the dock and closes its open card. Windows reports the screenshot overlay as a fullscreen app, so the dock vanished for as long as the overlay was up. Real fullscreen apps, such as games, video and a browser in F11, still hide it.
- A Claude Desktop session's closing question now shows the same buttons as the app, such as "Commit changes" and "Not yet", about a second after the app draws them. A click opens the session, puts what the app would send in its message box and sends it, so you can answer Claude from the island alone. A draft you left in that box is never touched: the answer then waits on the clipboard.
- Hovering a card row that holds a question now lights the whole row, question and buttons included, not just its title line. The row stays lit while you point at one of its buttons, and clicking the question text opens the session like the rest of the row.
- A Claude Desktop session that ended its turn with suggested next steps turned amber but showed no buttons. Each suggestion is now a button: a click copies it and opens the session, ready to paste, since Claude Desktop cannot take a reply from outside.
- Claude Code sessions stay on the dock when the dock restarts. Before, a session that had finished or was waiting for you dropped off until its next event. Sessions whose Claude process has ended don't come back, and a prompt's command or file content is never written to disk.
- A new Claude Desktop session shows its conversation name within seconds. Before, it showed its folder name until its first turn ended. A session's folder name also no longer changes when it moves to a subfolder.

### Security

- Web pages can no longer reach the dock. A site open in your browser could post to the dock's local inbox and, through DNS rebinding, read it and answer a waiting Claude Code prompt. The inbox now refuses any request whose host or origin is not this PC.
