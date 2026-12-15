# Mistakes

Mistakes this project has already made once, each with the rule that keeps it from happening again. Add an entry when a bug took more than one try to find, or when the cause would surprise the next person. Newest first. Keep each to the rule and a line of why, and delete it once a test guards it.

## A scan of the whole taskbar asks the dock about itself

UI Automation lists the windows a taskbar owns as its children, and the dock's own windows are owned by the taskbar, so every scan of the whole taskbar also asked the dock's window thread about them. A scan cost about 60 million cycles instead of 9, and a button whose label blinked cost the dock 1.6 s of CPU a minute, which looked like a layout or animation cost until each thread was measured. Scan only the taskbar's XAML content (`gap::content`), and measure a slow path per thread before choosing what to cut.

## A WinEvent can arrive while the app is borrowed

Windows delivers WinEvents whenever the window thread waits on another process, also inside a handler that holds the app. While `drain` answered a `state` call, Explorer added Character Map's button, every taskbar event of that button arrived inside that handler, and `with_app` dropped them all, so about one run in three the dock never scanned and marbles stayed over the new button. Hook callbacks go through `with_app_soon`, which runs them once the handler that holds the app returns.

## A scripted pointer loses to the real cursor on its screen

`marbles-cli pointer` feeds the dock a fake point, but the real cursor still sends moves to any dock window under it, and `SetCapture` makes Windows send one at once. A shot of a scrollbar drag showed the thumb where the real cursor was while `state` said otherwise. Before judging a scripted drag in a shot, put the popup on a screen the real cursor is not on (`marbles-cli move <island> <x> <bar>`), and give `pointer up` its point.

## Take what you keep out of a shell before you replace it

Composition closed the card layer that `Stage::rebuild` left inside the old `Shell` when that shell was released. After any rebuild (a screen turned off, a scale or theme change) every frame then failed with `RO_E_CLOSED`, the marbles showed no text, and the dock redrew every frame without end. Empty the old shell's content first, as `popup.rs` and `sheet.rs` already do.

## Hide the glass through Shell, never its root

`Shell::paint` shows its root only while it rebuilds the geometry, which it does only when the shapes change, and it remembers whether the root is visible. `Stage::hide` once set the root invisible directly, so after a fullscreen game the marbles came back as empty windows, and still did after a quick alt-tab once the cache was fixed, since nothing had changed shape. `Shell::conceal` marks both stale.

## Laying out can rebuild the lanes

Laying out can hide a taskbar's dock, which closes the card, refreshes and may rebuild `lanes`. A lane-indexed list read before the layout then points past the end: the dock crashed in `travel` on an index out of bounds. Read `statuses()` and any other lane-indexed list again after anything that lays out.

## Now playing must not wait on a hung media service

Windows' Now Playing service (`NPSMSvc_<luid>`) once hung for days, and `RequestAsync().get()` never returned. Never `.get()` a WinRT request answered by another process on a thread that does anything else: keep one request open, let its completion wake the thread, and never send a second while the first is unanswered (`media.rs`). Before blaming the dock, ask the service from a fresh process.

## The taskbar rises above the island when focus is handed back

Windows raises no event when the taskbar moves above the dock. Check the window that draws, not only the one that takes the pointer, and start the quick z-order check when the menu or settings popup hands focus back (`take_handed_back`). Test it with real input (`SendInput`): `marbles-cli menu open` never gets focus, so it cannot show this.

## Another app can minimize the dock

Claude's full control (computer use) minimizes every window, the dock's taskbar-owned tool windows too, and never restores them. A minimized window stays visible and keeps its place in the z-order, so `state` said shown and the z-order check passed while the marbles were 199×34 px stubs. The rail and stage now restore themselves on `SIZE_MINIMIZED` (`App::restore`). When marbles are missing while `state` says shown, check `IsIconic` on the dock's windows.

## GW_OWNER reads empty while Start is open

A repair that owned the dock's windows again whenever `GW_OWNER` read empty fired the moment Start opened, and the marbles were gone once Start closed. While Start is open, Windows lifts the windows the taskbar owns out of the desktop's list and `GW_OWNER` returns nothing; ask `GetAncestor(GA_ROOTOWNER)` instead (`rail.rs`).

## Debug the real thing, not the fake

