use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::process;
use crate::settings::{self, Field, Kind as FieldKind};
use crate::status::{Action, Ask, Glyph, Integration, Item, Meter, Outcome, Part, Section, Status, Tone};

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/claude.path"), Rule::NonZero));
static ROUTINE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(ROUTINE_PATH, Rule::NonZero));
const ROUTINE_PATH: &str = "M18.364 5.636A9 9 0 1 1 12 3L12 1L15.5 4L12 7L12 5A7 7 0 1 0 16.95 7.05ZM11.1 7.5H12.9V11.1H15.5V12.9H11.1Z";
const ROUTINE_MARK: &str = "<scheduled-task";
const ROUTINES_KEY: &str = "routines";
const ROUTINE_STAYS: [(&str, &str, Option<u64>); 3] = [("60", "1 hour", Some(3600)), ("240", "4 hours", Some(4 * 3600)), ("click", "Until I click it", None)];
const ROUTINE_STAY: Option<Duration> = Some(Duration::from_secs(3600));
const ORANGE: Rgba = Rgba(0.851, 0.467, 0.341, 1.0);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const LIT: Duration = Duration::from_secs(8);
const KEPT: Duration = Duration::from_secs(30 * 60);
const MINUTE: u64 = 60;
const LIVENESS: Duration = Duration::from_secs(30);
const LIMIT_KEY: &str = "limit";
const ASKING_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
const ASKING_NOTICES: [&str; 4] = ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"];
const ANSWERED_NOTICES: [&str; 2] = ["elicitation_complete", "elicitation_response"];
const QUESTION_TOOL: &str = "AskUserQuestion";
const ASK_LIMIT: usize = 160;
const PLAN_TOOL: &str = "mcp__ccd_turn__update_plan";
const WRAP_TOOL: &str = "mcp__ccd_turn__wrap_up";
const QUESTION_MARKS: [char; 2] = ['?', '\u{ff1f}'];
const MARKUP: [char; 5] = ['*', '_', '>', '#', '-'];
const WAITING: &str = "waiting for you";
const TODO_TOOL: &str = "TodoWrite";
const TITLE_MARK: &[u8] = b"\"type\":\"custom-title\"";
const TITLE_REACH: [u64; 3] = [64 << 10, 1 << 20, 4 << 20];
const INTERRUPT_MARK: &str = "[Request interrupted by user";
const APPS: [&str; 1] = ["claude.exe"];
const CHOICE_LIMIT: usize = 4;
const COPY_HINT: &str = "Copies your answer and opens the session to paste it.";
const PASTE_HINT: &str = "Opens the session and sends your answer.";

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
            Mark::Done => "completed",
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
    Cli,
    Desktop,
    Routine,
}

impl Origin {
    fn tag(self) -> &'static str {
        match self {
            Origin::Unknown => "",
            Origin::Cli => "CLI",
            Origin::Desktop => "Desktop",
            Origin::Routine => "Routine",
        }
    }

    fn named(tag: &str) -> Origin {
        match tag {
            "CLI" => Origin::Cli,
            "Desktop" => Origin::Desktop,
            "Routine" => Origin::Routine,
            _ => Origin::Unknown,
        }
    }
}

#[derive(Default)]
struct Meta {
    entry: String,
    host: String,
    attended: String,
    pid: u32,
}

impl Meta {
    fn parse(query: &str) -> Self {
        let mut meta = Meta::default();
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key {
                "entry" => meta.entry = value.to_string(),
                "host" => meta.host = value.to_string(),
                "attended" => meta.attended = value.to_string(),
                "pid" => meta.pid = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        meta
    }

    fn origin(&self) -> Origin {
        if self.attended == "0" {
            return Origin::Routine;
        }
        if self.entry == "claude-desktop" || !self.host.is_empty() {
            return Origin::Desktop;
        }
        if self.entry.is_empty() {
            return Origin::Unknown;
        }
        Origin::Cli
    }
}

#[derive(Default)]
struct Session {
    project: String,
    title: String,
    transcript: String,
    plan: Vec<Step>,
    doing: Option<String>,
    origin: Origin,
    host: String,
    pid: u32,
    asking: HashSet<String>,
    pending: Option<Pending>,
    prompted: Option<Instant>,
    resume: Option<Resume>,
    question: Option<String>,
    choices: Vec<Choice>,
    finished: Option<Finished>,
    failed: bool,
}

#[derive(Clone, Copy)]
struct Resume {
    since: Instant,
    seen: u64,
}

struct Choice {
    label: String,
    says: String,
}

struct Pending {
    agent: String,
    tool: String,
    input: Value,
    suggestions: Value,
    reply: Option<Reply>,
}

enum Response {
    Allow,
    Always,
    Deny,
    Pick(String),
}

impl Response {
    fn label(&self) -> String {
        match self {
            Response::Allow => "Allow once".into(),
            Response::Always => "Always allow".into(),
            Response::Deny => "Deny".into(),
            Response::Pick(label) => label.clone(),
        }
    }
}

impl Pending {
    fn question(&self) -> &Value {
        &self.input["questions"][0]
    }

    fn responses(&self) -> Vec<Response> {
        if self.reply.is_none() {
            return Vec::new();
        }
        if self.tool != QUESTION_TOOL {
            let mut list = vec![Response::Allow];
            if self.suggestions.as_array().is_some_and(|s| !s.is_empty()) {
                list.push(Response::Always);
            }
            list.push(Response::Deny);
            return list;
        }
        let single = self.input["questions"].as_array().is_some_and(|q| q.len() == 1);
        let multi = self.question()["multiSelect"].as_bool().unwrap_or(false);
        if !single || multi {
            return Vec::new();
        }
        let Some(options) = self.question()["options"].as_array() else {
            return Vec::new();
        };
        options.iter().filter_map(|o| o["label"].as_str()).map(|label| Response::Pick(label.to_string())).collect()
    }

    fn ask(&self) -> Ask {
        let (text, code) = match self.tool.as_str() {
            QUESTION_TOOL => (self.question()["question"].as_str().unwrap_or("").to_string(), String::new()),
            tool => describe(tool, &self.input),
        };
        let code = Some(cut(&code, ASK_LIMIT)).filter(|code| !code.is_empty());
        let options: Vec<String> = self.responses().iter().map(Response::label).collect();
        Ask { text: cut(&text, ASK_LIMIT), code, options, held: self.reply.is_some(), hint: None }
    }

    fn decision(&self, response: &Response) -> Value {
        let decision = match response {
            Response::Allow => json!({ "behavior": "allow" }),
            Response::Always => json!({ "behavior": "allow", "updatedPermissions": self.suggestions }),
            Response::Deny => json!({ "behavior": "deny", "message": "Denied from the Smart Dock island." }),
            Response::Pick(label) => {
                let mut answers = Map::new();
                let question = self.question()["question"].as_str().unwrap_or("").to_string();
                answers.insert(question, Value::String(label.clone()));
                let mut input = self.input.clone();
                input["answers"] = Value::Object(answers);
                json!({ "behavior": "allow", "updatedInput": input })
            }
        };
        json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
    }

    fn outcome(&self, response: &Response) -> Outcome {
        let doing = current(&self.tool, &self.input).unwrap_or_else(|| "Claude carries on".into());
        match response {
            Response::Allow => Outcome::new(true, "Allowed", &doing),
            Response::Always => Outcome::new(true, "Always allowed", &doing),
            Response::Deny => Outcome::new(false, "Denied", "Claude will try another way"),
            Response::Pick(label) => Outcome::new(true, label, "Sent to Claude"),
        }
    }
}

#[derive(Clone, Copy)]
struct Finished {
    at: Instant,
    took: Option<Duration>,
}

impl Session {
    fn learn(&mut self, input: &Value, meta: &Meta) {
        if let Some(cwd) = input["cwd"].as_str().filter(|_| self.project.is_empty()) {
            self.project = project(cwd);
        }
        if let Some(path) = input["transcript_path"].as_str() {
            self.transcript = path.to_string();
        }
        if meta.origin() != Origin::Unknown && !self.routine() {
            self.origin = meta.origin();
        }
        if !meta.host.is_empty() {
            self.host = meta.host.clone();
        }
        if meta.pid != 0 {
            self.pid = meta.pid;
        }
    }

