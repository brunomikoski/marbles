# Marbles API

The Cloudflare Worker behind the homepage, sign-in, crash reports and feedback. It checks a Google ID token or an email and password, looks the email up in the invite list, checks its access has not ended, and signs the dock's 24-hour pass. The decisions behind it are in `DISTRIBUTION.md`.

## Invite people

From `server/`:

```powershell
./invite.ps1 name@gmail.com
./invite.ps1 name@gmail.com -Days 365
./invite.ps1 name@gmail.com -Lifetime
./invite.ps1 name@gmail.com -Remove
./invite.ps1 -List
```

A new invite is for life, like every beta tester's. `-Days 365` gives a year from today instead, and `-Lifetime` takes an end date away. Inviting again without either keeps the access the email had, so a fresh password link never changes it. The script prints the access it set, and `-List` shows each email's: `for life`, or the day it ends.

When access ends, sign-in and the 6-hourly renewal answer 401 `access_ended`, with the day it ended. The dock signs out within 6 hours and shows that sentence; once the email has more time, the person signs in again.

Inviting prints a link that sets a password for email sign-in. It works once, for 7 days; send it with the getting-started page, whose Download Marbles button gets the installer. Someone who signs in with Google can ignore it. It also prints the getting-started page, `/guide`, to send along. A forgotten password needs nothing from you: "Forgot your password?" emails a fresh link (see "Account page"). For a lapsed link, you can also run the same invite again: it prints a fresh link and keeps everything else.

Removing an invite also forgets that email's PCs, website sign-ins and check-in days; each PC signs out at its next check, within 6 hours. Add `-Local` to work on the local test database.

## Beta waitlist

The homepage, `/`, asks visitors for their email to get an invite and keeps it in the `waitlist` table with the time. `./invite.ps1 -Waitlist` lists who asked, when, and whether they are invited yet; invite someone with `./invite.ps1 name@gmail.com` as above, or everyone waiting at once from the testers page. `-Remove` also takes an email off the waitlist. A hidden form field catches simple bots: a post that fills it gets the same thanks and is not kept.

## Testers page

`/admin` is the founder's page: signed in on `/account` as the founder (`CONTACT` in `src/pages.ts`), the account page links it as "Testers". Anyone else signed in gets "Nothing here"; someone signed out goes to sign in.

- **Waiting for an invite:** every waitlist email not invited yet, with "Invite all". Each gets an invite for life and the invite email with their own set-password link, the install steps and every version's biggest changes, recorded in `mailings` for the latest version in `releases` like `./mail.ps1 <version> -Invite`. Someone Resend refuses stays waiting, with Resend's error name on the page, and the button tries them again. It invites 40 per click, below the Worker's limit on outside calls.
- **Invited:** every tester but the founder, newest check-in first: "Using" when Marbles checked in during the last 7 days, "Away" before that, "Not yet" when it never has, with when it was last seen, on how many of the last 7 days it ran, how many PCs are signed in and the Marbles version on them. The top line counts them.

"Last seen" is `invites.seen_at`, which sign-in and the pass renewal set: Marbles renews when it starts and every 6 hours while it runs, so it is when Marbles last ran, to within 6 hours. Signing in on the website doesn't count. Each sign-in and renewal also adds that UTC day to `checkins`, one row per email and day, and deletes rows older than 90 days (`KEEP_SECONDS`, as for reports). Marbles sends its version with both, kept in `devices.version`; a Marbles from before 0.1.0-dev.8 sends none, and its PCs show no version.

## Read reports

From `server/`:

```powershell
./reports.ps1
./reports.ps1 <id>
```

The first lists the 30 latest crash reports and feedback. The second saves one report's `log.txt`, `message.txt`, `setup.json` (the marbles, Windows, processor, memory and screens of that PC) and crash snapshot (`crash.dmp`, open it in WinDbg) to `reports/<id>/`, which git ignores. Reports are deleted after 90 days. Add `-Local` for the local test database.

## Marbles for new sign-ups and crash reports

