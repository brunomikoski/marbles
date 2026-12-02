# Vision

On the founder's 4K screen the Windows 11 taskbar leaves about 1,200 and 980 logical pixels of empty glass on either side of the app icons. Smart Dock puts that space to work: a quiet strip that shows what needs you, and moves well enough that people pay for it.

## Who it is for

1. Developers on Windows who run AI coding agents and want to know, without switching windows, which agent is waiting on them, what each one is doing, and how much of their usage is left.
2. People who care how their desktop looks and want clocks, a calendar, music and PC stats in the taskbar.

## Why it wins

One bullet per pillar (`PRODUCT.md`, "Pillars").

- **It does what it looks like it does.** Anything that looks clickable, draggable or answerable is, and every word is plain.
- **It looks and moves better.** The free rivals look like stock Fluent, gamer neon or Task Manager graphs. Smart Dock follows one design system with real springs and glass.
- **Anyone can extend it.** Any agent, script or tool can run the `marbles-cli` command or post to the local inbox, with nothing to install. A user asks their own AI client for a new island and the guidelines decide how it looks.
- **It stays light.** Native Rust drawing through the Windows compositor, with no browser engine. Nobody closes it to play a game or render a video. The memory target is under 20 MB; it is not measured on the full app yet.

## Where it is going

1. **Spike (now).** A native island in the taskbar, the Claude Code integration, the card with every session, answering prompts from the card, the `marbles-cli` tool, tests and CI.
2. **Alpha.** Several islands that users drag, resize and merge; the first widgets (clocks, calendar, PC stats, BTC price); settings; the light taskbar look; an installer.
3. **1.0, paid.** A product name, a price and a way to sell it (all undecided); accounts and profiles; third-party integrations built on the CLI and the inbox.

## What it will not do

- Cover a taskbar button, take focus, or stay up over a fullscreen app.
- Rise, pulse or make noise while Windows is in Do Not Disturb, Focus or presentation mode.
- Let an integration draw for itself. Every source shows through the same islands, parts and tones (`GUIDELINES.md`).
- Ship a browser engine to draw a 48-pixel strip.

Details: `PRODUCT.md` for the product, `GUIDELINES.md` for the platform rules, `DESIGN.md` for the look.
