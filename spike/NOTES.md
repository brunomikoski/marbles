# Island spike

Throwaway. It answers one question and then gets deleted or parked on a branch; the real app starts fresh.

**Question:** can native Rust with Windows.UI.Composition draw the mock's glass Claude island over the real taskbar, cheaply, on every taskbar form, while respecting auto-hide, fullscreen apps and Do Not Disturb?

## Run it

```powershell
cargo run --release
```

- Left-click the island to cycle: Idle → Needs you (yellow) → Done (green for 8 s, then neutral) → Limit reached (red) → Idle.
- Right-click the island, or click its tray icon, for the menu: Next state, Pause alerts, Open log, Quit.
- `cargo run --release -- owned` makes the taskbar the window's owner (second z-order strategy).
- `cargo run --release -- gpu` draws text on the GPU device instead of WARP.
- Log: `target/release/island-spike.log`. Each alert state logs the three Do Not Disturb readings and whether it went quiet.

## Results on the founder's PC

3840 x 2160 at 125%, Windows 11 build 26300.

| Check | Result |
|---|---|
| Glass in a no-activate tool window over the taskbar | Works. The host backdrop brush gives a live blur of the bar behind the capsule. |
| Finding the gap | Works. UI Automation found the gap between the app icons and the tray; the island sits right-aligned 12 px before the tray. |
| State glass | All four states render as in the mock: neutral, yellow with dark ink, green with dark ink, red with white ink. Yellow strength is 0.96 here (settles at #F5CE5D on this bar); the mock uses 0.88 plus a luminance lift the native mix lacks. |
| Spring timing | Composition's spring `Period` is 1/ω, while the mock's response is 2π/ω, so the first build ran every spring 6.3x slow. With period = response / 2π, the tint is half-risen at about 95 ms and 90% at about 200 ms, matching the mock. |
| Staying above the taskbar | Works without ownership. Nine taskbar clicks each fired the foreground re-raise and the island stayed visible (Bada watched). The taskbar also rises above the island without any click (caught twice in a minute), so a 250 ms check walks the z-order and re-raises; each drop is logged. |
| Do Not Disturb | With Windows 11 Do Not Disturb on, only the shell's Focus Assist WNF profile flips (0 → 1). `SHQueryUserNotificationState` stays 5 and `FocusSessionManager.IsFocusActive` stays false. Quiet mode engaged: colour shows, nothing pulses. The WNF reading is undocumented. |
| Fullscreen apps | Works. The appbar `ABN_FULLSCREENAPP` notice hid the island and brought it back, twice. |
| Top taskbar | Works on Bada's PC and in Sandbox. |
| Auto-hide | Sandbox: the island hides with the bar, shows when the bar slides in, and hides again when it leaves. |
| Small taskbar buttons | The bar shrinks from 60 to 40 px and the 40 px capsule filled it. Fixed: the capsule is now min(32, bar - 8) logical px, rebuilt when the bar or DPI changes. Sandbox shows the 30 px capsule inside the 40 px bar with room around it. |
| Left and right taskbars | Sandbox: the 32 px circle shows in the bottom-most gap on both, idle and yellow. On Bada's PC nothing showed on the left bar earlier, most likely because the taskbar rose above the island; the 250 ms on-top check handles that (not re-checked on the PC yet). |
| Gap changes (tray icons, apps) | The Do Not Disturb bell widened the tray and the island covered the tray's arrow, because the gap was only rescanned when the bar moved. Fixed: one cached UI Automation query every 1.5 s, applied only when the gap changes. Not yet seen. |
| Idle CPU | 109 ms over 30 s (0.023%) with the 1.5 s gap re-check and the 250 ms on-top check. 0 to 16 ms over 30 s without them. Event-driven tracking (UI Automation structure events) is the production goal. |
| Memory, GPU text device | 60 MB private, 64 MB working set, 29 threads. |
| Memory, WARP text device (default) | 10.2 MB private, 36 MB working set (mostly shared system DLLs), 15 threads. Same pixels. Text only re-renders on a state change, so software rendering costs nothing at idle. |
| Clean Windows | The first Sandbox run failed: `VCRUNTIME140.dll` is not on a clean Windows. Linking the C runtime statically (`.cargo/config.toml`) fixed it; the exe now imports only system DLLs. |
| Light taskbar | Sandbox runs Windows light mode. The neutral glass reads as a grey pill and the white "5h" label nearly vanishes; yellow "Needs you" reads fine. Needs the light rendition, which is an open design question. |
| Exe size | 353 KB release with the static C runtime. |

## Still to test (needs Bada at the PC)

1. Left taskbar on the real PC: does the circle show now? The log counts each time it fell below the taskbar.
2. Turn on Do Not Disturb so the tray grows: the island should step left within 1.5 s.
3. Auto-hide: does hovering the island keep the bar up? (Sandbox cannot hover.)
4. Tray icon menu (in the hidden-icons flyout): Pause alerts, then Next state should stay calm (no pulse).
5. A second monitor, if one is around.

## Sandbox tests

Windows Sandbox runs the same Windows build, clean, so taskbar settings can change there without touching the real PC.

1. `cargo build --release`
2. `Start-Process spike\sandbox\island.wsb`. Keep the Sandbox window visible; it closes itself after about 3 minutes.
3. `spike\sandbox\sheet.ps1 -Dir spike\sandbox\out -Out spike\sandbox\out\sheet.png` builds one image of every case.

`sandbox/run.ps1` sets `TaskbarLocation`, `TaskbarAl`, `TaskbarSize` and the auto-hide byte in `StuckRects3`, restarts Explorer, runs the spike, clicks once to "Needs you" and saves screenshots and logs to `sandbox/out/`. Cases: bottom centred, bottom left, top, left, right, small buttons, auto-hide. Sandbox reports quiet time (first hour of a new user), so it never pulses there.

## Known gaps in the spike

- The window is as wide as the widest state, so its invisible part eats clicks on the empty taskbar to the island's left.
- Primary monitor only.
- No card, so quiet mode only drops the pulse; the log notes that the auto-rise would be skipped.
- The tray icon is the generic Windows application icon.
