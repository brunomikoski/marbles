use std::cell::Cell;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::integrations::agent::{cut, Agents, Data, Mark, Prompt, Question, Session, Step, Tool, Window, BACKGROUND};
use crate::integrations::custom;
use crate::process;
use crate::settings::Field;
use crate::status::{Action, Ask, Integration, Item, Outcome, Part, Section, Status, Tone};

pub const ROUTE: &str = "agent";
pub const EVENT: &str = "event";
const PREFIX: &str = "agent/";
const OK: &str = "ok";
const QUESTION: &str = "question";
const FAILED: &str = "failed";
const FIX: &str = "fix";
const FIX_IT: &str = "Fix it";
const STOPPED: &str = "Stopped reporting";
const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 0.92);
static MARK: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(MARK_PATH, Rule::NonZero));
const MARK_PATH: &str = "M4 6.4L5.4 5L11.4 11L5.4 17L4 15.6L8.6 11ZM12 17H20V19H12Z";
pub const AGENT_LIMIT: usize = 8;
pub const NAME_LIMIT: usize = 32;
pub const ID_LIMIT: usize = 128;
pub const TITLE_LIMIT: usize = 80;
pub const STEP_LIMIT: usize = 120;
pub const ERROR_LIMIT: usize = 60;
pub const LABEL_LIMIT: usize = 40;
pub const PLAN_LIMIT: usize = 20;
pub const OPTION_LIMIT: usize = 4;
pub const QUESTION_LIMIT: usize = 4;
pub const JOB_LIMIT: usize = 8;
pub const USAGE_LIMIT: usize = 4;
pub const WINDOW_LIMIT: u64 = 31 * 24 * 60;
pub const QUIET: u64 = 2 * 3600;
const LOOK_AGAIN: Duration = Duration::from_secs(60);
const FIELDS: [&str; 22] = [
    "tool",
    "session",
    "state",
    "agent",
    "title",
    "cwd",
    "step",
    "plan",
    "message",
    "question",
    "code",
    "options",
    "questions",
    "hold",
    "error",
    "background",
    "usage",
    "pid",
    "open",
    "app",
    "icon",
    "accent",
];
const SESSIONLESS: [&str; 5] = ["tool", "usage", "app", "icon", "accent"];
const ASKING: [&str; 5] = ["question", "code", "options", "questions", "hold"];
const PLAN_FIELDS: [&str; 2] = ["text", "status"];
const QUESTION_FIELDS: [&str; 3] = ["question", "options", "multi"];
const JOB_FIELDS: [&str; 2] = ["id", "label"];
const USAGE_FIELDS: [&str; 3] = ["window", "percent", "resets"];
const LOOK_FIELDS: [&str; 4] = ["tool", "app", "icon", "accent"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Working,
    Waiting,
    Done,
    Failed,
    Cancelled,
}

struct Asked {
    text: String,
    code: Option<String>,
    options: Vec<String>,
    questions: Vec<Question>,
    hold: bool,
}

struct Event {
    tool: String,
    session: Option<String>,
    state: Option<State>,
    agent: String,
    title: Option<String>,
    cwd: Option<String>,
    step: Option<String>,
    plan: Option<Vec<Step>>,
    message: Option<String>,
    asked: Option<Asked>,
    error: Option<String>,
    background: Option<Vec<(String, String)>>,
    usage: Vec<Window>,
    pid: u32,
    open: Option<String>,
    app: Option<String>,
    icon: Option<(Arc<Icon>, Value)>,
    accent: Option<(Rgba, Value)>,
}

pub struct Route;

#[derive(Default)]
pub struct Opens {
    link: Option<String>,
}

impl Data for Opens {
    fn save(&self) -> Value {
        json!({ "open": self.link })
    }

    fn restore(saved: &Value) -> Self {
        Opens { link: saved["open"].as_str().map(str::to_string) }
    }
}

impl Tool for Route {
    type Data = Opens;
    const ID: &'static str = ROUTE;
    const TITLE: &'static str = "AI agent";
    const SUMMARY: &'static str = "An AI agent your own AI connected";
    const APPS: &'static [&'static str] = &[];
    const SOURCES: &'static [&'static str] = &[];
    const INK: Rgba = WHITE;

    fn logo() -> Arc<Icon> {
        MARK.clone()
    }

    fn hear(agents: &mut Agents<Self>, route: &str, _: &str, input: &Value, reply: Reply, now: Instant) {
        if route != EVENT {
            return refuse(reply, &format!("post events to /agent/event; /agent/{route} is not a route"));
        }
        match read(input) {
            Ok(event) => play(agents, event, reply, now),
            Err(error) => refuse(reply, &error),
        }
    }

    fn open(_: &str, session: &Session<Self>) -> Action {
        if let Some(link) = &session.data.link {
            return Action::Open(link.clone());
        }
        if session.pid != 0 {
            return Action::Focus(session.pid);
        }
        Action::None
    }

    fn decide(prompt: &Prompt, index: usize) -> Option<(Value, Outcome)> {
        prompt.reply.as_ref()?;
        let note = format!("Sent to {}", prompt.extra.as_str().unwrap_or(Self::TITLE));
        if prompt.questions.is_empty() {
            let label = prompt.options.get(index)?;
            return Some((json!({ "answer": label, "index": index }), Outcome::new(true, label, &note)));
        }
        let answers: Vec<Value> = prompt
            .questions
            .iter()
            .zip(&prompt.answers)
            .map(|(asked, picked)| json!({ "question": asked.text, "picked": picked }))
            .collect();
        let first = prompt.answers.first().and_then(|picked| picked.first()).map_or("", String::as_str);
        Some((json!({ "answer": first, "answers": answers }), Outcome::new(true, &picks(&prompt.answers), &note)))
    }
}

