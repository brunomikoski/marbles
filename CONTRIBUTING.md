# Contributing

How code moves from an idea to a release. People and agents follow the same flow.

## Branches

Until the first release, all work commits straight to `main`. After it, `main` holds released code only: `feature/<name>` and `bugfix/<name>` branch from `develop` and merge back by pull request; `release/X.Y.Z` (from `develop`) and `hotfix/X.Y.Z` (from `main`) merge into `main` with a tag, then into `develop`.

## Commits

- One short imperative line, no trailer: "Add card hover glow".
- In this shared checkout, commit as `MISTAKES.md`, "Commit from a private index", says.
- Never leave a branch broken at the end of a session. Push when a task is done.

## Pull requests

- CI (`.github/workflows/ci.yml` and `server.yml`) must pass. Run `cargo fmt` in `spike/` before you commit.
- Say what changed and how you checked it, with a `marbles-cli shot` for anything visible.
- Say which pillar (`PRODUCT.md`) the change serves and what it costs the others: new polling, new memory, a new call per minute.
- Add a line to `CHANGELOG.md` under Unreleased when a user would notice.

## Releasing

A stable release ships only when the founder says so. `.github/workflows/release.yml` checks, builds and packs a `release/X.Y.Z` branch, and publishes a `vX.Y.Z` tag on `main`. The tag push is the approval.

1. Set `version` in `spike/Cargo.toml`. In `CHANGELOG.md`, move Unreleased under that version and start it with `### Highlights`: two to four short lines in the words a tester would use ("A new weather marble."). What's new, the release emails and marbles.bar/changelog show those first and link the rest.
2. Check that section against the getting-started page (`server/src/guide.ts`) and the showcase (`showcase/index.html`). Preview the emails with `./server/mail.ps1 X.Y.Z`.
3. On a Windows desktop, `cargo test --release -- --include-ignored` passes.
4. Install the run's `Marbles-X.Y.Z` artifact in Windows Sandbox and walk the "Still to test" items in `spike/NOTES.md` that this release touches. `spike/sandbox/install.wsb` installs it, connects and disconnects Claude Code and Claude Desktop, and uninstalls it on its own ("Run it" in `spike/NOTES.md`).
5. Deploy the Worker (`npx wrangler deploy` in `server/`), then merge into `main`, tag and push the tag.

## Versions

Semantic Versioning. MAJOR breaks the `marbles-cli` tool, the inbox routes or the integration interface; MINOR adds features; PATCH fixes. Before 1.0 the CLI and inbox may change in a minor version, and the changelog says so.
