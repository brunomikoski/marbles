use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::integrations::agent::{
    folder, running, short, text, Agents, Choice, Data, Mark, Prompt, Question, Session, Step, Tool, Window, BACKGROUND, ROUTINE,
};
use crate::setup::{self, Saved, Setup};
use crate::status::{Action, Outcome};

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/claude.path"), Rule::NonZero));
const ROUTINE_MARK: &str = "<scheduled-task";
const ORANGE: Rgba = Rgba(0.851, 0.467, 0.341, 1.0);
const ASKING_TOOLS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
const ASKING_NOTICES: [&str; 4] = ["permission_prompt", "elicitation_dialog", "elicitation_url_dialog", "agent_needs_input"];
const ANSWERED_NOTICES: [&str; 2] = ["elicitation_complete", "elicitation_response"];
const QUESTION_TOOL: &str = "AskUserQuestion";
const PLAN_TOOL: &str = "mcp__ccd_turn__update_plan";
const WRAP_TOOL: &str = "mcp__ccd_turn__wrap_up";
const TODO_TOOL: &str = "TodoWrite";
const MONITOR_TOOL: &str = "Monitor";
const HALT_TOOL: &str = "TaskStop";
const NOTICE: &str = "<task-notification>";
const TITLE_MARK: &[u8] = b"\"type\":\"custom-title\"";
const TITLE_REACH: [u64; 3] = [64 << 10, 1 << 20, 4 << 20];
const INTERRUPT_MARK: &str = "[Request interrupted by user";
const CHOICE_LIMIT: usize = 4;
const FIVE_HOURS: u64 = 300;
const SEVEN_DAYS: u64 = 10080;

pub type Claude = Agents<Hooks>;

pub struct Hooks;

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
            Origin::Routine => ROUTINE,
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
pub struct Host {
    id: String,
    title_path: String,
    title_scanned: u64,
    title_depth: u64,
}

impl Data for Host {
    fn save(&self) -> Value {
        json!({ "host": self.id })
    }

    fn restore(saved: &Value) -> Self {
        Host { id: text(saved, "host").to_string(), ..Host::default() }
    }
}

enum Response {
    Allow,
    Always,
    Deny,
    Answered,
}

impl Response {
    fn label(&self) -> &'static str {
        match self {
            Response::Allow => "Allow once",
            Response::Always => "Always allow",
            Response::Deny => "Deny",
            Response::Answered => "Send",
        }
    }
}

impl Tool for Hooks {
    type Data = Host;
    const ID: &'static str = "claude";
    const TITLE: &'static str = "Claude Code";
    const SUMMARY: &'static str = "Sessions, prompts and usage limits";
    const APPS: &'static [&'static str] = &["claude.exe"];
    const SOURCES: &'static [&'static str] = &["CLI", "Desktop", ROUTINE];
    const INK: Rgba = ORANGE;
    const NEEDS_PID: bool = true;
    const CHAT: &'static str = "Claude Desktop";

    fn logo() -> Arc<Icon> {
        LOGO.clone()
    }

    fn hear(claude: &mut Claude, route: &str, query: &str, input: &Value, reply: Reply, now: Instant) {
        let meta = Meta::parse(query);
        match route {
            "event" => hook(claude, input, &meta, now),
            "status" => reply.send(status_line(claude, input, &meta)),
            "ask" => ask(claude, input, &meta, reply),
            "box" => boxed(claude, input),
            "looked" => looked(claude, input),
            "routine" => scheduled(claude, input),
            "usage" => desktop_usage(claude, input),
            _ => {}
        }
    }

    fn open(_: &str, session: &Session<Self>) -> Action {
        if !session.data.id.is_empty() {
            return Action::Open(format!("claude://code/continue?session={}", session.data.id));
        }
        if session.pid != 0 {
            return Action::Focus(session.pid);
        }
        Action::None
    }

    fn sends(session: &Session<Self>) -> bool {
        !session.data.id.is_empty()
    }

    fn decide(prompt: &Prompt, index: usize) -> Option<(Value, Outcome)> {
        prompt.reply.as_ref()?;
        let response = match prompt.tool.as_str() {
            QUESTION_TOOL => Response::Answered,
            tool => responses(tool, &prompt.extra).into_iter().nth(index)?,
        };
        Some((decision(prompt, &response), outcome(prompt, &response)))
    }

    fn turned(transcript: &str, seen: u64) -> bool {
        turned(transcript, seen)
    }

    fn hooked(dir: &Path, port: u16) -> Option<bool> {
        Some(!setup::missing(dir, port))
    }

    fn hook(dir: &Path, port: u16) -> Result<String, String> {
        let ran = setup::claude(dir, port);
        note!("claude setup from the card: {}", ran.lines().join(" "));
        let Setup::Ran { hooks, .. } = ran else {
            return Err(ran.lines().join(" "));
        };
        match hooks? {
            (Saved::Backed(backup), _) => Ok(format!("Backup saved as {backup}")),
            (Saved::Fresh, _) => Ok("Your sessions show here from now on".into()),
            (Saved::Already, _) => Ok("It was already connected".into()),
        }
    }

    fn chat_hooked(dir: &Path, port: u16) -> Option<bool> {
        Some(!setup::desktop_missing(dir, port))
    }

    fn hook_chat(dir: &Path, port: u16) -> Result<String, String> {
        let saved = setup::desktop(dir, port);
        note!("claude desktop setup from the card: {saved:?}");
        match saved? {
            Saved::Already => Ok("It was already connected".into()),
            _ => Ok("Quit Claude by the clock, then reopen it".into()),
        }
    }

    fn unhook(dir: &Path, port: u16) -> Result<String, String> {
        let (saved, unskilled) = setup::claude_disconnect(dir, port)?;
        Ok(format!("{saved:?}, skill removed: {unskilled}"))
    }

    fn unhook_chat(dir: &Path, _: u16) -> Result<String, String> {
        Ok(format!("{:?}", setup::desktop_disconnect(dir)?))
    }
}

