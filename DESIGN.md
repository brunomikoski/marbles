---
name: Taskbar Islands (working name)
description: Liquid Glass islands in the empty gap of the stock Windows 11 taskbar that rise into cards when something needs you.
colors:
  ink: "rgba(255,255,255,0.95)"
  ink-secondary: "rgba(235,235,245,0.74)"
  ink-tertiary: "rgba(235,235,245,0.34)"
  fill-quiet: "rgba(255,255,255,0.09)"
  fill-raised: "rgba(255,255,255,0.15)"
  ring-track: "rgba(255,255,255,0.20)"
  hairline: "rgba(255,255,255,0.10)"
  platter: "rgba(0,0,0,0.28)"
  platter-ghost: "rgba(0,0,0,0.24)"
  platter-ghost-hover: "rgba(0,0,0,0.34)"
  glass-fallback: "rgba(16,22,34,0.62)"
  tint-wait: "#FFD45C"
  tint-done: "#30D158"
  tint-block: "#C8202A"
  ink-on-light: "rgba(0,0,0,0.86)"
  ink-on-light-secondary: "rgba(0,0,0,0.74)"
  ink-on-red-secondary: "rgba(255,255,255,0.88)"
  waiting-amber: "#FF9F0A"
  limit-red: "#FF6961"
  finished-green: "#32D74B"
  finished-green-tint: "rgba(50,215,75,0.16)"
  claude-terracotta: "#D97757"
  solid-white: "#FFFFFF"
  solid-white-hover: "#E6E6EB"
  on-solid: "#000000"
typography:
  strip:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "16px"
    fontFeature: "tnum"
  strip-value:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 600
    lineHeight: "16px"
    fontFeature: "tnum"
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "22px"
    fontWeight: 600
    lineHeight: "28px"
    letterSpacing: "-0.01em"
    fontFeature: "tnum"
  title-large:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 600
    lineHeight: "22px"
  title:
    fontFamily: "Segoe UI Variable Display, Segoe UI, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: "20px"
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI, system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: "16px"
    fontFeature: "tnum"
  mono:
    fontFamily: "Cascadia Mono, Cascadia Code, Consolas, monospace"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: "18px"
rounded:
  track: "3px"
  command: "9px"
  chip: "12px"
  button: "15px"
  stem: "16px"
  head: "24px"
spacing:
  inline-tight: "7px"
  row: "8px"
  island-gap: "10px"
  section: "12px"
  stem-pad: "14px"
  card-pad-y: "16px"
  card-pad-x: "18px"
components:
  island-stem:
    backgroundColor: "{colors.glass-fallback}"
    textColor: "{colors.ink}"
    typography: "{typography.strip}"
    rounded: "{rounded.stem}"
    padding: "0 14px"
    height: "32px"
  island-head:
    backgroundColor: "{colors.glass-fallback}"
    textColor: "{colors.ink}"
    rounded: "{rounded.head}"
    padding: "16px 18px"
  chip-waiting:
    backgroundColor: "{colors.platter}"
    textColor: "{colors.waiting-amber}"
    typography: "{typography.label}"
    rounded: "{rounded.chip}"
    padding: "4px 10px"
    height: "24px"
  chip-neutral:
    backgroundColor: "{colors.platter}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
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
    backgroundColor: "{colors.glass-fallback}"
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

# Design System: Taskbar Islands (working name)

Recorded from the shipped motion mock `mock/index.html` (2026-12-01, Liquid Glass and state glass revision). What the native Windows build can and cannot reproduce, and which parts of the mock are stage only, is in `DESIGN-BRIEF.md` under "What the native app can build". All sizes are logical px at 100% scale; multiply by the monitor's DPI scale in the native build. Springs are given as (response s, damping ratio), the SwiftUI convention: stiffness k = (2π / response)², damping c = 4π · damping / response, unit mass. The mock integrates them at 240 Hz substeps; the native build should do the same or use the closed-form solution.

**Tempo.** Every spring response and every scheduled delay in this document is the authored value. The build multiplies all of them by one constant, TEMPO = 0.72, so a 0.36 s response plays as 0.26 s and a 230 ms delay fires at 166 ms. CSS durations are written at their final, already-fast values and are not scaled. Change TEMPO to retune the whole system at once.

## Overview

**Creative North Star: "The Island in the Gap"**