pub struct Connected {
    core: Agents<Route>,
    icon: Value,
    accent: Value,
    heard: u64,
    looked: Cell<Option<(Instant, bool)>>,
}

impl Connected {
    fn new(slug: &str) -> Connected {
        let mut core = Agents::<Route>::default();
        core.face.id = format!("{PREFIX}{slug}");
        Connected { core, icon: Value::Null, accent: Value::Null, heard: 0, looked: Cell::new(None) }
    }

    fn apply(&mut self, mut event: Event, reply: Reply, now: Instant) {
        self.wear(&mut event);
        self.heard = clock::epoch();
        self.looked.set(None);
        play(&mut self.core, event, reply, now);
    }

    fn wear(&mut self, event: &mut Event) {
        let face = &mut self.core.face;
        face.title = event.tool.clone();
        if let Some((logo, raw)) = event.icon.take() {
            face.logo = logo;
            self.icon = raw;
        }
        if let Some((ink, raw)) = event.accent.take() {
            face.ink = ink;
            self.accent = raw;
        }
        if let Some(app) = &event.app {
            face.apps = vec![app.clone()];
        }
    }

    fn quiet(&self, now: Instant) -> bool {
        if self.heard == 0 {
            return false;
        }
        if clock::epoch() < self.heard + QUIET {
            return false;
        }
        let Some(app) = self.core.face.apps.first() else {
            return false;
        };
        self.running(app, now)
    }

    fn running(&self, app: &str, now: Instant) -> bool {
        if let Some((_, running)) = self.looked.get().filter(|(at, _)| now < *at + LOOK_AGAIN) {
            return running;
        }
        let running = !process::named(&[app.to_string()]).is_empty();
        self.looked.set(Some((now, running)));
        running
    }

    fn fix(&self) -> Item {
        let name = &self.core.face.title;
        let since = clock::local_time(self.heard);
        Item {
            key: FIX.into(),
            status: Status::new(Tone::Calm, vec![self.core.face.mark(), Part::Title(STOPPED.into())]),
            busy: false,
            source: "",
            name: String::new(),
            activity: None,
            row: Default::default(),
            ask: Some(Ask {
                text: format!(
                    "Nothing since {since}, though {name} is running. Fix it copies a prompt for your AI to check the connection against {name}'s current version."
                ),
                options: vec![FIX_IT.into()],
                ..Ask::default()
            }),
        }
    }

    fn repair(&self) -> String {
        let name = &self.core.face.title;
        let since = clock::local_time(self.heard);
        format!(
            "My {name} marble in Marbles stopped reporting: nothing has reached it since {since}, though {name} is running. Run `marbles-cli guide` and read \"Connect an AI agent\". Then check the adapter that sends {name}'s events to Marbles against {name}'s current version, and fix it."
        )
    }
}

impl Integration for Connected {
    fn id(&self) -> &str {
        self.core.id()
    }

    fn title(&self) -> &str {
        self.core.title()
    }

    fn summary(&self) -> &str {
        self.core.summary()
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        let mut event = match parse(path, body) {
            Ok(event) => event,
            Err(error) => return refuse(reply, &error),
        };
        self.heard = clock::epoch();
        self.looked.set(None);
        self.wear(&mut event);
        play(&mut self.core, event, reply, now);
    }

    fn items(&self, now: Instant) -> Vec<Item> {
        self.core.items(now)
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let mut sections = self.core.sections(now);
        if !self.quiet(now) {
            return sections;
        }
        if let Some(Section::Rows(rows)) = sections.first_mut() {
            rows.push(self.fix());
        }
        sections
    }

    fn idle(&self, now: Instant) -> Status {
        if self.quiet(now) {
            return Status::new(Tone::Calm, vec![self.core.face.mark(), Part::Title(STOPPED.into())]);
        }
        self.core.idle(now)
    }

    fn header(&self, now: Instant) -> Vec<Part> {
        self.core.header(now)
    }

    fn open(&mut self, key: &str, now: Instant) -> Action {
        if key == FIX {
            return Action::None;
        }
        self.core.open(key, now)
    }

    fn seen(&mut self, key: &str, now: Instant) {
        self.core.seen(key, now);
    }

    fn dismiss(&mut self, key: &str, now: Instant) -> bool {
        self.core.dismiss(key, now)
    }

