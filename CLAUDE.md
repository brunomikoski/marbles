# Smart Dock

A paid, design-first widget bar for the empty space in the Windows 11 taskbar, built in native Rust. `spike/` is the working native prototype. `mock/` is the HTML motion mock that set the look.

## Commands

Run these from `spike/`.

- Build: `cargo build --release`. Quit the running island first (`./target/release/marbles-cli.exe quit`): Windows locks the exe while it runs.
- Run: `./target/release/Marbles.exe`. The log is `target/release/marbles.log`.
- Unit tests, as CI runs them: `cargo test`
- Lint, as CI runs it: `cargo clippy --all-targets -- -D warnings`
- Format before every commit: `cargo fmt`. CI fails on `cargo fmt --check`; `spike/rustfmt.toml` sets 140 columns.
- Full check before a release, on a Windows desktop: `cargo test --release -- --include-ignored`. It starts its own test docks on the first free port from 47831 to 47850, so the real dock and another session's test run can keep running. It also runs the real Claude Code CLI (one Haiku turn, with the hooks from `~/.claude/settings.json` moved to the test port), the Codex app's own CLI (one `codex exec` turn) and Antigravity's own CLI (one `agy -p` turn, with the `marbles` hook from `~/.gemini/config/hooks.json` moved to the test port), so all three must be installed, signed in and, for Claude Code and Antigravity, connected; each check spends one short turn of that tool's usage and leaves its session in a `marbles-claude-check`, `marbles-codex-check` or `marbles-antigravity-check` folder.
- Drive a running dock: `./target/release/marbles-cli.exe help`. Commands: `state`, `send`, `card open|close`, `press`, `move`, `pointer`, `shot`, `quit`.
- Fake any marble state by hand: open `http://127.0.0.1:47821/panel` while the dock runs (`spike/panel.html`: a test marble, Claude Code hook steps, the Simulator).

The sign-in server (Cloudflare Worker) is in `server/`. From there: `npm test`, `npm run check`, `./invite.ps1 name@gmail.com` to invite someone, and `./mail.ps1 X.Y.Z` to preview a version's release emails. Deploy steps are in `server/README.md`.

## Pillars

Every change answers to the four pillars in `PRODUCT.md`. Before calling work done, check each one:

1. **UX first:** whatever looks doable is doable, in plain human words.
2. **Eye candy:** every state change animates smoothly, and you have seen it.
3. **Expandable:** a user's own AI client could build the same thing through `GUIDELINES.md`, the `marbles-cli` tool and the inbox, with no core change.
4. **Blazing fast:** no new polling where an event exists, nothing drawn while hidden, and calls shared, capped and merged by the dock.

Say in the pull request which pillar the change serves and what it costs the others.

## Read first

- `PRODUCT.md`: who it is for, positioning, the four pillars.
- `VISION.md`: where it is going and what it will not do.
- `GUIDELINES.md`: the platform rules every integration follows. The dock enforces them, not the integrations.
- `DESIGN.md`: the visual system.
- `spike/NOTES.md`: what the spike does, measured results, what still needs testing.
- `MISTAKES.md`: mistakes already made once. Read the entries for the area you touch.
- `CONTRIBUTING.md`: branches, commits, pull requests and releases.
- `DISTRIBUTION.md`: the plan for updates, release automation, licensing and tamper resistance.
- `CLOUD.md`: the plan for cloud services (claude.ai, Claude Duet, ChatGPT, CI) to show islands on the PC through our server.
- `CHANGELOG.md`: add a line under Unreleased for every change a user would notice.

## Conventions

- No code comments, except where code would otherwise look like a bug (a workaround, an engine gotcha).
- Guard clauses and early returns. One check per guard.
- Integrations never touch windows. They turn what they hear into `Item`s and `Status`es; the dock draws, clips and ranks.
- Claude Code is the reference AI island. Claude Code, Codex and Antigravity share one core, `spike/src/integrations/agent.rs`: build an AI-island feature there, and keep each tool's file to turning its own events into the core's. `spike/src/integrations/parity.rs` runs the same scenarios against all three and lists each tool's gaps. A new feature adds its scenario there; a tool whose events cannot feed it adds the gap, named in the pull request and the commit.
- Follow the rules under `## Testing` for unit and property tests. New visible behaviour gets an end-to-end test in `spike/tests/dock.rs`, or at least a `marbles-cli shot` you have looked at.
- A visual change is not done until you have seen it. If you could not look, say "not seen".
- Keep the getting-started page (`server/src/guide.ts`) and the showcase (`showcase/index.html`) true to the app. A change that alters how Marbles is installed, signed in to or used updates the guide in the same commit; a feature worth showing friends gets its place in the showcase. Both go live with `npx wrangler deploy` from `server/`, and the release checklist in `CONTRIBUTING.md` checks them again.
- A task is not done until it is pushed. When you finish, commit your own files and push, without asking. Until the first release, that is straight to `main`.

## Gotchas

- The dock's inbox is `127.0.0.1:47821`. Port 39113 belongs to Galleon Deck: never reuse it or touch its hooks.
- The Claude Code hooks live in the user's `~/.claude/settings.json`. Back it up before any change (`settings.json.bak-smartdock<N>`).
- Tools that post window messages or read window positions must be per-monitor DPI aware, or Windows scales their coordinates by the display scale. Use `marbles-cli press` instead of clicking pixels.
- The release island is a windowed app with no console. Use `marbles-cli.exe` for output and exit codes.
- `SMART_DOCK_PORT` moves the inbox and the log file name, so a test dock runs beside the real one. A test dock skips the sign-in gate; set `SMART_DOCK_GATE=1` to test the signed-out dock.
- The Google client secret is built in from `GOOGLE_DESKTOP_CLIENT_SECRET` in the environment or the git-ignored `.env.local` (see `spike/build.rs`). Without it the build warns and sign-in fails with a plain message.
- Several agent sessions may share this checkout. Stage only your own changes. Never switch branches, stash or reset here.
- Never commit the founder's wallpaper, taskbar capture or `.impeccable/review/` captures.

## Testing

- **What to unit test:** pure solvers and layout math, state machines, parsers, validation contracts, security and privacy invariants, and regressions for real bugs.
- **What not to unit test:** invariants already proven by Rust's type system, trivial wrappers or algebraic identities, hardcoded visual constants (unless checking an invariant such as WCAG contrast), Win32/DWM/COM rendering layers (cover those in `spike/tests/dock.rs` or `marbles-cli shot`), or shared `agent.rs` behaviour already covered in `agent.rs` and `parity.rs`.
- **Guardrails:**
  - Never weaken, loosen, or delete an existing assertion just to make `cargo test` pass; if behaviour intentionally changed, state the test change explicitly in the commit and pull request.
  - Assert behavioural contracts and error categories rather than fragile word-for-word UI copy, unless exact wording is part of an external protocol.
  - Keep unit tests pure, deterministic, and fast: no `sleep()`, no silent early-return passes on missing hardware, and use `tempfile::TempDir` for any filesystem test.
  - Use `proptest` with bounded strategies for pure algorithms, layout solvers, parsers, and text or Unicode state machines where invariants matter more than hand-picked examples.