fn learn(session: &mut Session<Hooks>, input: &Value, meta: &Meta) {
    if let Some(cwd) = input["cwd"].as_str() {
        session.folder(cwd);
    }
    if let Some(path) = input["transcript_path"].as_str() {
        session.transcript = path.to_string();
    }
    if meta.origin() != Origin::Unknown && !session.routine() {
        session.source = meta.origin().tag();
    }
    if !meta.host.is_empty() {
        session.data.id = meta.host.clone();
    }
    if meta.pid != 0 {
        session.pid = meta.pid;
    }
}

fn titled(session: &mut Session<Hooks>, reaches: &[u64]) {
    if session.transcript.is_empty() {
        return;
    }
    if session.data.title_path != session.transcript {
        session.data.title_path = session.transcript.clone();
        session.data.title_scanned = 0;
        session.data.title_depth = 0;
    }
    let Some(&max_reach) = reaches.last() else {
        return;
    };
    let Ok(mut file) = File::open(&session.transcript) else {
        return;
    };
    let Ok(size) = file.metadata().map(|m| m.len()) else {
        return;
    };
    if size < session.data.title_scanned {
        session.data.title_scanned = 0;
        session.data.title_depth = 0;
    }
    if size == session.data.title_scanned && max_reach <= session.data.title_depth {
        return;
    }
    let title = if session.data.title_scanned > 0 && max_reach <= session.data.title_depth {
        let start = session.data.title_scanned.saturating_sub(4096);
        scan_title(&mut file, size, start, size)
    } else {
        scan_reaches(&mut file, size, reaches)
    };
    session.data.title_scanned = size;
    session.data.title_depth = session.data.title_depth.max(max_reach);
    if let Some(title) = title {
        session.title = title;
    }
}

fn follow(session: &mut Session<Hooks>, tool: &str, input: &Value) {
    match tool {
        PLAN_TOOL => {
            if let Some(items) = input["items"].as_array() {
                session.set_plan(
                    items.iter().map(|i| Step { text: text(i, "content").to_string(), mark: Mark::named(text(i, "status")) }).collect(),
                );
            }
            let plan = &mut session.plan;
            if input["advance"].as_bool() == Some(true) {
                let active = plan.iter().position(|s| s.mark == Mark::Active);
                if let Some(i) = active {
                    plan[i].mark = Mark::Done;
                }
                let from = active.map_or(0, |i| i + 1);
                if let Some(next) = plan.iter_mut().skip(from).find(|s| s.mark == Mark::Waiting) {
                    next.mark = Mark::Active;
                }
            }
            for n in input["done"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                if let Some(step) = plan.get_mut((n as usize).wrapping_sub(1)) {
                    step.mark = Mark::Done;
                }
            }
            if let Some(n) = input["start"].as_u64() {
                for step in plan.iter_mut().filter(|s| s.mark == Mark::Active) {
                    step.mark = Mark::Waiting;
                }
                if let Some(step) = plan.get_mut((n as usize).wrapping_sub(1)) {
                    step.mark = Mark::Active;
                }
            }
        }
        TODO_TOOL => {
            let Some(todos) = input["todos"].as_array() else {
                return;
            };
            let steps = todos
                .iter()
                .map(|t| {
                    let mark = Mark::named(text(t, "status"));
                    let label = match (mark, text(t, "activeForm")) {
                        (Mark::Active, active) if !active.is_empty() => active,
                        _ => text(t, "content"),
                    };
                    Step { text: label.to_string(), mark }
                })
                .collect();
            session.set_plan(steps);
        }
        _ => {}
    }
}

fn wrap(session: &mut Session<Hooks>, wrap: &Value) {
    let question = wrap["ask"].as_str().map(str::trim).filter(|a| !a.is_empty()).map(str::to_string);
    session.wrap(question, choices(&wrap["actions"]));
}

