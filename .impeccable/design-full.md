---
name: Marbles
description: Flat marbles in the taskbar's own colour, in the empty gap of the stock Windows 11 taskbar, that rise into cards when something needs you.
colors:
  ink: "rgba(255,255,255,0.95)"
  ink-secondary: "rgba(235,235,245,0.74)"
  ink-tertiary: "rgba(235,235,245,0.64)"
  fill-quiet: "rgba(0,0,0,0.35)"
  fill-raised: "rgba(255,255,255,0.15)"
  ring-track: "rgba(255,255,255,0.20)"
  hairline: "rgba(255,255,255,0.10)"
  platter: "rgba(0,0,0,0.32)"
  platter-ghost: "rgba(255,255,255,0.10)"
  platter-ghost-hover: "rgba(255,255,255,0.17)"
  marble: "#323232"
  marble-light: "#FAFAFA"
  tint-wait: "#FFD45C"
  tint-done: "#30D158"
  tint-block: "#D12A36"
  ink-on-light: "rgba(15,20,28,0.92)"
  ink-on-light-secondary: "rgba(15,20,28,0.70)"
  ink-on-light-tertiary: "rgba(15,20,28,0.62)"
  ink-on-red-secondary: "rgba(255,255,255,0.88)"
  waiting-amber: "#FFD45C"
  limit-red: "#FF6961"
  finished-green: "#30D158"
  finished-green-tint: "rgba(50,215,75,0.16)"
  claude-terracotta: "#D97757"
  solid-white: "#FFFFFF"
  solid-white-hover: "#E6E6EB"
  on-solid: "rgba(24,16,4,0.92)"
typography:
  strip:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "20px"
    fontFeature: "tnum"
  strip-value:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 600
    lineHeight: "20px"
    fontFeature: "tnum"
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "22px"
    fontWeight: 600
    lineHeight: "30px"
    letterSpacing: "0em"
    fontFeature: "tnum"
  title-large:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 600
    lineHeight: "22px"
  title:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 600
    lineHeight: "20px"
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "16px"
    fontFeature: "tnum"
  mono:
    fontFamily: "Cascadia Mono"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: "18px"
rounded:
  track: "2.5px"
  command: "10px"
  chip: "12px"
  button: "15px"
  stem: "16px"
  head: "22px"
spacing:
  inline-tight: "7px"
  row: "8px"
  island-gap: "12px"
  section: "8px"
  stem-pad: "14px"
  card-pad-y: "16px"
  card-pad-x: "18px"
components:
  island-stem:
    backgroundColor: "{colors.marble}"
    textColor: "{colors.ink}"
    typography: "{typography.strip}"
    rounded: "{rounded.stem}"
    padding: "0 14px"
    height: "32px"
  island-head:
    backgroundColor: "{colors.marble}"
    textColor: "{colors.ink}"
    rounded: "{rounded.head}"
    padding: "16px 18px"
  chip-waiting:
    backgroundColor: "{colors.platter}"
    textColor: "{colors.waiting-amber}"
    typography: "{typography.strip-value}"
    rounded: "{rounded.chip}"
    padding: "4px 10px"
    height: "24px"
  chip-neutral:
    backgroundColor: "{colors.platter}"
    textColor: "{colors.ink}"
    typography: "{typography.strip-value}"
    rounded: "{rounded.chip}"
    padding: "4px 10px"
    height: "24px"
  button-solid:
    backgroundColor: "{colors.solid-white}"
    textColor: "{colors.on-solid}"
    typography: "{typography.strip-value}"
    rounded: "{rounded.button}"
    padding: "0 15px"
    height: "30px"
  button-solid-hover:
    backgroundColor: "{colors.solid-white-hover}"
  button-ghost:
    backgroundColor: "{colors.platter-ghost}"
    textColor: "{colors.ink}"
    typography: "{typography.strip-value}"
    rounded: "{rounded.button}"
    padding: "0 15px"
    height: "30px"
  button-ghost-hover:
    backgroundColor: "{colors.platter-ghost-hover}"
  command:
    backgroundColor: "{colors.fill-quiet}"
    textColor: "{colors.ink}"
    typography: "{typography.mono}"
    rounded: "{rounded.command}"
    padding: "6px 10px"
  result-pill:
    backgroundColor: "{colors.marble}"
    textColor: "{colors.ink}"
    typography: "{typography.title-large}"
    rounded: "{rounded.head}"
    padding: "0 22px"
    height: "64px"
  usage-track:
    backgroundColor: "{colors.fill-raised}"
    rounded: "{rounded.track}"
    height: "5px"
