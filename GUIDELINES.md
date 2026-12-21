# Island Guidelines

These are the rules every island follows. An island never draws its own pixels: it hands the dock a **status** built from the parts below, and the dock decides colour, type, motion and placement, so islands from different authors look like one product. To ask for an island ("show my render progress"), find its kind and its parts below. To put it on the dock, follow "Build an island" at the end.

## Words

- **Integration:** a module that knows one source (Claude Code, Unity, a price feed). It reports statuses and never touches a window.
- **Island:** one glass capsule in the taskbar gap. The app and marbles.bar call it a **marble**; this guide says island.
- **Widget:** a calm island that never needs the user (a world clock, a price). Widgets stand alone or merge into one island.
- **Status:** what an integration wants shown right now: one tone and up to four parts, or four between each divider.
- **Presentation:** how much of an island shows: Minimal, Compact or Expanded.

## Kinds of island

1. **Widget.** A value that is always true and needs no action: the time in Lisbon, a price, the euro in reais. Widgets are always calm: no tint, no pulse, no rise. The one exception is a heads-up (see "Expanded card"): a widget may raise a small calm card for something about to start, still with no tint and no pulse. The user shows a widget on its own or merges it into another island by dropping it on that island; a merged island shows each member's values side by side, split by a thin divider, and takes the tone of its most urgent member.
2. **Own island.** For an integration whose source can need the user (Claude Code waits on a permission). It may tint, pulse and rise into a card. An integration gets an own island only if it has a "needs you" moment; otherwise it is a widget.
3. **Activity island.** For a task with a start and an end (Unity compiling, a DaVinci Resolve render, a local video generation). It appears when the task starts, shows progress, shows the result, and leaves.

## Presentations

- **Minimal:** a circle as tall as the capsule, showing the status's first part only (a glyph or a meter). Used on left and right taskbars, in gaps too small for Compact, and for islands waiting their turn.
- **Compact:** the capsule in the taskbar, with the full list of parts.
- **Expanded:** the card that rises above the island on hover, on a click when the island shows no item and has no app window to bring forward, or by itself for an Attention status or a heads-up outside quiet mode. See "Expanded card" below.

## Parts of a Compact status

A status is one ordered list of at most four parts. A divider splits it into segments, up to six, and each segment may hold four parts of its own: two cities, or a price and a rate.

| Part | What it is | Limit |
|---|---|---|
| Glyph | One icon from the dock's icon set (spark, star, check, clock, calendar, chart, music, mic, cpu), or the island's own icon: a flat, single-colour shape such as an app's logo. Drawn in the integration's accent colour on calm glass, in the tone's ink otherwise. The dock fits an island's own icon to the same box as its own set. | At most one, and only first. |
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

The card rises above the island on hover, on a click on an island that shows no item and has no app window to bring forward, or by itself for an Attention item or a heads-up, never in quiet. The dock lays it out; your body says what goes in it:

- **Hero:** your `hero`: one large metric (`value`), an optional quiet `note`, an optional right-side `badge` (`+21.6%`), and an optional `series` mini chart (2 to 16 non-negative numbers, scaled automatically by the dock) with optional `style`: `"bars"` (default, latest bar in `accent`) or `"line"` (smooth curve with gradient fill and latest point dot). Clicking opens `open` when given.
- **Rows:** your `items`, most urgent first. Each row is a state dot, the name in bold, its status, and a quiet second line from `activity`. The card includes the progress or usage percentage if the text leaves it out. A click runs `open` or `focus` and closes the card. A running row without an action stays still.
- **Agenda:** your `agenda` lines. `all_day` lines appear as quiet chips and wrap when they need another row. When a line with `start` and `end` falls in the next 3 hours, a strip of those hours follows, with a block for each such line, the first in full ink. Then the other lines in time order, in three columns: the time in quiet ink, the name, and a quiet note on the right that turns bold while the line is `hot`. A chip or line with an `open` link opens it on click. Other agenda entries are read-only.
- **Phases:** your `phases`: multi-stage progress for deep research, pipelines, or builds (`label`, `steps` from 2 to 8, `current`, optional `progress` `0` to `1`, optional `detail`, `eta`, overlapping `badges` chips, and `action` pill with `open`).
- **Checklist:** your `checklist`: up to 8 task rows (`key`, `label`, `state`: `"pending"`, `"active"`, `"done"`, or `"failed"`, optional `tag` and `open`) with optional `heading` and `detail`.
- **Callout:** your `callout`: a recessed accent-bordered summary or artifact block (`eyebrow`, `title`, `text`, optional `badge`, `state`: `"calm"`, `"working"`, `"done"`, or `"alert"`, and `open`).
- **Bars:** your `bars`: an optional `heading` (`Top sellers`) and 1 to 6 rows of `label`, optional `detail`, `value`, optional `fill` bar (`0` to `1`), and optional `open` link.
- **Strip:** your `strip`: 2 to 30 rounded vertical pills (`cells`) for uptime history, streaks, build cadence, or activity intensity, with optional `label`, `value`, `start` and `end` edge labels, and `open` link.
- **Tiles:** your `tiles`, up to three to a line (four arrange as a balanced 2×2 grid), each a small label, a large value and a small note. For values the user glances at more than acts on.
- **Meters:** your `meters`: 1 to 6 quota or budget rows (`label`, `used` from `0` to `1`, optional `pending`, `value`, and optional `note`). The bar turns red from 80%.
- **Notes:** your `notes`: up to 8 compact bullet lines (`text`, optional `heading`, optional `open` link) for headlines, digests or highlights.
- **Pages:** your `pages`: 2 to 12 named views (`title`, optional `detail`, plus the card sections above) navigated with arrows or the mouse wheel, resetting to the first page on close. The card takes the size of the largest page, so the arrows stay put; keep pages close in size, or a short one shows empty space. Use `pages` instead of top-level card sections. A merged overview starts on page 1. The member’s own arrows are available on its detail view.
- **Heads-up:** your `notice`: a small calm card with your glyph, the name, a chip and one quiet line. It rises once for each `key`.