`./watch.ps1` reads the live database and shows a marble on this PC for each kind of news: "New sign-up" when someone joins the waitlist, "New crash" when a crash report arrives. Each stays on the taskbar until you hover it and its card closes, and comes back only when there is something newer. The card lists the latest 6, with the new ones marked. The sign-ups card notes where each older one stands (waiting, invited, opened Marbles), and while anyone waits for an invite a "Waiting for an invite" tile counts them; a click on it, or on a line, opens the testers page, where "Invite all" invites them. The sign-ups marble also comes back when its card would change: "1 opened Marbles" when someone listed opens Marbles for the first time, with their line marked, and "Watching sign-ups" when the number waiting changes, as after Invite all. It needs no server change: it asks D1 through wrangler, signed in as you, and writes the marbles as package files for the dock you run (the installed Marbles, else `spike/target/release`).

The dock runs it, not Windows Task Scheduler: each package names `watch.ps1` as its refresher, so it runs only while Marbles runs, that marble is on the dock and no game or other app is fullscreen, at low priority and with 10% of the processor at most. Each run checks one marble, the one the dock names in `MARBLES_ISLAND`.

1. Run `./watch.ps1` once from `server/`. It writes both marbles, marks nothing as new and declares the refresher.
2. In each marble's gear, turn on "Keep up to date". "Check every" sets how often (10 minutes by default), and "Check now" runs it at once. A marble that has left the taskbar has its gear in Marbles Settings, Integrations.

The first run only notes the newest rows, so old news never shows. It keeps them in `watch-state.json`, which git ignores; `-Local` reads the local test database and keeps `watch-state.local.json`. A check spends about 4 seconds of wrangler and a few D1 row reads, and writes the marble again only when there is news. What the last run printed is in `refresh\beta-signups.log` and `refresh\crash-reports.log`, beside the dock's `packages` folder.

To take the marbles away, delete `beta-signups.json` and `crash-reports.json` from the dock's `packages` folder. A scheduled task from an older setup is no longer needed: `Unregister-ScheduledTask -TaskName "Marbles sign-ups and crashes"`.

## Homepage

`/` serves `showcase/index.html` from the repo root. `src/home.ts` swaps its invite block (`<div class="join" id="join">`) for the live form, or for "You're on the list" after a sign-up, so keep that block in the page. The old `/showcase` address redirects to `/`. `/og.png` serves `showcase/og.png`, the 1200×630 picture that shared links show: a shot of the hero while Claude asks for permission, so retake it when the hero changes. The page ships with the Worker, so edit it and run `npx wrangler deploy`.

Search engines: `src/site.ts` lists the public pages (`/`, `/guide`, `/privacy`) for `/robots.txt` and `/sitemap.xml`, and gives `/guide` and `/privacy` their description, canonical address and link preview; the homepage keeps its own in `showcase/index.html`. Every other HTML page answers with `X-Robots-Tag: noindex`, so add a new public page to that list. The homepage's JSON-LD (Organization, WebSite, SoftwareApplication and FAQPage) is built from the page itself, its description and its Questions, so editing the FAQ updates it. Plain `http://marbles.bar` moves to https (308), `www.marbles.bar` moves to the bare domain (301), and https answers carry HSTS. `dev.upstream_protocol` is `https` in `wrangler.jsonc` so `npm run dev` doesn't loop on that redirect.

## Getting-started page

`/guide` walks a tester through install, sign-in, using marbles and asking Claude for a new marble. Install starts with a line to paste in PowerShell, `irm <origin>/install.ps1 | iex`, which runs `src/install.ps1` (the `.ps1` rule in `wrangler.jsonc` bundles it as text): it stops with plain words if Smart App Control is on, downloads `Marbles-win-Setup.exe` from the latest release in `brunomikoski/marbles-releases`, runs it, then runs `marbles-cli setup`, which connects Claude Code and installs the Marbles skill that ships inside the app. Below it, Download the installer opens `/download`: a redirect to `Marbles-win-Setup.exe` in the latest release, so pages keep one address if the installer ever moves. No sign-in is needed to download, because the app asks for it before it does anything. Keep the script plain ASCII, since Windows PowerShell 5.1 misreads anything else; a test checks it. The page and the script ship with the Worker, so a change to either needs `npx wrangler deploy`. In Marbles, "How Marbles works" in the tray icon's menu opens the page.

`/changelog` renders the repo's `CHANGELOG.md`, bundled by the `.md` rule in `wrangler.jsonc`: each version's Highlights, with everything else behind a fold, and an anchor per version. What's new in the app and the release emails link there, so a release goes live on it with `npx wrangler deploy`.

