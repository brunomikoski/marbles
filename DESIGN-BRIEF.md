# Design brief: Taskbar Islands (working name)

For an outside designer, human or AI, doing a design pass. Read this file first; it stands on its own. Three other files give the detail:

- `DESIGN.md`: every token, size, colour, timing and rule, recorded from the mock.
- `PRODUCT.md`: product context, users, positioning, data sources.
- `mock/index.html`: the motion mock. Serve it with `python -m http.server 5178 --directory mock` and open http://localhost:5178. Press F11 on a 4K screen for 1:1. Keys: 1 permission, 2 session finishes, 3 usage limit, 4 meeting, A auto-play, Z close-up.

Captures of the mock are in `.impeccable/review/`. They show the founder's own desktop (wallpaper and taskbar screenshot). That desktop is the test stage, not product art.

## 1. The product

A paid widget system that lives in the empty space of the Windows 11 taskbar. The first widgets are Claude Code status, world clocks and the next calendar event. PC performance, a crypto price and third-party widgets come later. Anyone can build widgets through an MCP server and a local API.

**Users.** Developers on Windows who run AI coding agents (Claude Code, Codex) and want agent state, usage limits and their day at a glance. Windows customizers who care how their desktop looks.

**Why people would pay.** It looks and moves better than the free rivals (WidBar, Taskbar Widgets, Pulsar, QiDock, lumabar, Panels), which look like stock Fluent, gamer neon or Task Manager graphs. It is agent-native: an agent can push to it, and Claude Code hooks feed it. It is built in Rust to be featherweight; under 20 MB of memory is a target, not a measured result.

**Principles.**
1. Beauty is the product: every pixel of a 48 px strip is considered, and motion explains every state change.
2. Glance first, detail on demand.
3. Never in the way: never cover a taskbar button, never steal focus, step aside for fullscreen.
4. Light by construction: idle means near-zero CPU and no animation.
5. Open to agents: anything a widget shows, an agent can push.

## 2. Where it lives

- The Windows 11 taskbar is 48 logical px tall. Each island is a 32 px capsule centred in it, placed in the empty gap beside the app icons. In the mock both islands sit right-aligned before the tray.
- On the founder's screen (3840 x 2160 at 125%, centred taskbar) the gaps are about 1200 and 980 logical px. They shrink as apps open.
- Cards rise out of the capsule onto the desktop, their bottom edge 4 px above the taskbar. Cards are up to 380 x 196 px.
- The design must hold on any wallpaper (bright, dark, busy), in Windows dark and light mode, with any accent colour, on several monitors, at 100% to 200%+ scaling, with left-aligned or centred taskbar icons.
- **Taskbar forms.** Windows 11 docks the bar at the bottom. Top, left and right bars come from Windows 10 and shell tools, and Windows reports the edge either way. On a bottom or top bar the Claude island is the wide capsule, right-aligned in the gap nearest the tray. On a left or right bar it becomes a 32 px circle with the icon only, in the bottom-most gap. A horizontal gap too narrow for the widest state also gets the circle.
- **Rise direction.** Cards rise away from the screen edge: up from a bottom bar, down from a top bar, to the right of a left bar, to the left of a right bar. Only the upward rise is designed.
- **Auto-hide.** The island slides out with the bar and hides when less than half the bar is on screen.
- **Do Not Disturb.** In Do Not Disturb, Focus, presentation mode or quiet hours nothing rises or pulses by itself. The capsule still changes colour, so the state is there when the user looks, and hover or click still opens detail.
- **Fullscreen.** Islands hide during fullscreen apps and games.
- Only the dark/accent taskbar is designed so far. Light mode is not.

## 3. What v1 shows

**Day island.** Strip: London time, SF time, next event name and minutes to it. Hover opens the day card: three world clocks with day/night glyph and offset, then a three-row agenda. Two minutes before a meeting, a meeting card rises by itself. It shows information only.

