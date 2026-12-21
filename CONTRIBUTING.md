# Contributing

Thank you for helping. This is how code moves from an idea to a release. People and AI agents follow the same flow.

By contributing you agree that your work is licensed under the [MIT licence](LICENSE).

## Before you build

- **Prefer a marble package over a core change.** If your idea is a price, a feed, a job's progress or a number, your own AI client can build it through `GUIDELINES.md`, `marbles-cli` and the bundled skill (`skills/marbles/SKILL.md`), with no change to the app. Open an issue for a change to the core first when it is big.
- Read the entries of `MISTAKES.md` for the area you touch.

## Set up, build and run

You need Windows 11 and the Rust toolchain pinned in `spike/rust-toolchain.toml`. Run these from `spike/`:

- Build: `cargo build --release`. Quit a running dock first (`./target/release/marbles-cli.exe quit`): Windows locks the exe while it runs.
- Run: `./target/release/Marbles.exe`. The log is `target/release/marbles.log`.
- Run a development copy beside an installed one: set `SMART_DOCK_PORT` to a free port (`$env:SMART_DOCK_PORT = "47900"`) in the shell that starts `Marbles.exe` and runs `marbles-cli.exe`. The port moves the inbox and the log file name. With that port, setup never touches Claude Desktop's settings unless `SMART_DOCK_DESKTOP=1`.
- Drive a running dock: `./target/release/marbles-cli.exe help`. Fake any marble state at `http://127.0.0.1:47821/panel` (your port, if you set one).
- Calendar: a build from source has no Google key, so Calendar works through an iCal link. To connect Google, build with your own Google OAuth desktop client secret in `GOOGLE_DESKTOP_CLIENT_SECRET`.
- Checks, before every commit: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- Website, from `server/`: `npm test` and `npm run check`.

## The four pillars

Every change answers to the four pillars in [`PRODUCT.md`](PRODUCT.md). When two pull apart, find a design that keeps both; if none exists, UX wins.

1. **UX first.** Whatever looks doable is doable, in plain human words: no decorative controls, no dead ends.
2. **Eye candy.** Every state change animates smoothly, and you have seen it. Nothing pops, jumps or flickers.
3. **Expandable.** A user's own AI client could build the same thing through `GUIDELINES.md`, `marbles-cli` and the inbox, with no core change. Our integrations get no private shortcut.
4. **Blazing fast.** No polling where an event exists, nothing drawn while hidden, and calls shared, capped and merged by the dock.

## Conventions

- No code comments, except where code would otherwise look like a bug (a workaround, an engine gotcha).
- Guard clauses and early returns. One check per guard.
- Integrations turn what they hear into `Item`s and `Status`es; the dock draws, clips and ranks. An integration never draws for itself.
- Claude Code is the reference AI island. Build an AI-island feature in `spike/src/integrations/agent.rs`, keep each tool's file to turning its own events into the core's, and add the feature's scenario to `spike/src/integrations/parity.rs`, which proves the others match. A tool whose events cannot feed the feature adds its gap there, named in the pull request and the commit.
- New visible behaviour gets an end-to-end test in `spike/tests/dock.rs`, or at least a `marbles-cli shot` you have looked at. A visual change you could not look at is "not seen".
- A change to how Marbles is installed or used updates the getting-started page (`server/src/guide.ts`) in the same pull request; a feature worth showing gets its place in `showcase/index.html`.
- Port 39113 belongs to another app: never reuse it or touch its hooks.
- Tools that post window messages or read window positions must be per-monitor DPI aware. Use `marbles-cli press` instead of clicking pixels.

## Testing

From `spike/`, use these checks on a Windows desktop. The quick checks launch a separate test dock on a different port. They use simulated conversations, a local calendar feed and sample prices and weather. The test dock reads those responses from `SMART_DOCK_TEST_FEEDS` when `SMART_DOCK_PORT` is set. Add `-Verbose` for full logs on test failures. They can open cards and settings on your desktop. Screenshot checks verify a PNG with nonzero dimensions in a temporary folder that the test removes.

| When | Command | Coverage |
| --- | --- | --- |
| Editing agent cards | `pwsh ./check.ps1 -CardsOnly` | Session transitions, expiry, agent parity and file watchers, then the Windows card, CLI, permissions, multiple agents, pages, dismissing and restarting |
| Editing widgets or Settings | `pwsh ./check.ps1 -WidgetsOnly` | Widget data and layout, search, keyboard and pointer navigation, city and price lists, calendar days, hardware, media, weather, custom cards and startup screens |
| Checking both sets of cards | `pwsh ./check.ps1 -CardsOnly -WidgetsOnly` | Both focused sets in one Rust run and one Windows run |
| Checking the app | `pwsh ./check.ps1` | Formatting, Clippy, the default Rust suite and both sets of Windows checks |
| Checking the app and website | `pwsh ./check.ps1 -Site` | All quick checks plus type checking and tests in `server/` |
| Preparing a release | `cargo test --release -- --include-ignored` | All Windows scenarios, including real timing, hardware and signed-in agent CLIs. See the release checklist below. |

