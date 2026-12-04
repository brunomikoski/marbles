# Mistakes

Mistakes this project has already made once, each with the rule that keeps it from happening again. Add an entry when a bug took more than one try to find, or when the cause would surprise the next person. Newest first.

## An Antigravity hook approved every tool call

The hand-written Antigravity hooks on the founder's PC (`~/.gemini/config/hooks.json`, named `smart-dock`) answered every `PreToolUse` with `{"decision":"allow"}` so Antigravity would let the tool run. In Antigravity that answer approves the call outright, so from 2026-12-02 every Antigravity tool call on that PC skipped the user's own permission rules. The obvious fix, `{}`, is worse: a real `agy -p` turn showed an empty answer denies the tool.
**Rule:** a hook that only listens never changes what the tool does. Before installing hooks into another tool, run one real turn with only the new hook (a workspace `.agents/hooks.json` in a scratch folder, the global file set aside and put back byte for byte) and check a tool still runs under the user's own permission rules. Antigravity's listening `PreToolUse` answers `{"decision":"ask"}`; `setup.rs` tests that no hook of ours answers `allow`.

## A second Marbles ran beside the first and could never sign in

On the first install in Windows Sandbox, two copies of the dock ran at once. The second could not bind the inbox port, logged `inbox off` and drew its own sign-in marble on top of the first; its "Sign in with email" failed with "Marbles is already running" and turned yellow, so sign-in looked broken. Which start came second is not known; nothing stopped any of them, and the Start menu shortcut, the Run entry and the installer's own launch each start a full dock.
**Rule:** one dock per inbox port (`gate::first_dock`, a `Local\Marbles.<port>` mutex taken before the log starts). A second start asks the running dock to open its card (`dock/hello`) and exits. A relaunch (`after <pid>`) waits for the mutex instead of giving up.

## A commit took another session's staged files

Two sessions staged at the same time in the shared checkout. One ran `git commit`, which takes the whole index, so it pushed the other's half-staged work under its own message. The other's staged copies of shared files were built on an older `main`, so the same commit undid lines from two commits pushed in between, and they took a second session to restore.
**Rule:** in this checkout, commit from a private index: `GIT_INDEX_FILE=<temp> git read-tree HEAD`, stage your own blobs into it, then `git commit-tree` and `git update-ref refs/heads/main <new> <old>`, which refuses if `main` moved. Build each shared file from the current `HEAD` plus your own edits, never from a copy taken earlier. Then run `git reset -q HEAD -- <your paths>`: `update-ref` leaves the shared index holding the old blobs for your paths, which read as staged reversals of your commit, and the next whole-index commit would undo it.

## A marble jumped past its neighbour when its text grew

The solver ordered each group by the centre of every saved spot, and the centre was worked out at each marble's current width. A spot only saves the edge the marble hugs, so a marble whose text grew moved its centre inward, past the next marble's, and the two swapped. An AI that moved its new marble beside the user's saw the user's marble pushed 184 px aside once its own text changed. The drag tests never caught it, because they never change a text after a drop.
**Rule:** anything that orders marbles from saved spots works at one width for all (`capsule` in `rail.rs`), never at a width that follows the text. A placement test changes a marble's text after it is placed.

## A package marble left when its file was replaced

The packages watcher read the folder as soon as Windows reported a change. Windows PowerShell's `Move-Item -Force` deletes the old file before it moves the new one in, so the dock sometimes saw `visitors.json` missing, removed the marble and moved the others into its place. The end-to-end test, which renames with Rust, never hit it; one run of a real PowerShell script did.
**Rule:** a folder watcher waits a moment after a change before it reads the folder (`SETTLE` in `catalog.rs`), and a watcher for files that users' scripts write is checked with Windows PowerShell, not only from Rust.

## The Codex marble never saw a turn while it ran

The Codex watcher asked Windows for last-write and file-name changes in `~/.codex/sessions`. Codex keeps a rollout open for the whole session, and Windows reports its appends only as size changes, so the dock heard the file being created and nothing after, not even when Codex exited. Every unit and parity test passed, because they feed the dock events directly; only running the real `codex exec` against a test dock showed it.
**Rule:** a watcher on a file another program keeps open asks for `FILE_NOTIFY_CHANGE_SIZE`. A new integration that reads another tool's files gets a real-run check in `tests/dock.rs` before it ships.