    fn live(&self) -> bool {
        self.pid == 0 || process::alive(self.pid)
    }

    fn routine(&self) -> bool {
        self.origin == Origin::Routine
    }

    fn ran(&self) -> bool {
        self.routine() && self.finished.is_some()
    }

    fn shown(&self) -> bool {
        if self.ran() {
            return true;
        }
        self.live()
    }

    fn stays(&self, routines: Option<Duration>) -> Option<Duration> {
        match self.routine() {
            true => routines,
            false => Some(KEPT),
        }
    }

    fn kept(&self, now: Instant, routines: Option<Duration>) -> Option<Finished> {
        let finished = self.finished?;
        let Some(stays) = self.stays(routines) else {
            return Some(finished);
        };
        Some(finished).filter(|f| now < f.at + stays)
    }

    fn icon(&self, ink: Rgba) -> Part {
        match self.routine() {
            true => Part::Glyph(Glyph::Icon(ROUTINE.clone()), ink),
            false => logo(),
        }
    }

    fn name(&self) -> String {
        if self.title.is_empty() {
            return self.project.clone();
        }
        self.title.clone()
    }

    fn read_title(&mut self, reach: &[u64]) {
        if let Some(title) = read_title(&self.transcript, reach) {
            self.title = title;
        }
    }

    fn follow(&mut self, tool: &str, input: &Value) {
        match tool {
            PLAN_TOOL => {
                if let Some(items) = input["items"].as_array() {
                    self.plan = items.iter().map(|i| Step { text: text(i, "content").to_string(), mark: mark(text(i, "status")) }).collect();
                }
                if input["advance"].as_bool() == Some(true) {
                    let active = self.plan.iter().position(|s| s.mark == Mark::Active);
                    if let Some(i) = active {
                        self.plan[i].mark = Mark::Done;
                    }
                    let from = active.map_or(0, |i| i + 1);
                    if let Some(next) = self.plan.iter_mut().skip(from).find(|s| s.mark == Mark::Waiting) {
                        next.mark = Mark::Active;
                    }
                }
                for n in input["done"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                    if let Some(step) = self.plan.get_mut((n as usize).wrapping_sub(1)) {
                        step.mark = Mark::Done;
                    }
                }
                if let Some(n) = input["start"].as_u64() {
                    for step in self.plan.iter_mut().filter(|s| s.mark == Mark::Active) {
                        step.mark = Mark::Waiting;
                    }
                    if let Some(step) = self.plan.get_mut((n as usize).wrapping_sub(1)) {
                        step.mark = Mark::Active;
                    }
                }
            }
            TODO_TOOL => {
                let Some(todos) = input["todos"].as_array() else {
                    return;
                };
                self.plan = todos
                    .iter()
                    .map(|t| {
                        let mark = mark(text(t, "status"));
                        let label = match (mark, text(t, "activeForm")) {
                            (Mark::Active, active) if !active.is_empty() => active,
                            _ => text(t, "content"),
                        };
                        Step { text: label.to_string(), mark }
                    })
                    .collect();
            }
            _ => {}
        }
    }

    fn activity(&self) -> Option<String> {
        if self.ran() && self.prompted.is_none() && self.asking.is_empty() {
            let took = self.finished.and_then(|f| f.took).map(|took| format!("Took {}. ", span(took))).unwrap_or_default();
            return Some(format!("{took}Click to open the run."));
        }
        if !self.asking.is_empty() || self.prompted.is_none() {
            return None;
        }
        if let Some(i) = self.plan.iter().position(|s| s.mark == Mark::Active) {
            return Some(format!("{}/{} \u{b7} {}", i + 1, self.plan.len(), self.plan[i].text));
        }
        self.doing.clone()
    }

    fn status(&self, now: Instant, routines: Option<Duration>) -> Option<Status> {
        let title = Part::Title(self.name());
        if !self.asking.is_empty() {
            return Some(Status::new(
                Tone::Attention,
                vec![self.icon(ORANGE), title, Part::Detail("needs you".into()), Part::Beacon],
            ));
        }
        if self.failed {
            return Some(Status::new(Tone::Alert, vec![self.icon(ORANGE), title, Part::Detail("failed".into())]));
        }
        if let Some(at) = self.prompted {
            return Some(Status::new(
                Tone::Calm,
                vec![self.icon(ORANGE), title, Part::Detail(working(now - at))],
            ));
        }
        if self.question.is_some() {
            return Some(Status::new(
                Tone::Attention,
                vec![self.icon(ORANGE), title, Part::Detail(WAITING.into()), Part::Beacon],
            ));
        }
        let finished = self.kept(now, routines)?;
        let tone = if now < finished.at + LIT { Tone::Success } else { Tone::Calm };
        if self.routine() {
            let at = clock::epoch().saturating_sub(now.saturating_duration_since(finished.at).as_secs());
            let detail = format!("ran {}", clock::local_time(at));
            return Some(Status::new(tone, vec![self.icon(GREEN), title, Part::Detail(detail)]));
        }
        let detail = match finished.took {
            Some(took) => format!("done in {}", span(took)),
            None => "done".to_string(),
        };
        Some(Status::new(tone, vec![Part::Glyph(Glyph::Check, GREEN), title, Part::Detail(detail)]))
    }

    fn ask(&self) -> Option<Ask> {
        if let Some(pending) = self.pending.as_ref().filter(|_| !self.asking.is_empty()) {
            return Some(pending.ask());
        }
        if self.prompted.is_some() {
            return None;
        }
        let question = self.question.as_deref().filter(|q| !q.is_empty())?;
        let mut options = Vec::new();
        if self.action() != Action::None {
            options = self.choices.iter().map(|c| c.label.clone()).collect();
        }
        let hint = match self.host.is_empty() {
            true => COPY_HINT,
            false => PASTE_HINT,
        };
        let hint = (!options.is_empty()).then(|| hint.to_string());
        Some(Ask { text: cut(question, ASK_LIMIT), code: None, options, held: false, hint })
    }

    fn reply(&self, index: usize) -> Action {
        if self.prompted.is_some() {
            return Action::None;
        }
        if self.question.is_none() {
            return Action::None;
        }
        let Some(choice) = self.choices.get(index) else {
            return Action::None;
        };
        match self.action() {
            Action::None => Action::None,
            then => Action::Copy(choice.says.clone(), Box::new(then)),
        }
    }

    fn replied(&self, index: usize) -> Outcome {
        let label = self.choices.get(index).map_or("", |choice| choice.label.as_str());
        match self.host.is_empty() {
            true => Outcome::new(true, label, "Copied, ready to paste in the session"),
            false => Outcome::new(true, label, "Sending it to the session"),
        }
    }

    fn carried(&mut self) -> Option<Instant> {
        let resume = self.resume.take()?;
        if turned(&self.transcript, resume.seen) {
            return None;
        }
        Some(resume.since)
    }

    fn ask_over(&mut self) {
        self.question = None;
        self.choices.clear();
    }

    fn wrap(&mut self, wrap: &Value) {
        self.question = wrap["ask"].as_str().map(str::trim).filter(|a| !a.is_empty()).map(str::to_string);
        self.choices = choices(&wrap["actions"]);
    }

    fn action(&self) -> Action {
        if !self.host.is_empty() {
            return Action::Open(format!("claude://code/continue?session={}", self.host));
        }
        if self.pid != 0 {
            return Action::Focus(self.pid);
        }
        Action::None
    }

    fn save(&self, stamp: &impl Fn(Instant) -> u64) -> Value {
        let plan: Vec<Value> = self.plan.iter().map(|s| json!({ "content": s.text, "status": s.mark.name() })).collect();
        let finished = self.finished.map(|f| json!({ "at": stamp(f.at), "took": f.took.map(|t| t.as_secs()) }));
        let seen = std::fs::metadata(&self.transcript).map_or(0, |data| data.len());
        let working = self.prompted.map(|since| Resume { since, seen }).or(self.resume);
        let working = working.map(|resume| json!({ "since": stamp(resume.since), "seen": resume.seen }));
        json!({
            "project": self.project,
            "title": self.title,
            "transcript": self.transcript,
            "plan": plan,
            "origin": self.origin.tag(),
            "host": self.host,
            "pid": self.pid,
            "asking": self.asking,
            "waiting": self.question.is_some(),
            "working": working,
            "finished": finished,
            "failed": self.failed,
        })
    }