    fn answer(&mut self, key: &str, index: usize, now: Instant) -> (Action, Option<Outcome>) {
        if key != FIX {
            return self.core.answer(key, index, now);
        }
        if index != 0 {
            return (Action::None, None);
        }
        note!("{} copied its repair prompt", self.id());
        (Action::Copy(self.repair(), Box::new(Action::None)), Some(Outcome::new(true, "Copied", "Paste it to your AI")))
    }

    fn apps(&self) -> Vec<&str> {
        self.core.apps()
    }

    fn front(&self) -> Option<u32> {
        self.core.front()
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let epoch = clock::epoch();
        let quiet = Some(self.heard + QUIET).filter(|at| self.heard != 0 && *at > epoch).map(|at| Duration::from_secs(at - epoch));
        self.core.wake(now).into_iter().chain(quiet).min()
    }

    fn save(&self, now: Instant) -> Value {
        json!({
            "tool": self.core.face.title,
            "app": self.core.face.apps.first(),
            "icon": self.icon,
            "accent": self.accent,
            "heard": self.heard,
            "agents": self.core.save(now),
        })
    }

    fn restore(&mut self, state: &Value, now: Instant) {
        let look: Map<String, Value> = LOOK_FIELDS
            .iter()
            .filter_map(|key| state.get(*key).filter(|value| !value.is_null()).map(|value| (key.to_string(), value.clone())))
            .collect();
        if let Ok(mut event) = read(&Value::Object(look)) {
            self.wear(&mut event);
        }
        self.heard = state["heard"].as_u64().unwrap_or(0);
        self.core.restore(&state["agents"], now);
    }

    fn fields(&self) -> Vec<Field> {
        self.core.fields()
    }

    fn settings(&self) -> Value {
        self.core.settings()
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        self.core.set(key, value)
    }
}

pub fn deliver(sources: &mut Vec<Box<dyn Integration>>, path: &str, body: &[u8], reply: Reply, now: Instant) {
    if path == EVENT {
        if let Ok(input) = serde_json::from_slice::<Value>(body) {
            if let Some(tool) = input["tool"].as_str().map(str::trim).filter(|tool| !tool.is_empty()) {
                let id = format!("{PREFIX}{}", slug(tool));
                if let Some(source) = sources.iter_mut().find(|source| source.id() == id) {
                    source.receive(path, body, reply, now);
                    return;
                }
            }
        }
    }
    let event = match parse(path, body) {
        Ok(event) => event,
        Err(error) => return refuse(reply, &error),
    };
    let slug = slug(&event.tool);
    let id = format!("{PREFIX}{slug}");
    if let Some(source) = sources.iter_mut().find(|source| source.id() == id) {
        source.receive(path, body, reply, now);
        return;
    }
    let connected = sources.iter().filter(|source| source.id().starts_with(PREFIX)).count();
    if connected >= AGENT_LIMIT {
        return refuse(reply, &format!("Marbles already shows {AGENT_LIMIT} connected agents, the most it holds"));
    }
    let mut agent = Connected::new(&slug);
    agent.apply(event, reply, now);
    note!("{id} connected");
    sources.push(Box::new(agent));
}

pub fn revive(sources: &mut Vec<Box<dyn Integration>>, state: &Value) {
    let Some(saved) = state.as_object() else {
        return;
    };
    for slug in saved.keys().filter_map(|key| key.strip_prefix(PREFIX)).take(AGENT_LIMIT) {
        sources.push(Box::new(Connected::new(slug)));
    }
}

fn refuse(reply: Reply, error: &str) {
    note!("agent event refused: {error}");
    reply.send(json!({ "error": error }).to_string());
}

fn parse(path: &str, body: &[u8]) -> Result<Event, String> {
    if path != EVENT {
        return Err(format!("post events to /agent/event; /agent/{path} is not a route"));
    }
    let Ok(input) = serde_json::from_slice::<Value>(body) else {
        return Err("the body must be JSON, such as {\"tool\": \"OpenCode\", \"session\": \"s1\", \"state\": \"working\"}".into());
    };
    read(&input)
}

fn play(agents: &mut Agents<Route>, event: Event, reply: Reply, now: Instant) {
    let tool = agents.face.title.clone();
    agents.limits(event.usage);
    let Some(id) = event.session else {
        return reply.send(OK.into());
    };
    let session = agents.session(&id);
    if let Some(cwd) = &event.cwd {
        session.folder(cwd);
    }
    if let Some(title) = event.title {
        session.title = title;
    }
    if event.pid != 0 {
        session.pid = event.pid;
    }
    if let Some(link) = event.open {
        session.data.link = Some(link);
    }
    if let Some(jobs) = &event.background {
        follow(session, jobs, now);
    }
    let reply = match event.state {
        Some(State::Working) => {
            session.answered(&event.agent, QUESTION);
            if !session.working() {
                session.turn(now);
            }
            Some(reply)
        }
        Some(State::Waiting) => wait(session, &tool, &event.agent, event.asked, reply),
        Some(State::Done) => {
            session.finish(now, event.message.as_deref());
            Some(reply)
        }
        Some(State::Failed) => {
            session.stop(Some(event.error.as_deref().unwrap_or(FAILED)));
            Some(reply)
        }
        Some(State::Cancelled) => {
            session.stop(None);
            Some(reply)
        }
        None => Some(reply),
    };
    if session.working() {
        if let Some(plan) = event.plan {
            session.set_plan(plan);
        }
        if let Some(step) = event.step {
            session.doing = Some(step);
        }
    }
    let asking = session.asking.len();
    note!("{} {} {:?} asking={asking} held={}", agents.face.id, short(&id), event.state, reply.is_none());
    if let Some(reply) = reply {
        reply.send(OK.into());
    }
}

