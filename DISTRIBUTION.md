# Distribution

How Marbles reaches users and updates itself. Marbles is free and open source under the MIT licence: no account, no sign-in, no payments. What is built lives in the code; this file keeps the decisions behind it and the work still to do. Release steps: `.github/workflows/release.yml` and `CONTRIBUTING.md`, "Releasing". Website routes and runbook: `server/README.md`.

## Decisions

- **No packers or virtualising protectors** (VMProtect, Themida): antivirus flags them, and they cost startup time and CPU. The code is public, so nothing needs hiding.
- **Unsigned, people install with a pasted PowerShell line.** The website and `/guide` lead with `irm https://marbles.bar/install.ps1 | iex`; `/download` stays as the second way. A file PowerShell downloads carries no Mark of the Web, so neither Edge nor SmartScreen ("Windows protected your PC") warns. Smart App Control checks every unsigned exe, downloaded or not, so the script checks it first and says how to turn it off. The cost: "paste this into PowerShell" is also how ClickFix phishing works, so the page links the script to read. Back to the download button once Marbles is signed.
- **Install id `Marbles` never changes.** Velopack names the install folder after it, and changing it breaks updates, even if the product is renamed.
- **No update download code in the resident island.** Velopack's GitHub download (HTTPS, TLS and zip, about 2.4 MB) runs only in the short-lived `marbles-cli update`; the island carries only the startup hook.
- **One timer for updates.** No event exists for "a release exists", so the island starts `marbles-cli update` at start and every 6 hours, and once more a minute after a check that failed. Google pushes calendar changes only to a public web address, so the calendar polls too.
- **The Velopack hook runs first in `main`**, before any window or the inbox. Velopack starts the exe with `--veloapp-*` flags and expects it to exit at once; `vpk pack` does not check, so a missing hook only shows when installing.
- **The update feed is the source repo's own releases**, `brunomikoski/marbles`. Each installed copy reads the feed address it was built with, and versions up to 0.1.0-dev.12 were built with `brunomikoski/marbles-releases`, the feed from when the source was private. So every release goes to both until the old repo is archived ("Future work"). Never delete the old repo: an install that has not updated yet reads only that address.
- **Versions:** `version` in `spike/Cargo.toml` is the one source, and a `vX.Y.Z` tag starts a release. Do not use increment.build: a hosted counter with no authentication, and an outside server in every release build. If a build number is ever needed, use `github.run_number`.
- **Changelog:** `CHANGELOG.md` is the one text behind GitHub's release notes, What's new and marbles.bar/changelog. Write each line for the user: "Answer Claude's questions from the card", never "Add PermissionRequest route".

## Releases

Whoever can publish a release can run code on every user's PC, so:

- The tag push is the approval. The repo is public, so GitHub's required reviewers are available: add an environment with required reviewers to the release job before more people can push tags.
- Pull requests from forks never see secrets, and the release workflow runs only on tags and `release/**` branches.
- The release job publishes to this repo with the workflow's own token. Checkout does not keep that token, so the build and the tests never see it.
- `RELEASES_TOKEN` is a fine-grained token that can write to the old feed repo only, and it goes away with that repo.
- Third-party actions stay pinned to a commit SHA, not a tag.
- The release build restores the Rust cache that `cache.yml` saves from `main` whenever `Cargo.lock` or the toolchain changes, and saves none itself. A tag can read only `main`'s caches, so no pull request's build can reach a release.
- Two-factor sign-in on every maintainer's GitHub account.

## Online services

- The Worker at `marbles.bar` serves the website only: the homepage, the getting-started page, the changelog, `install.ps1` and the `/download` redirect. It has no database, no accounts and no email service. Everything online stays in one Cloudflare account, with the domain.
- The app opens pages from `marbles.bar`, so the website and the install script keep their addresses.
- Google Calendar data and Google tokens never reach our server: the dock reads Google directly.
- The Google consent screen stays "In production": in "Testing", refresh tokens expire after 7 days. A build from source has no Google client secret, so Calendar works through an iCal link there unless the builder adds their own (`README.md`, "Build from source").

## Future work

Checked against the code on 2026-12-04; none of it is built.

- **Retire `marbles-releases`.** Once one release is in both repos: point `SETUP_URL` (`server/src/site.ts`), `server/src/install.ps1` and the README badge at `brunomikoski/marbles` and deploy the Worker. Then take "Publish to the old feed", `OLD_FEED_REPO` and `RELEASES_TOKEN` out of `release.yml`, and archive the old repo. Archived, it still serves its last release, which sends late updaters on to the new feed.
- **Channels.** Stable from `vX.Y.Z` tags on `main`. Develop built every night from `develop` into its own public repo, `marbles-develop`, as Velopack channel `develop`, version `X.Y.0-dev.<run_number>`. Its own repo because the Velopack client reads only the 10 newest releases, so nightlies would hide the last stable one, and a broken nightly can never reach stable users. Left: `develop.yml`, the repo, "Updates: Stable / Develop" in Settings > General, `marbles-cli update` reading the chosen feed (`ExplicitChannel`, plus `AllowVersionDowngrade` back to Stable), and a weekly "Stable X.Y.Z?" issue. Starts with the first stable release, with the branches in `CONTRIBUTING.md`.
- **Code signing**, before the first public download. Unsigned, the installer shows "Windows protected your PC" and "Unknown publisher", and repacked copies look like ours. Options to price: Azure Artifact Signing (country eligibility to check), Certum or SSL.com cloud certificates, and SignPath Foundation's free code signing for open source projects (unverified: check that Marbles qualifies and what it requires). Velopack signs with any of them.
- **Google verification**, before the public launch. Unverified, Google shows a warning and allows 100 users in total. It needs the homepage and a privacy policy on `marbles.bar` and a reason for each scope.
- **Microsoft Store.** Open. The Store signs and updates the app itself, so it would be a second path beside Velopack, not a replacement.

## Cloud bridge (parked 2026-12-03)

Cloud services (claude.ai, Claude Duet, ChatGPT, Grok, CI) showing islands on the PC through our server. Parked: Marbles is local, and a relay works against that. Nothing is built; the full plan and research are in git history as `CLOUD.md`.

- Cloud islands must never reach `/dock/press` or answer a local prompt, and the inbox keeps refusing any `Host` or `Origin` that is not this PC.
- If revived: one remote MCP door for AI clients plus a plain webhook, both feeding one socket the dock opens. Start with a half-day spike on `workers.dev`: OAuth and a `/mcp` whose `show_island` only logs, tried as a custom connector in claude.ai, Duet and Grok. Real connectors use `marbles.bar`: a connector URL can never move.
- Share the validator: the checks in `spike/src/integrations/custom.rs` become a crate built for the dock and, as WASM, for the Worker.
- No callback URLs: calling an address a caller names turns our server into a proxy. Callers wait on the answer instead.
- `ask` and `get_answer` are two tools because a click can take hours and clients cut off long tool calls.