    fn restore(saved: &Value, back: &impl Fn(&Value) -> Option<Instant>) -> Session {
        let finished = &saved["finished"];
        let working = &saved["working"];
        let mut session = Session {
            project: text(saved, "project").to_string(),
            title: text(saved, "title").to_string(),
            transcript: text(saved, "transcript").to_string(),
            plan: Vec::new(),
            doing: None,
            origin: Origin::named(text(saved, "origin")),
            host: text(saved, "host").to_string(),
            pid: saved["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0),
            asking: saved["asking"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
            pending: None,
            prompted: None,
            resume: back(&working["since"]).map(|since| Resume { since, seen: working["seen"].as_u64().unwrap_or(0) }),
            question: saved["waiting"].as_bool().unwrap_or(false).then(String::new),
            choices: Vec::new(),
            finished: back(&finished["at"]).map(|at| Finished { at, took: finished["took"].as_u64().map(Duration::from_secs) }),
            failed: saved["failed"].as_bool().unwrap_or(false),
        };
        session.follow(PLAN_TOOL, &json!({ "items": saved["plan"] }));
        session
    }
}

#[derive(Clone, Copy, Debug)]
struct Window {
    used: f32,
    resets: u64,
}

pub struct Claude {
    sessions: BTreeMap<String, Session>,
    five_hour: Option<Window>,
    seven_day: Option<Window>,
    limited: bool,
    idle_limits: bool,
    routines: Option<Duration>,
}

impl Default for Claude {
    fn default() -> Self {
        Self { sessions: BTreeMap::new(), five_hour: None, seven_day: None, limited: false, idle_limits: true, routines: ROUTINE_STAY }
    }
}

impl Claude {
    fn hook(&mut self, event: &Value, meta: &Meta, now: Instant) {
        let name = text(event, "hook_event_name");
        let Some(id) = event["session_id"].as_str() else {
            return;
        };
        let routines = self.routines;
        self.sessions.retain(|_, session| !session.ran() || session.kept(now, routines).is_some());
        if name == "SessionEnd" {
            if !self.sessions.get(id).is_some_and(Session::ran) {
                self.sessions.remove(id);
            }
            note!("claude {name} {}", short(id));
            return;
        }
        let agent = text(event, "agent_id").to_string();
        let tool = text(event, "tool_name");
        let fresh = !self.sessions.contains_key(id);
        let session = self.sessions.entry(id.to_string()).or_default();
        session.learn(event, meta);
        if name == "UserPromptSubmit" && text(event, "prompt").trim_start().starts_with(ROUTINE_MARK) {
            session.origin = Origin::Routine;
        }
        if fresh || matches!(name, "SessionStart" | "UserPromptSubmit" | "Stop") {
            session.read_title(&TITLE_REACH);
        } else if session.title.is_empty() {
            session.read_title(&TITLE_REACH[..1]);
        }
        let joins = name == "UserPromptSubmit" && session.prompted.is_some() && !interrupted(&session.transcript);
        match name {
            "PreToolUse" => {
                if session.prompted.is_none() {
                    session.prompted = Some(session.carried().unwrap_or(now));
                    session.finished = None;
                    session.ask_over();
                }
                if let Some(doing) = current(tool, &event["tool_input"]) {
                    session.doing = Some(doing);
                }
                if tool == WRAP_TOOL {
                    session.wrap(&event["tool_input"]);
                }
            }
            "PostToolUse" => session.follow(tool, &event["tool_input"]),
            "UserPromptSubmit" if !joins => {
                session.plan.clear();
                session.doing = None;
            }
            "Stop" | "StopFailure" => session.doing = None,
            _ => {}
        }
        match name {
            "UserPromptSubmit" | "Stop" | "StopFailure" => session.pending = None,
            "PostToolUse" | "PostToolUseFailure" => {
                if session.pending.as_ref().is_some_and(|p| p.agent == agent && p.tool == tool) {
                    session.pending = None;
                }
            }
            "PreToolUse" if tool == QUESTION_TOOL && session.pending.is_none() => {
                session.pending = Some(Pending {
                    agent: agent.clone(),
                    tool: tool.to_string(),
                    input: event["tool_input"].clone(),
                    suggestions: Value::Null,
                    reply: None,
                });
            }
            _ => {}
        }
        match name {
            "UserPromptSubmit" => {
                session.asking.clear();
                if !joins {
                    session.prompted = Some(now);
                    session.resume = None;
                }
                session.ask_over();
                session.finished = None;
                session.failed = false;
            }
            "PermissionRequest" => {
                session.asking.insert(agent);
            }
            "PreToolUse" => {
                if ASKING_TOOLS.contains(&text(event, "tool_name")) {
                    session.asking.insert(agent);
                }
            }
            "PostToolUse" | "PostToolUseFailure" => {
                session.asking.remove(&agent);
            }
            "Notification" => {
                let kind = text(event, "notification_type");
                if ASKING_NOTICES.contains(&kind) {
                    session.asking.insert(agent);
                } else if ANSWERED_NOTICES.contains(&kind) {
                    session.asking.remove(&agent);
                }
            }
            "Stop" => {
                session.asking.clear();
                let took = session.prompted.take().or_else(|| session.carried()).map(|at| now - at);
                session.finished = Some(Finished { at: now, took });
                if session.question.is_none() {
                    session.question = asked(text(event, "last_assistant_message"));
                }
            }
            "StopFailure" => {
                session.asking.clear();
                session.prompted = None;
                session.resume = None;
                session.ask_over();
                session.failed = text(event, "error") != "rate_limit";
            }
            _ => {}
        }
        let summary = format!(
            "{} {:?} pid={} asking={} waiting={}",
            session.project,
            session.origin,
            session.pid,
            session.asking.len(),
            session.question.is_some()
        );
        match (name, text(event, "error")) {
            ("Stop", _) => self.limited = false,
            ("StopFailure", "rate_limit") => self.limited = true,
            _ => {}
        }
        note!("claude {name} {} {summary}", short(id));
    }

    fn ask(&mut self, input: &Value, meta: &Meta, reply: Reply) {
        let Some(id) = input["session_id"].as_str() else {
            return;
        };
        let session = self.sessions.entry(id.to_string()).or_default();
        session.learn(input, meta);
        let agent = text(input, "agent_id").to_string();
        let tool = text(input, "tool_name").to_string();
        session.asking.insert(agent.clone());
        let hold = matches!(session.origin, Origin::Desktop | Origin::Cli);
        note!("claude ask {} {tool} hold={hold}", short(id));
        session.pending = Some(Pending {
            agent,
            tool,
            input: input["tool_input"].clone(),
            suggestions: input["permission_suggestions"].clone(),
            reply: hold.then_some(reply),
        });
    }

    fn scheduled(&mut self, run: &Value) {
        let Some(id) = run["session_id"].as_str() else {
            return;
        };
        let session = self.sessions.entry(id.to_string()).or_default();
        session.origin = Origin::Routine;
        if let Some(host) = run["host"].as_str().filter(|host| !host.is_empty()) {
            session.host = host.to_string();
        }
        note!("claude routine {} {}", short(id), text(run, "routine"));
    }

    fn boxed(&mut self, answer: &Value) {
        let Some(id) = answer["session_id"].as_str() else {
            return;
        };
        let Some(session) = self.sessions.get_mut(id) else {
            return;
        };
        if session.prompted.is_some() {
            return;
        }
        session.wrap(answer);
        note!("claude box {} waiting={} choices={}", short(id), session.question.is_some(), session.choices.len());
    }

    fn status_line(&mut self, input: &Value, meta: &Meta) -> String {
        if let Some(id) = input["session_id"].as_str() {
            self.sessions.entry(id.to_string()).or_default().learn(input, meta);
        }
        let limits = &input["rate_limits"];
        if let Some(window) = window(&limits["five_hour"]) {
            self.five_hour = Some(window);
        }
        if let Some(window) = window(&limits["seven_day"]) {
            self.seven_day = Some(window);
        }
        let mut line = Vec::new();
        if let Some(model) = input["model"]["display_name"].as_str() {
            line.push(model.to_string());
        }
        if let Some(used) = input["context_window"]["used_percentage"].as_f64() {
            line.push(format!("ctx {used:.0}%"));
        }
        if let Some(w) = self.five_hour {
            line.push(format!("5h {:.0}% until {}", w.used, clock::local_time(w.resets)));
        }
        if let Some(w) = self.seven_day {
            line.push(format!("7d {:.0}%", w.used));
        }
        line.join(" · ")
    }

    fn blocked_until(&self) -> Option<Option<u64>> {
        let now = clock::epoch();
        let full = [self.five_hour, self.seven_day]
            .into_iter()
            .flatten()
            .filter(|w| w.used >= 100.0 && w.resets > now)
            .map(|w| w.resets)
            .max();
        if full.is_some() {
            return Some(full);
        }
        if !self.limited {
            return None;
        }
        let resets = self.five_hour.map(|w| w.resets);
        if resets.is_some_and(|at| at <= now) {
            return None;
        }
        Some(resets)
    }
}

impl Integration for Claude {
    fn id(&self) -> &'static str {
        "claude"
    }

    fn title(&self) -> &'static str {
        "Claude Code"
    }

