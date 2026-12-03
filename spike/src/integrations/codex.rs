use std::sync::{Arc, LazyLock};
use std::time::Instant;

use serde_json::Value;

use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::integrations::agent::{folder, running, short, text, Agents, Session, Tool, Window};
use crate::process;
use crate::status::Action;

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/codex.path"), Rule::EvenOdd));
const COLOR: Rgba = Rgba(0.75, 0.75, 0.75, 1.0);
const APP: &str = "codex.exe";
const DESKTOP: &str = "App";
const CLI: &str = "CLI";

pub type Codex = Agents<Rollouts>;

pub struct Rollouts;

impl Tool for Rollouts {
    type Data = ();
    const ID: &'static str = "codex";
    const TITLE: &'static str = "Codex";
    const SUMMARY: &'static str = "Local Codex chat activity";
    const APPS: &'static [&'static str] = &[APP];
    const SOURCES: &'static [&'static str] = &[DESKTOP, CLI];
    const INK: Rgba = COLOR;

    fn logo() -> Arc<Icon> {
        LOGO.clone()
    }

    fn hear(codex: &mut Codex, route: &str, _: &str, event: &Value, reply: Reply, now: Instant) {
        if route == "event" {
            hear(codex, event, now);
        }
        reply.send("ok".into());
    }

    fn open(key: &str, session: &Session<Self>) -> Action {
        if session.source == DESKTOP && valid_id(key) {
            return Action::Open(format!("codex://threads/{key}"));
        }
        process::window_pid(APP).map(Action::Focus).unwrap_or(Action::None)
    }
}

fn hear(codex: &mut Codex, event: &Value, now: Instant) {
    let kind = text(event, "event");
    if kind == "limits" {
        limits(codex, event);
        return;
    }
    if !matches!(kind, "task_started" | "task_complete" | "turn_aborted" | "item") {
        return;
    }
    let Some(id) = event["id"].as_str().filter(|id| !id.is_empty()) else {
        return;
    };
    let session = codex.session(id);
    if let Some(cwd) = event["cwd"].as_str() {
        session.folder(cwd);
    }
    session.source = match event["desktop"].as_bool() == Some(true) {
        true => DESKTOP,
        false => CLI,
    };
    if let Some(title) = event["title"].as_str().map(str::trim).filter(|title| !title.is_empty()) {
        session.title = title.to_string();
    }
    let msg = &event["msg"];
    match kind {
        "task_started" => session.turn(now),
        "task_complete" => session.finish(now, msg["last_agent_message"].as_str()),
        "turn_aborted" => session.stop(None),
        _ => {
            session.busy(now);
            if let Some(step) = step(msg) {
                session.doing = Some(step);
            }
        }
    }
    note!("codex {kind} {}", short(id));
}

fn limits(codex: &mut Codex, event: &Value) {
    let limits = &event["limits"];
    if limits["limit_id"] != "codex" {
        return;
    }
    let windows =
        ["primary", "secondary"].map(|key| &limits[key]).into_iter().filter_map(|w| Window::read(w["window_minutes"].as_u64()?, w));
    codex.limits_at(text(event, "timestamp"), windows.collect::<Vec<_>>());
}

fn step(item: &Value) -> Option<String> {
    let path = |value: &Value, key: &str| folder(text(value, key));
    match text(item, "type") {
        "CommandExecution" => command(&item["parsed_cmd"][0]),
        "FileChange" => {
            let file = item["changes"].as_object()?.keys().next()?;
            Some(format!("Editing {}", folder(file)))
        }
        "McpToolCall" => {
            let title = text(&item["arguments"], "title").trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
            Some(format!("Using {}", text(item, "tool")))
        }
        "WebSearch" => Some(format!("Searching the web for {}", text(item, "query")).trim_end().to_string()),
        "ImageView" => Some(format!("Viewing {}", path(item, "path"))),
        _ => None,
    }
}

fn command(parsed: &Value) -> Option<String> {
    let named = |verb: &str, value: String| (!value.is_empty()).then(|| format!("{verb} {value}"));
    let found = match text(parsed, "type") {
        "read" => named("Reading", folder(text(parsed, "path"))).or_else(|| named("Reading", text(parsed, "name").to_string())),
        "search" => named("Searching for", text(parsed, "query").to_string()),
        "list_files" => named("Listing", folder(text(parsed, "path"))),
        _ => None,
    };
    found.or_else(|| running(text(parsed, "cmd")))
}