fn wait(session: &mut Session<Route>, tool: &str, agent: &str, asked: Option<Asked>, reply: Reply) -> Option<Reply> {
    let Some(asked) = asked else {
        session.asking.insert(agent.to_string());
        return Some(reply);
    };
    let text = match asked.questions.first() {
        Some(first) if asked.text.is_empty() => first.text.clone(),
        _ => asked.text,
    };
    let mut prompt = Prompt::shown(agent, QUESTION, &text);
    prompt.code = asked.code;
    prompt.options = asked.options;
    prompt.questions = asked.questions;
    prompt.extra = json!(tool);
    if !asked.hold {
        session.prompt(prompt);
        return Some(reply);
    }
    prompt.reply = Some(reply);
    session.prompt(prompt);
    None
}

fn follow(session: &mut Session<Route>, jobs: &[(String, String)], now: Instant) {
    let landed: Vec<String> = session.jobs().filter(|id| !jobs.iter().any(|(job, _)| job == id)).map(str::to_string).collect();
    for id in landed {
        session.landed(&id);
    }
    for (id, label) in jobs {
        if session.jobs().any(|job| job == id) {
            continue;
        }
        session.background(id, label, now, BACKGROUND);
    }
}

fn picks(answers: &[Vec<String>]) -> String {
    match answers {
        [one] if one.is_empty() => "Nothing picked".into(),
        [one] => one.join(", "),
        many => format!("{} answers", many.len()),
    }
}

fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
            continue;
        }
        if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_string()
}

fn read(input: &Value) -> Result<Event, String> {
    let Some(map) = input.as_object() else {
        return Err("send one JSON object, such as {\"tool\": \"OpenCode\", \"session\": \"s1\", \"state\": \"working\"}".into());
    };
    custom::known(map, &FIELDS, "the event")?;
    let tool = tool(map.get("tool"))?;
    let session = id(map.get("session"), "session")?;
    if session.is_none() {
        if let Some(field) = map.keys().find(|key| !SESSIONLESS.contains(&key.as_str())) {
            return Err(format!("{field} belongs to a session; add \"session\" with the tool's own session id"));
        }
    }
    let state = state(map.get("state"))?;
    if state != Some(State::Waiting) {
        if let Some(field) = ASKING.iter().find(|field| map.contains_key(**field)) {
            return Err(format!("{field} goes with \"state\": \"waiting\""));
        }
    }
    if state != Some(State::Failed) && map.contains_key("error") {
        return Err("error goes with \"state\": \"failed\"".into());
    }
    if state != Some(State::Done) && map.contains_key("message") {
        return Err("message goes with \"state\": \"done\"; it is the agent's last reply, read for a closing question".into());
    }
    Ok(Event {
        tool,
        session,
        state,
        agent: id(map.get("agent"), "agent")?.unwrap_or_default(),
        title: line(map.get("title"), "title", TITLE_LIMIT)?,
        cwd: line(map.get("cwd"), "cwd", usize::MAX)?,
        step: line(map.get("step"), "step", STEP_LIMIT)?,
        plan: plan(map.get("plan"))?,
        message: words(map.get("message"), "message")?,
        asked: asked(map)?,
        error: line(map.get("error"), "error", ERROR_LIMIT)?,
        background: background(map.get("background"))?,
        usage: usage(map.get("usage"))?,
        pid: pid(map.get("pid"))?,
        open: map.get("open").map(custom::link).transpose()?,
        app: map.get("app").map(|value| custom::app(Some(value))).transpose()?.flatten(),
        icon: map
            .get("icon")
            .map(|value| custom::icon(Some(value)).map(|icon| icon.map(|icon| (icon, value.clone()))))
            .transpose()?
            .flatten(),
        accent: map.get("accent").map(|value| custom::accent(Some(value)).map(|ink| (ink, value.clone()))).transpose()?,
    })
}

fn tool(value: Option<&Value>) -> Result<String, String> {
    let problem = || format!("tool must name the agent in at most {NAME_LIMIT} characters, with a letter or digit, such as \"OpenCode\"");
    let name = value.and_then(Value::as_str).map(str::trim).ok_or_else(problem)?;
    if name.chars().count() > NAME_LIMIT {
        return Err(problem());
    }
    if slug(name).is_empty() {
        return Err(problem());
    }
    Ok(name.to_string())
}

