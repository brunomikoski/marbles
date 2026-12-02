# Distribution

How Smart Dock reaches users, keeps itself up to date and resists tampering. Status on 2026-12-01: a plan. Nothing here is built yet, and every "Proposed" line waits for the founder's yes.

## Proposals at a glance

| Area | Proposal | Why |
|---|---|---|
| Updates | [Velopack](https://docs.velopack.io/): Rust crate in the app, `vpk` in CI | Per-user install with no admin, delta updates, apply and relaunch in one call, MIT licence. |
| Install ID | `Marbles` (decided 2026-12-01) | Velopack names the install folder after it, and it can never change without breaking updates. |
| Update feed | A public releases-only GitHub repo; the source repo stays private | Free, with nothing to host or run. The client reads it with no token. The binaries are not the secret; the account is. |
| Versions | `version` in `spike/Cargo.toml` is the one source; a `vX.Y.Z` tag starts a release | Semantic Versioning already set in `CONTRIBUTING.md`. No second counter to keep in sync. |
| Build numbers | Do not use increment.build; use `github.run_number` if a build number is ever needed | See "Versions". |
| Changelog | Keep the hand-written `CHANGELOG.md`; CI checks it and copies the version's section | Release notes and "What's new" come from one file, in human words. |
| Security | The server is the lock; the binary is only the door | A client binary can always be patched. What a crack cannot fake is the server. |

## Updates

Goal: the user never runs an installer twice and never clicks "update".

1. **Install.** `Marbles-win-Setup.exe` from the website, about 10 MB because it carries the updater. One click, no wizard, installs to `%LocalAppData%\Marbles`, starts the dock. No admin prompt. A Start menu shortcut, no desktop icon.
2. **Check and download.** At start, then every 6 hours, the island starts `dock.exe update`. It reads the GitHub feed, downloads the update (a delta when possible) and exits. The HTTPS client lives only in that short process, never in the resident island. There is no event for "a release exists", so this is the one allowed timer. No check while the dock is hidden for a fullscreen app. GitHub allows 60 calls an hour per IP without a token, far above one every 6 hours.
3. **Apply at a quiet moment.** Only when no card is open, no prompt waits for an answer, nothing is fullscreen and the user has been idle for 2 minutes. The island fades out and relaunches itself; Velopack's startup hook finds the downloaded update, applies it and starts the new version, about 3 seconds in all. If no quiet moment comes, the next start (a Windows sign-in) applies it the same way.
4. **Say what changed.** The first time a new version runs, the island shows "Updated to 0.4 · What's new" once. A click opens the card with that version's changelog section, read from `CHANGELOG.md` built into the exe. No network needed.

Later, with the backend: a minimum version the server can raise for a security fix, and a beta channel (Velopack channels) for alpha testers.

Pillar check:

- UX first: zero clicks to update, plain "Updated to 0.4".
- Eye candy: the relaunch fades out and springs back in. It never blinks.
- Expandable: no change. The inbox port and the `dock` CLI stay the same across updates.
- Blazing fast: the island carries only the startup hook (+0.4 MB). The HTTPS client (+2.4 MB) runs in `dock.exe update` for a few seconds every 6 hours, and never while hidden. Private memory still to measure in the real dock.

Spike results, 2026-12-01 (`vpk` and `velopack` 1.2.161, a test app installed, updated twice and uninstalled on the founder's PC):

| Question | Result |
|---|---|
| Update and restart | 1.0.0 to 1.0.1 in 2.9 s from launch to the new version running, with a 45 KB delta instead of the 2.9 MB full package. |
| Apply at next start | Built in and on by default: `VelopackApp::build().run()` applies a downloaded update at the next launch. Tested 1.0.1 to 1.0.2. |
| Release notes in the app | `UpdateInfo.TargetFullRelease.NotesMarkdown` carries the `--releaseNotes` text. |
| .NET on the user's PC | Not needed. Setup, the updater and the stub are native 64-bit with no .NET runtime reference. Checked from the files; not yet run on a clean PC (Windows Sandbox). |
| Install layout | `%LocalAppData%\Marbles\current\` holds the app. `%LocalAppData%\Marbles\Marbles.exe` is a stub, named after `--packTitle`, that starts the current version: run-at-login points at it. The Claude hooks only use the inbox port, so they need no path. |
| Running from `target/release` | Works: the hook does nothing and the update check reports "not installed". |
| Uninstall | Silent, runs the uninstall hook, removes the folder and the Apps entry. |
| `vpk pack` without the hook | Packs with no warning. Without `--runtime win-x64` it labels the package x86. |
| Exe size | Empty Rust exe 112 KB; with the startup hook 504 KB; with the GitHub check and download 2.49 MB (HTTPS, TLS and zip). |
| `windows` crate | `velopack` uses `windows` 0.62 and the dock pins 0.61.3, so both compile until the dock moves to 0.62. |

## Releases

`.github/workflows/release.yml` (written 2026-12-01, not yet run) publishes to the public [brunomikoski/marbles-releases](https://github.com/brunomikoski/marbles-releases). It runs on a pushed `release/X.Y.Z` branch (a dry run) and on a pushed `vX.Y.Z` tag (the real release).

1. `.github/scripts/release-notes.ps1` fails unless the version, `version` in `spike/Cargo.toml` and a non-empty `## [X.Y.Z]` section in `CHANGELOG.md` all agree. It writes that section to `notes.md`.
2. On a tag: fail unless the tagged commit is on `main`.
3. `cargo build --release --locked`, `cargo clippy`, `cargo test`, as CI runs them.
4. Copy `island-spike.exe` and `dock.exe` into `publish/`. Install `vpk` 1.2.161, download the previous release for deltas, `vpk pack --packId Marbles --runtime win-x64` with `notes.md` as the release notes and a Start menu shortcut only.
5. Attach the packed output (the `Setup.exe` installer and the update packages) to the run, so a release branch can be installed in Windows Sandbox before tagging.
6. On a tag: `vpk upload github --publish` to the releases repo, and set the release text to `notes.md`.

Guards, because whoever can publish a release can run code on every user's PC:

- The tag push is the approval. GitHub's required reviewers only work on public repositories on our plan, and the source repo is private.
- The releases-repo token (`RELEASES_TOKEN`) is a fine-grained token that can write to `marbles-releases` only.
- Third-party actions are pinned to a commit SHA, not a tag.
- Two-factor sign-in on the GitHub account.

Before the first real release:

- The dock must call `VelopackApp::build().run()` first thing in `main`, before it creates a window or binds the inbox (order of work, step 4). Velopack starts the exe with `--veloapp-install`, `--veloapp-updated`, `--veloapp-obsolete` and `--veloapp-uninstall` and expects it to exit at once. `vpk pack` does not check for it, so a missing hook only shows when installing.
- `RELEASES_TOKEN` must exist (see `CONTRIBUTING.md`, "Releasing").

## Versions

`spike/Cargo.toml` holds the version, `CONTRIBUTING.md` holds the rules (MAJOR, MINOR, PATCH), and the git tag marks the release. Velopack reads the same SemVer string.

increment.build was considered and left out. It is a hosted counter: each request to `https://increment.build/<id>` returns the next integer. It does not do semantic versions, changelogs or releases. It has no authentication, so anyone who learns the id can raise the number, and it puts an outside server in the path of every release build. If a build number is ever needed (it is not today), `github.run_number` gives one for free.

## Changelog

`CHANGELOG.md` already follows Keep a Changelog. What changes:

- Each line is written for the user, not the developer: "Answer Claude's questions from the card", never "Add PermissionRequest route".
- Release notes on GitHub and the in-app "What's new" are both copied from the version's section, so there is one text to write.
- The release workflow refuses to publish a version that has no section.

## Security

No client-side protection stops a determined cracker. The aim is that cracking costs more than buying, and that a cracked copy loses what makes the product worth having.

| Threat | Defence | When |
|---|---|---|
| A web page drives the local inbox: DNS rebinding lets it read `/dock/state` for item keys, then `POST /dock/press` to answer a waiting Claude Code permission prompt | Reject any request whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`, and any request with an `Origin` other than the dock's own panel. curl and agents send no `Origin`, so the `dock` CLI and the hooks keep working. | Done 2026-12-01 (`spike/src/inbox.rs`). |
| A fake or tampered update reaches every user | Signed binaries and packages, HTTPS feed, release environment with approval, pinned actions | First public build |
| Someone patches out the licence check | Features that need the server (accounts, profile sync, cloud widgets) only work with a valid entitlement. The entitlement is short-lived, signed by the server (Ed25519) and bound to a device. | With the backend |
| Repacked copies with malware on piracy sites | Code signing, so the real installer shows our name; the website is the only download link | First public build |
| Reading the binary | Already done: release builds strip symbols, use LTO and abort on panic. Hide endpoint strings at build time. | With the backend |

What it will not do:

- No packers or virtualising protectors (VMProtect, Themida). Antivirus flags them, and they cost startup time and CPU, against "blazing fast".
- No kernel or driver anti-tamper.
- No hard kill on a dropped connection. See "Accounts".

Code signing is needed before the first public download. Without it, running the installer shows a blue "Windows protected your PC" screen and "Unknown publisher". A code signing certificate is a paid, yearly ID that proves the exe came from us, so Windows shows our name instead. Even signed, a brand-new app can still get the warning for its first downloads, until Windows has seen enough installs. Options to price: Azure Artifact Signing (formerly Trusted Signing; country eligibility to check), and cloud certificates from Certum or SSL.com. Velopack signs with any of them. The Microsoft Store signs Store apps itself.

## Accounts and the always-on connection (later)

Sign-in is required, and the dock checks in with the server regularly.

- Sign-in returns an entitlement valid for 24 hours, renewed in the background every 6 hours while online. Short, because most widgets need the internet anyway (Claude, Slack), founder's call on 2026-12-01.
- The 24 hours are for our own server, not the user's Wi-Fi: a server restart or outage must not blank every user's dock at once.
- Offline within those 24 hours, local widgets keep working and online ones show "offline". After that, the dock asks the user to sign in again. A refunded or shared account stops within a day.
- Each account has a device limit; signing in on a new PC past the limit lists the others to sign out.

Pieces the backend will need: sign-in, entitlement signing, the device list, profile sync, a webhook from the payment provider, and the cloud bridge (`CLOUD.md`). A merchant of record (Paddle, Lemon Squeezy, Polar and similar) collects VAT and sales tax in every country; compare them before building payments.

## Order of work

1. Inbox `Host` and `Origin` check, with a unit test and an end-to-end test. Done 2026-12-01.
2. `release.yml`, the changelog check and the public releases repo. Written 2026-12-01, not yet run. A `release/` branch dry run needs only a push; a tagged release also needs `RELEASES_TOKEN` and step 4.
3. Velopack spike. Done 2026-12-01; results under "Updates".
4. Velopack in the dock with the quiet-moment apply and "What's new". 1 to 2 days.
5. Code signing, once a certificate is bought. About 2 hours of setup.
6. Backend, accounts and payments. Later; scope it once the name and price are set.

## Decisions and open questions

| Question | Answer |
|---|---|
| Install ID | `Marbles`, decided 2026-12-01. It stays even if the product name changes. |
| Where updates live | A public releases-only GitHub repo, so there is nothing to host (founder, 2026-12-01). It can move later: each version reads the feed address it was built with, so one release pointing at a new address (our domain, the backend) moves everyone. |
| Offline grace | 24 hours, decided 2026-12-01. |
| Code signing | Open. A paid yearly certificate; needed before the first public download (see "Security"). |
| Microsoft Store | Open. The Store signs the app and updates it itself, so it would be a second path beside Velopack, not a replacement. |