fn valid_id(id: &str) -> bool {
    id.len() == 36 && id.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock;
    use crate::integrations::agent::{KEPT, LIT};
    use crate::status::{Integration, Section, Tone};
    use serde_json::json;

    fn send(c: &mut Codex, body: Value, now: Instant) {
        let (reply, _) = crate::inbox::reply();
        c.receive("event", body.to_string().as_bytes(), reply, now);
    }

    fn event(c: &mut Codex, kind: &str, now: Instant) {
        send(c, json!({"id":"one", "cwd":"D:/work/project", "desktop":true, "event":kind}), now);
    }

    #[test]
    fn tracks_turns_and_expires_finished_sessions() {
        let now = Instant::now();
        let mut c = Codex::default();
        event(&mut c, "task_started", now);
        assert!(c.items(now)[0].busy);
        assert_eq!(c.items(now)[0].name, "project");
        event(&mut c, "task_complete", now);
        assert_eq!(c.items(now)[0].status.tone, Tone::Success);
        assert_eq!(c.items(now + LIT)[0].status.tone, Tone::Calm);
        assert!(c.items(now + KEPT).is_empty());
        event(&mut c, "task_started", now + KEPT);
        event(&mut c, "turn_aborted", now + KEPT);
        assert!(c.items(now + KEPT).is_empty());
    }

    #[test]
    fn a_finished_turn_leaves_once_the_card_has_shown_it() {
        let now = Instant::now();
        let mut c = Codex::default();
        event(&mut c, "task_started", now);
        c.seen("one", now);
        assert!(c.items(now)[0].busy, "seeing a working turn leaves it working");
        event(&mut c, "task_complete", now);
        c.seen("one", now);
        assert!(c.items(now).is_empty());
    }

    #[test]
    fn limits_are_ordered_saved_and_expire() {
        let now = Instant::now();
        let mut codex = Codex::default();
        let resets = clock::epoch() + 3600;
        let limit = |codex: &mut Codex, timestamp, used| {
            let data = json!({"event":"limits", "timestamp":timestamp, "limits":{"limit_id":"codex", "primary":{"used_percent":used, "window_minutes":300, "resets_at":resets}}});
            send(codex, data, now);
        };
        limit(&mut codex, "2026-12-02T12:00:00Z", 42);
        limit(&mut codex, "2026-12-02T11:00:00Z", 9);
        assert_eq!(codex.windows[0].used, 42.0);
        let mut restored = Codex::default();
        restored.restore(&codex.save(now), now);
        assert_eq!(restored.windows[0].used, 42.0);
        assert!(matches!(&restored.sections(now)[1], Section::Meters(m) if m[0].value == "42%"));
        let expired = json!({"windows":[{"minutes":300, "used_percent":30, "resets_at":1}]});
        let mut again = Codex::default();
        again.restore(&expired, now);
        assert!(again.windows.is_empty());
    }

    #[test]
    fn opens_desktop_chat_only_for_valid_identifiers() {
        let now = Instant::now();
        let mut c = Codex::default();
        let id = "01a2371f-79a6-7f50-9a95-525f10d5df6a";
        send(&mut c, json!({"id":id, "desktop":true, "event":"task_started"}), now);
        assert_eq!(c.open(id, now), Action::Open(format!("codex://threads/{id}")));
        assert!(!valid_id("../bad?x"));
    }

    #[test]
    fn a_step_names_what_the_command_or_change_does() {
        let item = |value: Value| step(&value);
        assert_eq!(
            item(json!({"type":"CommandExecution", "parsed_cmd":[{"type":"unknown","cmd":"git status --short"}]})).as_deref(),
            Some("Running git status --short")
        );
        assert_eq!(
            item(json!({"type":"CommandExecution", "parsed_cmd":[{"type":"read","cmd":"cat a","name":"NOTES.md","path":"D:/x/NOTES.md"}]}))
                .as_deref(),
            Some("Reading NOTES.md")
        );
        assert_eq!(
            item(json!({"type":"CommandExecution", "parsed_cmd":[{"type":"search","cmd":"rg x","query":"fn main"}]})).as_deref(),
            Some("Searching for fn main")
        );
        assert_eq!(item(json!({"type":"FileChange", "changes":{"D:\\x\\src\\card.rs":null}})).as_deref(), Some("Editing card.rs"));
        assert_eq!(
            item(json!({"type":"McpToolCall", "tool":"js", "arguments":{"title":"Abrindo a nova home"}})).as_deref(),
            Some("Abrindo a nova home")
        );
        assert_eq!(item(json!({"type":"McpToolCall", "tool":"js", "arguments":{}})).as_deref(), Some("Using js"));
        assert_eq!(
            item(json!({"type":"CommandExecution", "parsed_cmd":[{"type":"unknown","cmd":"
$dest = 'D:/x'
Copy-Item a b"}]}))
            .as_deref(),
            Some("Running $dest = 'D:/x'"),
            "a script shows its first line"
        );
        assert_eq!(item(json!({"type":"ImageView", "path":"file:///D:/x/trofeu.webp"})).as_deref(), Some("Viewing trofeu.webp"));
        assert_eq!(item(json!({"type":"Reasoning"})), None);
    }
}