fn hook(claude: &mut Claude, event: &Value, meta: &Meta, now: Instant) {
    let name = text(event, "hook_event_name");
    let Some(id) = event["session_id"].as_str() else {
        return;
    };
    if name == "SessionEnd" {
        // Claude Code waits for SessionEnd hooks but drops a pending async Stop hook as a headless run shuts down,
        // and a hook run by PowerShell starts too slowly to beat it.
        if let Some(session) = claude.sessions.get_mut(id).filter(|session| session.routine() && session.working()) {
            land(session);
            session.finish(now, None);
        }
        if !claude.sessions.get(id).is_some_and(Session::ran) {
            claude.sessions.remove(id);
        }
        note!("claude {name} {}", short(id));
        return;
    }
    let agent = text(event, "agent_id");
    let tool = text(event, "tool_name");
    let input = &event["tool_input"];
    let fresh = !claude.sessions.contains_key(id);
    let session = claude.session(id);
    learn(session, event, meta);
    if name == "UserPromptSubmit" && text(event, "prompt").trim_start().starts_with(ROUTINE_MARK) {
        session.source = ROUTINE;
    }
    if fresh || matches!(name, "SessionStart" | "UserPromptSubmit" | "Stop") {
        titled(session, &TITLE_REACH);
    } else if session.title.is_empty() {
        titled(session, &TITLE_REACH[..1]);
    }
    let joins = name == "UserPromptSubmit" && session.working() && !interrupted(&session.transcript);
    match name {
        "UserPromptSubmit" if joins => session.nudge(),
        "UserPromptSubmit" => session.turn(now),
        "PreToolUse" => {
            let aside = !agent.is_empty() && session.jobs().any(|job| job == agent);
            if !aside {
                session.busy(now);
            }
            if let Some(doing) = current(tool, input).filter(|_| !aside) {
                session.doing = Some(doing);
            }
            if tool == WRAP_TOOL {
                wrap(session, input);
            }
            if tool == QUESTION_TOOL && session.pending.is_none() {
                session.pending = Some(prompt(agent, tool, input, Value::Null, None));
            }
            if ASKING_TOOLS.contains(&tool) {
                session.asking.insert(agent.to_string());
            }
        }
        "PostToolUse" => {
            follow(session, tool, input);
            behind(session, tool, input, &event["tool_response"], now);
            session.answered(agent, tool);
        }
        "PostToolUseFailure" => session.answered(agent, tool),
        "PermissionRequest" => {
            session.asking.insert(agent.to_string());
        }
        "Notification" => {
            let kind = text(event, "notification_type");
            if ASKING_NOTICES.contains(&kind) {
                session.asking.insert(agent.to_string());
            } else if ANSWERED_NOTICES.contains(&kind) {
                session.asking.remove(agent);
            }
        }
        "Stop" => {
            land(session);
            session.finish(now, Some(text(event, "last_assistant_message")));
        }
        "StopFailure" => session.stop((text(event, "error") != "rate_limit").then_some("failed")),
        _ => {}
    }
    let summary = format!(
        "{} {} pid={} asking={} waiting={}",
        session.project,
        session.source,
        session.pid,
        session.asking.len(),
        session.question.is_some()
    );
    match (name, text(event, "error")) {
        ("Stop", _) => claude.limited = false,
        ("StopFailure", "rate_limit") => claude.limited = true,
        _ => {}
    }
    note!("claude {name} {} {summary}", short(id));
}

fn ask(claude: &mut Claude, input: &Value, meta: &Meta, reply: Reply) {
    let Some(id) = input["session_id"].as_str() else {
        return;
    };
    let session = claude.session(id);
    learn(session, input, meta);
    let agent = text(input, "agent_id");
    let tool = text(input, "tool_name");
    let hold = [Origin::Desktop.tag(), Origin::Cli.tag()].contains(&session.source);
    note!("claude ask {} {tool} hold={hold}", short(id));
    session.prompt(prompt(agent, tool, &input["tool_input"], input["permission_suggestions"].clone(), hold.then_some(reply)));
}

fn scheduled(claude: &mut Claude, run: &Value) {
    let Some(id) = run["session_id"].as_str() else {
        return;
    };
    let session = claude.session(id);
    session.source = ROUTINE;
    if let Some(host) = run["host"].as_str().filter(|host| !host.is_empty()) {
        session.data.id = host.to_string();
    }
    note!("claude routine {} {}", short(id), text(run, "routine"));
}

fn boxed(claude: &mut Claude, answer: &Value) {
    let Some(id) = answer["session_id"].as_str() else {
        return;
    };
    let Some(session) = claude.sessions.get_mut(id) else {
        return;
    };
    if session.finished.is_none() {
        return;
    }
    wrap(session, answer);
    note!("claude box {} waiting={} choices={}", short(id), session.question.is_some(), session.choices.len());
}

fn looked(claude: &mut Claude, look: &Value) {
    let Some(id) = look["session_id"].as_str() else {
        return;
    };
    let Some(session) = claude.sessions.get_mut(id) else {
        return;
    };
    if session.working() {
        return;
    }
    if session.question.is_none() {
        return;
    }
    session.ask_over();
    note!("claude looked {} in the app: question dropped", short(id));
}

