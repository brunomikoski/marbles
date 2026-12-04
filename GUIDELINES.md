# Island Guidelines

Version 0, started 2026-12-01. These are the rules every island follows. An integration (Claude Code, Unity, a calendar, a sales dashboard) never draws its own pixels. It hands the dock a **status** built from the parts below, and the dock decides colour, type, motion and placement. That is how islands from different authors still look like one product.

The rules grow as we build. A new integration either fits them, or the rule changes here first and then the code follows. To ask for a new island ("show my render progress"), find its kind, its presentation and its parts below; the rest is decided. To put it on the dock, follow "Build an island" at the end.

## Words

- **Integration:** a module that knows one source (Claude Code, Unity, a price feed). It reports statuses and never touches a window.
- **Island:** one glass capsule in the taskbar gap.
- **Widget:** a calm island that never needs the user (a world clock, a price). Widgets stand alone or merge into one island.
- **Status:** what an integration wants shown right now: one tone and up to four parts, or four between each divider.
- **Presentation:** how much of an island shows: Minimal, Compact or Expanded.

## Kinds of island

1. **Main island.** One per taskbar. It holds widgets: values that are always true and need no action (the time in Lisbon, the next meeting, Claude 5-hour usage, the BTC price, the euro in reais). Widgets are always calm: no tint, no pulse, no rise. The one exception is a heads-up (see "Expanded card"): a widget may raise a small calm card for something about to start, still with no tint and no pulse. The built-in calendar is the other exception: a meeting 5 minutes out turns it yellow, and an online meeting that starts asks to be joined (see "Tones"). Pushed widgets stay calm. When more widgets are switched on than fit, the Main island rotates through them. A widget can also stand alone as its own island. Every island the user shows sits beside the others in the taskbar gap, each in its own capsule. The user merges any island into another with "Merge with" in the right-click menu and parts them with "Split apart"; a merged island shows each member's values side by side, split by a thin divider, and takes the tone of its most urgent member.
2. **Own island.** For an integration whose source can need the user (Claude Code waits on a permission). It may tint, pulse and rise into a card. An integration gets an own island only if it has a "needs you" moment; otherwise it is a widget.
3. **Activity island.** For a task with a start and an end (Unity compiling, a DaVinci Resolve render, a local video generation). It appears when the task starts, shows progress, shows the result, and leaves.

## Presentations

- **Minimal:** a circle as tall as the capsule, showing the status's first part only (a glyph or a meter). Used on left and right taskbars, in gaps too small for Compact, and for islands waiting their turn.
- **Compact:** the capsule in the taskbar, with the full list of parts.
- **Expanded:** the card that rises above the island on hover, on a click when the island shows no item, or by itself for an Attention status or a heads-up outside quiet mode. See "Expanded card" below.

## Parts of a Compact status

A status is one ordered list of at most four parts. A divider splits it into segments, up to six, and each segment may hold four parts of its own: two cities, or a price and a rate.

| Part | What it is | Limit |
|---|---|---|
| Glyph | One icon from the dock's icon set (spark, star, check, clock, calendar, chart, music, mic), or the island's own icon: a flat, single-colour shape such as an app's logo. Drawn in the integration's accent colour on calm glass, in the tone's ink otherwise. The dock fits an island's own icon to the same box as its own set. | At most one, and only first. |
| Usage | A ring for how much of a limit is spent, 0 to 100%. Turns red from 80% on calm glass. | One meter at most (Usage or Progress). |
| Progress | A ring for how far a task has got, 0 to 100%. Never red: progress is not a warning. | One meter at most. |
| Title | The main text, semibold. | 18 characters. |
| Detail | The secondary text. | 18 characters. |
| Beacon | The pulsing dot. | Attention tone only. |
| Divider | A thin upright line between two segments. | At most five, with parts on both sides. |

- The first part must be a glyph or a meter (Usage or Progress), because Minimal shows only that part.
- At most two text parts per segment (a Title and a Detail, in either order), and one meter per segment.
- The dock cuts text over the limit with "…". Integrations send the full text.
- Numbers use tabular figures, so a changing value does not shift the capsule.
- When only the numbers in a status change, the dock counts each one to its new value in about half a second and the rest of the capsule holds still. Keep a value's shape (the same digits, separators and decimals) from one post to the next and it counts; a number that gains a digit, a time like `9:05` or any changed word crossfades the capsule instead. A meter (Usage or Progress) fills to its new value the same way. Sending the same status again redraws nothing. On an open card, every tile's value and note and every usage meter count the same way, and a meter's bar grows or shrinks with its number; a card that opens shows its values as they are, without counting.

## Several things at once

One integration can watch many things together: Claude sessions in four projects, two renders, a routine running at night. It reports them as **items**. An item is one status plus an action: where a click on it goes.

- Compact shows the most urgent item. Items of the same rank take turns, a crossfade every 5 s, paused while the pointer is over the island.
- While any item needs the user, only Attention items show. A calm item never takes a turn in front of one that is waiting.
- With more than one live item, the dock adds a count after the parts ("+2"). The count is drawn by the dock and does not use one of the four parts.
- Minimal shows only the most urgent item's first part, and never rotates.

## Expanded card

- Opens when the pointer rests on the island for 300 ms. A click on the island opens the item it shows; with no item showing, the click opens the card. Closes 400 ms after the pointer leaves both the island and the card, or the gear panel over it.
- Opens by itself when an item turns Attention, never in quiet: for 7 s when the item carries a prompt, 6 s otherwise, and for as long as the pointer is on it. A prompt card that sinks unanswered pulses the island again; the island stays amber, and while the source holds the prompt (a permission, a question) a hover brings the same card back.
- One card at a time. When the pointer moves on to another island while a card is open, the open card sinks back into its own island at once, and the new island's card rises from the new island. A card never slides sideways from one island to the next.
- Rises above the island (below it on a top taskbar) in the same glass. The card's glass stays neutral; tone colours only each row's dot.
- **Header:** the integration's glyph and title, on the right at most one meter and one text (Claude: "2 sessions"), and the gear at the top right corner.
- **Sections:** under the header a card holds one or more sections, split by a hairline. An integration picks the kind of section for what it shows; it never lays out a card itself.