    fn summary(&self) -> &str {
        "Sessions, prompts and usage limits"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        let (route, query) = path.split_once('?').unwrap_or((path, ""));
        let meta = Meta::parse(query);
        let Ok(input) = serde_json::from_slice::<Value>(body) else {
            note!("claude: unreadable {route} body ({} bytes)", body.len());
            return;
        };
        match route {
            "event" => self.hook(&input, &meta, now),
            "status" => reply.send(self.status_line(&input, &meta)),
            "ask" => self.ask(&input, &meta, reply),
            "box" => self.boxed(&input),
            "routine" => self.scheduled(&input),
            _ => {}
        }
    }

    fn items(&self, now: Instant) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(resets) = self.blocked_until() {
            let mut parts = vec![Part::Usage(1.0), Part::Title("Limit reached".into())];
            if let Some(at) = resets {
                parts.push(Part::Detail(format!("resets {}", clock::local_time(at))));
            }
            items.push(Item {
                key: LIMIT_KEY.into(),
                status: Status::new(Tone::Alert, parts),
                busy: false,
                source: "",
                name: String::new(),
                activity: None,
                ask: None,
            });
        }
        for (id, session) in &self.sessions {
            let Some(status) = session.status(now, self.routines) else {
                continue;
            };
            if !session.shown() {
                continue;
            }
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
        let live = self.sessions.values().filter(|s| s.status(now, self.routines).is_some() && s.shown()).count();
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
            .filter_map(|(label, window)| window.filter(|w| w.resets > epoch).map(|w| (label, w)))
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
        session.failed = false;
        session.action()
    }

    fn seen(&mut self, key: &str, _: Instant) {
        let Some(session) = self.sessions.get_mut(key) else {
            return;
        };
        if session.routine() {
            return;
        }
        session.finished = None;
    }

    fn answer(&mut self, key: &str, index: usize, _: Instant) -> (Action, Option<Outcome>) {
        let Some(session) = self.sessions.get_mut(key) else {
            return (Action::None, None);
        };
        if session.asking.is_empty() {
            let reply = session.reply(index);
            note!("claude closing answer {} #{index}: {}", short(key), reply != Action::None);
            if reply == Action::None {
                return (reply, None);
            }
            let outcome = session.replied(index);
            session.ask_over();
            return (reply, Some(outcome));
        }
        let Some(mut pending) = session.pending.take() else {
            return (Action::None, None);
        };
        let Some(response) = pending.responses().into_iter().nth(index) else {
            session.pending = Some(pending);
            return (Action::None, None);
        };
        let Some(reply) = pending.reply.take() else {
            return (Action::None, None);
        };
        reply.send(pending.decision(&response).to_string());
        session.asking.remove(&pending.agent);
        note!("claude answered {} {} with {}", short(key), pending.tool, response.label());
        (Action::None, Some(pending.outcome(&response)))
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let mut waits = Vec::new();
        for session in self.sessions.values() {
            if let Some(f) = session.finished {
                waits.extend((f.at + LIT).checked_duration_since(now));
                if let Some(stays) = session.stays(self.routines) {
                    waits.extend((f.at + stays).checked_duration_since(now));
                }
            }
            if let Some(at) = session.prompted {
                let elapsed = now - at;
                let next = Duration::from_secs((elapsed.as_secs() / MINUTE + 1) * MINUTE);
                waits.push(next - elapsed);
            }
            let watched = session.prompted.is_some() || !session.asking.is_empty() || session.question.is_some();
            if watched && session.pid != 0 {
                waits.push(LIVENESS);
            }
        }
        let epoch = clock::epoch();
        let resets = [self.five_hour, self.seven_day]
            .into_iter()
            .flatten()
            .filter(|w| w.resets > epoch)
            .map(|w| Duration::from_secs(w.resets - epoch + 1));
        waits.into_iter().chain(resets).min()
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
            let ran = session.ran();
            if session.pid == 0 && !ran {
                continue;
            }
            if !session.shown() {
                continue;
            }
            self.sessions.insert(id.clone(), session);
        }
        note!("claude restored {} sessions", self.sessions.len());
    }

    fn fields(&self) -> Vec<Field> {
        let stays = ROUTINE_STAYS.iter().map(|(value, label, _)| settings::Choice::new(value, label, "")).collect();
        vec![
            Field::new("idle_limits", "Show limits when idle", FieldKind::Toggle)
                .with_description("Keep the 5-hour usage ring visible when no session is active"),
            Field::new(ROUTINES_KEY, "Finished routines stay", FieldKind::Pick { choices: stays, many: false })
                .with_description("How long a routine that ran stays in this marble. Clicking it opens the run."),
        ]
    }

    fn settings(&self) -> Value {
        let stays = ROUTINE_STAYS.iter().find(|(_, _, secs)| secs.map(Duration::from_secs) == self.routines).map_or("60", |(value, _, _)| *value);
        json!({ "idle_limits": self.idle_limits, ROUTINES_KEY: stays })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "idle_limits" => self.idle_limits = settings::toggle(value)?,
            ROUTINES_KEY => {
                let allowed: Vec<&str> = ROUTINE_STAYS.iter().map(|(value, _, _)| *value).collect();
                let picked = settings::one(&allowed, value)?;
                self.routines = ROUTINE_STAYS.iter().find(|(value, _, _)| *value == picked).and_then(|(_, _, secs)| secs.map(Duration::from_secs));
            }
            _ => return Err(format!("Claude Code has no setting \"{key}\"")),
        }
        Ok(())
    }
}

fn project(cwd: &str) -> String {
    let path = cwd.replace('\\', "/");
    let base = path.split("/.claude/worktrees/").next().unwrap_or(&path);
    base.trim_end_matches('/').rsplit('/').next().unwrap_or(base).to_string()
}

fn choices(actions: &Value) -> Vec<Choice> {
    actions.as_array().into_iter().flatten().filter_map(choice).take(CHOICE_LIMIT).collect()
}

fn choice(action: &Value) -> Option<Choice> {
    if let Some(label) = action["label"].as_str().map(str::trim).filter(|l| !l.is_empty()) {
        return Some(Choice { label: label.to_string(), says: label.to_string() });
    }
    let (label, says) = app_action(action["action"].as_str()?)?;
    Some(Choice { label: label.to_string(), says: says.to_string() })
}