Islands are Liquid Glass capsules sitting in the empty space of the stock Windows 11 taskbar, right-aligned before the tray. They are glanced at, not operated: each one shows a single line of state in a 32 px capsule. When something needs the user, the island's head rises out of the capsule as one continuous shape (a signed-distance smooth union), opens into a card, and sinks back into the capsule when answered or when its time is up. Nothing around the islands is restyled: the taskbar, its icons, the tray and the desktop stay exactly as Windows draws them.

At rest the glass takes its colour from what sits behind it: a dimmed, slightly saturated version of the wallpaper (over the founder's shallow water it reads as dark olive) and, inside the taskbar, a translucent version of the bar's accent. Its edges bend the backdrop like a lens and catch a light from the top left. The interior is dimmed to a luminance ceiling, so white text stays legible on any wallpaper.

When the Claude island has something to say, its glass takes a state colour instead: light yellow while Claude waits on you, green for 8 seconds when a session finishes, red while Claude is blocked by the usage limit. The colour fills the capsule, climbs the neck and fades into the bottom edge of a risen card; the card itself stays neutral glass.

The world is quiet by default. White text at two strengths on glass, Segoe UI Variable with tabular figures, and colour only when it carries state. Every change of size or position is a spring; every content swap is a blur-and-fade crossfade. Motion explains state changes and never decorates a resting state: an idle island does not move.

The stage seen in the captures (the beach wallpaper, the blue taskbar fill `#1F528C`, the `mock/assets/taskbar.png` screenshot of the founder's taskbar, the tray clock imitation, the "Sample data" tag and the mock control panel) is the founder's personal desktop used to judge the islands at 1:1. None of it is product art or a shippable asset.

**Key Characteristics:**
- Liquid Glass islands: blurred, refracted, saturated backdrop, dimmed to a luminance ceiling, with a specular rim lit from the top left.
- State glass: the Claude capsule turns yellow (waiting), green (finished, 8 s) or red (blocked); neutral otherwise.
- One shape per island: capsule, neck and head are a single smooth-union field, rendered in one shader pass.
- Colour carries state only; everything else is white at 95% / 74% / 34%.
- Springs for every size change, blur-and-fade for every content swap, all on one tempo.
- The only action from the taskbar is answering a Claude permission prompt.

## Colors

A white-on-glass world with four state colours, each with exactly one meaning. Neutral glass has no fixed colour; see Elevation & Depth.

### State glass (the island surface itself)
- **Waiting Glass** (tint-wait, light yellow): Claude is waiting on you (a permission prompt or an idle prompt). Held until answered. Ink turns dark: `ink-on-light` and `ink-on-light-secondary`; the Claude mark and the pulsing dot are drawn in dark ink too.
- **Finished Glass** (tint-done, green): a session just finished. Held for 8000 ms from the moment the "done" view first shows, then the glass fades to neutral while the "done" text and green check stay until the user has seen them on the open card. Dark ink while green.
- **Blocked Glass** (tint-block, deep red): Claude cannot continue because the 5-hour limit is reached. Held until the limit resets. White ink, secondary at `ink-on-red-secondary`; the ring is drawn full in white.
- **Neutral glass:** everything else, including the usage warning at 80% or more (shown by the red ring only).
- Tint strength 0.88 in the capsule. The colour climbs the neck and fades 18 px into the risen card's bottom edge, within about 50 px of the neck; the card body stays neutral. Colour changes spring (0.4 s, 1.0), and the ink crossfades in 300 ms.
- Priority when several apply: waiting, then blocked, then finished, then neutral.
- The Day island never tints. An upcoming meeting stays neutral (The Neutral Meeting Rule).

### Secondary (state colours, one meaning each)
- **Waiting Amber** (waiting-amber): Claude is waiting on you. On neutral glass: the "Waiting m:ss" chip in the permission card (amber text on a dark platter). The strip itself shows waiting through Waiting Glass. Nothing else may be amber or yellow.
- **Limit Red** (limit-red): usage at 80% or more. The ring stroke and 5-hour track fill switch from white to red at the 80% threshold (colour transition 300 ms). The lighter `#FF6961` replaces the system red so the ring holds 3:1 on glass. At 100% the island moves to Blocked Glass.
- **Finished Green** (finished-green): a finished Claude session, or an allowed permission. The drawn check in the strip's "done" view, the session-list dot, and the result pill's check on `finished-green-tint`.
- **Claude Terracotta** (claude-terracotta): the Claude mark only (a three-stroke asterisk, stroke 2.3 px, round caps, 16 px).

### Neutral
- **Ink** (ink): primary text and values.
- **Secondary Ink** (ink-secondary): labels such as city names, "5h", relative times, muted card text. Raised from 64% to 74% for glass.
- **Tertiary Ink** (ink-tertiary): idle session dot.
- **Quiet Fill** (fill-quiet): the command block background.
- **Raised Fill** (fill-raised): usage track, strip separators (1 x 14 px), the denied cross's circle.
- **Ring Track** (ring-track): the unfilled arc of the usage ring.
- **Hairline** (hairline): the 1 px rule between card sections and the ghost button's inset ring.
- **Platter** (platter): a 28% black pad under chips, so their text sits on a known dark ground whatever the glass shows.
- **Ghost Platter** (platter-ghost, hover platter-ghost-hover): the Deny button.
- **Solid White** (solid-white, hover solid-white-hover): the one solid button, with `on-solid` black text.
- **Glass Fallback** (glass-fallback): the flat stand-in when the glass shader cannot run (see Elevation & Depth). The component tokens above use it as the static approximation of the material.

### Named Rules
**The State Glass Rule.** Only the Claude island's capsule changes colour, only for the three states above, and the colour always means the same thing as the matching state colour. Ink follows the surface: dark ink on yellow and green glass, white ink on red and neutral glass. On tinted glass the Claude mark is drawn in the ink colour, not terracotta.

**The One Meaning Rule.** Amber and yellow mean "Claude is waiting on you", red means "usage at 80% or more, or blocked by the limit", green means "the work goes ahead" (a session finished, or a permission was allowed), terracotta means "this is Claude". A denied permission is neutral: a white cross on a translucent white tint. Text selection is a 28% white tint, never terracotta. A colour never appears for any other reason.

**The Neutral Meeting Rule.** An upcoming meeting is not an alert colour. Within 5 minutes the strip's "13m" label and the agenda row switch from secondary ink to full ink at weight 600; the meeting card's time chip is the neutral chip. Never amber.

**The Platter Rule.** Coloured text and secondary controls inside a card never sit on bare glass. They get a dark platter (28% or 24% black), because the glass over a bright desktop is at its lightest and a colour that passes on the bar can fail there.

## Typography

**Display Font:** Segoe UI Variable Display (with Segoe UI, system-ui)
**Body Font:** Segoe UI Variable Text (with Segoe UI, system-ui)
**Label/Mono Font:** Cascadia Mono (with Cascadia Code, Consolas), for commands only

**Character:** The Windows system face, so the islands read as part of the OS rather than a skin over it. Tabular figures everywhere, so times and percentages never shift width as digits change.

### Hierarchy
- **Headline** (600, 22 px / 28 px, -0.01em): world-clock times in the day card.
- **Title Large** (600, 16 px / 22 px): the result pill's "Allowed" / "Denied".
- **Title** (600, 14 px / 20 px): card titles (project name, meeting name, "Claude Code").
- **Strip** (400 labels, 600 values, 13 px / 16 px): everything in the compact island. Labels in secondary ink, values in ink at 600.
- **Label** (400, 12 px / 16 px): muted card text, chips (chip text at 600), list metadata.
- **Mono** (400, 12.5 px / 18 px): the command Claude wants to run.

### Named Rules
**The Weight Is the Emphasis Rule.** Hierarchy in the strip comes from weight (400 vs 600) and ink strength (74% vs 95%), never from size or colour. Colour is reserved for state.

**The Rolling Digit Rule.** Changing digits roll: the old glyph slides up 105% and the new one slides in from below, each with a 2 px blur, transform 380 ms on the spring curve, opacity and blur 220 ms ease-out. Only the digits that changed move.

## Layout

The islands live in the right gap of the 48 px taskbar, right-aligned before the tray, ordered Day then Claude with a 10 px gap between them. Each capsule is 32 px tall, vertically centred in the bar (8 px above and below), with 14 px horizontal padding and 7 px between inline items. Capsule width is always fitted to its content and springs to a new width when the content changes (0.46 s, 0.78).

Risen heads sit with their bottom edge 4 px above the taskbar's top edge. A head is horizontally centred on its capsule, then clamped to stay at least 12 px from the screen's right edge. Card interiors use 16 px vertical and 18 px horizontal padding, 8 px row gaps and 12 px between sections.

Card sizes in the build: permission 376 x 156, Claude detail 356 x 196, day detail 380 x 190, meeting 300 x 84, result pill 64 tall with width = text block + 88 (30 px glyph, 14 px gap, 22 px padding each side).

## Elevation & Depth

The islands are one material, Liquid Glass, drawn in the same shader pass as the shape. It samples two backdrop textures: the wallpaper (mapped as CSS `cover`) above the bar, and the taskbar capture inside it. The native build samples the real desktop instead.

### Material recipe (per pixel inside the shape, depth = distance in from the edge)
"Desk" values apply above the taskbar and "bar" values inside it; they blend over the first 8 px below the bar top.

1. **Frost:** the backdrop blurred 8 px on the desk and 12 px on the bar (mip level, then five taps: the centre at weight 2/6 and four diagonal taps at ± half the blur radius).
2. **Lens:** within 9 px of the edge, the sample point moves along the surface normal by 14 · (1 − depth / 9)² px, so the backdrop bends at the rim. Red samples at 1.12 x that offset and blue at 0.88 x, a faint chromatic fringe.
3. **Saturation:** x 1.1 on the desk, x 1.35 on the bar.
4. **Luminance ceiling:** the pixel is darkened (never brightened) below a ceiling of 0.065 linear luminance on the desk and 0.05 on the bar, rising in the 9 px rim band to 0.14 (desk) and 0.075 (bar) so the lens stays visible without becoming an outline. On the desk the ceiling is compressed for darker backdrop pixels (x 0.55 at black, x 1 from luminance 0.45 up), so the backdrop's light and dark structure survives under the frost. The bar is uniform and is not compressed.
5. **Inner shading:** bottom-facing rim darker by up to 22%, top-facing rim lighter by 0.08.
6. **State tint:** mix toward the state colour (Colors, State glass) at 0.88 x the tint weight, reduced by up to 30% in the rim band so the lens still shows through.
7. **Specular rim:** a band about 1.4 px (+ half a device pixel) wide at the edge, strength 0.18 + 0.7 · key light from the top left (direction −0.45, −1) + 0.3 · back light from the opposite side, added at 0.6.

### Shadow
The shape's field offset 6 px down, alpha exp(−distance / 10 px), at 0.24 over the desktop and 0.08 over the taskbar, blended from 7 px above the bar top to 1 px below it.

### Fallback
Without WebGL2 the islands are DOM boxes in `glass-fallback` (16, 22, 34 at 62%) with `backdrop-filter: blur(14px) saturate(1.4)` and a 1 px inset top highlight at 22% white. No lens, no fillet.

### Native recipe (tier 1)
The Windows build draws the glass with Windows.UI.Composition over the system host backdrop (`spike/src/morph.rs`, effects in `spike/src/glass.rs`). Composition cannot move or scale a backdrop brush, and Windows blurs the host backdrop by its own fixed radius, so the native glass has no bending and no chromatic fringe. A visual surface can copy the backdrop and move that copy, but the blur is already so wide that a 48 px checker behind the glass comes out as one flat colour, so bending it would show nothing. Real bending needs the pixels behind the glass, which is tier 2. It gets the rest of the look this way:

1. **Tone instead of a ceiling:** on the desk the backdrop goes through a gamma curve (amplitude 0.30, exponent 0.4) and saturation x 1.9. The glass keeps the wallpaper's hue and its light and dark structure; a white backdrop gives (76, 76, 76). On the bar the backdrop is scaled x 0.78 with saturation x 1.35. The two blend from 2 px above the bar top to 8 px below it.
2. **Lens band:** in place of the bend, a band 4 px wide inside the edge, softened 3 px, shows the same backdrop toned brighter (amplitude 0.55), so the rim reads as thicker glass catching more light.
3. **Inner shading:** a soft band 4 px wide, softened 2.5 px, lighter by 8% white along top-facing edges and darker by 12% black along bottom-facing edges.
4. **Specular rim:** crisp lines clipped to the shape: 0.5 px at 6% white on every edge, 0.3 px at 38% white on edges facing the top left, and 0.3 px at 17% white on edges facing the bottom right.
5. **State tint and glow** as in the mock recipe, plus a white sheen, 10% at the top, fading out over about half the shape's height (at most 40 px), all over the toned glass.

Contrast on bare desk glass, worst case over any backdrop colour (pure green): ink 7.2:1, secondary ink 5.0:1. Over white: 7.9:1 and 5.6:1. No text sits in the 4 px lens band. Idle cost is unchanged: the effects render only when Windows recomposes what sits behind the glass.

### Native recipe (tier 2)
The dock captures its monitor with Windows Graphics Capture and draws the glass body with a pixel shader (`spike/src/capture.rs`, `spike/src/refract.rs`). The shader is the mock's lens with tier 1's tone, so text contrast stays exactly as measured for tier 1:

1. **Frost:** the captured backdrop blurred 8 px on the desk and 12 px on the bar, mip level plus five taps as in the mock. Shapes behind the glass stay readable as shapes, where the host backdrop smears them into one colour.
2. **Lens:** the mock's bend, 14 · (1 − depth / 9)² px along the surface normal, red at 1.12 x and blue at 0.88 x.
3. **Tone and lens band:** tier 1 steps 1 and 2, computed in the shader.
4. Inner shading, specular rim, state tint, glow and sheen stay the tier 1 composition layers above the shader output.

The dock's stage window is excluded from screen capture so the glass never refracts itself. `dock shot` reveals it for the shot. Refraction is on by default; turning off "Glass refraction" in the right-click menu (or `dock refraction off`) stops the capture, drops the GPU device and draws tier 1, and the choice is saved in `settings.json` under `dock`. Tier 1 is also the fallback when the GPU device or the capture cannot start.

### Measured contrast
Neutral glass: the worst case is a backdrop brighter than the ceiling, so the glass sits exactly at it. Computed at the ceilings (WCAG ratio):

| Text or mark | Desk card, bare glass (0.065) | Desk card, platter | Bar capsule, bare glass (0.05) |
|---|---|---|---|
| Ink 95% | 8.4 | 11.4 | 9.7 |
| Secondary ink 74% | 5.1 | 6.6 | 5.7 |
| Waiting amber | 4.4 | 6.1 | not used |
| Limit red (ring, track: graphics) | 3.2 | 4.4 | 3.7 |
| Finished green (check: graphic) | 4.8 | 6.5 | 5.5 |

State glass at strength 0.88, worst of glass underneath at black or at the bar ceiling:

| Surface | Primary ink | Secondary ink |
|---|---|---|
| Waiting (yellow), dark ink | 9.4 | 7.0 |
| Finished (green), dark ink | 7.0 | 5.6 |
| Blocked (red), white ink | 5.8 | 5.2 |

Amber text only appears on a platter, and no red text is drawn on neutral glass, so every text placement is at 4.4:1 or more. Red and green on bare glass are graphics, which need 3:1.

### Named Rules
**The Legible Glass Rule.** Neutral glass is held under a luminance ceiling, not tinted by a fixed alpha, so contrast holds on any wallpaper. Never raise the ceilings or lower a tint's strength without rerunning both contrast tables.

**The Soft Bar Shadow Rule.** The shadow is 0.24 on the desktop and at most 0.08 on the taskbar, so the bar beneath reads as Windows draws it.

**The Untouched Taskbar Rule.** The stock Windows taskbar, its icons, tray and clock are never restyled, recoloured or covered. Islands sit in its empty space.

## Shapes

Everything is a rounded rectangle in one signed-distance field. The capsule is a full pill (radius 16 px on a 32 px height). The head is a rounded rectangle with radius 24 px (or half its height, whichever is smaller). The neck is up to 46 px wide (never wider than head width - 8 or capsule width - 30), radius up to 8 px, overlapping both ends by 4 px.

Shapes of the same island are joined by a polynomial smooth minimum with k = 16 px, which produces the fillet where the neck meets capsule and head; the lens follows the fillet, so the join bends light like one piece of glass. Shapes of different islands are joined by a hard minimum, so neighbouring islands never melt together. The head also clips its content to its current animated size with the same 24 px radius.

**The One Shape Rule.** Capsule, neck and head are one continuous shape. A card never appears as a separate window detached from its island.

## Components

### Island (compact capsule)
- **Shape:** full pill, 32 px tall, width fitted to content.
- **Content:** one view at a time. Views swap by blur-and-fade: outgoing fades and blurs to 5 px in 100 ms and scales to 0.9 over 150 ms (ease-out); incoming fades and unblurs in 220 ms on `cubic-bezier(.16,1,.3,1)` and scales up over 380 ms on the spring curve `cubic-bezier(.3,1.32,.4,1)`, both after a 60 ms delay.
- **Day views:** London time | SF time | calendar glyph, next event name, minutes to it.
- **Claude views:** idle (mark, "5h", percent, ring; neutral glass, ring red at 80% or more), waiting (dark mark, "Needs you", pulsing dark dot; Waiting Glass), done (drawn check, project, "done in 4m 12s"; Finished Glass for 8 s, then neutral glass with a green check), blocked (full white ring, "Limit reached", reset time; Blocked Glass).
- **Focus:** 2 px white outline, 3 px offset. Enter or Space acts as a click.

### Head card
- **Corner Style:** 24 px.
- **Background:** Liquid Glass, per Elevation & Depth.
- **Internal Padding:** 16 px / 18 px.
- **Kinds:** permission (alert, holds an action), meeting (alert, information only), Claude detail and day detail (hover detail).
- **Header:** glyph and title on the left, one quiet text on the right ("2 sessions"), then the gear in the top right corner when the island has settings.
- **Body:** sections stacked under the header, 8 px apart, each split from the next by a hairline. Rows first, tiles next, meters at the foot. See Card sections.
- **Decision queue:** with several prompts waiting, only the first opens its prompt and buttons, with "1 of 3" in 12 px secondary ink at the right of its row. The others stay plain rows with the amber dot. After an answer the card springs to the next prompt's size in place; it does not sink and rise again.

### Card sections
- **Tiles:** up to three per line, splitting the card width with 4 px between them and 8 px inner padding. Each tile is a 12 px label in secondary ink, a value in Segoe UI Variable Display 22 px at 600 on a 30 px line, and a 12 px note in secondary ink (offset, day change). Tabular figures, so a ticking clock never shifts. No platter: tiles sit straight on the card glass, and a tile with an action gets the row's hover pad.
- **Meters:** one 26 px line per limit: 12 px label in secondary ink, a 5 px track (16% white, fully rounded) at least 96 px long, the value in 13 px at 600, then the note in 12 px secondary ink ("resets 14:15"). The fill is white below 80% and limit red at 80% or more, like the usage ring. 10 px between the parts.
- **Player:** 320 px wide at least. A 64 px art square with a 10 px radius at the left, 14 px before the title (13 px at 600) and the artist (13 px, secondary ink), centred on the art. 16 px below, a 4 px progress track across the card, its fill clipped from the right and run on by the compositor in a straight line while playing; the time played and the length sit under it in 12 px secondary ink. Then a row of round buttons 24 px apart: 38 px ghost discs for back and forward (17 px glyphs), a 48 px solid white disc for play or pause (21 px glyph in dark ink). A control the source lacks is drawn at 32% opacity. At the foot a 32 px row: a 16 px speaker in secondary ink with a 28 px hover pad, the 4 px volume track, a 12 px white knob with a hairline edge, and the level in 12 px secondary ink. Muted dims the fill and knob to 32% and reads "Muted".
- **Hairline:** a 1 px rule of 11% white between two sections.
- **Merged card:** one header naming every member ("World clock · Markets"), then each member's sections in member order, rows capped at three per member.

### Gear and the settings panel
- **Gear:** a 16 px outline gear (body ring 4.6, hub 1.9, eight teeth, 1.4 px stroke, round caps) in secondary ink, centred in a 28 px square at the header's right end. Hover fades in a 28 px disc of 10% white behind it in 120 ms, the same pad as a menu row.
- **Panel:** the right-click menu's panel recipe, anchored at the gear on the card's top edge instead of the pointer, so it rises from the gear and stays clear of the card. Submenus, keys, refusals and the close are the menu's. The card stays risen under it and does not start its close timer while the panel is open; when the panel closes, the card's normal linger starts again.

### Right-click menu
- **Holds:** what belongs to the dock: "Settings" (opens the gear panel), Merge with, Split apart, Show, Pause alerts, Glass refraction, Open log, Quit. An island's own settings live behind its gear.
- **Panels:** Liquid Glass, per Elevation & Depth, one panel per menu level: 16 px corner radius, 6 px padding, at least 180 px wide.
- **Rows:** 32 px tall, 13 px text in ink, a 16 px slot for the check mark, labels clipped at 40 characters. A row with a submenu ends in a chevron in secondary ink. Separators are 9 px tall with a 10% white hairline inset 12 px.
- **Hover:** a 10% white pad with a 10 px radius fades in under the pointer in 120 ms, glides from row to row (0.32, 0.86) and fades out in 140 ms. Hovering a row with a submenu opens it after 220 ms.
- **Placement:** the menu opens from the pointer, to its right and above it, kept 4 px clear of the taskbar and the screen edges; near the right edge it opens to the left. A submenu sits 10 px beside its row, on the side its parent opened to, flips when the screen ends, and is pulled up when it is too tall.
- **Rise:** each panel grows from a 28 x 20 droplet at the pointer or its row, width (0.5, 0.76) and height (0.52, 0.78); 60 ms later its content fades in (0.3, 1) with scale 0.94 to 1 and blur 7 px to 0. Panels join with the same smooth union as island and card, so a submenu buds out of its parent's edge and pinches off as it grows.
- **Close:** content fades out (0.15, 1); 60 ms later the panel shrinks to nothing (0.34, 0.92).
- **Refusal:** a refused pick keeps the menu open and shows the reason in a 248 px glass note beside the item, 14 px / 11 px padding.
- **Keys:** Up and Down move and wrap, skipping separators; Home and End jump; Right or Enter opens a submenu; Enter or Space picks; Left or Esc goes back a level, and Esc on the top level closes. A click off the menu or switching to another window closes it.

### Buttons (permission card only)
- **Shape:** 30 px tall pill (15 px radius), 15 px horizontal padding, 13 px at 600.
- **Solid:** white, black text; hover `solid-white-hover`. Used for "Allow once".
- **Ghost:** ghost platter with a 1 px inset hairline, ink text; hover `platter-ghost-hover`. Used for "Deny" and, when Claude offers a rule, "Always allow".
- **Order:** right-aligned, the solid button at the right end: Deny, Always allow, Allow once. A question's options follow the same rule, its first option solid at the right.
- **Press:** scale to 0.93 in 80 ms, release on the spring curve over 240 ms. The action fires 110 ms after the press starts. Native: the button presses in on mouse down and the answer goes on mouse up.

### Chips
- **Waiting:** amber text on the platter, 24 px tall, 12 px radius, 12 px at 600, live elapsed time.
- **Neutral:** ink on the platter. Used for the meeting countdown.

### Usage ring and track
- **Ring:** 16 px, radius 6.8 in an 18 viewbox, stroke 2.4 px with round cap, starting at 12 o'clock. Track in ring-track, value in white below 80% and red at 80% or more (300 ms colour change). Value changes spring (0.9 s, 0.9).
- **Track:** 5 px tall, 3 px radius, raised fill, same white / red fill rule.

### Result pill (signature)
On answer, the permission card's content fades out (150 ms, blur 6 px, scale 0.97 on a 340 ms spring) while a compact result fades in over it (340 ms spring transform): a 30 px glyph in a tinted circle, "Allowed" or "Denied" at Title Large, one muted line below. The check draws in 260 ms after a 160 ms delay. At the same moment the head springs to 64 px tall and fits its width to the text (0.42 s, 0.8), and the strip changes to its resting view. The pill sinks after 1500 ms authored (1080 ms at tempo).

### The rise (signature motion)
- **Rise from rest:** stem swells 4 px; head bottom springs from 10 px below bar centre to 4 px above the bar top (0.36, 0.8) starting from a 28 x 20 droplet; at 70 ms width (0.52, 0.74) and height (0.54, 0.76) spring to card size; at 230 ms content fades in (0.32, 1) with scale 0.94 to 1 and blur 7 px to 0.
- **Swap while risen:** content fades out (0.12, 1); at 110 ms the card swaps and springs to its new size (0.5, 0.76 / 0.5, 0.78); 140 ms later content fades in (0.3, 1).
- **Sink:** content fades out (0.15, 1); at 70 ms width and height spring back to 28 x 20 (0.4, 0.88); at 200 ms the head drops into the stem (0.32, 0.92); at 380 ms the stem bounces 3 px.
- **Stem swell:** the stem grows by the swell amount x 1.5 on each side horizontally and x 0.75 on each side vertically, springing out (0.16, 0.8) and, 110 ms later, back with an underdamped return (0.5, 0.42) so it overshoots slightly and catches.
- **Hand over:** when the pointer moves to another island while a card is open, the open card leaves fast: content fades out (0.1, 1) while width and height spring to the 28 x 20 droplet and the head drops into its stem, all critically damped (0.18, 1.0). 170 ms later, wall clock, the new island's card does a full rise from rest out of the new island. If the pointer has already left the new island by then, nothing rises. The card never slides sideways between islands.

All values above are authored; the build plays them at TEMPO 0.72.

### Alert and hover behaviour
- **Alert hold:** permission and meeting cards fold back into the strip after 7000 ms with no hover over the island or focus inside the card. Leaving restarts the 7000 ms hold.
- **Pending permission:** while a permission is unanswered the strip keeps "Needs you". Hovering (after the delay) or clicking the strip re-raises the permission card.
- **Amber pulse:** the dot pulses 4 times, 1.5 s each (opacity 1 to 0.4, scale 1 to 0.72, ease-in-out), on each rise and each fold, then holds solid.
- **Finished:** "done" stays in the strip until the user has seen it: when a card that showed the done row closes, the strip goes back to its resting view. Its green glass lasts 8000 ms from when the view first shows, so a finish that lands while a permission is pending still gets its full glow after the answer.
- **Blocked:** holds until the 5-hour window resets, then the strip returns to its resting view. The mock compresses this to 6000 ms, after which usage drops to 4% to stand in for the reset.
- **Strip priority:** waiting, then blocked, then done, then idle.
- **Quiet mode:** in Windows Do Not Disturb, Focus, presentation mode or quiet hours, alert cards do not rise by themselves and the dot does not pulse. The state glass still changes colour, and hover or click still opens detail.
- **Fullscreen:** islands hide while a fullscreen app or game runs.
- **Hover detail:** opens after 300 ms of hover; the wait restarts while the pointer moves faster than 6 px per event. Leaving the island and card closes a detail card after 260 ms. Click toggles. Escape folds every risen card.
- **One head at a time:** opening a head sinks any other island's head, with the hand over. A hover detail never displaces a risen alert on another island.
- **Auto-rise:** an island that turns Attention rises its card by itself, outside quiet: it holds 12 s when the card carries a prompt and 6 s otherwise, and a prompt the source is holding keeps it risen until answered.

The alert hold, pulse, hover, finished glow and blocked times are wall-clock values and are not scaled by TEMPO.

### Reduced motion
Springs become critically damped and fast (0.16 s, 1.0, then x TEMPO), scheduled delays drop to 0, the stem swell is skipped, CSS crossfades take 10 ms, digits change in place, and the amber dot is solid with no pulse.

## Do's and Don'ts

### Do:
- **Do** render every island as Liquid Glass under its luminance ceiling, with the top-left specular rim and the soft shadow.
- **Do** switch the ink with the surface: dark on yellow and green glass, white on red and neutral glass.
- **Do** put coloured text and secondary controls inside cards on a dark platter (The Platter Rule).
- **Do** use a spring for every change of size or position, with the response / damping pairs recorded above, scaled by the one TEMPO constant.
- **Do** swap content with blur and fade; never cut or slide text without blur.
- **Do** fit the capsule width to its content and spring it when the content changes.
- **Do** use tabular figures for every time, countdown and percentage.
- **Do** fold alerts back into the strip after 7000 ms without hover or focus, and keep the pending state readable in the strip.

### Don't:
- **Don't** use amber, red, green or terracotta for anything except their one meaning (The One Meaning Rule).
- **Don't** colour an upcoming meeting; use full ink at weight 600.
- **Don't** put actions anywhere except the Claude permission card; the meeting card shows information only.
- **Don't** tint neutral glass with a fixed colour or alpha; it takes its hue from the backdrop and its darkness from the ceiling. Only the three state colours may tint, and only the Claude capsule.
- **Don't** restyle, recolour or cover the stock Windows taskbar, or shadow it above 0.08.
- **Don't** let two islands melt together; smooth union stays within one island.
- **Don't** animate an idle island.
- **Don't** ship the wallpaper, the taskbar screenshot, the blue bar fill, the tray clock imitation or the mock panel; they are the founder's personal stage.

## Open Questions

- **Product name.** Unresolved; "Taskbar Islands" is the mock's working title.
- **Light taskbar rendition.** Not designed. Islands are only specified on the dark/accent taskbar; the glass dim targets assume white text.
- **Narrow gaps.** How islands share or fold when apps fill the taskbar is not designed.
- **Native backdrop.** The mock samples a static wallpaper and taskbar capture. The Rust spike draws tier 1 (the system host backdrop, toned, with a lens band and a lit rim but no bend; see Native recipe) over the real taskbar. Tier 2 (desktop capture with the mock's lens) is built and on by default, with a switch back to tier 1 (see Native recipe, tier 2); whether its cost is worth the bend is open (`spike/NOTES.md`, Refraction cost). Both tiers are described in `DESIGN-BRIEF.md`.
- **Taskbar forms.** Left and right bars get a 32 px circle with the icon only; what it shows per state is not designed. Cards that open downward from a top bar or sideways from a side bar are not designed.
- **Several Claude sessions.** The card queues several waiting prompts (see Head card, Decision queue). The strip still shows one state with a "+1" count; whether it should show how many are waiting is not designed.
- **Performance.** Target: memory under 20 MB, near-zero idle CPU. The spike measured 0 idle CPU and 9.3 MB private memory (35 MB working set, mostly shared system DLLs) with one island and no cards.
