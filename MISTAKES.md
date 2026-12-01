# Mistakes

Mistakes this project has already made once, each with the rule that keeps it from happening again. Add an entry when a bug took more than one try to find, or when the cause would surprise the next person. Newest first.

## Swept another session's work into a commit

Two agent sessions edited one checkout at the same time, and `git add -A` would have committed the other session's half-done files.
**Rule:** stage only your own files and hunks. Never switch branches, stash or reset in a shared checkout.

## Test clicks landed 25% off

A test script posted a click at (70, 142) to the card, and the dock received (87, 178). The script was not DPI aware, so Windows scaled its coordinates by the 125% display scale.
**Rule:** tools that post window messages or read window positions call `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` first. Better: use `dock press <key>`, which needs no pixels.

## The card closed before the prompt could be answered

A card that opened by itself for a waiting prompt closed about 3 seconds later, before the user reached the buttons.
**Rule:** the close timer skips a card that holds buttons. A card closes on its own only when nothing on it waits for an answer.

## A session stayed "needs you" forever

A fake test session asked for permission and never sent PostToolUse, so it stayed amber after the test ended.
**Rule:** every test that starts a session ends it with SessionEnd, or runs on its own test dock (`SMART_DOCK_PORT`).

## Springs ran 6.3 times too slow

Composition's spring `Period` is 1/ω, but the mock's "response" is 2π/ω.
**Rule:** `Period = response / 2π`. Check timing against the mock before tuning by eye.

## A width froze inside an animation

An ExpressionAnimation copies scalar parameters when it starts, so a window-width parameter went stale and clipped the capsule.
**Rule:** reference live visuals (`root.Size`) or a `CompositionPropertySet` in expressions, never a scalar set once.

## The island covered the tray

The taskbar gap was only measured again when the taskbar moved, so a wider tray (the Do Not Disturb bell) slid under the island.
**Rule:** measure the gap again on a timer, and apply the result only when it changes.

## The taskbar rose above the island

The taskbar sometimes moves above other topmost windows with no click at all.
**Rule:** a 250 ms check walks the z-order and raises the island again, and logs each drop.

## The exe would not start on a clean Windows

`VCRUNTIME140.dll` is not on a fresh install.
**Rule:** link the C runtime statically (`spike/.cargo/config.toml`). Test on Windows Sandbox before calling a build portable.
