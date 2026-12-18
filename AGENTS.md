# Smart Dock

Marbles: a free, open source (MIT), design-first widget bar for the empty space in the Windows 11 taskbar, built in native Rust. `spike/` is the app, `mock/` the HTML motion mock that set the look, `server/` the website Worker.

## Commands

Run these from `spike/`.

- Build: `cargo build --release`. Quit the running dock first (`./target/release/marbles-cli.exe quit`): Windows locks the exe while it runs.
- Run: `./target/release/Marbles.exe`. The log is `target/release/marbles.log`.
- Before every commit: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. CI runs the same, but only on pull requests and by hand (`gh workflow run CI`), so on a straight push to `main` your local run is the only check.
- Before a release, on a Windows desktop: `cargo test --release -- --include-ignored`. It starts test docks beside the real one and spends one short turn each of the real Claude Code, Codex and Antigravity CLIs, so all three must be installed and signed in.
- Drive a running dock: `./target/release/marbles-cli.exe help`. Fake any marble state at `http://127.0.0.1:47821/panel`.
- Benchmark, about 30 minutes: `pwsh bench/bench.ps1` (`-Exe` for another build, `-Parts`, `-Marbles` for less). It runs test docks beside the real one, one marble at a time, then all of them awake, in economy mode and behind a game, and covers the main screen twice with a stand-in game. JSON lines land beside the exe; compare with `NOTES.md`, "Cost per marble".

From `server/`: `npm test` and `npm run check`. Scripts and deploy steps are in `server/README.md`.

## Pillars

Every change answers to the four pillars in `PRODUCT.md`. Say in the pull request which one it serves and what it costs the others.

1. **UX first:** whatever looks doable is doable, in plain human words.
2. **Eye candy:** every state change animates smoothly, and you have seen it.
3. **Expandable:** a user's own AI client could build the same thing through `GUIDELINES.md`, `marbles-cli` and the inbox, with no core change.
4. **Blazing fast:** no polling where an event exists, nothing drawn while hidden, and calls shared, capped and merged by the dock.

## Docs

- `PRODUCT.md`: who it is for, positioning, what it will not do, claims we never make.
- `GUIDELINES.md`: the platform contract every integration follows, shipped as `marbles-cli guide`. Tests pin its numbers to the code.
- `DOCK.md`: how the dock draws and runs islands (the card, settings and arranging, motion, quiet). Not shipped.
- `DESIGN.md`: the visual system. Detail in `.impeccable/design-full.md`.
- `MISTAKES.md`: lessons from past bugs. Read the entries for the area you touch.
- `spike/NOTES.md`: measured results and Windows gotchas.
- `CONTRIBUTING.md`: setup, conventions, branches, pull requests, releases. `DISTRIBUTION.md`: installing, updates, the website, parked plans.
- `CHANGELOG.md`: add a line under Unreleased for every change a user would notice.

## Conventions

- No code comments, except where code would otherwise look like a bug (a workaround, an engine gotcha).
- Guard clauses and early returns. One check per guard.
- Integrations turn what they hear into `Item`s and `Status`es; the dock draws, clips and ranks.
- Claude Code is the reference AI island. Build an AI-island feature in `spike/src/integrations/agent.rs`, keep each tool's file to turning its own events into the core's, and add the feature's scenario to `parity.rs`. A tool whose events cannot feed it adds its gap there, named in the pull request and the commit.
- New visible behaviour gets an end-to-end test in `spike/tests/dock.rs`, or at least a `marbles-cli shot` you have looked at. A visual change you could not look at is "not seen".
- A change to how Marbles is installed or used updates the getting-started page (`server/src/guide.ts`) in the same commit; a feature worth showing gets its place in `showcase/index.html`. Both go live with `npx wrangler deploy` from `server/`.
- A task is done when it is pushed: commit your own files and push, without asking. Until the first release, that is straight to `main`.

## Gotchas

- Port 39113 belongs to Galleon Deck: never reuse it or touch its hooks.
- Back up `~/.claude/settings.json` (`settings.json.bak-smartdock<N>`) before changing Claude Code hooks by hand.
- Tools that post window messages or read window positions must be per-monitor DPI aware. Use `marbles-cli press` instead of clicking pixels.
- The release dock has no console. Use `marbles-cli.exe` for output and exit codes.
- `SMART_DOCK_PORT` moves the inbox and the log file name, so a test dock runs beside the real one. A test dock or `marbles-cli setup` with that port never touches Claude Desktop's settings unless `SMART_DOCK_DESKTOP=1`.
- The Google client secret is built in from `GOOGLE_DESKTOP_CLIENT_SECRET` or the git-ignored `.env.local` (`spike/build.rs`). It serves only the Calendar marble.
- Several sessions share this checkout. Never switch branches, stash or reset; commit from a private index as `MISTAKES.md` describes.

## Testing

- Unit test pure solvers and layout math, state machines, parsers, validation contracts, security and privacy invariants, and regressions for real bugs. Use `proptest` with bounded strategies where invariants matter more than examples.
- Do not unit test what the type system proves, trivial wrappers, visual constants (except invariants such as contrast), Win32/DWM/COM layers (cover those in `dock.rs` or with `shot`), or `agent.rs` behaviour `parity.rs` already covers.
- Never weaken or delete an assertion to make tests pass. If behaviour changed on purpose, say so in the commit and pull request.
- Keep unit tests pure and fast: no `sleep()`, no silent pass on missing hardware, `tempfile::TempDir` for files.
- Assert behaviour and error categories, not word-for-word UI copy, unless the words are a protocol: `GUIDELINES.md` is one.
