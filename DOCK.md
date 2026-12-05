# Dock behaviour

How the dock draws and runs islands: the card, settings and arranging, priority, motion, quiet and data. This is the spec behind `GUIDELINES.md` for people working on the dock; it does not ship. `GUIDELINES.md` is what `marbles-cli guide` prints to an island's author, so a rule an author needs goes there. A rule changes in these files first, then in the code. Tests in `main.rs` pin its timings to the code.

## The Main island

One per taskbar. It holds widgets: values that are always true and need no action (the time in Lisbon, the next meeting, Claude 5-hour usage, the BTC price, the euro in reais). Widgets are always calm: no tint, no pulse, no rise. The one exception is a heads-up: a widget may raise a small calm card for something about to start, still with no tint and no pulse. The built-in calendar is the other exception: it turns yellow from 5 minutes before a meeting's start; an online meeting asks to be joined at the start and stays yellow until joined or dismissed, and any other settles 5 minutes in. Pushed widgets stay calm. When more widgets are switched on than fit, the Main island rotates through them. A widget can also stand alone as its own island. Every island the user shows sits beside the others in the taskbar gap, each in its own capsule. The user merges any island into another with "Merge with" in the right-click menu and parts them with "Split apart"; a merged island shows each member's values side by side, split by a thin divider, and takes the tone of its most urgent member.

## Expanded card