**Claude island.** Strip: the state of the user's Claude Code sessions and the 5-hour usage. Hover opens the Claude card: a session list and the 5-hour and weekly usage bars. When Claude asks for permission, the permission card rises with the project, the command, a "Waiting m:ss" chip and two buttons, Deny and Allow once.

**Later, not designed yet:** the other widgets, user arrangement (order, size, spacing), folding when space runs out, settings, onboarding (installing the Claude Code hooks).

## 4. Interaction model

- The strip is glanced at, not operated: one line of state per capsule, readable in under a second.
- **The rise** is the signature move. The capsule swells, a droplet buds from its top, a neck stretches and the head springs open into a card. Capsule, neck and card are one continuous shape (a signed-distance smooth union). On close the card sinks back into the capsule.
- Detail cards open after 300 ms of hover, or on click, and close 260 ms after the pointer leaves.
- Alert cards (permission, meeting) rise by themselves and fold back after 7 s with no hover or focus. The pending state stays readable in the strip.
- The only action from the taskbar is answering a Claude permission prompt. The card then turns into a result pill ("Allowed" or "Denied") and sinks.
- One card open at a time. Escape folds every card.

## 5. Claude island states

| State | Trigger (data source) | Strip shows | Glass | Ink | Lasts |
|---|---|---|---|---|---|
| Idle | nothing needs the user | Claude mark, "5h", percent, ring | neutral | white | default |
| Usage warning | 5-hour usage at 80% or more (status line JSON) | same as idle, ring turns red | neutral | white | while at 80% or more |
| Waiting | Notification hook (permission_prompt or idle_prompt), PermissionRequest hook | dark mark, "Needs you", pulsing dot | light yellow | dark | until answered |
| Finished | Stop hook | check, project name, "done in 4m 12s" | green for 8 s, then neutral with a green check | dark, then white | until the user opens the island |
| Blocked | 5-hour usage reaches 100% (status line JSON) | full ring, "Limit reached", reset time | deep red | white | until the window resets |

Priority when several apply: waiting, then blocked, then finished, then idle. "Working" is deliberately not shown in the strip.

Data caveats:
- The usage limits come from the Claude Code status line JSON (`rate_limits.five_hour` and `seven_day`, with `used_percentage` and `resets_at`). They exist only on Pro and Max plans and only while a session runs. A "usage unknown" state is not designed.
- Answering from the taskbar is planned through the PermissionRequest hook returning allow or deny. The Rust spike must confirm this. How the island learns that the user answered in the terminal instead is not settled.
- Errors (session crashed, hooks not installed, Claude not running) have no confirmed signal and no design.

The Day island never changes colour. An upcoming meeting is shown by weight, not colour: within 5 minutes its label goes from secondary ink to full ink at weight 600.

## 6. Current visual design (summary)

All exact values are in `DESIGN.md`.

- **Material: Liquid Glass.** At rest each island shows the backdrop through it: blurred, a little saturated, held under a luminance ceiling so white text always reads. Within 9 px of the edge the backdrop bends like a lens, with a faint chromatic fringe. A thin specular rim catches a light from the top left, and a soft shadow falls on the desktop (very faint on the taskbar).
- **State glass.** Only the Claude capsule tints, in the three colours above. The colour climbs the neck and fades into the bottom edge of a risen card; the card body stays neutral.
- **Colour has one meaning each.** Amber/yellow: Claude waits on you. Red: usage at 80%+, or blocked. Green: the work goes ahead (finished, or allowed). Terracotta: the Claude mark. Everything else is white at 95%, 74% or 34%.
- **Type.** Segoe UI Variable Text and Display, so it reads as part of Windows. Tabular figures everywhere. The strip is 13 px; hierarchy comes from weight (400 vs 600) and ink strength, never size. Cascadia Mono only for the command.
- **Motion.** Every size or position change is a spring given as (response, damping). One constant, TEMPO = 0.72, scales all springs and scheduled delays. Content swaps blur and fade. Changing digits roll. An idle island never moves. Under reduced motion the springs become fast and critically damped and the decorative motion stops.
- **Contrast.** Every text placement is 4.4:1 or more and every graphic 3:1 or more in the worst case. The tables are in `DESIGN.md`, Elevation & Depth.

