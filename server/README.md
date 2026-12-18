# Marbles website

The Cloudflare Worker behind marbles.bar. Marbles is free and open source, so the Worker is only a website: it has no accounts, no database and no secrets. It serves the pages and the install script, and keeps a small door for installs that still expect the old account server.

## Routes

| Route | Answer |
|---|---|
| `GET /` | The homepage, `showcase/index.html` as it is, with structured data added from the page |
| `GET /guide` | The getting-started page |
| `GET /install.ps1` | The install script, as `text/plain` |
| `GET /download` | 302 to `Marbles-win-Setup.exe` in the latest release |
| `GET /changelog` | The repo's `CHANGELOG.md` |
| `GET /privacy` | The privacy policy |
| `GET /og.png`, `GET /favicon.ico`, `GET /apple-touch-icon.png` | The link preview picture (1200×630), the app icon and a 180×180 home screen icon |
| `GET /robots.txt`, `GET /sitemap.xml` | Crawl rules and the public pages, from `src/site.ts` |
| `GET /showcase` | 301 to `/` |
| The old-install door | See below |

An unknown address under `/v1/` answers `404 not_found` in JSON; any other unknown address gets the "Nothing here" page. `HEAD` answers like `GET`, without the body. Plain `http://marbles.bar` moves to https (308), `www.marbles.bar` moves to the bare domain (301), and https answers carry HSTS.

## Old installs

`src/legacy.ts` keeps Marbles up to 0.1.0-dev.11 from being locked out. Those installs expect the account server and update themselves, but until they do:

| Route | Answer |
|---|---|
| `POST /v1/pass` | 200 `{"email": "", "pass": "open", "expires_at": <ten years from now>}`, which an old dock stores and keeps running on |
| `DELETE /v1/session` | 204 |
| `POST /v1/session`, `POST /v1/report` | 410 `{"error": "gone", "message": "…"}`: no account is needed any more, update Marbles; feedback now goes to GitHub issues |
| `/signin`, `/account`, `/forgot`, `/admin`, `/password/<anything>`, `/mail/off/<anything>` | One page, any method: Marbles is free and open source, the install line, the download and links to the guide and the repo |

Delete `src/legacy.ts`, its line in `route` in `src/index.ts` and `test/legacy.spec.ts` once no install older than the first sign-in-free release is in use.

## Pages

- **Homepage.** `src/home.ts` serves `showcase/index.html` unchanged, so nothing in the Worker depends on its markup. `src/site.ts` builds the JSON-LD (Organization, WebSite, SoftwareApplication and FAQPage) from the page's description and its Questions, so editing the FAQ updates it. Retake `showcase/og.png` when the hero changes.
- **Guide.** `/guide` starts with a line to paste in PowerShell, `irm <origin>/install.ps1 | iex`, which runs `src/install.ps1` (the `.ps1` rule in `wrangler.jsonc` bundles it as text). Keep that script plain ASCII, since Windows PowerShell 5.1 misreads anything else; a test checks it.
- **Changelog.** `/changelog` renders `CHANGELOG.md`, bundled by the `.md` rule in `wrangler.jsonc`: each version's Highlights, with everything else behind a fold, and an anchor per version.
- **Search engines.** `src/site.ts` lists the public pages (`/`, `/guide`, `/changelog`, `/privacy`); every other HTML page answers with `X-Robots-Tag: noindex`, so add a new public page to that list.
- **Layout.** Every page the Worker builds, except the homepage and the guide, uses `shell` in `src/pages.ts`.

The pages ship with the Worker, so a change to any of them goes live with `npx wrangler deploy`.

## Develop

From `server/`:

- `npm install`, then `npm run dev` to try it locally. `dev.upstream_protocol` is `https` in `wrangler.jsonc` so the http redirect doesn't loop.
- `npm test` runs the Worker in the local Workers runtime.
- `npm run check` type-checks the Worker and the tests.
- `npx wrangler login` once, then `npx wrangler deploy`. It publishes `marbles.bar`, `www.marbles.bar` and the `workers.dev` address.

CI runs `npm run check` and `npm test` on pull requests that touch `server/` or `showcase/`.
