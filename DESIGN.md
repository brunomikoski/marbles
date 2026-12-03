---
name: Taskbar Islands (working name)
description: Flat marbles in the taskbar's own colour, in the empty gap of the stock Windows 11 taskbar, that rise into cards when something needs you.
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
  marble: "#323232"
  marble-light: "#FAFAFA"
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

# Design System: Taskbar Islands (working name)

<!-- impeccable:design-map -->
Name: Taskbar Islands (working name)
Colors: primary: marble #323232 (on a plain dark taskbar; taken from the taskbar's colour); secondary: waiting-amber #FF9F0A; tertiary: claude-terracotta #D97757; neutral: ink rgba(255,255,255,0.95); secondary: limit-red #FF6961 (+20 more in the sidecar)
Fonts: Segoe UI Variable Text (strip, strip-value, label); Segoe UI Variable Display (headline, title-large, title); Cascadia Mono (mono)
Spacing: inline-tight 7px, row 8px, island-gap 10px, section 12px, stem-pad 14px, card-pad-y 16px, card-pad-x 18px
Radius: track 3px, command 9px, chip 12px, button 15px, stem 16px, head 24px
North Star: "The Island in the Gap"
Rules:
- The State Glass Rule. Only the Claude island's capsule changes colour, only for the three states above, and the colour always means the same thing as the matching state colour.
- The One Meaning Rule. Amber and yellow mean "Claude is waiting on you", red means "usage at 80% or more, or blocked by the limit", green means "the work goes ahead" (a session finished, or a permission was allowed), terracotta means "this is Claude".
- The Neutral Meeting Rule. An upcoming meeting is not an alert colour.
- The Platter Rule. Coloured text and secondary controls inside a card never sit on bare glass.
- The Weight Is the Emphasis Rule. Hierarchy in the strip comes from weight (400 vs 600) and ink strength (74% vs 95%), never from size or colour.
- (+5 more)
Don't:
- Don't use amber, red, green or terracotta for anything except their one meaning (The One Meaning Rule).
- Don't colour an upcoming meeting; use full ink at weight 600.
- Don't put actions anywhere except the Claude permission card; the meeting card shows information only.
- Don't pick a marble colour by hand; it comes from the taskbar's colour (The Taskbar Colour Rule).
- Don't restyle, recolour or cover the stock Windows taskbar, or shadow it above 0.08.
- Don't let two islands melt together; smooth union stays within one island.
- Don't animate an idle island.
- Don't ship the wallpaper, the taskbar screenshot, the blue bar fill, the tray clock imitation or the mock panel; they are the founder's personal stage.
Map: mock/index.html
Map: DESIGN-BRIEF.md
Map: mock/assets/taskbar.png
Map: spike/src/morph.rs
Map: spike/src/shade.rs
Map: server/src/guide.ts
Map: spike/NOTES.md
Full: .impeccable/design-full.md (read a section when you need its detail)