---

# Design System: Marbles

Recorded from the native build in `spike/src`. The code is the source of truth; the constants named here say where each value lives. On 2026-12-03 the look moved from Liquid Glass to the flat marbles of the homepage's taskbar example (`.mb` in `server/src/guide.ts`). The motion mock `mock/index.html` still draws the old glass and is history. All sizes are logical px at 100% scale; the build multiplies them by the monitor's DPI scale. Springs are given as (response s, damping ratio) and solved analytically as exact damped harmonic oscillators with scale-aware settling (`Spring` in `morph.rs`).

**Tempo.** Spring responses and the cues scheduled in `morph.rs` are authored values. The build multiplies them by one constant, `TEMPO` = 0.72 (`morph.rs`, `glass.rs`), so a 0.36 s response plays as 0.26 s and a 230 ms cue fires at 166 ms. Timers in `main.rs` and key-frame fades are wall clock and are not scaled.

## Overview

**Creative North Star: "The Island in the Gap"**

Islands are flat marbles in the empty stretches of the stock Windows 11 taskbar. They are glanced at, not operated: each one shows a single line of state in a 32 px capsule. When something needs the user, the island's head rises out of the capsule as one continuous shape (a signed-distance smooth union), opens into a card, and sinks back into the capsule when answered or when its time is up. Nothing around the islands is restyled: the taskbar, its icons, the tray and the desktop stay exactly as Windows draws them.

At rest a marble is one solid colour taken from the taskbar, the way Windows picks its own accent shades: a step lighter than a plain dark bar, a deeper shade of an accent-coloured bar, a step whiter than a light bar. It stands apart from the bar without looking pasted on, and holds 7:1 for its text. A faint sheen at its top and a 1 px light line along its top edge give it the homepage's flat, lit-from-above look.

When an island needs the user, its marble takes a state colour instead: yellow while it waits on you, green for 8 s when a task finishes, red while work is blocked. The colour fills the capsule and fades out at the taskbar's top edge; under a risen card a soft glow of it rises around the neck. The card itself stays the marble's colour.

The world is quiet by default. Text at two strengths on the marble (white on dark marbles, near-black on light ones), Segoe UI Variable with tabular figures, and colour only when it carries state. Every change of size or position is a spring; every content swap is a fade. Motion explains state changes and never decorates a resting state: an idle island does not move.

The stage in the mock's captures (the beach wallpaper, the blue taskbar fill `#1F528C`, the `mock/assets/taskbar.png` screenshot of the founder's taskbar, the tray clock imitation and the mock control panel) is the founder's own desktop, used to judge the islands at 1:1. None of it is product art or a shippable asset.

**Key Characteristics:**
- Flat marbles: one solid colour derived from the taskbar's, a faint top sheen and a 1 px top light line. The risen card is the same colour, slightly translucent.
- State colour: a marble turns solid yellow (Attention), green (Success, 8 s) or red (Alert); its taskbar colour otherwise.
- One shape per island: capsule, neck and head are one smooth-union field, traced into one path.
- Colour carries state only; everything else is ink at 95%, 74% or 64%.
- Springs for every size change, fades for every content swap, all on one tempo.

## Colors

Flat marbles in the taskbar's own colour, with four state colours, each with one meaning. The resting marble has no fixed colour; see Elevation & Depth. On a light taskbar every card fill has a light twin drawn in a navy tint instead of white (`Palette::new` in `card.rs`).

### State glass (the marble itself)
- **Waiting** (tint-wait, yellow): `Tone::Attention`. The user must act before work goes on: a permission, a question, a meeting about to start. Held until answered. The ink turns a warm near-black (`DARK`, `DARK2` in `island.rs`), and so do the glyph and the beacon dot.
- **Finished** (tint-done, green): `Tone::Success`. A task finished. Held 8 s (`LIT` in `integrations/agent.rs`), then neutral with the result still shown. Deep green ink (`FOREST`, `FOREST2`).
- **Blocked** (tint-block, red): `Tone::Alert`. Work cannot go on (the usage limit, a failed build). Held until it clears. White ink, secondary at `ink-on-red-secondary`.
- **Neutral:** everything else, including usage at 80% or more (shown by the red ring only).
- The colour fills the capsule solid and fades out across the bar's top edge, from 7.5 px inside the bar to 4 px above it (`TINT_FULL`, `TINT_TOP` in `morph.rs`); the card body stays neutral. Under a risen card a radial glow of the colour, at most 22% strong (`GLOW_PEAK`, 70% of that on light bars), reaches 96 px either side of the neck and 46 px up. Colour changes spring (0.4 s, 1.0).
- Priority when several apply: Attention, then Alert, then Success, then neutral.