fn id(value: Option<&Value>, field: &str) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let problem = || format!("{field} must be the tool's own id for it, a text of 1 to {ID_LIMIT} characters");
    let text = value.as_str().filter(|text| !text.trim().is_empty()).ok_or_else(problem)?;
    if text.chars().count() > ID_LIMIT {
        return Err(problem());
    }
    Ok(Some(text.to_string()))
}

fn words(value: Option<&Value>, field: &str) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let text = value.as_str().ok_or_else(|| format!("{field} must be text"))?;
    Ok(Some(text.to_string()))
}

fn line(value: Option<&Value>, field: &str, limit: usize) -> Result<Option<String>, String> {
    let Some(text) = words(value, field)? else {
        return Ok(None);
    };
    if text.trim().is_empty() {
        return Err(format!("{field} must not be empty; leave it out instead"));
    }
    Ok(Some(cut(&text, limit)))
}

fn state(value: Option<&Value>) -> Result<Option<State>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value.as_str() {
        Some("working") => Ok(Some(State::Working)),
        Some("waiting") => Ok(Some(State::Waiting)),
        Some("done") => Ok(Some(State::Done)),
        Some("failed") => Ok(Some(State::Failed)),
        Some("cancelled") => Ok(Some(State::Cancelled)),
        _ => Err("state must be \"working\", \"waiting\", \"done\", \"failed\" or \"cancelled\"".into()),
    }
}

fn list<'a>(value: &'a Value, field: &str, limit: usize) -> Result<&'a Vec<Value>, String> {
    let Some(list) = value.as_array() else {
        return Err(format!("{field} must be a list"));
    };
    if list.len() > limit {
        return Err(format!("{field} has {} entries; at most {limit} fit", list.len()));
    }
    Ok(list)
}

fn object<'a>(value: &'a Value, fields: &[&str], place: &str) -> Result<&'a Map<String, Value>, String> {
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with {}", fields.join(", ")));
    };
    custom::known(map, fields, place)?;
    Ok(map)
}

fn plan(value: Option<&Value>) -> Result<Option<Vec<Step>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut steps = Vec::new();
    for (index, entry) in list(value, "plan", PLAN_LIMIT)?.iter().enumerate() {
        let place = format!("plan step {}", index + 1);
        let map = object(entry, &PLAN_FIELDS, &place)?;
        let text = line(map.get("text"), &format!("{place}: text"), STEP_LIMIT)?.ok_or_else(|| format!("{place} needs text"))?;
        let mark = match map.get("status").and_then(Value::as_str) {
            Some("pending") => Mark::Waiting,
            Some("working") => Mark::Active,
            Some("done") => Mark::Done,
            _ => return Err(format!("{place}: status must be \"pending\", \"working\" or \"done\"")),
        };
        steps.push(Step { text, mark });
    }
    Ok(Some(steps))
}

fn options(value: Option<&Value>, place: &str) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let entries = list(value, place, OPTION_LIMIT)?;
    if entries.is_empty() {
        return Err(format!("{place} must hold at least one choice"));
    }
    let mut labels = Vec::new();
    for entry in entries {
        let label = entry.as_str().filter(|label| !label.trim().is_empty());
        let label = label.ok_or_else(|| format!("{place} must be a list of button labels, such as [\"Allow\", \"Deny\"]"))?;
        labels.push(cut(label, LABEL_LIMIT));
    }
    Ok(labels)
}

fn questions(value: Option<&Value>) -> Result<Vec<Question>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let entries = list(value, "questions", QUESTION_LIMIT)?;
    if entries.is_empty() {
        return Err("questions must hold at least one question".into());
    }
    let mut asked = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let place = format!("question {}", index + 1);
        let map = object(entry, &QUESTION_FIELDS, &place)?;
        let text =
            line(map.get("question"), &format!("{place}: question"), usize::MAX)?.ok_or_else(|| format!("{place} needs question"))?;
        let options = options(map.get("options"), &format!("{place}: options"))?;
        if options.is_empty() {
            return Err(format!("{place} needs options"));
        }
        let multi = flag(map.get("multi"), &format!("{place}: multi"))?;
        asked.push(Question { text, options, multi });
    }
    Ok(asked)
}

fn flag(value: Option<&Value>, field: &str) -> Result<bool, String> {
    let Some(value) = value else {
        return Ok(false);
    };
    value.as_bool().ok_or_else(|| format!("{field} must be true or false"))
}

fn asked(map: &Map<String, Value>) -> Result<Option<Asked>, String> {
    let text = line(map.get("question"), "question", usize::MAX)?;
    let questions = questions(map.get("questions"))?;
    let options = options(map.get("options"), "options")?;
    let code = line(map.get("code"), "code", usize::MAX)?;
    let hold = flag(map.get("hold"), "hold")?;
    if text.is_some() && !questions.is_empty() {
        return Err("give question or questions, not both".into());
    }
    if !questions.is_empty() && (!options.is_empty() || code.is_some()) {
        return Err("each of questions carries its own options; leave out options and code".into());
    }
    if text.is_none() && questions.is_empty() {
        if let Some(field) = ["options", "code", "hold"].iter().find(|field| map.contains_key(**field)) {
            return Err(format!("{field} needs a question"));
        }
        return Ok(None);
    }
    if hold && options.is_empty() && questions.is_empty() {
        return Err("hold needs options or questions: they are the card's buttons".into());
    }
    Ok(Some(Asked { text: text.unwrap_or_default(), code, options, questions, hold }))
}