fn app_action(name: &str) -> Option<(&'static str, &'static str)> {
    let pair = match name {
        "commit" => ("Commit changes", "Commit the working tree changes with a sensible message."),
        "create_pr" => ("Create PR", "Create a pull request for these changes."),
        "merge" => ("Merge it", "The PR is approved and green. Merge it."),
        "fix_ci" => ("Fix CI", "CI is failing on the PR. Find out why, fix it, and push."),
        "address_comments" => ("Address comments", "Address the open review comments on the PR, then push the changes."),
        "resolve_conflicts" => ("Fix merge conflicts", "Merge the base branch into this branch and resolve the conflicts."),
        "verify" => ("Verify the changes", "Verify the changes you made actually work."),
        _ => return None,
    };
    Some(pair)
}

fn window(value: &Value) -> Option<Window> {
    let used = value["used_percentage"].as_f64()? as f32;
    let resets = value["resets_at"].as_f64()? as u64;
    Some(Window { used, resets })
}

fn describe(tool: &str, input: &Value) -> (String, String) {
    let field = |key: &str| input[key].as_str().unwrap_or("").to_string();
    let (verb, detail) = match tool {
        "Bash" | "PowerShell" => ("run", field("command")),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => ("edit", project(&field("file_path"))),
        "Read" => ("read", project(&field("file_path"))),
        "WebFetch" => ("open", field("url")),
        "WebSearch" => ("search the web for", field("query")),
        _ => ("use", tool.to_string()),
    };
    (format!("Claude wants to {verb}"), detail)
}

fn current(tool: &str, input: &Value) -> Option<String> {
    let field = |key: &str| input[key].as_str().unwrap_or("").trim().to_string();
    let doing = match tool {
        "Bash" | "PowerShell" => match field("description") {
            about if about.is_empty() => format!("Running {}", field("command")),
            about => about,
        },
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => format!("Editing {}", project(&field("file_path"))),
        "Read" => format!("Reading {}", project(&field("file_path"))),
        "Grep" | "Glob" => format!("Searching for {}", field("pattern")),
        "WebFetch" => format!("Reading {}", field("url")),
        "WebSearch" => format!("Searching the web for {}", field("query")),
        "Agent" | "Task" => format!("Agent: {}", field("description")),
        "Skill" => format!("Using {}", field("skill")),
        _ => return None,
    };
    Some(doing)
}

fn logo() -> Part {
    Part::Glyph(Glyph::Icon(LOGO.clone()), ORANGE)
}

fn mark(status: &str) -> Mark {
    match status {
        "in_progress" => Mark::Active,
        "completed" => Mark::Done,
        _ => Mark::Waiting,
    }
}

fn tail(path: &str, from: impl Fn(u64) -> Option<u64>) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let start = from(size)?;
    let mut bytes = vec![0; size.checked_sub(start)? as usize];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn interrupted(path: &str) -> bool {
    tail(path, |size| Some(size.saturating_sub(TITLE_REACH[0]))).is_some_and(|bytes| cut_short(&bytes))
}

fn turned(path: &str, seen: u64) -> bool {
    let Some(bytes) = tail(path, |size| Some(seen).filter(|seen| size.saturating_sub(*seen) <= TITLE_REACH[1])) else {
        return true;
    };
    bytes.split(|&byte| byte == b'\n').filter_map(|line| serde_json::from_slice::<Value>(line).ok()).any(|row| begins(&row))
}

fn begins(row: &Value) -> bool {
    if row["type"] != "user" {
        return false;
    }
    if ["isMeta", "isCompactSummary", "isSidechain"].iter().any(|key| row[*key] == true) {
        return false;
    }
    let content = &row["message"]["content"];
    let Some(parts) = content.as_array() else {
        return content.is_string();
    };
    if parts.iter().any(|part| part["type"] == "tool_result") {
        return false;
    }
    parts.iter().any(|part| part["type"] == "text")
}

fn cut_short(tail: &[u8]) -> bool {
    for line in tail.rsplit(|&byte| byte == b'\n') {
        let Ok(row) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if row["type"] == "assistant" {
            return false;
        }
        if row["type"] != "user" {
            continue;
        }
        let Some(parts) = row["message"]["content"].as_array() else {
            continue;
        };
        if parts.iter().any(|part| text(part, "text").starts_with(INTERRUPT_MARK)) {
            return true;
        }
        if parts.iter().any(|part| part["type"] == "tool_result") {
            return false;
        }
    }
    false
}

fn read_title(path: &str, reaches: &[u64]) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    for &reach in reaches {
        let reach = reach.min(size);
        let mut buffer = vec![0; reach as usize];
        file.seek(SeekFrom::Start(size - reach)).ok()?;
        file.read_exact(&mut buffer).ok()?;
        let found = buffer.windows(TITLE_MARK.len()).rposition(|w| w == TITLE_MARK).and_then(|at| {
            let start = buffer[..at].iter().rposition(|&b| b == b'\n').map(|i| i + 1).or((reach == size).then_some(0))?;
            let end = buffer[at..].iter().position(|&b| b == b'\n').map_or(buffer.len(), |i| at + i);
            let line: Value = serde_json::from_slice(&buffer[start..end]).ok()?;
            line["customTitle"].as_str().filter(|t| !t.trim().is_empty()).map(str::to_string)
        });
        if found.is_some() || reach == size {
            return found;
        }
    }
    None
}