### Secondary (state colours, one meaning each)
- **Waiting Amber** (waiting-amber, the same colour as tint-wait; `LIGHT_AMBER` `#9A5B00` on light cards): the "Waiting m:ss" chip on the platter, and the breathing dot of a waiting row or tile.
- **Limit Red** (limit-red): usage at 80% or more (`USAGE_WARN`, `METER_WARN`): the ring stroke and a meter's fill switch from white to red. Also the dot of a blocked row.
- **Finished Green** (finished-green): a finished task or an answer that went ahead: the dot of a finished row, the drawn check, and the result's check on `finished-green-tint`.
- **Tile tint:** a tile with a state dot sits on its state colour at 14% with a 28% edge (`TILE_TINT`, `TILE_TINT_EDGE`).
- **Claude Terracotta** (claude-terracotta): the Claude mark only (three strokes, 2.3 px, round caps, 16 px).

### Neutral
- **Ink** (ink): primary text and values.
- **Secondary Ink** (ink-secondary): labels, relative times, muted card text.
- **Tertiary Ink** (ink-tertiary): quiet text such as a row's source, "Nothing running", and a prompt's hint. Disabled arrows use a lower opacity. The idle row dot is white at 34% (`GREY` in `card.rs`).
- **Quiet Fill** (fill-quiet): the command block, with a 1 px edge of 9% white.
- **Raised Fill** (fill-raised): meter track, marble dividers (1 x 14 px), the denied cross's disc. Raised fill is three quarters of the ring track, so on a state colour a divider takes that state's ring track at the same 75% (`DIVIDER_WEIGHT`).
- **Ring Track** (ring-track): the unfilled arc of the usage ring.
- **Hairline** (hairline): the 1 px rule between card sections, the ghost button's edge and menu separators.
- **Platter** (platter): the dark pad under chips, so their text sits on a known ground.
- **Ghost** (platter-ghost, hover platter-ghost-hover): secondary buttons.
- **Solid White** (solid-white, hover solid-white-hover): the primary button, with `on-solid` dark ink. On light cards it is `#111827` (hover `#222C3E`) with white ink.
- **Well:** tiles and album art sit on 5% white with an 8% edge (`well`, `well_edge` in `card.rs`).
- **Light Ink** uses 92%, 70% and 62% opacity for primary, secondary and tertiary text on light surfaces. A pale neutral glyph takes the dark ink on those surfaces.
- **Marble** (marble, marble-light): the marble's colour on a plain dark taskbar and on a light one. Any other taskbar colour gives its own (see Elevation & Depth). The component tokens above use the dark one.

### Named Rules
**The State Glass Rule.** A marble leaves its taskbar colour only for the three tones, yellow for Attention, green for Success and red for Alert, and each colour means the same thing on every island. Ink follows the surface: dark on yellow, green and light marbles, white on red and dark marbles. On a state colour the glyph is drawn in the ink, not in its own accent.

**The One Meaning Rule.** Yellow means "you must act before work goes on", red means "a limit at 80% or more, or work blocked", green means "a task finished or an answer went ahead", terracotta means "this is Claude". A denied answer is neutral: a white cross on a translucent white disc. Apart from an island's own glyph in its accent colour on a resting marble, a colour never appears for any other reason.

**The Neutral Meeting Rule.** A meeting is never red, and stays neutral until 5 minutes before it starts (`HOT` in `integrations/calendar.rs`). Then it turns yellow with the beacon and its time in full ink at 600, because the user must act: join or dismiss.

**The Platter Rule.** Coloured text inside a card never sits on the bare card. It gets the dark platter, because the card is slightly see-through and a colour that passes on the marble can fail over a bright desktop.

## Typography

**Display Font:** Segoe UI Variable Display
**Body Font:** Segoe UI Variable Text
**Mono Font:** Cascadia Mono, for commands only

