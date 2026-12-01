# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Shipping app: native Windows 11 desktop app in Rust (decided 2026-12-01 for lightness). The bar draws through the Windows compositor, with no browser engine in it. Design prototypes: single static HTML files opened in a browser (agreed for the first motion mock).

## Users

Two audiences, with agents as the hook:

- Developers on Windows who run AI coding agents (Claude Code, Codex) and want agent state, usage limits and their day at a glance without switching windows. The founder is user number one.
- Windows customizers who care how their desktop looks and want clocks, calendar, music and PC stats in the taskbar.

## Product Purpose

A widget system that lives in the empty space of the Windows 11 taskbar. Users arrange and size widgets (Claude Code status, world clocks, calendar, PC performance, crypto price and more), and anyone can build new widgets through the `dock` command-line tool and a local HTTP inbox. It is meant to be sold. Success: people pick it over the free rivals because it looks and moves better, and their agents can talk to it.

## Positioning

The beautiful one: the design-first taskbar widget bar for Windows, with motion that feels good. Two facts back it that no rival has together: it is agent-native (a command line any agent or script can drive, Claude Code hooks) and it is built to be featherweight (Rust; memory target under 20 MB, not yet measured). Free rivals (WidBar, Taskbar Widgets, Pulsar, QiDock, lumabar, Panels) look like stock Fluent, gamer neon or Task Manager graphs.

## Operating Context

- Lives in the gaps of the 48 logical px Windows 11 taskbar, left and right of the app icons. On the founder's centered taskbar (3840x2160 at 125%) the gaps are about 1200 and 980 logical px. Gaps shrink as apps open.
- Glanced at, not operated: the strip must read from across the desk in under a second. Detail opens on hover or click in a popover above the taskbar.
- Must work on every taskbar form Windows reports: bottom, top, left or right edge, centred or left-aligned icons, auto-hide, several monitors and any DPI scaling. Must sit with Windows light and dark mode and the accent colour.
- Respects the user's attention settings. In Do Not Disturb, Focus, presentation mode or quiet hours nothing rises or pulses by itself; the state colour still shows and detail still opens on hover or click. Islands hide during fullscreen apps and games.
- Claude Code data comes from hooks (Notification with permission_prompt or idle_prompt, PermissionRequest, Stop) and the status line JSON (rate_limits five_hour and seven_day, used_percentage and resets_at; Pro and Max plans only, and only while a session runs).

## Capabilities and Constraints

- First widgets: Claude Code status, world clocks, calendar next event, PC performance, BTC price.
- The Claude widget must show without opening anything: a session waiting on the user, a session that just finished, and usage limits. "Working" does not need to show in the strip.
- Fully arrangeable: users set order, size and spacing; lower-priority widgets fold away when space runs out.
- A command-line tool (`dock`) and a local HTTP inbox for third-party widgets, agents and tests. Chosen over an MCP server on 2026-12-01: every agent and shell can run a command with nothing to install, and the test suite drives the same surface.
- A platform with house rules, like Apple's: users customise a little, but every integration shows through the same kinds of island, presentations, parts and tones, written in `GUIDELINES.md`. Each integration is a module behind one interface; the core never knows a source's specifics.
- Three kinds of island: a Main island holding calm widgets (calendar, Claude usage, BTC price, euro in reais), own islands for integrations that can need the user (Claude Code), and activity islands for tasks with a start and an end (Unity recompiling, a DaVinci Resolve render, a local video generation). A business dashboard cycling through numbers all day is a widget with pages.
- Accounts and profiles (planned): one sign-in keeps connections and setups; each PC picks a profile, so a home laptop and a work laptop differ without being set up twice.
- Undecided: product name ("Magic Taskbar" advised against as too close to Magic Dock), price, distribution (Microsoft Store or direct).

## Evidence on Hand

None yet: no users, testimonials, benchmarks or press. Memory and CPU figures are targets until measured; never present them as results.

## Product Principles

1. Beauty is the product: every pixel of a 48 px strip is considered, and motion explains every state change.
2. Glance first, detail on demand.
3. Never in the way: never cover a taskbar button, never steal focus, step aside for fullscreen.
4. Light by construction: animation runs in the compositor; idle means near-zero CPU.
5. Open to agents: anything a widget can show, an agent can push.
