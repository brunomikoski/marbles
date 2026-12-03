use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use serde_json::{json, Value};

use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::integrations::agent::{folder, running, short, text, Agents, Data, Mark, Prompt, Session, Step, Tool, Window};
use crate::process;
use crate::status::Action;

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/antigravity.path"), Rule::NonZero));
const BLUE: Rgba = Rgba(0.420, 0.643, 1.0, 1.0);
const APP: &str = "antigravity.exe";
const LIMIT_REASONS: [&str; 3] = ["MAX_INVOCATIONS", "MAX_FORCED_INVOCATIONS", "MAX_TOKEN_BUDGET_EXCEEDED"];
const FIVE_HOURS: u64 = 300;
const SEVEN_DAYS: u64 = 10080;

pub type Antigravity = Agents<Hooks>;

pub struct Hooks;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Origin {
    #[default]
    Unknown,
    App,
    Ide,
    Cli,
}

impl Origin {
    fn tag(self) -> &'static str {
        match self {
            Origin::Unknown => "",
            Origin::App => "App",
            Origin::Ide => "IDE",
            Origin::Cli => "CLI",
        }
    }

    fn from_transcript(path: &str) -> Origin {
        let lower = path.replace('\\', "/").to_lowercase();
        if lower.contains("/antigravity-cli/") {
            return Origin::Cli;
        }
        if lower.contains("/antigravity-ide/") {
            return Origin::Ide;
        }
        if lower.contains("/antigravity/") {
            return Origin::App;
        }
        Origin::Unknown
    }
}

#[derive(Default)]
pub struct Artifacts {
    folder: String,
}

impl Data for Artifacts {
    fn save(&self) -> Value {
        json!({ "artifacts": self.folder })
    }

    fn restore(saved: &Value) -> Self {
        Artifacts { folder: text(saved, "artifacts").to_string() }
    }
}

impl Tool for Hooks {
    type Data = Artifacts;
    const ID: &'static str = "antigravity";
    const TITLE: &'static str = "Antigravity";
    const SUMMARY: &'static str = "Agent progress, steps and questions";
    const APPS: &'static [&'static str] = &[APP];
    const SOURCES: &'static [&'static str] = &["App", "IDE", "CLI"];
    const INK: Rgba = BLUE;
    const SHOW_STEP: bool = true;

    fn logo() -> Arc<Icon> {
        LOGO.clone()
    }

    fn hear(agy: &mut Antigravity, route: &str, query: &str, input: &Value, reply: Reply, now: Instant) {
        if route == "event" {
            hook(agy, input, query_pid(query), now);
        } else if route == "status" {
            learn_limits(agy, input);
        }
        reply.send("ok".into());
    }

    fn open(_: &str, session: &Session<Self>) -> Action {
        let Some(pid) = target_pid(session) else {
            return Action::None;
        };
        if !session.title.is_empty() && [Origin::App.tag(), Origin::Unknown.tag()].contains(&session.source) {
            return Action::Select(pid, session.title.clone());
        }
        Action::Focus(pid)
    }
}

fn target_pid(session: &Session<Hooks>) -> Option<u32> {
    if session.pid != 0 && process::alive(session.pid) {
        return Some(session.pid);
    }
    process::window_pid(APP)
}

fn learn(session: &mut Session<Hooks>, event: &Value, pid: u32) {
    let root = event["workspacePaths"]
        .as_array()
        .and_then(|list| list.first())
        .and_then(Value::as_str)
        .or_else(|| event["cwd"].as_str())
        .unwrap_or("");
    if !root.is_empty() {
        session.folder(root);
    }
    let explicit = text(event, "title").trim();
    let explicit = if explicit.is_empty() { text(event, "conversationTitle").trim() } else { explicit };
    if !explicit.is_empty() {
        session.title = explicit.to_string();
    }
    let transcript = text(event, "transcriptPath");
    if !transcript.is_empty() {
        session.transcript = transcript.to_string();
        let origin = Origin::from_transcript(transcript);
        if origin != Origin::Unknown {
            session.source = origin.tag();
        }
    }
    let artifacts = text(event, "artifactDirectoryPath");
    if !artifacts.is_empty() {
        session.data.folder = artifacts.to_string();
    }
    if pid != 0 {
        session.pid = pid;
    }
}

fn titled(session: &mut Session<Hooks>, id: &str) {
    let root = app_data(&session.transcript).or_else(|| app_data(&session.data.folder));
    let Some(root) = root else {
        return;
    };
    if let Some(title) = read_annotation_title(&root, id) {
        session.title = title;
    }
}

