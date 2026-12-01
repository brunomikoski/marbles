# Island Guidelines

Version 0, started 2026-12-01. These are the rules every island follows. An integration (Claude Code, Unity, a calendar, a sales dashboard) never draws its own pixels. It hands the dock a **status** built from the parts below, and the dock decides colour, type, motion and placement. That is how islands from different authors still look like one product.

The rules grow as we build. A new integration either fits them, or the rule changes here first and then the code follows. To ask for a new island ("show my render progress"), find its kind, its presentation and its parts below; the rest is decided. To put it on the dock, follow "Build an island" at the end.

## Words

- **Integration:** a module that knows one source (Claude Code, Unity, a price feed). It reports statuses and never touches a window.
- **Island:** one glass capsule in the taskbar gap.
- **Widget:** one integration's place inside the Main island.
- **Status:** what an integration wants shown right now: one tone and up to four parts.
- **Presentation:** how much of an island shows: Minimal, Compact or Expanded.

## Kinds of island

1. **Main island.** One per taskbar. It holds widgets: values that are always true and need no action (the time in Lisbon, the next meeting, Claude 5-hour usage, the BTC price, the euro in reais). Widgets are always calm: no tint, no pulse, no rise. When more widgets are switched on than fit, the Main island rotates through them.
2. **Own island.** For an integration whose source can need the user (Claude Code waits on a permission). It may tint, pulse and rise into a card. An integration gets an own island only if it has a "needs you" moment; otherwise it is a widget.
3. **Activity island.** For a task with a start and an end (Unity compiling, a DaVinci Resolve render, a local video generation). It appears when the task starts, shows progress, shows the result, and leaves.

## Presentations

- **Minimal:** a circle as tall as the capsule, showing the status's first part only (a glyph or a meter). Used on left and right taskbars, in gaps too small for Compact, and for islands waiting their turn.
- **Compact:** the capsule in the taskbar, with the full list of parts.
- **Expanded:** the card that rises above the island on hover, on a click when the island shows no item, or by itself for an Attention status outside quiet mode. See "Expanded card" below.

## Parts of a Compact status

A status is one ordered list of at most four parts:

| Part | What it is | Limit |
|---|---|---|
| Glyph | One icon from the dock's icon set. Drawn in the integration's accent colour on calm glass, in the tone's ink otherwise. | At most one, and only first. |
| Usage | A ring for how much of a limit is spent, 0 to 100%. Turns red from 80% on calm glass. | One meter at most (Usage or Progress). |
| Progress | A ring for how far a task has got, 0 to 100%. Never red: progress is not a warning. | One meter at most. |
| Title | The main text, semibold. | 18 characters. |
| Detail | The secondary text. | 18 characters. |
| Beacon | The pulsing dot. | Attention tone only. |

- The first part must be a glyph or a meter (Usage or Progress), because Minimal shows only that part.
- At most two text parts (a Title and a Detail, in either order).
- The dock cuts text over the limit with "…". Integrations send the full text.
- Numbers use tabular figures, so a changing value does not shift the capsule.

## Several things at once

One integration can watch many things together: Claude sessions in four projects, two renders, a routine running at night. It reports them as **items**. An item is one status plus an action: where a click on it goes.

- Compact shows the most urgent item. Items of the same rank take turns, a crossfade every 5 s, paused while the pointer is over the island.
- While any item needs the user, only Attention items show. A calm item never takes a turn in front of one that is waiting.
- With more than one live item, the dock adds a count after the parts ("+2"). The count is drawn by the dock and does not use one of the four parts.
- Minimal shows only the most urgent item's first part, and never rotates.

## Expanded card