To run just the Windows card flows, use `cargo test --test dock -- --ignored agent_card_ --test-threads=1`. Use `widget_ui_` for widgets or a more specific filter to repeat one flow. Reuse a test dock across related states, such as opening a city picker, searching, selecting and going back. Run checks that need the same real timer while it counts down. Keep assertions at each transition. Give unrelated features their own tests so a failure has a clear cause.

Use synthetic time for expiry rules in the default suite. Keep the real timer and file notification checks in the desktop suite. The package test checks ageing and pinning during the wait for a seen item to leave. The CLI and app share their setup and encoding tests in the library.

- Unit test pure solvers and layout math, state machines, parsers, validation contracts, security and privacy invariants, and regressions for real bugs. Use `proptest` with bounded strategies where invariants matter more than examples.
- Do not unit test what the type system proves, trivial wrappers, visual constants (except invariants such as contrast), Win32, DWM and COM layers (cover those in `dock.rs` or with `shot`), or `agent.rs` behaviour `parity.rs` already covers.
- Never weaken or delete an assertion to make tests pass. If behaviour changed on purpose, say so in the commit and pull request.
- Keep unit tests pure and fast: no `sleep()`, no silent pass on missing hardware, `tempfile::TempDir` for files.
- Assert behaviour and error categories, not word-for-word UI copy, unless the words are a protocol: `GUIDELINES.md` is one.

## Branches

Until the first release, all work commits straight to `main`. After it, `main` holds released code only: `feature/<name>` and `bugfix/<name>` branch from `develop` and merge back by pull request; `release/X.Y.Z` (from `develop`) and `hotfix/X.Y.Z` (from `main`) merge into `main` with a tag, then into `develop`. If you are not a maintainer, fork the repository and open the pull request from your fork.

## Commits

- One short imperative line, no trailer: "Add card hover glow".
- Never leave a branch broken at the end of a session. Push when a task is done.

## Pull requests

- CI (`.github/workflows/ci.yml` and `server.yml`) must pass. Run `cargo fmt` in `spike/` before you commit.
- A change to `spike/Cargo.lock` regenerates `THIRD-PARTY-LICENSES.txt`: run `pwsh .github/scripts/third-party.ps1` and commit the result. CI fails when the file is stale.
- Say what changed and how you checked it, with a `marbles-cli shot` for anything visible.
- Say which pillar (`PRODUCT.md`) the change serves and what it costs the others: new polling, new memory, a new call per minute.
- Add a line to `CHANGELOG.md` under Unreleased when a user would notice, written for the user: "Answer Claude's questions from the card", never "Add PermissionRequest route".

## AI agents

Agents are welcome and follow the same flow: the same checks, the same pull request, the same pillars. Say in the pull request that an agent wrote it. `AGENTS.md` holds the instructions an agent reads first. `CLAUDE.md` only imports it, so edit `AGENTS.md`.

## Releasing

Releasing is for the maintainers. A stable release ships only when the maintainer says so. `.github/workflows/release.yml` checks, builds and packs a `release/X.Y.Z` branch, and publishes a `vX.Y.Z` tag on `main`. The tag push is the approval.

1. Set `version` in `spike/Cargo.toml`. In `CHANGELOG.md`, move Unreleased under that version and start it with `### Highlights`: two to four short lines in the words a user would use ("A new weather marble."). What's new and marbles.bar/changelog show those first and link the rest.
2. Check that section against the getting-started page (`server/src/guide.ts`) and the showcase (`showcase/index.html`).
3. On a Windows desktop, `cargo test --release -- --include-ignored` passes. It starts test docks beside the real one and spends one short turn each of the real Claude Code, Codex and Antigravity CLIs, so all three must be installed and signed in.
4. Install the run's `Marbles-X.Y.Z` artifact in Windows Sandbox and walk the "Still to test" items in `spike/NOTES.md` that this release touches. `spike/sandbox/install.wsb` installs it, connects and disconnects Claude Code and Claude Desktop, and uninstalls it on its own ("Run it" in `spike/NOTES.md`).
5. Deploy the Worker (`npx wrangler deploy` in `server/`), then merge into `main`, tag and push the tag.

## Versions

Semantic Versioning. MAJOR breaks the `marbles-cli` tool, the inbox routes or the integration interface; MINOR adds features; PATCH fixes. Before 1.0 the CLI and inbox may change in a minor version, and the changelog says so.