## CI failed on lints the PC never ran

Three pushes in a row failed CI on clippy while `cargo clippy` passed on the PC. CI installs the newest stable Rust on every run (clippy for 1.100), and the PC had 1.93, which lacked two newer lints: `Some(x).filter(|_| ...)` and draining a whole `Vec` into a new one.
**Rule:** Rust is pinned in `spike/rust-toolchain.toml`. Change it on purpose, in its own commit, with the fixes the new clippy asks for.

## A test CLI session posed as this Desktop session

A throwaway `claude` CLI session started from a Claude Desktop session's shell inherited `CLAUDE_CODE_ENTRYPOINT=claude-desktop` and `CLAUDE_CODE_HOST_SESSION_ID`. The dock filed it as Desktop with the parent's host id, so a closing-question answer for it would have been pasted into the parent's message box.
**Rule:** start a test CLI session with every `CLAUDE*` and `ANTHROPIC*` variable removed from its environment, and check that the dock logs it as `Cli`.

## A card looked blurred for a second in every shot

With the founder away from the PC, `marbles-cli shot` showed the card still blurred and fading 1 s after it opened; it should be sharp at 0.4 s. The dock was not slow: its frame took 2 to 7 ms, but `DwmFlush` took about 255 ms, from any process. With the PC idle, Windows composed the desktop about 4 times a second, and the dock caps each frame's step at 34 ms, so its springs ran about 7 times slower in wall-clock time.
**Rule:** before judging motion or frame cost from shots or timings, time `DwmFlush` from a separate process. Over 20 ms means the desktop is throttled: wait for someone at the PC, or judge the motion by its spring tests instead.

## A presence test would have closed every Notepad

A test of "the island shows while its app runs" started Notepad and then ended it with `taskkill /IM notepad.exe`, which ends every Notepad on the PC, the founder's included. The command was stopped before it ran.
**Rule:** a test ends only the processes it started, by their process id (`Start-Process -PassThru`, then `Stop-Process -Id`). Pick an app the founder is unlikely to have open, such as Character Map.

## Each capture session kept 32 MB of GPU memory

Tier 2's cost was measured once per scene, so nobody saw that every Windows Graphics Capture session leaves a monitor-sized buffer behind when it closes. Switching refraction off and on six times took the dock from 113 MB to 304 MB of GPU memory. Releasing the Composition objects, flushing the Direct3D context, draining the frame pool and reusing the device all left it in place (`spike/NOTES.md`, known gaps).
**Rule:** after any change that starts or stops a capture, a device or a surface, repeat it five times and read the dock's `GPU Process Memory` dedicated usage before and after. CPU and private memory alone do not show a GPU leak.

## The refracting glass redrew itself forever

Windows Graphics Capture reports dirty rects for windows excluded from capture too. Every repaint of the glass, and every island pulse that DWM animates, came back as a dirty rect over the glass, which triggered the next repaint: about 50 a second with nothing moving behind the dock.
**Rule:** ignore dirty rects that stay inside the dock's own glass and shadow, and repaint only when a 1/8-scale readback of the region behind the glass has changed. After any capture change, count frames, checks and repaints in the log with nothing moving on screen.

## BeginDraw refused an update rect

On a drawing surface from a Direct3D-backed `CompositionGraphicsDevice`, `BeginDraw` failed with E_INVALIDARG whenever it was given an update rect, even one well inside the surface. Without a rect it works.
**Rule:** call `BeginDraw` with no update rect on Direct3D surfaces and draw into a viewport at the returned offset.

## The glass rim never drew

The island's rim stroke sat in a `ShapeVisual` sized relative to the stage root, which has no size. The visual was 0 x 0, so the stroke never rendered, and nobody noticed because glass without a 1 px line still looks like glass.
**Rule:** give every visual in the stage an explicit offset and size each frame, as the shell's layers get. Zoom into a `marbles-cli shot` to confirm a new line or band is really there.

## Composition refused three lens attempts at runtime

Three ways to bend the backdrop at the edge compiled and then failed when the dock built the effect: "Duplicate effect name", "Backdrop brushes cannot be transformed" and "A layer visual cannot render an effect with backdrop input".
**Rule:** a backdrop brush can only be filtered (colour, blur, mask) on a `SpriteVisual`, never moved or scaled. To mask it by a shape drawn in a layer, render that layer into a `CompositionVisualSurface` and pass it as a surface brush. Give every effect in one graph its own name. Read the dock log after every effect change: these errors only show at runtime.