fn learn_limits(agy: &mut Antigravity, event: &Value) {
    let limits = if !event["rate_limits"].is_null() { &event["rate_limits"] } else { &event["rateLimits"] };
    let five = Window::read(FIVE_HOURS, &limits["five_hour"]).or_else(|| Window::read(FIVE_HOURS, &limits["fiveHour"]));
    let seven = Window::read(SEVEN_DAYS, &limits["seven_day"]).or_else(|| Window::read(SEVEN_DAYS, &limits["sevenDay"]));
    agy.limits(five.into_iter().chain(seven));
}

fn steps(args: &Value) -> Option<Vec<Step>> {
    let steps = args["steps"].as_array()?;
    let titled = steps.iter().filter_map(|step| {
        let title = text(step, "title").trim();
        if title.is_empty() {
            return None;
        }
        Some(Step { text: title.to_string(), mark: Mark::named(text(step, "status")) })
    });
    Some(titled.collect())
}

fn hook(agy: &mut Antigravity, event: &Value, pid: u32, now: Instant) {
    learn_limits(agy, event);
    let name = text(event, "hookEventName");
    let Some(id) = event["conversationId"].as_str().filter(|id| !id.is_empty()) else {
        return;
    };
    let fresh = !agy.sessions.contains_key(id);
    let session = agy.session(id);
    learn(session, event, pid);
    if fresh || session.title.is_empty() || matches!(name, "SessionStart" | "PreInvocation" | "Stop") {
        titled(session, id);
    }
    let call = &event["toolCall"];
    let tool = strip_prefix(text(call, "name"));
    let args = &call["args"];
    match name {
        "SessionStart" => {
            session.failed = None;
            session.unasked();
        }
        "PreInvocation" if session.prompted.is_none() => session.turn(now),
        "PreInvocation" => session.nudge(),
        "PreToolUse" => {
            session.busy(now);
            match tool {
                "update_steps" => {
                    if let Some(steps) = steps(args) {
                        session.set_plan(steps);
                    }
                }
                "update_focus" => {
                    let focus = text(args, "focus").trim();
                    if !focus.is_empty() {
                        session.focus = Some(focus.to_string());
                    }
                }
                "ask_question" => session.prompt(Prompt::shown("", tool, &question_prompt(args))),
                "write_file" | "edit_file" if requests_feedback(args) => {
                    let file = folder(text(args, "Path"));
                    let prompt = match file.is_empty() {
                        true => "Waiting for your feedback".to_string(),
                        false => format!("Review {file}"),
                    };
                    session.prompt(Prompt::shown("", tool, &prompt));
                }
                _ => {
                    if let Some(doing) = current(tool, args) {
                        session.doing = Some(doing);
                    }
                }
            }
        }
        "PostToolUse" => {
            if tool == "update_steps" {
                if let Some(steps) = steps(args) {
                    session.set_plan(steps);
                }
            }
            if tool == "ask_question" || ((tool == "write_file" || tool == "edit_file") && requests_feedback(args)) {
                session.answered("", tool);
            }
        }
        "PostInvocation" => session.unasked(),
        "Stop" => {
            let reason = text(event, "terminationReason");
            let has_error = !text(event, "error").trim().is_empty();
            if reason == "USER_CANCELED" {
                session.stop(None);
            } else if reason == "ERROR" || has_error {
                session.stop(Some("failed"));
            } else if LIMIT_REASONS.contains(&reason) {
                session.stop(Some("limit reached"));
            } else {
                session.finish(now, None);
            }
        }
        _ => {}
    }
    note!("antigravity {name} {} {} {} asking={}", short(id), session.name(), session.source, !session.asking.is_empty());
}

fn strip_prefix(tool: &str) -> &str {
    tool.rsplit_once(':').map_or(tool, |(_, name)| name)
}

fn requests_feedback(args: &Value) -> bool {
    args["ArtifactMetadata"]["RequestFeedback"].as_bool().unwrap_or(false)
}

fn question_prompt(args: &Value) -> String {
    let prompt = args["questions"]
        .as_array()
        .and_then(|list| list.first())
        .and_then(|first| first["question"].as_str())
        .map(str::trim)
        .unwrap_or("");
    if prompt.is_empty() {
        return "Antigravity has a question for you".to_string();
    }
    prompt.to_string()
}