| Section | What it shows | Example |
|---|---|---|
| Rows | Items: things that can change state, need the user or be opened. Described below. | Claude sessions |
| Agenda | One line per thing at a time of day, in three columns: the time in quiet ink, the name, and on the right where it is or how soon it starts. Described below. | Calendar: "14:00", "Standup", "in 12m" |
| Tiles | Up to three values side by side, each a small label, a large value and a small note. For values the user glances at more than acts on; a click on a tile runs its action, like a row. | World clock: "Lisbon", "14:02", "+0h". Markets: "BTC", "$96,120", "▲ 1.2%" |
| Meters | One line per limit: label, a thin bar, the value in bold and a quiet note. The bar turns red from 80%. For limits worth seeing every time the card opens. | Claude: "5-hour", 62%, "resets 14:15", then "Weekly" |
| Player | One thing playing: its art, title and artist, a progress bar with the time played and the length, back, play or pause and forward, and a volume slider. Described below. | Now playing: "Teardrop", "Massive Attack", 1:35 of 5:30, 62% |

- Sections keep a fixed order: rows first (what may need the user), then tiles, then meters at the foot. An agenda stands where rows would. A section with nothing in it is left out, so a card never shows an empty box.
- **Agenda:** one line per slot in time order, at most six; a seventh line says "+3 more". The right column is quiet ink, and turns to full ink in bold when the slot is hot: 5 minutes or less to its start. That is the only emphasis; an agenda never tints. A click on a line runs its action and closes the card, like a row.
- **Days:** a card whose content has pages (the calendar's days) gets one line under the header: an arrow at each end and the page's name between them ("Today", "Wed 2 Dec"). A click on an arrow, or one notch of the mouse wheel over the card, turns the page; the new page slides in from the side it comes from and fades in, and the arrows stay still. An arrow at the end of the range dims. A click on the name goes back to the first page, and so does closing the card. The integration names the page and says whether there is an earlier and a later one; the dock draws the line and turns the page. A merged island's card has no page line and shows the first page.
- **Heads-up:** a widget may say that something is about to start (a meeting in 2 minutes). The card then rises by itself, never in quiet, as a small card: the island's glyph and the name, a neutral chip ("in 2 min") and one quiet line ("Google Meet · 4 people"). It holds for 7 s, or for as long as the pointer is on it, then sinks. It is information only: no tint, no pulse, no buttons; the heads-up never changes the island's tone. A click runs the heads-up's action (join the meeting). Each heads-up rises once.
- **Player:** art on the left (a rounded square, or a note on a well when the source sends none), the title in bold and the artist in quiet ink beside it. Under them a thin progress bar, with the time played at its left and the length at its right; it runs on by itself while playing. Then three round buttons, the middle one solid white: back, play or pause, forward. A control the source does not offer stays dimmed and does nothing. At the foot the speaker, a volume slider with a knob and the level ("62%", or "Muted"). A click on the bar jumps there, a drag on the slider moves the volume live, the mouse wheel over the card nudges it 2% a notch, and a click on the speaker mutes. Buttons and sliders keep the card open; only rows close it. With nothing playing the player still shows, says "Nothing playing" and keeps the volume.
- A widget with nothing set up yet shows one row that says how to set it up ("Pick cities under the gear at the top right") instead of empty tiles.
- **Rows:** one per item, most urgent first, at most six; a seventh row says "+3 more". Line one is a state dot, the environment in quiet ink (CLI, Desktop, Routine), the item's name in bold and its status ("working 3m"). The name may run to 32 characters on the card; on the island, titles and details keep the 18-character limit. Line two, also quiet, may say what the item is doing now, up to 56 characters: the source's own step ("6/7 · Rebuild and test") before its current action ("Editing card.rs"). Done, failed and waiting rows have no line two; a waiting row shows its prompt instead. The integration supplies the name and the activity; the dock clips them.
- **Click:** runs the row's action and closes the card. The integration names the action (open this session, focus this terminal, open this project); the dock performs it, so integrations still never touch a window.
- **Prompts:** an Attention row may carry its prompt: the question or the request as wrapped text under the row, then one capsule button per answer. The integration names the answers; the dock draws them. The first is the primary (white, dark bold ink), the rest are glass. Labels stop at 24 characters. A permission offers Allow, Always allow (only when the source offers a rule to save) and Deny. A question offers its options only when it is a single, single-choice question; otherwise the row only opens the source. The source's own dialog stays usable: whichever answers first wins.
- **Decision queue:** when several rows need a decision, they wait in the order they arrived, across every island merged into the card. Only the first shows its prompt and buttons, with "1 of 3" on its right; the rest wait as plain Attention rows below it. A click answers the first and the card stays open on the next one. The card closes after the last answer.
- **Answers the source cannot take:** some sources offer choices but no way to answer from outside (Claude Desktop's closing question). The card still shows them as buttons, with a quiet line under them saying what happens: a click copies the answer to the clipboard and opens the source, so the user pastes it. For Claude Desktop the dock also puts it in the session's message box once the app is in front and sends it; when that box already holds a draft, it leaves the answer on the clipboard instead. Such a prompt is not held. A click clears the amber, since the answer is on its way.
- A finished item stays as a "done" row until the user has seen it: it leaves when a card that showed it closes, when it is opened, or after 30 minutes unseen. The island then goes back to idle. A failed item stays until it is opened.
- A merged island's card stacks each member's sections under one header that names them all ("World clock · Markets"). Tiles stay tiles and meters stay meters; each member keeps at most three rows or agenda lines, so one busy member cannot push the others off the card. A decision from any member shows its buttons in place.

## Settings: the gear, the settings popup and the right-click menu

Every card has a small gear at its top right corner. A click opens the island's unified **Settings Popup** in Liquid Glass over the card; the card stays open under it. Changes apply live while the popup stays open, so the user can flip toggles, search and add several cities or coins, or switch between members of a merged island without reopening it. The popup is built by the dock from what the integration declares, so every built-in and custom island's settings look and feel the same:

1. The island's own fields (switches, segmented controls, searchable multi-select pickers with removable pills and group tabs, link paste/status), then its own commands. A merged island shows a segmented member switcher in the header.
2. "Keep on the dock when closed", for an island that belongs to an app (see "Islands follow their app"), or "Keep on the dock between updates", for an island with `show_for`.
3. An "All settings" pill in the header to jump straight to **Marbles Settings** (`Integrations`, `Browse`, `General`), where users turn integrations on or off, scan the PC to auto-setup detected apps, manage `packages/*.json` manifests, and configure app-wide preferences.

The gear shows only when the island has something to set. Left-clicking the tray icon opens Marbles Settings directly. The right-click menu keeps quick dock actions:

1. "Settings" (opens the island's settings popup) and "Marbles Settings" (opens app settings).
2. "Merge with" any other island, and "Split apart" when it is merged.
3. "Show" to add islands to the dock or take them off (the last one stays), "Pause alerts", "Open log" and "Quit". An island whose app is closed reads "Claude Code (shows when open)" under Show; ticking it keeps it on the dock.

The user arranges the islands by hand, the dock sizes them, and an integration never picks its own place or width:

1. Islands live in groups. Each group hugs one end of a free stretch of a taskbar, on any monitor, and its islands sit side by side 12 px apart in the order the user gave them. Dropped in a stretch, an island joins the group it is near, or else the group at the nearer end of that stretch, and its card opens on that taskbar.
2. An island never covers the taskbar's own buttons: Start, pinned and open apps, the tray. When they grow, the group closes up; when its stretch has no room for every island's text they all go round together, and when even round ones overflow the innermost moves to the nearest other stretch. A new island that would make the stretch by the tray go round lands instead on the outer side of the group at the tray end of the nearest stretch where every island keeps its usual size, so the others stay put, and it stays there as if dropped.
3. Nobody sets a width. An island fits its text. One that is busy or alerting may keep a little more of its text (22 characters instead of 18), but only while every island in its stretch still fits; otherwise it shows the usual 18.
4. While an island is dragged it follows the pointer. Over a free stretch the others open a slot for it where the pointer is, and it springs into that slot when let go. Pointing at the middle of another island offers a merge and nothing moves. Over the taskbar's own buttons it floats just above the taskbar, the others keep its old place, and let go there it springs back to where it was.
5. Dropping an island on the middle of another merges them. Pressing and holding a merged island for 450 ms pulls out the member under the pointer, which then follows the pointer.
6. An island nobody placed joins the group before the tray of the main taskbar, nearest the tray. "Reset position" in the right-click menu sends a placed island back there.

From the command line, `marbles-cli move <island> <x> [bar]` drops an island `x` px from the start of a taskbar into the group there (negative: from its end, `auto`: back to the row), and `marbles-cli pointer down|move <x> <y>`, `marbles-cli pointer up` and `marbles-cli pointer hold` replay a drag. `x` counts pixels at 100% display scale: divide a screen position by the taskbar's `scale`. `marbles-cli state` lists every taskbar under `bars` with its `scale` and its free stretches in screen pixels, each island's `bar`, `rect`, `placed` and `round` (true while it is drawn smaller than its usual size for lack of room; a marble that is only a glyph is a circle by nature and stays false), and while a drag is on, `held` and `floating`.

An integration never draws a menu or a settings window. It declares **fields**, and the dock draws them, keeps their values and hands them back on the next start:

| Field | In the settings popup | Example |
|---|---|---|
| Toggle | A row with label, optional description and a pill switch. | "Show limits when idle", "24-hour clock" |
| Pick (single) | A segmented pill bar (up to 4 choices) or a 2-column choice grid. | "Show crypto in": US dollars, Euros, Reais |
| Pick (many) | Active removable pills, live type-to-filter search, region/category tabs and a 2-column selectable grid. | Cities by region, coins and currency pairs |
| Link | Connection status by host, a "Paste link" button and "Remove" when set. Only `https://`, `http://` and `webcal://` links. | A render farm's address |
| Links | One line per link with its name and status and an × to remove it, then a "Paste link" button that adds one more. Up to 8 links, each kept once. | The calendar's secret iCal links: "Work · calendar.google.com" |

A setting the dock refuses (a city it does not know, a link that is not a web link) shows in plain words in an inline banner at the bottom of the popup, and nothing else changes. An integration may also name **commands**: one-shot action rows such as "How to get your calendar link".

A pushed island declares the same fields (with optional `description` and `help` text, and an optional island `summary`) in its body and reads their values back from the dock when it needs them; see "Settings for your island" under "Build an island". The dock never calls the program that pushed the island and never polls it.

From the command line, `marbles-cli settings <island>` prints an island's fields, choices and values; `marbles-cli settings clocks '{"cities":["lisbon","tokyo"]}'` changes them. `marbles-cli settings open [target]` opens the settings popup (`integrations`, `browse`, `general` or an island id), `marbles-cli settings close` closes it, and `marbles-cli detect` scans this PC for known apps. `marbles-cli gear <island>` prints an island's settings entries as JSON and `marbles-cli gear open <island>` opens its card and settings popup. `marbles-cli menu` prints the right-click menu of the island on screen, and `marbles-cli pick <id>` runs an entry by id (`set:clocks:cities:tokyo`, `pin:claude`, `merge:clocks:markets`, `split:clocks`, `show:calendar`, `paste:calendar:links` to add the link on the clipboard, `drop:calendar:links:0` to remove the first one). `marbles-cli card next`, `marbles-cli card prev` and `marbles-cli card today` turn the open card's page. `marbles-cli state` shows the open popup under `settings`, the right-click menu under `menu`, the open card's page under `card.page` and a heads-up under `card.notice`; an agenda section lists its lines under `agenda`.

## Islands follow their app

An island that belongs to an app shows only while that app runs. Claude Code belongs to Claude (`claude.exe`); a pushed island names its program with `app`. Widgets belong to no app and always show.

- It also stays while it has something live: a session still working, a prompt waiting. It never leaves while it needs the user.
- "Keep on the dock when closed" in its gear panel, or ticking it under Show, keeps it on the dock with its app closed. Unticking it lets it follow its app again.
- It keeps its place in the row while hidden, so it comes back where the user put it.
- The dock learns that an app started from Windows' foreground event and that it ended from a wait on the process. It never polls the process list.

## Tones

A tone is the only way an integration asks for colour. Each has one meaning, and no integration may use a tone for anything else.

| Tone | Glass | Meaning | Held |
|---|---|---|---|
| Calm | Neutral | Everything else. All widgets, except the calendar when a meeting is close. | Always. |
| Attention | Yellow | The user must act before work can go on (a permission prompt, a question), or a meeting is about to start. Never for "new data". | Until answered. A meeting: from 5 minutes before its start; an online one asks to be joined at the start and stays until joined or dismissed; any other settles 5 minutes in. |
| Success | Green | A task the user started has finished. | 8 s, then Calm with the result still shown. |
| Alert | Red | Work is blocked or failed and cannot go on without a change (usage limit reached, compile errors, render failed). | Until it clears. |

A price going up is not green and a price going down is not red. Market moves, KPIs and other changing data stay Calm; a direction can show as a ▲ or ▼ in the text.

## Priority

- Inside one integration, the integration ranks its own statuses. Claude Code ranks: waiting on you, then blocked, then just finished, then idle.
- Across islands, the dock ranks: Attention, then Alert, then Success, then an activity in progress, then Calm. When islands do not all fit, the lowest rank folds to Minimal first, then waits.

## Motion

- Every change of size or position is a spring. Every content swap is a crossfade.
- A new tone or a new presentation adds a small scale pop on the incoming content. A value change in the same tone (62% to 63%) only crossfades.
- An idle island never moves. The Main island's rotation is a crossfade every 5 s, paused while the pointer is over it.
- The Beacon pulses four times, then rests at full strength.

## Quiet

- Do Not Disturb, Focus, presentation mode and quiet hours: colour still shows; nothing pulses; nothing rises by itself.
- Fullscreen apps and games: islands hide.
- While an app is fullscreen on any screen, or the PC is locked, the dock rests: no fetches, refresh scripts, update checks or rotation, and Windows runs it in efficiency mode at below-normal priority. When that ends it catches up once.
- The right-click menu's "Pause alerts" counts as quiet.

## Data

- An integration keeps only what it shows. The dock never stores prompt text, file contents or tool output on disk.
- Network-polled widgets (prices, rates, dashboards) refresh at most once a minute unless the user asks for more. The dock makes the request for them: one request per address however many widgets want it, none while the island is hidden, and a source that fails waits twice as long each time, up to 30 minutes.
- Settings stay on this PC, in `marbles.settings.json` beside the dock. A secret link (a private calendar) is kept as typed there; the log names only its host.
- A status that changes more than once a second is merged; the island shows the latest.

## Accounts and profiles (planned, not built)

One account keeps the user's connections and island setups. Each PC picks a profile ("Home laptop", "Work laptop"); profiles share the connections but can differ in which islands and widgets show. Signing in on a new PC brings everything back without setting it up again.

## Ideas on the table

| Idea | Kind | Compact | Tones |
|---|---|---|---|
| Claude Code | Own | One item per session, from the CLI, the desktop app and its scheduled tasks (cloud routines planned). Needs you: project. Working: project, "working 3m". Done: project, "done in 4m 12s". Limit reached: reset time. Nothing live: Claude mark, "5h", percent, ring. Click opens the session in Claude Desktop, or brings a CLI session's terminal forward. | All four |
| Antigravity (built) | Own | One item per conversation, from Antigravity App, IDE and CLI hooks. Working: conversation title (or project) and current dynamic step, focus or running tool (falling back to "working 3m"), with the full step on the card. Needs you: when asking a question or waiting on plan feedback. Done: green for 8 s, then calm "done in 4m 12s". Failed or limit reached: red. Click brings Antigravity forward and switches to that conversation. | All four |
| Codex (built) | Own | One item per chat, from Codex's own session files, App and CLI. Working: the chat's name and "working 3m", with the running command or file on the card. Waiting for you: a turn that ends on a question. Done: green for 8 s, then calm "done in 4m 12s". Limit reached: red, until the reset. Click opens a desktop chat or brings Codex forward. Same core and scenarios as Claude Code; its gaps are listed in `spike/src/integrations/parity.rs`. | All four |
| Unity recompiling | Activity | Unity glyph, "Compiling", project | Calm while compiling, Success when done, Alert on errors |
| DaVinci Resolve render, local video generation | Activity | Glyph, job name, ring with percent | Calm, Success, Alert |
| World clock (built) | Widget | Clock glyph, then city and time for the first two cities, split by a divider. The card lists every city with its offset. | Calm |
| Calendar (built) | Widget | Calendar glyph, next event, "in 12m", from up to 8 secret iCal links (Google, Outlook, iCloud). From 5 minutes before, the time turns bold. The card is one day's agenda with arrows to the days before and after. A heads-up card rises 2 minutes before a meeting (off, 2, 5 or 10 minutes under the gear); a click on it, or on an event, opens its Meet, Zoom, Teams or Webex link. | Calm |
| Markets (built): BTC price, euro in reais | Widget | Symbol, value, ▲ or ▼, two at a time | Calm |
| Now playing (built) | Widget | Music glyph, the title and the artist, or "Paused" for 30 seconds after a pause; the glyph alone, round, when nothing plays. Follows anything that talks to Windows' media controls (Spotify, a browser tab, Media Player, VLC and the rest), prefers whatever is playing, and with nothing playing keeps the one paused last in the card so it can be resumed. The card is a player with the system volume. While an app holds a microphone open, the marble shows a mic and "On a call" with the app ("On a call · Chrome"), or the online meeting running in the calendar ("Standup · On a call"). The card then shows the call instead of the player: a mic in place of the art, the meeting or "On a call", no play or skip buttons, and the speaker volume. The paused song comes back when the call ends. | Calm |
| Business dashboard cycling through numbers all day | Widget with pages | Metric name, value | Calm |

## Build an island

For an AI client (Claude Code, Codex) or a script asked to "show my render progress". You never draw and never touch a window. You post JSON to the dock's inbox; the dock checks it against the rules above, then draws, clips, ranks and animates it. Nothing to install, no change to the dock.

### Route

- `POST http://127.0.0.1:47821/island/<id>` with a JSON body. `<id>` is yours: up to 32 characters of `a-z`, `0-9` and `-`. Each post replaces the island's whole state.
- Everywhere else (Show, Merge with, settings, `marbles-cli pick`) the island is named `island/<id>`.
- `POST /island/<id>/clear` removes the island.
- The reply is `ok` with status 200, or `{"error": "..."}` with the reason and status 400. The `marbles-cli` command prints the reason and exits 1 on a refusal.
- Post from a program (the `marbles-cli` command, curl, a script), not from a web page. The inbox answers 403 to any request whose `Host` or `Origin` is not this PC.

`marbles-cli.exe` sits beside `Marbles.exe`: in `%LOCALAPPDATA%\Marbles\current\` for an installed Marbles.

```powershell
marbles-cli send island/render '{"kind":"activity","title":"Blender","parts":[["glyph","spark"],["progress",0.4],["title","Shot 12"],["detail","40%"]]}'
marbles-cli send island/render '@render.json'
marbles-cli state
```

`marbles-cli state` shows what the dock is drawing: `source` is the island on screen, `items` are its rows, and `islands` lists every island on the taskbar.

A pushed activity or own island joins the taskbar by itself. A pushed widget waits until the user ticks it under "Show". When the user asked you for the widget, tick it for them: `marbles-cli pick show:island/<id>`. The pick toggles, as a click on the menu does, so run it only while `marbles-cli state` does not list the island under `islands`; a second run hides it again. It prints the dock's state, like `marbles-cli state`. The tick stays after the dock restarts.

A new island joins the group before the tray when that stretch has room for every island's text. Otherwise it lands in the nearest stretch that has room, beside the group there without moving it, and stays (`placed` turns true). Only when no stretch has room do they all go round, the user's own islands too, and a text that grows later can still crowd a stretch. Check `marbles-cli state` after your island arrives: if any island shows `"round": true`, tell the user, and offer to shorten your island's text or to move it with `marbles-cli move island/<id> <x>` (`bars` lists the free stretches). Never move the user's own islands.

### Body

| Field | What it is |
|---|---|
| `kind` | `activity` (a task with a start and an end), `own` (can need the user) or `widget` (a calm value). |
| `title` | The island's name, shown in the card header and the tray menu. |
| `summary` | Optional. One line under the island's name in Marbles Settings, up to 120 characters. |
| `app` | Optional. The program the island belongs to, as its file name: `"blender.exe"`. The island then shows only while that program runs, unless it has a live item or the user keeps it (see "Islands follow their app"). Up to 64 characters of letters, digits, `.`, `_` and `-`, ending in `.exe`. |
| `accent` | Optional glyph colour on calm glass, `"#rrggbb"`. |
| `icon` | Optional. The island's own flat icon, such as your app's logo: the `d` text of an SVG path, up to 8,192 characters. Show it with `["glyph", "icon"]`. See "Your own icon" below. |
| `tone`, `parts` | The island's status. `tone` is `calm` (the default), `attention`, `success` or `alert`. |
| `items` | Several things at once, for an `own` or `activity` island. Each item has `key` (letters, digits, `-`, `_`, `.`, unique), `name` (the card row), `tone`, `parts`, and optionally `activity` (the row's second line) and `open` (an `https://` link) or `focus` (a process id to bring forward). |
| `agenda` | Optional. Lines at a time of day, shown on the card as an agenda under any rows. Each line has `key` (unique), `when` (the time column, up to 18 characters: `"14:00"`, `"all day"`), `name`, and optionally `note` (the right column: `"Room 4"`, `"in 12m"`), `hot` (`true` turns the note bold, for something about to start) and `open` (an `https://` link). |
| `tiles` | Optional, for any kind. Values shown on the card as tiles, three to a line, after any rows or agenda. Each tile has `key` (unique), `label` (the small line on top: `"shop.example.com"`), `value` (the large one: `"1,284"`), and optionally `note` (the small line under it: `"today ▲ 12.5%"`), `tone` and `open` (an `https://` link a click opens). On an `own` island, `tone` marks the tile that needs the user: `attention` (the user must act) or `alert` (something is down or failed) puts that tone's dot in the tile's corner and tints the tile, so the card shows which one it is. Leave it out, or send `calm`, for the rest. |
| `notice` | Optional. One heads-up: the card rises by itself once to say something is about to start. It has `key`, `name`, `chip` (up to 18 characters: `"in 2 min"`), `text` (one quiet line) and optionally `open` (an `https://` link). It takes no tone. |
| `fields` | Optional. Settings the user changes under the island's gear. See "Settings for your island" below. |
| `fresh_for` | Optional. How many minutes the value stays true, from 0.1 to 10080 (a week): `90` for a job that runs every hour and may run a little late. Once that long has passed since the last post or file write the dock took, the island shows as old: its marble dims to half strength and its card adds "Not updated since 14:00". It stays calm, with no colour and no pulse. The next post or write the dock takes brings it back. Leave it out for a value that never goes old. |
| `show_for` | Optional. How many minutes the island stays on the dock after each post or file write the dock takes, from 0.1 to 10080 (a week): `10` puts an hourly visitors count on the taskbar for ten minutes after each check. When the time is up the island slides off the taskbar and rests, keeping its place; the next post or write slides it back in. Send `"seen"` instead of a number to keep it there until the user has seen it: once its card has risen and closed, it rests until the next post or write, also after the dock restarts. Such an island needs something on its card: `items`, `tiles` or `agenda`. It stays while it has a live item or needs the user, and the user can keep it with "Keep on the dock between updates". Leave it out for an island that stays. |

A part is a list: `["glyph", "spark"]` (or `"star"`, `"check"`, `"clock"`, `"calendar"`, `"chart"`, `"music"`, `"mic"`, or `"icon"` for the island's own icon), `["usage", 0.62]`, `["progress", 0.4]`, `["title", "Shot 12"]`, `["detail", "40%"]`, `["beacon"]`, `["divider"]`.

### One example per kind

An activity: post calm with progress while it runs, `success` once at the end, `alert` if it fails.

```json
{ "kind": "activity", "title": "Blender", "accent": "#e87d0d",
  "parts": [["glyph", "spark"], ["progress", 0.4], ["title", "Shot 12"], ["detail", "40%"]] }
```

Several renders at once are items:

```json
{ "kind": "activity", "title": "Renders",
  "items": [
    { "key": "shot-12", "name": "Shot 12", "activity": "Frame 96 of 240",
      "parts": [["progress", 0.4], ["title", "Shot 12"], ["detail", "40%"]] },
    { "key": "shot-13", "name": "Shot 13", "tone": "success",
      "parts": [["glyph", "check"], ["title", "Shot 13"], ["detail", "done in 6m"]] } ] }
```

An own island: its status is what it shows at rest; an item that needs the user is `attention` with a beacon, and a click opens its link.

```json
{ "kind": "own", "title": "Deploys", "accent": "#4f8cff",
  "parts": [["glyph", "spark"], ["title", "Deploys"]],
  "items": [
    { "key": "web-42", "name": "web #42", "tone": "attention", "open": "https://ci.example.com/web/42",
      "parts": [["glyph", "spark"], ["title", "web #42"], ["detail", "approve"], ["beacon"]] } ] }
```

A widget: calm values, no items. A divider puts two values side by side on the taskbar, and tiles carry the rest to its card.

```json
{ "kind": "widget", "title": "Site visitors", "summary": "Visitors on my two sites",
  "parts": [["glyph", "chart"], ["detail", "shop"], ["title", "37 now"], ["divider"], ["detail", "blog"], ["title", "9 now"]],
  "tiles": [
    { "key": "shop", "label": "shop.example.com", "value": "1,284", "note": "today ▲ 12.5%",
      "open": "https://shop.example.com/stats" },
    { "key": "blog", "label": "blog.example.com", "value": "311", "note": "today ▼ 4.1%" } ] }
```

A widget with a day: its card is an agenda, and a heads-up rises two minutes before the next shift. Post again as the minutes pass: turn `hot` on from 5 minutes before, add the `notice` when it should rise, and drop it once the shift has started.

```json
{ "kind": "widget", "title": "Shifts",
  "parts": [["glyph", "calendar"], ["title", "Front desk"], ["detail", "in 2m"]],
  "agenda": [
    { "key": "desk-0900", "when": "09:00", "name": "Front desk", "note": "in 2m", "hot": true,
      "open": "https://shifts.example.com/desk" },
    { "key": "lunch-1300", "when": "13:00", "name": "Lunch cover", "note": "Bay 2" } ],
  "notice": { "key": "desk-0900", "name": "Front desk", "chip": "in 2 min", "text": "Bay 1 · with Ana",
              "open": "https://shifts.example.com/desk" } }
```

- The notice rises once per `key`: posting the same notice again does nothing, a new `key` rises again, and so does the same one after a post without it. It never rises in quiet.
- A click on an agenda line or on the heads-up opens its `open` link and closes the card.

### Your own icon

Give the island `icon` and use `["glyph", "icon"]` as the first part. The island's card header and its row in Marbles Settings show the icon too.

```json
{ "kind": "activity", "title": "Blender", "accent": "#e87d0d",
  "icon": "M12 2 22 7.5v9L12 22 2 16.5v-9zM12 4.3 5.1 8.1 12 11.9l6.9-3.8z",
  "parts": [["glyph", "icon"], ["progress", 0.4], ["title", "Shot 12"], ["detail", "40%"]] }
```

- `icon` is the `d` text of an SVG `<path>`. For an SVG with several paths, join their `d` texts with a space.
- When the SVG says `fill-rule="evenodd"`, send `{"path": "M...", "rule": "evenodd"}` instead of the plain text, or the holes fill in.
- The dock draws the icon flat, in one colour: `accent` on calm glass, the tone's ink otherwise. Colours, gradients and strokes in the SVG are not used, so an icon drawn with lines (a stroke icon) must be turned into outlines first.
- The dock fits the shape to the glyph box and centres it, so the SVG's size, `viewBox` and padding do not matter.
- An island with `icon` and no status of its own (an activity with only items) rests on its icon instead of the spark.

### Settings for your island

Your island can have settings that the user changes under its gear: the same toggles, picks and links the built-in widgets use. Declare them in `fields`. The dock draws them in the gear panel and keeps their values in its settings file under your island's id. Your program never draws a settings window.

```json
{ "kind": "activity", "title": "Blender",
  "parts": [["glyph", "spark"], ["progress", 0.4], ["title", "Shot 12"]],
  "fields": [
    { "key": "notify", "label": "Tell me when a render ends", "kind": "toggle", "default": true },
    { "key": "quality", "label": "Preview quality", "kind": "pick", "default": "draft",
      "choices": [{ "value": "draft", "label": "Draft" }, { "value": "final", "label": "Final" }] },
    { "key": "farm", "label": "Render farm link", "kind": "link" } ] }
```

| Field | What it is |
|---|---|
| `key` | Names the value: letters, digits, `-`, `_` and `.`, unique in the island. |
| `label` | What the gear panel says, up to 40 characters. |
| `kind` | `toggle` (on or off), `pick` (one of `choices`), `link` (a web link the user pastes) or `links` (up to 8 web links, each listed by its host with an × to remove it). |
| `choices` | A pick's list, 1 to 40. Each has `value` (letters, digits, `-`, `_`, `.`), `label`, and optionally `group`; with two or more groups the panel shows one submenu per group. |
| `many` | A pick only. `true` lets the user tick several choices, and the value becomes a list. |
| `default` | The value before the user picks one: `true` or `false` for a toggle, a choice's value for a pick, a list of them with `many`. Without it a toggle is off, a pick holds its first choice (none with `many`) and a link or links field is empty. A link or links field takes no `default`. |

Read the values when you are about to use them, such as right before a render starts:

```powershell
marbles-cli settings island/render
```

The reply is `{"island": "island/render", "fields": [...], "values": {"notify": true, "quality": "draft", "farm": null}}`. Without the `marbles-cli` command, post an empty body to `/settings/island/<id>`. A link value is an `https://` or `http://` link (a `webcal://` link is kept as `https://`), or `null`; a links value is a list of them, `[]` when empty.

- Read when you need a value, not on a timer. Each read wakes the dock, and the dock never calls your program back.
- The user's value stays across your posts. `default` only fills a value the dock does not hold yet, so a later post never undoes the user's pick. A post that drops a field drops its value; a post whose choices no longer hold the value puts the default back.
- Values come back after the dock restarts, once your island posts again.
- `marbles-cli settings island/render '{"quality":"final"}'` sets a value from your program or the command line, and `marbles-cli pick set:island/render:notify` flips a toggle as a click in the panel would.

### Keep it up to date

- Change the island when your data changes, not on a timer. The lightest way is a package (below): the job that makes the data (a render, a script, a Claude task on this PC) writes the island's file as its last step, and nothing else has to run.
- Say how long each value stays true with `fresh_for`. A job can stop without a word (its task was turned off, the PC slept through its run, the script broke), and without `fresh_for` its last value stays on the dock all day as if it were current. Set it a little above the job's interval: `90` for an hourly job.
- For a value worth a glance only when it changes, add `show_for`: the island comes in when your job writes, stays that many minutes and leaves until the next write. An hourly check with `"show_for": 10` is on the taskbar ten minutes an hour.
- For news the user should see once (a new sign-up, a new order, a new crash report), use `"show_for": "seen"` and write only when there is something new: the island comes in, stays until the user has hovered it and its card has closed, and leaves until the next write.
- To post instead, post as the job's last step. For a file another program writes, watch it with Windows' file events (`FileSystemWatcher` in PowerShell or .NET) and post on each change; wait a few hundred milliseconds after an event, since one save can raise several.
- The inbox and the packages folder are on this PC. A job that runs in the cloud, such as a Claude routine on claude.ai, can do neither: something on this PC has to fetch its result and write the package.
- A job that only fetches and rewrites a package on a timer needs no scheduled task: name its script in the package's `refresh` (below), and the dock runs it while the island is on the dock and nothing is fullscreen.
- Apart from `refresh`, the dock never starts your program. A watcher that must run whenever the user is signed in needs the user's own Startup shortcut; say so to the user rather than adding one unasked.
- The dock keeps a pushed island only while it runs. After the dock restarts, the island is gone until your next post. A package is loaded again at every start.

### Packages

A package is an island kept as a file. Write the file and the island shows; write it again and it changes; delete it and the island leaves. It is back after the dock restarts, with no program of yours running.

- The file is `<id>.json` in the dock's `packages` folder: `%LOCALAPPDATA%\Marbles\data\packages\` for an installed Marbles. Marbles Settings, Browse has "Open packages folder". The file name is the island's id, so `visitors.json` is `island/visitors`: `a-z`, `0-9` and `-` only.
- It holds the body fields above, and optionally `version`, `author` and `refresh` (below). `kind` is `widget` when left out. An `id` field may be left out; when given it must match the file name.
- The dock watches the folder and checks each file as it checks a post. A file it refuses (bad JSON, a broken rule) leaves the island as it was, and the log ("Open log" in the right-click menu) says why.
- To learn whether the dock took your file, run `marbles-cli send package/<id> '{}'` right after writing it. It reads the file again and prints `ok`, or prints the reason and exits 1, so a scheduled job can report a refusal instead of failing quietly.
- Write the whole file each time, in UTF-8; a byte order mark at its start is fine. Windows PowerShell 5.1 reads a `.ps1` script saved without a byte order mark as ANSI, so a script for it spells symbols out, as in `[char]0x25B2` for ▲. Writing it under another name, such as `visitors.json.tmp`, and renaming it over the old one means the dock never reads half a file.
- A package's `fresh_for` and `show_for` count from the file's last write, also across a dock restart: a file an hourly job last wrote yesterday loads already old, and with `show_for` it stays off the taskbar until the next write.
- A widget from a package still waits for the user's "Show" tick, as a pushed one does (see "Route" above).
- A post to `/island/<id>` replaces what a package shows until the file changes again or the dock restarts.

```powershell
$json = @{ title = "Site visitors"; fresh_for = 90; parts = @(@("glyph","chart"), @("detail","shop"), @("title","37 now"))
           tiles = @(@{ key = "shop"; label = "shop.example.com"; value = "1,284"; note = "today $([char]0x25B2) 12.5%" }) } | ConvertTo-Json -Depth 5
$dir = "$env:LOCALAPPDATA\Marbles\data\packages"
Set-Content "$dir\visitors.json.tmp" $json -Encoding utf8
Move-Item "$dir\visitors.json.tmp" "$dir\visitors.json" -Force
& "$env:LOCALAPPDATA\Marbles\current\marbles-cli.exe" send package/visitors '{}'
```

### Let the dock run your refresher

A package can name the script that rewrites it, and the dock runs that script on a timer instead of Windows Task Scheduler. Add `"refresh": { "script": "visitors.ps1", "every": 60 }` to the package file.

- `script` is a `.ps1`, `.cmd`, `.bat` or `.exe` file, in the packages folder or as a full path. `every` is the minutes between runs, a whole number from 5 to 10080 (a week).
- The dock runs nothing until the user turns on "Keep up to date" in the island's gear. That yes is for that exact file: a package that names another script needs it again. The gear also has "Check every", for another interval, and "Check now". Until then the island's card says how to turn it on.
- It runs only while the dock runs, the island is on the dock, nothing is fullscreen on any screen and the PC is not locked. Runs missed while the PC slept, a game ran or the dock was closed make up one run when that ends, not one per missed interval. At the dock's start the first run counts from the package file's last write.
- One script runs at a time, with no window, at below-normal priority, in Windows' efficiency mode and held to 10% of the processor. A run longer than 2 minutes is stopped, along with anything it started. When the dock quits, a running script stops too.
- A run that fails (an exit code other than 0, or a missing file) waits twice as long before the next try each time, up to a day, and the island's card says what failed.
- The script starts in its own folder and gets the island's name in `MARBLES_ISLAND` (`visitors` for `island/visitors`), so one script can serve several islands. What it prints goes to `refresh\<name>.log` beside the dock's `packages` folder, replaced at each run.
- The script writes the package as any job would and ends with `marbles-cli send package/<id> '{}'`. Writing the same `refresh` back keeps the user's yes and interval.

### Rules the dock enforces

The dock refuses a post that breaks one of these and says which:

1. At most four parts, or four between each divider, and at most five dividers with parts on both sides. The first part is a glyph, usage or progress; a glyph only comes first; one meter, one title and one detail per segment.
2. Meters are fractions from 0 to 1: 0.4 for 40%.
3. Tones by kind: a widget is always calm; an activity is calm, success or alert; an own island may use all four. A beacon only with attention. A tile's `tone` is `calm`, `attention` or `alert`, and only an own island's tiles may be anything but calm.
4. A widget shows its value in `parts` and has no `items`; put more on its card with `tiles` or `agenda`. An activity sends `parts` or `items`, not both.
5. `open` takes only `https://` or `http://` links; `focus` takes a process id; never both. Agenda lines, tiles and the notice take `open` only.
6. Unknown fields are refused, so a typo shows up at once. At most 32 items, 32 agenda lines and 6 tiles per island, and 16 pushed islands. Keys and choice values are at most 64 characters of letters, digits, `-`, `_` and `.`. Tile keys are unique; a tile's label, value and note are at most 120 characters.
7. At most 8 settings fields, each a `toggle`, `pick`, `link` or `links` with a unique key and a label of up to 40 characters. A pick has 1 to 40 choices with unique values. A `default` must be a value the field accepts.
8. An `icon` is SVG path text of at most 8,192 characters that starts with `M` and uses only the path commands `M L H V C S Q T A Z`. `["glyph", "icon"]` needs the island to have an `icon`.
9. A heads-up is calm: `notice` is one object and takes no `tone`, so it never tints or pulses. Agenda keys are unique; `when` and a notice's `chip` are at most 18 characters; names, notes and the notice's `text` at most 120.
10. `fresh_for` and `show_for` are numbers of minutes from 0.1 to 10080 (a week). `show_for` may be `"seen"` instead, and then the island needs `items`, `tiles` or `agenda`.
11. `refresh` belongs in a package file only. Its `script` is a `.ps1`, `.cmd`, `.bat` or `.exe` file and its `every` a whole number of minutes from 5 to 10080; it takes no other field.

### What the dock does for you

- Clips text: 18 characters on the island, 32 for a card row's name or an agenda line's name, 22 for an agenda line's note and for each line of a tile, 56 for a row's second line or a heads-up's line. Send the full text.
- Shows six agenda lines and a "+3 more" line under them, and holds a heads-up for 7 s or while the pointer is on it.
- Fits your icon to the glyph box and colours it with your accent or the tone's ink.
- Merges posts that come faster than once a second; the island shows the latest.
- Watches `fresh_for` and `show_for` for you: it wakes once, when the value goes old or the island's time is up, and draws nothing while the dock is hidden. Your job only has to keep writing.
- Holds `success` for 8 s, then shows it calm with the result. A finished activity item (success or alert) leaves when it is opened or after 30 minutes, and a `success` item also leaves when a card that showed it closes; an activity with nothing left leaves the dock.
- Layout: every island the user shows sits beside the others in the taskbar gap, in the order they were added. A pushed activity or own island joins the row by itself when it arrives and leaves with it; a pushed widget waits until the user picks it under "Show". When the row is wider than the gap, every island drops to its first part.
- Merges: every island, pushed ones too, appears under "Merge with", so the user can merge yours with the world clock or with Claude Code. Your `fields` show behind the island's gear, an island with `app` also gets "Keep on the dock when closed" there, and one with `show_for` "Keep on the dock between updates".
- Prompts with answer buttons are not open to pushed islands yet; an attention row opens its link instead.
- The player section is not open to pushed islands either: the dock never calls your program back, so it could not hand you a press. A player of your own needs nothing from the dock: any app that talks to Windows' media controls already shows in Now playing.