## A drop shadow painted a black box

A `DropShadow` on a `LayerVisual` in the stage window painted the layer's whole bounds opaque black over the taskbar and the windows behind it, instead of a soft shadow of the shape inside.
**Rule:** in the dock's windows, build a shadow as a blurred, offset copy of the shape (a `LayerVisual` with the Gaussian blur effect from `glass.rs` and an opacity), not with `DropShadow`. Look at a `marbles-cli shot` of every new composition effect before calling it done.

## A UI Automation handler corrupted the heap

Two docks died with heap corruption (0xc0000374 in ntdll) seconds after a taskbar change. windows-rs 0.61 generates `HandlePropertyChangedEvent` with the `VARIANT` passed by value and drops it, so `VariantClear` frees UI Automation's bounding-rectangle array a second time.
**Rule:** never implement a COM callback that takes a `VARIANT` by value with windows-rs `#[implement]`. Use a WinEvent if one covers the change; otherwise write that callback's vtable by hand with a raw pointer.

## The audio listener was freed while Windows still called it

Marbles crashed now and then with an access violation inside `MMDevAPI.dll`, and once by jumping into freed heap. The media watcher dropped its `IMMNotificationClient` right after `RegisterEndpointNotificationCallback`. That call takes no reference of its own (the count stays at 1), so the next audio device notification called a freed object. None of this reached the dock's log; the crashes were found in the Windows Application event log and in the dumps under `%LOCALAPPDATA%\CrashDumps`.
**Rule:** keep every COM callback you register alive in a struct that unregisters it on drop, and never assume a register call holds a reference. When the dock dies with no log line, look in the Application event log (Application Error, event 1000) and in `marbles.crash.dmp` before guessing.

## Swept another session's work into a commit

Two agent sessions edited one checkout at the same time, and `git add -A` would have committed the other session's half-done files.
**Rule:** stage only your own files and hunks. Never switch branches, stash or reset in a shared checkout.

## Test clicks landed 25% off

A test script posted a click at (70, 142) to the card, and the dock received (87, 178). The script was not DPI aware, so Windows scaled its coordinates by the 125% display scale.
**Rule:** tools that post window messages or read window positions call `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` first. Better: use `marbles-cli press <key>`, which needs no pixels.

## The card closed before the prompt could be answered

A card that opened by itself for a waiting prompt closed about 3 seconds later, before the user reached the buttons.
**Rule:** a card that rises for a prompt holds 7 s, the motion mock's hold, and never closes while the pointer is on it. When it sinks unanswered, the island pulses again and a hover brings the prompt back, so the answer is always one hover away.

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
**Rule:** measure the gap again whenever a taskbar child window moves (`EVENT_OBJECT_LOCATIONCHANGE` on `MSTaskSwWClass`, `ReBarWindow32` or `TrayNotifyWnd`), once per burst, and apply the result only when it changes. Never on a timer.

## A marble sat on an app icon after an app closed

The free space was measured once, 200 ms after the taskbar's last event. Windows 11 fires that event when a button is added or removed, then slides and springs the buttons into place for up to 700 ms more with no further event, so the scan often read the buttons mid-slide (`[1477..2336]` when they came to rest at `[1477..2363]`) and the marbles stayed 27 px over the last icon until the next taskbar change.
**Rule:** never trust one reading of a moving taskbar. After each taskbar event, read again every 150 ms and apply a reading only once the next one agrees (`gap::settle`), giving up and taking the last after 2 s.

## The taskbar rose above the island

The taskbar sometimes moves above other topmost windows with no click at all.
**Rule:** walk the z-order 300 ms after every foreground change and taskbar event, and every 5 s as a fallback, because Windows raises no event when another window moves above ours. Raise the island again and log each drop with the check that caught it.

The check later looked only at the window that takes the pointer. Once the stage started drawing the island in a window of its own, the taskbar could slip between the two: opening or closing the hidden-icons arrow left the pointer window on top and the stage under the taskbar, so the island vanished with no drop logged. The re-raise on the foreground event also lost a race: the taskbar rises about 1 ms after that event fires.
**Rule:** check the window that draws, not only the one that takes the pointer. Re-check on the taskbar's focus event, which fires about 2.5 ms after it has risen.

