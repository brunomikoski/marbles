use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::process;
use crate::settings::{self, Field, Kind as FieldKind};
use crate::status::{Action, Ask, Glyph, Integration, Item, Meter, Part, Section, Status, Tone};

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/antigravity.path"), Rule::NonZero));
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
    title: String,
    transcript: String,
    artifacts: String,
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
        let explicit = text(event, "title").trim();
        let explicit = if explicit.is_empty() { text(event, "conversationTitle").trim() } else { explicit };
        if !explicit.is_empty() {
            self.title = explicit.to_string();
        }
        let transcript = text(event, "transcriptPath");
        if !transcript.is_empty() {
            self.transcript = transcript.to_string();
            let origin = Origin::from_transcript(transcript);
            if origin != Origin::Unknown {
                self.origin = origin;
            }
        }
        let artifacts = text(event, "artifactDirectoryPath");
        if !artifacts.is_empty() {
            self.artifacts = artifacts.to_string();
        }
        if pid != 0 {
            self.pid = pid;
        }
    }

    fn read_title(&mut self, id: &str) {
        let root = app_data(&self.transcript).or_else(|| app_data(&self.artifacts));
        let Some(root) = root else {
            return;
        };
        if let Some(title) = read_annotation_title(&root, id) {
            self.title = title;
        }
    }

    fn name(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if !self.project.is_empty() {
            return self.project.clone();
        }
        "Antigravity".to_string()
    }

    fn active_step(&self) -> Option<(usize, &str)> {
        let index = self.plan.iter().position(|step| step.mark == Mark::Active)?;
        Some((index, self.plan[index].text.as_str()))
    }

    fn follow_steps(&mut self, args: &Value) {
        let Some(steps) = args["steps"].as_array() else {
            return;
        };
        let before = self.active_step().map(|(i, text)| (i, text.to_string()));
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
        let after = self.active_step().map(|(i, text)| (i, text.to_string()));
        if after != before {
            self.focus = None;
        }
    }

    fn activity(&self) -> Option<String> {
        if self.asking.is_some() || self.prompted.is_none() {
            return None;
        }
        if let Some((i, step)) = self.active_step() {
            let label = self.focus.as_deref().unwrap_or(step);
            return Some(format!("{}/{} \u{b7} {label}", i + 1, self.plan.len()));
        }
        if let Some(focus) = &self.focus {
            return Some(focus.clone());
        }
        self.doing.clone()
    }

    fn status(&self, now: Instant, show_step: bool) -> Option<Status> {
        let title = Part::Title(self.name());
        if self.asking.is_some() {
            return Some(Status::new(
                Tone::Attention,
                vec![logo(), title, Part::Detail("needs you".into()), Part::Beacon],
            ));
        }
        if let Some(reason) = &self.failed {
            return Some(Status::new(
                Tone::Alert,
                vec![logo(), title, Part::Detail(reason.clone())],
            ));
        }
        if let Some(at) = self.prompted {
            let detail = if show_step { self.activity() } else { None }.unwrap_or_else(|| working(now - at));
            return Some(Status::new(
                Tone::Calm,
                vec![logo(), title, Part::Detail(detail)],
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

    fn target_pid(&self) -> Option<u32> {
        if self.pid != 0 && process::alive(self.pid) {
            return Some(self.pid);
        }
        process::window_pid(APPS[0])
    }

    fn action(&self) -> Action {
        let Some(pid) = self.target_pid() else {
            return Action::None;
        };
        if !self.title.is_empty() && matches!(self.origin, Origin::App | Origin::Unknown) {
            return Action::Select(pid, self.title.clone());
        }
        Action::Focus(pid)
    }

    fn save(&self, stamp: &impl Fn(Instant) -> u64) -> Value {
        let plan: Vec<Value> = self.plan.iter().map(|s| json!({ "title": s.text, "status": s.mark.name() })).collect();
        let finished = self.finished.map(|f| json!({ "at": stamp(f.at), "took": f.took.map(|t| t.as_secs()) }));
        json!({
            "project": self.project,
            "title": self.title,
            "transcript": self.transcript,
            "artifacts": self.artifacts,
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
            title: text(saved, "title").to_string(),
            transcript: text(saved, "transcript").to_string(),
            artifacts: text(saved, "artifacts").to_string(),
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

#[derive(Clone, Copy, Debug)]
struct Window {
    used: f32,
    resets: u64,
}

pub struct Antigravity {
    sessions: BTreeMap<String, Session>,
    five_hour: Option<Window>,
    seven_day: Option<Window>,
    idle_limits: bool,
    show_step: bool,
}

impl Default for Antigravity {
    fn default() -> Self {
        Self { sessions: BTreeMap::new(), five_hour: None, seven_day: None, idle_limits: true, show_step: true }
    }
}

impl Antigravity {
    fn learn_limits(&mut self, event: &Value) {
        let limits = if !event["rate_limits"].is_null() { &event["rate_limits"] } else { &event["rateLimits"] };
        if let Some(w) = window(&limits["five_hour"]).or_else(|| window(&limits["fiveHour"])) {
            self.five_hour = Some(w);
        }
        if let Some(w) = window(&limits["seven_day"]).or_else(|| window(&limits["sevenDay"])) {
            self.seven_day = Some(w);
        }
    }

    fn hook(&mut self, event: &Value, pid: u32, now: Instant) {
        self.learn_limits(event);
        let name = text(event, "hookEventName");
        let Some(id) = event["conversationId"].as_str().filter(|id| !id.is_empty()) else {
            return;
        };
        let fresh = !self.sessions.contains_key(id);
        let session = self.sessions.entry(id.to_string()).or_default();
        session.learn(event, pid);
        if fresh || session.title.is_empty() || matches!(name, "SessionStart" | "PreInvocation" | "Stop") {
            session.read_title(id);
        }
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

    fn summary(&self) -> &str {
        "Agent progress, steps and questions"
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
        } else if route == "status" {
            self.learn_limits(&input);
        }
        reply.send("ok".into());
    }

    fn items(&self, now: Instant) -> Vec<Item> {
        let mut items = Vec::new();
        for (id, session) in &self.sessions {
            let Some(status) = session.status(now, self.show_step) else {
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
        if !self.idle_limits {
            return Status::new(Tone::Calm, vec![logo()]);
        }
        let epoch = clock::epoch();
        match self.five_hour.filter(|w| w.resets > epoch) {
            Some(w) => Status::new(
                Tone::Calm,
                vec![
                    logo(),
                    Part::Detail("5h".into()),
                    Part::Title(format!("{:.0}%", w.used)),
                    Part::Usage(w.used / 100.0),
                ],
            ),
            None => Status::new(Tone::Calm, vec![logo()]),
        }
    }

    fn header(&self, now: Instant) -> Vec<Part> {
        let live = self.sessions.values().filter(|s| s.status(now, self.show_step).is_some()).count();
        match live {
            0 => Vec::new(),
            1 => vec![Part::Detail("1 session".into())],
            n => vec![Part::Detail(format!("{n} sessions"))],
        }
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let mut sections = vec![Section::Rows(self.items(now))];
        let epoch = clock::epoch();
        let meters: Vec<Meter> = [("5-hour", self.five_hour), ("Weekly", self.seven_day)]
            .into_iter()
            .filter_map(|(label, w)| w.filter(|w| w.resets > epoch).map(|w| (label, w)))
            .map(|(label, w)| Meter {
                label: label.into(),
                used: w.used / 100.0,
                value: format!("{:.0}%", w.used),
                note: format!("resets {}", clock::local_time(w.resets)),
            })
            .collect();
        if !meters.is_empty() {
            sections.push(Section::Meters(meters));
        }
        sections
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

    fn seen(&mut self, key: &str, _: Instant) {
        let Some(session) = self.sessions.get_mut(key) else {
            return;
        };
        session.finished = None;
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let mut waits = Vec::new();
        for session in self.sessions.values() {
            if let Some(f) = session.finished {
                waits.extend((f.at + LIT).checked_duration_since(now));
                waits.extend((f.at + KEPT).checked_duration_since(now));
            }
            if let Some(at) = session.prompted {
                if session.activity().is_none() {
                    let elapsed = now - at;
                    let next = Duration::from_secs((elapsed.as_secs() / MINUTE + 1) * MINUTE);
                    waits.push(next - elapsed);
                }
            }
        }
        waits.into_iter().min()
    }

    fn save(&self, now: Instant) -> Value {
        let epoch = clock::epoch();
        let stamp = |at: Instant| epoch.saturating_sub(now.saturating_duration_since(at).as_secs());
        let sessions: Map<String, Value> = self.sessions.iter().map(|(id, s)| (id.clone(), s.save(&stamp))).collect();
        let pack = |w: Option<Window>| {
            w.filter(|w| w.resets > epoch).map(|w| json!({ "used_percentage": w.used, "resets_at": w.resets }))
        };
        json!({ "sessions": sessions, "five_hour": pack(self.five_hour), "seven_day": pack(self.seven_day) })
    }

    fn restore(&mut self, state: &Value, now: Instant) {
        let epoch = clock::epoch();
        let back = |at: &Value| at.as_u64().and_then(|at| now.checked_sub(Duration::from_secs(epoch.saturating_sub(at))));
        self.five_hour = window(&state["five_hour"]).filter(|w| w.resets > epoch);
        self.seven_day = window(&state["seven_day"]).filter(|w| w.resets > epoch);
        for (id, saved) in state["sessions"].as_object().into_iter().flatten() {
            let session = Session::restore(saved, &back);
            if session.status(now, self.show_step).is_none() {
                continue;
            }
            self.sessions.insert(id.clone(), session);
        }
        note!("antigravity restored {} sessions", self.sessions.len());
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field::new("idle_limits", "Show limits when idle", FieldKind::Toggle)
                .with_description("Keep usage limits visible on the bubble when no session is running"),
            Field::new("show_step", "Show current step on bubble", FieldKind::Toggle)
                .with_description("Show the active plan step or tool instead of elapsed time"),
        ]
    }

    fn settings(&self) -> Value {
        json!({ "idle_limits": self.idle_limits, "show_step": self.show_step })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "idle_limits" => self.idle_limits = settings::toggle(value)?,
            "show_step" => self.show_step = settings::toggle(value)?,
            _ => return Err(format!("Antigravity has no setting \"{key}\"")),
        }
        Ok(())
    }
}

fn window(value: &Value) -> Option<Window> {
    let used = value["used_percentage"].as_f64().or_else(|| value["usedPercentage"].as_f64())? as f32;
    let resets = value["resets_at"].as_f64().or_else(|| value["resetsAt"].as_f64())? as u64;
    Some(Window { used, resets })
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
            _ => verb("Running ", field("CommandLine")),
        },
        "edit_file" | "replace_file_content" | "multi_replace_file_content" => {
            verb("Editing ", project(&pick(&["Path", "TargetFile"])))
        }
        "write_file" | "write_to_file" => verb("Writing ", project(&pick(&["Path", "TargetFile"]))),
        "read_file" | "view_file" => verb("Reading ", project(&pick(&["Path", "AbsolutePath"]))),
        "grep_search" => verb("Searching for ", pick(&["Query", "query"])),
        "find_by_name" => verb("Finding ", pick(&["Pattern", "pattern"])),
        "list_dir" => verb("Listing ", project(&pick(&["DirectoryPath", "Path"]))),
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

fn logo() -> Part {
    Part::Glyph(Glyph::Icon(LOGO.clone()), BLUE)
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
        send(
            &mut agy,
            hook("PreInvocation", json!({ "conversationId": id, "transcriptPath": transcript.to_string_lossy() })),
            now,
        );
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
