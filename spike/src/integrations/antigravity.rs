use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::process;
use crate::status::{Action, Ask, Glyph, Integration, Item, Part, Status, Tone};

const BLUE: Rgba = Rgba(0.420, 0.643, 1.0, 1.0);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const LIT: Duration = Duration::from_secs(8);
const KEPT: Duration = Duration::from_secs(30 * 60);
const MINUTE: u64 = 60;
const ASK_LIMIT: usize = 160;
const APPS: [&str; 1] = ["antigravity.exe"];
const LIMIT_REASONS: [&str; 3] = ["MAX_INVOCATIONS", "MAX_FORCED_INVOCATIONS", "MAX_TOKEN_BUDGET_EXCEEDED"];

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Waiting,
    Active,
    Done,
}

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Mark::Waiting => "pending",
            Mark::Active => "in_progress",
            Mark::Done => "done",
        }
    }
}

struct Step {
    text: String,
    mark: Mark,
}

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

    fn named(tag: &str) -> Origin {
        match tag {
            "App" => Origin::App,
            "IDE" => Origin::Ide,
            "CLI" => Origin::Cli,
            _ => Origin::Unknown,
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

#[derive(Clone, Copy)]
struct Finished {
    at: Instant,
    took: Option<Duration>,
}

#[derive(Default)]
struct Session {
    project: String,
    origin: Origin,
    pid: u32,
    plan: Vec<Step>,
    focus: Option<String>,
    doing: Option<String>,
    prompted: Option<Instant>,
    asking: Option<String>,
    finished: Option<Finished>,
    failed: Option<String>,
}

impl Session {
    fn learn(&mut self, event: &Value, pid: u32) {
        if self.project.is_empty() {
            let root = event["workspacePaths"]
                .as_array()
                .and_then(|list| list.first())
                .and_then(Value::as_str)
                .or_else(|| event["cwd"].as_str())
                .unwrap_or("");
            if !root.is_empty() {
                self.project = project(root);
            }
        }
        let transcript = text(event, "transcriptPath");
        if !transcript.is_empty() {
            let origin = Origin::from_transcript(transcript);
            if origin != Origin::Unknown {
                self.origin = origin;
            }
        }
        if pid != 0 {
            self.pid = pid;
        }
    }

    fn name(&self) -> String {
        if self.project.is_empty() {
            return "Antigravity".to_string();
        }
        self.project.clone()
    }

    fn follow_steps(&mut self, args: &Value) {
        let Some(steps) = args["steps"].as_array() else {
            return;
        };
        self.plan = steps
            .iter()
            .filter_map(|step| {
                let title = text(step, "title").trim();
                if title.is_empty() {
                    return None;
                }
                Some(Step { text: title.to_string(), mark: mark(text(step, "status")) })
            })
            .collect();
    }

    fn activity(&self) -> Option<String> {
        if self.asking.is_some() || self.prompted.is_none() {
            return None;
        }
        if let Some(i) = self.plan.iter().position(|step| step.mark == Mark::Active) {
            return Some(format!("{}/{} \u{b7} {}", i + 1, self.plan.len(), self.plan[i].text));
        }
        if let Some(focus) = &self.focus {
            return Some(focus.clone());
        }
        self.doing.clone()
    }

    fn status(&self, now: Instant) -> Option<Status> {
        let title = Part::Title(self.name());
        if self.asking.is_some() {
            return Some(Status::new(
                Tone::Attention,
                vec![Part::Glyph(Glyph::Star, BLUE), title, Part::Detail("needs you".into()), Part::Beacon],
            ));
        }
        if let Some(reason) = &self.failed {
            return Some(Status::new(
                Tone::Alert,
                vec![Part::Glyph(Glyph::Star, BLUE), title, Part::Detail(reason.clone())],
            ));
        }
        if let Some(at) = self.prompted {
            return Some(Status::new(
                Tone::Calm,
                vec![Part::Glyph(Glyph::Star, BLUE), title, Part::Detail(working(now - at))],
            ));
        }
        let finished = self.finished.filter(|f| now < f.at + KEPT)?;
        let tone = if now < finished.at + LIT { Tone::Success } else { Tone::Calm };
        let detail = match finished.took {
            Some(took) => format!("done in {}", span(took)),
            None => "done".to_string(),
        };
        Some(Status::new(tone, vec![Part::Glyph(Glyph::Check, GREEN), title, Part::Detail(detail)]))
    }

    fn ask(&self) -> Option<Ask> {
        let prompt = self.asking.as_deref().filter(|text| !text.is_empty())?;
        Some(Ask { text: cut(prompt, ASK_LIMIT), code: None, options: Vec::new(), held: false, hint: None })
    }

    fn action(&self) -> Action {
        if self.pid != 0 && process::alive(self.pid) {
            return Action::Focus(self.pid);
        }
        let names = vec![APPS[0].to_string()];
        if let Some((pid, _)) = process::named(&names).into_iter().next() {
            return Action::Focus(pid);
        }
        Action::None
    }

    fn save(&self, stamp: &impl Fn(Instant) -> u64) -> Value {
        let plan: Vec<Value> = self.plan.iter().map(|s| json!({ "title": s.text, "status": s.mark.name() })).collect();
        let finished = self.finished.map(|f| json!({ "at": stamp(f.at), "took": f.took.map(|t| t.as_secs()) }));
        json!({
            "project": self.project,
            "origin": self.origin.tag(),
            "pid": self.pid,
            "plan": plan,
            "finished": finished,
            "failed": self.failed,
        })
    }

    fn restore(saved: &Value, back: &impl Fn(&Value) -> Option<Instant>) -> Session {
        let finished = &saved["finished"];
        let mut session = Session {
            project: text(saved, "project").to_string(),
            origin: Origin::named(text(saved, "origin")),
            pid: saved["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0),
            plan: Vec::new(),
            focus: None,
            doing: None,
            prompted: None,
            asking: None,
            finished: back(&finished["at"]).map(|at| Finished { at, took: finished["took"].as_u64().map(Duration::from_secs) }),
            failed: saved["failed"].as_str().map(str::to_string),
        };
        session.follow_steps(&json!({ "steps": saved["plan"] }));
        session
    }
}

#[derive(Default)]
pub struct Antigravity {
    sessions: BTreeMap<String, Session>,
}

impl Antigravity {
    fn hook(&mut self, event: &Value, pid: u32, now: Instant) {
        let name = text(event, "hookEventName");
        let Some(id) = event["conversationId"].as_str().filter(|id| !id.is_empty()) else {
            return;
        };
        let session = self.sessions.entry(id.to_string()).or_default();
        session.learn(event, pid);
        match name {
            "SessionStart" => {
                session.failed = None;
                session.asking = None;
            }
            "PreInvocation" => {
                if session.prompted.is_none() {
                    session.prompted = Some(now);
                    session.plan.clear();
                    session.focus = None;
                    session.doing = None;
                }
                session.finished = None;
                session.failed = None;
                session.asking = None;
            }
            "PreToolUse" => {
                if session.prompted.is_none() {
                    session.prompted = Some(now);
                    session.finished = None;
                    session.failed = None;
                }
                let call = &event["toolCall"];
                let tool = strip_prefix(text(call, "name"));
                let args = &call["args"];
                match tool {
                    "update_steps" => session.follow_steps(args),
                    "update_focus" => {
                        let focus = text(args, "focus").trim();
                        if !focus.is_empty() {
                            session.focus = Some(focus.to_string());
                        }
                    }
                    "ask_question" => {
                        session.asking = Some(question_prompt(args));
                    }
                    "write_file" | "edit_file" if requests_feedback(args) => {
                        let file = project(text(args, "Path"));
                        let prompt = if file.is_empty() {
                            "Waiting for your feedback".to_string()
                        } else {
                            format!("Review {file}")
                        };
                        session.asking = Some(prompt);
                    }
                    _ => {
                        if let Some(doing) = current(tool, args) {
                            session.doing = Some(doing);
                        }
                    }
                }
            }
            "PostToolUse" => {
                let call = &event["toolCall"];
                let tool = strip_prefix(text(call, "name"));
                let args = &call["args"];
                if tool == "update_steps" {
                    session.follow_steps(args);
                }
                if tool == "ask_question" || ((tool == "write_file" || tool == "edit_file") && requests_feedback(args)) {
                    session.asking = None;
                }
            }
            "PostInvocation" => {
                session.asking = None;
            }
            "Stop" => {
                session.asking = None;
                session.doing = None;
                session.focus = None;
                let reason = text(event, "terminationReason");
                let has_error = !text(event, "error").trim().is_empty();
                if reason == "USER_CANCELED" {
                    session.prompted = None;
                } else if reason == "ERROR" || has_error {
                    session.prompted = None;
                    session.failed = Some("failed".into());
                } else if LIMIT_REASONS.contains(&reason) {
                    session.prompted = None;
                    session.failed = Some("limit reached".into());
                } else {
                    let took = session.prompted.take().map(|at| now - at);
                    session.finished = Some(Finished { at: now, took });
                }
            }
            _ => {}
        }
        note!(
            "antigravity {name} {} {} {:?} asking={}",
            short(id),
            session.name(),
            session.origin,
            session.asking.is_some()
        );
    }
}

impl Integration for Antigravity {
    fn id(&self) -> &'static str {
        "antigravity"
    }

    fn title(&self) -> &'static str {
        "Antigravity"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        let (route, query) = path.split_once('?').unwrap_or((path, ""));
        let pid = query_pid(query);
        let Ok(input) = serde_json::from_slice::<Value>(body) else {
            note!("antigravity: unreadable {route} body ({} bytes)", body.len());
            reply.send("ok".into());
            return;
        };
        if route == "event" {
            self.hook(&input, pid, now);
        }
        reply.send("ok".into());
    }

    fn items(&self, now: Instant) -> Vec<Item> {
        let mut items = Vec::new();
        for (id, session) in &self.sessions {
            let Some(status) = session.status(now) else {
                continue;
            };
            items.push(Item {
                key: id.clone(),
                status,
                busy: session.prompted.is_some(),
                source: session.origin.tag(),
                name: session.name(),
                activity: session.activity(),
                ask: session.ask(),
            });
        }
        items
    }

    fn idle(&self, _: Instant) -> Status {
        Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Star, BLUE)])
    }

    fn header(&self, now: Instant) -> Vec<Part> {
        let live = self.sessions.values().filter(|s| s.status(now).is_some()).count();
        match live {
            0 => Vec::new(),
            1 => vec![Part::Detail("1 session".into())],
            n => vec![Part::Detail(format!("{n} sessions"))],
        }
    }

    fn apps(&self) -> Vec<&str> {
        APPS.to_vec()
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        let Some(session) = self.sessions.get_mut(key) else {
            return Action::None;
        };
        session.finished = None;
        session.failed = None;
        session.action()
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let mut waits = Vec::new();
        for session in self.sessions.values() {
            if let Some(f) = session.finished {
                waits.extend((f.at + LIT).checked_duration_since(now));
                waits.extend((f.at + KEPT).checked_duration_since(now));
            }
            if let Some(at) = session.prompted {
                let elapsed = now - at;
                let next = Duration::from_secs((elapsed.as_secs() / MINUTE + 1) * MINUTE);
                waits.push(next - elapsed);
            }
        }
        waits.into_iter().min()
    }

    fn save(&self, now: Instant) -> Value {
        let epoch = clock::epoch();
        let stamp = |at: Instant| epoch.saturating_sub(now.saturating_duration_since(at).as_secs());
        let sessions: Map<String, Value> = self.sessions.iter().map(|(id, s)| (id.clone(), s.save(&stamp))).collect();
        json!({ "sessions": sessions })
    }

    fn restore(&mut self, state: &Value, now: Instant) {
        let epoch = clock::epoch();
        let back = |at: &Value| at.as_u64().and_then(|at| now.checked_sub(Duration::from_secs(epoch.saturating_sub(at))));
        for (id, saved) in state["sessions"].as_object().into_iter().flatten() {
            let session = Session::restore(saved, &back);
            if session.status(now).is_none() {
                continue;
            }
            self.sessions.insert(id.clone(), session);
        }
        note!("antigravity restored {} sessions", self.sessions.len());
    }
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
    let doing = match tool {
        "run_command" => match field("toolSummary") {
            summary if !summary.is_empty() => summary,
            _ => format!("Running {}", field("CommandLine")),
        },
        "edit_file" => format!("Editing {}", project(&field("Path"))),
        "write_file" => format!("Writing {}", project(&field("Path"))),
        "read_file" => format!("Reading {}", project(&field("Path"))),
        "search_web" => format!("Searching for {}", field("query")),
        "invoke_subagent" => format!("Agent: {}", field("Role")),
        "run_workflow" => format!("Workflow: {}", field("Description")),
        "search_marketplace" => "Searching marketplace".to_string(),
        "swarm" => "Coordinating swarm".to_string(),
        "schedule" => "Scheduling task".to_string(),
        _ => return None,
    };
    Some(doing)
}