fn background(value: Option<&Value>) -> Result<Option<Vec<(String, String)>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut jobs = Vec::new();
    for (index, entry) in list(value, "background", JOB_LIMIT)?.iter().enumerate() {
        let place = format!("background job {}", index + 1);
        let map = object(entry, &JOB_FIELDS, &place)?;
        let id = id(map.get("id"), &format!("{place}: id"))?.ok_or_else(|| format!("{place} needs id"))?;
        let label = line(map.get("label"), &format!("{place}: label"), STEP_LIMIT)?.unwrap_or_default();
        jobs.push((id, label));
    }
    Ok(Some(jobs))
}

fn usage(value: Option<&Value>) -> Result<Vec<Window>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let mut windows = Vec::new();
    for (index, entry) in list(value, "usage", USAGE_LIMIT)?.iter().enumerate() {
        let place = format!("usage {}", index + 1);
        let map = object(entry, &USAGE_FIELDS, &place)?;
        let minutes = map.get("window").and_then(Value::as_u64).filter(|minutes| (1..=WINDOW_LIMIT).contains(minutes));
        let minutes =
            minutes.ok_or_else(|| format!("{place}: window is the limit's length in minutes, 1 to {WINDOW_LIMIT}, such as 300"))?;
        let used = map.get("percent").and_then(Value::as_f64).filter(|used| (0.0..=100.0).contains(used));
        let used = used.ok_or_else(|| format!("{place}: percent is how much is used, 0 to 100"))?;
        let resets = map.get("resets").and_then(Value::as_u64).filter(|resets| *resets > 0);
        let resets = resets.ok_or_else(|| format!("{place}: resets is when the window resets, in Unix seconds"))?;
        windows.push(Window { minutes, used: used as f32, resets });
    }
    Ok(windows)
}

