use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use serde_json::{json, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::integrations::agent::{folder, running, short, text, Agents, Data, Mark, Prompt, Session, Step, Tool, Window, BACKGROUND};
use crate::process;
use crate::setup::{self, Saved};
use crate::status::Action;
use crate::zone::days_from_civil;

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/antigravity.path"), Rule::NonZero));
const BLUE: Rgba = Rgba(0.420, 0.643, 1.0, 1.0);
const APP: &str = "antigravity.exe";
const LIMIT_REASONS: [&str; 3] = ["MAX_INVOCATIONS", "MAX_FORCED_INVOCATIONS", "MAX_TOKEN_BUDGET_EXCEEDED"];
const FIVE_HOURS: u64 = 300;
const SEVEN_DAYS: u64 = 10080;
const HEAD_READ: usize = 8192;
const TAIL_REACH: [u64; 2] = [64 << 10, 256 << 10];
const ROLE_QUEUE_LIMIT: usize = 16;
const ROOT_DEPTH_LIMIT: usize = 8;
const BACKGROUND_WORK: &str = "background";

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
struct Child {
    role: String,
    doing: Option<String>,
    focus: Option<String>,
}

#[derive(Default)]
pub struct Artifacts {
    folder: String,
    checked_parent: bool,
    own_focus: Option<String>,
    handing_off: bool,
    feedback_prompt: Option<String>,
    children: BTreeMap<String, Child>,
    pending_roles: VecDeque<String>,
}

impl Data for Artifacts {
    fn save(&self) -> Value {
        json!({ "artifacts": self.folder })
    }

    fn restore(saved: &Value) -> Self {
        Artifacts { folder: text(saved, "artifacts").to_string(), ..Default::default() }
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
    const NEEDS_PID: bool = true;

    fn logo() -> Arc<Icon> {
        LOGO.clone()
    }

    fn hear(agy: &mut Antigravity, route: &str, _: &str, input: &Value, reply: Reply, now: Instant) {
        if route == "event" {
            let pid = owner(agy, input, &reply);
            hook(agy, input, pid, now);
            reply.send("ok".into());
            return;
        }
        if route == "status" {
            reply.send(status_line(agy, input));
            return;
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

    fn hooked(dir: &Path, port: u16) -> Option<bool> {
        Some(!setup::antigravity_missing(dir, port))
    }

    fn hook(dir: &Path, port: u16) -> Result<String, String> {
        match setup::antigravity(dir, port)? {
            Saved::Backed(backup) => Ok(format!("Backup saved as {backup}")),
            Saved::Fresh => Ok("New conversations show here".into()),
            Saved::Already => Ok("It was already connected".into()),
        }
    }

    fn unhook(dir: &Path, port: u16) -> Result<String, String> {
        Ok(format!("{:?}", setup::antigravity_disconnect(dir, port)?))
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

fn status_line(agy: &mut Antigravity, input: &Value) -> String {
    learn_limits(agy, input);
    let mut line = Vec::new();
    let model = text(&input["model"], "display_name").trim();
    if !model.is_empty() {
        line.push(model.to_string());
    }
    if let Some(used) = input["context_window"]["used_percentage"].as_f64().filter(|v| v.is_finite()) {
        line.push(format!("ctx {used:.0}%"));
    }
    if let Some(w) = agy.window(FIVE_HOURS) {
        line.push(format!("5h {:.0}% until {}", w.used, clock::local_time(w.resets)));
    }
    if let Some(w) = agy.window(SEVEN_DAYS) {
        line.push(format!("7d {:.0}%", w.used));
    }
    line.join(" \u{b7} ")
}

fn learn_limits(agy: &mut Antigravity, event: &Value) {
    let limits = if !event["rate_limits"].is_null() { &event["rate_limits"] } else { &event["rateLimits"] };
    let five = Window::read(FIVE_HOURS, &limits["five_hour"]).or_else(|| Window::read(FIVE_HOURS, &limits["fiveHour"]));
    let seven = Window::read(SEVEN_DAYS, &limits["seven_day"]).or_else(|| Window::read(SEVEN_DAYS, &limits["sevenDay"]));
    agy.limits(five.into_iter().chain(seven).chain(quota_windows(event, clock::epoch())));
}

fn quota_windows(event: &Value, now: u64) -> Vec<Window> {
    let Some(buckets) = event["quota"].as_object() else {
        return Vec::new();
    };
    let model_id = text(&event["model"], "id").trim().to_ascii_lowercase();
    let prefer_gemini = (!model_id.is_empty()).then(|| model_id.starts_with("gemini"));
    let mut five: Option<(bool, Window)> = None;
    let mut seven: Option<(bool, Window)> = None;
    for (key, bucket) in buckets {
        if bucket["disabled"].as_bool() == Some(true) {
            continue;
        }
        let used = ["remaining_fraction", "remainingFraction"]
            .iter()
            .find_map(|k| bucket[*k].as_f64())
            .filter(|v| v.is_finite())
            .map(|rem| ((1.0 - rem.clamp(0.0, 1.0)) * 100.0) as f32)
            .or_else(|| {
                ["used_percentage", "usedPercentage", "used_percent"]
                    .iter()
                    .find_map(|k| bucket[*k].as_f64())
                    .filter(|v| v.is_finite())
                    .map(|used| used.clamp(0.0, 100.0) as f32)
            });
        let Some(used) = used else {
            continue;
        };
        let resets = ["reset_time", "resetTime"]
            .iter()
            .find_map(|k| bucket[*k].as_str())
            .and_then(parse_rfc3339)
            .or_else(|| {
                ["reset_in_seconds", "resetInSeconds"]
                    .iter()
                    .find_map(|k| bucket[*k].as_f64())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|secs| now.saturating_add(secs as u64))
            })
            .or_else(|| {
                ["resets_at", "resetsAt"]
                    .iter()
                    .find_map(|k| bucket[*k].as_f64())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .map(|at| at as u64)
            });
        let Some(resets) = resets else {
            continue;
        };
        let lower = key.to_ascii_lowercase();
        let minutes = if lower.contains("week") || lower.contains("7d") {
            SEVEN_DAYS
        } else if lower.contains("5h") || lower.contains("five") || lower.contains("short") || resets.saturating_sub(now) <= 6 * 3600 {
            FIVE_HOURS
        } else {
            SEVEN_DAYS
        };
        let matches_model = prefer_gemini.is_some_and(|want| want == lower.contains("gemini"));
        let candidate = Window { minutes, used, resets };
        let slot = if minutes == FIVE_HOURS { &mut five } else { &mut seven };
        let replace = slot.as_ref().is_none_or(|(best_match, best)| (matches_model, used) > (*best_match, best.used));
        if replace {
            *slot = Some((matches_model, candidate));
        }
    }
    five.into_iter().chain(seven).map(|(_, window)| window).collect()
}

fn parse_ascii_digits(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn parse_rfc3339(text: &str) -> Option<u64> {
    let trimmed = text.trim();
    let b = trimmed.as_bytes();
    if b.len() < 20 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let year = parse_ascii_digits(&b[0..4])? as i32;
    let month = parse_ascii_digits(&b[5..7])?;
    let day = parse_ascii_digits(&b[8..10])?;
    let hour = parse_ascii_digits(&b[11..13])?;
    let minute = parse_ascii_digits(&b[14..16])?;
    let second = parse_ascii_digits(&b[17..19])?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut idx = 19;
    if b.get(idx) == Some(&b'.') {
        idx += 1;
        let start = idx;
        while b.get(idx).is_some_and(u8::is_ascii_digit) {
            idx += 1;
        }
        if idx == start {
            return None;
        }
    }
    let tz = &b[idx..];
    let offset = match tz {
        b"Z" | b"z" => 0i64,
        [sign @ (b'+' | b'-'), rest @ ..] => {
            let (oh, om) = match rest {
                [h1, h2, b':', m1, m2] => (parse_ascii_digits(&[*h1, *h2])?, parse_ascii_digits(&[*m1, *m2])?),
                [h1, h2, m1, m2] => (parse_ascii_digits(&[*h1, *h2])?, parse_ascii_digits(&[*m1, *m2])?),
                _ => return None,
            };
            if oh > 23 || om > 59 {
                return None;
            }
            let secs = oh as i64 * 3600 + om as i64 * 60;
            if *sign == b'+' {
                secs
            } else {
                -secs
            }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hour as i64 * 3600 + minute as i64 * 60 + second.min(59) as i64 - offset;
    u64::try_from(secs).ok()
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

enum ParentCheck {
    Child(String),
    TopLevel,
    Unknown,
}

fn find_parent(agy: &Antigravity, id: &str) -> Option<String> {
    agy.sessions.iter().find(|(_, session)| session.data.children.contains_key(id)).map(|(key, _)| key.clone())
}

fn owner(agy: &Antigravity, event: &Value, reply: &Reply) -> u32 {
    let id = text(event, "conversationId");
    if id.is_empty() {
        return 0;
    }
    let root = find_parent(agy, id).unwrap_or_else(|| id.to_string());
    let known = agy.sessions.get(&root).is_some_and(|session| session.pid != 0 && process::alive(session.pid));
    if known {
        return 0;
    }
    let Some(pid) = reply.caller() else {
        return 0;
    };
    note!("antigravity {} runs in {} {pid}", short(&root), process::image(pid).unwrap_or_default());
    pid
}

fn resolve_root(agy: &Antigravity, mut id: String) -> String {
    for _ in 0..ROOT_DEPTH_LIMIT {
        let Some(parent) = find_parent(agy, &id) else {
            break;
        };
        id = parent;
    }
    id
}

fn parse_sender(text: &str, self_id: &str) -> Option<String> {
    let mut rest = text;
    while let Some(at) = rest.find("sender=") {
        let after = &rest[at + "sender=".len()..];
        let len = after.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')).count();
        let candidate = &after[..len];
        if safe_id(candidate) && candidate != self_id && !matches!(candidate, "system" | "user" | "coordinator") {
            return Some(candidate.to_string());
        }
        rest = after;
    }
    None
}

fn detect_parent(event: &Value, id: &str, transcript: &str) -> ParentCheck {
    for key in ["parentConversationId", "parentId", "rootConversationId"] {
        let parent = text(event, key).trim();
        if safe_id(parent) && parent != id {
            return ParentCheck::Child(parent.to_string());
        }
    }
    if transcript.is_empty() {
        return ParentCheck::Unknown;
    }
    let Ok(mut file) = File::open(transcript) else {
        return ParentCheck::Unknown;
    };
    let mut buffer = vec![0; HEAD_READ];
    let Ok(read) = file.read(&mut buffer) else {
        return ParentCheck::Unknown;
    };
    if read == 0 {
        return ParentCheck::Unknown;
    }
    buffer.truncate(read);
    let first_line = buffer.split(|&b| b == b'\n').next().unwrap_or(&[]);
    if let Ok(row) = serde_json::from_slice::<Value>(first_line) {
        if row["type"] == "USER_INPUT" {
            return ParentCheck::TopLevel;
        }
        if row["source"] == "SYSTEM" && row["type"] == "SYSTEM_MESSAGE" {
            if let Some(parent) = parse_sender(text(&row, "content"), id) {
                return ParentCheck::Child(parent);
            }
        }
        return ParentCheck::TopLevel;
    }
    let head = String::from_utf8_lossy(first_line);
    if head.contains("\"type\":\"USER_INPUT\"") || head.contains("\"type\": \"USER_INPUT\"") {
        return ParentCheck::TopLevel;
    }
    if head.contains("\"type\":\"SYSTEM_MESSAGE\"") || head.contains("\"type\": \"SYSTEM_MESSAGE\"") {
        if let Some(parent) = parse_sender(&head, id) {
            return ParentCheck::Child(parent);
        }
        return ParentCheck::TopLevel;
    }
    ParentCheck::Unknown
}

fn queue_role(session: &mut Session<Hooks>, role: String) {
    if role.is_empty() {
        return;
    }
    if session.data.pending_roles.len() >= ROLE_QUEUE_LIMIT {
        session.data.pending_roles.pop_front();
    }
    session.data.pending_roles.push_back(role);
}

fn clear_agent_asking(session: &mut Session<Hooks>, agent: &str) {
    session.asking.remove(agent);
    if session.pending.as_ref().is_some_and(|p| p.agent == agent) {
        session.pending = None;
    }
}

fn child_activity(child: &Child) -> Option<&str> {
    child.focus.as_deref().or(child.doing.as_deref())
}

fn sync_subagent_activity(session: &mut Session<Hooks>, latest: Option<&str>) {
    if session.data.children.is_empty() {
        session.focus = session.data.own_focus.clone();
        return;
    }
    let count = session.data.children.len();
    if count == 1 {
        let Some((_, child)) = session.data.children.iter().next() else {
            return;
        };
        let summary = match (child.role.as_str(), child_activity(child)) {
            ("", Some(act)) => format!("Subagent \u{b7} {act}"),
            ("", None) => "Subagent running".to_string(),
            (role, Some(act)) => format!("{role} \u{b7} {act}"),
            (role, None) => format!("Agent: {role}"),
        };
        session.focus = Some(summary);
        return;
    }
    let act = latest
        .and_then(|id| session.data.children.get(id))
        .and_then(child_activity)
        .or_else(|| session.data.children.values().rev().find_map(child_activity));
    let summary = match act {
        Some(act) => format!("{count} agents \u{b7} {act}"),
        None => format!("{count} agents running"),
    };
    session.focus = Some(summary);
}

fn learn_parent_from_child(parent: &mut Session<Hooks>, event: &Value, parent_id: &str, pid: u32) {
    let root = event["workspacePaths"]
        .as_array()
        .and_then(|list| list.first())
        .and_then(Value::as_str)
        .or_else(|| event["cwd"].as_str())
        .unwrap_or("");
    if !root.is_empty() {
        parent.folder(root);
    }
    if parent.source.is_empty() {
        let origin = Origin::from_transcript(text(event, "transcriptPath"));
        if origin != Origin::Unknown {
            parent.source = origin.tag();
        }
    }
    if pid != 0 {
        parent.pid = pid;
    }
    if parent.title.is_empty() {
        let app_root = app_data(text(event, "transcriptPath")).or_else(|| app_data(text(event, "artifactDirectoryPath")));
        if let Some(app_root) = app_root {
            if let Some(title) = read_annotation_title(&app_root, parent_id) {
                parent.title = title;
            }
        }
    }
}

fn hook_child(agy: &mut Antigravity, parent_id: &str, child_id: &str, event: &Value, pid: u32, now: Instant) {
    let name = text(event, "hookEventName");
    let parent = agy.session(parent_id);
    parent.data.checked_parent = true;
    learn_parent_from_child(parent, event, parent_id, pid);
    let call = &event["toolCall"];
    let tool = strip_prefix(text(call, "name"));
    let args = &call["args"];
    if name != "Stop" && !parent.data.children.contains_key(child_id) {
        let role = parent.data.pending_roles.pop_front().unwrap_or_default();
        parent.data.children.insert(child_id.to_string(), Child { role, ..Default::default() });
    }
    match name {
        "SessionStart" => {
            parent.busy(now);
            sync_subagent_activity(parent, Some(child_id));
        }
        "PreInvocation" => {
            parent.busy(now);
            clear_agent_asking(parent, child_id);
            sync_subagent_activity(parent, Some(child_id));
        }
        "PreToolUse" => {
            parent.busy(now);
            if let Some(prompt) = asking_prompt(child_id, tool, args, event) {
                parent.prompt(prompt);
            } else if tool == "update_focus" {
                let focus = text(args, "focus").trim();
                if !focus.is_empty() {
                    if let Some(child) = parent.data.children.get_mut(child_id) {
                        child.focus = Some(focus.to_string());
                    }
                }
            } else if tool == "task_boundary" {
                if let Some(status) = boundary_status(args) {
                    if let Some(child) = parent.data.children.get_mut(child_id) {
                        child.focus = Some(status);
                    }
                }
            } else if tool == "update_steps" {
                if let Some(list) = steps(args) {
                    if let Some(active) = list.into_iter().find(|s| s.mark == Mark::Active) {
                        if let Some(child) = parent.data.children.get_mut(child_id) {
                            child.focus = Some(active.text);
                        }
                    }
                }
            } else {
                if let Some(role) = spawned_role(tool, args) {
                    queue_role(parent, role);
                }
                if let Some(doing) = current(tool, args) {
                    if let Some(child) = parent.data.children.get_mut(child_id) {
                        child.doing = Some(doing);
                    }
                }
            }
            sync_subagent_activity(parent, Some(child_id));
        }
        "PostToolUse" => {
            let was_pending = parent.pending.as_ref().is_some_and(|p| p.agent == child_id && p.tool == tool);
            if was_pending || is_asking_tool(tool, args) {
                parent.answered(child_id, tool);
            }
            if !parent.asking.contains(child_id) {
                parent.busy(now);
                if let Some(doing) = current(tool, args) {
                    if let Some(child) = parent.data.children.get_mut(child_id) {
                        child.doing = Some(doing);
                    }
                }
                sync_subagent_activity(parent, Some(child_id));
            }
        }
        "PostInvocation" => clear_agent_asking(parent, child_id),
        "Stop" => {
            parent.data.children.remove(child_id);
            clear_agent_asking(parent, child_id);
            sync_subagent_activity(parent, None);
        }
        _ => {}
    }
    note!(
        "antigravity {name} {}->{} {} {} asking={} subagents={}",
        short(parent_id),
        short(child_id),
        parent.name(),
        parent.source,
        !parent.asking.is_empty(),
        parent.data.children.len()
    );
}

fn hook(agy: &mut Antigravity, event: &Value, pid: u32, now: Instant) {
    learn_limits(agy, event);
    let name = text(event, "hookEventName");
    let Some(id) = event["conversationId"].as_str().filter(|id| !id.is_empty()) else {
        return;
    };
    let transcript = text(event, "transcriptPath");
    if let Some(parent_id) = find_parent(agy, id) {
        hook_child(agy, &parent_id, id, event, pid, now);
        return;
    }
    let checked = agy.sessions.get(id).is_some_and(|session| session.data.checked_parent);
    let parent_check = match checked {
        true => ParentCheck::TopLevel,
        false => detect_parent(event, id, transcript),
    };
    if let ParentCheck::Child(parent_raw) = parent_check {
        agy.sessions.remove(id);
        let root_id = resolve_root(agy, parent_raw);
        hook_child(agy, &root_id, id, event, pid, now);
        return;
    }
    let fresh = !agy.sessions.contains_key(id);
    let session = agy.session(id);
    if matches!(parent_check, ParentCheck::TopLevel) {
        session.data.checked_parent = true;
    }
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
            session.data.handing_off = false;
            session.data.feedback_prompt = None;
        }
        "PreInvocation" => {
            session.data.handing_off = false;
            if session.prompted.is_none() {
                session.data.feedback_prompt = None;
                session.turn(now);
                session.data.own_focus = None;
                session.data.pending_roles.clear();
                if !session.data.children.is_empty() {
                    sync_subagent_activity(session, None);
                }
            } else {
                clear_agent_asking(session, "");
                session.busy(now);
            }
        }
        "PreToolUse" => {
            session.busy(now);
            session.data.handing_off = tool == "exit_plan_mode";
            if is_feedback_tool(tool) && requests_feedback(args) {
                session.data.feedback_prompt = Some(feedback_label(args));
            }
            if let Some(prompt) = asking_prompt("", tool, args, event) {
                session.prompt(prompt);
            } else {
                match tool {
                    "update_steps" => {
                        if let Some(steps) = steps(args) {
                            session.set_plan(steps);
                            if session.focus.is_none() {
                                session.data.own_focus = None;
                            }
                            if !session.data.children.is_empty() {
                                sync_subagent_activity(session, None);
                            }
                        }
                    }
                    "update_focus" => {
                        let focus = text(args, "focus").trim();
                        if !focus.is_empty() {
                            session.data.own_focus = Some(focus.to_string());
                            if session.data.children.is_empty() {
                                session.focus = Some(focus.to_string());
                            }
                        }
                    }
                    "task_boundary" => {
                        if let Some(status) = boundary_status(args) {
                            session.data.own_focus = Some(status.clone());
                            if session.data.children.is_empty() {
                                session.focus = Some(status);
                            }
                        }
                    }
                    _ => {
                        if let Some(role) = spawned_role(tool, args) {
                            queue_role(session, role);
                        }
                        if let Some(doing) = current(tool, args) {
                            session.doing = Some(doing);
                        }
                    }
                }
            }
        }
        "PostToolUse" => {
            if tool == "update_steps" {
                if let Some(steps) = steps(args) {
                    session.set_plan(steps);
                    if session.focus.is_none() {
                        session.data.own_focus = None;
                    }
                    if !session.data.children.is_empty() {
                        sync_subagent_activity(session, None);
                    }
                }
            }
            if is_feedback_tool(tool) && requests_feedback(args) {
                session.data.feedback_prompt = Some(feedback_label(args));
            }
            let was_pending = session.pending.as_ref().is_some_and(|p| p.agent.is_empty() && p.tool == tool);
            if was_pending || is_asking_tool(tool, args) {
                session.answered("", tool);
            }
            if session.asking.is_empty() {
                session.busy(now);
                if let Some(doing) = current(tool, args) {
                    session.doing = Some(doing);
                }
            }
        }
        "PostInvocation" => clear_agent_asking(session, ""),
        "Stop" => {
            let reason = text(event, "terminationReason");
            let has_error = !text(event, "error").trim().is_empty();
            let fully_idle = event["fullyIdle"].as_bool();
            session.landed(BACKGROUND_WORK);
            if reason == "USER_CANCELED" {
                session.data.children.clear();
                session.data.pending_roles.clear();
                session.data.own_focus = None;
                session.data.handing_off = false;
                session.data.feedback_prompt = None;
                session.stop(None);
            } else if reason == "ERROR" || has_error {
                session.data.children.clear();
                session.data.pending_roles.clear();
                session.data.own_focus = None;
                session.data.handing_off = false;
                session.data.feedback_prompt = None;
                session.stop(Some("failed"));
            } else if LIMIT_REASONS.contains(&reason) {
                session.data.children.clear();
                session.data.pending_roles.clear();
                session.data.own_focus = None;
                session.data.handing_off = false;
                session.data.feedback_prompt = None;
                session.stop(Some("limit reached"));
            } else if session.data.handing_off {
                session.data.handing_off = false;
                session.data.feedback_prompt = None;
                clear_agent_asking(session, "");
                session.busy(now);
            } else if fully_idle == Some(false) || (fully_idle.is_none() && !session.data.children.is_empty()) {
                clear_agent_asking(session, "");
                session.background(BACKGROUND_WORK, "", now, BACKGROUND);
                session.rest(now);
                if session.data.children.is_empty() {
                    session.focus = None;
                    session.data.own_focus = None;
                }
            } else {
                session.data.children.clear();
                session.data.pending_roles.clear();
                session.data.own_focus = None;
                session.data.handing_off = false;
                let said = closing_message(event, &session.transcript);
                let review = session.data.feedback_prompt.take();
                session.finish(now, said.as_deref());
                if session.question.is_none() {
                    session.question = review;
                }
            }
        }
        _ => {}
    }
    note!(
        "antigravity {name} {} {} {} asking={} waiting={}",
        short(id),
        session.name(),
        session.source,
        !session.asking.is_empty(),
        session.question.is_some()
    );
}

fn strip_prefix(tool: &str) -> &str {
    tool.rsplit_once(':').map_or(tool, |(_, name)| name)
}

fn bool_arg(args: &Value, key: &str) -> bool {
    args[key].as_bool() == Some(true) || args[key].as_str().is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
}

fn parse_nested(value: &Value) -> Option<Value> {
    match value {
        Value::Null => None,
        Value::String(raw) => serde_json::from_str(raw).ok(),
        other => Some(other.clone()),
    }
}

fn requests_feedback(args: &Value) -> bool {
    parse_nested(&args["ArtifactMetadata"]).is_some_and(|meta| bool_arg(&meta, "RequestFeedback"))
}

fn raw_target_path(args: &Value) -> String {
    for key in ["Path", "TargetFile"] {
        let path = text(args, key).trim();
        if !path.is_empty() {
            return path.to_string();
        }
    }
    String::new()
}

fn target_file(args: &Value) -> String {
    let path = raw_target_path(args);
    if path.is_empty() {
        return String::new();
    }
    folder(&path)
}

fn feedback_label(args: &Value) -> String {
    let file = target_file(args);
    match file.is_empty() {
        true => "Waiting for your feedback".to_string(),
        false => format!("Review {file}"),
    }
}

fn normalize_path(path: &str) -> String {
    path.trim().replace('\\', "/").trim_end_matches('/').to_ascii_lowercase()
}

fn under_root(path: &str, root: &str) -> bool {
    if root.is_empty() {
        return false;
    }
    path == root || path.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'))
}

fn is_absolute_path(norm: &str) -> bool {
    let bytes = norm.as_bytes();
    norm.starts_with('/') || (bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':'))
}

fn outside_workspace(event: &Value, path: &str) -> bool {
    let norm = normalize_path(path);
    if !is_absolute_path(&norm) {
        return false;
    }
    let workspaces: Vec<String> = event["workspacePaths"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(normalize_path)
        .filter(|root| !root.is_empty())
        .collect();
    if workspaces.is_empty() {
        return false;
    }
    if workspaces.iter().any(|root| under_root(&norm, root)) {
        return false;
    }
    let artifacts = normalize_path(text(event, "artifactDirectoryPath"));
    !under_root(&norm, &artifacts)
}

fn command_code(args: &Value) -> Option<String> {
    let cmd = text(args, "CommandLine").trim();
    if !cmd.is_empty() {
        return Some(cmd.to_string());
    }
    let summary = text(args, "toolSummary").trim();
    (!summary.is_empty()).then(|| summary.to_string())
}

fn is_feedback_tool(tool: &str) -> bool {
    matches!(tool, "write_file" | "edit_file" | "write_to_file" | "replace_file_content" | "multi_replace_file_content")
}

fn asking_prompt(agent: &str, tool: &str, args: &Value, event: &Value) -> Option<Prompt> {
    match tool {
        "ask_question" | "ask_user_question" => Some(Prompt::shown(agent, tool, &question_prompt(args))),
        "notify_user" if bool_arg(args, "BlockedOnUser") => {
            let msg = text(args, "Message").trim();
            let prompt = if msg.is_empty() { "Antigravity is waiting for you" } else { msg };
            Some(Prompt::shown(agent, tool, prompt))
        }
        _ if is_feedback_tool(tool) && requests_feedback(args) => Some(Prompt::shown(agent, tool, &feedback_label(args))),
        "run_command" if bool_arg(args, "BypassSandbox") => Some(Prompt {
            agent: agent.to_string(),
            tool: tool.to_string(),
            text: "Antigravity wants to run".into(),
            code: command_code(args),
            ..Prompt::default()
        }),
        _ if is_feedback_tool(tool) && outside_workspace(event, &raw_target_path(args)) => {
            let verb = match tool {
                "write_file" | "write_to_file" => "write",
                _ => "edit",
            };
            let file = target_file(args);
            Some(Prompt {
                agent: agent.to_string(),
                tool: tool.to_string(),
                text: format!("Antigravity wants to {verb}"),
                code: (!file.is_empty()).then_some(file),
                ..Prompt::default()
            })
        }
        _ => None,
    }
}

fn is_asking_tool(tool: &str, args: &Value) -> bool {
    matches!(tool, "ask_question" | "ask_user_question" | "notify_user") || (is_feedback_tool(tool) && requests_feedback(args))
}

fn boundary_status(args: &Value) -> Option<String> {
    let status = text(args, "TaskStatus").trim();
    if !status.is_empty() {
        return Some(status.to_string());
    }
    let name = text(args, "TaskName").trim();
    if !name.is_empty() {
        return Some(name.to_string());
    }
    None
}

fn spawned_role(tool: &str, args: &Value) -> Option<String> {
    match tool {
        "invoke_subagent" => {
            let role = text(args, "Role").trim();
            let role = if role.is_empty() { text(args, "TypeName").trim() } else { role };
            (!role.is_empty()).then(|| role.to_string())
        }
        "swarm" if text(args, "action").trim() == "add" => {
            let name = text(args, "name").trim();
            (!name.is_empty()).then(|| name.to_string())
        }
        _ => None,
    }
}

fn closing_message(event: &Value, transcript: &str) -> Option<String> {
    for key in ["lastAssistantMessage", "last_assistant_message"] {
        let msg = text(event, key).trim();
        if !msg.is_empty() {
            return Some(msg.to_string());
        }
    }
    if transcript.is_empty() {
        return None;
    }
    read_last_response(transcript)
}

fn read_last_response(path: &str) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size == 0 {
        return None;
    }
    for &reach in &TAIL_REACH {
        let len = reach.min(size);
        let mut buffer = vec![0; len as usize];
        file.seek(SeekFrom::Start(size - len)).ok()?;
        file.read_exact(&mut buffer).ok()?;
        for line in buffer.rsplit(|&b| b == b'\n') {
            if line.iter().all(|b| b.is_ascii_whitespace()) {
                continue;
            }
            let Ok(row) = serde_json::from_slice::<Value>(line) else {
                continue;
            };
            if row["type"] == "USER_INPUT" {
                return None;
            }
            if row["type"] == "PLANNER_RESPONSE" {
                let content = text(&row, "content").trim();
                let msg = if content.is_empty() { text(&row, "response").trim() } else { content };
                return (!msg.is_empty()).then(|| msg.to_string());
            }
        }
        if len == size {
            break;
        }
    }
    None
}

fn question_prompt(args: &Value) -> String {
    let parsed = parse_nested(&args["questions"]);
    let list: Vec<&str> = parsed
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|q| q["question"].as_str())
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .collect();
    if list.len() > 1 {
        return format!("{} (+{} more)", list[0], list.len() - 1);
    }
    if let Some(&first) = list.first() {
        return first.to_string();
    }
    let single = text(args, "question").trim();
    if !single.is_empty() {
        return single.to_string();
    }
    "Antigravity has a question for you".to_string()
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
        "invoke_subagent" => verb("Agent: ", pick(&["Role", "TypeName"])),
        "run_workflow" => verb("Workflow: ", field("Description")),
        "search_marketplace" => Some("Searching marketplace".to_string()),
        "swarm" => match (field("action").as_str(), field("name")) {
            ("add", name) if !name.is_empty() => Some(format!("Agent: {name}")),
            _ => Some("Coordinating agents".to_string()),
        },
        "exit_plan_mode" => Some("Starting on the plan".to_string()),
        "schedule" => Some("Scheduling a task".to_string()),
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::inbox;
    use crate::integrations::agent::{KEPT, LIT};
    use crate::status::{Integration, Item, Part, Section, Tone};

    fn send(agy: &mut Antigravity, body: Value, now: Instant) -> String {
        let (reply, answer) = inbox::reply_from(std::process::id());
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
    fn steps_beat_focus_which_beats_running_tool() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "edit_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/spike/src/morph.rs" } } }),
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
        let temp = tempfile::TempDir::new().unwrap();
        let root = temp.path();
        let annotations = root.join("annotations");
        std::fs::create_dir_all(&annotations).unwrap();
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
    }

    #[test]
    fn pill_detail_shows_running_tool_and_updates_when_title_arrives_later() {
        let temp = tempfile::TempDir::new().unwrap();
        let root = temp.path();
        let annotations = root.join("annotations");
        std::fs::create_dir_all(&annotations).unwrap();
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
                    "toolCall": { "name": "edit_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/spike/src/card.rs" } }
                }),
            ),
            now,
        );
        assert_eq!(texts(&only(&agy, now)), ["Antigravity Status", "Editing card.rs"]);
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
    fn opening_a_titled_app_session_selects_that_conversation() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let pid = std::process::id();
        let (reply, answer) = inbox::reply_from(pid);
        let body = hook("PreInvocation", json!({ "title": "Fix Glass Rim" }));
        agy.receive("event", body.to_string().as_bytes(), reply, now);
        assert_eq!(answer.recv().unwrap(), "ok");
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), now + Duration::from_secs(3));
        assert_eq!(agy.open("test-conv-1", now + Duration::from_secs(4)), Action::Select(pid, "Fix Glass Rim".into()));
    }

    fn subagent_transcript(dir: &Path, parent_id: &str, padding: usize) -> String {
        let path = dir.join(format!("sub-{}.jsonl", padding));
        let pad = "x".repeat(padding);
        let row = json!({
            "step_index": 0,
            "source": "SYSTEM",
            "type": "SYSTEM_MESSAGE",
            "status": "DONE",
            "content": format!("<SYSTEM_MESSAGE>\n[Message] timestamp=2026-12-04T14:00:00Z sender={parent_id} priority=HIGH content={pad}\n</SYSTEM_MESSAGE>")
        });
        std::fs::write(&path, format!("{row}\n")).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn subagents_fold_into_parent_and_restore_parent_focus_when_done() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let parent_transcript = temp.path().join("parent.jsonl");
        std::fs::write(&parent_transcript, format!("{}\n", json!({ "type": "USER_INPUT", "content": "Go" }))).unwrap();

        send(
            &mut agy,
            hook("PreInvocation", json!({ "conversationId": "parent-1", "transcriptPath": parent_transcript.to_string_lossy() })),
            now,
        );
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "parent-1", "toolCall": { "name": "update_focus", "args": { "focus": "Reviewing integration" } } }),
            ),
            now,
        );
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "parent-1", "toolCall": { "name": "invoke_subagent", "args": { "Role": "Card Researcher" } } }),
            ),
            now,
        );

        let sub_path = temp.path().join("missing-yet.jsonl");
        send(&mut agy, hook("SessionStart", json!({ "conversationId": "child-1", "transcriptPath": sub_path.to_string_lossy() })), now);

        let large_transcript = subagent_transcript(temp.path(), "parent-1", 10_000);
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "child-1", "transcriptPath": large_transcript })), now);
        let item = only(&agy, now);
        assert_eq!(item.key, "parent-1");
        assert_eq!(item.activity.as_deref(), Some("Agent: Card Researcher"));

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "conversationId": "child-1",
                    "toolCall": { "name": "read_file", "args": { "Path": "d:/Projects/Smart Dock/spike/src/card.rs" } }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Card Researcher \u{b7} Reading card.rs"));

        send(&mut agy, hook("Stop", json!({ "conversationId": "child-1", "terminationReason": "NO_TOOL_CALL" })), now);
        let item = only(&agy, now);
        assert!(item.busy);
        assert_eq!(item.status.tone, Tone::Calm);
        assert_eq!(item.activity.as_deref(), Some("Reviewing integration"));
    }

    #[test]
    fn multiple_subagents_show_count_and_latest_activity() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let parent_transcript = temp.path().join("parent.jsonl");
        std::fs::write(&parent_transcript, format!("{}\n", json!({ "type": "USER_INPUT", "content": "Go" }))).unwrap();

        send(
            &mut agy,
            hook("PreInvocation", json!({ "conversationId": "parent-1", "transcriptPath": parent_transcript.to_string_lossy() })),
            now,
        );
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "parent-1", "toolCall": { "name": "update_focus", "args": { "focus": "Parent work" } } }),
            ),
            now,
        );
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "parent-1", "toolCall": { "name": "swarm", "args": { "action": "add", "name": "alpha" } } }),
            ),
            now,
        );
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "parent-1", "toolCall": { "name": "swarm", "args": { "action": "add", "name": "beta" } } }),
            ),
            now,
        );

        let t1 = subagent_transcript(temp.path(), "parent-1", 10);
        let t2 = subagent_transcript(temp.path(), "parent-1", 20);
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "c1", "transcriptPath": t1 })), now);
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "c2", "transcriptPath": t2 })), now);
        send(
            &mut agy,
            hook("PreToolUse", json!({ "conversationId": "c1", "toolCall": { "name": "read_file", "args": { "Path": "a.rs" } } })),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("2 agents \u{b7} Reading a.rs"));

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "conversationId": "c2", "toolCall": { "name": "run_command", "args": { "toolSummary": "Running tests" } } }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("2 agents \u{b7} Running tests"));

        send(&mut agy, hook("Stop", json!({ "conversationId": "c1", "terminationReason": "NO_TOOL_CALL" })), now);
        assert_eq!(only(&agy, now).activity.as_deref(), Some("beta \u{b7} Running tests"));

        send(&mut agy, hook("Stop", json!({ "conversationId": "c2", "terminationReason": "NO_TOOL_CALL" })), now);
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Parent work"));
    }

    #[test]
    fn subagent_question_turns_parent_attention_across_parent_invocations() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let sub_t = subagent_transcript(temp.path(), "parent-1", 15);

        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "parent-1" })), now);
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "child-1", "transcriptPath": sub_t })), now);
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "conversationId": "child-1",
                    "toolCall": { "name": "ask_question", "args": { "questions": [{ "question": "Proceed with migration?" }] } }
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Proceed with migration?"));

        send(&mut agy, hook("PostInvocation", json!({ "conversationId": "parent-1" })), now);
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "parent-1" })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Attention, "parent activity must not clear child's question");

        send(
            &mut agy,
            hook("PostToolUse", json!({ "conversationId": "child-1", "toolCall": { "name": "ask_question", "args": {} } })),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Calm);
        assert!(item.ask.is_none());
    }

    #[test]
    fn stop_with_background_tasks_or_plan_handoff_keeps_turn_busy() {
        let mut agy = Antigravity::default();
        let t0 = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), t0);
        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "update_steps", "args": { "steps": [{ "title": "Run suite", "status": "in_progress" }] } } }),
            ),
            t0,
        );
        send(&mut agy, hook("PreToolUse", json!({ "toolCall": { "name": "update_focus", "args": { "focus": "Starting command" } } })), t0);
        send(&mut agy, hook("PreToolUse", json!({ "toolCall": { "name": "run_command", "args": { "CommandLine": "cargo test" } } })), t0);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": false })), t0 + Duration::from_secs(10));
        let item = only(&agy, t0 + Duration::from_secs(10));
        assert!(item.busy);
        assert_eq!(item.status.tone, Tone::Calm);
        assert_eq!(item.activity.as_deref(), Some("1/1 \u{b7} Run suite"));

        send(&mut agy, hook("PreInvocation", json!({})), t0 + Duration::from_secs(70));
        assert_eq!(agy.sessions["test-conv-1"].plan.len(), 1);
        send(&mut agy, hook("PreToolUse", json!({ "toolCall": { "name": "exit_plan_mode", "args": {} } })), t0 + Duration::from_secs(75));
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": true })), t0 + Duration::from_secs(80));
        assert!(only(&agy, t0 + Duration::from_secs(80)).busy);

        send(&mut agy, hook("PreInvocation", json!({})), t0 + Duration::from_secs(85));
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": true })), t0 + Duration::from_secs(90));
        let done = only(&agy, t0 + Duration::from_secs(90));
        assert!(!done.busy);
        assert_eq!(done.status.tone, Tone::Success);
        assert_eq!(texts(&done), ["Smart Dock", "done in 1m 30s"]);
    }

    #[test]
    fn closing_question_is_read_from_transcript_unless_final_response_has_no_text() {
        let temp = tempfile::TempDir::new().unwrap();
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let path = temp.path().join("transcript_full.jsonl");
        let lines = [
            json!({ "type": "USER_INPUT", "content": "First question?" }),
            json!({ "type": "PLANNER_RESPONSE", "content": "Old question?" }),
            json!({ "type": "USER_INPUT", "content": "Second prompt" }),
            json!({ "type": "PLANNER_RESPONSE", "content": "Updated both.\n\n**Should I push now?**" }),
        ];
        std::fs::write(&path, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n").unwrap();

        send(&mut agy, hook("PreInvocation", json!({ "transcriptPath": path.to_string_lossy() })), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "transcriptPath": path.to_string_lossy() })), now);
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(texts(&item), ["Smart Dock", "waiting for you"]);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Should I push now?"));

        let tool_only = [
            json!({ "type": "USER_INPUT", "content": "Next turn" }),
            json!({ "type": "PLANNER_RESPONSE", "content": "Earlier question?" }),
            json!({ "type": "PLANNER_RESPONSE", "tool_calls": [{ "name": "run_command" }] }),
        ];
        std::fs::write(&path, tool_only.iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n").unwrap();
        send(&mut agy, hook("PreInvocation", json!({ "transcriptPath": path.to_string_lossy() })), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "transcriptPath": path.to_string_lossy() })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Success);

        let user_end = [
            json!({ "type": "PLANNER_RESPONSE", "content": "Stale question?" }),
            json!({ "type": "USER_INPUT", "content": "Cancelled before model reply" }),
        ];
        std::fs::write(&path, user_end.iter().map(Value::to_string).collect::<Vec<_>>().join("\n") + "\n").unwrap();
        send(&mut agy, hook("PreInvocation", json!({ "transcriptPath": path.to_string_lossy() })), now);
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL", "transcriptPath": path.to_string_lossy() })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Success);
    }

    #[test]
    fn notify_user_write_to_file_feedback_multi_question_and_task_boundary_work() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);

        send(
            &mut agy,
            hook("PreToolUse", json!({ "toolCall": { "name": "task_boundary", "args": { "TaskStatus": "Checking auth" } } })),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Checking auth"));

        send(
            &mut agy,
            hook("PreToolUse", json!({ "toolCall": { "name": "notify_user", "args": { "BlockedOnUser": false, "Message": "FYI" } } })),
            now,
        );
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "notify_user", "args": { "BlockedOnUser": true, "Message": "Approve plan?" } } }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Approve plan?"));
        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "notify_user", "args": {} } })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "write_to_file",
                        "args": { "TargetFile": "d:/x/plan.md", "ArtifactMetadata": { "RequestFeedback": true } }
                    }
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Review plan.md"));
        send(
            &mut agy,
            hook(
                "PostToolUse",
                json!({
                    "toolCall": {
                        "name": "write_to_file",
                        "args": { "TargetFile": "d:/x/plan.md", "ArtifactMetadata": { "RequestFeedback": true } }
                    }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "ask_question",
                        "args": { "questions": [{ "question": "First?" }, { "question": "Second?" }] }
                    }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).ask.as_ref().map(|a| a.text.as_str()), Some("First? (+1 more)"));
    }

    #[test]
    fn bypass_sandbox_and_outside_workspace_turns_attention_until_post_tool_use() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "run_command", "args": { "CommandLine": "cargo test", "BypassSandbox": false } } }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "run_command", "args": { "CommandLine": "git push origin main", "BypassSandbox": true } } }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(texts(&item), ["Smart Dock", "needs you"]);
        let ask = item.ask.unwrap();
        assert_eq!(ask.text, "Antigravity wants to run");
        assert_eq!(ask.code.as_deref(), Some("git push origin main"));

        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "run_command", "args": {} } })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({ "toolCall": { "name": "run_command", "args": { "CommandLine": "npm publish", "BypassSandbox": "true" } } }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).status.tone, Tone::Attention);
        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "run_command", "args": {} } })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "artifactDirectoryPath": "C:/Users/test/.gemini/antigravity/brain/test-conv-1",
                    "toolCall": {
                        "name": "write_file",
                        "args": { "Path": "C:/Users/test/.gemini/antigravity/brain/test-conv-1/plan.md" }
                    }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "artifactDirectoryPath": "C:/Users/test/.gemini/antigravity/brain/test-conv-1",
                    "toolCall": { "name": "edit_file", "args": { "Path": "C:/Users/test/.gemini/config/hooks.json" } }
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        let ask = item.ask.unwrap();
        assert_eq!(ask.text, "Antigravity wants to edit");
        assert_eq!(ask.code.as_deref(), Some("hooks.json"));

        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "edit_file", "args": {} } })), now);
        assert_eq!(only(&agy, now).status.tone, Tone::Calm);
    }

    #[test]
    fn request_feedback_artifact_waits_after_stop_until_next_invocation_and_ignores_unrelated_post_tool_use() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({})), now);

        send(
            &mut agy,
            hook(
                "PostToolUse",
                json!({
                    "toolCall": {
                        "name": "write_file",
                        "args": {
                            "Path": "C:/Users/test/brain/plan.md",
                            "ArtifactMetadata": "{\"RequestFeedback\":true}"
                        }
                    }
                }),
            ),
            now,
        );
        send(&mut agy, hook("Stop", json!({ "terminationReason": "NO_TOOL_CALL" })), now);
        let item = only(&agy, now);
        assert_eq!(item.status.tone, Tone::Attention);
        assert_eq!(texts(&item), ["Smart Dock", "waiting for you"]);
        assert_eq!(item.ask.as_ref().map(|a| a.text.as_str()), Some("Review plan.md"));

        send(&mut agy, hook("PreInvocation", json!({})), now + Duration::from_secs(5));
        assert_eq!(only(&agy, now + Duration::from_secs(5)).status.tone, Tone::Calm);

        send(
            &mut agy,
            hook(
                "PreToolUse",
                json!({
                    "toolCall": {
                        "name": "ask_question",
                        "args": { "questions": "[{\"question\":\"Pick one?\"}]" }
                    }
                }),
            ),
            now + Duration::from_secs(6),
        );
        assert_eq!(only(&agy, now + Duration::from_secs(6)).ask.as_ref().map(|a| a.text.as_str()), Some("Pick one?"));
        send(
            &mut agy,
            hook(
                "PostToolUse",
                json!({ "toolCall": { "name": "read_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/README.md" } } }),
            ),
            now + Duration::from_secs(6),
        );
        assert_eq!(only(&agy, now + Duration::from_secs(6)).status.tone, Tone::Attention);
        send(&mut agy, hook("PostToolUse", json!({ "toolCall": { "name": "ask_question", "args": {} } })), now + Duration::from_secs(6));
        assert_eq!(only(&agy, now + Duration::from_secs(6)).status.tone, Tone::Calm);
    }

    #[test]
    fn root_conversation_id_folds_subagent_and_post_tool_use_updates_doing() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        send(&mut agy, hook("PreInvocation", json!({ "conversationId": "parent-1", "rootConversationId": "parent-1" })), now);
        send(
            &mut agy,
            hook(
                "PostToolUse",
                json!({
                    "conversationId": "parent-1",
                    "toolCall": { "name": "edit_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/spike/src/setup.rs" } }
                }),
            ),
            now,
        );
        assert_eq!(only(&agy, now).activity.as_deref(), Some("Editing setup.rs"));

        send(
            &mut agy,
            hook("PreInvocation", json!({ "conversationId": "child-9", "rootConversationId": "parent-1", "transcriptPath": "" })),
            now,
        );
        send(
            &mut agy,
            hook(
                "PostToolUse",
                json!({
                    "conversationId": "child-9",
                    "rootConversationId": "parent-1",
                    "toolCall": { "name": "read_file", "args": { "Path": "d:/Projects/Personal/Smart Dock/spike/NOTES.md" } }
                }),
            ),
            now,
        );
        let item = only(&agy, now);
        assert_eq!(item.key, "parent-1");
        assert_eq!(item.activity.as_deref(), Some("Subagent \u{b7} Reading NOTES.md"));
    }

    #[test]
    fn quota_status_line_parses_antigravity_buckets_and_formats_reply() {
        let mut agy = Antigravity::default();
        let now = Instant::now();
        let (reply, answer) = inbox::reply();
        let payload = json!({
            "model": { "id": "gemini-3.8-flash", "display_name": "Gemini 3.8 Flash" },
            "context_window": { "used_percentage": 14.2 },
            "quota": {
                "gemini-5h": { "remaining_fraction": 0.38, "reset_time": "2099-06-14T20:30:44Z" },
                "gemini-weekly": { "remaining_fraction": 0.16, "reset_time": "2099-06-19T00:21:02Z" },
                "3p-5h": { "remaining_fraction": 0.90, "reset_time": "2099-06-14T21:00:00Z" },
                "disabled-5h": { "remaining_fraction": 0.0, "reset_time": "2099-06-14T21:00:00Z", "disabled": true }
            }
        });
        agy.receive("status", payload.to_string().as_bytes(), reply, now);
        let line = answer.recv().unwrap();
        assert!(line.contains("Gemini 3.8 Flash"), "{line}");
        assert!(line.contains("ctx 14%"), "{line}");
        assert!(line.contains("5h 62% until "), "{line}");
        assert!(line.contains("7d 84%"), "{line}");

        let idle = agy.idle(now);
        assert!(idle.parts.iter().any(|p| matches!(p, Part::Usage(u) if (*u - 0.62).abs() < 0.01)));
        assert_eq!(idle.summary(), "Calm [5h · 62%]");
        let Section::Meters(meters) = &agy.sections(now)[1] else {
            panic!("expected usage meters section");
        };
        let shown: Vec<(&str, &str)> = meters.iter().map(|m| (m.label.as_str(), m.value.as_str())).collect();
        assert_eq!(shown, [("5-hour", "62%"), ("Weekly", "84%")]);

        let (reply, answer) = inbox::reply();
        let non_gemini = json!({
            "model": { "id": "claude-sonnet-4-6", "display_name": "Claude Sonnet" },
            "quota": {
                "gemini-5h": { "remaining_fraction": 0.80, "reset_in_seconds": 1800 },
                "3p-5h": { "remaining_fraction": 0.55, "reset_in_seconds": 1800 }
            }
        });
        agy.receive("status", non_gemini.to_string().as_bytes(), reply, now);
        let line = answer.recv().unwrap();
        assert!(line.contains("5h 45% until "), "{line}");
    }

    #[test]
    fn parse_rfc3339_handles_z_fractional_and_offsets() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2026-12-04T15:00:00.123456Z"), parse_rfc3339("2026-12-04T15:00:00Z"));
        assert_eq!(parse_rfc3339("2026-12-04T12:00:00-03:00"), parse_rfc3339("2026-12-04T15:00:00Z"));
        assert_eq!(parse_rfc3339("2026-12-04T17:00:00+0200"), parse_rfc3339("2026-12-04T15:00:00Z"));
        for bad in ["", "2026-12-04", "2026-13-01T00:00:00Z", "2026-12-04T25:00:00Z", "2026-12-04T12:00:00.Z", "2026-12-04T12:00:00Zextra"]
        {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
    }

    mod prop {
        use proptest::prelude::*;

        use super::{days_from_civil, parse_rfc3339, parse_sender};

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn parse_sender_accepts_only_valid_non_self_parent_ids(
                id in "[a-zA-Z0-9_-]{1,24}",
                self_id in "[a-zA-Z0-9_-]{1,24}",
                prefix in "[a-zA-Z0-9 :\\n\\[\\]]{0,32}",
                suffix in " .*",
            ) {
                let text = format!("{prefix}sender={id}{suffix}");
                let parsed = parse_sender(&text, &self_id);
                let reserved = matches!(id.as_str(), "system" | "user" | "coordinator");
                prop_assert_ne!(parsed.as_deref(), Some(self_id.as_str()));
                prop_assert!(!matches!(parsed.as_deref(), Some("system" | "user" | "coordinator")));
                if !prefix.contains("sender=") {
                    if id == self_id || reserved {
                        prop_assert!(parsed.is_none());
                    } else {
                        prop_assert_eq!(parsed.as_deref(), Some(id.as_str()));
                    }
                }
            }

            #[test]
            fn parse_rfc3339_never_panics_and_matches_utc_math(
                arbitrary in ".*",
                year in 1970i32..=2100,
                month in 1u32..=12,
                day in 1u32..=28,
                hour in 0u32..=23,
                minute in 0u32..=59,
                second in 0u32..=59,
                off_h in 0i64..=23,
                off_m in 0i64..=59,
                plus in any::<bool>(),
            ) {
                let _ = parse_rfc3339(&arbitrary);
                let sign = if plus { '+' } else { '-' };
                let formatted = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{sign}{off_h:02}:{off_m:02}");
                let offset = (if plus { 1 } else { -1 }) * (off_h * 3600 + off_m * 60);
                let expected = days_from_civil(year, month, day) * 86_400 + hour as i64 * 3600 + minute as i64 * 60 + second as i64 - offset;
                prop_assert_eq!(parse_rfc3339(&formatted), u64::try_from(expected).ok());
            }
        }
    }
}