fn mark(status: &str) -> Mark {
    match status {
        "in_progress" => Mark::Active,
        "done" | "completed" | "skipped" => Mark::Done,
        _ => Mark::Waiting,
    }
}

fn project(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    normalized.trim_end_matches('/').rsplit('/').next().unwrap_or(&normalized).to_string()
}

fn query_pid(query: &str) -> u32 {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == "pid")
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0)
}

fn cut(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    let mut short: String = flat.chars().take(limit - 1).collect();
    short.push('\u{2026}');
    short
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn working(elapsed: Duration) -> String {
    if elapsed.as_secs() < MINUTE {
        return "working".to_string();
    }
    format!("working {}", minutes(elapsed))
}

fn minutes(took: Duration) -> String {
    let secs = took.as_secs();
    if secs < 3600 {
        return format!("{}m", secs / 60);
    }
    format!("{}h {}m", secs / 3600, secs % 3600 / 60)
}

fn span(took: Duration) -> String {
    let secs = took.as_secs();
    if secs < 60 {
        return format!("{secs}s");
    }
    if secs < 3600 {
        return format!("{}m {}s", secs / 60, secs % 60);
    }
    format!("{}h {}m", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox;

    fn send(agy: &mut Antigravity, body: Value, now: Instant) -> String {
        let (reply, answer) = inbox::reply();
        agy.receive("event", body.to_string().as_bytes(), reply, now);
        answer.recv().unwrap()
    }

    fn hook(name: &str, extra: Value) -> Value {
        let mut body = json!({
            "conversationId": "a063979a-d3f3-488e-994e-96cb93236b8a",
            "workspacePaths": ["d:\\Projects\\Personal\\Smart Dock"],
            "transcriptPath": "C:/Users/badaw/.gemini/antigravity/brain/a063/transcript.jsonl",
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
}