Hero comes first, then rows or agenda, then phases, then checklist, then callout, then bars, then strip, then tiles, then meters, then notes. A section with nothing in it is left out, so a card never shows an empty box. A widget or an `own` island with only a status shows its values on the card. A merged overview shows up to three rows, timed agenda lines, checklist items or bar rows per member. The arrows lead to the full lists and any member with its own pages. Large groups open directly on the first member.

## Islands follow their app

An island that belongs to an app shows only while that app runs. Claude Code belongs to Claude (`claude.exe`); a pushed island names its program with `app`. Widgets belong to no app and always show.

- It also stays while it has something live: a session still working, a prompt waiting. It never leaves while it needs the user.
- A click on it while it shows no item brings its app to the front: the window of its last session when the dock knows that session's process (an item's `focus`), otherwise the app's own window. The card opens instead when the app's window is hidden (closed to the tray) or when the island still needs connecting. On a merged island the click goes to the member under the pointer.
- "Keep when the app closes" in its gear panel, or ticking it under Show, keeps it on the dock with its app closed. Unticking it lets it follow its app again.
- It keeps its place in the row while hidden, so it comes back where the user put it.
- The dock learns that an app started from Windows' foreground event and that it ended from a wait on the process. It never polls the process list.

## Tones

A tone is the only way an island asks for colour. Each has one meaning, and no island may use a tone for anything else.

| Tone | Glass | Meaning | Held |
|---|---|---|---|
| Calm | Neutral | Everything else. Every widget you build stays Calm. | Always. |
| Attention | Yellow | The user must act before work can go on (a permission prompt, a question). Never for "new data". | Until answered. |
| Success | Green | A task the user started has finished. | 8 s, then Calm with the result still shown. |
| Alert | Red | Work is blocked or failed and cannot go on without a change (usage limit reached, compile errors, render failed). | Until it clears. |

A price going up is not green and a price going down is not red. Market moves, KPIs and other changing data stay Calm; a direction can show as a ▲ or ▼ in the text.

## Build an island

For an AI client (Claude Code, Codex) or a script asked to "show my render progress". You never draw and never touch a window. You post JSON to the dock's inbox; the dock checks it against the rules above, then draws, clips, ranks and animates it. Nothing to install, no change to the dock.

### Route

- `POST http://127.0.0.1:47821/island/<id>` with a JSON body. `<id>` is yours: up to 32 characters of `a-z`, `0-9` and `-`. Each post replaces the island's whole state.
- Everywhere else (settings, merges, `marbles-cli pick`) the island is named `island/<id>`.
- `POST /island/<id>/clear` removes the island.
- The reply is `ok` with status 200, or `{"error": "..."}` with the reason and status 400. The `marbles-cli` command prints the reason and exits 1 on a refusal.
- Post from a program (the `marbles-cli` command, curl, a script), not from a web page. The inbox answers 403 to any request whose `Host` or `Origin` is not this PC.

