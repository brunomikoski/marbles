use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_TIMEOUT, WPARAM};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::System::Threading::{WaitForSingleObject, BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer};

use crate::settings::{Choice, Field, Kind};
use crate::{catalog, clock, App};

pub const REFRESH_TIMER: usize = 33;
pub const KEEP: &str = "~refresh";
pub const EVERY: &str = "~every";
pub const NOW: &str = "~now";
const FIELDS: [&str; 2] = ["script", "every"];
const SCRIPTS: [&str; 4] = ["ps1", "cmd", "bat", "exe"];
const LEAST_MINUTES: u64 = 5;
const MOST_MINUTES: u64 = 7 * 24 * 60;
const CHOICES: [u64; 4] = [15, 60, 240, 1440];
const LIMIT: Duration = Duration::from_secs(120);
const CPU_CAP: u32 = 1000;
const BACKOFF_MOST: Duration = Duration::from_secs(24 * 60 * 60);
const TIMER_SLACK_MS: u32 = 20;

#[derive(Clone, PartialEq, Debug)]
pub struct Refresh {
    pub script: PathBuf,
    pub every: u64,
}

pub fn read(value: &Value) -> Result<Refresh, String> {
    let Some(map) = value.as_object() else {
        return Err("refresh is an object, such as {\"script\": \"visitors.ps1\", \"every\": 60}".into());
    };
    if let Some(field) = map.keys().find(|key| !FIELDS.contains(&key.as_str())) {
        return Err(format!("refresh: unknown field \"{field}\"; fields are {}", FIELDS.join(", ")));
    }
    let Some(script) = map.get("script").and_then(Value::as_str).filter(|text| !text.trim().is_empty()) else {
        return Err("refresh: script is the file the dock runs, such as \"visitors.ps1\"".into());
    };
    let kind = Path::new(script).extension().and_then(|kind| kind.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !SCRIPTS.contains(&kind.as_str()) {
        return Err(format!("refresh: script \"{script}\" must be a .ps1, .cmd, .bat or .exe file"));
    }
    let problem = || {
        format!(
            "refresh: every is how many minutes between runs, a whole number from {LEAST_MINUTES} to {MOST_MINUTES} (a week), such as 60"
        )
    };
    let every = map.get("every").and_then(Value::as_u64).ok_or_else(problem)?;
    if every < LEAST_MINUTES {
        return Err(problem());
    }
    if every > MOST_MINUTES {
        return Err(problem());
    }
    Ok(Refresh { script: PathBuf::from(script), every })
}

pub fn logs_dir() -> Option<PathBuf> {
    let folder = match std::env::var("SMART_DOCK_PORT") {
        Ok(port) => format!("marbles.{port}.refresh"),
        Err(_) => "refresh".to_string(),
    };
    crate::update::home().map(|dir| dir.join(folder))
}

fn file_name(script: &Path) -> String {
    script.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn span(minutes: u64) -> String {
    match minutes {
        60 => "1 hour".into(),
        1440 => "1 day".into(),
        _ if minutes.is_multiple_of(1440) => format!("{} days", minutes / 1440),
        _ if minutes.is_multiple_of(60) => format!("{} hours", minutes / 60),
        _ => format!("{minutes} minutes"),
    }
}

fn every_words(minutes: u64) -> String {
    match minutes {
        60 => "every hour".into(),
        1440 => "every day".into(),
        _ => format!("every {}", span(minutes)),
    }
}

fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

fn backoff(every: Duration, failures: u32) -> Duration {
    every.saturating_mul(1u32 << failures.min(5)).min(BACKOFF_MOST.max(every))
}

struct Plan {
    refresh: Refresh,
    last: Option<Instant>,
    next: Instant,
    failures: u32,
    said: Option<String>,
}

struct Ran {
    id: String,
    outcome: Result<(), String>,
    took: Duration,
}

pub struct Refreshers {
    plans: BTreeMap<String, Plan>,
    allowed: HashMap<String, PathBuf>,
    chosen: HashMap<String, u64>,
    running: Option<String>,
    sender: Sender<Ran>,
    receiver: Receiver<Ran>,
    window: isize,
    message: u32,
}

impl Refreshers {
    pub fn new(hwnd: HWND, message: u32, saved: &Value) -> Self {
        let (sender, receiver) = mpsc::channel();
        let mut allowed = HashMap::new();
        let mut chosen = HashMap::new();
        for (id, entry) in saved.as_object().into_iter().flatten() {
            if let Some(script) = entry["script"].as_str() {
                allowed.insert(id.clone(), PathBuf::from(script));
            }
            if let Some(every) = entry["every"].as_u64() {
                chosen.insert(id.clone(), every);
            }
        }
        Self { plans: BTreeMap::new(), allowed, chosen, running: None, sender, receiver, window: hwnd.0 as isize, message }
    }

    pub fn store(&self) -> Value {
        let mut out = Map::new();
        for id in self.allowed.keys().chain(self.chosen.keys()) {
            let mut entry = Map::new();
            if let Some(script) = self.allowed.get(id) {
                entry.insert("script".into(), json!(script.to_string_lossy()));
            }
            if let Some(every) = self.chosen.get(id) {
                entry.insert("every".into(), json!(every));
            }
            out.insert(id.clone(), Value::Object(entry));
        }
        Value::Object(out)
    }

    fn every(&self, id: &str, refresh: &Refresh) -> u64 {
        self.chosen.get(id).copied().unwrap_or(refresh.every)
    }

    fn allows(&self, id: &str) -> bool {
        let Some(plan) = self.plans.get(id) else {
            return false;
        };
        self.allowed.get(id) == Some(&plan.refresh.script)
    }

    pub fn learn(&mut self, declared: Vec<(String, Refresh, Duration)>, now: Instant) {
        self.plans.retain(|id, _| declared.iter().any(|(named, ..)| named == id));
        for (id, refresh, age) in declared {
            let every = minutes(self.every(&id, &refresh));
            match self.plans.get_mut(&id) {
                Some(plan) => {
                    if plan.refresh != refresh {
                        note!("refresh {id}: now {} {}", refresh.script.display(), every_words(refresh.every));
                    }
                    plan.refresh = refresh;
                }
                None => {
                    note!("refresh {id}: {} {}", refresh.script.display(), every_words(refresh.every));
                    let next = now + every.saturating_sub(age);
                    self.plans.insert(id, Plan { refresh, last: None, next, failures: 0, said: None });
                }
            }
        }
    }

    fn ready(&self, id: &str, on_dock: &[String]) -> bool {
        self.allows(id) && on_dock.iter().any(|placed| placed == id)
    }

    pub fn due(&mut self, on_dock: &[String], now: Instant) -> Option<(String, PathBuf)> {
        if self.running.is_some() {
            return None;
        }
        let (id, plan) =
            self.plans.iter().filter(|(id, plan)| plan.next <= now && self.ready(id, on_dock)).min_by_key(|(_, plan)| plan.next)?;
        let picked = (id.clone(), plan.refresh.script.clone());
        self.running = Some(id.clone());
        Some(picked)
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn running(&self, id: &str) -> bool {
        self.running.as_deref() == Some(id)
    }

    pub fn poke(&mut self, id: &str, now: Instant) {
        if !self.allows(id) {
            return;
        }
        if let Some(plan) = self.plans.get_mut(id) {
            plan.next = now;
        }
    }

    pub fn woke(&mut self, now: Instant) {
        for plan in self.plans.values_mut() {
            plan.failures = 0;
            plan.next = now;
        }
    }

    pub fn back_online(&mut self, now: Instant) -> bool {
        let mut retried = false;
        for plan in self.plans.values_mut().filter(|plan| plan.failures > 0) {
            plan.failures = 0;
            plan.next = now;
            retried = true;
        }
        retried
    }

    pub fn wait(&self, on_dock: &[String], now: Instant) -> Option<Duration> {
        if self.running.is_some() {
            return None;
        }
        self.plans.iter().filter(|(id, _)| self.ready(id, on_dock)).map(|(_, plan)| plan.next.saturating_duration_since(now)).min()
    }

    pub fn start(&self, id: String, script: PathBuf) {
        let sender = self.sender.clone();
        let window = self.window;
        let message = self.message;
        std::thread::spawn(move || {
            let started = Instant::now();
            let island = id.strip_prefix("island/").unwrap_or(&id).to_string();
            let outcome = match logs_dir() {
                Some(dir) => run(&script, &island, &dir),
                None => Err("the dock has no folder for its logs".into()),
            };
            if sender.send(Ran { id, outcome, took: started.elapsed() }).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    pub fn landed(&mut self, now: Instant) {
        for ran in self.receiver.try_iter().collect::<Vec<_>>() {
            self.running = None;
            let every = match self.plans.get(&ran.id) {
                Some(plan) => minutes(self.every(&ran.id, &plan.refresh)),
                None => continue,
            };
            let Some(plan) = self.plans.get_mut(&ran.id) else {
                continue;
            };
            plan.last = Some(now);
            let took = ran.took.as_millis();
            match ran.outcome {
                Ok(()) => {
                    note!("refresh {}: done in {took} ms", ran.id);
                    plan.failures = 0;
                    plan.said = None;
                    plan.next = now + every;
                }
                Err(reason) => {
                    note!("refresh {}: failed after {took} ms: {reason}", ran.id);
                    plan.failures += 1;
                    plan.said = Some(format!("The check at {} failed: {reason}", clock::local_time(clock::epoch())));
                    plan.next = now + backoff(every, plan.failures);
                }
            }
        }
    }

    pub fn hint(&self, id: &str) -> Option<String> {
        let plan = self.plans.get(id)?;
        if !self.allows(id) {
            return Some("Not kept up to date yet: turn on Keep up to date in its settings".into());
        }
        plan.said.clone()
    }

    pub fn fields(&self, id: &str) -> Option<(Vec<Field>, Map<String, Value>)> {
        let plan = self.plans.get(id)?;
        let every = self.every(id, &plan.refresh);
        let script = file_name(&plan.refresh.script);
        let keep = Field::new(KEEP, "Keep up to date", Kind::Toggle)
            .with_description(format!("Runs {script} {}, never while a game or other app is fullscreen", every_words(every)));
        let mut values = Map::new();
        values.insert(KEEP.into(), json!(self.allows(id)));
        values.insert(EVERY.into(), json!(every.to_string()));
        if !self.allows(id) {
            return Some((vec![keep], values));
        }
        let mut picks: Vec<u64> = CHOICES.to_vec();
        if !picks.contains(&every) {
            if let Some(nearest) = picks.iter_mut().min_by_key(|c| (**c).abs_diff(every)) {
                *nearest = every;
            }
            picks.sort_unstable();
            picks.dedup();
        }
        let choices = picks.iter().map(|count| Choice::new(&count.to_string(), &span(*count), "")).collect();
        let pick = Field::new(EVERY, "Check every", Kind::Pick { choices, many: false });
        Some((vec![keep, pick], values))
    }

    fn keep(&mut self, id: &str, now: Instant) -> Result<(), String> {
        let plan = self.plans.get_mut(id).ok_or_else(|| format!("{id} has no script to keep it up to date"))?;
        let script = plan.refresh.script.clone();
        if self.allowed.get(id) == Some(&script) {
            self.allowed.remove(id);
            note!("refresh {id}: off");
            return Ok(());
        }
        plan.next = now;
        plan.failures = 0;
        plan.said = None;
        note!("refresh {id}: on, runs {}", script.display());
        self.allowed.insert(id.to_string(), script);
        Ok(())
    }

    fn choose(&mut self, id: &str, value: Option<&str>, now: Instant) -> Result<(), String> {
        let plan = self.plans.get_mut(id).ok_or_else(|| format!("{id} has no script to keep it up to date"))?;
        let every = value.and_then(|text| text.parse::<u64>().ok()).filter(|count| (LEAST_MINUTES..=MOST_MINUTES).contains(count));
        let every = every.ok_or_else(|| format!("Check every takes minutes from {LEAST_MINUTES} to {MOST_MINUTES}, such as 60"))?;
        if plan.failures == 0 {
            plan.next = plan.last.unwrap_or(now) + minutes(every);
        }
        note!("refresh {id}: {}", every_words(every));
        if every == plan.refresh.every {
            self.chosen.remove(id);
            return Ok(());
        }
        self.chosen.insert(id.to_string(), every);
        Ok(())
    }

    fn now(&mut self, id: &str, now: Instant) -> Result<(), String> {
        if !self.plans.contains_key(id) {
            return Err(format!("{id} has no script to keep it up to date"));
        }
        if !self.allows(id) {
            return Err("Turn on Keep up to date first, so the dock may run its script".into());
        }
        if let Some(plan) = self.plans.get_mut(id) {
            plan.next = now;
        }
        Ok(())
    }

    pub fn describe(&self, now: Instant) -> Value {
        let list: Vec<Value> = self
            .plans
            .iter()
            .map(|(id, plan)| {
                json!({
                    "island": id,
                    "script": plan.refresh.script.to_string_lossy(),
                    "every": self.every(id, &plan.refresh),
                    "allowed": self.allows(id),
                    "running": self.running.as_deref() == Some(id.as_str()),
                    "next_in": plan.next.saturating_duration_since(now).as_secs(),
                    "failures": plan.failures,
                    "said": plan.said,
                })
            })
            .collect();
        Value::Array(list)
    }
}

fn command(script: &Path) -> Command {
    let kind = script.extension().and_then(|kind| kind.to_str()).unwrap_or_default().to_ascii_lowercase();
    if kind != "ps1" {
        return Command::new(script);
    }
    let mut command = Command::new("powershell.exe");
    command.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(script);
    command
}

fn run(script: &Path, island: &str, logs: &Path) -> Result<(), String> {
    let name = file_name(script);
    if !script.is_file() {
        return Err(format!("{} is not there", script.display()));
    }
    std::fs::create_dir_all(logs).map_err(|e| format!("could not make {}: {e}", logs.display()))?;
    let log = logs.join(format!("{island}.log"));
    let out = File::create(&log).map_err(|e| format!("could not write {}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| format!("could not write {}: {e}", log.display()))?;
    let job = Job::new().map_err(|e| format!("could not set limits for {name}: {e}"))?;
    let mut command = command(script);
    if let Some(folder) = script.parent() {
        command.current_dir(folder);
    }
    let mut child = command
        .env("MARBLES_ISLAND", island)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
        .spawn()
        .map_err(|e| format!("could not start {name}: {e}"))?;
    let process = HANDLE(child.as_raw_handle());
    // The script runs for a moment before it joins the job; none starts a helper that fast.
    if let Err(e) = unsafe { AssignProcessToJobObject(job.0, process) } {
        note!("refresh {island}: not limited: {e}");
    }
    if let Err(e) = crate::rest::eco(process, true) {
        note!("refresh {island}: no efficiency mode: {e}");
    }
    if unsafe { WaitForSingleObject(process, LIMIT.as_millis() as u32) } == WAIT_TIMEOUT {
        unsafe {
            let _ = TerminateJobObject(job.0, 1);
        }
        let _ = child.wait();
        return Err(format!("{name} did not finish within {} minutes", LIMIT.as_secs() / 60));
    }
    let status = child.wait().map_err(|e| format!("{name}: {e}"))?;
    if status.success() {
        return Ok(());
    }
    Err(format!("{name} ended with code {}", status.code().unwrap_or(-1)))
}

struct Job(HANDLE);

impl Job {
    fn new() -> windows::core::Result<Job> {
        let job = Job(unsafe { CreateJobObjectW(None, PCWSTR::null())? });
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size,
            )?
        };
        let mut rate = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
            ..Default::default()
        };
        rate.Anonymous.CpuRate = CPU_CAP;
        let size = size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32;
        let capped = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectCpuRateControlInformation,
                (&rate as *const JOBOBJECT_CPU_RATE_CONTROL_INFORMATION).cast(),
                size,
            )
        };
        if let Err(e) = capped {
            note!("refresh: no processor cap: {e}");
        }
        Ok(job)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl App {
    pub(crate) fn plan_refreshes(&mut self, now: Instant) {
        if self.rest.is_some() && !self.catching {
            self.stop(REFRESH_TIMER);
            return;
        }
        let on_dock: Vec<String> = self.layout.iter().flatten().cloned().collect();
        if let Some((id, script)) = self.refreshers.due(&on_dock, now) {
            note!("refresh {id}: running {}", script.display());
            self.refreshers.start(id, script);
        }
        if self.rest.is_some() {
            self.catching = self.refreshers.busy();
            self.stop(REFRESH_TIMER);
            return;
        }
        let Some(after) = self.refreshers.wait(&on_dock, now) else {
            self.stop(REFRESH_TIMER);
            return;
        };
        let ms = after.as_millis().min(crate::TIMER_MAX_MS) as u32 + TIMER_SLACK_MS;
        unsafe { SetTimer(Some(self.hwnd), REFRESH_TIMER, ms, None) };
    }

    pub(crate) fn refreshed(&mut self) -> windows::core::Result<()> {
        self.refreshers.landed(Instant::now());
        self.hint_refreshes();
        self.refresh()
    }

    pub(crate) fn learn_refreshes(&mut self) {
        let declared: Vec<(String, Refresh, Duration)> =
            self.packages.iter().filter_map(|id| catalog::refresh_of(id).map(|(refresh, age)| (id.clone(), refresh, age))).collect();
        self.refreshers.learn(declared, Instant::now());
        self.hint_refreshes();
    }

    fn hint_refreshes(&mut self) {
        for source in &mut self.sources {
            source.hint(self.refreshers.hint(source.id()));
        }
    }

    pub(crate) fn refresh_fields(&self, id: &str) -> Option<(Vec<Field>, Map<String, Value>)> {
        self.refreshers.fields(id)
    }

    pub(crate) fn refresh_setting(&mut self, island: &str, key: &str, value: Option<&str>) -> Result<(), String> {
        let now = Instant::now();
        match key {
            KEEP => self.refreshers.keep(island, now)?,
            EVERY => self.refreshers.choose(island, value, now)?,
            NOW => {
                self.refreshers.now(island, now)?;
                if self.rest == Some(crate::rest::Rest::Economy) {
                    self.catching = true;
                }
            }
            _ => return Err(format!("{island} has no setting \"{key}\"")),
        }
        self.hint_refreshes();
        self.keep();
        self.refresh().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_states_the_refresher_limits() {
        let guide = include_str!("../../GUIDELINES.md");
        for phrase in [
            format!("a whole number from {LEAST_MINUTES} to {MOST_MINUTES}"),
            format!("held to {}% of the processor", CPU_CAP / 100),
            format!("A run longer than {} minutes is stopped", LIMIT.as_secs() / 60),
        ] {
            assert!(guide.contains(&phrase), "GUIDELINES.md no longer says \"{phrase}\": make the guide match the code");
        }
    }

    const ID: &str = "island/visitors";
    const SCRIPT: &str = "C:/packages/visitors.ps1";

    fn refreshers() -> Refreshers {
        Refreshers::new(HWND(std::ptr::null_mut()), 0, &Value::Null)
    }

    fn visitors(script: &str) -> Refresh {
        Refresh { script: PathBuf::from(script), every: 60 }
    }

    fn declared(script: &str, age: Duration) -> Vec<(String, Refresh, Duration)> {
        vec![(ID.to_string(), visitors(script), age)]
    }

    fn on_dock() -> Vec<String> {
        vec![ID.to_string()]
    }

    fn report(refreshers: &Refreshers, outcome: Result<(), String>) {
        refreshers.sender.send(Ran { id: ID.to_string(), outcome, took: Duration::ZERO }).unwrap();
    }

    #[test]
    fn read_takes_a_script_and_its_minutes_and_refuses_anything_else() {
        assert_eq!(read(&json!({ "script": "visitors.PS1", "every": 60 })), Ok(visitors("visitors.PS1")));
        let refused = [
            json!("visitors.ps1"),
            json!({ "script": "visitors.ps1", "every": 60, "args": "-Fast" }),
            json!({ "every": 60 }),
            json!({ "script": "  ", "every": 60 }),
            json!({ "script": "visitors.txt", "every": 60 }),
            json!({ "script": "visitors", "every": 60 }),
            json!({ "script": "visitors.ps1" }),
            json!({ "script": "visitors.ps1", "every": 4 }),
            json!({ "script": "visitors.ps1", "every": 10081 }),
            json!({ "script": "visitors.ps1", "every": 7.5 }),
            json!({ "script": "visitors.ps1", "every": "60" }),
        ];
        for value in refused {
            let reason = read(&value).unwrap_err();
            assert!(reason.starts_with("refresh"), "{value}: {reason}");
        }
    }

    #[test]
    fn a_script_runs_only_after_the_users_yes_while_its_island_is_on_the_dock() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, minutes(120)), now);
        assert_eq!(refreshers.due(&on_dock(), now), None, "a package alone never starts its script");
        assert_eq!(refreshers.wait(&on_dock(), now), None);
        assert!(refreshers.hint(ID).is_some(), "the card says how to turn it on");
        assert!(refreshers.now(ID, now).is_err(), "Check now needs the yes too");

        refreshers.keep(ID, now).unwrap();
        assert_eq!(refreshers.hint(ID), None);
        assert_eq!(refreshers.due(&[], now), None, "an island taken off the dock is not refreshed");
        assert!(!refreshers.running(ID));
        assert_eq!(refreshers.due(&on_dock(), now), Some((ID.to_string(), PathBuf::from(SCRIPT))));
        assert!(refreshers.running(ID));
        assert_eq!(refreshers.due(&on_dock(), now), None, "one run at a time");
        assert_eq!(refreshers.wait(&on_dock(), now), None);

        report(&refreshers, Ok(()));
        refreshers.landed(now);
        assert!(!refreshers.running(ID));

        refreshers.keep(ID, now).unwrap();
        assert!(!refreshers.allows(ID), "a second click turns it off");
    }

    #[test]
    fn the_yes_holds_for_that_exact_script_only() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        refreshers.keep(ID, now).unwrap();
        refreshers.learn(vec![(ID.to_string(), Refresh { every: 30, ..visitors(SCRIPT) }, Duration::ZERO)], now);
        assert!(refreshers.allows(ID), "a package written again with the same script keeps the yes");

        refreshers.learn(declared("C:/packages/other.ps1", Duration::ZERO), now);
        assert!(!refreshers.allows(ID));
        assert_eq!(refreshers.due(&on_dock(), now + minutes(120)), None);

        refreshers.learn(Vec::new(), now);
        assert!(refreshers.fields(ID).is_none(), "a deleted package takes its refresher with it");
        assert_eq!(refreshers.hint(ID), None);
    }

    #[test]
    fn a_failed_script_runs_again_when_the_pc_wakes_or_gets_back_online() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        refreshers.keep(ID, now).unwrap();
        refreshers.due(&on_dock(), now);
        report(&refreshers, Err("offline".into()));
        refreshers.landed(now);
        assert_eq!(refreshers.wait(&on_dock(), now), Some(minutes(120)));
        assert!(refreshers.back_online(now));
        assert_eq!(refreshers.due(&on_dock(), now), Some((ID.to_string(), PathBuf::from(SCRIPT))));
        report(&refreshers, Ok(()));
        refreshers.landed(now);
        assert!(!refreshers.back_online(now), "a script that worked waits for its next turn");
        refreshers.woke(now);
        assert_eq!(refreshers.due(&on_dock(), now), Some((ID.to_string(), PathBuf::from(SCRIPT))), "waking runs it at once");
    }

    #[test]
    fn the_yes_and_the_chosen_interval_come_back_after_a_restart() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        refreshers.keep(ID, now).unwrap();
        refreshers.choose(ID, Some("30"), now).unwrap();

        let mut restarted = Refreshers::new(HWND(std::ptr::null_mut()), 0, &refreshers.store());
        restarted.learn(declared(SCRIPT, Duration::ZERO), now);
        assert!(restarted.allows(ID));
        assert_eq!(restarted.wait(&on_dock(), now), Some(minutes(30)));
    }

    #[test]
    fn the_first_run_counts_from_the_package_files_last_write() {
        let now = Instant::now();
        let mut restarted = Refreshers::new(HWND(std::ptr::null_mut()), 0, &json!({ ID: { "script": SCRIPT } }));
        restarted.learn(declared(SCRIPT, minutes(20)), now);
        assert_eq!(restarted.wait(&on_dock(), now), Some(minutes(40)));
        assert_eq!(restarted.due(&on_dock(), now + minutes(39)), None);
        assert!(restarted.due(&on_dock(), now + minutes(40)).is_some());

        let mut stale = Refreshers::new(HWND(std::ptr::null_mut()), 0, &json!({ ID: { "script": SCRIPT } }));
        stale.learn(declared(SCRIPT, minutes(60 * 24 * 3)), now);
        assert!(stale.due(&on_dock(), now).is_some(), "runs missed while the dock was closed make one run");
    }

    #[test]
    fn a_failed_run_says_why_and_waits_longer_each_time() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        refreshers.keep(ID, now).unwrap();
        let mut at = now;
        for gap in [120, 240, 480] {
            assert!(refreshers.due(&on_dock(), at).is_some());
            report(&refreshers, Err("visitors.ps1 ended with code 1".into()));
            refreshers.landed(at);
            assert!(refreshers.hint(ID).is_some_and(|said| said.contains("ended with code 1")));
            assert_eq!(refreshers.wait(&on_dock(), at), Some(minutes(gap)));
            at += minutes(gap);
        }

        assert!(refreshers.due(&on_dock(), at).is_some());
        report(&refreshers, Ok(()));
        refreshers.landed(at);
        assert_eq!(refreshers.hint(ID), None);
        assert_eq!(refreshers.wait(&on_dock(), at), Some(minutes(60)));

        refreshers.now(ID, at).unwrap();
        assert!(refreshers.due(&on_dock(), at).is_some(), "Check now runs it at once");
    }

    #[test]
    fn check_every_takes_whole_minutes_in_range_only() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        for refused in [None, Some("4"), Some("10081"), Some("hourly")] {
            assert!(refreshers.choose(ID, refused, now).is_err(), "{refused:?}");
        }
        assert!(refreshers.choose("island/other", Some("30"), now).is_err());
        refreshers.choose(ID, Some("180"), now).unwrap();
        refreshers.choose(ID, Some("60"), now).unwrap();
        assert!(refreshers.chosen.is_empty(), "picking the package's own interval keeps no override");
    }

    #[test]
    fn the_interval_hides_until_kept_and_caps_choices_at_four() {
        let now = Instant::now();
        let mut refreshers = refreshers();
        refreshers.learn(declared(SCRIPT, Duration::ZERO), now);
        let (fields, _) = refreshers.fields(ID).unwrap();
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, KEEP);

        refreshers.keep(ID, now).unwrap();
        let (fields, _) = refreshers.fields(ID).unwrap();
        assert_eq!(fields.len(), 2);
        let Kind::Pick { choices, .. } = &fields[1].kind else {
            panic!("expected pick field");
        };
        assert!(choices.len() <= 4, "renders as segmented bar without search box");
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]

            #[test]
            fn backoff_waits_at_least_the_interval_at_most_a_day_past_it_and_never_shrinks(
                every in LEAST_MINUTES..=MOST_MINUTES,
                failures in 0u32..64,
            ) {
                let every = minutes(every);
                let wait = backoff(every, failures);
                prop_assert!(wait >= every);
                prop_assert!(wait <= BACKOFF_MOST.max(every));
                prop_assert!(backoff(every, failures + 1) >= wait);
            }
        }
    }
}
