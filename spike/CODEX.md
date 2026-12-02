# Codex marble

The Codex marble is built into Marbles. Enable it under Show or use auto-detect in Marbles Settings. It watches the local Codex session directory (`CODEX_HOME/sessions`, or `~/.codex/sessions`) for changes; it does not alter Codex settings. Activity already in progress appears after its session file next changes. Subagent sessions are excluded.

The marble shows a project as working while its latest recorded turn is active and briefly highlights completed turns. Desktop rows open their Codex chat using `codex://threads/<id>`; CLI rows try to bring Codex forward. The account's latest reported usage windows appear on the card and the first window appears on the idle marble. Usage is reported by Codex during activity, may be delayed, and disappears after its reset time until Codex reports a new value.

Codex's local session records do not expose a reliable live approval request or a way to answer one. Approval alerts and buttons are not implemented. A separate integration with the live Codex client would be needed; do not infer a pending approval from a quiet session or submit an answer on the user's behalf.

Before release, run `cargo test` and `cargo clippy --all-targets -- -D warnings`. On a Windows desktop, run `cargo test --test dock codex_turns_drive_its_island -- --ignored`, then check a real Codex desktop chat, its link, and usage updates visually. These desktop checks require a working Windows taskbar and the installed Codex URI handler.
