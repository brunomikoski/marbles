# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Native Windows 11 desktop app in Rust (`spike/`), drawn by the Windows compositor. Design prototypes: static HTML in `mock/`.

## Users

1. Developers on Windows running AI coding agents (Claude Code, Codex, Antigravity) who want to see, without switching windows, which agent waits on them and how much usage is left. The founder is user one.
2. Desktop customizers who want clocks, a calendar, music and prices in the taskbar.

## Product Purpose

Marbles (`Marbles.exe`, `marbles-cli`, marbles.bar) puts the empty taskbar to work. It is meant to be sold: people pick it over the free rivals because it looks and moves better and their agents talk to it.

## Positioning

"Everything that needs you, in the taskbar. Nothing that doesn't." Selling points, in this order:

1. Know what needs you without leaving what you're doing: unlike a toast, the waiting agent stays until answered, and nothing takes focus.
2. Shaped by your own agent: ask your AI client for a marble. No widget store.
3. Your tools, your subscriptions, your machine: no API key, no extra plan, no tokens spent to watch.
4. Light enough to forget: native Rust, no browser engine.
5. The last 20%: answers "why download this when I could vibe-code my own?" in the FAQ, never as a headline.

Claims:

- Never say lightest: Pulsar is native Rust too and claims about 20 MB.
- Never run rivals down as a group ("heavy", "for programmers", "AI slop"). The edge is point 1 across every agent, and the motion.
- Never write "nothing leaves your machine". What leaves it: sign-in (the account and the PC's name to marbles.bar, renewed every 6 hours); calendar, straight to Google; weather, straight to Open-Meteo (or your chosen OpenWeatherMap / WeatherAPI provider) and GeoJS when automatic IP location is picked; prices from CoinGecko and AwesomeAPI; an update check on GitHub every 6 hours; feedback, only on Send, with the setup and the log unless unticked (the log names projects, sessions and tools, never prompts, code or replies).

## Operating Context

- Lives beside the app icons on every taskbar: any edge, alignment, auto-hide, monitor, DPI and theme. Gaps shrink as apps open.
- Glanced at, not operated: a marble reads in under a second; detail opens in a card on hover or click.
- In Do Not Disturb, Focus or presentation mode nothing rises, pulses or sounds by itself; the colour still shows.

## Capabilities and Constraints

- Built: Claude Code, Codex and Antigravity marbles; clocks, calendar, prices, Now playing; drag, merge, split and pull-off arranging, with automatic sizes; settings; sign-in (`server/`, `spike/src/gate.rs`); installer and updates.
- Not yet: PC stats, a profile per PC, the first stable release. Payments and cloud islands are parked (`DISTRIBUTION.md`).
- Never: cover a taskbar button, take focus, stay over a fullscreen app, let an integration draw for itself, ship a browser engine.

## Evidence on Hand

- One tester who is not a developer.
- Measured CPU and memory, with dates, in `spike/NOTES.md`, "Measured". Real dock, 2026-12-04: 11.8 MB private working set 3 minutes after start.
- No testimonials or press. Never present a target as a result; re-measure on a clean install before printing a number.

## Pillars

Every change answers to all four. When two pull apart, find a design that keeps both; if none exists, UX wins.

### 1. UX first

Whatever looks doable is doable: no decorative controls, no dead ends. Human words ("Claude needs you", "in 12m"), never an event name, an error code or a raw value.

### 2. Eye candy

Every state change moves: springs for size and position, crossfades for content. Nothing pops, jumps or flickers. The dock draws every integration, so a user's marble looks like ours.

### 3. Expandable

A user's own AI client builds a marble through `GUIDELINES.md`, `marbles-cli` and the inbox, with no core change. Our integrations get no private shortcut a user's could not use.

### 4. Blazing fast

Events over polling, nothing drawn while hidden, and calls shared, capped and merged by the dock. Nobody closes it to play a game or render a video.