`marbles-cli.exe` sits beside `Marbles.exe`: in `%LOCALAPPDATA%\Marbles\current\` for an installed Marbles.

```powershell
marbles-cli send island/render '{"kind":"activity","title":"Blender","parts":[["glyph","spark"],["progress",0.4],["title","Shot 12"],["detail","40%"]]}'
marbles-cli send island/render '@render.json'
marbles-cli state
```

`marbles-cli state` shows what the dock is drawing. `source` is the island on screen, `items` are its rows, and `islands` lists every island on the taskbar. For agent sessions, `items` includes every page. Use `sections` for the current page and `card next` or `card prev` to change pages while the card is open.

A pushed activity or own island joins the taskbar by itself. A pushed widget waits until the user ticks it under "Show". When the user asked you for the widget, tick it for them: `marbles-cli pick show:island/<id>`. The pick toggles, as a click on the menu does, so run it only while `marbles-cli state` does not list the island under `islands`; a second run hides it again. It prints the dock's state, like `marbles-cli state`. The tick stays after the dock restarts.

A new island joins the group before the tray when that stretch has room for every island's text. Otherwise it lands in the nearest stretch that has room, beside the group there without moving it, and stays (`placed` turns true). Only when no stretch has room do they all go round, the user's own islands too, and a text that grows later can still crowd a stretch. Check `marbles-cli state` after your island arrives: if any island shows `"round": true`, tell the user, and offer to shorten your island's text or to move it with `marbles-cli move island/<id> <x>` (`bars` lists the free stretches). Never move the user's own islands.

### Apps that cannot run commands

An AI app that cannot run commands, such as a chat in the Claude Desktop app, reaches the dock through `marbles-cli mcp`: a local MCP server over stdin and stdout, held to the same rules as the inbox. `marbles-cli setup`, or Connect Claude Desktop on the Claude marble's card, adds it to Claude Desktop, which picks it up once it is quit and opened again. Its tools:

| Tool | What it does |
|---|---|
| `read_guide` | Returns this guide, or the section under one heading. |
| `show_island` | Posts a body to `/island/<id>`, and ticks a widget under "Show" while it is not on the taskbar. |
| `save_package` | Writes a package and, optionally, its refresh script, then checks it as `marbles-cli send package/<id> '{}'` does. A refused package leaves the packages folder as it was. A `.ps1` is saved with a byte order mark. |
| `remove_island` | Clears `/island/<id>` and deletes its package file; its script stays. |
| `island_settings` | Reads an island's settings, or changes them first. |
| `get_state` | What `marbles-cli state` prints. |

### Body

| Field | What it is |
|---|---|
| `kind` | `activity` (a task with a start and an end), `own` (can need the user) or `widget` (a calm value). |
| `title` | The island's name, shown in the card header and the tray menu. |
| `summary` | Optional. One line under the island's name in Marbles Settings, up to 120 characters. |
| `app` | Optional. The program the island belongs to, as its file name: `"blender.exe"`. The island then shows only while that program runs, unless it has a live item or the user keeps it (see "Islands follow their app"). Up to 64 characters of letters, digits, `.`, `_` and `-`, ending in `.exe`. |
| `accent` | Optional glyph colour on calm glass, `"#rrggbb"`. It also colours the hero's badge and chart, so never pick a tone's yellow, green or red: a number going up is not a success. |
| `icon` | Optional. The island's own flat icon, such as your app's logo: the `d` text of an SVG path, up to 8,192 characters. Show it with `["glyph", "icon"]`. See "Your own icon" below. |
| `tone`, `parts` | The island's status. `tone` is `calm` (the default), `attention`, `success` or `alert`. |
| `items` | Several things at once, for an `own` or `activity` island. Each item has `key` (letters, digits, `-`, `_`, `.`, unique), `name` (the card row), `tone`, `parts`, and optionally `activity` (the row's second line) and `open` (an `https://` link) or `focus` (a process id to bring forward). |
| `hero` | Optional, for any kind. One featured KPI on the card: `value` (`"$4,486"`), optionally `note` (`"68 orders today"`), `badge` (`"+21.6%"`), `series` (2 to 16 non-negative numbers), `style` (`"bars"` default, or `"line"` for a smooth curve, requiring `series`), and `open` (an `https://` link). |
| `agenda` | Optional. Lines at a time of day, shown on the card as an agenda under any rows. Each line has `key` (unique), `when` (the time column, up to 18 characters: `"14:00"`, `"all day"`), `name`, and optionally `note` (the right column: `"Room 4"`, `"in 12m"`), `hot` (`true` turns the note bold, for something about to start), `all_day` (`true` shows it as a chip at the top: a holiday, a trip), `start` and `end` (times with their offset, `"2026-12-08T15:00:00-03:00"`, which put it in the strip of the next 3 hours) and `open` (an `https://` link). |
| `phases` | Optional, for any kind. Multi-stage progress bar with `label`, `steps` (2 to 8), `current` (0 to `steps`), optional `progress` (`0` to `1`), optional `detail`, `eta`, `badges` (up to 10 `{ label, color? }` chips), `action` (button label, requiring `open`), and `open` (`https://` link). |
| `checklist` | Optional, for any kind. Task checklist with optional `heading`, `detail`, and `items` (1 to 8 objects with unique `key`, `label`, optional `state`: `"pending"`, `"active"`, `"done"`, or `"failed"`, optional `tag`, and optional `open`). |
| `callout` | Optional, for any kind. Accent-bordered summary or artifact card with optional `eyebrow`, `title` (up to 120 chars), `text` (up to 240 chars), `badge`, `state` (`"calm"`, `"working"`, `"done"`, or `"alert"`), and `open` (`https://` link). |
| `bars` | Optional, for any kind. Ranked breakdown or quota list: optional `heading` (up to 40 characters) and `rows` (1 to 6 objects with unique `key`, `label`, `value`, and optionally `detail`, `fill` from `0` to `1`, and `open`). |
| `strip` | Optional, for any kind. Compact pill strip for uptime, streaks, build history, or activity intensity: `cells` (2 to 30 values: numbers `0` to `1` on any kind, or `"empty"`, `"calm"`, `"success"`, `"attention"`, `"alert"` on `own` or `activity` only), optionally `label` and `value` (up to 40 characters), `start` and `end` edge labels (up to 24 characters), and `open` (`https://` link). |
| `tiles` | Optional, for any kind. Values shown on the card as tiles, up to three to a line (four form a 2×2 grid), after any rows, agenda, bars or strip. Each tile has `key` (unique), `label` (the small line on top: `"shop.example.com"`), `value` (the large one: `"1,284"`), and optionally `note` (the small line under it: `"today ▲ 12.5%"`), `tone` and `open` (an `https://` link a click opens). On an `own` island, `tone` marks the tile that needs the user: `attention` (the user must act) or `alert` (something is down or failed) puts that tone's dot in the tile's corner and tints the tile, so the card shows which one it is. Leave it out, or send `calm`, for the rest. |
| `meters` | Optional, for any kind. 1 to 6 limit or budget rows: `label`, `used` (`0` to `1`), optional `pending` (`0` to `1`, with `used + pending <= 1`), `value` (`"62%"`), and optionally `note` (`"resets 14:15"`). The bar turns red from `0.8`. |
| `notes` | Optional, for any kind. Up to 8 bullet lines on the card: each has unique `key`, `text`, and optionally `heading` (`true` for a section heading) and `open` (an `https://` link). |
| `pages` | Optional, for any kind. 2 to 12 named views (`title` and optional `detail` up to 40 characters, plus at least one card section: `hero`, `agenda`, `phases`, `checklist`, `callout`, `bars`, `strip`, `tiles`, `meters` or `notes`). Cannot be combined with top-level card sections. |
| `notice` | Optional. One heads-up: the card rises by itself once to say something is about to start. It has `key`, `name`, `chip` (up to 18 characters: `"in 2 min"`), `text` (one quiet line) and optionally `open` (an `https://` link). It takes no tone. |
| `fields` | Optional. Settings the user changes under the island's gear. See "Settings for your island" below. |
| `fresh_for` | Optional. How many minutes the value stays true, from 0.1 to 10080 (a week): `90` for a job that runs every hour and may run a little late. Once that long has passed since the last post or file write the dock took, the island shows as old: its marble dims to half strength and its card adds "Not updated since 14:00". It stays calm, with no colour and no pulse. The next post or write the dock takes brings it back. Leave it out for a value that never goes old. |
| `show_for` | Optional. How many minutes the island stays on the dock after each post or file write the dock takes, from 0.1 to 10080 (a week): `10` puts an hourly visitors count on the taskbar for ten minutes after each check. When the time is up the island slides off the taskbar and rests, keeping its place; the next post or write slides it back in. Send `"seen"` instead of a number to keep it there until the user has seen it: once its card has risen and closed, it rests until the next post or write, also after the dock restarts. Such an island needs something on its card: `items`, `tiles`, `agenda`, `hero`, `phases`, `checklist`, `callout`, `bars`, `strip`, `meters`, `notes` or `pages`. It stays while it has a live item or needs the user, and the user can keep it with "Keep between updates". Leave it out for an island that stays. |