## Release emails

When a version is tagged, the Release workflow sends its changelog section to `POST /v1/release`, and the Worker emails the testers who need a nudge, from `hello@marbles.bar` through Resend, with replies going to the founder:

- **Never signed in**, invited 3 days ago or more: how to install and sign in, a fresh set-password link when they have no password yet, and what's new.
- **Away**, no PC of theirs has checked in for 14 days: Marbles updates itself when it starts, and what's new since it last ran.

Everyone else is left alone: a Marbles that runs already shows "What's new" on the taskbar. Nobody gets two emails in 30 days, more than three in a row while away, or the same version twice, and an invite whose access has ended gets none. "Using Marbles" is `invites.seen_at`, which sign-in and the 6-hourly pass renewal set.

Each email has the look of the website: a taskbar with the marble they will see ("Sign in to Marbles", or "Updated to X.Y.Z · What's new"), the install line to paste in PowerShell, and the version's Highlights from `CHANGELOG.md` (or, for older versions without them, its first six changes); every change is one link away on marbles.bar/changelog. Each also has a stop link, and the one-click stop header mail apps show as Unsubscribe; once stopped, that address gets no more release emails.

From `server/`:

```powershell
./mail.ps1 0.2.0
./mail.ps1 0.2.0 -To you@gmail.com
./mail.ps1 0.2.0 -Send
```

The first sends nothing: it lists who is due an email and saves both emails to `reports/mail-new.html` and `reports/mail-back.html` to open in a browser. Before the version has its changelog section it uses Unreleased. The second sends one real email to an invited address, without counting it. The third sends what the workflow sends, for when it could not. Add `-Local` for `npm run dev`, with `RELEASE_KEY` in `.dev.vars`.

### Invite everyone to a version

`-Invite` sends the invite email instead, by hand only: to every tester whose access runs and who hasn't stopped the emails, whatever the rules above say. Each gets their own set-password link, the install steps, a step that asks for feedback through the Feedback marble or a reply, and the six biggest changes of every version so far, newest first. A develop build (`X.Y.Z-dev.N`) is called a develop alpha in the subject, title and first lines. It counts like a release email, so nobody gets it twice for one version, nor the automatic one within 30 days.

```powershell
./mail.ps1 0.1.0-dev.1 -Invite
./mail.ps1 0.1.0-dev.1 -Invite -To you@gmail.com
./mail.ps1 0.1.0-dev.1 -Invite -Send
```

The first previews it to `reports/mail-invite.html` and lists who would get it, the second sends one test, the third sends it to everyone.

One-time setup, about 15 minutes:

1. In Resend, Domains, Add Domain, `marbles.bar`, and add the DNS records it shows to `marbles.bar` in Cloudflare. Once it says Verified, API Keys, Create API Key, with Sending access to `marbles.bar` only, and from `server/` run `npx wrangler secret put RESEND_API_KEY` and paste it.
2. Make the release key and put it in three places, from `server/`: `$key = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))`, then `Add-Content ../.env.local "RELEASE_KEY=$key"`, `$key | npx wrangler secret put RELEASE_KEY` and `gh secret set RELEASE_KEY --repo brunomikoski/taslkbar-island --body $key`.
3. `npx wrangler d1 migrations apply marbles --remote`, then `npx wrangler deploy`.
4. Resend's free plan sends 3,000 emails a month and 100 a day, shared by every domain on the account. A send past that fails with `daily_quota_exceeded` or `monthly_quota_exceeded`, and that person is tried again at the next release. Without the `RESEND_API_KEY` secret every send fails with `no_resend_key`; without the `RELEASE_KEY` secret, the workflow skips the step.

## Account page

`/account` is where an invited person signs in on the website, with the same email and password as in Marbles or with Google; the homepage links it as "Sign in". Signed in, it shows their access (for life, until a date, or ended), the PCs signed in with when each was last seen and a "Sign out this PC" button, the Download Marbles button, a link to the guide, and a switch for release emails (`invites.mail_off`). Signing a PC out deletes its `devices` row, so that dock signs out at its next check, within 6 hours.

The browser keeps a random token in a `__Host-account` cookie: HttpOnly, Secure, SameSite=Lax, for 30 days. D1 keeps only its SHA-256, in `sessions`, like device tokens; signing out deletes the row. Wrong passwords count toward the same 10-try lockout as the app's sign-in page.