fn current(tool: &str, args: &Value) -> Option<String> {
    let field = |key: &str| args[key].as_str().unwrap_or("").trim().to_string();
    let pick = |keys: &[&str]| keys.iter().map(|k| field(k)).find(|v| !v.is_empty()).unwrap_or_default();
    let verb = |prefix: &str, value: String| (!value.is_empty()).then(|| format!("{prefix}{value}"));
    match tool {
        "run_command" => match field("toolSummary") {
            summary if !summary.is_empty() => Some(summary),
            _ => running(&field("CommandLine")),
        },
        "edit_file" | "replace_file_content" | "multi_replace_file_content" => verb("Editing ", folder(&pick(&["Path", "TargetFile"]))),
        "write_file" | "write_to_file" => verb("Writing ", folder(&pick(&["Path", "TargetFile"]))),
        "read_file" | "view_file" => verb("Reading ", folder(&pick(&["Path", "AbsolutePath"]))),
        "grep_search" => verb("Searching for ", pick(&["Query", "query"])),
        "find_by_name" => verb("Finding ", pick(&["Pattern", "pattern"])),
        "list_dir" => verb("Listing ", folder(&pick(&["DirectoryPath", "Path"]))),
        "search_web" => verb("Searching for ", field("query")),
        "invoke_subagent" => verb("Agent: ", field("Role")),
        "run_workflow" => verb("Workflow: ", field("Description")),
        "search_marketplace" => Some("Searching marketplace".to_string()),
        "swarm" => Some("Coordinating swarm".to_string()),
        "schedule" => Some("Scheduling task".to_string()),
        _ => None,
    }
}