fn pid(value: Option<&Value>) -> Result<u32, String> {
    let Some(value) = value else {
        return Ok(0);
    };
    let pid = value.as_u64().and_then(|pid| u32::try_from(pid).ok()).filter(|pid| *pid > 0);
    pid.ok_or_else(|| "pid must be the tool's process id, such as 4242".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox;

    fn post(sources: &mut Vec<Box<dyn Integration>>, body: Value, now: Instant) -> String {
        let (reply, answer) = inbox::reply();
        deliver(sources, EVENT, body.to_string().as_bytes(), reply, now);
        answer.try_recv().unwrap_or_default()
    }

    fn connected(body: Value, now: Instant) -> Connected {
        let mut agent = Connected::new(&slug(body["tool"].as_str().unwrap_or("")));
        let (reply, _) = inbox::reply();
        agent.receive(EVENT, body.to_string().as_bytes(), reply, now);
        agent
    }

    fn this_program() -> String {
        let image = process::image(std::process::id()).unwrap_or_default();
        image.rsplit(['\\', '/']).next().unwrap_or_default().to_lowercase()
    }

    #[test]
    fn a_refused_event_says_why_and_makes_no_marble() {
        let now = Instant::now();
        let cases = [
            (json!(["working"]), "one JSON object"),
            (json!({ "session": "s1", "state": "working" }), "tool must name"),
            (json!({ "tool": "---", "session": "s1" }), "tool must name"),
            (json!({ "tool": "OpenCode", "session": "s1", "colour": "red" }), "unknown field \"colour\""),
            (json!({ "tool": "OpenCode", "state": "working" }), "state belongs to a session"),
            (json!({ "tool": "OpenCode", "session": "s1", "state": "busy" }), "state must be"),
            (json!({ "tool": "OpenCode", "session": "s1", "state": "working", "question": "Ship?" }), "question goes with"),
            (json!({ "tool": "OpenCode", "session": "s1", "state": "done", "error": "boom" }), "error goes with"),
            (json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "question": "Ship?", "hold": true }), "hold needs options"),
            (json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "options": ["Yes"] }), "options needs a question"),
            (
                json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "question": "?", "options": ["a", "b", "c", "d", "e"] }),
                "at most 4",
            ),
            (json!({ "tool": "OpenCode", "usage": [{ "window": 300, "percent": 140, "resets": 9 }] }), "percent is how much"),
            (json!({ "tool": "OpenCode", "session": "s1", "open": "file:///C:/x.exe" }), "never opens a file"),
            (json!({ "tool": "OpenCode", "app": "opencode" }), "app must name"),
            (json!({ "tool": "OpenCode", "session": "s1", "plan": [{ "text": "Fix", "status": "doing" }] }), "status must be"),
        ];
        for (body, says) in cases {
            let mut sources: Vec<Box<dyn Integration>> = Vec::new();
            let answer = post(&mut sources, body.clone(), now);
            let error = serde_json::from_str::<Value>(&answer).ok().and_then(|reply| reply["error"].as_str().map(str::to_string));
            assert!(error.as_deref().is_some_and(|error| error.contains(says)), "{body} -> {answer}");
            assert!(sources.is_empty(), "a refused event leaves no marble: {body}");
        }
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let (reply, answer) = inbox::reply();
        deliver(&mut sources, "events", b"{}", reply, now);
        assert!(answer.try_recv().unwrap_or_default().contains("/agent/event"));
    }

    #[test]
    fn each_tool_gets_one_marble_wearing_its_name_icon_and_app() {
        let now = Instant::now();
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let first = json!({ "tool": "OpenCode", "session": "s1", "state": "working", "cwd": "D:/work/shop", "app": "OpenCode.exe", "icon": "M0 0h4v4z", "accent": "#e87d0d" });
        assert_eq!(post(&mut sources, first, now), OK);
        assert_eq!(post(&mut sources, json!({ "tool": "opencode", "session": "s2", "state": "working" }), now), OK);
        assert_eq!(post(&mut sources, json!({ "tool": "Aider", "session": "a1", "state": "done" }), now), OK);
        let ids: Vec<&str> = sources.iter().map(|source| source.id()).collect();
        assert_eq!(ids, ["agent/opencode", "agent/aider"]);
        let opencode = &sources[0];
        assert_eq!(opencode.title(), "opencode", "the latest name wins");
        assert_eq!(opencode.apps(), ["opencode.exe"]);
        assert_eq!(opencode.items(now).len(), 2);
        let Some(Part::Glyph(_, ink)) = opencode.items(now)[0].status.parts.first().cloned() else {
            panic!("the row starts with the tool's own icon");
        };
        assert_eq!(ink, custom::accent(Some(&json!("#e87d0d"))).unwrap());
        for index in 2..AGENT_LIMIT {
            post(&mut sources, json!({ "tool": format!("Agent {index}"), "session": "s", "state": "working" }), now);
        }
        assert_eq!(sources.len(), AGENT_LIMIT);
        let full = post(&mut sources, json!({ "tool": "One too many", "session": "s", "state": "working" }), now);
        assert!(full.contains("at most") || full.contains("the most"), "{full}");
        assert_eq!(sources.len(), AGENT_LIMIT);
    }

    #[test]
    fn a_held_question_answers_the_waiting_request_in_the_documented_shape() {
        let now = Instant::now();
        let mut agent = connected(json!({ "tool": "OpenCode", "session": "s1", "state": "working" }), now);
        let (reply, held) = inbox::reply();
        let body = json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "question": "Ship tonight?", "options": ["Ship it", "Wait"], "hold": true });
        agent.receive(EVENT, body.to_string().as_bytes(), reply, now);
        assert!(held.try_recv().is_err(), "the request waits for the card");
        let (_, outcome) = agent.answer("s1", 1, now);
        assert_eq!(outcome, Some(Outcome::new(true, "Wait", "Sent to OpenCode")));
        assert_eq!(serde_json::from_str::<Value>(&held.recv().unwrap()).unwrap(), json!({ "answer": "Wait", "index": 1 }));

        let (reply, held) = inbox::reply();
        let body = json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "questions": [{ "question": "Which?", "options": ["A", "B"], "multi": true }], "hold": true });
        agent.receive(EVENT, body.to_string().as_bytes(), reply, now);
        agent.answer("s1", 1, now);
        agent.answer("s1", 2, now);
        let sent = serde_json::from_str::<Value>(&held.recv().unwrap()).unwrap();
        assert_eq!(sent, json!({ "answer": "B", "answers": [{ "question": "Which?", "picked": ["B"] }] }));
    }

    #[test]
    fn answering_in_the_tool_lets_the_held_request_go_empty() {
        let now = Instant::now();
        let mut agent = connected(json!({ "tool": "OpenCode", "session": "s1", "state": "working" }), now);
        let (reply, held) = inbox::reply();
        let body =
            json!({ "tool": "OpenCode", "session": "s1", "state": "waiting", "question": "Ship?", "options": ["Yes", "No"], "hold": true });
        agent.receive(EVENT, body.to_string().as_bytes(), reply, now);
        let (reply, _) = inbox::reply();
        agent.receive(EVENT, json!({ "tool": "OpenCode", "session": "s1", "state": "working" }).to_string().as_bytes(), reply, now);
        assert!(held.recv().is_err(), "the adapter's request ends with nothing, so the tool's own answer stands");
        assert_ne!(agent.items(now)[0].status.tone, Tone::Attention);
    }

    #[test]
    fn a_tool_running_but_silent_says_it_stopped_reporting_and_offers_a_repair_prompt() {
        let now = Instant::now();
        let app = this_program();
        let mut agent = connected(json!({ "tool": "OpenCode", "session": "s1", "state": "done", "app": app }), now);
        assert_eq!(agent.idle(now).summary(), "Calm []", "a tool just heard from rests on its logo");
        agent.heard = clock::epoch() - QUIET - 1;
        agent.looked.set(None);
        assert_eq!(agent.idle(now).summary(), format!("Calm [{STOPPED}]"));
        let Some(Section::Rows(rows)) = agent.sections(now).into_iter().next() else {
            panic!("the card has rows");
        };
        let fix = rows.into_iter().find(|row| row.key == FIX).expect("the card explains and offers the fix");
        assert_eq!(fix.ask.map(|ask| ask.options), Some(vec![FIX_IT.to_string()]));
        let (action, outcome) = agent.answer(FIX, 0, now);
        let Action::Copy(prompt, _) = action else {
            panic!("Fix it copies a prompt");
        };
        assert!(prompt.contains("OpenCode") && prompt.contains("Connect an AI agent"), "{prompt}");
        assert!(outcome.is_some_and(|outcome| outcome.good));

        let (reply, _) = inbox::reply();
        agent.receive(EVENT, json!({ "tool": "OpenCode", "session": "s1", "state": "working" }).to_string().as_bytes(), reply, now);
        assert_ne!(agent.idle(now).summary(), format!("Calm [{STOPPED}]"), "hearing from it again clears it");
    }

    #[test]
    fn a_silent_tool_that_is_not_running_is_just_resting() {
        let now = Instant::now();
        let mut agent = connected(json!({ "tool": "OpenCode", "session": "s1", "state": "done", "app": "no-such-agent-here.exe" }), now);
        agent.heard = clock::epoch() - QUIET - 1;
        assert_eq!(agent.idle(now).summary(), "Calm []");
        let mut unnamed = connected(json!({ "tool": "Aider", "session": "s1", "state": "done" }), now);
        unnamed.heard = clock::epoch() - QUIET - 1;
        assert_eq!(unnamed.idle(now).summary(), "Calm []", "without app Marbles can't tell it runs");
    }

    #[test]
    fn the_guide_examples_pass_the_agent_rules() {
        let guide = include_str!("../../../GUIDELINES.md").replace(
            "
", "
",
        );
        let section = guide.split("## Connect an AI agent").nth(1).expect("the guide has the recipe");
        let blocks: Vec<&str> = section.split("```json").skip(1).filter_map(|block| block.split("```").next()).collect();
        assert_eq!(blocks.len(), 4);
        for block in blocks {
            let value: Value = serde_json::from_str(block).unwrap();
            if let Err(error) = read(&value) {
                panic!(
                    "{error}
{block}"
                );
            }
        }
    }

    #[test]
    fn the_guide_states_the_limits_the_agent_route_enforces() {
        let guide = include_str!("../../../GUIDELINES.md");
        let phrases = [
            format!("At most {AGENT_LIMIT} connected agents"),
            format!("up to {NAME_LIMIT} characters: `\"OpenCode\"`"),
            format!("up to {ID_LIMIT} characters"),
            format!("up to {PLAN_LIMIT} steps"),
            format!("up to {OPTION_LIMIT} button labels"),
            format!("up to {QUESTION_LIMIT} `{{\"question\""),
            format!("each with up to {OPTION_LIMIT} options"),
            format!("cuts `title` at {TITLE_LIMIT} characters, `step`, a plan step and a job's label at {STEP_LIMIT}"),
            format!("`error` at {ERROR_LIMIT} and a button label at {LABEL_LIMIT}"),
            format!("up to {JOB_LIMIT} `{{\"id\""),
            format!("up to {USAGE_LIMIT} `{{\"window\""),
            format!("for {} hours", QUIET / 3600),
            format!("green for {} s", crate::integrations::agent::LIT.as_secs()),
            format!("for {} minutes or until", crate::integrations::agent::KEPT.as_secs() / 60),
            format!("or after {} minutes", inbox::HOLD_LIMIT.as_secs() / 60),
            format!("at least {} seconds", inbox::HOLD_LIMIT.as_secs()),
            "`working`, `waiting`, `done`, `failed` or `cancelled`".to_string(),
        ];
        for phrase in phrases {
            assert!(guide.contains(&phrase), "GUIDELINES.md no longer says \"{phrase}\": make the guide match the code");
        }
    }

    #[test]
    fn a_connected_agent_comes_back_after_a_restart() {
        let now = Instant::now();
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let body = json!({ "tool": "OpenCode", "session": "s1", "state": "working", "cwd": "D:/work/shop", "app": "opencode.exe", "icon": "M0 0h4v4z" });
        post(&mut sources, body, now);
        post(&mut sources, json!({ "tool": "OpenCode", "session": "s1", "state": "done" }), now);
        let state = json!({ "agent/opencode": sources[0].save(now), "claude": {} });
        let mut back: Vec<Box<dyn Integration>> = Vec::new();
        revive(&mut back, &state);
        assert_eq!(back.len(), 1);
        back[0].restore(&state["agent/opencode"], now);
        assert_eq!(back[0].id(), "agent/opencode");
        assert_eq!(back[0].title(), "OpenCode");
        assert_eq!(back[0].apps(), ["opencode.exe"]);
        let item = back[0].items(now).remove(0);
        assert_eq!(item.status.summary(), "Success [shop · done in 0s]");
    }
}