- Opens when the pointer rests on the island for 300 ms. A click on the island opens the item it shows, except on a button drawn on the marble (Now playing's back, play or pause and next): that click runs the button and leaves the card as it is, and a dimmed button does nothing. With no item showing, it brings the island's app to the front (an AI tool's last session window: its terminal or desktop app), and opens the card when there is no window to raise, the tool still needs connecting, or two merged members each have an app. Closes 400 ms after the pointer leaves both the island and the card, or the gear panel over it.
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
2. "Keep when the app closes", for an island that belongs to an app (see "Islands follow their app"), or "Keep between updates", for an island with `show_for`.
3. An "All settings" pill in the header to jump straight to **Marbles Settings** (`Integrations`, `Browse`, `General`), where users turn integrations on or off, scan the PC to auto-setup detected apps, manage `packages/*.json` manifests, and configure app-wide preferences.

The gear shows only when the island has something to set. Left-clicking the tray icon opens Marbles Settings directly. The right-click menu keeps quick dock actions:

1. "Settings" (opens the island's settings popup) and "Marbles Settings" (opens app settings).
2. "Merge with" any other island, and "Split apart" when it is merged.
3. "Show" to add islands to the dock or take them off (the last one stays), "Pause alerts", "Open log" and "Quit". An island whose app is closed reads "Claude Code (shows when open)" under Show; ticking it keeps it on the dock.

The user arranges the islands by hand, the dock sizes them, and an integration never picks its own place or width:

1. Islands live in groups. Each group hugs one end of a free stretch of a taskbar, on any monitor, and its islands sit side by side 12 px apart in the order the user gave them. Dropped in a stretch, an island joins the group it is near, or else the group at the nearer end of that stretch, and its card opens on that taskbar.
2. An island never covers the taskbar's own buttons: Start, pinned and open apps, the tray. When they grow, the group closes up. When its stretch has no room for every island's text, islands make room one at a time: the calmest first (Calm, then an activity in progress, then Success, Alert and Attention), and the innermost first among equals. Each moves with its text to the nearest other stretch that has room for it; when no stretch on its taskbar has room, it visits the stretch nearest the tray on another taskbar that has, and comes home as soon as its own taskbar has room again. Only when nothing has room does it go round, and when even round ones overflow the innermost moves to the nearest other stretch. Room is judged on the widest text a busy or alerting island has shown, so it does not hop as its text changes. A move made for room is never saved as the island's place. A new island that would make the stretch by the tray go round lands instead on the outer side of the group at the tray end of the nearest stretch where every island keeps its usual size, so the others stay put, and it stays there as if dropped.
3. Nobody sets a width. An island fits its text. One that is busy or alerting may keep a little more of its text (22 characters instead of 18), but only while every island in its stretch still fits; otherwise it shows the usual 18.
4. While an island is dragged it follows the pointer. Over a free stretch the others open a slot for it where the pointer is, and it springs into that slot when let go. Pointing at the middle of another island offers a merge and nothing moves. Over the taskbar's own buttons it floats just above the taskbar, the others keep its old place, and let go there it springs back to where it was.
5. Dropping an island on the middle of another merges them. Pressing and holding a merged island for 450 ms pulls out the member under the pointer, which then follows the pointer.
6. An island nobody placed joins the group before the tray of the main taskbar, nearest the tray. "Reset position" in the right-click menu sends a placed island back there.

From the command line, `marbles-cli move <island> <x> [bar]` drops an island `x` px from the start of a taskbar into the group there (negative: from its end, `auto`: back to the row), and `marbles-cli pointer down|move <x> <y>`, `marbles-cli pointer up` and `marbles-cli pointer hold` replay a drag. `x` counts pixels at 100% display scale: divide a screen position by the taskbar's `scale`. `marbles-cli state` lists every taskbar under `bars` with its `scale` and its free stretches in screen pixels, each island's `bar`, `rect`, `placed`, `round` (true while it is drawn smaller than its usual size for lack of room; a marble that is only a glyph is a circle by nature and stays false), `visiting` (the taskbar it visits for lack of room on its own, else null) and `spinning` (true while the working arc circles it), `buttons` (each button drawn on the marble, with its `key`, `live` and the screen point `at` to click), and while a drag is on, `held` and `floating`.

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

## Priority

- Inside one integration, the integration ranks its own statuses. Claude Code ranks: waiting on you, then blocked, then just finished, then idle.
- Across islands, the dock ranks: Attention, then Alert, then Success, then an activity in progress, then Calm. When islands do not all fit, the lowest rank makes room first: it moves where it keeps its text, and goes round only when nothing has room (rule 2 of arranging).

## Motion

- Every change of size or position is a spring. Every content swap is a crossfade.
- A new tone or a new presentation adds a small scale pop on the incoming content. A value change in the same tone (62% to 63%) only crossfades.
- An idle island never moves, except to make room. A working island drawn round shows a thin arc circling it, one turn every 1.1 s, fading in and out with the round shape. The Main island's rotation is a crossfade every 5 s, paused while the pointer is over it.
- The Beacon pulses four times, then rests at full strength.

## Quiet

- Do Not Disturb, Focus, presentation mode and quiet hours: colour still shows; nothing pulses or spins; nothing rises by itself.
- Fullscreen apps and games: islands hide while the app is in front.
- Economy mode: switch away from a fullscreen app that still runs (alt-tab, or it minimized itself) and the islands come back with their text and glyphs faded to half, over 0.5 s. The card ends with an "Economy mode" note naming the app, and the right-click menu starts with "Refresh now", which runs the fetches and refresh scripts that are due once, then rests again. When the app closes or leaves fullscreen, the islands brighten and the dock catches up. The desktop itself never counts as a fullscreen app.
- While an app is fullscreen on any screen, in front or behind, or the PC is locked, the dock rests: no fetches, refresh scripts, update checks or rotation. In front of the app or while locked, Windows runs it in efficiency mode at below-normal priority; in economy mode it keeps its normal priority, so its motion stays smooth. When the rest ends it catches up once.
- The right-click menu's "Pause alerts" counts as quiet.

## Data

- An integration keeps only what it shows. The dock never stores prompt text, file contents or tool output on disk.
- Network-polled widgets (prices, rates, dashboards) refresh at most once a minute unless the user asks for more. The dock makes the request for them: one request per address however many widgets want it, none while the island is hidden, and a source that fails waits twice as long each time, up to 30 minutes.
- Settings stay on this PC, in `marbles.settings.json` beside the dock. A secret link (a private calendar) is kept as typed there; the log names only its host.
- A status that changes more than once a second is merged; the island shows the latest.

## Accounts and profiles (planned, not built)

One account keeps the user's connections and island setups. Each PC picks a profile ("Home laptop", "Work laptop"); profiles share the connections but can differ in which islands and widgets show. Signing in on a new PC brings everything back without setting it up again.

## Any AI agent (planned, not built)

AI coding tools change too often for us to support each one. Instead, the user's own AI connects a new one: "Create a Marbles integration for OpenCode" ends with a marble that looks, moves and answers like the Claude marble, with no core change. Claude Code, Codex and Antigravity stay ours, the reference, pinned by `parity.rs`; connected agents get no tests from us.

1. **A public agent route.** `POST /agent/event` feeds the same core as our three (`agent.rs`): `tool`, `session`, `state` (working, waiting, done, failed), `title`, `step`, `question` with `options`, `usage` (window, percent, resets). A waiting event can hold the request open for the answer, as the Claude permission hook does. Validated like pushed islands (`custom.rs`); a refused event says why. `tool` names the marble, with an optional `icon` and `app` for the click-to-open.
2. **A recipe in `GUIDELINES.md`, "Connect an AI agent".** The user's AI reads the tool's docs, finds what it exposes and writes the adapter: a hook config, a plugin, or a watcher run by `refresh`. It backs up any file it changes, as Connect Antigravity does.
3. **What a tool gets depends on what it exposes:**
   - Hooks that can block: answer buttons on the card.
   - Lifecycle hooks only: working, done, waiting with the question; a click opens the app.
   - Logs or a status line only: working, done and usage.
   - A usage file or endpoint: limits when idle.
4. **Stopped reporting.** The marble keeps when it last heard from the tool. With the tool's process running and nothing heard past a limit, it says "OpenCode stopped reporting" and offers "Fix it", which copies a prompt for the user's AI to check the adapter against the tool's current version. A connected agent never breaks quietly, and the user's AI does the upkeep.
5. **Homepage and guide.** "Your AI can connect any other agent" next to the three we build, with the levels above, never a promise of answering for every tool.

First proof: connect OpenCode only through the recipe, in a fresh session that has not seen this plan, and note where it got stuck. Estimate: route and validation half a day, recipe with a test pinning it half a day, stopped reporting 2 to 3 hours.

## Built-in islands and ideas

| Idea | Kind | Compact | Tones |
|---|---|---|---|
| Claude Code | Own | One item per session, from the CLI, the desktop app and its scheduled tasks (cloud routines planned). Needs you: project. Working: project, "working 3m". Done: project, "done in 4m 12s". Limit reached: reset time. Nothing live: Claude mark, "5h", percent, ring, or the weekly window once the 5-hour one has reset. Usage comes from the CLI's status line, or from what Claude Desktop saves (`plan-usage-history.json`), whichever is newer; Desktop saves no reset time, so the card says "as of 14:02" and once the reading is 20 minutes old, the marble shows just the Claude mark and only the card keeps it. Desktop only refreshes it while its tray icon has been opened recently. Click opens the session in Claude Desktop, or brings a CLI session's terminal forward. | All four |
| Antigravity (built) | Own | One item per conversation, from Antigravity App, IDE and CLI hooks. Working: conversation title (or project) and current dynamic step, focus or running tool (falling back to "working 3m"), with the full step on the card. Needs you: when asking a question or waiting on plan feedback. Done: green for 8 s, then calm "done in 4m 12s". Failed or limit reached: red. Click brings Antigravity forward and switches to that conversation. | All four |
| Codex (built) | Own | One item per chat, from Codex's own session files, App and CLI. Working: the chat's name and "working 3m", with the running command or file on the card. Waiting for you: a turn that ends on a question. Done: green for 8 s, then calm "done in 4m 12s". Limit reached: red, until the reset. Click opens a desktop chat or brings Codex forward. Same core and scenarios as Claude Code; its gaps are listed in `spike/src/integrations/parity.rs`. | All four |
| Unity recompiling | Activity | Unity glyph, "Compiling", project | Calm while compiling, Success when done, Alert on errors |
| DaVinci Resolve render, local video generation | Activity | Glyph, job name, ring with percent | Calm, Success, Alert |
| World clock (built) | Widget | Clock glyph, then city and time for the first two cities, split by a divider. The card lists every city with its offset. | Calm |
| Calendar (built) | Widget | Calendar glyph, next event, "in 12m", from the Google accounts connected under the gear (any number, each with its own calendars to tick, "Add another Google account" and "Disconnect" with its address) and up to 8 secret iCal links (Outlook, iCloud, any other). From 5 minutes before, the time turns bold. The card is one day's agenda with arrows to the days before and after. A heads-up card rises 2 minutes before a meeting (off, 2, 5 or 10 minutes under the gear); a click on it, or on an event, opens its Meet, Zoom, Teams or Webex link. | Calm |
| Markets (built): BTC price, euro in reais | Widget | Symbol, value, ▲ or ▼, two at a time | Calm |
| Now playing (built) | Widget | Music glyph, the title and the artist, or "Paused" for 30 seconds after a pause; the glyph alone, round, when nothing plays. Follows anything that talks to Windows' media controls (Spotify, a browser tab, Media Player, VLC and the rest), prefers whatever is playing, and with nothing playing keeps the one paused last in the card so it can be resumed. The card is a player with the system volume. While an app holds a microphone open, the marble shows a mic and "On a call" with the app ("On a call · Chrome"), or the online meeting running in the calendar ("Standup · On a call"). The card then shows the call instead of the player: a mic in place of the art, the meeting or "On a call", no play or skip buttons, and the speaker volume. The paused song comes back when the call ends. With "Buttons on the marble" on under the gear, back, play or pause and next sit between the note and the song, dimmed where the app does not offer one; after a pause the song's name leaves on time but the buttons stay, so it can be resumed from the taskbar. | Calm |
| Business dashboard cycling through numbers all day | Widget with pages | Metric name, value | Calm |