## 7. What the native app can build

The shipping app is native Rust (windows-rs), with no browser engine. It draws through the Windows compositor. The mock is a browser stand-in, so not everything in it carries over the same way.

Confidence key:
- **Known:** a standard, documented Windows API used this way by other apps.
- **Spike:** believed possible; the Rust spike must prove it.
- **Risk:** may not work well or may cost too much.

| Mock feature | Native approach | Confidence |
|---|---|---|
| Transparent, always-on-top overlay that never takes focus | Borderless tool window (`WS_EX_TOOLWINDOW`, `WS_EX_NOACTIVATE`, `WS_EX_TOPMOST`) with DirectComposition content | Known |
| Staying above the taskbar | The taskbar raises itself when clicked; the overlay re-asserts its z-order when the foreground window changes, or is owned by the taskbar | Proven by the spike: re-raising on foreground change keeps the island visible through taskbar clicks; ownership is not needed |
| Finding the empty gaps | UI Automation on the taskbar window (`Shell_TrayWnd`) to read button positions, along X on horizontal bars and Y on vertical ones | Proven by the spike on a bottom bar. The gap moves when tray icons or apps come and go: the spike re-checks every 1.5 s with one cached query (about 4 ms); production should listen for UI Automation structure events |
| Taskbar edge, auto-hide, moves | `SHAppBarMessage` (`ABM_GETTASKBARPOS`, `ABM_GETSTATE`), appbar notices (`ABN_POSCHANGED`, `ABN_STATECHANGE`) and a location-change event hook on the taskbar | Proven by the spike in Windows Sandbox: top, left, right, small buttons and auto-hide. Side bars get the 32 px circle. Small buttons shrink the bar to 40 px, so the capsule height follows the bar: min(32, bar - 8) logical px |
| Clicks pass through empty parts of the overlay | Toggle click-through by hit-testing the shape, or resize the window to the shapes each frame | Spike |
| Anti-aliased shape, smooth union, neck | Port of the mock's shader to a D3D11 pixel shader, drawn into a DirectComposition swap chain with premultiplied alpha | Known |
| Springs, drawing only while something moves | Composition natural-motion springs run inside DWM, so our process does no work per frame. Composition's `Period` is 1/ω: period = response / 2π | Proven by the spike: 0 idle CPU, timing matches the mock |
| Segoe UI Variable, tabular figures, crisp at any DPI | DirectWrite with the `tnum` font feature, drawn by Direct2D on a software (WARP) device into composition surfaces | Proven by the spike. WARP keeps private memory at 9 MB against 60 MB on the GPU device; text only re-renders on a state change |
| Blur-and-fade content swaps, rolling digits | Direct2D: text drawn to an offscreen surface with a Gaussian blur effect; digits clipped and translated | Known, with a GPU cost per animated frame; the blur can be dropped if the spike shows it is too expensive |
| Neutral glass, tier 1 "system glass" | Windows' own acrylic pipeline: the composition host backdrop brush (opened to Win32 apps by `DWMWA_USE_HOSTBACKDROPBRUSH` on Windows 11) plus saturation and tint effects, masked to the island shape | Proven by the spike in a no-activate tool window over the taskbar. Live blur that follows the system. No lens, no chromatic fringe, no structure-preserving dim. Windows chooses the blur radius (believed fixed; to confirm) |
| Neutral glass, tier 2 "full Liquid Glass" | Capture the screen under the islands (DXGI Desktop Duplication or Windows.Graphics.Capture), hide our own window from capture (`SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE`), run the mock's shader on it | Spike, leaning Risk. GPU and memory cost while the backdrop changes; the backdrop trails moving windows by about a frame; protected video shows black; must still fit the memory target |
| Tier 0, opaque | Solid fill when Windows "Transparency effects" is off, in high contrast, or when the GPU path fails | Known |
| State glass tint | A colour mix in any tier | Known, cheap |
| Specular rim, inner shading, shadow | Drawn by the island shader in every tier | Known |
| Reduced motion | Follow the Windows "Animation effects" setting (`UISettings.AnimationsEnabled`) | Known |
| Transparency off | Follow "Transparency effects" (`UISettings.AdvancedEffectsEnabled`): opaque glass, state tints stay | Known |
| Hide during fullscreen apps and games | Appbar `ABN_FULLSCREENAPP` notice, backed by `SHQueryUserNotificationState` | Proven by the spike |
| Do Not Disturb and Focus | Three readings at alert time: `SHQueryUserNotificationState` (quiet time, presentation, busy), `FocusSessionManager.IsFocusActive` (Focus sessions) and the shell's Focus Assist state (undocumented WNF) | Spike result: only the undocumented WNF Focus Assist profile flips with Windows 11 Do Not Disturb (0 to 1); the two documented readings do not. Works today, could break in a Windows update, so keep all three and treat any one as quiet |
| Several monitors, per-monitor DPI | Standard Win32 APIs | Known APIs; behaviour not designed |
| Keyboard answer to the permission card | Needs the card to take keyboard focus, which conflicts with "never steal focus" | Design question |

