# Distribution

How Smart Dock reaches users, keeps itself up to date and resists tampering. Status on 2026-12-02: mostly a plan; what is built says "Done". Every "Proposed" line waits for the founder's yes.

## Proposals at a glance

| Area | Proposal | Why |
|---|---|---|
| Updates | [Velopack](https://docs.velopack.io/): Rust crate in the app, `vpk` in CI | Per-user install with no admin, delta updates, apply and relaunch in one call, MIT licence. |
| Install ID | `Marbles` (decided 2026-12-01) | Velopack names the install folder after it, and it can never change without breaking updates. |
| Update feed | A public releases-only GitHub repo; the source repo stays private | Free, with nothing to host or run. The client reads it with no token. The binaries are not the secret; the account is. |
| Channels | Stable from tags on `main`; Develop built every night from `develop`, in its own releases repo. From the first release on. | Testers get what the founder has already lived with; the founder gets every change the next morning. See "Channels". |
| Versions | `version` in `spike/Cargo.toml` is the one source; a `vX.Y.Z` tag starts a release | Semantic Versioning already set in `CONTRIBUTING.md`. No second counter to keep in sync. |
| Build numbers | Do not use increment.build; use `github.run_number` if a build number is ever needed | See "Versions". |
| Changelog | Keep the hand-written `CHANGELOG.md`; CI checks it and copies the version's section | Release notes and "What's new" come from one file, in human words. |
| Security | The server is the lock; the binary is only the door | A client binary can always be patched. What a crack cannot fake is the server. |
| Online services | One Cloudflare account: a Worker, D1, Durable Objects and the domain (decided 2026-12-02) | One dashboard and one bill for the API, the invite list, the website and the cloud bridge. Free for the beta. See "Private beta". |
| Sign-in | Email and password, or Google, from the dock; our Worker checks the invite list and signs a 24-hour pass | Nobody has to use Google. With Google, one consent screen covers the account and the calendar. The founder invites people by email. |
| Google Calendar | The dock reads Google Calendar directly with the user's own token | Calendar data and Google tokens never reach our server. |

## Updates

Goal: the user never runs an installer twice and never clicks "update".

1. **Install.** `Marbles-win-Setup.exe` from the website, about 10 MB because it carries the updater. One click, no wizard, installs to `%LocalAppData%\Marbles`, starts the dock. No admin prompt. A Start menu shortcut, no desktop icon.
2. **Check and download.** At start, then every 6 hours, the island starts `marbles-cli.exe update`. It reads the GitHub feed, downloads the update (a delta when possible) and exits. The HTTPS client lives only in that short process, never in the resident island. There is no event for "a release exists", so this is the one allowed timer. No check while the dock is hidden for a fullscreen app. GitHub allows 60 calls an hour per IP without a token, far above one every 6 hours.
3. **Apply at a quiet moment.** Only when no card is open, no prompt waits for an answer, nothing is fullscreen and the user has been idle for 2 minutes. The island fades out and relaunches itself; Velopack's startup hook finds the downloaded update, applies it and starts the new version, about 3 seconds in all. If no quiet moment comes, the next start (a Windows sign-in) applies it the same way.
4. **Say what changed.** The first time a new version runs, the island shows "Updated to 0.4 · What's new" once. A click opens the card with that version's changelog section, read from `CHANGELOG.md` built into the exe. No network needed.

Later, with the backend: a minimum version the server can raise for a security fix. The Stable and Develop channels are under "Channels".

Pillar check:

- UX first: zero clicks to update, plain "Updated to 0.4".
- Eye candy: the relaunch fades out and springs back in. It never blinks.
- Expandable: no change. The inbox port and the `marbles-cli` tool stay the same across updates.
- Blazing fast: the island carries only the startup hook (+0.4 MB). The HTTPS client (+2.4 MB) runs in `marbles-cli.exe update` for a few seconds every 6 hours, and never while hidden. Private memory still to measure in the real dock.

Built in the dock 2026-12-02 (`spike/src/update.rs`, `spike/src/login.rs`, `marbles-cli update`), with these details:

- Installed, the dock keeps its settings, state, log and packages in `%LocalAppData%\Marbles\data\`, because Velopack replaces `current\` on every update. Run from `target/release`, it keeps them beside the exe as before.
- `marbles-cli update` prints one line: `not installed: …` from a build folder, `up to date: X`, or `downloaded X (running Y): …`. The island logs that line and, when a download waits, tries to apply it.
- Leaving for an update, every marble shrinks to nothing over 0.7 s. Then Velopack swaps `current\` and starts the new version, whose marbles grow from nothing. If Velopack refuses, the marbles come back and the dock carries on.
- What's new: `data\marbles.version` holds the last version that ran. A higher version shows the marble once, with that version's changelog section: its headings, up to 6 changes clipped at 160 characters, then "N more changes. Click to read them all.", which opens the release page. The marble leaves when its card closes.
- Start with Windows: the install hook writes `Marbles` = `"%LocalAppData%\Marbles\Marbles.exe"` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, the uninstall hook removes it, and Settings > General toggles it. From a build folder the toggle reads "Works once Marbles is installed" and writes nothing.

Spike results, 2026-12-01 (`vpk` and `velopack` 1.2.161, a test app installed, updated twice and uninstalled on the founder's PC):

| Question | Result |
|---|---|
| Update and restart | 1.0.0 to 1.0.1 in 2.9 s from launch to the new version running, with a 45 KB delta instead of the 2.9 MB full package. |
| Apply at next start | Built in and on by default: `VelopackApp::build().run()` applies a downloaded update at the next launch. Tested 1.0.1 to 1.0.2. |
| Release notes in the app | `UpdateInfo.TargetFullRelease.NotesMarkdown` carries the `--releaseNotes` text. |
| .NET on the user's PC | Not needed. Setup, the updater and the stub are native 64-bit with no .NET runtime reference. Checked from the files, then run on a clean Windows Sandbox on 2026-12-02: install, start and uninstall all worked. |
| Install layout | `%LocalAppData%\Marbles\current\` holds the app. `%LocalAppData%\Marbles\Marbles.exe` is a stub, named after `--packTitle`, that starts the current version: run-at-login points at it. The Claude hooks only use the inbox port, so they need no path. |
| Running from `target/release` | Works: the hook does nothing and the update check reports "not installed". |
| Uninstall | Silent, runs the uninstall hook, removes the folder and the Apps entry. |
| `vpk pack` without the hook | Packs with no warning. Without `--runtime win-x64` it labels the package x86. |
| Exe size | Empty Rust exe 112 KB; with the startup hook 504 KB; with the GitHub check and download 2.49 MB (HTTPS, TLS and zip). |
| `windows` crate | `velopack` uses `windows` 0.62 and the dock pins 0.61.3, so both compile until the dock moves to 0.62. |

## Releases

`.github/workflows/release.yml` (written 2026-12-01, first dry run 2026-12-02) publishes to the public [brunomikoski/marbles-releases](https://github.com/brunomikoski/marbles-releases). It runs on a pushed `release/X.Y.Z` branch (a dry run) and on a pushed `vX.Y.Z` tag (the real release).

1. `.github/scripts/release-notes.ps1` fails unless the version, `version` in `spike/Cargo.toml` and a non-empty `## [X.Y.Z]` section in `CHANGELOG.md` all agree. It writes that section to `notes.md`.
2. On a tag: fail unless the tagged commit is on `main`.
3. `cargo build --release --locked`, `cargo clippy`, `cargo test`, as CI runs them.
4. Copy `Marbles.exe` and `marbles-cli.exe` into `publish/`. Install `vpk` 1.2.161, download the previous release for deltas, `vpk pack --packId Marbles --runtime win-x64` with `notes.md` as the release notes and a Start menu shortcut only.
5. Attach the packed output (the `Setup.exe` installer and the update packages) to the run, so a release branch can be installed in Windows Sandbox before tagging.
6. On a tag: `vpk upload github --publish` to the releases repo, and set the release text to `notes.md`.

Guards, because whoever can publish a release can run code on every user's PC:

- The tag push is the approval. GitHub's required reviewers only work on public repositories on our plan, and the source repo is private.
- The releases-repo token (`RELEASES_TOKEN`) is a fine-grained token that can write to `marbles-releases` only.
- Third-party actions are pinned to a commit SHA, not a tag.
- Two-factor sign-in on the GitHub account.

Before the first real release, both done:

- The dock calls `VelopackApp::build().run()` first thing in `main`, before it creates a window or binds the inbox (2026-12-02). Velopack starts the exe with `--veloapp-install`, `--veloapp-updated`, `--veloapp-obsolete` and `--veloapp-uninstall` and expects it to exit at once. `vpk pack` does not check for it, so a missing hook only shows when installing.
- `RELEASES_TOKEN` exists (set 2026-12-01; see `CONTRIBUTING.md`, "Releasing").

First dry run, 2026-12-02: `release/0.1.1`, 11 minutes on `windows-latest`. The version and changelog check, build, clippy, tests and pack passed, and Publish was skipped, as it should be on a branch. The `Marbles-0.1.1` artifact is 17.6 MB: `Marbles-win-Setup.exe` 12.5 MB, the full package 5.0 MB and a portable zip 5.0 MB. Installed in Windows Sandbox:

| Check | Result |
|---|---|
| Install | Setup finishes in about 1 s. `current\` holds `island-spike.exe` (2.35 MB) and `dock.exe` (2.59 MB), beside the `Marbles.exe` stub (467 KB) and `Update.exe` (5.2 MB). |
| First start | A normal install runs the install hook (122 ms), then starts the dock. `--silent` installs without starting it. The first update check ran 0.66 s after the start. On a clean PC with no Claude, Codex or other known app, the dock showed nothing. Since 2026-12-03 the starter marbles fill it after sign-in (see "Install and first run"). |
| Start with Windows | The install hook wrote the `Run` entry for the stub, and Settings > General shows the toggle on. |
| `marbles-cli update` | "up to date: 0.1.1" in under a second, because the releases repo has no release yet. |
| What's new | With `data\island-spike.version` set to 0.0.1, the marble showed "Updated to 0.1.1 · What's new", its card listed the changelog, and the marble left when the card closed. |
| Uninstall | `Update.exe --uninstall --silent` removed the folder and the `Run` entry. |
| Not checked | A real update, which needs two published releases; the fade-out and relaunch; the 2-minute idle rule on a live PC; a Windows sign-in running the `Run` entry. |

## Channels

Proposed 2026-12-02. Starts with the first stable release, together with the branches in `CONTRIBUTING.md`. Until then there is one channel, built from tags on `main`.

| | Stable | Develop |
|---|---|---|
| Built from | A `vX.Y.Z` tag on `main` | The tip of `develop` |
| When | When the founder says it is ready: answering a weekly reminder, or on demand | Every night if `develop` changed, or by hand from the Actions tab |
| Version | `0.2.0` | `0.3.0-dev.41`: the next minor after the newest stable, then the build number |
| Feed | [brunomikoski/marbles-releases](https://github.com/brunomikoski/marbles-releases), as today | `brunomikoski/marbles-develop`, a second public releases-only repo |
| Velopack channel | `win`, the default | `develop` |
| For | Testers, later everyone | The founder, and any tester who asks |
| What's new shows | That version's changelog section | The Unreleased section |

Why a second repo instead of prereleases in the first: the Velopack client reads only the 10 newest releases of a repo, and drops prereleases after that (`velopack` 1.2.161, `sources/github.rs`). After ten nightly builds with no stable release in between, a PC that missed the last stable update would find no stable release at all. A separate repo also means a broken nightly can never publish to stable users. Cost: one more repo to create, and `RELEASES_TOKEN` gets write access to both.

**Develop builds.** `.github/workflows/develop.yml`, on a nightly schedule (03:00 in Brasília) and by hand (`workflow_dispatch`):

1. On a Linux runner, skip the rest when the newest release in `marbles-develop` was built from the same `develop` commit. Each release's notes name its commit.
2. Work out the version: the next minor after the newest `vX.Y.Z` tag, plus `-dev.<run_number>`. Write it into `spike/Cargo.toml` for this build only, so the exe and the package agree.
3. Build, clippy and tests, as CI runs them.
4. `vpk pack --channel develop` with the Unreleased section of `CHANGELOG.md` as the notes, then `vpk upload github` to `marbles-develop`.

A quiet night costs a few seconds of Actions time. A build takes about 11 minutes, like the release dry run; Windows runners count double against a private repo's free minutes, so a month of nightly builds is roughly 660 minutes.

**Stable releases.** The steps in `CONTRIBUTING.md`, "Releasing", and `release.yml`, as today. Two ways in:

- On demand: the founder asks an agent for a stable release. The agent runs the release steps, then waits for the Sandbox check and the founder's yes before pushing the tag. The tag push stays the approval, as in "Releases". About 30 minutes, most of it CI.
- Weekly: on Mondays, a scheduled check opens one GitHub issue, "Stable 0.3.0?", when `develop` has changes `main` lacks and its newest nightly passed. The issue lists the Unreleased changelog. Whether it is stable enough stays the founder's call, made from running the develop build all week.

A hotfix branches from `main` as `hotfix/X.Y.Z`, ships as a stable release at once, and merges into `develop`, so the next nightly carries it too.

**Switching in the app.** Settings > General gets "Updates: Stable / Develop (daily, may break)". The dock keeps the choice in its settings, and `marbles-cli update` reads that channel's repo with Velopack's `ExplicitChannel`. Going back from Develop to Stable lands on a lower version (0.3.0-dev.41 to 0.2.0), so that switch also sets `AllowVersionDowngrade`, and settings written by a develop build must still load in stable. Either way the switch downloads at once and applies at the next quiet moment, like any update. There is one installer, the stable one; Develop is picked inside the app.

Pillar check:

- UX first: one setting with two plain choices. Testers stay on Stable unless they pick Develop.
- Eye candy: a channel switch is an ordinary update, with the same fade out and back in.
- Expandable: no change. A given version carries the same `marbles-cli` tool and inbox on both channels.
- Blazing fast: no change in the dock: one check every 6 hours, against one feed.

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
| A web page drives the local inbox: DNS rebinding lets it read `/dock/state` for item keys, then `POST /dock/press` to answer a waiting Claude Code permission prompt | Reject any request whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`, and any request with an `Origin` other than the dock's own panel. curl and agents send no `Origin`, so the `marbles-cli` tool and the hooks keep working. | Done 2026-12-01 (`spike/src/inbox.rs`). |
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

### Access: for life, for a time, or paid (built 2026-12-03)

Every kind of access is one date on the invite, `access_until`. None means for life: every beta tester, and anyone given it with `invite.ps1 -Lifetime`. A date means it ends then: `invite.ps1 -Days 365` gives a year. Sign-in and the 6-hourly renewal check it and answer `access_ended` with the day, so access stops within 6 hours of its end and the dock says why.

A subscription is the same date, moved by the payment provider. Its webhook sets `access_until` to the end of the paid period plus a few days' grace for a late renewal, adds the email when it is new, cuts it to now on a refund, and never touches a for-life invite. There is no second table to keep in step. Left for payments, parked until the founder picks it up: Stripe's webhook route with the signature check, the checkout link on the homepage, and an `access_ended` sentence that points at it.

### Payments: who sells (Stripe, decided 2026-12-03, parked)

Marbles sells worldwide, and the founder is tax resident in Portugal and wants the money in a Portuguese or Revolut account. Plain Stripe would make us the seller: we would register for, collect and file VAT and sales tax in every country that taxes digital sales. A merchant of record is the seller instead: it charges the customer, handles that tax, and pays us what is left.

| Option | Fee | Fit |
|---|---|---|
| **Stripe Managed Payments** (chosen) | 3.5% on top of Stripe's card fee ([Stripe](https://support.stripe.com/questions/managed-payments-pricing)) | Stripe is the merchant of record and handles indirect tax in more than 80 countries; Portugal (`PT`) is a supported business location, after Stripe's eligibility review ([eligibility](https://docs.stripe.com/payments/managed-payments/eligibility)). Software is an eligible category. Subscriptions work through Stripe Checkout or Payment Links only, which is the flow we want: a link from the homepage, then a webhook. The checkout cannot sit on `marbles.bar`. |
| Paddle | 5% + 50¢, or 10% on a sale under $10 ([Paddle](https://www.paddle.com/pricing), [comparison](https://paddle.com/compare/stripe)) | The established choice for desktop software; tax in 200+ jurisdictions. A EUR payout to a eurozone bank has no Paddle fee ([Paddle](https://www.paddle.com/help/manage/get-paid/is-there-a-fee-taken-for-payouts)). The fallback if Stripe's review says no. |
| Polar | 4% + 40¢ ([Polar](https://polar.sh/resources/pricing)) | Merchant of record for developers; pays out through Stripe Connect Express, and Portugal is on its payout list ([Polar](https://polar.sh/docs/merchant-of-record/supported-countries)). Younger than Paddle. |
| Lemon Squeezy | | Out: Stripe is closing it, and it stops taking payments on 31 March 2027 ([report](https://checkoutpage.com/blog/lemon-squeezy-shutting-down), [Lemon Squeezy](https://www.lemonsqueezy.com/blog/2026-update)). |

Open before building on Stripe Managed Payments:

- Whether its review accepts a sole trader, or wants a company; its pages do not say.
- The tax code for a subscription to a downloaded Windows app: "Downloadable Software" or "SaaS, electronic download" (both are on its list).
- Whether a Portuguese Stripe account pays out to a Revolut IBAN: Stripe's Payout settings show which bank countries it accepts. A EUR account in Portugal is the plain case.
- How the founder declares the income in Portugal: a question for the accountant.

A fixed fee per sale weighs most on a small monthly price, so a yearly plan keeps more of each sale with any of them.

## Private beta: sign-in, invites and Google Calendar

Proposed 2026-12-02; Cloudflare decided the same day, and the Worker in `server/` is live at `https://marbles.bar` (and at `https://marbles-api.badawe.workers.dev`, for builds from before the domain) and accepts the Marbles desktop Google client. The founder sends the installer to a few named people. They sign in with Google, see their own Google calendars on the taskbar, and get every new version with no clicks. Nobody else can use the app. This is the first part of "Accounts": sign-in, the 24-hour pass and its renewal. The device limit, payments and profile sync come later.

### One place: Cloudflare

Everything Marbles runs online lives in one Cloudflare account, with one dashboard and one bill:

| Piece | Cloudflare product |
|---|---|
| API: sign-in, invite check, 24-hour pass | A Worker (TypeScript) at `marbles.bar` |
| Invites and devices | D1 (SQLite) |
| Website, privacy policy and the account page | The same Worker, at the same address |
| Cloud bridge sockets (`CLOUD.md`) | Durable Objects, one per account |
| Domain and DNS | Cloudflare Registrar |
| Admin pages, later | Cloudflare Access in front of `/admin`, free up to 50 users |

The beta fits the Workers Free plan, which includes SQLite-backed Durable Objects. Workers Paid is $5 a month per account once limits bite. Update files stay on the GitHub releases repo, which already works and costs nothing.

Considered:

| Option | Why not |
|---|---|
| Supabase, with Vercel for the site | The Superlativos setup. Sign-in comes ready-made, but it is two dashboards, plus a third place for the cloud bridge sockets. A Free project pauses after a week of low database activity; Pro is $25 a month. |
| Vercel alone | No sign-in or database of its own; it adds them from marketplace partners, so it is still several services. |
| hospedeaqui.cloud | One panel for apps, databases and domains, at a fixed price in reais from R$ 9.90 a month (yearly). But it runs containers we write and keep running, with no sign-in service: the same auth code as on Cloudflare, plus a server to look after. Its uptime record is unknown to us, and a 24-hour outage signs every dock out. |

What Cloudflare costs over Supabase: we write the session code ourselves, about 300 lines plus tests. It stays small because Google does the sign-in and the dock does the browser part.

### Flow

```
dock ──1. browser: Google sign-in, PKCE, 127.0.0.1 listener ──▶ Google
     ◀────────── ID token, calendar access and refresh tokens ─┘
dock ──2. Google ID token ──▶ Worker: valid? email in invites? ──▶ device token + 24-hour pass
dock ──3. every 6 h: device token ──▶ Worker: still invited? ──▶ new pass, or "removed"
dock ──4. every 5 min: calendar list and events, Google token ──▶ Google Calendar API
```

1. **Sign in.** The dock opens the browser at Google's sign-in with a desktop OAuth client, PKCE and a one-shot listener on `127.0.0.1` at a random port. One consent screen asks for the email and to read calendars. The tab then says "You're signed in to Marbles. You can close this tab." The dock trades the code for Google's tokens itself.
2. **Check the invite.** The dock sends Google's ID token to the Worker. The Worker checks its signature against Google's published keys, its audience (our client ID) and `email_verified`, then looks the email up in `invites`. Invited: it returns a device token, stored hashed in `devices`, and a 24-hour pass signed with Ed25519, as in "Accounts". Not invited: "Marbles is invite-only for now. <email> isn't on the list yet."
3. **Stay signed in.** The device token and Google's refresh token are kept encrypted for the Windows user (DPAPI) under `%LocalAppData%\Marbles`. At start and every 6 hours, the dock trades the device token for a new pass. A refusal signs out at once. No answer keeps everything running until the pass runs out, 24 hours after the last success.
4. **Gate.** Signed out, the dock shows one marble, "Sign in to Marbles", and runs nothing else: no integrations and no inbox. Its card offers "Sign in with email" and "Sign in with Google".
5. **Calendar.** The Calendar marble gains Google as a source beside iCal links. It reads the calendar list, then the chosen calendars' events for the days it shows, straight from Google, every 5 minutes, the same timer as iCal links today. Sync tokens make a quiet calendar cost one small call. Google pushes changes only to a public web address, so the dock polls.
6. **Email and password** (added 2026-12-03). The dock opens our own sign-in page at `/signin` with the same PKCE and `127.0.0.1` listener as Google's. The page stretches the password in the browser (PBKDF2, 600,000 rounds) and sends only the result; the Worker checks it, then sends the browser back to the listener with a code good once for 5 minutes, and the dock trades code and verifier for the device token and pass. The first password comes from the link `invite.ps1` prints, good once for 7 days. An email account has no Google token: the Calendar marble offers "Connect calendar · with Google", which asks Google for the two calendar scopes only and keeps the Marbles sign-in as it is.

Founder admin, from the repo:

- Give access: `./server/invite.ps1 name@gmail.com`, for life. Add `-Days 365` for a year. It wraps `wrangler d1 execute`. The same insert also works from the D1 console in the Cloudflare dashboard.
- See who asked for an invite on the homepage: `./server/invite.ps1 -Waitlist`.
- Take access away: `./server/invite.ps1 -Remove name@gmail.com`. It deletes the invite, its password, that email's devices and its website sign-ins; the dock signs out at its next check, within 6 hours.
- A forgotten password: nothing to do. "Forgot your password?" on either sign-in page emails a fresh link (built 2026-12-03, see "Release emails and the download link"). Running `./server/invite.ps1 name@gmail.com` again still prints one to send by hand.

Google's rules that shape this, checked 2026-12-02:

| Rule | What we do |
|---|---|
| A consent screen left in "Testing" issues refresh tokens that expire after 7 days ([Google](https://developers.google.com/google-ads/api/docs/common-errors)). | Publish it "In production" from day one, or testers sign in again every week. |
| Reading calendar events is a sensitive scope ([Google](https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification)). An unverified app shows "Google hasn't verified this app" and takes 100 new users in total ([Google](https://support.google.com/cloud/answer/7454865)). | Fine for the beta: testers click Advanced, then Go to Marbles. Get verified before the public launch. |
| Verification asks for a homepage and a privacy policy on our own domain, and a reason for each scope. | The website comes before the public launch. |
| Ask for the narrowest scope ([Calendar scopes](https://developers.google.com/workspace/calendar/api/auth)). | `openid email profile`, `calendar.calendarlist.readonly` and `calendar.events.readonly`. Answering invites later adds `calendar.events`, asked the first time the user clicks Accept. |

In the dock: `fetch.rs` only sends GET with no headers today. Google needs a POST (token refresh) and a bearer header.

### Install and first run

Decided 2026-12-03: no first-run wizard. Its questions already had good answers (the calendars ticked in Google show first, the install turns on Start with Windows, Settings lists every marble), so first run is a few moments on the taskbar instead. Built the same day (`gate.rs`, `catalog::starter`, `integrations/welcome.rs`).

1. **Install.** `Marbles-win-Setup.exe` from the Download Marbles button on the getting-started page (`/download`), as in "Updates", or the install line on the same page, which also runs `marbles-cli setup` for Claude Code. Until the exe is signed, Windows shows "Windows protected your PC"; the invite message tells testers to click More info, then Run anyway.
2. **Sign in.** The dock shows one marble, "Sign in to Marbles". On a PC that has never signed in, its card rises by itself a second after the start, unless Do Not Disturb, Focus or a pause is on, and sinks after 6 seconds if nobody touches it. After a sign-out it waits for a hover.
3. **Starter marbles.** Signing in restarts the dock, and the first signed-in start adds the starter set, which grows in from nothing: the AI tools found on the PC (Claude Code, Codex, Antigravity), Calendar (meetings with Google, "Connect calendar" with email), Now playing (only its icon while nothing plays), Feedback (for the beta) and Make it yours. World clock and Markets stay off: they need a choice first, and Make it yours is where the user's AI asks for it.
4. **Make it yours.** Its card holds "Copy a prompt · for your AI", naming the AI tools on this PC, and "More ideas · in the guide". The prompt tells the agent where `marbles-cli` is and to read `marbles-cli guide` first, then to ask what the user checks often and build only what they pick, so it also works in Codex and Antigravity, which have no Marbles skill. The marble leaves 30 seconds after its card was last seen, like What's new.

A short free stretch is left to the getting-started page ("The marbles turned into small circles"). The dock never edits taskbar settings.

Not built: the starter marbles grow in together, not one after another.

### Pillar check

- UX first: one "Sign in with Google", one consent screen, and the calendars are there. An uninvited person gets a plain sentence, not an error code. The first useful marbles show with nothing to read or pick.
- Eye candy: the sign-in card rises out of its marble like every other card, and the starter set grows in from nothing after the sign-in restart.
- Expandable: no change once signed in. Signed out, the inbox is closed, so hooks and scripts reach nothing until sign-in. Make it yours sends the user straight to their own AI.
- Blazing fast: one small HTTPS call every 6 hours for the pass. Google calendar calls replace the iCal fetch on the same timer, with smaller bodies. No server sits between the dock and the calendar. First run adds one timer that fires once.

### Release emails and the download link

Built 2026-12-03; how to run them is in `server/README.md`, "Release emails".

- **Sender:** Resend, called from the Worker, from `hello@marbles.bar`. Chosen 2026-12-04 over Cloudflare Email Service, which emails only verified addresses until Workers Paid ($5 a month). Resend's free plan (3,000 emails a month, 100 a day, 3 domains) covers the beta on the account Superlativos already uses, so the two share that quota. `marbles.bar` is also onboarded in Cloudflare Email Sending: move back to it when Workers Paid comes for other reasons, so email lives in the one Cloudflare account.
- **When:** the tagged release is the event. The Release workflow posts the version's changelog section to the Worker after publishing, so there is no timer polling GitHub.
- **Who:** invited people who never signed in (after 3 days) and people whose Marbles has not checked in for 14 days. At most one email in 30 days, three in a row while away, one per version, none after a stop link or once access ended. People using Marbles get no email: What's new already shows on their taskbar.
- **Download:** the email's button and the guide's open `/download`, a redirect to the latest installer, with no sign-in. The installer is not the secret, the account is ("Security"), and every extra step before the download loses exactly the people these emails are for. Our own address means one change if the installer moves off GitHub. The Claude marble's card connects Claude Code with one click ("Connect Claude Code", the same code as `marbles-cli setup`), so no one needs PowerShell; the PowerShell line stays on the guide as a second way for Claude Code users.

Account page, built 2026-12-03; how it works and its setup are in `server/README.md`, "Account page":

- **Where:** `marbles.bar/account`, linked as "Sign in" from the homepage. Sign-in with the same email and password as in Marbles, sharing the 10-try lockout, or with Google. Signed in, it shows access (for life, until a date, or ended), the PCs signed in with when each was last seen and "Sign out this PC", Download Marbles, the guide and a switch for release emails.
- **Change password:** the Password row takes the current password and the new one twice, scrambled in the browser; a wrong current one counts toward the lockout. With no password yet (Google only), it offers Set a password with no current one. A change signs every other browser out of the account page; PCs stay signed in. Built 2026-12-04, with the set-password, sign-in, stop-email, showcase and privacy pages moved onto the site's dark layout.
- **Session:** a random token in a `__Host-account` cookie (HttpOnly, Secure, SameSite=Lax, 30 days), kept in D1 only as a SHA-256, like device tokens.
- **Forgot your password:** on both sign-in pages. The Worker emails the same one-time, 7-day set-password link as an invite, from `hello@marbles.bar`, at most once every 10 minutes per address, and answers the same whether or not the email is invited. A forgotten password no longer needs the founder.
- **Google on the web** uses its own Web OAuth client, `GOOGLE_WEB_CLIENT_ID`, next to the Desktop one, so a token minted for the app never signs in to the site. Without that ID the page offers email only. Live 2026-12-04: the Web client exists, migrations 0007 and 0008 are applied, and the founder signed in with Google on `marbles.bar/account`.

Pillar check for the account page: UX first, a tester fixes a forgotten password or an old PC alone, in plain words. Eye candy, the site's dark look; the email switch slides, a signed-out PC's row fades as the others close up, checked in a browser at desktop and 375 px. Expandable, no change. Blazing fast, nothing new in the dock; the page reads the account and its PCs in one D1 batch, and each change is one statement.

Pillar check for Change password and the dark pages (2026-12-04): UX first, a tester changes or adds a password without email or the founder, a wrong one says so and keeps the form open, and every page says where to go next. Eye candy, one layout for the whole site; the Password row slides open, the result swaps in with the green badge, checked in a browser at desktop and 375 px. Expandable, no change. Blazing fast, nothing new in the dock; a change is one check, one update and one delete in D1.

Pillar check: UX first, the email shows the exact marble the reader will see and one button; nobody using Marbles is emailed. Eye candy, the email has the website's dark desk and glass marble, checked in a browser at 680 and 360 px wide. Expandable, no change. Blazing fast, nothing new in the dock; the Worker sends only on a release.

## Order of work

1. Inbox `Host` and `Origin` check, with a unit test and an end-to-end test. Done 2026-12-01.
2. `release.yml`, the changelog check and the public releases repo. Written 2026-12-01; first dry run passed 2026-12-02, results under "Releases". A tagged release needs nothing more.
3. Velopack spike. Done 2026-12-01; results under "Updates".
4. Velopack in the dock with the quiet-moment apply, "What's new" and start with Windows. Done 2026-12-02; details under "Updates".
5. Founder setup. Done 2026-12-02: Google Cloud project `marbles-app-516520` with the Calendar API on, a Desktop OAuth client, and the consent screen "In production" and unverified (100-user cap), with the homepage and privacy policy served by the Worker; Cloudflare account with `wrangler` logged in. `RELEASES_TOKEN` was set 2026-12-01. The domain, `marbles.bar`, bought 2026-12-03. Left: point the consent screen's homepage and privacy links at it, then Google verification.
6. Worker, D1 tables and `invite.ps1` in `server/`. Done and deployed 2026-12-02 at `https://marbles-api.badawe.workers.dev`, with tests, the Google client ID set, `/` and `/privacy` pages.
7. Sign-in in the dock: browser sign-in, POST and headers in `fetch.rs`, DPAPI storage, the 6-hour pass, the gate, Sign out in the right-click menu. Built 2026-12-02 (`account.rs`, `gate.rs`, `secure.rs`, `integrations/signin.rs`), with unit tests and a signed-out end-to-end test. A test dock (`SMART_DOCK_PORT`) skips the gate unless `SMART_DOCK_GATE` is set; the gate is a door, not a lock, and the server-backed features are what a copied build cannot use. Left: the founder's first real sign-in, and the `GOOGLE_DESKTOP_CLIENT_SECRET` repository secret before the first tagged release (the release workflow stops without it).
8. Google as a Calendar source, with calendar picking. Built 2026-12-02: the calendar list every 30 minutes, events every 5, the calendars ticked in Google Calendar shown first, a "Google calendars" picker under the gear, duplicates with an iCal link merged, and "Connect calendar" when the calendar boxes were left unticked. Left: checking it against the founder's real calendars.
9. First run: the sign-in card rising by itself, the starter marbles and Make it yours, in place of the first-run card. Done 2026-12-03; details under "Install and first run".
10. First beta release: tag it and send the installer. About 1 hour.
11. Channels, after the first beta release: the `develop` branch and the `marbles-develop` repo, the nightly workflow, the weekly stable check and the Updates setting. About 1 day.
12. Before the public launch: code signing (about 2 hours once a certificate is bought), the website with the privacy policy, Google verification (weeks on Google's side), payments and the device limit.

Steps 4 and 6 can run side by side. Step 7 needs 5 and 6; steps 8 and 9 need 7. About 2 weeks of work to the first tester's PC.

## Decisions and open questions

| Question | Answer |
|---|---|
| Install ID | `Marbles`, decided 2026-12-01. It stays even if the product name changes. |
| Where updates live | A public releases-only GitHub repo, so there is nothing to host (founder, 2026-12-01). It can move later: each version reads the feed address it was built with, so one release pointing at a new address (our domain, the backend) moves everyone. |
| Offline grace | 24 hours, decided 2026-12-01. |
| Code signing | Open. A paid yearly certificate; needed before the first public download (see "Security"). |
| Microsoft Store | Open. The Store signs the app and updates it itself, so it would be a second path beside Velopack, not a replacement. |
| Online services | One Cloudflare account for the API, database, website, sockets and domain, decided 2026-12-02 because the founder wants a single place (see "Private beta"). |
| Sign-in methods | Proposed: Google only for the beta. An email code and Microsoft later. |
| Server language | Proposed: TypeScript on Workers, the best-supported path there. |
| Payments | Stripe, decided 2026-12-03: Managed Payments, Stripe as the merchant of record, with Paddle as the fallback (see "Payments: who sells"). Parked: not built until the founder asks. |
| Domain | `marbles.bar`, bought 2026-12-03 at Cloudflare Registrar for $50.20 a year. The website and the API share it, with no `api.` name: the app opens pages (sign-in, the guide, feedback) from the same address it calls. A later split is one Cloudflare route. |
| Release channels | Proposed 2026-12-02: Stable and Develop, starting with the first stable release (see "Channels"). |
| Develop feed | Proposed: its own public releases repo, `marbles-develop`, because the client reads only the 10 newest releases of a repo. |
| Stable cadence | Proposed: a weekly reminder issue, or on demand. The founder decides when develop is stable enough. |
