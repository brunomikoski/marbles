# Marbles API

The Cloudflare Worker behind the homepage, sign-in, crash reports and feedback. It checks a Google ID token or an email and password, looks the email up in the invite list, and signs the dock's 24-hour pass. The plan is in `DISTRIBUTION.md`, "Private beta".

## Invite people

From `server/`:

```powershell
./invite.ps1 name@gmail.com
./invite.ps1 name@gmail.com -Remove
./invite.ps1 -List
```

Inviting prints a link that sets a password for email sign-in. It works once, for 7 days; send it with the installer. Someone who signs in with Google can ignore it. It also prints the getting-started page, `/guide`, to send along. For a forgotten password or a lapsed link, run the same invite again: it prints a fresh link and keeps everything else.

Removing an invite also forgets that email's PCs; each one signs out at its next check, within 6 hours. Add `-Local` to work on the local test database.

## Beta waitlist

The homepage, `/`, asks visitors for their email to get an invite and keeps it in the `waitlist` table with the time. `./invite.ps1 -Waitlist` lists who asked, when, and whether they are invited yet; invite someone with `./invite.ps1 name@gmail.com` as above. `-Remove` also takes an email off the waitlist. A hidden form field catches simple bots: a post that fills it gets the same thanks and is not kept.

## Read reports

From `server/`:

```powershell
./reports.ps1
./reports.ps1 <id>
```

The first lists the 30 latest crash reports and feedback. The second saves one report's `log.txt`, `message.txt` and crash snapshot (`crash.dmp`, open it in WinDbg) to `reports/<id>/`, which git ignores. Reports are deleted after 90 days, and feedback nobody wrote within a day. Add `-Local` for the local test database.

## Marbles for new sign-ups and crash reports

`./watch.ps1` reads the live database and shows a marble on this PC for each kind of news: "New sign-up" when someone joins the waitlist, "New crash" when a crash report arrives. Each stays on the taskbar until you hover it and its card closes, and comes back only when there is something newer. The card lists the latest 6, with the new ones marked. It needs no server change: it asks D1 through wrangler, signed in as you, and writes the marbles as package files for the dock you run (the installed Marbles, else `spike/target/release`).

Each marble's gear has "Check for new sign-ups" (or "crash reports") to turn that check off, and "Check every" for 5, 10, 30 minutes or 1 hour (10 by default). The script reads both with `marbles-cli settings` at each run and asks the database only for a check that is on and due, so a run with nothing due costs no wrangler call. The gear shows once that marble has appeared; until then a check is on, every 10 minutes. A hidden marble's gear is in Marbles Settings, Integrations.

The first run only notes the newest rows, so old news never shows. It keeps that, and when each check last ran, in `watch-state.json`, which git ignores; `-Local` reads the local test database and keeps `watch-state.local.json`. A check that runs spends about 4 seconds of wrangler and a few D1 row reads.

To run it every 5 minutes while you are signed in to Windows (the gear then picks how often each check really runs):

```powershell
$script = (Resolve-Path ./watch.ps1).Path
$action = New-ScheduledTaskAction -Execute "conhost.exe" -Argument "--headless powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$script`"" -WorkingDirectory (Split-Path $script)
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 5)
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -MultipleInstances IgnoreNew -ExecutionTimeLimit (New-TimeSpan -Minutes 2)
Register-ScheduledTask -TaskName "Marbles sign-ups and crashes" -Action $action -Trigger $trigger -Settings $settings
```

`Unregister-ScheduledTask -TaskName "Marbles sign-ups and crashes"` stops it; delete `beta-signups.json` and `crash-reports.json` from the dock's `packages` folder to take the marbles away.

## Showcase page

`/showcase` serves `showcase/index.html` from the repo root, behind one shared password, for friends. A right password keeps that browser in for 30 days. To change the password, which also sends everyone back to the form, run `npx wrangler secret put SHOWCASE_PASSWORD` from `server/`. For `npm run dev`, put `SHOWCASE_PASSWORD=<password>` in `server/.dev.vars`, which git ignores. The page ships with the Worker, so edit it and run `npx wrangler deploy`.

## Getting-started page

`/guide` walks a tester through install, sign-in, using marbles and asking Claude for a new marble. Its install line, `irm <origin>/install.ps1 | iex`, runs `src/install.ps1` (the `.ps1` rule in `wrangler.jsonc` bundles it as text): it downloads `Marbles-win-Setup.exe` from the latest release in `brunomikoski/marbles-releases`, runs it, then runs `marbles-cli setup`, which connects Claude Code and installs the Marbles skill that ships inside the app. Keep the script plain ASCII, since Windows PowerShell 5.1 misreads anything else; a test checks it. The page and the script ship with the Worker, so a change to either needs `npx wrangler deploy`. In Marbles, "How Marbles works" in the right-click menu opens the page.

## Routes

| Route | Send | Answer |
|---|---|---|
| `POST /v1/session` | `{"id_token": "<Google ID token>", "device": "<PC name>"}`, or `{"code": "<sign-in code>", "verifier": "<PKCE verifier>", "device": "<PC name>"}` | 200 `{email, device_token, pass, expires_at}`; 403 `not_invited`; 401 `bad_token` or `bad_code`; 400 `bad_request` |
| `GET /signin` | Query `redirect` (`http://127.0.0.1:<port>` only), `challenge` (PKCE S256), `state` | The email and password form |
| `POST /signin` | Form fields `email`, `key`, and the three above | 303 to `<redirect>/?code=…&state=…`, the code good once for 5 minutes; else the form again with the reason |
| `GET /password/<token>` | | The set-password form, from the invite link |
| `POST /password/<token>` | Form field `key` | "Your password is set"; 404 once used or 7 days old |
| `POST /v1/pass` | `Authorization: Bearer <device_token>` | 200 `{email, pass, expires_at}`; 401 `removed` |
| `DELETE /v1/session` | `Authorization: Bearer <device_token>` | 204 |
| `POST /v1/report` | `Authorization: Bearer <device_token>`, `{"kind": "crash" or "feedback", version, log, dump}` (dump is the minidump in base64url) | 201 `{id}`, for feedback `{id, url}`; 401 `removed`; 400 `bad_request`; 413 `too_large` |
| `GET /` | | The homepage, with the invite form |
| `POST /` | Form field `email` | The "You're on the list" page; 400 with the form and the reason |
| `GET /guide` | | The getting-started page |
| `GET /install.ps1` | | The install script, as `text/plain` |
| `GET /showcase` | | The password form, or the showcase once the cookie is set |
| `POST /showcase` | Form field `password` | 303 to `/showcase` with a 30-day cookie; else the form again, 401 |
| `GET /feedback/<id>` | | The feedback form, for a day |
| `POST /feedback/<id>` | Form fields `message`, and `log=on` to keep the log | The thank-you page; 404 once answered or a day old |

Every refusal is `{"error": "<code>", "message": "<words to show the user>"}`.

Passwords never reach the server. The page runs PBKDF2-SHA256 over the password, 600,000 rounds salted with `marbles:<email>`, and sends that key; the server keeps a salted SHA-256 of the key (`invites.password`). The stretching runs in the browser because the Workers Free plan allows 10 ms of CPU a request, and 100,000 rounds alone take 15 ms on a fast PC. Ten wrong passwords in a row lock that email for 15 minutes. A wrong password, an email with no password yet and an email that is not invited all get the same answer.

The pass is a JWT signed with Ed25519 (`alg: EdDSA`): `sub` is the email, `dev` the device id, `exp` 24 hours after `iat`. The dock checks it with the key in `pass-public-key.txt`. Device tokens are stored only as SHA-256 hashes.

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