Faces and sizes live in `Painter::new` (`draw.rs`). **Character:** the Windows system face, so the islands read as part of the OS rather than a skin over it. Tabular figures everywhere, so times and percentages never shift width as digits change.

### Hierarchy
- **Headline** (600, 22 px, Display): tile values such as world-clock times, on a 30 px line (`TILE_BIG`).
- **Title Large** (600, 16 px, Display): the result's "Allowed" or "Denied".
- **Title** (600, 13 px): card titles and row names.
- **Strip** (400 labels, 600 values, 13 px): everything on the marble. Labels in secondary ink, values in ink at 600. Strip, titles and card rows share one 20 px line (`LINE`).
- **Chip** (600, 13 px): chip text.
- **Label** (400, 12 px): muted card text, tile labels and notes on 16 px lines (`TILE_SMALL`), list metadata.
- **Mono** (400, 12.5 px): the command a prompt asks to run.

A changed number counts to its new value over 700 ms (`COUNT` in `tally.rs`), on the marble and in an open card's tiles and meters, and a meter's bar grows alongside. Changed words crossfade. A marble nobody can see jumps straight to the new value.

### Named Rules
**The Weight Is the Emphasis Rule.** Hierarchy in the strip comes from weight (400 vs 600) and ink strength (74% vs 95%), never from size or colour. Colour is reserved for state.

## Layout

Islands sit in the free stretches of the taskbar, 12 px apart (`SPACE` in `morph.rs`). Each capsule is 32 px tall, or the bar's thickness less 8 px when that is smaller (`capsule` in `main.rs`), centred in the bar, with 14 px side padding at that height and 7 px between inline items (`GAP` in `draw.rs`). Capsule width always fits its content and springs to a new width (0.46 s, 0.78).

A risen head sits with its bottom edge 3 px above the taskbar's top edge (`RISE_GAP`). It centres on its capsule, then stays at least 12 px from the screen's edges (`LANE_MARGIN` in `stage.rs`).

Cards (`card.rs`): a list card pads 14 px at the sides (`PAD`) under a 42 px header (`HEAD`), leaves 8 px either side of each section's hairline (`SECTION_GAP`) and 8 px at the foot (`FOOT`). Prompt and notice cards pad 18 px at the sides and 16 px at top and bottom (`QUESTION_PAD`). Widths fit the content, with floors of 280 px for a list (`MIN_WIDTH`), 360 with a prompt row (`ASK_WIDTH`), 376 for a prompt (`QUESTION_WIDTH`), 300 for a notice, 320 for the player and 360 for notes and compose. A list, prompt or notice card is never narrower than the marble it rises from (`Content.floor`). The result pill is 64 px tall and as wide as its text block + 88 (30 px glyph, 14 px gap, 22 px padding each side).

## Elevation & Depth

The native build draws one flat material for marbles, cards, menus and the settings sheet with Windows.UI.Composition (`Material` and `Shell` in `morph.rs`), matching the homepage's taskbar example (`.mb` in `server/src/guide.ts`):

1. **Taskbar colour** (`taskbar.rs`): the colour Windows paints the taskbar: `#EEEEEE` in light mode, `#202020` in dark mode, and shade 5 of the accent palette when "Show accent colour on Start and taskbar" is on. The dock follows a theme change at once (WM_SETTINGCHANGE), with no polling.
2. **Marble colour** (`shade.rs`), in OKLCH: a light bar (lightness over 0.6) gives a marble 0.04 lighter, at most 0.985; a near-black bar (under 0.3) gives one 0.075 lighter; any other bar gives one 0.13 deeper. The hue is kept and the chroma kept at 90%, reduced until the colour fits sRGB. Plain dark gives `#323232`, light gives `#FAFAFA`, a `#003E92` accent gives `#012051`.
3. **Fill:** the marble is opaque. The risen card is the same colour at 86% (`CARD_ALPHA`) on dark bars and 91% (`LIGHT_CARD_ALPHA`) on light ones, over Windows' blurred host backdrop. The fill turns opaque over the last 14 px above the bar (`CARD_SEAM`), so card, neck and marble read as one piece.
4. **Sheen:** a vertical gradient of white at 13% (50% on light marbles) from the top of the marble, gone at 60% of its height (`SHEEN`), like the homepage's `::before`. Under a risen card the sheen opens around the neck (`SHEEN_CUTOUT`). Cards, menus and the sheet get no sheen.
5. **Rim:** a 1 px crescent of white at 20% (90% on light marbles) along top-facing edges, the shape minus itself moved down 1 px, plus a 1 px ring at 5% white (7% black on light marbles) around the whole shape.
6. **State colour:** see Colors, State glass.
7. **Shadow:** only above the bar: 6 px down, 12 px soft, at 0.30 (0.16 on light bars), cut off 3 px above the bar top (`SHADOW_*`). The taskbar itself gets none.
8. **Hover:** a 68 px pool of white at 12% (black at 5% on light marbles) follows the pointer, fading in over 120 ms and out over 160 ms (`HOVER_RADIUS`).

