# Marbles

Small live widgets in the empty space of your Windows 11 taskbar: the AI agent waiting on you, your next meeting, what is playing. Free and open source.

![A Windows 11 taskbar with marbles on it, one showing that Claude Code is asking for permission](showcase/og.png)

[![MIT licence](https://img.shields.io/badge/licence-MIT-blue)](LICENSE)
[![Latest release](https://img.shields.io/github/v/release/brunomikoski/marbles-releases?include_prereleases)](https://github.com/brunomikoski/marbles-releases/releases)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)

## Install

Open PowerShell, paste this line and press Enter:

```powershell
irm https://marbles.bar/install.ps1 | iex
```

It installs Marbles and connects Claude Code and the Claude Desktop app if you use them. [Read the script](https://marbles.bar/install.ps1) first if you like. Prefer an installer? [Download it](https://marbles.bar/download).

Marbles needs Windows 11. It is not code-signed yet, so Windows may warn you ("Windows protected your PC"): click More info, then Run anyway. More at [marbles.bar](https://marbles.bar) and in the [getting-started guide](https://marbles.bar/guide).

## What you get

- **AI agents:** Claude Code, Codex and Antigravity. See which agent waits on you, answer its question or permission request from the taskbar without taking focus, and see how much usage is left.
- **Clocks, calendar, weather, markets, Now playing and a hardware monitor.**
- Drag, merge, split and pull marbles off the taskbar; they take the empty space beside your app icons on any edge, monitor and display scale, and never cover a button.

What sets it apart: there is no widget store. Ask your own AI client for a marble, and it builds one through [`GUIDELINES.md`](GUIDELINES.md), the `marbles-cli` tool and a bundled skill, with no change to the app. The dock draws it, so it looks and moves like the built-in ones. For example, a job's progress is one post:

```json
{ "kind": "activity", "title": "Blender", "accent": "#e87d0d",
  "parts": [["glyph", "spark"], ["progress", 0.4], ["title", "Shot 12"], ["detail", "40%"]] }
```

```powershell
marbles-cli send island/render '@render.json'
```

`marbles-cli.exe` lives in `%LOCALAPPDATA%\Marbles\current\` and is not on the PATH.

## What it never does, and what leaves your PC

Marbles never covers a taskbar button, takes focus, stays over a fullscreen app, or ships a browser engine. There is no account and no sign-in. It does not send your prompts, your code or your agents' replies anywhere.

Some things do leave your PC:

- Calendar, straight between your PC and Google, if you connect it.
- Weather, straight to Open-Meteo, and to GeoJS when you pick automatic location.
- Prices, from CoinGecko and AwesomeAPI.
- An update check on GitHub every 6 hours.

## Build from source

You need Windows 11 and the Rust toolchain pinned in [`spike/rust-toolchain.toml`](spike/rust-toolchain.toml) (`rustup` installs it on the first build). From `spike/`:

```powershell
cargo build --release
./target/release/Marbles.exe
```

Before you open a pull request, run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.

To run a development copy beside an installed one, give it its own port: `$env:SMART_DOCK_PORT = "47900"`, then start `Marbles.exe` and `marbles-cli.exe` from that same shell. Quit the running dock before you rebuild: Windows locks the exe while it runs.

A build from source has no Google key, so Calendar works through an iCal link (Google, Outlook or iCloud). To connect Google from the Calendar marble, build with your own Google OAuth desktop client secret in the `GOOGLE_DESKTOP_CLIENT_SECRET` environment variable (or in a git-ignored `.env.local` at the repository root).

## The repository

| Folder | What is in it |
|---|---|
| `spike/` | Marbles itself: the dock, `marbles-cli`, the tests |
| `server/` | The Worker behind marbles.bar: the website, the installer script and the download |
| `showcase/` | The homepage |
| `mock/` | The HTML motion mock that set the look |
| `studio/` | The promo video studio |
| `skills/` | The bundled skill that teaches an AI client to build marbles |

| Document | What it says |
|---|---|
| [`GUIDELINES.md`](GUIDELINES.md) | The contract every marble follows, also shipped as `marbles-cli guide` |
| [`DOCK.md`](DOCK.md) | How the dock draws and runs marbles |
| [`DESIGN.md`](DESIGN.md) | The visual system |
| [`PRODUCT.md`](PRODUCT.md) | Who it is for, the four pillars, what it will not do |
| [`MISTAKES.md`](MISTAKES.md) | Lessons from past bugs |
| [`spike/NOTES.md`](spike/NOTES.md) | Measured results and Windows gotchas |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Branches, pull requests, releases |
| [`DISTRIBUTION.md`](DISTRIBUTION.md) | Updates, the website and parked plans |
| [`CHANGELOG.md`](CHANGELOG.md) | What changed in each version |

## Contributing

Issues and pull requests are welcome, from people and from their AI agents. Start with [`CONTRIBUTING.md`](CONTRIBUTING.md), and use [`SECURITY.md`](SECURITY.md) for vulnerabilities.

## Licence

[MIT](LICENSE). The licences of the Rust crates Marbles is built from are in [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt), which ships with the app. Claude, Codex, Antigravity, Windows and other names and logos belong to their owners, and Marbles is not affiliated with them.