A part is a list: `["glyph", "spark"]` (or `"star"`, `"check"`, `"clock"`, `"calendar"`, `"chart"`, `"music"`, `"mic"`, `"cpu"`, or `"icon"` for the island's own icon), `["usage", 0.62]`, `["progress", 0.4]`, `["title", "Shot 12"]`, `["detail", "40%"]`, `["beacon"]`, `["divider"]`.

### Pick a card shape

| If the user asks for | Use `kind` | Card sections |
|---|---|---|
| Sales, MRR, traffic, or a KPI with top items or a trend | `widget` | `hero` (`series` + `style: "line"` or `"bars"` + `badge`) + `bars` |
| Quotas, API spend, budgets, or capacity limits | `widget` | `meters` (+ optional `hero`) |
| Uptime history, streaks, habits, or build cadence | `widget` or `own` | `strip` (numbers `0..1` on `widget`, tones on `own`) |
| Multi-period or multi-entity views (Today / 7d, Site A / Site B) | `widget` | `pages` |
| Side-by-side numbers (sites, prices, rates, service health) | `widget` | `tiles` (prefer 2, 3, 4 or 6) |
| Headlines, feeds, digests or recent highlights | `widget` | `notes` (or `agenda` when timed) |
| Timed events, shifts or upcoming starts | `widget` | `agenda` (+ optional `notice`) |
| Multi-stage research, builds or pipelines | `activity` or `own` | `phases` + `checklist` + `callout` |
| Something that can need attention or fail (CI, uptime, deploys) | `own` | `items`, `tiles` (with `tone`), `checklist`, or `strip` (with tone cells) |
| A running job with a start and an end (render, build, export) | `activity` | `parts` (with `progress`) or `items` |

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

A widget: calm values, no items. `hero` and `bars` carry a live headline, sparkline and ranked breakdown to the card (while `tiles` carry side-by-side figures).

```json
{ "kind": "widget", "title": "Website sales", "accent": "#64D2FF",
  "parts": [["glyph", "chart"], ["detail", "Sales"], ["title", "$4,486"]],
  "hero": { "value": "$4,486", "note": "68 orders today", "badge": "+21.6%",
            "series": [36, 52, 44, 68, 58, 76, 70, 96], "open": "https://shop.example.com/stats" },
  "bars": { "heading": "Top sellers",
            "rows": [
              { "key": "mat", "label": "Studio Desk Mat · Sand", "detail": "27 sold", "value": "$1,620", "fill": 0.92,
                "open": "https://shop.example.com/mat" },
              { "key": "caps", "label": "Aluminum Keycap Set", "detail": "20 sold", "value": "$1,340", "fill": 0.76,
                "open": "https://shop.example.com/caps" },
              { "key": "usb", "label": "Braided USB-C Cable", "detail": "14 sold", "value": "$490", "fill": 0.34,
                "open": "https://shop.example.com/usb" } ] } }
```

Clicking `hero`, `phases`, any `checklist` item, `callout`, any `bars` row, `strip`, any `tile`, any `agenda` line, or any `note` opens its own `open` link and closes the card; items without `open` stay static.

An activity with multi-stage `phases`, a `checklist`, and an artifact `callout`:

```json
{ "kind": "activity", "title": "Deep research", "accent": "#30D158",
  "parts": [["glyph", "spark"], ["progress", 0.65], ["title", "EV batteries"], ["detail", "16 sources"]],
  "phases": { "label": "Reading 12 pages", "detail": "16 sources", "eta": "~4m left",
              "steps": 4, "current": 1, "progress": 0.65,
              "badges": [{ "label": "V", "color": "#30D158" }, { "label": "A", "color": "#FF9F0A" }],
              "action": "Open report ›", "open": "https://research.example.com/ev" },
  "checklist": { "heading": "Steps", "detail": "1/3",
                 "items": [
                   { "key": "search", "label": "Gather primary sources", "state": "done" },
                   { "key": "read", "label": "Compare recycling yields", "state": "active", "tag": "16 docs" },
                   { "key": "write", "label": "Draft summary report", "state": "pending" } ] },
  "callout": { "eyebrow": "Writing artifact", "title": "EV Battery Report", "state": "working" } }
```

A widget with uptime/activity history and quota meters: `strip` shows 14 days at a glance and `meters` warn at 80%.

```json
{ "kind": "widget", "title": "API usage", "accent": "#4F8CFF",
  "parts": [["glyph", "chart"], ["usage", 0.42], ["title", "$42 / $100"]],
  "strip": { "label": "Last 14 days", "value": "99.9%", "start": "14d ago", "end": "today",
             "cells": [0.2, 0.35, 0.5, 0.4, 0.8, 0.65, 0.45, 0.3, 0.55, 0.7, 0.9, 0.6, 0.4, 0.42],
             "open": "https://console.example.com/usage" },
  "meters": [
    { "label": "Monthly budget", "used": 0.42, "value": "42%", "note": "$58 left" },
    { "label": "Rate burst", "used": 0.84, "value": "84%", "note": "resets 10m" } ] }
```

A multi-page widget: `pages` lets the user switch between periods or accounts with the header arrows or scroll wheel.

```json
{ "kind": "widget", "title": "Traffic", "accent": "#5E5CE6",
  "parts": [["glyph", "chart"], ["title", "1,420"], ["detail", "today"]],
  "pages": [
    { "title": "Today", "detail": "Live",
      "hero": { "value": "1,420", "note": "38 active now", "badge": "+12%", "style": "line", "series": [24, 30, 28, 42, 39, 54, 62] },
      "tiles": [{ "key": "bounce", "label": "Bounce", "value": "34%" }, { "key": "conv", "label": "Signup", "value": "4.8%" }] },
    { "title": "7 days", "detail": "Weekly",
      "hero": { "value": "9,840", "badge": "+8%", "series": [1100, 1250, 1380, 1410, 1320, 1510, 1870] } } ] }
```

A widget with side-by-side sites: a divider splits the capsule and tiles carry the rest to its card.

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
      "start": "2026-12-08T09:00:00-03:00", "end": "2026-12-08T13:00:00-03:00",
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
- A job that only fetches and rewrites a package on a timer needs no scheduled task: name its script in the package's `refresh` (below), and the dock runs it while the island is on the dock and no app runs fullscreen, in front or behind.
- Apart from `refresh`, the dock never starts your program. A watcher that must run whenever the user is signed in needs the user's own Startup shortcut; say so to the user rather than adding one unasked.
- The dock keeps a pushed island only while it runs. After the dock restarts, the island is gone until your next post. A package is loaded again at every start.

### Packages

A package is an island kept as a file. Write the file and the island shows; write it again and it changes; delete it and the island leaves. It is back after the dock restarts, with no program of yours running.

- The file is `<id>.json` in the dock's `packages` folder: `%LOCALAPPDATA%\Marbles\data\packages\` for an installed Marbles. Marbles Settings, Browse has "Open packages folder", and `marbles-cli state` gives it as `packages_folder`. The file name is the island's id, so `visitors.json` is `island/visitors`: `a-z`, `0-9` and `-` only.
- It holds the body fields above, and optionally `version`, `author` and `refresh` (below). `kind` is `widget` when left out. An `id` field may be left out; when given it must match the file name.
- The dock watches the folder and checks each file as it checks a post. A file it refuses (bad JSON, a broken rule) leaves the island as it was, and the log ("Open log" in Marbles Settings) says why.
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
- It runs only while the dock runs, the island is on the dock, no app runs fullscreen on any screen, in front or behind, and the PC is not locked. In economy mode (a fullscreen app still runs behind other windows), the right-click menu's "Refresh now" runs a due script once. Runs missed while the PC slept, a game ran or the dock was closed make up one run when that ends, not one per missed interval. At the dock's start the first run counts from the package file's last write.
- One script runs at a time, with no window, at below-normal priority, in Windows' efficiency mode and held to 10% of the processor. A run longer than 2 minutes is stopped, along with anything it started. When the dock quits, a running script stops too.
- A run that fails (an exit code other than 0, or a missing file) waits twice as long before the next try each time, up to a day, and the island's card says what failed.
- The script starts in its own folder and gets the island's name in `MARBLES_ISLAND` (`visitors` for `island/visitors`), so one script can serve several islands. What it prints goes to `refresh\<name>.log` beside the dock's `packages` folder, replaced at each run.
- A key or password the script needs stays out of the package, the script and what the script prints. Ask the user to save it once, encrypted by Windows for their account only: `Read-Host -AsSecureString | ConvertFrom-SecureString | Set-Content "$env:LOCALAPPDATA\Marbles\data\packages\visitors.key"`. The script reads it with `[Net.NetworkCredential]::new('', (Get-Content visitors.key | ConvertTo-SecureString)).Password`. A copy of the file is useless on another PC or account.
- The script writes the package as any job would and ends with `marbles-cli send package/<id> '{}'`. Writing the same `refresh` back keeps the user's yes and interval.

### Rules the dock enforces

The dock refuses a post that breaks one of these and says which:

1. At most four parts, or four between each divider, and at most five dividers with parts on both sides. The first part is a glyph, usage or progress; a glyph only comes first; one meter, one title and one detail per segment.
2. Meters are fractions from 0 to 1: 0.4 for 40%.
3. Tones by kind: a widget is always calm; an activity is calm, success or alert; an own island may use all four. A beacon only with attention. A tile's `tone` is `calm`, `attention` or `alert`, and only an own island's tiles may be anything but calm. A `strip` on a widget accepts only numbers from `0` to `1`; string cell states (`"empty"`, `"calm"`, `"success"`, `"attention"`, `"alert"`) require `own` or `activity`. A `widget`'s `checklist` cannot use `"failed"`, and its `callout` takes only `"calm"`.
4. A widget shows its value in `parts` and has no `items`; put more on its card with `hero`, `phases`, `checklist`, `callout`, `bars`, `strip`, `tiles`, `meters`, `agenda`, `notes` or `pages`. An activity sends `parts` or `items`, not both. `pages` cannot be combined with top-level card sections.
5. `open` takes only `https://` or `http://` links; `focus` takes a process id; never both. Hero, phases, checklist items, callout, bar rows, strip, agenda lines, tiles, notes and the notice take `open` only.
6. Unknown fields are refused, so a typo shows up at once. At most 32 items, 32 agenda lines and 6 tiles per island, and 16 pushed islands. Also at most 6 rows in `bars` (heading up to 40 characters, `fill` from 0 to 1), 6 rows in `meters` (`used` from 0 to 1, `label` and `value` required, optional `note`), `strip` with 2 to 30 `cells` (`label`/`value` up to 40 characters, `start`/`end` up to 24), 8 lines in `notes`, 2 to 16 non-negative numbers in `hero.series` (`style` `"bars"` or `"line"`, requiring `series`), and 2 to 12 `pages` (`title`/`detail` up to 40 characters, each with at least one card section). In addition, `phases` takes 2 to 8 `steps`, `current` from `0` to `steps`, up to 10 `badges`, and `action` requires `open`; `checklist` holds 1 to 8 `items` with unique keys (`tag` up to 16 characters); `callout` requires `title` (up to 120 characters) or `text` (up to 240 characters); and `meters` optional `pending` requires `used + pending <= 1`. Keys and choice values are at most 64 characters of letters, digits, `-`, `_` and `.`. Tile keys are unique; a tile's label, value and note are at most 120 characters.
7. At most 8 settings fields, each a `toggle`, `pick`, `link` or `links` with a unique key and a label of up to 40 characters. A pick has 1 to 40 choices with unique values. A `default` must be a value the field accepts.
8. An `icon` is SVG path text of at most 8,192 characters that starts with `M` and uses only the path commands `M L H V C S Q T A Z`. `["glyph", "icon"]` needs the island to have an `icon`.
9. A heads-up is calm: `notice` is one object and takes no `tone`, so it never tints or pulses. Agenda keys are unique; `when` and a notice's `chip` are at most 18 characters; names, notes and the notice's `text` at most 120. An agenda line's `start` and `end` come together, `end` after `start`, and an `all_day` line takes neither.
10. `fresh_for` and `show_for` are numbers of minutes from 0.1 to 10080 (a week). `show_for` may be `"seen"` instead, and then the island needs `items`, `tiles`, `agenda`, `hero`, `phases`, `checklist`, `callout`, `bars`, `strip`, `meters`, `notes` or `pages`.
11. `refresh` belongs in a package file only. Its `script` is a `.ps1`, `.cmd`, `.bat` or `.exe` file and its `every` a whole number of minutes from 5 to 10080; it takes no other field.

### What the dock does for you

- Clips text: 18 characters on the island, 32 for a card row's name or an agenda line's name, 22 for an agenda line's note and for each line of a tile, 56 for a row's second line or a heads-up's line. Send the full text.
- Shows six agenda lines per page, counting all-day chips, and the next 3 hours as a strip. Lists of items also get six rows per page. Arrows and the mouse wheel take the user through long lists. The dock holds a heads-up for 7 s or while the pointer is on it.
- Fits your icon to the glyph box and colours it with your accent or the tone's ink.
- Merges posts that come faster than once a second; the island shows the latest.
- Watches `fresh_for` and `show_for` for you: it wakes once, when the value goes old or the island's time is up, and draws nothing while the dock is hidden. Your job only has to keep writing.
- Holds `success` for 8 s, then shows it calm with the result. A finished activity item (success or alert) leaves when it is opened or after 30 minutes, and a `success` item also leaves when a card that showed it closes; an activity with nothing left leaves the dock.
- Layout: every island the user shows sits beside the others in the taskbar gap, in the order they were added. A pushed activity or own island joins the row by itself when it arrives and leaves with it; a pushed widget waits until the user picks it under "Show". When the row is wider than the gap, every island drops to its first part.
- Merges: every island, pushed ones too, can be dropped on another, so the user can merge yours with the world clock or with Claude Code. Your `fields` show behind the island's gear, an island with `app` also gets "Keep when the app closes" there, and one with `show_for` "Keep between updates".
- Prompts with answer buttons are not open to pushed islands; an attention row opens its link instead. An AI agent gets them through its own route: see "Connect an AI agent".
- The player section is not open to pushed islands either: the dock never calls your program back, so it could not hand you a press. A player of your own needs nothing from the dock: any app that talks to Windows' media controls already shows in Now playing.
- Switches on the card, like the Hardware marble's Keep PC awake, are not open to pushed islands for the same reason. A setting of yours belongs behind the gear as a `toggle` field.

## Connect an AI agent

For an AI client asked to "connect OpenCode to Marbles", or Aider, Gemini CLI or any other AI agent. Marbles builds Claude Code, Codex and Antigravity itself. You connect the rest: read the tool's docs, find what it tells the outside world, and write a small adapter that posts its events to the dock. The tool's marble then works like the Claude Code marble: working, the current step, done, questions with answer buttons, usage. Nothing changes in the dock.

### What the tool gets

What the marble can do depends on what the tool exposes. Look for the richest of these in the tool's docs:

| The tool has | The marble shows |
|---|---|
| Hooks that can wait for an answer, or a plugin that can answer the tool's prompts | All of the below, plus answer buttons on the card. The tool waits for the user's click. |
| Lifecycle hooks or plugin events | Working, the current step and plan, done, a closing question, failed, and "needs you" when it asks. |
| Logs or a status line only | Working, done and usage, from a watcher that reads them. |
| A usage file or endpoint | Its limits as meters on the card, and on the resting marble. |

Tell the user which level the tool reached and what it leaves out. Never promise answer buttons the tool can't give.

### Agent route

- `POST http://127.0.0.1:47821/agent/event` with one JSON object per event. The reply is `ok`, or `{"error": "..."}` with status 400 and the reason. An empty reply means the user's Marbles is older than this route and drops the event: tell the user to update Marbles.
- The first event of a `tool` adds its marble, `agent/<tool>`: lower case, a `-` between words, so `"OpenCode"` is `agent/opencode`. At most 8 connected agents.
- A connected agent comes back after the dock restarts, with its sessions.
- The dock cuts `title` at 80 characters, `step`, a plan step and a job's label at 120, `error` at 60 and a button label at 40. It keeps `message`, `question` and `code` whole, and the card shows what fits. Send the full text.

| Field | What it is |
|---|---|
| `tool` | Required. The agent's name as the user knows it, up to 32 characters: `"OpenCode"`. |
| `session` | The tool's own id for the conversation, up to 128 characters. Every field below needs it, except `usage`, `app`, `icon` and `accent`. |
| `state` | `working`, `waiting`, `done`, `failed` or `cancelled`. See "What each state does". |
| `title` | The conversation's name. Without it the row shows the folder of `cwd`. |
| `cwd` | The folder the agent works in. |
| `step` | What it does now, in plain words: `"Running npm test"`. Shown while it works, on the card, and on the marble when "Show the current step" is on. |
| `plan` | Its to-do list, up to 20 steps of `{"text": "Write the fix", "status": "working"}`, each `pending`, `working` or `done`. The card shows `2/3 · Write the fix`. |
| `message` | With `done`: the agent's last reply. When its last line ends in `?`, that line becomes the closing question and the marble waits for the user. |
| `question` | With `waiting`: what the agent asks. Optionally `code` (a command it wants to run) and `options` (up to 4 button labels). |
| `questions` | With `waiting`, in place of `question`: up to 4 `{"question", "options", "multi"}`, each with up to 4 options, asked one after the other. `"multi": true` lets the user pick several. |
| `hold` | With `waiting` and `options` or `questions`: `true` keeps the request open until the user clicks. See "Answers". |
| `agent` | The id of a subagent that asks, so its question and the main agent's don't clear each other. |
| `error` | With `failed`: a short reason, shown in red. |
| `background` | Jobs still running after the turn ended: up to 8 `{"id", "label"}`. Send the whole list each time; a job left out has ended. While one runs, `done` keeps the marble busy, "in background". |
| `usage` | Its limits: up to 4 `{"window": 300, "percent": 62, "resets": 1798761600}`, with `window` in minutes (`300` is 5 hours, `10080` a week) and `resets` in Unix seconds. A tool that reports only tokens or cost sends no `usage`. |
| `pid` | The tool's process id. The row leaves when that process ends, and a click brings its window forward. Leave it out when that process has no window, such as a background server. |
| `open` | An `https://` link a click on the row opens, in place of `pid`. |
| `app` | The program the user keeps open while working with the tool, as for islands. The marble shows only while it runs, and Marbles can tell when it stops reporting. Leave it out when the tool's program exits after each turn or leaves a background server running: the marble then stays on the taskbar and never says it stopped reporting. |
| `icon`, `accent` | The tool's logo as SVG path text, and its colour, as for islands (see "Your own icon"). |

```json
{"tool": "OpenCode", "session": "ses_42", "state": "working", "cwd": "D:\\work\\shop", "step": "Running npm test"}
```

```json
{"tool": "OpenCode", "session": "ses_42", "state": "waiting", "question": "Run this command?", "code": "npm publish", "options": ["Allow", "Deny"], "hold": true}
```

```json
{"tool": "OpenCode", "session": "ses_42", "state": "done", "message": "The tests pass.\n\nShall I publish it?"}
```

```json
{"tool": "OpenCode", "usage": [{"window": 300, "percent": 62, "resets": 1798761600}]}
```

### What each state does

- `working`: the first after a `done` starts a new turn and its timer, and the ones after keep it going. A `working` from the agent that was asking means the user answered in the tool, so its question leaves the card.
- `waiting`: the marble turns yellow, "needs you". Without a question, a click opens the tool.
- `done` shows green for 8 s, then "done in 4m 12s" for 30 minutes or until the user has seen it. A final question in `message` shows a yellow "follow-up". Opening the chat or choosing Dismiss clears the question without sending an answer. Once shown on the card, it also clears 30 minutes after the turn ended.
- `failed` shows red with `error` until the user opens or dismisses it, or the next turn starts.
- `cancelled`: the user stopped the turn, or the tool dropped it. The row leaves quietly.

### Answers

Use `waiting` for a decision that blocks work. It takes priority over follow-ups and has no Dismiss button. For a row marked `dismissible` in `marbles-cli state`, `marbles-cli press "<key>" dismiss` clears only that row.

With `hold`, the dock answers your request only once the user clicks, or after 10 minutes. Set the tool's own hook timeout to at least 600 seconds.

- For `options`: `{"answer": "Allow", "index": 0}`.
- For `questions`: `{"answer": "Ship it", "answers": [{"question": "Ship tonight?", "picked": ["Ship it"]}, {"question": "Which platforms?", "picked": ["Windows", "Linux"]}]}`. `answer` is the first pick of the first question.
- An empty reply means the user answered in the tool, or nobody answered: let the tool ask in its own way.

A question the buttons can't answer, such as one that wants typed text, goes as `question` without `options` or `hold`: the card shows it, and the user answers in the tool. Send a form the same way when any of its questions wants typed text.

Hand the answer back the way the tool takes it: print exactly what its hook expects, or pass it to the reply call its plugin gets.

### Write the adapter

1. Read the tool's current docs for hooks, plugins, events, logs and usage files. Pick the richest level from "What the tool gets".
2. Write the adapter beside the tool's own config: a hook entry that runs a script, a plugin, or a watcher script the dock runs through a package's `refresh`. On Windows, Windows PowerShell 5.1 is always there; `Invoke-RestMethod` posts the event.
3. Back up every file of the tool's that you change, as `<file>.bak-marbles`, and tell the user where it is.
4. Fail quietly: post with a short timeout (5 s, or 600 s with `hold`), and when the post fails, exit 0 and change nothing, so the tool works as before while Marbles is closed.
5. Post one event by hand: the reply must be `ok`. Then run one real turn of the tool. When its scripted mode answers its own prompts (many refuse every permission there), run the turn through the tool's window or its API, so the buttons can show. `marbles-cli state` lists `agent/<tool>`, and each level you claimed shows. Then tell the user what the marble shows, what it leaves out, and where the adapter lives.

```powershell
$event = @{ tool = 'OpenCode'; session = $id; state = 'working'; step = 'Running npm test' } | ConvertTo-Json -Compress
try { Invoke-RestMethod http://127.0.0.1:47821/agent/event -Method Post -ContentType 'application/json' -Body ([Text.Encoding]::UTF8.GetBytes($event)) -TimeoutSec 5 } catch { exit 0 }
```

### Stopped reporting

A tool's hooks change between versions. When the tool's `app` runs and nothing has reached its marble for 2 hours, the marble says "Stopped reporting", and its card offers "Fix it", which copies a prompt for the user's AI. If that prompt reaches you: check the adapter against the tool's current docs and version, fix it, and run one real turn to confirm.

### Remove the adapter

Disconnect in a marble's gear, `marbles-cli disconnect` and uninstalling Marbles take out only what Marbles itself added to Claude Code, Claude Desktop and Antigravity. An adapter you wrote stays. When the user asks to disconnect the tool or to remove Marbles, delete the adapter and put back the tool's settings from your `.bak-marbles` backup, keeping any change the user made since.