fn app_data(path: &str) -> Option<PathBuf> {
    if path.is_empty() {
        return None;
    }
    let normalized = path.replace('\\', "/");
    let (root, _) = normalized.rsplit_once("/brain/")?;
    if root.is_empty() {
        return None;
    }
    Some(PathBuf::from(root))
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn read_annotation_title(root: &std::path::Path, id: &str) -> Option<String> {
    if !safe_id(id) {
        return None;
    }
    let path = root.join("annotations").join(format!("{id}.pbtxt"));
    let content = std::fs::read_to_string(path).ok()?;
    parse_pbtxt_field(&content, "title")
}

fn parse_pbtxt_field(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(key) else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        let Some(after_open) = rest.trim_start().strip_prefix('"') else {
            continue;
        };
        let raw = unescape_pbtxt(after_open)?;
        let clean = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

fn unescape_pbtxt(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return String::from_utf8(out).ok();
        }
        if b != b'\\' {
            out.push(b);
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            return None;
        }
        match bytes[i] {
            b'"' => {
                out.push(b'"');
                i += 1;
            }
            b'\'' => {
                out.push(b'\'');
                i += 1;
            }
            b'\\' => {
                out.push(b'\\');
                i += 1;
            }
            b'n' => {
                out.push(b'\n');
                i += 1;
            }
            b'r' => {
                out.push(b'\r');
                i += 1;
            }
            b't' => {
                out.push(b'\t');
                i += 1;
            }
            b'0'..=b'7' => {
                let mut val: u16 = 0;
                let end = (i + 3).min(bytes.len());
                while i < end && (b'0'..=b'7').contains(&bytes[i]) {
                    val = val * 8 + (bytes[i] - b'0') as u16;
                    i += 1;
                }
                out.push(val as u8);
            }
            b'x' | b'X' => {
                i += 1;
                let mut val: u8 = 0;
                let end = (i + 2).min(bytes.len());
                while i < end {
                    let Some(d) = (bytes[i] as char).to_digit(16) else {
                        break;
                    };
                    val = val * 16 + d as u8;
                    i += 1;
                }
                out.push(val);
            }
            b'u' | b'U' => {
                let digits = if bytes[i] == b'u' { 4 } else { 8 };
                i += 1;
                let end = (i + digits).min(bytes.len());
                let hex = std::str::from_utf8(&bytes[i..end]).ok()?;
                let code = u32::from_str_radix(hex, 16).ok()?;
                let ch = char::from_u32(code)?;
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                i = end;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    None
}

fn query_pid(query: &str) -> u32 {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "pid")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::inbox;
    use crate::integrations::agent::{KEPT, LIT};
    use crate::status::{Integration, Item, Part, Tone};

    fn send(agy: &mut Antigravity, body: Value, now: Instant) -> String {
        let (reply, answer) = inbox::reply();
        agy.receive("event", body.to_string().as_bytes(), reply, now);
        answer.recv().unwrap()
    }

    fn hook(name: &str, extra: Value) -> Value {
        let mut body = json!({
            "conversationId": "test-conv-1",
            "workspacePaths": ["d:\\Projects\\Personal\\Smart Dock"],
            "transcriptPath": "C:/Users/test/.gemini/antigravity/brain/test-conv-1/transcript.jsonl",
            "cwd": "d:\\Projects\\Personal\\Smart Dock",
            "hookEventName": name
        });
        if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
            body.extend(extra.clone());
        }
        body
    }

    fn only(agy: &Antigravity, now: Instant) -> Item {
        let mut items = agy.items(now);
        assert_eq!(items.len(), 1, "expected one item");
        items.remove(0)
    }

    fn texts(item: &Item) -> Vec<String> {
        item.status
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Title(text) | Part::Detail(text) => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn origin_is_inferred_from_transcript_path() {
        assert_eq!(Origin::from_transcript("C:\\Users\\x\\.gemini\\antigravity\\brain\\t.jsonl"), Origin::App);
        assert_eq!(Origin::from_transcript("/home/x/.gemini/antigravity-ide/t.jsonl"), Origin::Ide);
        assert_eq!(Origin::from_transcript("/home/x/.gemini/antigravity-cli/t.jsonl"), Origin::Cli);
        assert_eq!(Origin::from_transcript("/tmp/other.jsonl"), Origin::Unknown);
    }

    #[test]
    fn pre_invocation_works_then_stop_finishes_and_dims() {
        let mut agy = Antigravity::default();
        let t0 = Instant::now();
        assert_eq!(send(&mut agy, hook("PreInvocation", json!({})), t0), "ok");
        let item = only(&agy, t0);
        assert!(item.busy);
        assert_eq!(item.source, "App");
        assert_eq!(texts(&item), ["Smart Dock", "working"]);

        let t1 = t0 + Duration::from_secs(75);
        send(&mut agy, hook("PreInvocation", json!({})), t1);
        assert_eq!(texts(&only(&agy, t1)), ["Smart Dock", "working 1m"]);

        let t2 = t0 + Duration::from_secs(125);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), t2);
        let done = only(&agy, t2);
        assert!(!done.busy);
        assert_eq!(done.status.tone, Tone::Success);
        assert_eq!(texts(&done), ["Smart Dock", "done in 2m 5s"]);

        let calm = only(&agy, t2 + LIT);
        assert_eq!(calm.status.tone, Tone::Calm);
        assert!(agy.items(t2 + KEPT).is_empty());
    }

    #[test]
    fn a_finished_run_leaves_once_the_card_has_shown_it() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        agy.seen("test-conv-1", now);
        assert!(only(&agy, now).busy, "seeing a working run leaves it working");
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), now);
        agy.seen("test-conv-1", now);
        assert!(agy.items(now).is_empty());
    }

    #[test]
    fn steps_beat_focus_which_beats_running_tool() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "edit_file", "args": { "Path": "d:/Projects/Smart Dock/spike/src/morph.rs" } } }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Editing morph.rs"));

        send(
            &mut agy,
            hook("PreToolUse", json!({ "toolCall": { "name": "update_focus", "args": { "focus": "Refining glass bevels" } } })),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Refining glass bevels"));

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "update_steps",
                        "args": {
                            "steps": [
                                { "title": "Research hooks", "status": "done" },
                                { "title": "Build Antigravity island", "status": "in_progress" },
                                { "title": "Verify live", "status": "pending" }
                            ]
                        }
                    }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("2/3 \u{b7} Build Antigravity island"));
        assert_eq!(texts(&only(&agy, now)), ["Smart Dock", "2/3 \u{b7} Build Antigravity island"]);

        send(
            &mut agy,
            hook("PreToolUse", json!({ "toolCall": { "name": "update_focus", "args": { "focus": "Wiring title parser" } } })),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("2/3 \u{b7} Wiring title parser"));
        assert_eq!(texts(&only(&agy, now)), ["Smart Dock", "2/3 \u{b7} Wiring title parser"]);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "update_steps",
                        "args": {
                            "steps": [
                                { "title": "Research hooks", "status": "done" },
                                { "title": "Build Antigravity island", "status": "done" },
                                { "title": "Verify live", "status": "in_progress" }
                            ]
                        }
                    }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("3/3 \u{b7} Verify live"));
    }

    #[test]
    fn conversation_title_is_read_from_annotations_and_survives_restart() {
        let root = std::env::temp_dir().join(format!("smart-dock-agy-{}", std::process::id()));
        let annotations = root.join("annotations");
        let _ = std::fs::create_dir_all(&annotations);
        let id = "conv-title-1";
        let pbtxt = annotations.join(format!("{id}.pbtxt"));
        std::fs::write(&pbtxt, "last_user_view_time {\n  seconds: 1\n}\ntitle: \"Fix \\303\\247\\303\\243o \\\"glass\\\"\"\n").unwrap();
        let transcript = root.join("brain").join(id).join(".system_generated").join("logs").join("transcript.jsonl");

        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(
            &mut agy,
            hook(
                "PreInvocation",
                json!({
                    "conversationId": id,
                    "transcriptPath": transcript.to_string_lossy()
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.name, "Fix \u{e7}\u{e3}o \"glass\"");
        assert_eq!(texts(&item), ["Fix \u{e7}\u{e3}o \"glass\"", "working"]);

        send(&mut agy, hook("Stop", json!({ "conversationId": id, "terminationReason": "NO_TOOL_CALL" })), now + Duration::from_secs(5));
        let saved = agy.save(now + Duration::from_secs(5));
        let mut again = Antigravity::default();
        again.restore(&saved, now + Duration::from_secs(6));
        assert_eq!(only(&again, now + Duration::from_secs(6)).name, "Fix \u{e7}\u{e3}o \"glass\"");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn pill_detail_shows_running_tool_and_updates_when_title_arrives_later() {
        let root = std::env::temp_dir().join(format!("smart-dock-agy-late-{}", std::process::id()));
        let annotations = root.join("annotations");
        let _ = std::fs::create_dir_all(&annotations);
        let id = "conv-late-1";
        let transcript = root.join("brain").join(id).join("transcript.jsonl");

        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": id, "transcriptPath": transcript.to_string_lossy() })), now);
        assert_eq!(texts(&only(&agy, now)), ["Smart Dock", "working"]);

        std::fs::write(annotations.join(format!("{id}.pbtxt")), "title: \"Antigravity Status\"\n").unwrap();
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "conversationId": id,
                    "transcriptPath": transcript.to_string_lossy(),
                    "toolCall": { "name": "edit_file", "args": { "Path": "d:/Projects/Smart Dock/spike/src/card.rs" } }
                }),
            ),
            now,
        );
        assert_eq!(texts(&only(&agy, now)), ["Antigravity Status", "Editing card.rs"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ask_question_turns_attention_until_post_tool_use() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "default_api:ask_question",
                        "args": { "questions": [{ "question": "Which glass preset should we use?" }] }
                    }
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(texts(&item), ["Smart Dock", "needs you"]);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Which glass preset should we use?"));

        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "ask_question", "args": {} } })), now);
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Calm);
        assert!(item.ask.is_none());
    }

    #[test]
    fn error_and_limit_stops_alert_while_cancel_clears_quietly() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "ERROR", "error": "boom" })), now);
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Alert);
        assert_eq!(texts(&item), ["Smart Dock", "failed"]);

        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "MAX_TOKEN_BUDGET_EXCEEDED" })), now);
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Alert);
        assert_eq!(texts(&item), ["Smart Dock", "limit reached"]);

        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "USER_CANCELED" })), now);
        assert!(agy.items(now).is_empty());
    }

    #[test]
    fn finished_session_survives_save_and_restore() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), now + Duration::from_secs(12));
        let saved = agy.save(now + Duration::from_secs(12));

        let mut again = Antigravity::default();
        again.restore(&saved, now + Duration::from_secs(15));
        let item = only(&again, now + Duration::from_secs(15));
        assert_eq!(texts(&item), ["Smart Dock", "done in 12s"]);
    }

    #[test]
    fn opening_a_titled_app_session_selects_that_conversation() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let pid = std::process::id();
        let (reply, answer) = inbox::reply();
        let body = hook("PreInvocation", json!({ "title": "Fix Glass Rim" }));
        agy.receive(&format!("event?pid={pid}"), body.to_string().as_bytes(), reply, now);
        assert_eq!(answer.recv().unwrap(), "ok");
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), now + Duration::from_secs(3));
        assert_eq!(agy.open("test-conv-1", now + Duration::from_secs(4)), Action::Select(pid, "Fix Glass Rim".into()));
    }
}