- Opens when the pointer rests on the island for 300 ms. A click on the island opens the item it shows; with no item showing, the click opens the card. Closes 400 ms after the pointer leaves both the island and the card. It opens by itself for 6 s only when an item turns Attention, never in quiet. While a prompt on it waits, it stays open until the prompt is answered, on the card or in the source.
- Rises above the island (below it on a top taskbar) in the same glass. The card's glass stays neutral; tone colours only each row's dot.
- **Header:** the integration's glyph and title, and on the right at most one meter and one text (Claude: the 5-hour ring and "7d 41%").
- **Rows:** one per item, most urgent first, at most six; a seventh row says "+3 more". Line one is a state dot, the environment in quiet ink (CLI, Desktop, Routine), the item's name in bold and its status ("working 3m"). The name may run to 32 characters on the card; on the island, titles and details keep the 18-character limit. Line two, also quiet, may say what the item is doing now, up to 56 characters: the source's own step ("6/7 · Rebuild and test") before its current action ("Editing card.rs"). Done, failed and waiting rows have no line two; a waiting row shows its prompt instead. The integration supplies the name and the activity; the dock clips them.
- **Click:** runs the row's action and closes the card. The integration names the action (open this session, focus this terminal, open this project); the dock performs it, so integrations still never touch a window.
- **Prompts:** an Attention row may carry its prompt: the question or the request as wrapped text under the row, then one capsule button per answer. The integration names the answers; the dock draws them. The first is the primary (white, dark bold ink), the rest are glass. Labels stop at 24 characters. A permission offers Allow, Always allow (only when the source offers a rule to save) and Deny. A question offers its options only when it is a single, single-choice question; otherwise the row only opens the source. A click answers and closes the card. The source's own dialog stays usable: whichever answers first wins.
- A finished item stays as a calm "done" row until it is opened or 30 minutes pass.

## Tones

A tone is the only way an integration asks for colour. Each has one meaning, and no integration may use a tone for anything else.

| Tone | Glass | Meaning | Held |
|---|---|---|---|
| Calm | Neutral | Everything else. All widgets. | Always. |
| Attention | Yellow | The user must act before work can go on (a permission prompt, a question). Never for "new data". | Until answered. |
| Success | Green | A task the user started has finished. | 8 s, then Calm with the result still shown. |
| Alert | Red | Work is blocked or failed and cannot go on without a change (usage limit reached, compile errors, render failed). | Until it clears. |

A price going up is not green and a price going down is not red. Market moves, KPIs and other changing data stay Calm; a direction can show as a ▲ or ▼ in the text.

## Priority

- Inside one integration, the integration ranks its own statuses. Claude Code ranks: waiting on you, then blocked, then just finished, then idle.
- Across islands, the dock ranks: Attention, then Alert, then Success, then an activity in progress, then Calm. When islands do not all fit, the lowest rank folds to Minimal first, then waits.

## Motion

- Every change of size or position is a spring. Every content swap is a crossfade.
- A new tone or a new presentation adds a small scale pop on the incoming content. A value change in the same tone (62% to 63%) only crossfades.
- An idle island never moves. The Main island's rotation is a crossfade every 8 s, paused while the pointer is over it.
- The Beacon pulses four times, then rests at full strength.

## Quiet

- Do Not Disturb, Focus, presentation mode and quiet hours: colour still shows; nothing pulses; nothing rises by itself.
- Fullscreen apps and games: islands hide.
- The tray menu's "Pause alerts" counts as quiet.

## Data

- An integration keeps only what it shows. The dock never stores prompt text, file contents or tool output on disk.
- Network-polled widgets (prices, rates, dashboards) refresh at most once a minute unless the user asks for more.
- A status that changes more than once a second is merged; the island shows the latest.

## Accounts and profiles (planned, not built)

One account keeps the user's connections and island setups. Each PC picks a profile ("Home laptop", "Work laptop"); profiles share the connections but can differ in which islands and widgets show. Signing in on a new PC brings everything back without setting it up again.

## Ideas on the table