fn desktop_usage(claude: &mut Claude, sample: &Value) {
    let Some(taken) = sample["t"].as_u64().map(|ms| ms / 1000) else {
        return;
    };
    let read = |minutes: u64, key: &str| {
        let used = sample["u"][key].as_f64().filter(|used| used.is_finite())?;
        // Desktop saves no reset time: a window read at `taken` has reset by `taken + minutes` at the latest.
        Some(Window { minutes, used: used.clamp(0.0, 100.0) as f32, resets: taken + minutes * 60 })
    };
    let windows: Vec<Window> =
        [(FIVE_HOURS, "fh"), (SEVEN_DAYS, "sd")].into_iter().filter_map(|(minutes, key)| read(minutes, key)).collect();
    note!("claude desktop usage from {}: {} windows", clock::local_time(taken), windows.len());
    claude.snapshot(taken, windows);
}

fn status_line(claude: &mut Claude, input: &Value, meta: &Meta) -> String {
    if let Some(id) = input["session_id"].as_str() {
        learn(claude.session(id), input, meta);
    }
    let limits = &input["rate_limits"];
    let windows = [(FIVE_HOURS, &limits["five_hour"]), (SEVEN_DAYS, &limits["seven_day"])];
    claude.limits(windows.into_iter().filter_map(|(minutes, value)| Window::read(minutes, value)));
    let mut line = Vec::new();
    if let Some(model) = input["model"]["display_name"].as_str() {
        line.push(model.to_string());
    }
    if let Some(used) = input["context_window"]["used_percentage"].as_f64() {
        line.push(format!("ctx {used:.0}%"));
    }
    if let Some(w) = claude.window(FIVE_HOURS) {
        line.push(format!("5h {:.0}% until {}", w.used, clock::local_time(w.resets)));
    }
    if let Some(w) = claude.window(SEVEN_DAYS) {
        line.push(format!("7d {:.0}%", w.used));
    }
    line.join(" \u{b7} ")
}

fn questions(input: &Value) -> Vec<Question> {
    let asked = input["questions"].as_array().into_iter().flatten();
    asked
        .map(|q| Question {
            text: text(q, "question").to_string(),
            options: q["options"].as_array().into_iter().flatten().filter_map(|o| o["label"].as_str()).map(str::to_string).collect(),
            multi: q["multiSelect"].as_bool().unwrap_or(false),
        })
        .collect()
}

fn prompt(agent: &str, tool: &str, input: &Value, suggestions: Value, reply: Option<Reply>) -> Prompt {
    if tool == QUESTION_TOOL {
        let questions = questions(input);
        let text = questions.first().map(|q| q.text.clone()).unwrap_or_default();
        return Prompt {
            agent: agent.to_string(),
            tool: tool.to_string(),
            text,
            input: input.clone(),
            reply,
            questions,
            ..Prompt::default()
        };
    }
    let (text, code) = describe(tool, input);
    Prompt {
        agent: agent.to_string(),
        tool: tool.to_string(),
        text,
        code: Some(code).filter(|code| !code.is_empty()),
        options: responses(tool, &suggestions).iter().map(|r| r.label().to_string()).collect(),
        input: input.clone(),
        extra: suggestions,
        reply,
        ..Prompt::default()
    }
}

fn responses(tool: &str, suggestions: &Value) -> Vec<Response> {
    if tool == QUESTION_TOOL {
        return Vec::new();
    }
    let mut list = vec![Response::Allow];
    if suggestions.as_array().is_some_and(|s| !s.is_empty()) {
        list.push(Response::Always);
    }
    list.push(Response::Deny);
    list
}

fn decision(prompt: &Prompt, response: &Response) -> Value {
    let decision = match response {
        Response::Allow => json!({ "behavior": "allow" }),
        Response::Always => json!({ "behavior": "allow", "updatedPermissions": prompt.extra }),
        Response::Deny => json!({ "behavior": "deny", "message": "Denied from Marbles on the taskbar." }),
        Response::Answered => {
            let answers: Map<String, Value> =
                prompt.questions.iter().zip(&prompt.answers).map(|(q, picks)| (q.text.clone(), Value::String(picks.join(", ")))).collect();
            let mut input = prompt.input.clone();
            input["answers"] = Value::Object(answers);
            json!({ "behavior": "allow", "updatedInput": input })
        }
    };
    json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } })
}

fn outcome(prompt: &Prompt, response: &Response) -> Outcome {
    let doing = current(&prompt.tool, &prompt.input).unwrap_or_else(|| "Claude carries on".into());
    match response {
        Response::Allow => Outcome::new(true, "Allowed", &doing),
        Response::Always => Outcome::new(true, "Always allowed", &doing),
        Response::Deny => Outcome::new(false, "Denied", "Claude will try another way"),
        Response::Answered => Outcome::new(true, &answered(&prompt.answers), "Sent to Claude"),
    }
}