Unit and parity tests feed the dock events directly, so they passed while real tools broke it: Codex appends that Windows reports only as size changes, an Antigravity hook answer that approved every tool call. Before an integration or hook ships, run the real tool once (`codex exec`, `agy -p`, Windows PowerShell) and check that a listening hook changes nothing.

## Commit from a private index

`git commit` takes the whole index, so one session pushed another's half-staged work and undid two commits pushed in between.
In this checkout, commit from a private index: `GIT_INDEX_FILE=<temp> git read-tree HEAD`, stage your own blobs into it, then `git commit-tree` and `git update-ref refs/heads/main <new> <old>`, which refuses if `main` moved. Build each shared file from the current `HEAD` plus your own edits, never from a copy taken earlier. Then run `git reset -q HEAD -- <your paths>`: `update-ref` leaves the shared index holding the old blobs for your paths, which read as staged reversals of your commit, and the next whole-index commit would undo it.

## A package marble left when its file was replaced

Windows PowerShell's `Move-Item -Force` deletes the old file before it moves the new one in. A folder watcher waits `SETTLE` (`catalog.rs`) before it reads, and a watcher for files that users' scripts write is checked with Windows PowerShell, not only from Rust.

## A watcher on a file another program keeps open needs FILE_NOTIFY_CHANGE_SIZE

Windows reports appends to a file held open only as size changes (`codex_watch.rs`).

## Time DwmFlush before judging motion

With nobody at the PC, Windows composes about 4 times a second, so springs look 7 times slower in shots. Time `DwmFlush` from a separate process first: over 20 ms means the desktop is throttled. Wait for someone at the PC, or judge by the spring tests.

## BeginDraw refuses an update rect

On a surface from a Direct3D-backed `CompositionGraphicsDevice`, `BeginDraw` with an update rect fails with E_INVALIDARG. Pass none and draw at the returned offset (`draw.rs`).

## COM callbacks must outlive their registration

`RegisterEndpointNotificationCallback` takes no reference, so dropping the client crashed the dock inside `MMDevAPI.dll`. Keep each registered callback in a struct that unregisters it on drop.

## A crash with no log line is in the Application event log

Look there (Application Error, event 1000) and in `marbles.crash.dmp` before guessing.

## A spring that must end pixel-exact sets its own final value

A Composition spring reports 1.0 at the end yet left text half a pixel soft. Put it in a scoped batch and set the final value in `Completed` (`island.rs`).

## Check that the running dock was built after the fix

Before chasing a bug the founder sees, compare the dock's start time with the fix. Soft text was once partly a dock started before the sharpness fix.

## Never trust one reading of a moving taskbar

Windows 11 slides the taskbar's buttons for up to 700 ms after its last event. Read again every 150 ms and apply a reading only once the next agrees (`gap::settle`), giving up after 2 s.

## A fixture sends only what the real tool sends

The Antigravity tests posted `event?pid=`, which the real hook never sends, so they passed while every real session had pid 0 and stayed on the marble after Antigravity closed. A hook that cannot name its process is traced through its connection instead (`Reply::caller`).

## Claude Code drops an async hook that is still starting when a headless run ends

Without Git Bash, Claude Code runs hooks in PowerShell, which takes about 400 ms to start. A headless run's async `Stop` hook then never posts, while `SessionEnd`, which Claude Code waits for, always does, so a routine still working at `SessionEnd` counts as finished. Test hook commands under both shells (`"shell": "powershell"` and `"bash"`).

## A UI Automation call on the window thread waits for Explorer

The taskbar scan asked Explorer through UI Automation on the dock's window thread, with the default 20 s transaction timeout. While Explorer was busy, here with a new console window opening, every running dock froze over the taskbar and marbles covered new buttons for 20 s. The scan now runs on a thread of its own (`gap::Scanner`) and posts each reading to the window. Never call UI Automation, or anything else another process must answer, on the window thread. Explorer stays unreadable for several seconds after a console window opens, so a failed read is asked again with backoff until it succeeds (`retry_ms`), and the 2 s wait for readings that agree starts once Explorer answers.

## A test that restarts its dock keeps its turn

Dropping a `Dock` in `tests/dock.rs` gives up `ONE_DOCK`, so in a full run another test could start between the quit and the relaunch and wipe the settings file: the relaunched dock came back without the first test's islands. Restart with `dock.again()`, which keeps the turn.