fn asked(message: &str) -> Option<String> {
    let line = message.lines().rev().map(str::trim).find(|line| !line.is_empty())?;
    let bare = line.trim_matches(|c: char| MARKUP.contains(&c) || c.is_whitespace());
    if !bare.ends_with(QUESTION_MARKS) {
        return None;
    }
    Some(bare.to_string())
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
    use std::sync::mpsc::Receiver;

    use super::*;
    use crate::inbox;

    const DESKTOP: &str = "entry=claude-desktop&host=local_test&attended=1&pid=";
    const CLI: &str = "entry=cli&host=&attended=1&pid=";

    fn send(claude: &mut Claude, path: &str, body: Value) -> Receiver<String> {
        let (reply, answer) = inbox::reply();
        claude.receive(path, body.to_string().as_bytes(), reply, Instant::now());
        answer
    }

    fn event(claude: &mut Claude, body: Value) {
        send(claude, &format!("event?{DESKTOP}"), body);
    }

    fn only(claude: &Claude) -> Item {
        let mut items = claude.items(Instant::now());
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

    fn hook(name: &str, extra: Value) -> Value {
        let mut body = json!({ "session_id": "s1", "cwd": "D:/Projects/Personal/match-defense", "hook_event_name": name });
        if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
            body.extend(extra.clone());
        }
        body
    }

    fn question() -> Value {
        hook(
            "PermissionRequest",
            json!({
                "tool_name": "AskUserQuestion",
                "tool_input": { "questions": [{ "question": "Ship tonight?", "multiSelect": false,
                    "options": [{ "label": "Ship it" }, { "label": "Wait" }] }] }
            }),
        )
    }

    #[test]
    fn origin_comes_from_the_query() {
        assert_eq!(Meta::parse("attended=0&entry=claude-desktop").origin(), Origin::Routine);
        assert_eq!(Meta::parse("entry=claude-desktop").origin(), Origin::Desktop);
        assert_eq!(Meta::parse("entry=cli&host=local_x").origin(), Origin::Desktop);
        assert_eq!(Meta::parse("entry=cli").origin(), Origin::Cli);
        assert_eq!(Meta::parse("").origin(), Origin::Unknown);
    }

    #[test]
    fn a_prompt_works_then_finishes() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let item = only(&claude);
        assert!(item.busy);
        assert_eq!(texts(&item), ["match-defense", "working"]);
        event(&mut claude, hook("Stop", json!({})));
        let item = only(&claude);
        assert_eq!(item.status.tone, Tone::Success);
        assert!(texts(&item)[1].starts_with("done"));
    }

    fn routine_prompt() -> Value {
        hook("UserPromptSubmit", json!({ "prompt": "<scheduled-task name=\"dream\" file=\"C:/x/dream/SKILL.md\">\nDream." }))
    }

    fn routine_icon(item: &Item) -> bool {
        matches!(&item.status.parts[0], Part::Glyph(Glyph::Icon(icon), _) if Arc::ptr_eq(icon, &*ROUTINE))
    }

    #[test]
    fn a_routine_run_has_its_own_icon_and_stays_until_clicked_open() {
        let mut claude = Claude::default();
        event(&mut claude, routine_prompt());
        let item = only(&claude);
        assert_eq!(item.source, "Routine");
        assert!(routine_icon(&item));
        event(&mut claude, hook("Stop", json!({})));
        event(&mut claude, hook("SessionEnd", json!({})));
        claude.seen("s1", Instant::now());
        let item = only(&claude);
        assert!(routine_icon(&item));
        assert!(texts(&item)[1].starts_with("ran "), "{:?}", texts(&item));
        assert!(item.activity.as_deref().is_some_and(|how| how.ends_with("Click to open the run.")));
        assert_eq!(claude.open("s1", Instant::now()), Action::Open("claude://code/continue?session=local_test".into()));
        assert!(claude.items(Instant::now()).is_empty());
    }

    #[test]
    fn a_ran_routine_leaves_after_an_hour_unless_it_waits_for_a_click() {
        let mut claude = Claude::default();
        event(&mut claude, routine_prompt());
        event(&mut claude, hook("Stop", json!({})));
        let later = Instant::now() + Duration::from_secs(3601);
        assert!(claude.items(later).is_empty());
        claude.set(ROUTINES_KEY, &json!("click")).unwrap();
        assert_eq!(claude.settings()[ROUTINES_KEY], "click");
        assert_eq!(claude.items(later).len(), 1);
        assert!(claude.set(ROUTINES_KEY, &json!("forever")).is_err());
    }

    #[test]
    fn a_run_the_desktop_app_scheduled_stays_a_routine() {
        let mut claude = Claude::default();
        send(&mut claude, "routine", json!({ "session_id": "s1", "routine": "dream", "host": "local_run" }));
        event(&mut claude, hook("UserPromptSubmit", json!({ "prompt": "Dream." })));
        assert_eq!(only(&claude).source, "Routine");
    }

    #[test]
    fn a_ran_routine_survives_a_restart() {
        let mut claude = Claude::default();
        event(&mut claude, routine_prompt());
        event(&mut claude, hook("Stop", json!({})));
        let saved = claude.save(Instant::now());
        let mut again = Claude::default();
        again.restore(&saved, Instant::now());
        assert_eq!(again.items(Instant::now()).len(), 1);
    }

    #[test]
    fn a_finished_session_leaves_once_the_card_has_shown_it() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        claude.seen("s1", Instant::now());
        assert!(only(&claude).busy, "seeing a working session leaves it working");
        event(&mut claude, hook("Stop", json!({})));
        claude.seen("s1", Instant::now());
        assert!(claude.items(Instant::now()).is_empty());
        assert!(claude.header(Instant::now()).is_empty(), "the island goes back to idle");
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        assert!(only(&claude).busy, "the next prompt brings it back");
    }

    #[test]
    fn a_prompt_that_joins_a_running_turn_keeps_its_timer_and_plan() {
        let path = std::env::temp_dir().join(format!("smart-dock-joined-prompt-{}.jsonl", std::process::id()));
        let running = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash"}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#,
            r#"{"type":"attachment"}"#,
        ];
        std::fs::write(&path, running.join("\n") + "\n").unwrap();
        let start = Instant::now();
        let mut claude = Claude::default();
        let at = |claude: &mut Claude, seconds: u64, body: Value| {
            let (reply, _answer) = inbox::reply();
            claude.receive(&format!("event?{DESKTOP}"), body.to_string().as_bytes(), reply, start + Duration::from_secs(seconds));
        };
        let prompt = hook("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() }));
        let plan = json!({ "tool_name": PLAN_TOOL, "tool_input": { "items": [{ "content": "Build", "status": "in_progress" }] } });
        at(&mut claude, 0, prompt.clone());
        at(&mut claude, 10, hook("PostToolUse", plan));
        at(&mut claude, 600, prompt.clone());
        let item = claude.items(start + Duration::from_secs(660)).remove(0);
        assert_eq!(texts(&item), ["match-defense", "working 11m"], "a nudge or a queued message is the same turn");
        assert_eq!(claude.sessions["s1"].plan.len(), 1, "and the same plan");

        let stopped = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, format!("{stopped}\n").as_bytes()).unwrap();
        drop(file);
        at(&mut claude, 900, prompt);
        let item = claude.items(start + Duration::from_secs(960)).remove(0);
        assert_eq!(texts(&item), ["match-defense", "working 1m"], "after Esc the next prompt is a new turn");
        assert!(claude.sessions["s1"].plan.is_empty());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_turn_was_cut_short_only_when_nothing_ran_after_the_interrupt() {
        let stopped = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;
        let typed = r#"{"type":"user","message":{"content":"try the other way"}}"#;
        let answer = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"On it."}]}}"#;
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
        let tail = |rows: &[&str]| rows.join("\n").into_bytes();
        assert!(cut_short(&tail(&[answer, stopped])));
        assert!(cut_short(&tail(&[answer, stopped, typed, r#"{"type":"queue-operation"}"#])), "the new prompt may already be written");
        assert!(!cut_short(&tail(&[stopped, typed, answer])));
        assert!(!cut_short(&tail(&[stopped, typed, answer, result])));
        assert!(!cut_short(&tail(&[r#"ntent":"half a row"}}"#, typed])));
        assert!(!cut_short(b""));
    }

    #[test]
    fn a_permission_needs_you_until_the_tool_runs() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        event(&mut claude, hook("PermissionRequest", json!({ "tool_name": "Bash" })));
        assert_eq!(only(&claude).status.tone, Tone::Attention);
        event(&mut claude, hook("PostToolUse", json!({ "tool_name": "Bash" })));
        assert_eq!(only(&claude).status.tone, Tone::Calm);
    }

    #[test]
    fn a_tool_event_marks_an_unknown_session_working() {
        let mut claude = Claude::default();
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read", "tool_input": { "file_path": "D:/x/NOTES.md" } })));
        let item = only(&claude);
        assert!(item.busy);
        assert_eq!(item.activity.as_deref(), Some("Reading NOTES.md"));
    }

    #[test]
    fn the_plan_step_wins_over_the_running_tool() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let bash = json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build", "description": "Build the dock" } });
        event(&mut claude, hook("PreToolUse", bash));
        assert_eq!(only(&claude).activity.as_deref(), Some("Build the dock"));
        let items = json!([
            { "content": "Read the code", "status": "completed" },
            { "content": "Write the fix", "status": "in_progress" },
            { "content": "Test it", "status": "pending" }
        ]);
        event(&mut claude, hook("PostToolUse", json!({ "tool_name": PLAN_TOOL, "tool_input": { "items": items } })));
        assert_eq!(only(&claude).activity.as_deref(), Some("2/3 \u{b7} Write the fix"));
        event(&mut claude, hook("PostToolUse", json!({ "tool_name": PLAN_TOOL, "tool_input": { "advance": true } })));
        assert_eq!(only(&claude).activity.as_deref(), Some("3/3 \u{b7} Test it"));
        event(&mut claude, hook("PostToolUse", json!({ "tool_name": PLAN_TOOL, "tool_input": { "done": [3], "start": 1 } })));
        assert_eq!(only(&claude).activity.as_deref(), Some("1/3 \u{b7} Read the code"));
        event(&mut claude, hook("Stop", json!({})));
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        assert_eq!(only(&claude).activity, None);
    }

    #[test]
    fn todo_write_shows_the_active_form() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let todos = json!([{ "content": "Run tests", "activeForm": "Running tests", "status": "in_progress" }]);
        event(&mut claude, hook("PostToolUse", json!({ "tool_name": TODO_TOOL, "tool_input": { "todos": todos } })));
        assert_eq!(only(&claude).activity.as_deref(), Some("1/1 \u{b7} Running tests"));
    }

    #[test]
    fn the_name_is_the_last_title_in_the_transcript() {
        let path = std::env::temp_dir().join(format!("smart-dock-title-{}.jsonl", std::process::id()));
        let lines = [
            r#"{"type":"custom-title","customTitle":"Old name","sessionId":"s1"}"#,
            r#"{"type":"user","message":{"content":"hello"}}"#,
            r#"{"type":"custom-title","customTitle":"Magic taskbar","sessionId":"s1"}"#,
            r#"{"type":"assistant","message":{"content":"hi"}}"#,
        ];
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() })));
        assert_eq!(only(&claude).name, "Magic taskbar");
        let _ = std::fs::remove_file(&path);
        assert_eq!(read_title(&path.to_string_lossy(), &TITLE_REACH), None);
    }

    #[test]
    fn a_title_written_after_the_first_prompt_shows_at_the_next_tool() {
        let path = std::env::temp_dir().join(format!("smart-dock-late-title-{}.jsonl", std::process::id()));
        std::fs::write(&path, "{\"type\":\"user\",\"message\":{\"content\":\"hello\"}}\n").unwrap();
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() })));
        assert_eq!(only(&claude).name, "match-defense");
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, b"{\"type\":\"custom-title\",\"customTitle\":\"Tower balance pass\"}\n").unwrap();
        drop(file);
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(only(&claude).name, "Tower balance pass");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_folder_name_stays_when_the_shell_changes_directory() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read", "cwd": "D:/Projects/Personal/match-defense/src" })));
        assert_eq!(only(&claude).name, "match-defense");
    }

    #[test]
    fn without_a_title_the_name_is_the_folder() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        assert_eq!(only(&claude).name, "match-defense");
    }

    #[test]
    fn a_desktop_question_is_answered_with_the_label() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let answer = send(&mut claude, &format!("ask?{DESKTOP}"), question());
        let ask = only(&claude).ask.expect("the question shows");
        assert_eq!(ask.text, "Ship tonight?");
        assert_eq!(ask.options, ["Ship it", "Wait"]);
        assert!(ask.held, "the session waits on the dock's answer, so the card stays open");
        assert_eq!(claude.answer("s1", 1, Instant::now()), (Action::None, Some(Outcome::new(true, "Wait", "Sent to Claude"))));
        let reply: Value = serde_json::from_str(&answer.recv().unwrap()).unwrap();
        let decision = &reply["hookSpecificOutput"]["decision"];
        assert_eq!(decision["behavior"], "allow");
        assert_eq!(decision["updatedInput"]["answers"]["Ship tonight?"], "Wait");
        assert_eq!(only(&claude).status.tone, Tone::Calm);
    }

    #[test]
    fn a_permission_offers_always_only_with_suggestions() {
        let mut claude = Claude::default();
        let rules = json!([{ "type": "addRules", "rules": [{ "toolName": "Bash" }], "behavior": "allow" }]);
        let body = hook(
            "PermissionRequest",
            json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build" }, "permission_suggestions": rules }),
        );
        let answer = send(&mut claude, &format!("ask?{DESKTOP}"), body);
        let ask = only(&claude).ask.unwrap();
        assert_eq!(ask.text, "Claude wants to run");
        assert_eq!(ask.code.as_deref(), Some("cargo build"));
        assert_eq!(ask.options, ["Allow once", "Always allow", "Deny"]);
        let (_, outcome) = claude.answer("s1", 1, Instant::now());
        assert_eq!(outcome, Some(Outcome::new(true, "Always allowed", "Running cargo build")));
        let reply: Value = serde_json::from_str(&answer.recv().unwrap()).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedPermissions"], rules);

        let answer = send(&mut claude, &format!("ask?{DESKTOP}"), hook("PermissionRequest", json!({ "tool_name": "Bash" })));
        assert_eq!(only(&claude).ask.unwrap().options, ["Allow once", "Deny"]);
        let (_, outcome) = claude.answer("s1", 1, Instant::now());
        assert_eq!(outcome, Some(Outcome::new(false, "Denied", "Claude will try another way")));
        let reply: Value = serde_json::from_str(&answer.recv().unwrap()).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["decision"]["behavior"], "deny");
    }

    #[test]
    fn a_cli_prompt_is_held_and_answered_like_a_desktop_one() {
        let mut claude = Claude::default();
        let answer = send(&mut claude, &format!("ask?{CLI}"), question());
        assert_eq!(only(&claude).ask.unwrap().options, ["Ship it", "Wait"]);
        claude.answer("s1", 1, Instant::now());
        let reply: Value = serde_json::from_str(&answer.recv().unwrap()).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]["Ship tonight?"], "Wait");
    }

    #[test]
    fn a_routine_prompt_is_not_held() {
        let mut claude = Claude::default();
        let answer = send(&mut claude, "ask?entry=cli&host=&attended=0&pid=", question());
        assert!(answer.recv().is_err(), "nobody watches a routine, so the reply is dropped at once");
        assert!(only(&claude).ask.unwrap().options.is_empty());
    }

    fn restarted(claude: &Claude) -> Claude {
        let mut fresh = Claude::default();
        fresh.restore(&claude.save(Instant::now()), Instant::now());
        fresh
    }

    #[test]
    fn a_finished_session_survives_a_restart() {
        let mut claude = Claude::default();
        let live = format!("event?{DESKTOP}{}", std::process::id());
        send(&mut claude, &live, hook("UserPromptSubmit", json!({})));
        let items = json!([{ "content": "Write the fix", "status": "in_progress" }]);
        send(&mut claude, &live, hook("PostToolUse", json!({ "tool_name": PLAN_TOOL, "tool_input": { "items": items } })));
        send(&mut claude, &live, hook("Stop", json!({})));
        let mut unknown_pid = hook("Stop", json!({}));
        unknown_pid["session_id"] = json!("s2");
        event(&mut claude, unknown_pid);

        let mut claude = restarted(&claude);
        let item = only(&claude);
        assert_eq!(item.source, "Desktop");
        assert_eq!(texts(&item), ["match-defense", "done in 0s"]);
        send(&mut claude, &live, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(only(&claude).activity.as_deref(), Some("1/1 \u{b7} Write the fix"));
    }

    #[test]
    fn a_working_session_keeps_its_start_across_a_restart() {
        let path = std::env::temp_dir().join(format!("smart-dock-resumed-turn-{}.jsonl", std::process::id()));
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
        std::fs::write(&path, format!("{result}\n")).unwrap();
        let live = format!("event?{DESKTOP}{}", std::process::id());
        let start = Instant::now();
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        let at = |claude: &mut Claude, seconds: u64, body: Value| {
            let (reply, _answer) = inbox::reply();
            claude.receive(&live, body.to_string().as_bytes(), reply, after(seconds));
        };
        let detail = |claude: &Claude, seconds: u64| texts(&claude.items(after(seconds)).remove(0))[1].clone();
        let mut claude = Claude::default();
        at(&mut claude, 0, hook("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() })));
        let saved = claude.save(after(600));
        let restart = || {
            let mut fresh = Claude::default();
            fresh.restore(&saved, after(600));
            fresh
        };

        let mut back = restart();
        assert!(!back.items(after(605)).iter().any(|item| item.busy), "it waits for a sign of life before it says working");
        at(&mut back, 630, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(detail(&back, 690), "working 11m", "the turn began before the dock restarted");
        let mut again = Claude::default();
        again.restore(&back.save(after(700)), after(700));
        at(&mut again, 730, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(detail(&again, 750), "working 12m", "and it survives a second restart");

        let mut back = restart();
        at(&mut back, 690, hook("Stop", json!({})));
        assert!(detail(&back, 691).starts_with("done in 11m"), "a turn that ends with no tool after the restart knows how long it took");

        let mut back = restart();
        at(&mut back, 630, hook("UserPromptSubmit", json!({})));
        assert_eq!(detail(&back, 690), "working 1m", "a prompt to a session not seen working is a new turn");

        let typed = r#"{"type":"user","message":{"content":"now the other bug"}}"#;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, format!("{result}\n{typed}\n").as_bytes()).unwrap();
        drop(file);
        let mut back = restart();
        at(&mut back, 630, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(detail(&back, 690), "working 1m", "a prompt typed while the dock was closed began a new turn");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn only_a_typed_prompt_or_an_interrupt_begins_a_new_turn() {
        let row = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        assert!(begins(&row(r#"{"type":"user","message":{"content":"hello"}}"#)));
        assert!(begins(&row(r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#)));
        assert!(!begins(&row(r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#)));
        assert!(!begins(&row(r#"{"type":"user","isMeta":true,"message":{"content":"a reminder"}}"#)));
        assert!(!begins(&row(r#"{"type":"user","isCompactSummary":true,"message":{"content":"a summary"}}"#)));
        assert!(!begins(&row(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hi"}]}}"#)));
        assert!(turned("no such transcript.jsonl", 0), "with nothing to read the count starts over");
    }

    #[test]
    fn a_waiting_permission_survives_a_restart() {
        let mut claude = Claude::default();
        let body = hook("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build" } }));
        let _held = send(&mut claude, &format!("ask?{DESKTOP}{}", std::process::id()), body);
        let item = only(&restarted(&claude));
        assert_eq!(item.status.tone, Tone::Attention);
        assert!(item.ask.is_none(), "a prompt's tool input is never written to disk");
    }

    #[test]
    fn a_session_whose_process_ended_is_not_restored() {
        let mut claude = Claude::default();
        send(&mut claude, &format!("event?{DESKTOP}{}", u32::MAX), hook("Stop", json!({})));
        assert!(restarted(&claude).sessions.is_empty());
    }

    #[test]
    fn a_closing_question_waits_for_you_until_you_answer() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Both fixes work.\n\n**Commit both fixes to `main`?**\n" })));
        let item = only(&claude);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(texts(&item), ["match-defense", WAITING]);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Commit both fixes to `main`?"));
        assert!(item.ask.unwrap().options.is_empty(), "there is nothing to press: you answer in the session");
        let later = claude.items(Instant::now() + KEPT + Duration::from_secs(60));
        assert_eq!(later[0].status.tone, Tone::Attention, "a question does not expire like a finished turn");
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        assert_eq!(only(&claude).status.tone, Tone::Calm);
    }

    #[test]
    fn a_desktop_wrap_up_question_waits_for_you() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let wrap = json!({ "recap": "Nothing pushed yet.", "ask": "Push both commits", "actions": [{ "label": "Push both" }] });
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": WRAP_TOOL, "tool_input": wrap })));
        assert!(only(&claude).busy, "still working until the turn ends");
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "I haven't pushed yet." })));
        let item = only(&claude);
        assert_eq!(texts(&item), ["match-defense", WAITING]);
        assert_eq!(item.ask.unwrap().text, "Push both commits");
    }

    #[test]
    fn a_wrap_up_offers_its_actions_and_a_pick_copies_the_answer_and_opens_the_session() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let wrap = json!({ "ask": "Push both commits?", "actions": [{ "label": " Push both " }, { "label": "" }, { "label": "Wait" }] });
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": WRAP_TOOL, "tool_input": wrap })));
        event(&mut claude, hook("Stop", json!({})));
        let ask = only(&claude).ask.expect("the question shows");
        assert_eq!(ask.options, ["Push both", "Wait"]);
        assert!(!ask.held, "nothing waits on the dock, so the card may close");
        assert!(ask.hint.is_some(), "the card says what a press does");
        let open = Action::Open("claude://code/continue?session=local_test".into());
        let (action, outcome) = claude.answer("s1", 1, Instant::now());
        assert_eq!(action, Action::Copy("Wait".into(), Box::new(open)));
        assert_eq!(outcome.map(|o| o.title), Some("Wait".into()), "the card confirms the pick");
        let item = only(&claude);
        assert!(item.ask.is_none(), "a picked answer stops asking");
        assert_ne!(item.status.tone, Tone::Attention);
    }

    #[test]
    fn the_desktop_answer_box_gives_the_closing_question_its_buttons() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Commit the hover fix to `main`?" })));
        assert!(only(&claude).ask.unwrap().options.is_empty(), "the app has not drawn its buttons yet");
        let answer = json!({ "session_id": "s1", "ask": "Commit the hover fix to main?",
            "actions": [{ "action": "commit" }, { "action": "archive" }, { "label": "Not yet" }] });
        send(&mut claude, "box", answer);
        let ask = only(&claude).ask.expect("the question shows");
        assert_eq!(ask.text, "Commit the hover fix to main?");
        assert_eq!(ask.options, ["Commit changes", "Not yet"], "the app's own labels; archiving is not a reply");
        let open = Box::new(Action::Open("claude://code/continue?session=local_test".into()));
        let says = "Commit the working tree changes with a sensible message.";
        assert_eq!(claude.answer("s1", 0, Instant::now()).0, Action::Copy(says.into(), open));
    }

    #[test]
    fn an_answer_box_is_ignored_while_the_session_works() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        send(&mut claude, "box", json!({ "session_id": "s1", "ask": "Push it?", "actions": [{ "label": "Push" }] }));
        send(&mut claude, "box", json!({ "session_id": "nobody", "ask": "Push it?", "actions": [{ "label": "Push" }] }));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Done." })));
        let item = only(&claude);
        assert!(item.ask.is_none(), "a box from before this turn ended never shows");
        assert_ne!(item.status.tone, Tone::Attention);
    }

    #[test]
    fn the_card_shows_usage_under_the_sessions() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        assert_eq!(claude.sections(Instant::now()).len(), 1, "no usage known yet, no meters");
        let body = json!({ "session_id": "s1",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 },
                             "seven_day": { "used_percentage": 84.0, "resets_at": 4102444800u64 } } });
        send(&mut claude, &format!("status?{DESKTOP}"), body);
        let sections = claude.sections(Instant::now());
        assert!(matches!(&sections[0], Section::Rows(rows) if rows.len() == 1));
        let Section::Meters(meters) = &sections[1] else {
            panic!("usage comes second, as meters");
        };
        let shown: Vec<(&str, &str)> = meters.iter().map(|m| (m.label.as_str(), m.value.as_str())).collect();
        assert_eq!(shown, [("5-hour", "62%"), ("Weekly", "84%")]);
        assert!(meters[1].used > 0.8 && meters[1].note.starts_with("resets "));
    }

    #[test]
    fn a_turn_that_asks_nothing_is_done() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        let wrap = json!({ "recap": "Committed 905fcc8." });
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": WRAP_TOOL, "tool_input": wrap })));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Did it work? Yes: all 52 tests pass." })));
        assert_eq!(only(&claude).status.tone, Tone::Success);
    }

    #[test]
    fn a_new_turn_without_a_prompt_clears_the_question() {
        let mut claude = Claude::default();
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Ship it?" })));
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read" })));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Shipped." })));
        assert_eq!(only(&claude).status.tone, Tone::Success);
    }

    #[test]
    fn a_waiting_question_survives_a_restart() {
        let mut claude = Claude::default();
        let live = format!("event?{DESKTOP}{}", std::process::id());
        send(&mut claude, &live, hook("Stop", json!({ "last_assistant_message": "Ship it?" })));
        let item = only(&restarted(&claude));
        assert_eq!(texts(&item), ["match-defense", WAITING]);
        assert!(item.ask.is_none(), "the question's text is never written to disk");
    }

    #[test]
    fn the_status_line_reports_usage() {
        let mut claude = Claude::default();
        let body = json!({ "session_id": "s1", "model": { "display_name": "Opus" },
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 },
                             "seven_day": { "used_percentage": 41.0, "resets_at": 4102444800u64 } } });
        let line = send(&mut claude, &format!("status?{DESKTOP}"), body).recv().unwrap();
        assert!(line.starts_with("Opus \u{b7} 5h 62% until "), "{line}");
        assert!(line.ends_with("7d 41%"), "{line}");
    }

    #[test]
    fn idle_limits_setting_hides_or_shows_usage_when_idle() {
        let mut claude = Claude::default();
        let body = json!({ "session_id": "s1",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 } } });
        let _ = send(&mut claude, &format!("status?{DESKTOP}"), body).recv().unwrap();
        assert!(claude.idle(Instant::now()).parts.iter().any(|p| matches!(p, Part::Usage(_))));
        claude.set("idle_limits", &json!(false)).unwrap();
        assert!(!claude.idle(Instant::now()).parts.iter().any(|p| matches!(p, Part::Usage(_))));
        let back = restarted(&claude);
        assert!(back.five_hour.is_some(), "unexpired rate limits survive restart");
    }
}