Contrast (WCAG, tested in `shade.rs`): white text holds 7:1 or more on every dark and accent marble, and near-black holds 7:1 or more on the light marble. Every marble stands apart from its bar by at least 1.08:1. A white glyph on a light marble or card is drawn in the dark ink instead. Idle cost is unchanged: nothing redraws while the marble rests.

### Named Rules
**The Taskbar Colour Rule.** A marble's colour is derived from the taskbar's, never picked by hand, so it belongs on every bar: dark, light or any accent. Never change the derivation without rerunning the contrast tests in `spike/src/shade.rs`.

**The Untouched Taskbar Rule.** The stock Windows taskbar, its icons, tray and clock are never restyled, recoloured, covered or shadowed. Islands sit in its empty space.

## Shapes

Everything is a rounded rectangle in one signed-distance field (`morph.rs`), traced to one path. The capsule is a full pill. The head is a rounded rectangle with a 22 px radius (`HEAD_R`), or half its height or width when that is smaller. The neck is up to 18 px wide (`NECK`), never wider than the head width - 8 or the larger of the capsule width - 32 and 30% of it, with a radius up to 8 px, overlapping both ends by 4 px.

Shapes of one island are joined by a polynomial smooth minimum with k = 13 px (`K`), and the neck with k = 18 px (`NECK_BLEND`), which makes the fillet where the neck meets capsule and head, so the join reads as one piece. Shapes of different islands are joined by a hard minimum, so neighbours never melt together, except while one merges into another. The card's corners match the head's 22 px (`RADIUS` in `card.rs`).

**The One Shape Rule.** Capsule, neck and head are one continuous shape. A card never appears as a separate window detached from its island.

## Components

### Island (compact capsule)
- **Shape:** full pill, 32 px tall, width fitted to content.
- **Content:** one view at a time, built from the island's parts (`GUIDELINES.md`). A new view replaces the old: the old fades and blurs to 5 px over 180 ms after 60 ms; the new fades in and unblurs over 220 ms on the ease (0.16, 1, 0.3, 1) (`Motion` in `glass.rs`). When the tone or the number of parts changes, the old also shrinks to 0.9 in 150 ms and the new pops from 0.9 on a (0.38, 0.62) spring. A value change in the same tone counts instead (see Typography).

### Head card
- **Corner Style:** 22 px.
- **Background:** the marble's colour, slightly translucent, per Elevation & Depth.
- **Padding:** per Layout.
- **Kinds:** a list (header and sections), a prompt (a question with buttons and the waiting chip), a notice (a heads-up with a neutral chip) and the result pill.
- **Header:** glyph and title on the left, one quiet text on the right ("2 sessions"), then the gear in the top right corner when the island has settings.
- **Body:** sections stacked under the header in the order the integration gives, each split from the next by a hairline. See Card sections.
- **Decision queue:** with several prompts waiting, only the first opens its prompt and buttons, with "1 of 3" in 12 px secondary ink at the right of its row. The others stay plain rows with the amber dot. After an answer the card springs to the next prompt's size in place; it does not sink and rise again.

