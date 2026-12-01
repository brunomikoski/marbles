# Smart Dock

A paid, design-first widget bar for the empty space in the Windows 11 taskbar, built in native Rust. `spike/` is the working native prototype. `mock/` is the HTML motion mock that set the look.

## Commands

Run these from `spike/`.

- Build: `cargo build --release`. Quit the running island first (`./target/release/dock.exe quit`): Windows locks the exe while it runs.
- Run: `./target/release/island-spike.exe`. The log is `target/release/island-spike.log`.
- Unit tests, as CI runs them: `cargo test`
- Lint, as CI runs it: `cargo clippy --all-targets -- -D warnings`
- Full check before a release, on a Windows desktop: `cargo test --release -- --include-ignored`. It starts its own test docks on port 47831, so the real dock can keep running.
- Drive a running dock: `./target/release/dock.exe help`. Commands: `state`, `send`, `card open|close`, `press`, `shot`, `quit`.

## Read first

- `PRODUCT.md`: who it is for, positioning, principles.
- `VISION.md`: where it is going and what it will not do.
- `GUIDELINES.md`: the platform rules every integration follows. The dock enforces them, not the integrations.
- `DESIGN.md`: the visual system.
- `spike/NOTES.md`: what the spike does, measured results, what still needs testing.
- `MISTAKES.md`: mistakes already made once. Read the entries for the area you touch.
- `CONTRIBUTING.md`: branches, commits, pull requests and releases.
- `CHANGELOG.md`: add a line under Unreleased for every change a user would notice.

## Conventions

- No code comments, except where code would otherwise look like a bug (a workaround, an engine gotcha).
- Guard clauses and early returns. One check per guard.
- Integrations never touch windows. They turn what they hear into `Item`s and `Status`es; the dock draws, clips and ranks.
- New logic gets a unit test. New visible behaviour gets an end-to-end test in `spike/tests/dock.rs`, or at least a `dock shot` you have looked at.
- A visual change is not done until you have seen it. If you could not look, say "not seen".

## Gotchas

- The dock's inbox is `127.0.0.1:47821`. Port 39113 belongs to Galleon Deck: never reuse it or touch its hooks.
- The Claude Code hooks live in the user's `~/.claude/settings.json`. Back it up before any change (`settings.json.bak-smartdock<N>`).
- Tools that post window messages or read window positions must be per-monitor DPI aware, or Windows scales their coordinates by the display scale. Use `dock press` instead of clicking pixels.
- The release island is a windowed app with no console. Use `dock.exe` for output and exit codes.
- `SMART_DOCK_PORT` moves the inbox and the log file name, so a test dock runs beside the real one.
- Several agent sessions may share this checkout. Stage only your own changes. Never switch branches, stash or reset here.
- Never commit the founder's wallpaper, taskbar capture or `.impeccable/review/` captures.