"Forgot your password?" on both sign-in pages opens `/forgot`. It emails the same one-time, 7-day set-password link as an invite, through Resend, at most once every 10 minutes per address (`invites.reset_at`), and gives the same answer whether or not the email is invited. A send Resend refuses is logged as `password email not sent: <error>`, with Resend's error name.

Change password, in the Password row, takes the current password and the new one, both scrambled in the browser like at sign-in (`old` and `key`). A wrong current password counts toward the same lockout. Someone who has only used Google has no password yet; the row offers Set a password, which needs no current one. Either way the Worker deletes every other `sessions` row of that email, so other browsers sign out; PCs stay signed in. The form posts with `fetch` and the page swaps in the answer, like the PC and email buttons.

Every page the Worker serves except the homepage and the guide uses one layout, `shell` in `src/pages.ts`, with the guide's colours: the sign-in pages, set-password, the stop-email pages, the showcase door and the privacy policy.

Google sign-in on the website uses its own OAuth client, of type Web application, in Google Cloud project `marbles-app-516520`, so a token made for the app never opens the site. Its ID is `GOOGLE_WEB_CLIENT_ID` in `wrangler.jsonc`; without it the page offers email only. To try it with `npm run dev`, the client needs `http://localhost` and `http://localhost:8787` among its Authorized JavaScript origins.

## Routes

| Route | Send | Answer |
|---|---|---|
| `POST /v1/session` | `{"id_token": "<Google ID token>", "device": "<PC name>", "version": "X.Y.Z"}`, or `{"code": "<sign-in code>", "verifier": "<PKCE verifier>", "device": "<PC name>", "version": "X.Y.Z"}` | 200 `{email, device_token, pass, expires_at}`; 403 `not_invited`; 401 `bad_token`, `bad_code` or `access_ended`; 400 `bad_request` |
| `GET /signin` | Query `redirect` (`http://127.0.0.1:<port>` only), `challenge` (PKCE S256), `state` | The email and password form |
| `POST /signin` | Form fields `email`, `key`, and the three above | 303 to `<redirect>/?code=…&state=…`, the code good once for 5 minutes; else the form again with the reason |
| `GET /password/<token>` | | The set-password form, from the invite link |
| `POST /password/<token>` | Form field `key` | "Your password is set"; 404 once used or 7 days old |
| `GET /account` | The `__Host-account` cookie, if any | The account page when signed in, else the sign-in form (email and password, and Google once `GOOGLE_WEB_CLIENT_ID` is set) |
| `POST /account` | Form fields `email`, `key` | 303 to `/account` with the cookie; else the form again with the reason: 401 for a wrong password, 429 while locked |
| `POST /account/google` | Form field `credential`, Google's ID token for the Web client | 303 to `/account` with the cookie; 401 for a bad token, 403 with "isn't on the list yet" |
| `POST /account/pc` | The cookie, form field `id` | Deletes that PC of the signed-in email; 303 to `/account` |
| `POST /account/mail` | The cookie, form field `mail`: `on` or `off` | Sets `invites.mail_off`; 303 to `/account` |
| `POST /account/password` | The cookie, form fields `key` (the new password) and `old` (the current one, once a password is set) | The account page with "Password changed" or "Password set", other browsers signed out; 401 for a wrong current password, 429 while locked, 400 for a broken form; 303 to `/account` when signed out |
| `POST /account/signout` | The cookie | Deletes the session and clears the cookie; 303 to `/account` |
| `GET /admin` | The cookie | The testers page for the founder; 404 for anyone else signed in; 303 to `/account` when signed out |
| `POST /admin/invite` | The cookie | Invites everyone waiting, 40 at most, and emails each the invite; the testers page with how many were invited and who Resend refused; 404 and 303 as above |
| `GET /forgot` | | The "Forgot your password?" form |
| `POST /forgot` | Form field `email` | "Check your email", the same for any email; mails a set-password link to an invited one, once per 10 minutes; 400 with the form for what isn't an email |
| `POST /v1/pass` | `Authorization: Bearer <device_token>`, optionally `{"version": "X.Y.Z"}` | 200 `{email, pass, expires_at}`; 401 `removed` or `access_ended` |
| `DELETE /v1/session` | `Authorization: Bearer <device_token>` | 204 |
| `POST /v1/report` | `Authorization: Bearer <device_token>`, `{"kind": "crash" or "feedback", version, message, log, dump, setup}` (dump is the minidump in base64url, setup a JSON object; feedback needs a message) | 201 `{id}`; 401 `removed`; 400 `bad_request` or `empty`; 413 `too_large` |
| `GET /` | | The homepage, with the invite form |
| `POST /` | Form field `email` | The "You're on the list" page; 400 with the form and the reason |
| `GET /guide` | | The getting-started page |
| `GET /install.ps1` | | The install script, as `text/plain` |
| `GET /download` | | 302 to `Marbles-win-Setup.exe` in the latest release |
| `GET /mark.png` | | The Marbles mark, for emails |
| `GET /favicon.ico`, `GET /apple-touch-icon.png` | | The app icon (`spike/assets/marbles.ico`) and a 180×180 home screen icon (`showcase/apple-touch-icon.png`) |
| `GET /robots.txt`, `GET /sitemap.xml` | | Crawl rules and the public pages, from `src/site.ts` |
| `POST /v1/release` | `Authorization: Bearer <release key>`, `{"version": "X.Y.Z", "notes": "<the version's changelog section>"}`; add `"dry": true` to only preview, `"to": "<invited email>"` to send one test, or `"kind": "invite"` to invite every tester instead | 200 `{version, sent, failed}`, or with `dry` `{version, audience, previews}`; 401 `bad_key`; 400 `bad_request`; 404 `not_invited` for `to` |
| `GET /mail/off/<token>` | | "Stop these emails?" with a button |
| `POST /mail/off/<token>` | Anything; a mail app's one-click stop sends `List-Unsubscribe=One-Click` | "Done"; 404 for a link that matches no one |
| `GET /showcase` | | 301 to `/` |

