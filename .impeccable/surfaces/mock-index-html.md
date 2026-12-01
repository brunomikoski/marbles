---
version: 1
slug: "mock-index-html"
primary_target: "mock/index.html"
related_targets: []
---

## Scope

Motion mock of the taskbar islands (Claude Code status, world clocks, next calendar event) sitting in the right gap of the founder's real Windows 11 taskbar. Mode: Operate. Single static HTML file; locks look and motion before the Rust build. All session, calendar and usage data in it is sample data.

## Audience and task

Developers running AI agents and Windows customizers. The task is a glance: know in under a second whether a Claude session is waiting, just finished, or close to its usage limit, what time it is elsewhere, and when the next meeting starts. One action is done from the taskbar itself: answering a Claude permission prompt.

## Direction contract

THESIS: The taskbar's empty gap holds Liquid Glass islands that behave like the iPhone's Dynamic Island: anything that needs you rises out of the taskbar as one continuous shape and sinks back when answered. Refuses the category default of static Fluent cards and detached flyout windows.

OWN-WORLD: Liquid Glass capsules that take their hue from the wallpaper and taskbar behind them, bend it at the rim like a lens, and dim it to a fixed luminance so white text stays legible; a specular rim lit from the top left. They sit on the stock Windows taskbar and desktop, nothing else restyled. Segoe UI Variable with tabular figures, white text at two strengths. Colour only carries state: amber waiting, green finished, red near the limit, Claude terracotta for its mark; coloured text inside cards sits on a dark platter. Every size change is a spring on one shared tempo; content swaps with blur and fade.

STORY: The user glances down and reads the 5-hour usage, sees a session waiting or done, sees other cities' time and the next meeting. When Claude asks for permission, the island rises with the command and Allow / Deny; one click answers it without leaving the current window.

FIRST VIEWPORT: The real desktop and taskbar at 1:1. In the right gap, right-aligned before the tray: the Day island (two world clocks, next event) and the Claude island (mark, session state, 5-hour ring). The primary action is Allow on the risen permission card, about 24 px above the taskbar.

FORM: Pinned whole by the user, seed: none (pinned). "something like the Dynamic Island on the iPhone. So for instance, when claude needs your attention. it kinda of morph with a small shape on top of it. It should feel as this magic Apple little bit, but working integrated with windows and as beautifil as iOS" Amended by the user after the first build: "just needs to be a little faster with the animations and stuff" and "Any way we can get a little closer to iOS Liquid Glass? The black just looks a bit too contrastant with the rest"

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Signature move

The rise: the compact island swells, a droplet buds from its top, the neck stretches and the head springs open into a card, joined to the island by a smooth fillet (signed-distance smooth union, drawn in WebGL, the same technique the native build uses in a pixel shader). Reverse on answer.

## Unresolved

Product name. Light taskbar rendition. How several islands share a narrow gap when apps fill the taskbar.
