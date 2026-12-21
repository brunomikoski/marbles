use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::process;
use crate::status::{
    Action, Ask, CheckItem, CheckState, Checklist, Command, Glyph, Integration, Item, Meter, Outcome, Part, Row, Section, Status, Tone,
};

pub(crate) static ROUTINE_ICON: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(ROUTINE_PATH, Rule::NonZero));
const ROUTINE_PATH: &str = "M18.364 5.636A9 9 0 1 1 12 3L12 1L15.5 4L12 7L12 5A7 7 0 1 0 16.95 7.05ZM11.1 7.5H12.9V11.1H15.5V12.9H11.1Z";
pub const ROUTINE: &str = "Routine";
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
pub(crate) const LIT: Duration = Duration::from_secs(8);
pub(crate) const KEPT: Duration = Duration::from_secs(30 * 60);
pub const BACKGROUND: Duration = Duration::from_secs(30 * 60);
const MINUTE: u64 = 60;
const SNAPSHOT_FRESH: u64 = 20 * 60;
const LIMIT_KEY: &str = "limit";
const ASK_LIMIT: usize = 160;
const COMMAND_LIMIT: usize = 80;
const QUESTION_MARKS: [char; 2] = ['?', '\u{ff1f}'];
const MARKUP: [char; 5] = ['*', '_', '>', '#', '-'];
pub(crate) const FOLLOW_UP: &str = "follow-up";
const COPY_HINT: &str = "Copies your answer and opens the session to paste it.";
const PASTE_HINT: &str = "Opens the session and sends your answer.";
const NEXT: &str = "Next";
const SEND: &str = "Send";
pub(crate) const CONNECT: &str = "connect";
pub(crate) const CONNECT_CHAT: &str = "connect-chat";
pub(crate) const DISCONNECT: &str = "disconnect";
pub(crate) const DISCONNECT_CHAT: &str = "disconnect-chat";

pub trait Data: Default {
    fn save(&self) -> Value {
        Value::Null
    }

    fn restore(_: &Value) -> Self {
        Self::default()
    }
}

impl Data for () {}