### Card sections
- **Tiles:** up to three per line, splitting the card width less 6 px insets, with 8 px between them (`TILE_GAP`) and 11 px inner padding (`TILE_PAD`), on a well with a 12 px radius (`TILE_RADIUS`). Each tile is a 12 px label in secondary ink, a value in Display 22 px at 600 on a 30 px line, and a 12 px note in secondary ink (offset, day change). Tabular figures, so a ticking clock never shifts.
- **Meters:** one 28 px line per limit: 12 px label in secondary ink, a 5 px track in raised fill (fully rounded) at least 96 px long, the value in 13 px at 600, then the note in 12 px secondary ink ("resets 14:15"). The fill is 92% white below 80% and limit red at 80% or more, like the usage ring. 10 px between the parts.
- **Player:** 320 px wide at least. A 64 px art square with a 10 px radius at the left, 14 px before the title (13 px at 600) and the artist (13 px, secondary ink), centred on the art. 16 px below, a 4 px progress track across the card, its fill clipped from the right and run on by the compositor in a straight line while playing; the time played and the length sit under it in 12 px secondary ink. Then a row of round buttons 24 px apart: 38 px ghost discs for back and forward (17 px glyphs), a 48 px solid white disc for play or pause (21 px glyph in dark ink). A control the source lacks is drawn at 32% opacity. If the whole row is unavailable, leave it out. At the foot a 32 px row: a 16 px speaker in secondary ink with a 28 px hover pad, the 4 px volume track, a 12 px white knob with a hairline edge, and the level in 12 px secondary ink. Muted dims the fill and knob to 32% and reads "Muted".
- **Hairline:** a 1 px rule in hairline between two sections.
- **Merged card:** one header naming every member ("World clock · Markets"), then each member's sections in member order, rows capped at three per member (`ROWS_EACH` in `group.rs`). A group too tall to stack shows one member per page with the member name and page count. Long lists get arrows and a count. On a day or week view the list controls sit below the results.

### Gear and the settings panel
- **Gear:** a 16 px outline gear (body ring 4.6, hub 1.9, eight teeth, 1.4 px stroke, round caps) in secondary ink, centred in a 28 px square at the header's right end. Hover fades in a 28 px disc of 10% white behind it in 120 ms, the same pad as a menu row.
- **Panel.** The app sheet is 448 px wide. The smaller gear sheet is 364 px wide. The card stays open underneath. The header holds the title, close button and search field when available. A refusal appears between that header and the scrolling content.
- **Choosing.** Use 48 px rows in the catalog. Keep the disclosure and the switch separate. A two-column picker shows selected values with a tick and offers removable chips above the grid. A search hides those chips and filters across groups.
- **Feedback.** A solid track with a reversed thumb means on. The lighter track leaves the thumb on the left when off. A high-contrast outline follows keyboard focus independently of the pointer highlight. Preserve the previous query and scroll position on Back.

### Right-click menu
- **Holds:** what belongs to the dock (`menu.rs`). A marble's menu: Settings (the island's gear panel, when it has one), Split apart, Pause alerts, Marbles Settings. The tray icon's menu: Marbles Settings, Pause alerts, What's new, Send feedback, How Marbles works, Sign out, Quit. Moving, merging and hiding are drags. An island's own settings live behind its gear.
- **Panels:** the marble material without the sheen, per Elevation & Depth, one panel per menu level: 16 px corner radius, 6 px padding, at least 180 px wide.
- **Rows:** 32 px tall, 13 px text in ink, a 16 px slot for the check mark, labels clipped at 40 characters. A row with a submenu ends in a chevron in secondary ink. Separators are 9 px tall with a 10% white hairline inset 12 px.
- **Hover:** a 10% white pad with a 10 px radius fades in under the pointer in 120 ms, glides from row to row (0.32, 0.86) and fades out in 140 ms. Hovering a row with a submenu opens it after 220 ms.
- **Placement:** the menu opens from the pointer, to its right and above it, kept 4 px clear of the taskbar and the screen edges; near the right edge it opens to the left. A submenu sits 10 px beside its row, on the side its parent opened to, flips when the screen ends, and is pulled up when it is too tall.
- **Rise:** each panel pours open from a 28 x 20 droplet at the pointer or its row, leading on its opening axis (0.42, 0.76) while the cross axis follows (0.50, 0.68); once 48% grown (or after 50 ms) its content fades in (0.26, 1) with scale 0.94 to 1 and blur 7 px to 0. Panels join with the same smooth union as island and card, so a submenu buds out of its parent's edge and pinches off as it grows.
- **Close:** content fades out calmly (0.12, 1); 45 ms later the panel shrinks to nothing (0.28, 0.96).
- **Refusal:** a refused pick keeps the menu open and shows the reason in a 248 px note beside the item, 14 px / 11 px padding.
- **Keys:** Up and Down move and wrap, skipping separators; Home and End jump; Right or Enter opens a submenu; Enter or Space picks; Left or Esc goes back a level, and Esc on the top level closes. A click off the menu or switching to another window closes it.