Every refusal is `{"error": "<code>", "message": "<words to show the user>"}`. An unknown address under `/v1/` answers `404 not_found` the same way; any other unknown address gets the "Nothing here" page. `HEAD` answers like `GET`, without the body.

Passwords never reach the server. The page runs PBKDF2-SHA256 over the password, 600,000 rounds salted with `marbles:<email>`, and sends that key; the server keeps a salted SHA-256 of the key (`invites.password`). The stretching runs in the browser because the Workers Free plan allows 10 ms of CPU a request, and 100,000 rounds alone take 15 ms on a fast PC. Ten wrong passwords in a row, on either sign-in page, lock that email for 15 minutes. A wrong password, an email with no password yet and an email that is not invited all get the same answer.

The pass is a JWT signed with Ed25519 (`alg: EdDSA`): `sub` is the email, `dev` the device id, `exp` 24 hours after `iat`. Its public key is `pass-public-key.txt`; the dock does not check the signature yet, only `expires_at`. Device tokens are stored only as SHA-256 hashes.

## First deploy

One time, about 15 minutes, after the Google Desktop OAuth client exists:

1. `npm install`, then `npx wrangler login`.
2. `npx wrangler d1 create marbles`, and paste the printed `database_id` into `wrangler.jsonc`.
3. `npx wrangler d1 migrations apply marbles --remote`.
4. Put the Google Desktop client ID in `GOOGLE_CLIENT_IDS` in `wrangler.jsonc` (comma-separated for more than one).
5. `npx wrangler deploy`. It prints the addresses: `https://marbles-api.<account>.workers.dev`, kept on for builds from before the domain, and `marbles.bar`, the custom domain in `routes`.
6. `node scripts/keys.mjs` saves the private key as `PASS_KEY` in the repo's `.env.local` (ignored by git) and writes `pass-public-key.txt`. Then send it to the Worker with `(Select-String '^PASS_KEY=(.+)$' ../.env.local).Matches.Groups[1].Value | npx wrangler secret put PASS_KEY`, and commit `pass-public-key.txt`.

Account details and secrets live in `.env.local` at the repo root; `.env.example` lists what goes there.

## Develop

- `npm test` runs the Worker in the local Workers runtime with a local D1.
- `npm run check` type-checks the Worker and the tests.
- A schema change is a new file in `migrations/`, applied with `npx wrangler d1 migrations apply marbles --remote`.
