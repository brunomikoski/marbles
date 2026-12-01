# Changelog

Every change a user would notice goes here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/). Work in progress sits under Unreleased; a release moves it under its version and date.

## [Unreleased]

### Added

- Put your own island on the dock: post an activity, an own island or a widget to `island/<id>` (`dock send island/<id> @file.json`). The dock checks every rule in `GUIDELINES.md` and refuses with a plain reason, merges updates faster than once a second, and shows the island while it is the most urgent one. See "Build an island" in `GUIDELINES.md`.
- `dock` command-line tool for agents, scripts and tests: `state`, `send`, `card open|close`, `press`, `shot` and `quit`. `SMART_DOCK_PORT` runs a test dock beside the real one.
- Unit tests, end-to-end tests that drive a real dock through `dock`, and CI on every push and pull request to `main` and `develop`.
- Card rows read environment, conversation name and status, with a second line for the current plan step or the running tool.
- Answer Claude Code permissions and questions from buttons on the card (Claude Desktop sessions). The card stays open while a prompt waits.
- A card that lists every Claude Code session across projects. It opens on hover; a click on a row jumps to that session.
- A native island in the taskbar gap: glass capsule, spring motion, quiet mode, hidden for fullscreen apps, every taskbar edge.
- HTML motion mock and the product, design and platform docs.

### Changed

- The dock follows taskbar changes and stays above the taskbar through Windows events instead of polling. Idle CPU dropped from about 160 ms to 2 to 4 ms every 30 s, and while a fullscreen app runs the dock runs no timers at all.