### Buttons
- **Shape:** 30 px tall pill (15 px radius), 15 px side padding, 13 px at 600, 8 px apart (`BUTTON_*` in `card.rs`).
- **Solid:** the first option: white with dark ink; hover `solid-white-hover`.
- **Ghost:** every other option: ghost fill with a hairline edge, ink text; hover `platter-ghost-hover`.
- **Order:** right-aligned, the solid button at the right end and the rest to its left, wrapping to a new line when they do not fit. A permission reads Deny, Always allow, Allow once.
- **Press:** the button scales to (0.94, 0.92) in 75 ms on mouse down and springs back out of phase (X: 0.30, 0.56; Y: 0.36, 0.52), snapping exact at 1.0 on completion; the answer goes on mouse up.

### Chips
- **Waiting:** amber text on the platter, 24 px tall, 12 px radius, 10 px side padding, 13 px at 600, the elapsed time ticking each second.
- **Neutral:** ink on the platter. Used for a notice ("in 2 min").

### Usage ring
- **Ring:** 16 px, radius 6.8, stroke 2.4 px with round caps (`draw.rs`). Track in ring-track; on a resting marble the value is ink below 80% and limit red at 80% or more. A value change counts over 700 ms with the numbers.

### Result pill (signature)
On an answer the card's content fades out (0.12, 1). 110 ms later (`SWAP_MS`, wall clock) the result takes its place: a 30 px glyph on a 28 px tinted disc, "Allowed" or "Denied" at Title Large, one muted line below. The head springs to 64 px tall and fits its width to the text (0.5, 0.76 / 0.5, 0.78) while the content fades in (0.3, 1). The check draws in two strokes, 90 ms from 160 ms and 170 ms from 250 ms (`DRAW_MS`). The pill sinks after 1500 ms (`RESULT_MS`, wall clock).

### The rise (signature motion)
- **Rise from rest:** stem swells 4 px horizontally and 3.6 px vertically out of phase; head bottom springs from 10 px below bar centre to 3 px above the bar top (0.34, 0.8) starting from a 28 x 20 droplet; at 55 ms height leads (0.44, 0.76) and width follows (0.54, 0.68); once 55% grown (or at 210 ms) content fades in (0.28, 1) with scale 0.94 to 1 and blur 7 px to 0.
- **Resize while risen:** height (0.44, 0.76) and width (0.48, 0.70) spring to the new size in place; the content fades in (0.28, 1).
- **Sink:** content fades out (0.13, 1); at 55 ms width (0.32, 0.96) and height (0.30, 0.96) shrink calmly back to 28 x 20; at 160 ms the head drops into the stem (0.28, 0.98); at 310 ms the stem rebounds 2.6 px.
- **Stem swell & marble micro-motion:** the stem grows by the swell amount x 1.5 horizontally and x 0.75 vertically on out-of-phase X/Y springs (relaxing at 0.44, 0.44 and 0.54, 0.40). Real tone changes, merge drops, and drag releases impart a crisp out-of-phase nod (`nod_x` 0.34, 0.46; `nod_y` 0.44, 0.40) without distorting text; fast horizontal travel adds up to 4.5% velocity stretch with volume-preserving thinning; pressing compresses inward (`PRESS_IN` 1.0 px, `HOLD_PRESS` 1.35 px while holding to split) and rebounds on release.
- **Pop:** a marble let go off the taskbar swells to 1.32 x in 0.12 s (ease out), dips to 1.12 at 0.22 s, swells again to 1.22 at 0.3 s, then snaps to nothing by 0.46 s with a slight back-ease. Its text is gone in the first 0.1 s and its corners round from 0.08 to 0.26 s, so it shrinks as a ball. At 0.42 s eight 4.5 px dots fly out from 6 px to 36 px from its centre and shrink away over 0.32 s (`POP`, `BURST_*`). Wall-clock values, not scaled by TEMPO.
- **Hand over:** when the pointer moves to another island while a card is open, the open card leaves fast: content fades out (0.1, 1) while width and height spring to the 28 x 20 droplet and the head drops into its stem, all critically damped (0.18, 1.0). 170 ms later (`HANDOFF_MS`, wall clock) the new island's card does a full rise from rest. If the pointer has already left the new island by then, nothing rises. The card never slides sideways between islands.