| Idea | Kind | Compact | Tones |
|---|---|---|---|
| Claude Code | Own | One item per session, from the CLI, the desktop app and its scheduled tasks (cloud routines planned). Needs you: project. Working: project, "working 3m". Done: project, "done in 4m 12s". Limit reached: reset time. Nothing live: Claude mark, "5h", percent, ring. Click opens the session in Claude Desktop, or brings a CLI session's terminal forward. | All four |
| Unity recompiling | Activity | Unity glyph, "Compiling", project | Calm while compiling, Success when done, Alert on errors |
| DaVinci Resolve render, local video generation | Activity | Glyph, job name, ring with percent | Calm, Success, Alert |
| Calendar | Widget | Next event, "in 12m" | Calm |
| BTC price, euro in reais | Widget | Symbol, value, ▲ or ▼ | Calm |
| Business dashboard cycling through numbers all day | Widget with pages | Metric name, value | Calm |

## Build an island

For an AI client (Claude Code, Codex) or a script asked to "show my render progress". You never draw and never touch a window. You post JSON to the dock's inbox; the dock checks it against the rules above, then draws, clips, ranks and animates it. Nothing to install, no change to the dock.

### Route

- `POST http://127.0.0.1:47821/island/<id>` with a JSON body. `<id>` is yours: up to 32 characters of `a-z`, `0-9` and `-`. Each post replaces the island's whole state.
- `POST /island/<id>/clear` removes the island.
- The reply is `ok`, or `{"error": "..."}` with the reason. Use the `dock` command: it prints the reason and exits 1 on a refusal.
- Post from a program (the `dock` command, curl, a script), not from a web page. The inbox answers 403 to any request whose `Host` or `Origin` is not this PC.

```powershell
dock send island/render '{"kind":"activity","title":"Blender","parts":[["glyph","spark"],["progress",0.4],["title","Shot 12"],["detail","40%"]]}'
dock send island/render @render.json
dock state
```

`dock state` shows what the dock is drawing: `source` is the island on screen, `items` are its rows.

### Body

| Field | What it is |
|---|---|
| `kind` | `activity` (a task with a start and an end), `own` (can need the user) or `widget` (a calm value). |
| `title` | The island's name, shown in the card header and the tray menu. |
| `accent` | Optional glyph colour on calm glass, `"#rrggbb"`. |
| `tone`, `parts` | The island's status. `tone` is `calm` (the default), `attention`, `success` or `alert`. |
| `items` | Several things at once. Each item has `key` (letters, digits, `-`, `_`, `.`, unique), `name` (the card row), `tone`, `parts`, and optionally `activity` (the row's second line) and `open` (an `https://` link) or `focus` (a process id to bring forward). |

A part is a list: `["glyph", "spark"]` or `["glyph", "check"]`, `["usage", 0.62]`, `["progress", 0.4]`, `["title", "Shot 12"]`, `["detail", "40%"]`, `["beacon"]`.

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

A widget: one calm value, no items.

```json
{ "kind": "widget", "title": "Shop sales", "parts": [["glyph", "spark"], ["title", "R$ 4.210"], ["detail", "▲ 12%"]] }
```

### Rules the dock enforces

The dock refuses a post that breaks one of these and says which:

1. At most four parts. The first is a glyph, usage or progress; a glyph only comes first; one meter; one title and one detail.
2. Meters are fractions from 0 to 1: 0.4 for 40%.
3. Tones by kind: a widget is always calm; an activity is calm, success or alert; an own island may use all four. A beacon only with attention.
4. `open` takes only `https://` or `http://` links; `focus` takes a process id; never both.
5. Unknown fields are refused, so a typo shows up at once. At most 32 items per island and 16 pushed islands.

### What the dock does for you

- Clips text: 18 characters on the island, 32 for a card row's name, 56 for its second line. Send the full text.
- Merges posts that come faster than once a second; the island shows the latest.
- Holds `success` for 8 s, then shows it calm with the result. A finished activity item (success or alert) leaves when it is opened or after 30 minutes; an activity with nothing left leaves the dock.
- Ranks: the dock shows one island at a time for now. A pushed island takes the place when it is more urgent than the island picked in the tray menu (attention, then alert, then success, then an activity in progress, then calm), and waits otherwise. A widget or an own island at rest shows when the user picks it in the tray menu.
- Prompts with answer buttons are not open to pushed islands yet; an attention row opens its link instead.