What this means for the design:
1. The design must look finished in tier 1 (no lens) and in tier 0 (opaque). The lens and chromatic fringe are a bonus that only tier 2 delivers. Nothing may depend on them.
2. Shape, colour, ink, opacity and transforms are cheap in every tier. Blur radius, refraction and the structure-preserving dim exist only in tier 2.
3. Prefer animating shape, opacity, colour and transforms. Effects that re-render large offscreen surfaces every frame cost GPU time and battery.
4. The overlay must never cover a taskbar button, and its height above the bar is limited to what the cards need.
5. Idle must cost nothing: no idle animation, and in tier 2 no backdrop refresh while the desktop behind is static.

Mock-only; do not design around these:
- the wallpaper and the taskbar screenshot (the founder's desktop, never shipped), and the tray clock imitation
- the control panel at the top left, the sample data and the "Sample data" tag
- browser CSS blur filters, the 3072 px world scaling and the close-up zoom
- the flat boxes shown when WebGL2 is missing

## 8. Hard rules to keep

1. Islands live in the taskbar's empty gap and never restyle, recolour or cover the taskbar.
2. One shape per island: a card never detaches from its capsule.
3. Colour carries state only, one meaning per colour. Only the Claude capsule tints.
4. The only action from the taskbar is answering a Claude permission prompt.
5. Every state must read at a glance from across the desk, in under a second.
6. Text at 4.5:1 or more and graphics at 3:1 or more, worst case, on every surface.

## 9. What we want from the design pass

Ranked:
1. **State glass.** Judge the three colours, their strength, the dark/white ink switch, and how the colour meets the card at the neck. Propose better values if you have them; keep the meanings.
2. **Light taskbar.** A light glass rendition with dark ink for Windows light mode, and how state glass works on it. The spike on a light taskbar shows why: the neutral glass becomes a grey pill and the white secondary label nearly disappears, while yellow "Needs you" still reads well.
3. **Several sessions.** What the strip shows with two sessions waiting, one waiting and one finished, or several finished.
4. **Narrow gaps.** What each island folds to when space runs out, and which island gives way first.
5. **Taskbar forms.** The compact circle for left and right bars (what it shows per state), and how cards open downward from a top bar and sideways from a side bar.
6. **Missing states.** Usage unknown (no session running), Claude not running, hooks not installed, session error.
7. **Neutral glass.** Make it read more like Liquid Glass within tier 1 limits.

Not now: the settings and arrangement UI, onboarding, the product name, the other widgets.

## 10. How to hand changes back

- Write changes against `DESIGN.md` token names: colours as hex or rgba, sizes in px, durations in ms, springs as (response s, damping ratio).
- For each change, say which tiers it works in (0, 1, 2).
- Give the worst-case contrast for any new surface and ink pair.
- Mockups are welcome as images; say which state and which taskbar mode each one shows.
- If a change breaks a hard rule in section 8, flag it and say why it is worth it.
