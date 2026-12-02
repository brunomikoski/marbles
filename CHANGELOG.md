# Changelog

Every change a user would notice goes here, newest first. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/). Work in progress sits under Unreleased; a release moves it under its version and date.

## [Unreleased]

### Added

- Turn glass refraction off from the tray menu ("Glass refraction") or with `dock refraction off`, for the lighter glass from before: the dock stops reading the screen, its CPU use drops to zero and it shows in screenshots again. It is on by default, and the dock remembers the choice.
- A Claude Code session that ends its turn with a question shows "waiting for you" in amber and stays on the dock until you reply. The card shows the question. Both Claude Desktop's closing question and a last line ending in "?" count.
- Put your own island on the dock: post an activity, an own island or a widget to `island/<id>` (`dock send island/<id> @file.json`). The dock checks every rule in `GUIDELINES.md` and refuses with a plain reason, merges updates faster than once a second, and shows the island while it is the most urgent one. See "Build an island" in `GUIDELINES.md`.
- `dock` command-line tool for agents, scripts and tests: `state`, `send`, `card open|close`, `press`, `shot` and `quit`. `SMART_DOCK_PORT` runs a test dock beside the real one.
- Unit tests, end-to-end tests that drive a real dock through `dock`, and CI on every push and pull request to `main` and `develop`.
- Card rows read environment, conversation name and status, with a second line for the current plan step or the running tool.
- Answer Claude Code permissions and questions from buttons on the card (Claude Desktop sessions). The card stays open while a prompt waits.
- A card that lists every Claude Code session across projects. It opens on hover; a click on a row jumps to that session.
- A native island in the taskbar gap: glass capsule, spring motion, quiet mode, hidden for fullscreen apps, every taskbar edge.
- HTML motion mock and the product, design and platform docs.

### Changed

- A Claude permission on the card looks like the motion mock: "Claude wants to run" with the command in a code box, then Deny, Always allow and Allow once on the right. The buttons press in under the pointer.
- The glass bends what sits behind it near the edge, with a faint colour fringe, and shapes behind it stay readable through a lighter frost, as in the motion mock. To do this the dock reads the screen behind it, so the dock no longer appears in screenshots, recordings or screen shares (`dock shot` still shows it).
- The island and its card read as glass: they keep the colour of what sits behind them, a brighter band of glass runs along the edge, and a thin rim catches light from the top left. Card text is also easier to read over bright windows.
- The dock follows taskbar changes and stays above the taskbar through Windows events instead of polling. Idle CPU dropped from about 160 ms to 2 to 4 ms every 30 s, and while a fullscreen app runs the dock runs no timers at all.
- The card rises out of the island as one glass shape joined by a neck, and sinks back into it when it closes, with the motion mock's springs. It springs to its new size when rows come and go, and the island's colour crossfades between states.
- The island and its card cast a soft shadow, and their text blurs in and out as it changes, as in the motion mock.

### Fixed

- Claude Code sessions stay on the dock when the dock restarts. Before, a session that had finished or was waiting for you dropped off until its next event. Sessions whose Claude process has ended don't come back, and a prompt's command or file content is never written to disk.
- A new Claude Desktop session shows its conversation name within seconds. Before, it showed its folder name until its first turn ended. A session's folder name also no longer changes when it moves to a subfolder.

### Security

- Web pages can no longer reach the dock. A site open in your browser could post to the dock's local inbox and, through DNS rebinding, read it and answer a waiting Claude Code prompt. The inbox now refuses any request whose host or origin is not this PC.