The focus event did not cover every press. Held on the hidden-icons arrow to close its flyout, the taskbar rises at the press but takes focus only when the button is let go, so the island stayed hidden for the whole press: 33 to 167 ms in the founder's recording.
**Rule:** also re-check 10 ms after every foreground change. To line a screen recording up with the log, use the session's wall-clock start at the top of the log and the recording's `creation_time` (ffprobe).

The foreground hook skips the dock's own process, so a focus change the dock made itself started no check. Pull a marble off the dock and the taskbar has focus; right-click, pick Show, and the menu gave focus back to the taskbar, which rose over every marble until the 5 s fallback: 1.3 s in a real right-click run, up to 3.2 s in the founder's log. `marbles-cli menu open` never gets focus (Windows refuses it without real input), so a scripted menu never hands it back and can't show this.
**Rule:** when the menu or the settings popup gives focus back, start the same 10 ms check as a foreground change (`take_handed_back`). Test focus handback with real input (`SendInput`), not `marbles-cli menu`.

## Marble text stayed soft after every colour change

A marble that pops on a tone change scales from 0.9 back to 1 with a Composition spring. The spring reports 1.0 when it ends, but the text it leaves behind measured 197 at its sharpest edge, against 208 after a plain swap. The founder's soft text was also, in part, a dock built before the earlier sharpness fix: it had run since 12:57 while the fix landed at 13:40.
**Rule:** when a spring or keyframe animation must end pixel-exact, put it in the scoped batch and set the final value yourself in `Completed`. To judge text sharpness, capture the screen with a per-monitor DPI aware `CopyFromScreen` and compare the sharpest left-right step with the sharpest top-bottom step: about half means the text sits half a pixel off. Before chasing a bug the founder sees, check that the running dock was built after the last fix in that area.

## The exe would not start on a clean Windows

`VCRUNTIME140.dll` is not on a fresh install.
**Rule:** link the C runtime statically (`spike/.cargo/config.toml`). Test on Windows Sandbox before calling a build portable.

## Two sessions' end-to-end runs shared one test port

Every test dock listened on 47831, so two sessions running the end-to-end tests at once drove each other's docks: 11 of 46 tests failed in one run, four of them finding no dock answering. On a port of its own, the same build passed.
**Rule:** each run claims the first port from 47831 to 47850 whose lock file (`marbles.<port>.lock` beside the exe) it can open exclusively and that nothing listens on, and keeps it until it exits. A test that talks to the dock uses `PORT`, never a number.

## A shot never showed the caret blink

Testing the Feedback marble, the caret never showed in `marbles-cli shot`, nor the focus edge's colour change, so an hour went into "Composition animations are dead". They were not proven dead: a timer that set the caret's opacity directly every 530 ms never showed in a shot either. A shot (GDI `BitBlt` of the screen) sees the card as it was when the card was last rebuilt or the stage drew a frame that moved it; with the stage window made non-layered, it showed an animation's first keyframe and nothing after. Windows.Graphics.Capture of the monitor sees what the screen shows: 16 frames 100 ms apart showed the caret lit, dark, then lit.
**Rule:** check card motion with `marbles-cli shot <file.png> <frames> <ms>`, which captures through Windows.Graphics.Capture, and look at the frames. Never capture the dock with GDI `BitBlt`: it misses the card's Composition motion. If no frame shows the motion, the motion is not there.

## Now playing waited forever on a hung Windows service

YouTube played in Chrome and the media marble stayed empty, with no volume slider on its card. Windows' Now Playing Session Manager service (`NPSMSvc_<luid>`) had hung for days, and the media watcher's first call, `RequestAsync().get()`, never returned, so its audio half never ran either. A deadline with retries is no cure: each abandoned request keeps one thread and about five handles blocked inside the service, and `Cancel` frees none of them.
**Rule:** never `.get()` a WinRT request answered by another process on a thread that does anything else. Keep one request open, let its completion handler wake the thread, and never send a second while the first is unanswered. Before blaming the dock, ask the system service directly from a fresh process: if it hangs there too, the fix is restarting the service (admin), and the dock only has to survive it.