fn answered(answers: &[Vec<String>]) -> String {
    match answers {
        [one] if one.is_empty() => "Nothing picked".into(),
        [one] => one.join(", "),
        many => format!("{} answers", many.len()),
    }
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

fn describe(tool: &str, input: &Value) -> (String, String) {
    let field = |key: &str| input[key].as_str().unwrap_or("").to_string();
    let (verb, detail) = match tool {
        "Bash" | "PowerShell" => ("run", field("command")),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => ("edit", folder(&field("file_path"))),
        "Read" => ("read", folder(&field("file_path"))),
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
            about if about.is_empty() => return running(&field("command")),
            about => about,
        },
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => format!("Editing {}", folder(&field("file_path"))),
        "Read" => format!("Reading {}", folder(&field("file_path"))),
        "Grep" | "Glob" => format!("Searching for {}", field("pattern")),
        "WebFetch" => format!("Reading {}", field("url")),
        "WebSearch" => format!("Searching the web for {}", field("query")),
        "Agent" | "Task" => format!("Agent: {}", field("description")),
        MONITOR_TOOL => format!("Watching {}", field("description")),
        "Skill" => format!("Using {}", field("skill")),
        _ => return None,
    };
    Some(doing)
}

fn behind(session: &mut Session<Hooks>, tool: &str, input: &Value, response: &Value, now: Instant) {
    if tool == HALT_TOOL {
        session.landed(text(input, "task_id"));
        return;
    }
    let launched = response["agentId"].as_str().filter(|_| response["status"] == "async_launched");
    let watched = response["taskId"].as_str().filter(|_| tool == MONITOR_TOOL);
    let Some(id) = response["backgroundTaskId"].as_str().or(launched).or(watched) else {
        return;
    };
    let limit = response["timeoutMs"].as_u64().filter(|ms| *ms > 0).map_or(BACKGROUND, Duration::from_millis);
    session.background(id, &current(tool, input).unwrap_or_default(), now, limit);
}

fn land(session: &mut Session<Hooks>) {
    if session.jobs().next().is_none() {
        return;
    }
    let Some(bytes) = tail(&session.transcript, |size| Some(size.saturating_sub(TITLE_REACH[2]))) else {
        return;
    };
    for id in ended(&String::from_utf8_lossy(&bytes)) {
        session.landed(&id);
    }
}

fn ended(transcript: &str) -> Vec<String> {
    let notices = transcript.split(NOTICE).skip(1).filter_map(|notice| notice.split("</task-notification>").next());
    let done = notices.filter(|notice| between(notice, "<status>", "</status>").is_some_and(|status| status != "running"));
    done.filter_map(|notice| between(notice, "<task-id>", "</task-id>")).map(str::to_string).collect()
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    let (inside, _) = rest.split_once(close)?;
    Some(inside)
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

#[cfg(test)]
fn read_title(path: &str, reaches: &[u64]) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    scan_reaches(&mut file, size, reaches)
}

fn scan_reaches(file: &mut File, size: u64, reaches: &[u64]) -> Option<String> {
    let mut end = size;
    for &reach in reaches {
        let start = size.saturating_sub(reach);
        if start < end {
            let chunk_end = (end + 1024).min(size);
            if let Some(found) = scan_title(file, size, start, chunk_end) {
                return Some(found);
            }
            end = start;
        }
        if start == 0 {
            break;
        }
    }
    None
}

