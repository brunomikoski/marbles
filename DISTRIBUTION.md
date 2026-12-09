# Distribution

How Marbles reaches users, updates itself and resists tampering. What is built lives in the code; this file keeps the decisions behind it and the work still to do. Release steps: `.github/workflows/release.yml` and `CONTRIBUTING.md`, "Releasing". Server routes and runbook: `server/README.md`.

## Decisions

- **The server is the lock, the binary only the door.** A client binary can always be patched, so never rely on client-side protection. The sign-in gate keeps honest people out; what a copied build cannot use is anything that needs our server and a valid pass.
- **No packers or virtualising protectors** (VMProtect, Themida): antivirus flags them, and they cost startup time and CPU. No kernel or driver anti-tamper. No hard kill on a dropped connection.
- **The 24-hour pass covers our server's outages, not the user's Wi-Fi.** A server restart must not blank every dock at once. The dock renews the pass every 6 hours: a refusal signs out at once, no answer keeps the dock running until the pass ends.
- **The installer is public, the account is the secret.** `/download` needs no sign-in: every step before the download loses the people the release emails are for.
- **Unsigned, testers install with a pasted PowerShell line.** Emails and `/guide` lead with `irm https://marbles.bar/install.ps1 | iex`; `/download` stays as the second way. A file PowerShell downloads carries no Mark of the Web, so neither Edge nor SmartScreen ("Windows protected your PC") warns. Smart App Control checks every unsigned exe, downloaded or not, so the script checks it first and says how to turn it off. The cost: "paste this into PowerShell" is also how ClickFix phishing works, so the email links the script to read. Back to the download button once Marbles is signed.
- **Install id `Marbles` never changes.** Velopack names the install folder after it, and changing it breaks updates, even if the product is renamed.
- **No update download code in the resident island.** Velopack's GitHub download (HTTPS, TLS and zip, about 2.4 MB) runs only in the short-lived `marbles-cli update`; the island carries only the startup hook.
- **One timer for updates.** No event exists for "a release exists", so the island starts `marbles-cli update` at start and every 6 hours, and once more a minute after a check that failed. Google pushes calendar changes only to a public web address, so the calendar polls too.
- **The Velopack hook runs first in `main`**, before any window or the inbox. Velopack starts the exe with `--veloapp-*` flags and expects it to exit at once; `vpk pack` does not check, so a missing hook only shows when installing.
- **The update feed is a public releases-only repo**, `brunomikoski/marbles-releases`; the source repo stays private. Each version reads the feed address it was built with, so one release pointing at a new address moves everyone.
- **Versions:** `version` in `spike/Cargo.toml` is the one source, and a `vX.Y.Z` tag starts a release. Do not use increment.build: a hosted counter with no authentication, and an outside server in every release build. If a build number is ever needed, use `github.run_number`.
- **Changelog:** `CHANGELOG.md` is the one text behind GitHub's release notes, What's new and the release emails. Write each line for the user: "Answer Claude's questions from the card", never "Add PermissionRequest route".

## Releases

Whoever can publish a release can run code on every user's PC, so:

- The tag push is the approval. GitHub's required reviewers work only on public repos on our plan, and the source repo is private.
- `RELEASES_TOKEN` is a fine-grained token that can write to the releases repo only.
- Third-party actions stay pinned to a commit SHA, not a tag.
- The release build restores the Rust cache that `cache.yml` saves from `main` whenever `Cargo.lock` or the toolchain changes, and saves none itself. A tag can read only `main`'s caches, so no pull request's build can reach a release.
- Two-factor sign-in on the GitHub account.

## Online services

- Everything online stays in one Cloudflare account: the Worker at `marbles.bar` (API, website, account page), D1, Durable Objects if the cloud bridge comes back, and the domain. The founder wants one dashboard and one bill. Rejected: Supabase with Vercel (two dashboards, and a Free project pauses), hospedeaqui.cloud (containers to run ourselves, unknown uptime).
- The website and the API share `marbles.bar`, with no `api.` name: the app opens pages from the address it calls.
- Email is the one exception: Resend, from `hello@marbles.bar`, on the account Superlativos also uses, because Cloudflare Email Service sends only to verified addresses until Workers Paid. `marbles.bar` is already onboarded in Cloudflare Email Sending: move back when Workers Paid comes for other reasons.
- Google Calendar data and Google tokens never reach our server: the dock reads Google directly.
- The Google consent screen stays "In production": in "Testing", refresh tokens expire after 7 days.

## Payments

Parked. Stripe Managed Payments chosen 2026-12-03, with Stripe as the merchant of record and Paddle the fallback; a subscription will move the invite's `access_until`, with no second table. Do not raise it until the founder does.

## Future work

Checked against the code on 2026-12-04; none of it is built.

- **Channels.** Stable from `vX.Y.Z` tags on `main`. Develop built every night from `develop` into its own public repo, `marbles-develop`, as Velopack channel `develop`, version `X.Y.0-dev.<run_number>`. Its own repo because the Velopack client reads only the 10 newest releases, so nightlies would hide the last stable one, and a broken nightly can never reach stable users. Only `update::develop()` exists. Left: `develop.yml`, the repo, "Updates: Stable / Develop" in Settings > General, `marbles-cli update` reading the chosen feed (`ExplicitChannel`, plus `AllowVersionDowngrade` back to Stable), and a weekly "Stable X.Y.Z?" issue. Starts with the first stable release, with the branches in `CONTRIBUTING.md`.
- **Code signing**, before the first public download. Unsigned, the installer shows "Windows protected your PC" and "Unknown publisher", and repacked copies look like ours. Options to price: Azure Artifact Signing (country eligibility to check), Certum or SSL.com cloud certificates. Velopack signs with any of them.
- **Google verification**, before the public launch. Unverified, Google shows a warning and allows 100 users in total. It needs the homepage and privacy policy on `marbles.bar` and a reason for each scope.
- **Device limit.** Signing in on a PC past the limit lists the others to sign out.
- **Entitlement bound to the device.** The pass is an Ed25519 JWT naming the device id, but the device holds no key of its own and the dock reads only `expires_at`, not the signature. Bind it to a device key before server-backed features carry value.
- **Minimum version.** A floor the server can raise for a security fix.
- **Microsoft Store.** Open. The Store signs and updates the app itself, so it would be a second path beside Velopack, not a replacement.

## Cloud bridge (parked 2026-12-03)

Cloud services (claude.ai, Claude Duet, ChatGPT, Grok, CI) showing islands on the PC through our server. Parked: Marbles is local, and a relay works against that. Nothing is built; the full plan and research are in git history as `CLOUD.md`.

- Cloud islands must never reach `/dock/press` or answer a local prompt, and the inbox keeps refusing any `Host` or `Origin` that is not this PC.
- If revived: one remote MCP door for AI clients plus a plain webhook, both feeding one socket the dock opens. Start with a half-day spike on `workers.dev`: OAuth and a `/mcp` whose `show_island` only logs, tried as a custom connector in claude.ai, Duet and Grok. Real connectors use `marbles.bar`: a connector URL can never move.
- Share the validator: the checks in `spike/src/integrations/custom.rs` become a crate built for the dock and, as WASM, for the Worker.
- No callback URLs: calling an address a caller names turns our server into a proxy. Callers wait on the answer instead.
- `ask` and `get_answer` are two tools because a click can take hours and clients cut off long tool calls.
