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

<!-- impeccable:design-map -->
Name: Marbles
Colors: primary: marble #323232 (on a plain dark taskbar; taken from the taskbar's colour); secondary: waiting-amber #FFD45C; tertiary: claude-terracotta #D97757; neutral: ink rgba(255,255,255,0.95); secondary: limit-red #FF6961 (+20 more in the sidecar)
Fonts: Segoe UI Variable Text (strip, strip-value, title, label); Segoe UI Variable Display (headline, title-large); Cascadia Mono (mono)
Spacing: inline-tight 7px, row 8px, island-gap 12px, section 8px, stem-pad 14px, card-pad-y 16px, card-pad-x 18px
Radius: track 2.5px, command 10px, chip 12px, button 15px, stem 16px, head 22px
North Star: "The Island in the Gap"
Rules:
- The State Glass Rule. A marble leaves its taskbar colour only for the three tones, yellow for Attention, green for Success and red for Alert, and each colour means the same thing on every island.
- The One Meaning Rule. Yellow means "you must act before work goes on", red means "a limit at 80% or more, or work blocked", green means "a task finished or an answer went ahead", terracotta means "this is Claude".
- The Neutral Meeting Rule. A meeting is never red, and stays neutral until 5 minutes before it starts.
- The Platter Rule. Coloured text inside a card never sits on the bare card.
- The Weight Is the Emphasis Rule. Hierarchy in the strip comes from weight (400 vs 600) and ink strength (74% vs 95%), never from size or colour.
- (+3 more)
Don't:
- Don't use amber, red, green or terracotta for anything except their one meaning (The One Meaning Rule).
- Don't colour a meeting more than 5 minutes before it starts (The Neutral Meeting Rule).
- Don't put a button on a marble; a click opens its card or what it shows, and actions live in the card and the right-click menu.
- Don't pick a marble colour by hand; it comes from the taskbar's colour (The Taskbar Colour Rule).
- Don't restyle, recolour or cover the stock Windows taskbar, or cast a shadow on it.
- Don't let two islands melt together except while one merges into the other; smooth union stays within one island.
- Don't animate an idle island.
- Don't ship the wallpaper, the taskbar screenshot, the blue bar fill, the tray clock imitation or the mock panel; they are the founder's personal stage.
Map: mock/index.html
Map: mock/assets/taskbar.png
Map: spike/src/morph.rs
Map: spike/src/shade.rs
Map: spike/src/card.rs
Map: spike/src/island.rs
Map: server/src/guide.ts
Map: spike/NOTES.md
Full: .impeccable/design-full.md (read a section when you need its detail)