fn scan_title(file: &mut File, size: u64, start: u64, end: u64) -> Option<String> {
    let len = end.checked_sub(start)? as usize;
    if len == 0 {
        return None;
    }
    let mut buffer = vec![0; len];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut buffer).ok()?;
    let mut at = buffer.len();
    while let Some(pos) = buffer[..at].windows(TITLE_MARK.len()).rposition(|w| w == TITLE_MARK) {
        let line_start = match buffer[..pos].iter().rposition(|&b| b == b'\n') {
            Some(i) => i + 1,
            None if start == 0 => 0,
            None => {
                at = pos;
                continue;
            }
        };
        let line_end =
            buffer[pos..].iter().position(|&b| b == b'\n').map_or_else(|| (end == size).then_some(buffer.len()), |i| Some(pos + i));
        if let Some(line_end) = line_end {
            if let Ok(line) = serde_json::from_slice::<Value>(&buffer[line_start..line_end]) {
                if let Some(title) = line["customTitle"].as_str().filter(|t| !t.trim().is_empty()) {
                    return Some(title.to_string());
                }
            }
        }
        at = pos;
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;
    use std::time::Duration;

    use super::*;
    use crate::inbox;
    use crate::integrations::agent::{FOLLOW_UP, KEPT, ROUTINE_ICON};
    use crate::status::{Glyph, Integration, Item, Part, Section, Tone};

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

    fn routine_prompt() -> Value {
        hook("UserPromptSubmit", json!({ "prompt": "<scheduled-task name=\"dream\" file=\"C:/x/dream/SKILL.md\">\nDream." }))
    }

    fn routine_icon(item: &Item) -> bool {
        matches!(&item.status.parts[0], Part::Glyph(Glyph::Icon(icon), _) if Arc::ptr_eq(icon, &*ROUTINE_ICON))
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
    fn a_routine_whose_stop_never_came_shows_it_ran_once_the_session_ends() {
        let mut claude = Claude::default();
        event(&mut claude, routine_prompt());
        event(&mut claude, hook("SessionEnd", json!({})));
        let item = only(&claude);
        assert!(texts(&item)[1].starts_with("ran "), "{:?}", texts(&item));
    }

    #[test]
    fn a_ran_routine_stays_until_clicked() {
        let mut claude = Claude::default();
        event(&mut claude, routine_prompt());
        event(&mut claude, hook("Stop", json!({})));
        let later = Instant::now() + Duration::from_secs(86400);
        assert_eq!(claude.items(later).len(), 1);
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
    fn a_prompt_that_joins_a_running_turn_keeps_its_timer_and_plan() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("joined-prompt.jsonl");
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
        let began = |claude: &Claude| claude.sessions["s1"].prompted.map(|at| at.duration_since(start).as_secs());
        assert_eq!(began(&claude), Some(0), "a nudge or a queued message is the same turn");
        assert_eq!(claude.sessions["s1"].plan.len(), 1, "and the same plan");

        let stopped = r#"{"type":"user","message":{"content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, format!("{stopped}\n").as_bytes()).unwrap();
        drop(file);
        at(&mut claude, 900, prompt);
        assert_eq!(began(&claude), Some(900), "after Esc the next prompt is a new turn");
        assert!(claude.sessions["s1"].plan.is_empty());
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
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("title.jsonl");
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
        std::fs::remove_file(&path).unwrap();
        assert_eq!(read_title(&path.to_string_lossy(), &TITLE_REACH), None);
    }

    #[test]
    fn a_title_written_after_the_first_prompt_shows_at_the_next_tool() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("late-title.jsonl");
        std::fs::write(&path, "{\"type\":\"user\",\"message\":{\"content\":\"hello\"}}\n").unwrap();
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({ "transcript_path": path.to_string_lossy() })));
        assert_eq!(only(&claude).name, "match-defense");
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, b"{\"type\":\"custom-title\",\"customTitle\":\"Tower balance pass\"}\n").unwrap();
        drop(file);
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(only(&claude).name, "Tower balance pass");
        std::fs::write(&path, "{\"type\":\"custom-title\",\"customTitle\":\"Fresh rewrite\"}\n").unwrap();
        event(&mut claude, hook("UserPromptSubmit", json!({ "prompt": "next" })));
        assert_eq!(only(&claude).name, "Fresh rewrite", "shrinking or rewriting the transcript resets the scan");
    }

    #[test]
    fn the_folder_name_stays_when_the_shell_changes_directory() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        event(&mut claude, hook("PreToolUse", json!({ "tool_name": "Read", "cwd": "D:/Projects/Personal/match-defense/src" })));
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
    fn several_questions_go_back_together_with_multi_select_picks_joined_by_commas() {
        let mut claude = Claude::default();
        let platforms = json!({ "question": "Which platforms?", "multiSelect": true,
            "options": [{ "label": "Windows" }, { "label": "Mac" }, { "label": "Linux" }] });
        let mut body = question();
        body["tool_input"]["questions"].as_array_mut().unwrap().push(platforms);
        let answer = send(&mut claude, &format!("ask?{DESKTOP}"), body);
        for index in [1, 2, 0, 3] {
            claude.answer("s1", index, Instant::now());
        }
        let reply: Value = serde_json::from_str(&answer.recv().unwrap()).unwrap();
        let input = &reply["hookSpecificOutput"]["decision"]["updatedInput"];
        assert_eq!(input["answers"], json!({ "Ship tonight?": "Wait", "Which platforms?": "Windows, Linux" }));
        assert_eq!(input["questions"].as_array().map(Vec::len), Some(2), "the questions go back as Claude asked them");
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
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("resumed-turn.jsonl");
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
        let minutes = |claude: &Claude, seconds: u64| {
            claude.sessions["s1"].prompted.map(|began| after(seconds).saturating_duration_since(began).as_secs() / 60)
        };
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
        assert_eq!(minutes(&back, 690), Some(11), "the turn began before the dock restarted");
        let mut again = Claude::default();
        again.restore(&back.save(after(700)), after(700));
        at(&mut again, 730, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(minutes(&again, 750), Some(12), "and it survives a second restart");

        let mut back = restart();
        at(&mut back, 690, hook("Stop", json!({})));
        assert!(detail(&back, 691).starts_with("done in 11m"), "a turn that ends with no tool after the restart knows how long it took");

        let mut back = restart();
        at(&mut back, 630, hook("UserPromptSubmit", json!({})));
        assert_eq!(minutes(&back, 690), Some(1), "a prompt to a session not seen working is a new turn");

        let typed = r#"{"type":"user","message":{"content":"now the other bug"}}"#;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, format!("{result}\n{typed}\n").as_bytes()).unwrap();
        drop(file);
        let mut back = restart();
        at(&mut back, 630, hook("PreToolUse", json!({ "tool_name": "Read" })));
        assert_eq!(minutes(&back, 690), Some(1), "a prompt typed while the dock was closed began a new turn");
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
    fn background_work_keeps_the_session_busy_until_its_notice_lands() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("background.jsonl");
        std::fs::write(&path, "").unwrap();
        let live = format!("event?{DESKTOP}{}", std::process::id());
        let transcript = json!({ "transcript_path": path.to_string_lossy() });
        let mut claude = Claude::default();
        send(&mut claude, &live, hook("UserPromptSubmit", transcript));
        let agent = json!({ "tool_name": "Agent", "tool_input": { "description": "Research rivals", "run_in_background": true },
            "tool_response": { "isAsync": true, "status": "async_launched", "agentId": "a1" } });
        send(&mut claude, &live, hook("PostToolUse", agent));
        let monitor = json!({ "tool_name": MONITOR_TOOL, "tool_input": { "description": "the CI run" },
            "tool_response": { "taskId": "m1", "timeoutMs": 600000, "persistent": false } });
        send(&mut claude, &live, hook("PostToolUse", monitor));
        send(&mut claude, &live, hook("Stop", json!({ "last_assistant_message": "I'll check back when they finish." })));
        let item = only(&claude);
        assert!(item.busy, "the marble still works");
        assert_eq!(texts(&item), ["match-defense", "2 in background"]);
        assert_eq!(item.activity.as_deref(), Some("Watching the CI run"));

        send(&mut claude, &live, hook("PreToolUse", json!({ "agent_id": "a1", "tool_name": "Read" })));
        assert_eq!(texts(&only(&claude))[1], "2 in background", "the background agent's own steps don't wake the turn");
        let later = claude.items(Instant::now() + Duration::from_secs(601)).remove(0);
        assert_eq!(texts(&later)[1], "in background", "the Monitor stops at its own limit");
        assert_eq!(texts(&restarted(&claude).items(Instant::now()).remove(0))[1], "2 in background", "and it survives a restart");

        let notice = "<task-notification>\n<task-id>a1</task-id>\n<status>completed</status>\n</task-notification>";
        let row = json!({ "type": "queue-operation", "operation": "enqueue", "content": notice });
        std::fs::write(&path, format!("{row}\n")).unwrap();
        send(&mut claude, &live, hook("PreToolUse", json!({ "tool_name": HALT_TOOL, "tool_input": { "task_id": "m1" } })));
        send(&mut claude, &live, hook("PostToolUse", json!({ "tool_name": HALT_TOOL, "tool_input": { "task_id": "m1" } })));
        send(&mut claude, &live, hook("Stop", json!({ "last_assistant_message": "Both are done." })));
        let item = only(&claude);
        assert!(!item.busy);
        assert_eq!(item.status.tone, Tone::Success);
        assert!(texts(&item)[1].starts_with("done in"), "{:?}", texts(&item));
    }

    #[test]
    fn a_prompt_typed_while_work_runs_in_background_starts_a_new_turn() {
        let start = Instant::now();
        let mut claude = Claude::default();
        let at = |claude: &mut Claude, seconds: u64, body: Value| {
            let (reply, _answer) = inbox::reply();
            claude.receive(&format!("event?{DESKTOP}"), body.to_string().as_bytes(), reply, start + Duration::from_secs(seconds));
        };
        at(&mut claude, 0, hook("UserPromptSubmit", json!({})));
        let build =
            json!({ "tool_name": "Bash", "tool_input": { "command": "cargo build" }, "tool_response": { "backgroundTaskId": "b1" } });
        at(&mut claude, 10, hook("PostToolUse", build));
        at(&mut claude, 20, hook("Stop", json!({})));
        send(&mut claude, "box", json!({ "session_id": "s1", "ask": "Push it?", "actions": [{ "label": "Push" }] }));
        assert_eq!(only(&claude).ask.map(|ask| ask.options), Some(vec!["Push".to_string()]), "a resting turn has ended");
        at(&mut claude, 600, hook("UserPromptSubmit", json!({})));
        let item = claude.items(start + Duration::from_secs(660)).remove(0);
        assert_eq!(texts(&item), ["match-defense", "working 1m"]);
    }

    #[test]
    fn only_a_notice_with_an_end_status_lands_its_work() {
        let transcript = [
            r#"{"type":"queue-operation","content":"<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n</task-notification>"}"#,
            r#"{"type":"user","message":{"content":"<task-notification>\n<task-id>b2</task-id>\n<status>failed</status>\n</task-notification>"}}"#,
            r#"{"type":"attachment","content":"<task-notification>\n<task-id>m1</task-id>\n<event>line</event>\n</task-notification>"}"#,
            r#"{"type":"user","message":{"content":"a <task-notification> arrives when it ends"}}"#,
            r#"{"type":"queue-operation","content":"<task-notification>\n<task-id>m2</task-id>\n<status>running</status>\n</task-notification>"}"#,
        ];
        assert_eq!(ended(&transcript.join("\n")), ["b1", "b2"]);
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
        assert_eq!(texts(&item), ["match-defense", FOLLOW_UP]);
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
        assert_eq!(texts(&item), ["match-defense", FOLLOW_UP]);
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
    fn a_look_in_the_app_while_the_turn_runs_leaves_its_closing_question() {
        let mut claude = Claude::default();
        event(&mut claude, hook("UserPromptSubmit", json!({})));
        send(&mut claude, "looked", json!({ "session_id": "s1", "at": 1 }));
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Commit the hover fix?" })));
        let item = only(&claude);
        assert_eq!(item.status.tone, Tone::Attention);
        assert!(item.ask.is_some(), "a look while it worked did not see the question");
    }

    #[test]
    fn a_late_answer_box_cannot_bring_back_a_dismissed_question() {
        let mut claude = Claude::default();
        event(&mut claude, hook("Stop", json!({ "last_assistant_message": "Ship?" })));
        assert!(claude.dismiss("s1", Instant::now()));
        send(&mut claude, "box", json!({ "session_id": "s1", "ask": "Ship?", "actions": [{ "label": "Ship" }] }));
        assert!(claude.items(Instant::now()).is_empty());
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
    fn a_waiting_question_survives_a_restart_until_its_transcript_moves_on() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("asked.jsonl");
        let asked = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Ship it?"}]}}"#;
        std::fs::write(&path, format!("{asked}\n")).unwrap();
        let mut claude = Claude::default();
        let live = format!("event?{DESKTOP}{}", std::process::id());
        let stop = json!({ "last_assistant_message": "Ship it?", "transcript_path": path.to_string_lossy() });
        send(&mut claude, &live, hook("Stop", stop));
        let item = only(&restarted(&claude));
        assert_eq!(texts(&item), ["match-defense", FOLLOW_UP]);
        assert!(item.ask.is_none(), "the question's text is never written to disk");
        let waiting = |claude: &Claude| claude.items(Instant::now()).iter().any(|item| item.status.tone == Tone::Attention);

        let typed = r#"{"type":"user","message":{"content":"Not now"}}"#;
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::io::Write::write_all(&mut file, format!("{typed}\n").as_bytes()).unwrap();
        drop(file);
        assert!(!waiting(&restarted(&claude)), "an answer typed while the dock missed it ends the wait");

        std::fs::remove_file(&path).unwrap();
        assert!(!waiting(&restarted(&claude)), "a chat whose transcript is gone waits for nothing");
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
    fn usage_shows_when_idle_and_survives_a_restart() {
        let mut claude = Claude::default();
        let body = json!({ "session_id": "s1",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 } } });
        let _ = send(&mut claude, &format!("status?{DESKTOP}"), body).recv().unwrap();
        assert!(claude.idle(Instant::now()).parts.iter().any(|p| matches!(p, Part::Usage(_))));
        let back = restarted(&claude);
        assert!(!back.windows.is_empty(), "unexpired rate limits survive restart");
    }

    fn sample(taken: u64, five: f64, week: f64) -> Value {
        json!({ "t": taken * 1000, "org": "o1", "u": { "fh": five, "sd": week } })
    }

    fn notes(claude: &Claude) -> Vec<String> {
        let meters = claude.sections(Instant::now()).into_iter().find_map(|section| match section {
            Section::Meters(meters) => Some(meters),
            _ => None,
        });
        meters.into_iter().flatten().map(|meter| meter.note).collect()
    }

    #[test]
    fn desktop_usage_shows_when_idle_as_of_its_reading_and_leaves_the_marble_once_old() {
        let now = clock::epoch();
        let mut claude = Claude::default();
        send(&mut claude, "usage", sample(now, 19.0, 36.0));
        let idle = claude.idle(Instant::now());
        assert_eq!(idle.summary(), "Calm [5h \u{b7} 19%]");
        assert!(notes(&claude).iter().all(|note| note.starts_with("as of ")), "{:?}", notes(&claude));
        let mut old = Claude::default();
        send(&mut old, "usage", sample(now - 30 * 60, 19.0, 36.0));
        assert_eq!(old.idle(Instant::now()).summary(), "Calm []", "a reading 30 minutes old leaves the marble");
        assert_eq!(notes(&old).len(), 2, "the card keeps it");
        assert!(notes(&old).iter().all(|note| note.starts_with("as of ")), "{:?}", notes(&old));
        let back = restarted(&old);
        assert_eq!(back.idle(Instant::now()).summary(), "Calm []", "it is still a Desktop reading after a restart");
    }

    #[test]
    fn the_newest_reading_wins_between_the_status_line_and_desktop() {
        let now = clock::epoch();
        let mut claude = Claude::default();
        let body = json!({ "session_id": "s1",
            "rate_limits": { "five_hour": { "used_percentage": 62.0, "resets_at": 4102444800u64 } } });
        let _ = send(&mut claude, &format!("status?{DESKTOP}"), body.clone()).recv().unwrap();
        send(&mut claude, "usage", sample(now - 60, 19.0, 36.0));
        assert_eq!(claude.window(FIVE_HOURS).map(|w| w.used), Some(62.0), "an older Desktop reading waits");
        send(&mut claude, "usage", sample(now + 60, 21.0, 36.0));
        assert_eq!(claude.window(FIVE_HOURS).map(|w| w.used), Some(21.0));
        let _ = send(&mut claude, &format!("status?{DESKTOP}"), body).recv().unwrap();
        assert_eq!(claude.window(FIVE_HOURS).map(|w| w.used), Some(62.0));
        assert!(claude.window(SEVEN_DAYS).is_none(), "the status line replaces the whole Desktop reading");
        assert!(notes(&claude).iter().all(|note| note.starts_with("resets ")), "{:?}", notes(&claude));
    }
}