Spring responses and cue delays above are authored; the build plays them at TEMPO 0.72.

### Alert and hover behaviour
- **Auto-rise:** an island that turns Attention, or posts a notice, rises its card by itself outside quiet. A card with a prompt or a notice holds 7 s (`HOLD_MS`), any other 6 s (`LINGER_MS`), and longer while the pointer is on it, text is being typed, or its menu or settings panel is open. Leaving closes it 400 ms later (`CLOSE_MS`).
- **Pending prompt:** while a prompt is unanswered the marble stays yellow and keeps "needs you". A prompt card that sinks unanswered pulses the island again; hovering or clicking brings the card back.
- **Beacon pulse:** the dot pulses 4 times, 1.5 s each (opacity 1 to 0.4, scale 1 to 0.72), when its view appears and when its card folds, then holds solid (`pulse` in `island.rs`).
- **Finished:** green for 8 s from the finish, then neutral with the result still shown until the user has seen it on an open card.
- **Blocked:** holds until the block clears, then the marble returns to its resting view.
- **Strip priority:** Attention, then Alert, then Success, then an activity in progress, then calm.
- **Quiet mode:** in Windows Do Not Disturb, Focus, presentation mode, quiet hours, a fullscreen game, or with "Pause alerts" on, cards do not rise by themselves and the dot does not pulse (`quiet.rs`). The state colour still changes, and hover or click still opens the card.
- **Fullscreen:** islands hide while a fullscreen app or game runs.
- **Hover detail:** opens after 300 ms with the pointer still (`OPEN_MS`); every move restarts the wait. Leaving the island and card closes it after 400 ms (`CLOSE_MS`). A click opens what the marble shows, or toggles the card when it shows no item.
- **One head at a time:** opening a head sinks any other island's head, with the hand over.

The hold, linger, pulse, hover and finished times are wall-clock values and are not scaled by TEMPO.

## Do's and Don'ts

### Do:
- **Do** draw every marble flat in its taskbar-derived colour, with the top sheen, the 1 px top light line and the shadow above the bar only.
- **Do** switch the ink with the surface: dark on yellow, green and light marbles, white on red and dark marbles.
- **Do** put coloured text inside cards on the dark platter (The Platter Rule).
- **Do** use a spring for every change of size or position, with the response / damping pairs in `morph.rs`, scaled by the one TEMPO constant.
- **Do** swap content with a fade, blurred on the marble and on the card's rise; never cut from one text to another.
- **Do** fit the capsule width to its content and spring it when the content changes.
- **Do** use tabular figures for every time, countdown and percentage.
- **Do** fold an auto-risen card after its hold without hover, and keep the pending state readable on the marble.

### Don't:
- **Don't** use amber, red, green or terracotta for anything except their one meaning (The One Meaning Rule).
- **Don't** colour a meeting more than 5 minutes before it starts (The Neutral Meeting Rule).
- **Don't** put a button on a marble; a click opens its card or what it shows, and actions live in the card and the right-click menu.
- **Don't** pick a marble colour by hand; it comes from the taskbar's colour (The Taskbar Colour Rule). Only the three state colours replace it.
- **Don't** restyle, recolour or cover the stock Windows taskbar, or cast a shadow on it.
- **Don't** let two islands melt together except while one merges into the other; smooth union stays within one island.
- **Don't** animate an idle island.
- **Don't** ship the wallpaper, the taskbar screenshot, the blue bar fill, the tray clock imitation or the mock panel; they are the founder's personal stage.

## Open Questions

- **The mock.** `mock/index.html` still draws Liquid Glass. Whether to bring it up to the flat marbles or retire it is not decided.
- **Reduced motion.** The native build does not follow Windows' animation setting yet. The mock's plan: springs critically damped and fast (0.16 s, 1.0), no scheduled delays, no stem swell, no pulse, numbers change in place.
- **Several Claude sessions.** The card queues several waiting prompts (see Head card, Decision queue). The strip still shows one state with a "+1" count; whether it should show how many are waiting is not designed.
- **Performance.** Target: memory under 20 MB, near-zero idle CPU. The spike measured 0 idle CPU and 9.3 MB private memory (35 MB working set, mostly shared system DLLs) with one island and no cards.