pub trait Tool: Sized {
    type Data: Data;
    const ID: &'static str;
    const TITLE: &'static str;
    const SUMMARY: &'static str;
    const APPS: &'static [&'static str];
    const SOURCES: &'static [&'static str];
    const INK: Rgba;
    const NEEDS_PID: bool = false;
    const CHAT: &'static str = "";

    fn logo() -> Arc<Icon>;
    fn hear(agents: &mut Agents<Self>, route: &str, query: &str, input: &Value, reply: Reply, now: Instant);
    fn open(key: &str, session: &Session<Self>) -> Action;

    fn sends(_: &Session<Self>) -> bool {
        false
    }

    fn decide(_: &Prompt, _: usize) -> Option<(Value, Outcome)> {
        None
    }

    fn turned(_: &str, _: u64) -> bool {
        false
    }

    fn hooked(_: &Path, _: u16) -> Option<bool> {
        None
    }

    fn hook(_: &Path, _: u16) -> Result<String, String> {
        Err(format!("Marbles can't connect {} by itself yet.", Self::TITLE))
    }

    fn chat_hooked(_: &Path, _: u16) -> Option<bool> {
        None
    }

    fn hook_chat(_: &Path, _: u16) -> Result<String, String> {
        Err(format!("Marbles can't connect {} by itself yet.", Self::CHAT))
    }

    fn unhook(_: &Path, _: u16) -> Result<String, String> {
        Err(format!("Marbles can't disconnect {} by itself yet.", Self::TITLE))
    }

    fn unhook_chat(_: &Path, _: u16) -> Result<String, String> {
        Err(format!("Marbles can't disconnect {} by itself yet.", Self::CHAT))
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
enum Link {
    #[default]
    Heard,
    Missing,
    Failed(String),
}

#[derive(Default)]
struct Door {
    reach: Option<(PathBuf, u16)>,
    link: Link,
}

impl Door {
    fn recheck(&mut self, hooked: fn(&Path, u16) -> Option<bool>) {
        let Some((dir, port)) = &self.reach else {
            return;
        };
        if hooked(dir, *port) != Some(false) {
            self.link = Link::Heard;
            return;
        }
        if self.link == Link::Heard {
            self.link = Link::Missing;
        }
    }

    fn offer(&self, key: &str, mark: Part, missing: impl FnOnce() -> [String; 3]) -> Option<Item> {
        let [title, text, button] = match &self.link {
            Link::Heard => return None,
            Link::Missing => missing(),
            Link::Failed(why) => ["Couldn't connect".to_string(), why.clone(), "Try again".to_string()],
        };
        Some(Item {
            key: key.into(),
            status: Status::new(Tone::Calm, vec![mark, Part::Title(title)]),
            busy: false,
            source: "",
            name: String::new(),
            activity: None,
            row: Default::default(),
            ask: Some(Ask { text, options: vec![button], ..Ask::default() }),
        })
    }

    fn hooked(&self, hooked: fn(&Path, u16) -> Option<bool>) -> bool {
        let Some((dir, port)) = &self.reach else {
            return false;
        };
        hooked(dir, *port) == Some(true)
    }

    fn disconnect(&mut self, name: &str, unhook: fn(&Path, u16) -> Result<String, String>) {
        let Some((dir, port)) = self.reach.clone() else {
            return;
        };
        match unhook(&dir, port) {
            Ok(said) => {
                note!("{name} disconnected from its gear: {said}");
                self.link = Link::Missing;
            }
            Err(why) => note!("{name} could not disconnect: {why}"),
        }
    }

    fn connect(&mut self, name: &str, hook: fn(&Path, u16) -> Result<String, String>) -> Option<Outcome> {
        if self.link == Link::Heard {
            return None;
        }
        let (dir, port) = self.reach.clone()?;
        match hook(&dir, port) {
            Ok(note) => {
                note!("{name} connected from its card");
                self.link = Link::Heard;
                Some(Outcome::new(true, &format!("{name} connected"), &note))
            }
            Err(why) => {
                note!("{name} could not connect: {why}");
                self.link = Link::Failed(why);
                None
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    Waiting,
    Active,
    Done,
}

impl Mark {
    pub fn named(status: &str) -> Mark {
        match status {
            "in_progress" => Mark::Active,
            "completed" | "done" | "skipped" => Mark::Done,
            _ => Mark::Waiting,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mark::Waiting => "pending",
            Mark::Active => "in_progress",
            Mark::Done => "completed",
        }
    }
}

pub struct Step {
    pub text: String,
    pub mark: Mark,
}

#[derive(Clone, Copy)]
pub struct Finished {
    pub at: Instant,
    pub took: Option<Duration>,
    seen: bool,
}

impl Finished {
    fn local_time(self, now: Instant) -> String {
        let at = clock::epoch().saturating_sub(now.saturating_duration_since(self.at).as_secs());
        clock::local_time(at)
    }
}

#[derive(Clone, Copy)]
struct Resume {
    since: Instant,
    seen: u64,
}

struct Job {
    id: String,
    label: String,
    since: Instant,
    limit: Duration,
}

impl Job {
    fn live(&self, now: Instant) -> bool {
        now < self.since + self.limit
    }

    fn save(&self, stamp: &impl Fn(Instant) -> u64) -> Value {
        json!({ "id": self.id, "label": self.label, "since": stamp(self.since), "limit": self.limit.as_secs() })
    }

    fn restore(saved: &Value, back: &impl Fn(&Value) -> Option<Instant>) -> Option<Job> {
        Some(Job {
            id: text(saved, "id").to_string(),
            label: text(saved, "label").to_string(),
            since: back(&saved["since"])?,
            limit: Duration::from_secs(saved["limit"].as_u64()?),
        })
    }
}

pub struct Choice {
    pub label: String,
    pub says: String,
}

pub struct Question {
    pub text: String,
    pub options: Vec<String>,
    pub multi: bool,
}

#[derive(PartialEq)]
enum Pick {
    Missed,
    More,
    Done,
}

#[derive(Default)]
pub struct Prompt {
    pub agent: String,
    pub tool: String,
    pub text: String,
    pub code: Option<String>,
    pub options: Vec<String>,
    pub input: Value,
    pub extra: Value,
    pub reply: Option<Reply>,
    pub questions: Vec<Question>,
    pub answers: Vec<Vec<String>>,
    pub picked: Vec<usize>,
}

impl Prompt {
    pub fn shown(agent: &str, tool: &str, text: &str) -> Prompt {
        Prompt { agent: agent.to_string(), tool: tool.to_string(), text: text.to_string(), ..Prompt::default() }
    }

    fn ask(&self) -> Ask {
        let held = self.reply.is_some();
        if let Some(question) = self.questions.get(self.answers.len()).filter(|_| held) {
            return self.question(question);
        }
        let code = self.code.as_deref().map(|code| cut(code, ASK_LIMIT)).filter(|code| !code.is_empty());
        let options = match held {
            true => self.options.clone(),
            false => Vec::new(),
        };
        Ask { text: cut(&self.text, ASK_LIMIT), code, options, held, ..Ask::default() }
    }

    fn question(&self, question: &Question) -> Ask {
        let count = self.questions.len();
        let at = self.answers.len() + 1;
        let confirm = match (question.multi, at == count) {
            (false, _) => None,
            (true, false) => Some(NEXT.to_string()),
            (true, true) => Some(SEND.to_string()),
        };
        Ask {
            text: cut(&question.text, ASK_LIMIT),
            options: question.options.clone(),
            held: true,
            step: (count > 1).then_some((at, count)),
            confirm,
            picked: self.picked.clone(),
            ..Ask::default()
        }
    }

    fn pick(&mut self, index: usize) -> Pick {
        let Some(question) = self.questions.get(self.answers.len()) else {
            return Pick::Done;
        };
        let count = question.options.len();
        if question.multi && index < count {
            match self.picked.iter().position(|&picked| picked == index) {
                Some(at) => {
                    self.picked.remove(at);
                }
                None => self.picked.push(index),
            }
            return Pick::More;
        }
        let labels = match question.multi {
            true if index == count => {
                question.options.iter().enumerate().filter(|(i, _)| self.picked.contains(i)).map(|(_, label)| label.clone()).collect()
            }
            false if index < count => vec![question.options[index].clone()],
            _ => return Pick::Missed,
        };
        self.picked.clear();
        self.answers.push(labels);
        match self.answers.len() == self.questions.len() {
            true => Pick::Done,
            false => Pick::More,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub minutes: u64,
    pub used: f32,
    pub resets: u64,
}

impl Window {
    pub fn read(minutes: u64, value: &Value) -> Option<Window> {
        let used = ["used_percentage", "usedPercentage", "used_percent"].iter().find_map(|key| value[*key].as_f64())?;
        if !used.is_finite() {
            return None;
        }
        let resets = ["resets_at", "resetsAt"].iter().find_map(|key| value[*key].as_f64())?;
        Some(Window { minutes, used: used.clamp(0.0, 100.0) as f32, resets: resets as u64 })
    }

    fn live(&self, epoch: u64) -> bool {
        self.resets > epoch
    }

    fn label(&self) -> String {
        match self.minutes {
            300 => "5-hour".into(),
            10080 => "Weekly".into(),
            n if n > 0 && n % 1440 == 0 => format!("{}-day", n / 1440),
            n if n > 0 && n % 60 == 0 => format!("{}-hour", n / 60),
            n => format!("{n}-minute"),
        }
    }

    fn short(&self) -> String {
        match self.minutes {
            n if n > 0 && n % 1440 == 0 => format!("{}d", n / 1440),
            n if n > 0 && n % 60 == 0 => format!("{}h", n / 60),
            n => format!("{n}m"),
        }
    }

    fn save(&self) -> Value {
        json!({ "minutes": self.minutes, "used_percentage": self.used, "resets_at": self.resets })
    }
}

pub struct Face {
    pub id: String,
    pub title: String,
    pub logo: Arc<Icon>,
    pub ink: Rgba,
    pub apps: Vec<String>,
}

impl Face {
    pub fn of<T: Tool>() -> Face {
        Face {
            id: T::ID.to_string(),
            title: T::TITLE.to_string(),
            logo: T::logo(),
            ink: T::INK,
            apps: T::APPS.iter().map(|app| app.to_string()).collect(),
        }
    }

    pub fn mark(&self) -> Part {
        Part::Glyph(Glyph::Icon(self.logo.clone()), self.ink)
    }
}

pub struct Session<T: Tool> {
    pub project: String,
    pub title: String,
    pub transcript: String,
    pub source: &'static str,
    pub pid: u32,
    pub plan: Vec<Step>,
    pub focus: Option<String>,
    pub doing: Option<String>,
    pub prompted: Option<Instant>,
    resume: Option<Resume>,
    jobs: Vec<Job>,
    rested: bool,
    pub asking: HashSet<String>,
    pub pending: Option<Prompt>,
    pub question: Option<String>,
    stopped: u64,
    pub choices: Vec<Choice>,
    pub finished: Option<Finished>,
    pub failed: Option<String>,
    pub data: T::Data,
}

impl<T: Tool> Default for Session<T> {
    fn default() -> Self {
        Session {
            project: String::new(),
            title: String::new(),
            transcript: String::new(),
            source: "",
            pid: 0,
            plan: Vec::new(),
            focus: None,
            doing: None,
            prompted: None,
            resume: None,
            jobs: Vec::new(),
            rested: false,
            asking: HashSet::new(),
            pending: None,
            question: None,
            stopped: 0,
            choices: Vec::new(),
            finished: None,
            failed: None,
            data: T::Data::default(),
        }
    }
}

impl<T: Tool> Session<T> {
    pub fn folder(&mut self, path: &str) {
        if !self.project.is_empty() {
            return;
        }
        self.project = folder(path);
    }

    pub fn routine(&self) -> bool {
        self.source == ROUTINE
    }

    pub fn ran(&self) -> bool {
        self.routine() && self.finished.is_some()
    }

    fn live(&self) -> bool {
        self.pid == 0 || process::alive(self.pid)
    }

    fn shown(&self) -> bool {
        if self.ran() {
            return true;
        }
        self.live()
    }

    fn stays(&self) -> Option<Duration> {
        match self.routine() {
            true => None,
            false => Some(KEPT),
        }
    }

    fn kept(&self, now: Instant) -> Option<Finished> {
        let finished = self.finished?;
        let Some(stays) = self.stays() else {
            return Some(finished);
        };
        Some(finished).filter(|f| now < f.at + stays)
    }

    fn icon(&self, face: &Face, ink: Rgba) -> Part {
        match self.routine() {
            true => Part::Glyph(Glyph::Icon(ROUTINE_ICON.clone()), ink),
            false => face.mark(),
        }
    }

    pub fn name(&self) -> String {
        self.named(T::TITLE)
    }

    fn named(&self, fallback: &str) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        if !self.project.is_empty() {
            return self.project.clone();
        }
        fallback.to_string()
    }

    pub fn turn(&mut self, now: Instant) {
        self.nudge();
        self.prompted = Some(now);
        self.resume = None;
        self.plan.clear();
        self.focus = None;
        self.doing = None;
    }

    pub fn nudge(&mut self) {
        self.unasked();
        self.ask_over();
        self.rested = false;
        self.finished = None;
        self.failed = None;
    }

    pub fn busy(&mut self, now: Instant) {
        if self.working() {
            return;
        }
        let since = match self.prompted {
            Some(at) => at,
            None => self.carried().unwrap_or(now),
        };
        self.prompted = Some(since);
        self.rested = false;
        self.finished = None;
        self.failed = None;
        self.ask_over();
    }

    pub fn finish(&mut self, now: Instant, said: Option<&str>) {
        self.unasked();
        if self.finished.is_some() {
            self.ask_over();
        }
        self.failed = None;
        self.focus = None;
        self.stopped = written(&self.transcript);
        if self.question.is_none() {
            self.question = said.and_then(asked);
        }
        if self.question.is_none() && self.behind(now).next().is_some() {
            self.rest(now);
            return;
        }
        self.doing = None;
        self.rested = false;
        let took = self.prompted.take().or_else(|| self.carried()).map(|at| now - at);
        self.finished = Some(Finished { at: now, took, seen: false });
    }

    pub fn rest(&mut self, now: Instant) {
        let since = match self.prompted {
            Some(at) => at,
            None => self.carried().unwrap_or(now),
        };
        self.prompted = Some(since);
        self.rested = true;
        self.doing = None;
        self.finished = Some(Finished { at: now, took: Some(now - since), seen: false });
    }

    pub fn working(&self) -> bool {
        self.prompted.is_some() && !self.rested
    }

    pub fn background(&mut self, id: &str, label: &str, now: Instant, limit: Duration) {
        self.jobs.retain(|job| job.id != id && job.live(now));
        self.jobs.push(Job { id: id.to_string(), label: label.to_string(), since: now, limit });
    }

    pub fn landed(&mut self, id: &str) {
        self.jobs.retain(|job| job.id != id);
    }

    pub fn jobs(&self) -> impl Iterator<Item = &str> {
        self.jobs.iter().map(|job| job.id.as_str())
    }

    fn behind(&self, now: Instant) -> impl Iterator<Item = &Job> {
        self.jobs.iter().filter(move |job| job.live(now))
    }

    fn occupied(&self, now: Instant) -> bool {
        self.working() || self.behind(now).next().is_some()
    }

    pub fn stop(&mut self, failed: Option<&str>) {
        self.unasked();
        self.ask_over();
        self.finished = None;
        self.doing = None;
        self.focus = None;
        self.prompted = None;
        self.rested = false;
        self.resume = None;
        self.failed = failed.map(str::to_string);
    }

    pub fn prompt(&mut self, prompt: Prompt) {
        self.clear_result();
        self.asking.insert(prompt.agent.clone());
        self.pending = Some(prompt);
    }

    pub fn answered(&mut self, agent: &str, tool: &str) {
        self.asking.remove(agent);
        if self.pending.as_ref().is_some_and(|p| p.agent == agent && p.tool == tool) {
            self.pending = None;
        }
    }

    pub fn unasked(&mut self) {
        self.asking.clear();
        self.pending = None;
    }

    pub fn ask_over(&mut self) {
        self.question = None;
        self.choices.clear();
        if self.finished.is_some_and(|f| f.seen) {
            self.finished = None;
        }
    }

    fn closing(&self, now: Instant) -> bool {
        self.question.is_some() && self.finished.is_some_and(|f| !f.seen || self.kept(now).is_some())
    }

    fn dismissible(&self, now: Instant) -> bool {
        if self.working() {
            return false;
        }
        if !self.asking.is_empty() {
            return false;
        }
        self.closing(now) || self.failed.is_some() || (self.ran() && !self.occupied(now))
    }

    fn clear_result(&mut self) {
        self.ask_over();
        self.finished = None;
        self.failed = None;
    }

    pub fn wrap(&mut self, question: Option<String>, choices: Vec<Choice>) {
        self.question = question;
        self.choices = choices;
    }

    pub fn set_plan(&mut self, steps: Vec<Step>) {
        let before = self.active().map(|(i, text)| (i, text.to_string()));
        self.plan = steps;
        let after = self.active().map(|(i, text)| (i, text.to_string()));
        if after != before {
            self.focus = None;
        }
    }

    fn active(&self) -> Option<(usize, &str)> {
        let index = self.plan.iter().position(|step| step.mark == Mark::Active)?;
        Some((index, self.plan[index].text.as_str()))
    }

    pub fn activity(&self, now: Instant) -> Option<String> {
        if self.ran() && self.prompted.is_none() && self.asking.is_empty() {
            let took = self.finished.and_then(|f| f.took).map(|took| format!("Took {}. ", span(took))).unwrap_or_default();
            return Some(format!("{took}Click to open the run."));
        }
        if !self.asking.is_empty() {
            return None;
        }
        if !self.working() {
            self.behind(now).next()?;
            if let Some(job) = self.behind(now).filter(|job| !job.label.is_empty()).last() {
                return Some(job.label.clone());
            }
        }
        if let Some((i, step)) = self.active() {
            let label = self.focus.as_deref().unwrap_or(step);
            return Some(format!("{}/{} \u{b7} {label}", i + 1, self.plan.len()));
        }
        if let Some(focus) = &self.focus {
            return Some(focus.clone());
        }
        self.doing.clone()
    }

    fn status(&self, face: &Face, now: Instant) -> Option<Status> {
        let title = Part::Title(self.named(&face.title));
        let icon = self.icon(face, face.ink);
        if !self.asking.is_empty() {
            return Some(Status::new(Tone::Attention, vec![icon, title, Part::Detail("needs you".into()), Part::Beacon]));
        }
        if let Some(reason) = &self.failed {
            return Some(Status::new(Tone::Alert, vec![icon, title, Part::Detail(reason.clone())]));
        }
        if let Some(at) = self.prompted.filter(|_| self.working()) {
            let detail = self.activity(now).unwrap_or_else(|| working(now - at));
            return Some(Status::new(Tone::Calm, vec![icon, title, Part::Detail(detail)]));
        }
        if self.closing(now) {
            return Some(Status::new(Tone::Attention, vec![icon, title, Part::Detail(FOLLOW_UP.into()), Part::Beacon]));
        }
        let behind = self.behind(now).count();
        if behind > 0 {
            return Some(Status::new(Tone::Calm, vec![icon, title, Part::Detail(in_background(behind))]));
        }
        let finished = self.kept(now)?;
        let tone = if now < finished.at + LIT { Tone::Success } else { Tone::Calm };
        if self.routine() {
            let detail = format!("ran {}", finished.local_time(now));
            return Some(Status::new(tone, vec![self.icon(face, GREEN), title, Part::Detail(detail)]));
        }
        let detail = match finished.took {
            Some(took) => format!("done in {}", span(took)),
            None => "done".to_string(),
        };
        Some(Status::new(tone, vec![Part::Glyph(Glyph::Check, GREEN), title, Part::Detail(detail)]))
    }

    fn ask(&self, key: &str, now: Instant) -> Option<Ask> {
        if let Some(pending) = self.pending.as_ref().filter(|_| !self.asking.is_empty()) {
            return Some(pending.ask());
        }
        if self.working() {
            return None;
        }
        if !self.closing(now) {
            return None;
        }
        let question = self.question.as_deref().filter(|q| !q.is_empty())?;
        let open = match T::open(key, self) {
            Action::None => None,
            Action::Focus(_) => Some("Show window"),
            _ => Some("Open chat"),
        };
        let options: Vec<_> = self.choices.iter().filter(|_| open.is_some()).map(|c| c.label.clone()).collect();
        let open_label = open.filter(|_| options.is_empty());
        let hint = match T::sends(self) {
            true => PASTE_HINT,
            false => COPY_HINT,
        };
        let hint = (!options.is_empty()).then(|| hint.to_string());
        Some(Ask { text: cut(question, ASK_LIMIT), open_label, options, hint, ..Ask::default() })
    }

    fn reply(&self, key: &str, index: usize) -> Action {
        if self.working() {
            return Action::None;
        }
        if self.question.is_none() {
            return Action::None;
        }
        let Some(choice) = self.choices.get(index) else {
            return Action::None;
        };
        match T::open(key, self) {
            Action::None => Action::None,
            then => Action::Copy(choice.says.clone(), Box::new(then)),
        }
    }

    fn replied(&self, index: usize) -> Outcome {
        let label = self.choices.get(index).map_or("", |choice| choice.label.as_str());
        match T::sends(self) {
            true => Outcome::new(true, label, "Sending it to the session"),
            false => Outcome::new(true, label, "Copied, ready to paste in the session"),
        }
    }

    fn carried(&mut self) -> Option<Instant> {
        let resume = self.resume.take()?;
        if T::turned(&self.transcript, resume.seen) {
            return None;
        }
        Some(resume.since)
    }

    fn save(&self, stamp: &impl Fn(Instant) -> u64) -> Value {
        let plan: Vec<Value> = self.plan.iter().map(|s| json!({ "content": s.text, "status": s.mark.name() })).collect();
        let finished = self.finished.map(|f| json!({ "at": stamp(f.at), "took": f.took.map(|t| t.as_secs()), "seen": f.seen }));
        let seen = written(&self.transcript);
        let working = self.prompted.map(|since| Resume { since, seen }).or(self.resume);
        let working = working.map(|resume| json!({ "since": stamp(resume.since), "seen": resume.seen }));
        json!({
            "project": self.project,
            "title": self.title,
            "transcript": self.transcript,
            "plan": plan,
            "source": self.source,
            "pid": self.pid,
            "asking": self.asking,
            "waiting": self.question.is_some().then_some(self.stopped),
            "working": working,
            "behind": self.jobs.iter().map(|job| job.save(stamp)).collect::<Vec<_>>(),
            "finished": finished,
            "failed": self.failed,
            "data": self.data.save(),
        })
    }

    fn restore(saved: &Value, back: &impl Fn(&Value) -> Option<Instant>) -> Session<T> {
        let finished = &saved["finished"];
        let working = &saved["working"];
        let plan = saved["plan"].as_array().into_iter().flatten();
        let transcript = text(saved, "transcript").to_string();
        // Older docks kept a waiting flag after clearing the result it belonged to.
        let stopped = saved["waiting"].as_u64().filter(|_| finished["at"].is_u64());
        Session {
            project: text(saved, "project").to_string(),
            title: text(saved, "title").to_string(),
            question: stopped.filter(|&at| !T::turned(&transcript, at)).map(|_| String::new()),
            stopped: stopped.unwrap_or(0),
            transcript,
            source: source::<T>(text(saved, "source")),
            pid: saved["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok()).unwrap_or(0),
            plan: plan.map(|s| Step { text: text(s, "content").to_string(), mark: Mark::named(text(s, "status")) }).collect(),
            asking: saved["asking"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
            resume: back(&working["since"]).map(|since| Resume { since, seen: working["seen"].as_u64().unwrap_or(0) }),
            jobs: saved["behind"].as_array().into_iter().flatten().filter_map(|job| Job::restore(job, back)).collect(),
            finished: back(&finished["at"]).map(|at| Finished {
                at,
                took: finished["took"].as_u64().map(Duration::from_secs),
                seen: finished["seen"].as_bool().unwrap_or(false),
            }),
            failed: saved["failed"].as_str().map(str::to_string),
            data: T::Data::restore(&saved["data"]),
            ..Session::default()
        }
    }
}

pub struct Agents<T: Tool> {
    pub face: Face,
    pub sessions: BTreeMap<String, Session<T>>,
    pub windows: Vec<Window>,
    limits_at: String,
    snapshot: Option<u64>,
    heard: u64,
    pub limited: bool,
    door: Door,
    chat: Door,
}

impl<T: Tool> Default for Agents<T> {
    fn default() -> Self {
        Agents {
            face: Face::of::<T>(),
            sessions: BTreeMap::new(),
            windows: Vec::new(),
            limits_at: String::new(),
            snapshot: None,
            heard: 0,
            limited: false,
            door: Door::default(),
            chat: Door::default(),
        }
    }
}

impl<T: Tool> Agents<T> {
    pub fn session(&mut self, id: &str) -> &mut Session<T> {
        self.sessions.entry(id.to_string()).or_default()
    }

    pub fn limits(&mut self, windows: impl IntoIterator<Item = Window>) {
        for window in windows {
            if self.snapshot.take().is_some() {
                self.windows.clear();
            }
            self.heard = clock::epoch();
            self.windows.retain(|w| w.minutes != window.minutes);
            self.windows.push(window);
        }
        self.windows.sort_by_key(|w| w.minutes);
    }

    pub fn limits_at(&mut self, stamp: &str, windows: impl IntoIterator<Item = Window>) {
        if stamp.is_empty() {
            return;
        }
        if stamp < self.limits_at.as_str() {
            return;
        }
        self.limits_at = stamp.to_string();
        self.limits(windows);
    }

    pub fn snapshot(&mut self, taken: u64, mut windows: Vec<Window>) {
        if windows.is_empty() {
            return;
        }
        if taken <= self.heard {
            return;
        }
        windows.sort_by_key(|w| w.minutes);
        self.windows = windows;
        self.heard = taken;
        self.snapshot = Some(taken);
    }

    fn stale(&self, epoch: u64) -> bool {
        self.snapshot.is_some_and(|taken| epoch >= taken + SNAPSHOT_FRESH)
    }

    fn note(&self, window: &Window) -> String {
        match self.snapshot {
            Some(taken) => format!("as of {}", clock::local_time(taken)),
            None => format!("resets {}", clock::local_time(window.resets)),
        }
    }

    pub fn window(&self, minutes: u64) -> Option<Window> {
        self.windows.iter().copied().find(|w| w.minutes == minutes)
    }

    fn live_windows(&self) -> impl Iterator<Item = Window> + '_ {
        let epoch = clock::epoch();
        self.windows.iter().copied().filter(move |w| w.live(epoch))
    }

    fn blocked_until(&self) -> Option<Option<u64>> {
        let now = clock::epoch();
        let full = self.windows.iter().filter(|w| w.used >= 100.0 && w.resets > now).map(|w| w.resets).max();
        if full.is_some() {
            return Some(full.filter(|_| self.snapshot.is_none()));
        }
        if !self.limited {
            return None;
        }
        let resets = self.windows.first().map(|w| w.resets);
        if resets.is_some_and(|at| at <= now) {
            return None;
        }
        Some(resets.filter(|_| self.snapshot.is_none()))
    }

    fn prune(&mut self, now: Instant) {
        self.sessions.retain(|_, session| {
            if !session.shown() {
                return false;
            }
            if session.finished.is_some()
                && session.kept(now).is_none()
                && !session.closing(now)
                && !session.occupied(now)
                && session.asking.is_empty()
            {
                session.clear_result();
                return session.pid != 0;
            }
            true
        });
    }

    fn status(&self, session: &Session<T>, now: Instant) -> Option<Status> {
        if !session.shown() {
            return None;
        }
        session.status(&self.face, now)
    }

    pub fn reach(&mut self, dir: PathBuf, port: u16) {
        self.door.reach = Some((dir, port));
        self.door.recheck(T::hooked);
    }

    pub fn reach_chat(&mut self, dir: PathBuf, port: u16) {
        self.chat.reach = Some((dir, port));
        self.chat.recheck(T::chat_hooked);
    }

    fn plan_checklist(&self, now: Instant) -> Option<Checklist> {
        let session = self.sessions.values().filter(|s| s.shown() && session_active_plan(s)).max_by_key(|s| s.prompted)?;
        let live = self.sessions.values().filter(|s| self.status(s, now).is_some()).count();
        let heading = if live <= 1 { "Plan".to_string() } else { session.named(&self.face.title) };
        let done = session.plan.iter().filter(|s| s.mark == Mark::Done).count();
        let detail = format!("{done}/{}", session.plan.len());
        let cap = 6usize;
        let start = if session.plan.len() <= cap {
            0
        } else {
            let focus = session.plan.iter().position(|s| s.mark == Mark::Active).unwrap_or(session.plan.len() - 1);
            focus.saturating_sub(2).min(session.plan.len() - cap)
        };
        let items = session.plan[start..(start + cap).min(session.plan.len())]
            .iter()
            .enumerate()
            .map(|(offset, step)| CheckItem {
                key: format!("plan-{}", start + offset),
                label: step.text.clone(),
                state: match step.mark {
                    Mark::Waiting => CheckState::Pending,
                    Mark::Active => CheckState::Active,
                    Mark::Done => CheckState::Done,
                },
                tag: String::new(),
                clickable: false,
            })
            .collect();
        Some(Checklist { heading, detail, items, accent: Some(self.face.ink) })
    }

    fn offers(&self) -> Vec<Item> {
        let title = &self.face.title;
        let tool = self.door.offer(CONNECT, self.face.mark(), || {
            [
                "Not connected yet".to_string(),
                format!("To show your {title} sessions here, Marbles adds a few lines to its settings. It backs them up first."),
                format!("Connect {title}"),
            ]
        });
        let chat = self.chat.offer(CONNECT_CHAT, self.face.mark(), || {
            [
                "Marbles from chats".to_string(),
                format!("To let a chat in {} make marbles for you, Marbles adds itself to its settings. It backs them up first.", T::CHAT),
                format!("Connect {}", T::CHAT),
            ]
        });
        tool.into_iter().chain(chat).collect()
    }
}

impl<T: Tool> Integration for Agents<T> {
    fn id(&self) -> &str {
        &self.face.id
    }

    fn title(&self) -> &str {
        &self.face.title
    }

    fn summary(&self) -> &str {
        T::SUMMARY
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        let (route, query) = path.split_once('?').unwrap_or((path, ""));
        let Ok(input) = serde_json::from_slice::<Value>(body) else {
            note!("{}: unreadable {route} body ({} bytes)", T::ID, body.len());
            return;
        };
        self.prune(now);
        T::hear(self, route, query, &input, reply, now);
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
                row: Default::default(),
                ask: None,
            });
        }
        for (id, session) in &self.sessions {
            let Some(status) = self.status(session, now) else {
                continue;
            };
            items.push(Item {
                key: id.clone(),
                status,
                busy: session.occupied(now),
                source: session.source,
                name: session.named(&self.face.title),
                activity: session.activity(now),
                row: Row { dismissible: session.dismissible(now), ..Row::default() },
                ask: session.ask(id, now),
            });
        }
        items
    }

    fn idle(&self, _: Instant) -> Status {
        if self.door.link != Link::Heard {
            return Status::new(Tone::Calm, vec![self.face.mark(), Part::Title("Connect".into())]);
        }
        if self.stale(clock::epoch()) {
            return Status::new(Tone::Calm, vec![self.face.mark()]);
        }
        let Some(w) = self.live_windows().next() else {
            return Status::new(Tone::Calm, vec![self.face.mark()]);
        };
        Status::new(
            Tone::Calm,
            vec![self.face.mark(), Part::Detail(w.short()), Part::Title(format!("{:.0}%", w.used)), Part::Usage(w.used / 100.0)],
        )
    }

    fn header(&self, now: Instant) -> Vec<Part> {
        let live = self.sessions.values().filter(|s| self.status(s, now).is_some()).count();
        match live {
            0 => Vec::new(),
            1 => vec![Part::Detail("1 session".into())],
            n => vec![Part::Detail(format!("{n} sessions"))],
        }
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let mut rows = self.items(now);
        for item in &mut rows {
            item.row.owner = Some(self.face.title.clone());
            let Some(session) = self.sessions.get(&item.key) else {
                continue;
            };
            if item.row.dismissible && session.closing(now) {
                item.row.detail = session.finished.map(|f| format!("asked {}", f.local_time(now)));
            } else if let Some(at) = session.prompted.filter(|_| session.working() && item.activity.is_some()) {
                item.row.detail = Some(working(now - at));
                item.row.next_change = Some(next_minute(at, now));
            }
        }
        rows.extend(self.offers());
        let mut sections = vec![Section::Rows(rows)];
        if let Some(plan) = self.plan_checklist(now) {
            sections.push(Section::Checklist(Box::new(plan)));
        }
        let meters: Vec<Meter> = self
            .live_windows()
            .map(|w| Meter {
                key: w.label(),
                label: w.label(),
                used: w.used / 100.0,
                pending: None,
                value: format!("{:.0}%", w.used),
                note: self.note(&w),
            })
            .collect();
        if !meters.is_empty() {
            sections.push(Section::Meters(meters));
        }
        sections
    }

    fn apps(&self) -> Vec<&str> {
        self.face.apps.iter().map(String::as_str).collect()
    }

    fn front(&self) -> Option<u32> {
        if self.door.link != Link::Heard {
            return None;
        }
        let last = self
            .sessions
            .values()
            .filter(|session| session.pid != 0 && session.live())
            .max_by_key(|session| session.finished.map(|f| f.at));
        if let Some(session) = last {
            return Some(session.pid);
        }
        self.face.apps.iter().find_map(|app| process::app_window(app))
    }

    fn pids(&self) -> Vec<u32> {
        let mut pids: Vec<u32> =
            self.sessions.values().filter(|session| session.pid != 0 && session.live()).map(|session| session.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        let Some(session) = self.sessions.get_mut(key) else {
            return Action::None;
        };
        let action = T::open(key, session);
        if action != Action::None && !session.working() && session.asking.is_empty() {
            session.clear_result();
        }
        action
    }

    fn dismiss(&mut self, key: &str, now: Instant) -> bool {
        let Some(session) = self.sessions.get_mut(key).filter(|s| s.dismissible(now)) else {
            return false;
        };
        session.clear_result();
        true
    }

    fn seen(&mut self, key: &str, _: Instant) {
        if key == CONNECT {
            self.door.recheck(T::hooked);
            return;
        }
        if key == CONNECT_CHAT {
            self.chat.recheck(T::chat_hooked);
            return;
        }
        let Some(session) = self.sessions.get_mut(key) else {
            return;
        };
        if session.routine() {
            return;
        }
        if session.question.is_some() {
            if let Some(finished) = &mut session.finished {
                finished.seen = true;
            }
            return;
        }
        session.finished = None;
    }

    fn commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        if self.door.hooked(T::hooked) {
            commands.push(Command { key: DISCONNECT.into(), label: format!("Disconnect {}", self.face.title) });
        }
        if self.chat.hooked(T::chat_hooked) {
            commands.push(Command { key: DISCONNECT_CHAT.into(), label: format!("Disconnect {}", T::CHAT) });
        }
        commands
    }

    fn command(&mut self, key: &str, _: Instant) -> Action {
        if key == DISCONNECT {
            self.door.disconnect(&self.face.title, T::unhook);
        }
        if key == DISCONNECT_CHAT {
            self.chat.disconnect(T::CHAT, T::unhook_chat);
        }
        Action::None
    }

    fn answer(&mut self, key: &str, index: usize, now: Instant) -> (Action, Option<Outcome>) {
        if key == CONNECT {
            return match index {
                0 => (Action::None, self.door.connect(&self.face.title, T::hook)),
                _ => (Action::None, None),
            };
        }
        if key == CONNECT_CHAT {
            return match index {
                0 => (Action::None, self.chat.connect(T::CHAT, T::hook_chat)),
                _ => (Action::None, None),
            };
        }
        let Some(session) = self.sessions.get_mut(key) else {
            return (Action::None, None);
        };
        if session.asking.is_empty() {
            if !session.closing(now) {
                return (Action::None, None);
            }
            let reply = session.reply(key, index);
            note!("{} closing answer {} #{index}: {}", T::ID, short(key), reply != Action::None);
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
        if pending.reply.is_some() && pending.pick(index) != Pick::Done {
            note!("{} picked {} {} #{index}", T::ID, short(key), pending.tool);
            session.pending = Some(pending);
            return (Action::None, None);
        }
        let Some((decision, outcome)) = T::decide(&pending, index) else {
            session.pending = Some(pending);
            return (Action::None, None);
        };
        let Some(reply) = pending.reply.take() else {
            return (Action::None, None);
        };
        reply.send(decision.to_string());
        session.asking.remove(&pending.agent);
        note!("{} answered {} {} with {}", T::ID, short(key), pending.tool, outcome.title);
        (Action::None, Some(outcome))
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let mut waits = Vec::new();
        for session in self.sessions.values() {
            if !session.shown() {
                continue;
            }
            if let Some(f) = session.finished {
                waits.extend((f.at + LIT).checked_duration_since(now));
                if let Some(stays) = session.stays() {
                    waits.extend((f.at + stays).checked_duration_since(now));
                }
            }
            if let Some(at) = session.prompted.filter(|_| session.working()) {
                if session.activity(now).is_none() {
                    waits.push(next_minute(at, now) - now);
                }
            }
            waits.extend(session.behind(now).map(|job| (job.since + job.limit).saturating_duration_since(now)));
        }
        let epoch = clock::epoch();
        let resets = self.live_windows().map(|w| Duration::from_secs(w.resets - epoch + 1));
        let aging = self.snapshot.map(|taken| taken + SNAPSHOT_FRESH).filter(|at| *at > epoch).map(|at| Duration::from_secs(at - epoch));
        waits.into_iter().chain(resets).chain(aging).min()
    }

    fn save(&self, now: Instant) -> Value {
        let epoch = clock::epoch();
        let stamp = |at: Instant| epoch.saturating_sub(now.saturating_duration_since(at).as_secs());
        let sessions: Map<String, Value> = self
            .sessions
            .iter()
            .filter(|(_, s)| !T::NEEDS_PID || s.pid != 0 || s.ran())
            .filter(|(_, s)| s.resume.is_some() || self.status(s, now).is_some())
            .map(|(id, s)| (id.clone(), s.save(&stamp)))
            .collect();
        let windows: Vec<Value> = self.live_windows().map(|w| w.save()).collect();
        json!({ "sessions": sessions, "windows": windows, "limits_at": self.limits_at, "snapshot": self.snapshot, "heard": self.heard })
    }

    fn restore(&mut self, state: &Value, now: Instant) {
        let epoch = clock::epoch();
        let back = |at: &Value| at.as_u64().and_then(|at| now.checked_sub(Duration::from_secs(epoch.saturating_sub(at))));
        let windows = state["windows"].as_array().into_iter().flatten();
        self.windows = windows.filter_map(|w| Window::read(w["minutes"].as_u64()?, w)).filter(|w| w.live(epoch)).collect();
        self.windows.sort_by_key(|w| w.minutes);
        self.limits_at = text(state, "limits_at").to_string();
        self.snapshot = state["snapshot"].as_u64();
        self.heard = state["heard"].as_u64().unwrap_or(0);
        for (id, saved) in state["sessions"].as_object().into_iter().flatten() {
            let session = Session::<T>::restore(saved, &back);
            if T::NEEDS_PID && session.pid == 0 && !session.ran() {
                continue;
            }
            if !session.shown() {
                continue;
            }
            if self.status(&session, now).is_none() && session.resume.is_none() {
                continue;
            }
            self.sessions.insert(id.clone(), session);
        }
        note!("{} restored {} sessions", T::ID, self.sessions.len());
    }
}

fn source<T: Tool>(tag: &str) -> &'static str {
    if tag == ROUTINE {
        return ROUTINE;
    }
    T::SOURCES.iter().copied().find(|s| *s == tag).unwrap_or("")
}

fn session_active_plan<T: Tool>(s: &Session<T>) -> bool {
    s.working() && s.asking.is_empty() && !s.plan.is_empty()
}

pub fn folder(path: &str) -> String {
    let path = path.replace('\\', "/");
    let base = path.split("/.claude/worktrees/").next().unwrap_or(&path);
    base.trim_end_matches('/').rsplit('/').next().unwrap_or(base).to_string()
}

fn written(path: &str) -> u64 {
    std::fs::metadata(path).map_or(0, |data| data.len())
}

pub fn asked(message: &str) -> Option<String> {
    let line = message.lines().rev().map(str::trim).find(|line| !line.is_empty())?;
    let bare = line.trim_matches(|c: char| MARKUP.contains(&c) || c.is_whitespace());
    if !bare.ends_with(QUESTION_MARKS) {
        return None;
    }
    Some(bare.to_string())
}

pub fn running(command: &str) -> Option<String> {
    let line = command.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(format!("Running {}", cut(line, COMMAND_LIMIT)))
}

pub fn cut(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    let mut short: String = flat.chars().take(limit - 1).collect();
    short.push('\u{2026}');
    short
}

pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

pub fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn in_background(count: usize) -> String {
    match count {
        1 => "in background".to_string(),
        n => format!("{n} in background"),
    }
}

fn next_minute(start: Instant, now: Instant) -> Instant {
    start + Duration::from_secs(((now - start).as_secs() / MINUTE + 1) * MINUTE)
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

    struct DummyTool;

    impl Tool for DummyTool {
        type Data = ();
        const ID: &'static str = "dummy";
        const TITLE: &'static str = "Dummy";
        const SUMMARY: &'static str = "";
        const APPS: &'static [&'static str] = &[];
        const SOURCES: &'static [&'static str] = &["App"];
        const INK: Rgba = Rgba(1.0, 1.0, 1.0, 1.0);
        const CHAT: &'static str = "Dummy Chat";

        fn logo() -> Arc<Icon> {
            Icon::built("M0 0H10V10Z", Rule::NonZero)
        }

        fn chat_hooked(dir: &Path, _: u16) -> Option<bool> {
            Some(dir.join("chat-hooked").exists())
        }

        fn hook_chat(dir: &Path, _: u16) -> Result<String, String> {
            std::fs::write(dir.join("chat-hooked"), "").map_err(|error| error.to_string())?;
            Ok("Reopen it".into())
        }

        fn hear(agents: &mut Agents<Self>, route: &str, _: &str, input: &Value, reply: Reply, now: Instant) {
            if route == "limits" {
                let mut windows = Vec::new();
                if let Some(w) = Window::read(300, &input["five"]) {
                    windows.push(w);
                }
                if let Some(w) = Window::read(10080, &input["week"]) {
                    windows.push(w);
                }
                agents.limits(windows);
                reply.send("ok".into());
                return;
            }
            let id = text(input, "id");
            let session = agents.session(id);
            session.source = "App";
            session.folder(text(input, "cwd"));
            match route {
                "begin" => session.turn(now),
                "finish" => session.finish(now, input["said"].as_str()),
                "fail" => session.stop(Some("boom")),
                _ => {}
            }
            reply.send("ok".into());
        }

        fn open(_: &str, _: &Session<Self>) -> Action {
            Action::Focus(1)
        }

        fn hooked(dir: &Path, _: u16) -> Option<bool> {
            Some(dir.join("hooked").exists())
        }

        fn hook(dir: &Path, _: u16) -> Result<String, String> {
            if dir.join("broken").exists() {
                return Err("Its settings are broken, so nothing changed.".into());
            }
            std::fs::write(dir.join("hooked"), "").map_err(|error| error.to_string())?;
            Ok("New sessions show here".into())
        }

        fn unhook(dir: &Path, _: u16) -> Result<String, String> {
            std::fs::remove_file(dir.join("hooked")).map_err(|error| error.to_string())?;
            Ok("Removed".into())
        }

        fn unhook_chat(dir: &Path, _: u16) -> Result<String, String> {
            std::fs::remove_file(dir.join("chat-hooked")).map_err(|error| error.to_string())?;
            Ok("Removed".into())
        }
    }

    fn offer(agents: &Agents<DummyTool>, now: Instant) -> Option<Item> {
        row(agents, CONNECT, now)
    }

    fn row(agents: &Agents<DummyTool>, key: &str, now: Instant) -> Option<Item> {
        let Some(Section::Rows(rows)) = agents.sections(now).into_iter().next() else {
            return None;
        };
        rows.into_iter().find(|item| item.key == key)
    }

    fn reached(dir: &Path) -> Agents<DummyTool> {
        let mut agents = Agents::<DummyTool>::default();
        agents.reach(dir.to_path_buf(), 47821);
        agents
    }

    fn send(agents: &mut Agents<DummyTool>, route: &str, body: Value, now: Instant) {
        let (reply, _) = inbox::reply();
        agents.receive(route, body.to_string().as_bytes(), reply, now);
    }

    fn details(item: &Item) -> Vec<&str> {
        item.status
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Title(t) | Part::Detail(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn working_finishes_dims_after_lit_and_expires_after_kept() {
        let mut agents = Agents::<DummyTool>::default();
        let t0 = Instant::now();
        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:\\work\\my-app" }), t0);
        let item = agents.items(t0).remove(0);
        assert!(item.busy);
        assert_eq!(details(&item), ["my-app", "working"]);

        let t1 = t0 + Duration::from_secs(75);
        assert_eq!(details(&agents.items(t1)[0]), ["my-app", "working 1m"]);
        agents.session("s1").doing = Some("Running tests".into());
        let shown = row(&agents, "s1", t1).unwrap();
        assert_eq!(shown.activity.as_deref(), Some("Running tests"));
        assert_eq!(shown.row.detail.as_deref(), Some("working 1m"));
        assert_eq!(shown.row.next_change, Some(t0 + Duration::from_secs(120)));
        assert_eq!(agents.wake(t1), None, "the marble alone has no timer when it shows a step");

        send(&mut agents, "finish", json!({ "id": "s1" }), t1);
        assert!(row(&agents, "s1", t1).unwrap().row.next_change.is_none());
        let done = agents.items(t1).remove(0);
        assert!(!done.busy);
        assert_eq!(done.status.tone, Tone::Success);
        assert_eq!(details(&done), ["my-app", "done in 1m 15s"]);
        assert_eq!(agents.wake(t1), Some(LIT));

        let calmed = t1 + LIT + Duration::from_secs(1);
        assert_eq!(agents.items(calmed)[0].status.tone, Tone::Calm);
        assert_eq!(agents.wake(calmed), Some(KEPT - LIT - Duration::from_secs(1)));
        assert!(agents.items(t1 + KEPT).is_empty());
    }

    #[test]
    fn only_seen_follow_ups_age_out_and_an_old_waiting_flag_cannot_resurrect_them() {
        let now = Instant::now();
        let mut agents = Agents::<DummyTool>::default();
        for id in ["seen", "unseen", "legacy"] {
            send(&mut agents, "finish", json!({"id":id,"said":"Ready?"}), now);
        }
        agents.seen("seen", now);
        let mut saved = agents.save(now);
        assert!(!saved.to_string().contains("Ready?"));
        saved["sessions"]["legacy"]["finished"] = Value::Null;
        let mut restored = Agents::<DummyTool>::default();
        restored.restore(&saved, now);
        assert!(row(&restored, "legacy", now).is_none());
        assert!(row(&restored, "seen", now).unwrap().row.dismissible);
        let later = now + KEPT;
        assert!(row(&restored, "seen", later).is_none());
        assert!(row(&restored, "unseen", later).unwrap().row.dismissible);
        assert!(!restored.dismiss("seen", later));
        assert!(restored.save(later)["sessions"]["seen"].is_null());
    }

    #[test]
    fn a_new_result_or_request_cannot_inherit_an_earlier_question() {
        let now = Instant::now();
        let mut agents = Agents::<DummyTool>::default();
        let session = agents.session("s");
        session.finish(now, Some("Publish?"));
        session.finish(now, Some("All done."));
        assert_eq!(agents.items(now)[0].status.tone, Tone::Success);
        let session = agents.session("s");
        session.finish(now, Some("Check again?"));
        session.prompt(Prompt::shown("", "Read", "Allow read?"));
        assert!(!agents.dismiss("s", now));
        agents.session("s").answered("", "Read");
        assert!(agents.items(now).is_empty());
        agents.session("s").finish(now, Some("Continue?"));
        agents.seen("s", now);
        agents.session("s").ask_over();
        assert!(agents.items(now).is_empty(), "a seen question answered in the app cannot return as a done row");
    }

    #[test]
    fn a_result_never_masks_a_later_failure_or_survives_a_cancellation() {
        let now = Instant::now();
        let mut agents = Agents::<DummyTool>::default();
        let session = agents.session("s");
        session.finish(now, Some("Ship?"));
        session.stop(Some("failed"));
        assert_eq!(agents.items(now)[0].status.tone, Tone::Alert);
        assert!(agents.dismiss("s", now));
        assert!(agents.items(now).is_empty());
        let session = agents.session("s");
        session.stop(Some("failed"));
        session.finish(now, None);
        assert_eq!(agents.items(now)[0].status.tone, Tone::Success);
        agents.session("s").stop(None);
        assert!(agents.items(now).is_empty());
    }

    #[test]
    fn seen_removes_finished_sessions_but_keeps_working_and_failed() {
        let mut agents = Agents::<DummyTool>::default();
        let now = Instant::now();
        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:/work/app" }), now);
        agents.seen("s1", now);
        assert!(agents.items(now)[0].busy);

        send(&mut agents, "finish", json!({ "id": "s1" }), now);
        agents.seen("s1", now);
        assert!(agents.items(now).is_empty());
        assert!(agents.header(now).is_empty());

        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:/work/app" }), now);
        send(&mut agents, "fail", json!({ "id": "s1", "cwd": "D:/work/app" }), now);
        agents.seen("s1", now);
        assert_eq!(agents.items(now)[0].status.tone, Tone::Alert);
    }

    #[test]
    fn save_and_restore_keep_finished_sessions_and_live_limits_only() {
        let mut agents = Agents::<DummyTool>::default();
        let now = Instant::now();
        let future = clock::epoch() + 3600;
        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:/work/app" }), now);
        send(&mut agents, "finish", json!({ "id": "s1" }), now + Duration::from_secs(12));
        send(
            &mut agents,
            "limits",
            json!({
                "five": { "used_percentage": 62.0, "resets_at": future },
                "week": { "used_percentage": 10.0, "resets_at": 1 }
            }),
            now + Duration::from_secs(12),
        );

        let saved = agents.save(now + Duration::from_secs(12));
        let mut restored = Agents::<DummyTool>::default();
        restored.restore(&saved, now + Duration::from_secs(15));
        assert_eq!(details(&restored.items(now + Duration::from_secs(15))[0]), ["app", "done in 12s"]);
        assert_eq!(restored.live_windows().count(), 1);
        assert!(restored.idle(now).parts.iter().any(|p| matches!(p, Part::Usage(_))));
        assert!(restored.set("bogus", &json!(true)).is_err());
    }

    #[test]
    fn a_tool_without_its_hooks_offers_to_connect_and_connects_only_from_the_button() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        assert!(offer(&Agents::<DummyTool>::default(), now).is_none(), "a dock that can't reach the tool offers nothing");
        let mut agents = reached(temp.path());
        let ask = offer(&agents, now).and_then(|item| item.ask).expect("the card offers to connect");
        assert_eq!(ask.options, ["Connect Dummy"]);
        assert!(ask.text.contains("backs them up first"), "{}", ask.text);
        assert!(!ask.held, "a calm offer never raises the card by itself");
        assert_eq!(agents.idle(now).summary(), "Calm [Connect]");
        assert_eq!(agents.open(CONNECT, now), Action::None);
        assert_eq!(agents.answer(CONNECT, 1, now), (Action::None, None));
        assert!(!temp.path().join("hooked").exists(), "only the Connect button connects");
        let (_, outcome) = agents.answer(CONNECT, 0, now);
        assert_eq!(outcome, Some(Outcome::new(true, "Dummy connected", "New sessions show here")));
        assert!(temp.path().join("hooked").exists());
        assert!(offer(&agents, now).is_none());
        assert_eq!(agents.idle(now).summary(), "Calm []", "the marble goes back to its logo");
        assert_eq!(agents.answer(CONNECT, 0, now), (Action::None, None), "a connected tool is not set up again");
    }

    #[test]
    fn a_resting_marble_falls_back_to_the_weekly_window_once_the_five_hour_one_has_reset() {
        let mut agents = Agents::<DummyTool>::default();
        let now = clock::epoch();
        agents.limits([Window { minutes: 300, used: 19.0, resets: now - 1 }, Window { minutes: 10080, used: 36.0, resets: now + 3600 }]);
        assert_eq!(agents.idle(Instant::now()).summary(), "Calm [7d \u{b7} 36%]");
    }

    #[test]
    fn a_resting_click_brings_the_last_live_session_forward_once_connected() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        let mut agents = reached(temp.path());
        agents.session("gone").pid = u32::MAX - 3;
        agents.session("here").pid = std::process::id();
        assert_eq!(agents.front(), None, "a tool that needs connecting keeps its card");
        agents.answer(CONNECT, 0, now);
        assert_eq!(agents.front(), Some(std::process::id()), "the session whose process is gone is skipped");
    }

    #[test]
    fn a_failed_connect_says_why_and_offers_to_try_again_until_it_works() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        std::fs::write(temp.path().join("broken"), "").unwrap();
        let mut agents = reached(temp.path());
        assert_eq!(agents.answer(CONNECT, 0, now), (Action::None, None), "the card stays on the reason");
        let failed = offer(&agents, now).expect("the offer stays");
        assert_eq!(details(&failed), ["Couldn't connect"]);
        let ask = failed.ask.unwrap();
        assert_eq!(ask.text, "Its settings are broken, so nothing changed.");
        assert_eq!(ask.options, ["Try again"]);
        agents.seen(CONNECT, now);
        assert_eq!(details(&offer(&agents, now).unwrap()), ["Couldn't connect"], "the reason stays while it's still missing");
        std::fs::write(temp.path().join("hooked"), "").unwrap();
        agents.seen(CONNECT, now);
        assert!(offer(&agents, now).is_none(), "connected some other way, the offer leaves once the card closes");
    }

    #[test]
    fn the_gear_disconnects_a_connected_tool_and_its_card_offers_to_connect_again() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        let mut agents = reached(temp.path());
        agents.reach_chat(temp.path().to_path_buf(), 47821);
        let labels = |agents: &Agents<DummyTool>| agents.commands().into_iter().map(|command| command.label).collect::<Vec<_>>();
        assert!(labels(&agents).is_empty(), "nothing to disconnect before it is connected");
        agents.answer(CONNECT, 0, now);
        agents.answer(CONNECT_CHAT, 0, now);
        assert_eq!(labels(&agents), ["Disconnect Dummy", "Disconnect Dummy Chat"]);
        assert_eq!(agents.command(DISCONNECT, now), Action::None);
        assert!(!temp.path().join("hooked").exists());
        assert!(offer(&agents, now).is_some(), "the card offers to connect again");
        assert!(agents.idle(now).parts.contains(&Part::Title("Connect".into())), "the marble says it is not connected");
        assert_eq!(labels(&agents), ["Disconnect Dummy Chat"]);
        agents.command(DISCONNECT_CHAT, now);
        assert!(row(&agents, CONNECT_CHAT, now).is_some());
        assert!(labels(&agents).is_empty());
        agents.command(DISCONNECT, now);
        assert!(offer(&agents, now).is_some(), "a second disconnect that finds nothing leaves the offer as it was");
    }

    #[test]
    fn a_chat_app_is_offered_on_the_card_and_never_takes_over_the_marble() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        let mut agents = Agents::<DummyTool>::default();
        agents.reach_chat(temp.path().to_path_buf(), 47821);
        let ask = row(&agents, CONNECT_CHAT, now).and_then(|item| item.ask).expect("the card offers to connect the chat app");
        assert_eq!(ask.options, ["Connect Dummy Chat"]);
        assert!(ask.text.contains("backs them up first"), "{}", ask.text);
        assert!(!ask.held, "a calm offer never raises the card by itself");
        assert_eq!(agents.idle(now).summary(), "Calm []", "the marble keeps its logo while only the chat app is unconnected");
        assert!(offer(&agents, now).is_none(), "the tool itself needs nothing");
        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:\\work\\my-app" }), now);
        let Some(Section::Rows(rows)) = agents.sections(now).into_iter().next() else {
            panic!("the card has rows");
        };
        let keys: Vec<&str> = rows.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(keys, ["s1", CONNECT_CHAT]);
        assert_eq!(agents.answer(CONNECT_CHAT, 1, now), (Action::None, None));
        assert!(!temp.path().join("chat-hooked").exists(), "only the Connect button connects");
        let (_, outcome) = agents.answer(CONNECT_CHAT, 0, now);
        assert_eq!(outcome, Some(Outcome::new(true, "Dummy Chat connected", "Reopen it")));
        assert!(row(&agents, CONNECT_CHAT, now).is_none());
        assert_eq!(agents.answer(CONNECT_CHAT, 0, now), (Action::None, None), "a connected chat app is not set up again");
        std::fs::remove_file(temp.path().join("chat-hooked")).unwrap();
        agents.seen(CONNECT_CHAT, now);
        assert!(row(&agents, CONNECT_CHAT, now).is_some(), "a chat app that lost the setting is offered again once its row is seen");
    }

    #[test]
    fn the_offer_comes_after_the_sessions() {
        let temp = tempfile::TempDir::new().unwrap();
        let now = Instant::now();
        let mut agents = reached(temp.path());
        send(&mut agents, "begin", json!({ "id": "s1", "cwd": "D:\\work\\my-app" }), now);
        let Some(Section::Rows(rows)) = agents.sections(now).into_iter().next() else {
            panic!("the card has rows");
        };
        let keys: Vec<&str> = rows.iter().map(|item| item.key.as_str()).collect();
        assert_eq!(keys, ["s1", CONNECT]);
        assert_eq!(agents.items(now).len(), 1, "the marble shows sessions, never the offer");
    }

    #[test]
    fn helpers_clean_folders_questions_commands_and_spans() {
        assert_eq!(folder("D:\\Projects\\Smart Dock\\"), "Smart Dock");
        assert_eq!(folder("D:/repo/.claude/worktrees/feat-x/sub"), "repo");
        assert_eq!(asked("All set.\n\n**Commit both fixes?**\n"), Some("Commit both fixes?".into()));
        assert_eq!(asked("Ready\u{ff1f}"), Some("Ready\u{ff1f}".into()));
        assert_eq!(asked("All done."), None);
        assert_eq!(asked(""), None);
        assert_eq!(cut("a  b\nc", 10), "a b c");
        assert_eq!(cut("a\u{e7}\u{e3}o\u{1f44d}xyz", 5), "a\u{e7}\u{e3}o\u{2026}");
        assert_eq!(running("\n  # step\n  cargo test\n").as_deref(), Some("Running # step"));
        assert!(Window::read(300, &json!({ "used_percentage": f64::NAN, "resets_at": 100 })).is_none());
        let w = Window::read(300, &json!({ "used_percentage": 140.0, "resets_at": 100 })).unwrap();
        assert_eq!((w.used, w.label(), w.short()), (100.0, "5-hour".into(), "5h".into()));
        assert_eq!(Window::read(10080, &json!({ "used_percent": 12.0, "resetsAt": 100 })).unwrap().label(), "Weekly");
        assert_eq!(span(Duration::from_secs(3665)), "1h 1m");
        assert_eq!(working(Duration::from_secs(3665)), "working 1h 1m");
    }

    #[test]
    fn a_dead_working_session_never_wakes_the_dock() {
        let now = Instant::now();
        let mut agents = Agents::<DummyTool>::default();
        send(&mut agents, "begin", json!({ "id": "dead" }), now);
        agents.session("dead").pid = u32::MAX - 3;
        assert!(agents.items(now).is_empty());
        assert_eq!(agents.wake(now), None);
    }
}
