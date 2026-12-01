# Island Guidelines

Version 0, started 2026-12-01. These are the rules every island follows. An integration (Claude Code, Unity, a calendar, a sales dashboard) never draws its own pixels. It hands the dock a **status** built from the parts below, and the dock decides colour, type, motion and placement. That is how islands from different authors still look like one product.

The rules grow as we build. A new integration either fits them, or the rule changes here first and then the code follows. To ask for a new island ("show my render progress"), find its kind, its presentation and its parts below; the rest is decided.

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
