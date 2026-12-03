# Contributing

How code moves from an idea to a release. People and agents follow the same flow.

## Branches

| Branch | Holds | Starts from | Merges into |
|---|---|---|---|
| `main` | Released code only. Every merge is a tagged release on the Stable channel. | | |
| `develop` | The next release, built every night for the Develop channel. | `main` | `main`, through a release branch |
| `feature/<name>` | New work, one feature per branch. | `develop` | `develop`, by pull request |
| `bugfix/<name>` | A fix for something not yet released. | `develop` | `develop`, by pull request |
| `release/<version>` | A release being prepared: fixes, changelog, version bump only. | `develop` | `main` (tagged), then back into `develop` |
| `hotfix/<version>` | An urgent fix for a released version. | `main` | `main` (tagged), then `develop` |

Names are short and lowercase with hyphens: `feature/card-hover-glow`, `bugfix/tray-overlap`.

Until the first release, all work commits straight to `main`. These branches start with the first release, and so do the two release channels (`DISTRIBUTION.md`, "Channels").

## Commits

- One short line in the imperative: "Add card hover glow".
- Commit each working state. Do not leave a branch broken at the end of a session.
- Push when you finish a task, without being asked. Work that is only on this PC is not done.
- Several agent sessions may share one checkout. Stage only your own changes; never switch branches, stash or reset in a shared checkout.

## Pull requests

- Target `develop` (or `main` for a release or hotfix branch).
- CI must pass: `cargo fmt --check`, release build, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Run `cargo fmt` in `spike/` before you commit. The one commit that formatted the whole codebase is listed in `.git-blame-ignore-revs`, so GitHub's blame skips it.
- Rust is pinned in `spike/rust-toolchain.toml`, so the PC and CI build with the same compiler and lints. To move to a newer Rust, change the version there, fix what the new clippy flags, and commit both together.
- Say what changed and how you checked it. For anything visible, attach a `marbles-cli shot` capture.
- Say which pillar (`PRODUCT.md`: UX first, eye candy, expandable, blazing fast) the change serves and what it costs the others: new polling, new memory, a new call per minute.
- Add a line to `CHANGELOG.md` under Unreleased when a user would notice the change.

## Tests

| Command | Runs | Where |
|---|---|---|
| `cargo test` | Unit tests and the CLI tests that need no dock | CI and anywhere |
| `cargo test --release -- --include-ignored` | Everything, including end-to-end tests that start test docks on the first free port from 47831 to 47850 and drive them with `marbles-cli` | A Windows desktop session |

Run from `spike/`. The end-to-end tests leave the real dock on port 47821 alone.

## Releasing

Develop builds need no steps: a workflow builds `develop` every night it changed, and on demand from the Actions tab. A stable release ships when the founder says so, on demand or answering the weekly "Stable X.Y.Z?" issue:

1. Branch `release/X.Y.Z` from `develop`.
2. Set `version` in `spike/Cargo.toml` to `X.Y.Z`.
3. In `CHANGELOG.md`, move Unreleased under `## [X.Y.Z] - YYYY-MM-DD`.
4. On a Windows desktop, run `cargo test --release -- --include-ignored`. Every test must pass.
5. Push the branch. The Release workflow checks the version and the changelog, builds, tests and packs the installer without publishing it. Download `Marbles-X.Y.Z` from the run and install it in Windows Sandbox.
6. Walk the manual checks in `spike/NOTES.md` ("Still to test") that touch this release, and attach `marbles-cli shot` captures to the pull request.
7. Merge into `main`, tag `vX.Y.Z` and push the tag. The Release workflow publishes to [brunomikoski/marbles-releases](https://github.com/brunomikoski/marbles-releases). Merge `main` back into `develop`.

A hotfix takes the same steps from `hotfix/X.Y.Z`, branched from `main`, and merges into `develop` after the tag.

The workflows need one repository secret, `RELEASES_TOKEN`: a fine-grained personal access token with access to `brunomikoski/marbles-releases` only (plus `brunomikoski/marbles-develop` once the Develop channel exists) and Contents set to "Read and write". Set it with `gh secret set RELEASES_TOKEN --repo brunomikoski/taslkbar-island`. Details: `DISTRIBUTION.md`, "Releases".

## Versions

Semantic Versioning. MAJOR: a breaking change to the `marbles-cli` tool, the inbox routes or the integration interface. MINOR: new features. PATCH: fixes. Before 1.0, the CLI and inbox may still change in a minor version; the changelog says so when they do.
