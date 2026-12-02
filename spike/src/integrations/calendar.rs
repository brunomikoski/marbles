use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::fetch::{self, Fetch};
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{Action, Command, Glyph, Integration, Item, Notice, Pager, Part, Section, Slot, Status, Tone};
use crate::zone::{self, civil_from_days, days_from_civil, weekday};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const EVERY: Duration = Duration::from_secs(10 * 60);
const DAY: i64 = 86_400;
const BEHIND: i64 = DAY;
const AHEAD: i64 = 8 * DAY;
const SOON: i64 = 15 * 60;
const HOT: i64 = 5 * 60;
const LATE: i64 = 60;
const HOUR: i64 = 3600;
const MINUTE: i64 = 60;
const BACK: i64 = 30;
const FORWARD: i64 = 90;
const STEPS: usize = 20_000;
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const HELP: &str = "https://support.google.com/calendar/answer/37648";
const LEADS: [(&str, &str, i64); 4] = [("off", "Off", 0), ("2", "2 min", 120), ("5", "5 min", 300), ("10", "10 min", 600)];
const LEAD: i64 = 120;
const MEETINGS: [(&str, &str); 5] = [
    ("meet.google.com", "Google Meet"),
    ("zoom.us", "Zoom"),
    ("teams.microsoft.com", "Teams"),
    ("teams.live.com", "Teams"),
    ("webex.com", "Webex"),
];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Event {
    pub name: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub place: String,
    pub link: Option<String>,
    pub people: usize,
}

impl Event {
    fn over(&self) -> i64 {
        self.end.max(self.start + 1)
    }

    fn running(&self, now: i64) -> bool {
        self.start <= now && self.end > now
    }

    fn hot(&self, now: i64) -> bool {
        !self.all_day && self.start - now <= HOT && now < self.start + HOT
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Problem {
    Offline,
    NotCalendar,
}

struct Feed {
    url: String,
    name: String,
    raws: Vec<Raw>,
    loaded: bool,
    problem: Option<Problem>,
}

impl Feed {
    fn new(url: String) -> Self {
        Self { url, name: String::new(), raws: Vec::new(), loaded: false, problem: None }
    }

    fn label(&self) -> String {
        let host = fetch::host(&self.url);
        if self.loaded && !self.name.is_empty() {
            return format!("{} \u{b7} {host}", self.name);
        }
        if self.loaded {
            return host.to_string();
        }
        match self.problem {
            Some(Problem::Offline) => format!("{host} \u{b7} offline"),
            Some(Problem::NotCalendar) => format!("{host} \u{b7} not a calendar"),
            None => format!("{host} \u{b7} loading"),
        }
    }
}

pub struct Calendar {
    feeds: Vec<Feed>,
    lead: i64,
    near: Vec<Event>,
    shown: Option<i64>,
    page: Vec<Event>,
    hour24: bool,
}

fn today(now: i64) -> Option<i64> {
    Some(zone::wall(None, now)?.days())
}

fn bounds(day: i64) -> Option<(i64, i64)> {
    let midnight = |day: i64| {
        let (year, month, date) = civil_from_days(day);
        zone::utc(None, year, month, date, 0, 0, 0)
    };
    Some((midnight(day)?, midnight(day + 1)?))
}

fn date(day: i64) -> String {
    let (_, month, date) = civil_from_days(day);
    format!("{} {date} {}", DAYS[weekday(day) as usize], MONTHS[month as usize - 1])
}

fn row(key: &str, name: &str, detail: &str, how: Option<String>) -> Item {
    let mut parts = vec![Part::Title(name.to_string())];
    if !detail.is_empty() {
        parts.push(Part::Detail(detail.to_string()));
    }
    Item { key: key.into(), status: Status::new(Tone::Calm, parts), busy: false, source: "", name: name.into(), activity: how, ask: None }
}

impl Calendar {
    pub fn new() -> Self {
        Self { feeds: Vec::new(), lead: LEAD, near: Vec::new(), shown: None, page: Vec::new(), hour24: zone::hour24() }
    }

    fn ready(&self) -> bool {
        self.feeds.iter().any(|feed| feed.loaded)
    }

    fn links(&self) -> Vec<String> {
        self.feeds.iter().map(|feed| feed.url.clone()).collect()
    }

    fn connect(&mut self, links: Vec<String>, now: i64) {
        let mut old = std::mem::take(&mut self.feeds);
        for url in links {
            let feed = match old.iter().position(|feed| feed.url == url) {
                Some(at) => old.swap_remove(at),
                None => Feed::new(url),
            };
            self.feeds.push(feed);
        }
        self.rebuild(now);
    }

    fn expand(&self, from: i64, to: i64) -> Vec<Event> {
        let mut events: Vec<Event> = self.feeds.iter().flat_map(|feed| expand(&feed.raws, from, to)).collect();
        events.sort_by_key(|event| event.start);
        events
    }

    fn rebuild(&mut self, now: i64) {
        self.near = self.expand(now - BEHIND, now + AHEAD);
        self.page = match self.shown.and_then(bounds) {
            Some((from, to)) => self.expand(from, to),
            None => Vec::new(),
        };
    }

    fn take(&mut self, url: &str, body: Option<&str>, now: i64) {
        let Some(feed) = self.feeds.iter_mut().find(|feed| feed.url == url) else {
            return;
        };
        let Some(body) = body else {
            feed.problem = Some(Problem::Offline);
            self.rebuild(now);
            return;
        };
        if !body.contains("BEGIN:VCALENDAR") {
            note!("calendar: {} answered with something that is not a calendar", fetch::host(url));
            feed.problem = Some(Problem::NotCalendar);
            return;
        }
        let started = Instant::now();
        let (name, raws) = read(body);
        feed.name = name;
        feed.raws = raws;
        feed.loaded = true;
        feed.problem = None;
        self.rebuild(now);
        note!("calendar: {} events in the next 8 days, read in {} ms", self.near.len(), started.elapsed().as_millis());
    }

    fn flip(&mut self, step: i32, now: i64) {
        let Some(today) = today(now) else {
            return;
        };
        let mut day = None;
        if step != 0 {
            let wanted = (self.shown.unwrap_or(today) + step as i64).clamp(today - BACK, today + FORWARD);
            day = Some(wanted).filter(|wanted| *wanted != today);
        }
        if day == self.shown {
            return;
        }
        self.shown = day;
        self.rebuild(now);
    }

    fn listed(&self, now: i64) -> Vec<&Event> {
        if self.shown.is_some() {
            return self.page.iter().collect();
        }
        let Some((from, to)) = today(now).and_then(bounds) else {
            return Vec::new();
        };
        self.near.iter().filter(|event| event.start < to && event.over() > from && event.over() > now).collect()
    }

    fn next(&self, now: i64) -> Option<&Event> {
        let timed = || self.near.iter().filter(|event| !event.all_day);
        let soon = timed().find(|event| event.start > now && event.start - now <= SOON);
        let current = timed().find(|event| event.running(now));
        let upcoming = timed().find(|event| event.start > now);
        soon.or(current).or(upcoming)
    }

    fn time(&self, at: i64) -> String {
        let Some(wall) = zone::wall(None, at) else {
            return String::new();
        };
        if self.hour24 {
            return format!("{:02}:{:02}", wall.hour, wall.minute);
        }
        let hour = match wall.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let half = if wall.hour < 12 { "AM" } else { "PM" };
        format!("{hour}:{:02} {half}", wall.minute)
    }

    fn day(&self, at: i64, now: i64) -> Option<String> {
        let there = zone::wall(None, at)?.days();
        let here = zone::wall(None, now)?.days();
        match there - here {
            0 => None,
            1 => Some("tomorrow".into()),
            _ => Some(DAYS[weekday(there) as usize].into()),
        }
    }

    fn when(&self, event: &Event, now: i64) -> String {
        let day = self.day(event.start, now);
        if event.all_day {
            return match day {
                Some(day) => format!("{day}, all day"),
                None => "all day".into(),
            };
        }
        if event.running(now) {
            return "now".into();
        }
        let wait = event.start - now;
        if wait > 0 && wait < HOUR {
            return format!("in {}m", (wait + MINUTE - 1) / MINUTE);
        }
        match day {
            Some(day) => format!("{day} {}", self.time(event.start)),
            None => self.time(event.start),
        }
    }

    fn note(&self, event: &Event, now: i64) -> (String, bool) {
        if event.all_day || self.shown.is_some() {
            return (event.place.clone(), false);
        }
        if event.running(now) {
            return ("now".into(), event.hot(now));
        }
        let wait = event.start - now;
        if wait > 0 && wait < HOUR {
            return (format!("in {}m", (wait + MINUTE - 1) / MINUTE), event.hot(now));
        }
        (event.place.clone(), false)
    }

    fn slots(&self, now: i64) -> Vec<Slot> {
        let slot = |(at, event): (usize, &&Event)| {
            let when = match event.all_day {
                true => "all day".to_string(),
                false => self.time(event.start),
            };
            let (note, hot) = self.note(event, now);
            Slot { key: format!("ev-{at}"), when, name: event.name.clone(), note, hot }
        };
        self.listed(now).iter().enumerate().map(slot).collect()
    }

    fn rows(&self, now: i64) -> Vec<Item> {
        if self.feeds.is_empty() {
            let how = "Copy its iCal link, then pick Paste link under the gear";
            return vec![row("help", "Add your calendar", "click for help", Some(how.into()))];
        }
        if !self.ready() {
            let problem = self.feeds.iter().find_map(|feed| feed.problem);
            let only = match problem {
                Some(Problem::Offline) => row("web", "Calendar offline", "trying again", None),
                Some(Problem::NotCalendar) => {
                    let how = "Copy the secret address in iCal format, then paste again";
                    row("help", "Not an iCal link", "click for help", Some(how.into()))
                }
                None => row("web", "Loading your calendar", "", None),
            };
            return vec![only];
        }
        if self.shown.is_some() {
            return vec![row("web", "Nothing on this day", "", None)];
        }
        let next = self.next(now).map(|event| format!("Next: {}, {}", event.name, self.when(event, now)));
        vec![row("web", "Nothing left today", "", next)]
    }

    fn status(&self, now: i64) -> Status {
        let glyph = Part::Glyph(Glyph::Calendar, INK);
        if self.feeds.is_empty() {
            return Status::new(Tone::Calm, vec![glyph, Part::Title("Add your calendar".into())]);
        }
        if !self.ready() {
            let text = match self.feeds.iter().find_map(|feed| feed.problem) {
                Some(Problem::Offline) => "calendar offline",
                Some(Problem::NotCalendar) => "not an iCal link",
                None => "loading",
            };
            return Status::new(Tone::Calm, vec![glyph, Part::Detail(text.into())]);
        }
        let Some(event) = self.next(now) else {
            return Status::new(Tone::Calm, vec![glyph, Part::Detail("nothing coming up".into())]);
        };
        let when = match event.hot(now) {
            true => Part::Title(self.when(event, now)),
            false => Part::Detail(self.when(event, now)),
        };
        Status::new(Tone::Calm, vec![glyph, Part::Title(event.name.clone()), when])
    }

    fn heads_up(&self, now: i64) -> Option<Notice> {
        if self.lead == 0 {
            return None;
        }
        let event = self.near.iter().find(|event| !event.all_day && event.start - self.lead <= now && now < event.start + LATE)?;
        let wait = event.start - now;
        let chip = match wait > 0 {
            true => format!("in {} min", (wait + MINUTE - 1) / MINUTE),
            false => "now".to_string(),
        };
        let mut facts = Vec::new();
        if !event.place.is_empty() {
            facts.push(event.place.clone());
        }
        if event.people > 1 {
            facts.push(format!("{} people", event.people));
        }
        if facts.is_empty() {
            facts.push(format!("{} \u{2013} {}", self.time(event.start), self.time(event.end)));
        }
        Some(Notice { key: format!("meet-{}", event.start), name: event.name.clone(), chip, text: facts.join(" \u{b7} ") })
    }

    fn pages(&self, now: i64) -> Option<Pager> {
        if self.feeds.is_empty() {
            return None;
        }
        let today = today(now)?;
        let day = self.shown.unwrap_or(today);
        let (title, detail) = match day - today {
            0 => ("Today".to_string(), date(day)),
            1 => ("Tomorrow".to_string(), date(day)),
            -1 => ("Yesterday".to_string(), date(day)),
            _ => (date(day), String::new()),
        };
        Some(Pager { title, detail, back: day - today > -BACK, forward: day - today < FORWARD, away: day != today })
    }

    fn tail(&self, now: i64) -> Vec<Part> {
        if !self.ready() {
            return Vec::new();
        }
        match self.listed(now).len() {
            0 => Vec::new(),
            1 => vec![Part::Detail("1 event".into())],
            count => vec![Part::Detail(format!("{count} events"))],
        }
    }

    fn target(&self, key: &str, now: i64) -> Option<&Event> {
        if let Some(start) = key.strip_prefix("meet-") {
            let start: i64 = start.parse().ok()?;
            return self.near.iter().find(|event| event.start == start && !event.all_day);
        }
        let at: usize = key.strip_prefix("ev-")?.parse().ok()?;
        self.listed(now).get(at).copied()
    }

    fn web(&self) -> Action {
        for feed in &self.feeds {
            let host = fetch::host(&feed.url);
            if host == "calendar.google.com" {
                return Action::Open("https://calendar.google.com/calendar/r".into());
            }
            if host.starts_with("outlook.") {
                return Action::Open("https://outlook.live.com/calendar/".into());
            }
        }
        Action::None
    }
}

impl Integration for Calendar {
    fn id(&self) -> &str {
        "calendar"
    }

    fn title(&self) -> &str {
        "Calendar"
    }

    fn summary(&self) -> &str {
        "Your day, and a heads-up before each meeting"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send(json!({ "error": "set the calendar links with settings/calendar" }).to_string());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let now = epoch() as i64;
        if self.ready() && !self.listed(now).is_empty() {
            return Vec::new();
        }
        self.rows(now)
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        let now = epoch() as i64;
        let slots = self.slots(now);
        if !self.ready() || slots.is_empty() {
            return vec![Section::Rows(self.rows(now))];
        }
        vec![Section::Agenda(slots)]
    }

    fn idle(&self, _: Instant) -> Status {
        self.status(epoch() as i64)
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        self.tail(epoch() as i64)
    }

    fn pager(&self, _: Instant) -> Option<Pager> {
        self.pages(epoch() as i64)
    }

    fn turn(&mut self, step: i32, _: Instant) {
        self.flip(step, epoch() as i64);
    }

    fn notice(&self, _: Instant) -> Option<Notice> {
        self.heads_up(epoch() as i64)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if key == "help" {
            return Action::Open(HELP.into());
        }
        let link = self.target(key, epoch() as i64).and_then(|event| event.link.clone());
        match link {
            Some(link) => Action::Open(link),
            None => self.web(),
        }
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        let now = epoch() as i64;
        let near = self.near.iter().any(|event| !event.all_day && event.over() > now && event.start - now < DAY);
        if !near {
            return None;
        }
        Some(Duration::from_secs((MINUTE - now % MINUTE) as u64))
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let names = self.feeds.iter().map(Feed::label).collect();
        let leads = LEADS.iter().map(|(value, label, _)| Choice::new(value, label, "")).collect();
        vec![
            Field::new("links", "Calendars", Kind::Links { help: HELP.into(), names })
                .with_description("Copy a secret iCal address from Google Calendar, Outlook or iCloud, then paste it here"),
            Field::new("lead", "Heads-up before a meeting", Kind::Pick { choices: leads, many: false })
                .with_description("The card rises by itself to say what is about to start"),
        ]
    }

    fn settings(&self) -> Value {
        let lead = LEADS.iter().find(|(_, _, seconds)| *seconds == self.lead).map_or("off", |(value, _, _)| value);
        json!({ "links": self.links(), "lead": lead })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        let now = epoch() as i64;
        match key {
            "links" => {
                let links = settings::links(value)?;
                self.connect(links, now);
                Ok(())
            }
            "link" => {
                let Some(link) = settings::link(value)? else {
                    return Ok(());
                };
                let mut links = self.links();
                if !links.contains(&link) {
                    links.push(link);
                }
                self.connect(links, now);
                Ok(())
            }
            "lead" => {
                let allowed: Vec<&str> = LEADS.iter().map(|(value, _, _)| *value).collect();
                let picked = settings::one(&allowed, value)?;
                self.lead = LEADS.iter().find(|(value, _, _)| *value == picked).map_or(LEAD, |(_, _, seconds)| *seconds);
                Ok(())
            }
            _ => Err(format!("Calendar has no setting \"{key}\"")),
        }
    }

    fn commands(&self) -> Vec<Command> {
        vec![Command { key: "help", label: "How to get your calendar link".into() }]
    }

    fn command(&mut self, key: &str, _: Instant) -> Action {
        if key != "help" {
            return Action::None;
        }
        Action::Open(HELP.into())
    }

    fn fetches(&self) -> Vec<Fetch> {
        self.feeds.iter().map(|feed| Fetch { url: feed.url.clone(), every: EVERY }).collect()
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        self.take(url, body, epoch() as i64);
    }
}

#[derive(Clone, PartialEq, Debug)]
enum Zone {
    Utc,
    Named(String),
    Floating,
}

#[derive(Clone, PartialEq, Debug)]
struct Stamp {
    year: i32,
    month: u32,
    day: u32,
    time: Option<(u32, u32, u32)>,
    zone: Zone,
}

impl Stamp {
    fn days(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    fn utc(&self) -> Option<i64> {
        let (hour, minute, second) = self.time.unwrap_or((0, 0, 0));
        self.at(self.days(), hour, minute, second)
    }

    fn at(&self, days: i64, hour: u32, minute: u32, second: u32) -> Option<i64> {
        let (year, month, day) = civil_from_days(days);
        match &self.zone {
            Zone::Utc => Some(days * DAY + (hour * 3600 + minute * 60 + second) as i64),
            Zone::Named(name) => zone::utc(Some(name), year, month, day, hour, minute, second),
            Zone::Floating => zone::utc(None, year, month, day, hour, minute, second),
        }
    }
}

#[derive(Default)]
struct Raw {
    uid: String,
    name: String,
    start: Option<Stamp>,
    end: Option<Stamp>,
    duration: Option<i64>,
    rule: Option<String>,
    exdates: Vec<Stamp>,
    recurrence: Option<Stamp>,
    cancelled: bool,
    place: String,
    link: Option<String>,
    people: usize,
}

impl Raw {
    fn read(&mut self, name: &str, params: &str, value: &str, zones: &mut HashMap<String, Zone>) {
        match name {
            "UID" => self.uid = value.to_string(),
            "SUMMARY" => self.name = unescape(value),
            "LOCATION" => self.place = unescape(value),
            "ATTENDEE" => self.people += 1,
            "DESCRIPTION" | "URL" | "X-GOOGLE-CONFERENCE" | "X-MICROSOFT-SKYPETEAMSMEETINGURL" if self.link.is_none() => {
                self.link = meeting(&unescape(value));
            }
            "DTSTART" => self.start = stamp(value, params, zones),
            "DTEND" => self.end = stamp(value, params, zones),
            "DURATION" => self.duration = duration(value),
            "RRULE" => self.rule = Some(value.to_string()),
            "EXDATE" => self.exdates.extend(value.split(',').filter_map(|v| stamp(v, params, zones))),
            "RECURRENCE-ID" => self.recurrence = stamp(value, params, zones),
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<usize>,
    until: Option<Stamp>,
    by_day: Vec<(i32, u32)>,
    by_month_day: Vec<i64>,
}

fn meeting(text: &str) -> Option<String> {
    text.split(|c: char| c.is_whitespace() || "<>\"'()".contains(c))
        .filter(|token| token.starts_with("https://"))
        .map(|token| token.trim_end_matches(['.', ',', ';']))
        .find(|token| provider(token).is_some())
        .map(str::to_string)
}

fn provider(link: &str) -> Option<&'static str> {
    let host = fetch::host(link).to_ascii_lowercase();
    MEETINGS.iter().find(|(domain, _)| host == *domain || host.ends_with(&format!(".{domain}"))).map(|(_, name)| *name)
}

fn venue(place: &str) -> String {
    if place.starts_with("https://") || place.starts_with("http://") {
        return fetch::host(place).to_string();
    }
    place.to_string()
}

fn read(text: &str) -> (String, Vec<Raw>) {
    let mut zones = HashMap::new();
    let mut title = String::new();
    let mut raws = Vec::new();
    let mut current: Option<Raw> = None;
    let mut depth = 0;
    for line in unfold(text) {
        let Some((head, value)) = split(&line) else {
            continue;
        };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        let name = name.to_ascii_uppercase();
        let event = value.eq_ignore_ascii_case("VEVENT");
        match name.as_str() {
            "BEGIN" if event => {
                current = Some(Raw::default());
                depth = 0;
            }
            "END" if event => raws.extend(current.take()),
            "BEGIN" => depth += 1,
            "END" => depth -= 1,
            "X-WR-CALNAME" if current.is_none() => title = unescape(value),
            _ => {
                let Some(raw) = current.as_mut() else {
                    continue;
                };
                if depth > 0 {
                    continue;
                }
                raw.read(&name, params, value, &mut zones);
            }
        }
    }
    (title, raws)
}

fn expand(raws: &[Raw], from: i64, to: i64) -> Vec<Event> {
    let mut zones = HashMap::new();
    let moved: HashSet<(String, i64)> =
        raws.iter().filter_map(|raw| Some((raw.uid.clone(), raw.recurrence.as_ref()?.utc()?))).collect();
    let mut events = Vec::new();
    for raw in raws {
        if raw.cancelled {
            continue;
        }
        let Some(start) = &raw.start else {
            continue;
        };
        let Some(first) = start.utc() else {
            continue;
        };
        let all_day = start.time.is_none();
        let length = match (&raw.end, raw.duration) {
            (Some(end), _) => end.utc().map_or(0, |end| end - first),
            (None, Some(duration)) => duration,
            (None, None) if all_day => DAY,
            (None, None) => 0,
        }
        .max(0);
        let name = match raw.name.as_str() {
            "" => "Busy".to_string(),
            name => name.to_string(),
        };
        let link = raw.link.clone().or_else(|| meeting(&raw.place));
        let place = match link.as_deref().and_then(provider) {
            Some(provider) => provider.to_string(),
            None => venue(&raw.place),
        };
        let mut add = |begin: i64| {
            if begin < to && begin + length.max(1) > from {
                let (name, place, link) = (name.clone(), place.clone(), link.clone());
                events.push(Event { name, start: begin, end: begin + length, all_day, place, link, people: raw.people });
            }
        };
        let rule = raw.rule.as_deref().and_then(|text| rule(text, &mut zones));
        let Some(rule) = rule.filter(|_| raw.recurrence.is_none()) else {
            add(first);
            continue;
        };
        let skip: HashSet<i64> = raw.exdates.iter().filter_map(Stamp::utc).collect();
        for begin in rule.instances(start, from - length, to) {
            if skip.contains(&begin) || moved.contains(&(raw.uid.clone(), begin)) {
                continue;
            }
            add(begin);
        }
    }
    events.sort_by_key(|event| event.start);
    events
}

impl Rule {
    fn instances(&self, start: &Stamp, from: i64, to: i64) -> Vec<i64> {
        let (hour, minute, second) = start.time.unwrap_or((0, 0, 0));
        let first_day = start.days();
        let until = self.until.as_ref().and_then(|until| {
            let mut until = until.clone();
            if until.zone == Zone::Floating && until.time.is_some() {
                until.zone = start.zone.clone();
            }
            until.utc()
        });
        let mut period = match self.count {
            Some(_) => 0,
            None => self.skip(start, from.div_euclid(DAY)),
        };
        let mut out = Vec::new();
        let mut count = 0;
        for _ in 0..STEPS {
            for day in self.candidates(period, start) {
                if day < first_day {
                    continue;
                }
                let Some(begin) = start.at(day, hour, minute, second) else {
                    continue;
                };
                if until.is_some_and(|until| begin > until) {
                    return out;
                }
                count += 1;
                if self.count.is_some_and(|limit| count > limit) {
                    return out;
                }
                if begin >= to {
                    return out;
                }
                if begin >= from {
                    out.push(begin);
                }
            }
            period += self.interval;
        }
        out
    }

    fn skip(&self, start: &Stamp, day: i64) -> i64 {
        let periods = match self.freq {
            Freq::Daily => day - start.days(),
            Freq::Weekly => (day - start.days()) / 7,
            Freq::Monthly => (civil_from_days(day).0 - start.year) as i64 * 12 + civil_from_days(day).1 as i64 - start.month as i64,
            Freq::Yearly => (civil_from_days(day).0 - start.year) as i64,
        };
        ((periods / self.interval) - 1).max(0) * self.interval
    }

    fn candidates(&self, period: i64, start: &Stamp) -> Vec<i64> {
        let first_day = start.days();
        let mut days = match self.freq {
            Freq::Daily => vec![first_day + period],
            Freq::Weekly => {
                let week = first_day - monday_index(first_day) + 7 * period;
                if self.by_day.is_empty() {
                    vec![week + monday_index(first_day)]
                } else {
                    self.by_day.iter().map(|&(_, wd)| week + ((wd as i64 + 6) % 7)).collect()
                }
            }
            Freq::Monthly => {
                let index = start.year as i64 * 12 + start.month as i64 - 1 + period;
                let (year, month) = (index.div_euclid(12) as i32, (index.rem_euclid(12) + 1) as u32);
                self.month_days(year, month, start.day)
            }
            Freq::Yearly => {
                let year = start.year + period as i32;
                if (start.day as i64) > month_length(year, start.month) {
                    Vec::new()
                } else {
                    vec![days_from_civil(year, start.month, start.day)]
                }
            }
        };
        days.sort_unstable();
        days.dedup();
        days
    }

    fn month_days(&self, year: i32, month: u32, day: u32) -> Vec<i64> {
        let first = days_from_civil(year, month, 1);
        let length = month_length(year, month);
        if !self.by_day.is_empty() {
            return self.by_day.iter().flat_map(|&(n, wd)| nth_weekdays(first, length, n, wd)).collect();
        }
        if !self.by_month_day.is_empty() {
            return self
                .by_month_day
                .iter()
                .map(|&d| if d < 0 { length + d + 1 } else { d })
                .filter(|d| (1..=length).contains(d))
                .map(|d| first + d - 1)
                .collect();
        }
        if day as i64 > length {
            return Vec::new();
        }
        vec![first + day as i64 - 1]
    }
}

fn monday_index(day: i64) -> i64 {
    (weekday(day) as i64 + 6) % 7
}

fn month_length(year: i32, month: u32) -> i64 {
    let (next_year, next_month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    days_from_civil(next_year, next_month, 1) - days_from_civil(year, month, 1)
}

fn nth_weekdays(first: i64, length: i64, n: i32, wd: u32) -> Vec<i64> {
    let start = first + (wd as i64 - weekday(first) as i64).rem_euclid(7);
    let all: Vec<i64> = (0..5).map(|k| start + 7 * k).filter(|day| *day < first + length).collect();
    match n {
        0 => all,
        n if n > 0 => all.get(n as usize - 1).copied().into_iter().collect(),
        n => all.len().checked_sub(n.unsigned_abs() as usize).and_then(|i| all.get(i).copied()).into_iter().collect(),
    }
}

fn rule(text: &str, zones: &mut HashMap<String, Zone>) -> Option<Rule> {
    let mut freq = None;
    let mut rule = Rule { freq: Freq::Daily, interval: 1, count: None, until: None, by_day: Vec::new(), by_month_day: Vec::new() };
    for pair in text.split(';') {
        let (key, value) = pair.split_once('=')?;
        match key.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = match value.to_ascii_uppercase().as_str() {
                    "DAILY" => Some(Freq::Daily),
                    "WEEKLY" => Some(Freq::Weekly),
                    "MONTHLY" => Some(Freq::Monthly),
                    "YEARLY" => Some(Freq::Yearly),
                    _ => return None,
                }
            }
            "INTERVAL" => rule.interval = value.parse::<i64>().ok()?.max(1),
            "COUNT" => rule.count = Some(value.parse().ok()?),
            "UNTIL" => rule.until = stamp(value, "", zones),
            "BYDAY" => rule.by_day = value.split(',').map(weekday_code).collect::<Option<Vec<_>>>()?,
            "BYMONTHDAY" => rule.by_month_day = value.split(',').map(|d| d.parse().ok()).collect::<Option<Vec<_>>>()?,
            "BYSETPOS" | "BYMONTH" | "BYYEARDAY" | "BYWEEKNO" | "BYHOUR" | "BYMINUTE" => return None,
            _ => {}
        }
    }
    rule.freq = freq?;
    Some(rule)
}

fn weekday_code(code: &str) -> Option<(i32, u32)> {
    let cut = code.len().checked_sub(2)?;
    let (number, name) = code.split_at(cut);
    let wd = match name.to_ascii_uppercase().as_str() {
        "SU" => 0,
        "MO" => 1,
        "TU" => 2,
        "WE" => 3,
        "TH" => 4,
        "FR" => 5,
        "SA" => 6,
        _ => return None,
    };
    let number = number.trim_start_matches('+');
    if number.is_empty() {
        return Some((0, wd));
    }
    Some((number.parse().ok()?, wd))
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let (Some(rest), Some(last)) = (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            last.push_str(rest);
            continue;
        }
        lines.push(line.to_string());
    }
    lines
}

fn split(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (index, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
            continue;
        }
        if c == ':' && !quoted {
            return Some((&line[..index], &line[index + 1..]));
        }
    }
    None
}

fn param<'a>(params: &'a str, key: &str) -> Option<&'a str> {
    params
        .split(';')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value.trim_matches('"'))
}

fn stamp(value: &str, params: &str, zones: &mut HashMap<String, Zone>) -> Option<Stamp> {
    let value = value.trim();
    let digits = |from: usize, to: usize| value.get(from..to)?.parse::<u32>().ok();
    let year = value.get(0..4)?.parse::<i32>().ok()?;
    let month = digits(4, 6).filter(|m| (1..=12).contains(m))?;
    let day = digits(6, 8).filter(|d| (1..=31).contains(d))?;
    if value.len() == 8 {
        return Some(Stamp { year, month, day, time: None, zone: Zone::Floating });
    }
    if value.as_bytes().get(8) != Some(&b'T') {
        return None;
    }
    let time = (digits(9, 11)?, digits(11, 13)?, digits(13, 15)?);
    let zone = match (value.ends_with('Z'), param(params, "TZID")) {
        (true, _) => Zone::Utc,
        (false, Some(id)) => resolve(id, zones),
        (false, None) => Zone::Floating,
    };
    Some(Stamp { year, month, day, time: Some(time), zone })
}

fn resolve(id: &str, zones: &mut HashMap<String, Zone>) -> Zone {
    zones
        .entry(id.to_string())
        .or_insert_with(|| {
            if zone::known(id).is_some() {
                return Zone::Named(id.to_string());
            }
            match zone::from_windows(id) {
                Some(name) => Zone::Named(name),
                None => Zone::Floating,
            }
        })
        .clone()
}

fn duration(value: &str) -> Option<i64> {
    let (sign, rest) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let rest = rest.strip_prefix('P')?;
    let mut total = 0;
    let mut number = 0;
    for c in rest.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = number * 10 + digit as i64;
            continue;
        }
        let unit = match c {
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => HOUR,
            'M' => MINUTE,
            'S' => 1,
            'T' => continue,
            _ => return None,
        };
        total += number * unit;
        number = 0;
    }
    Some(sign * total)
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push(' '),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        days_from_civil(y, mo, d) * DAY + (h * 3600 + mi * 60) as i64
    }

    fn ics(events: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Work\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Lisbon\r\nBEGIN:STANDARD\r\nTZNAME:WET\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n{events}END:VCALENDAR\r\n")
    }

    fn parse(text: &str, from: i64, to: i64) -> Vec<Event> {
        let mut events = expand(&read(text).1, from, to);
        events.sort_by_key(|event| event.start);
        events
    }

    fn meeting_at(start: i64, name: &str, extra: &str) -> String {
        let stamp = |at: i64| {
            let (year, month, day) = civil_from_days(at.div_euclid(DAY));
            let rest = at.rem_euclid(DAY);
            format!("{year:04}{month:02}{day:02}T{:02}{:02}00Z", rest / 3600, rest % 3600 / 60)
        };
        format!("BEGIN:VEVENT\r\nUID:{name}\r\nSUMMARY:{name}\r\nDTSTART:{}\r\nDTEND:{}\r\n{extra}END:VEVENT\r\n", stamp(start), stamp(start + 1800))
    }

    fn calendar(now: i64, events: &str) -> Calendar {
        let mut calendar = Calendar::new();
        calendar.hour24 = true;
        calendar.connect(vec!["https://calendar.google.com/a.ics".into()], now);
        calendar.take("https://calendar.google.com/a.ics", Some(&ics(events)), now);
        calendar
    }

    fn noon() -> i64 {
        let day = today(epoch() as i64).unwrap();
        bounds(day).unwrap().0 + 12 * HOUR
    }

    #[test]
    fn a_single_event_in_utc_with_a_folded_summary() {
        let text = ics("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Design\r\n  review\\, round 2\r\nDTSTART:20261201T150000Z\r\nDTEND:20261201T160000Z\r\nBEGIN:VALARM\r\nSUMMARY:alarm\r\nEND:VALARM\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 12, 1, 0, 0), at(2026, 12, 9, 0, 0));
        let expected = Event { name: "Design review, round 2".into(), start: at(2026, 12, 1, 15, 0), end: at(2026, 12, 1, 16, 0), ..Event::default() };
        assert_eq!(events, [expected]);
    }

    #[test]
    fn an_event_knows_its_meeting_link_place_and_people() {
        let meet = "LOCATION:Room 4\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nATTENDEE;CN=A:mailto:a@x.example\r\nATTENDEE;CN=B:mailto:b@x.example\r\n";
        let teams = "DESCRIPTION:Join here\\n<https://teams.microsoft.com/l/meetup-join/19%3a>.\\nBring notes https://evil.example/x\r\n";
        let gym = "LOCATION:Smart Fit\r\nDESCRIPTION:See https://evil.example/login\r\n";
        let start = at(2026, 12, 1, 15, 0);
        let text = ics(&[meeting_at(start, "Standup", meet), meeting_at(start + 3600, "Review", teams), meeting_at(start + 7200, "Gym", gym)].concat());
        assert_eq!(read(&text).0, "Work");
        let events = parse(&text, start - DAY, start + DAY);
        assert_eq!(events[0].place, "Google Meet");
        assert_eq!(events[0].link.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert_eq!(events[0].people, 2);
        assert_eq!(events[1].place, "Teams");
        assert_eq!(events[1].link.as_deref(), Some("https://teams.microsoft.com/l/meetup-join/19%3a"));
        assert_eq!(events[2].place, "Smart Fit");
        assert_eq!(events[2].link, None, "only a known meeting host is ever opened");
    }

    #[test]
    fn the_island_stays_calm_and_turns_bold_five_minutes_before() {
        let now = noon();
        let calendar = calendar(now, &meeting_at(now + 12 * MINUTE, "Standup", ""));
        let far = calendar.status(now);
        assert_eq!(far.tone, Tone::Calm);
        assert_eq!(far.parts[1..], [Part::Title("Standup".into()), Part::Detail("in 12m".into())]);
        let close = calendar.status(now + 8 * MINUTE);
        assert_eq!(close.tone, Tone::Calm);
        assert_eq!(close.parts[1..], [Part::Title("Standup".into()), Part::Title("in 4m".into())]);
        let begun = calendar.status(now + 13 * MINUTE);
        assert_eq!(begun.parts[2], Part::Title("now".into()));
        let settled = calendar.status(now + 20 * MINUTE);
        assert_eq!(settled.parts[2], Part::Detail("now".into()));
    }

    #[test]
    fn a_heads_up_shows_from_the_lead_time_until_a_minute_after_the_start() {
        let now = noon();
        let extra = "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\nATTENDEE:mailto:a@x.example\r\nATTENDEE:mailto:b@x.example\r\nATTENDEE:mailto:c@x.example\r\n";
        let mut calendar = calendar(now, &meeting_at(now + 10 * MINUTE, "Standup", extra));
        assert_eq!(calendar.heads_up(now + 7 * MINUTE), None);
        let notice = calendar.heads_up(now + 8 * MINUTE).unwrap();
        assert_eq!((notice.name.as_str(), notice.chip.as_str(), notice.text.as_str()), ("Standup", "in 2 min", "Google Meet \u{b7} 3 people"));
        assert_eq!(calendar.heads_up(now + 10 * MINUTE + 30).unwrap().chip, "now");
        assert_eq!(calendar.heads_up(now + 11 * MINUTE), None);
        let join = calendar.open(&notice.key, Instant::now());
        assert_eq!(join, Action::Open("https://meet.google.com/abc".into()));
        calendar.set("lead", &json!("10")).unwrap();
        assert_eq!(calendar.heads_up(now).unwrap().chip, "in 10 min");
        calendar.set("lead", &json!("off")).unwrap();
        assert_eq!(calendar.heads_up(now + 9 * MINUTE), None);
        assert!(calendar.set("lead", &json!("3")).is_err());
    }

    #[test]
    fn the_card_lists_one_day_and_steps_through_the_days() {
        let now = noon();
        let events = [
            meeting_at(now - 2 * HOUR, "Done already", ""),
            meeting_at(now + 30 * MINUTE, "Standup", "LOCATION:Room 4\r\n"),
            meeting_at(now + 3 * HOUR, "Review", "LOCATION:https://zoom.us/j/123\r\n"),
            meeting_at(now + DAY, "Tomorrow call", ""),
            meeting_at(now - DAY, "Yesterday call", ""),
        ]
        .concat();
        let mut calendar = calendar(now, &events);
        let names = |calendar: &Calendar| calendar.slots(now).into_iter().map(|slot| (slot.name, slot.note, slot.hot)).collect::<Vec<_>>();
        assert_eq!(names(&calendar), [("Standup".to_string(), "in 30m".to_string(), false), ("Review".to_string(), "Zoom".to_string(), false)]);
        assert_eq!(calendar.pages(now).unwrap().title, "Today");
        assert_eq!(calendar.tail(now), [Part::Detail("2 events".into())]);
        calendar.flip(1, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Tomorrow");
        assert_eq!(names(&calendar), [("Tomorrow call".to_string(), String::new(), false)]);
        calendar.flip(-2, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Yesterday");
        assert_eq!(names(&calendar)[0].0, "Yesterday call");
        calendar.flip(-60, now);
        let far = calendar.pages(now).unwrap();
        assert!(!far.back, "the pager stops 30 days back");
        assert!(far.detail.is_empty());
        calendar.flip(0, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Today");
        assert_eq!(names(&calendar).len(), 2);
    }

    #[test]
    fn several_calendars_share_one_day_and_an_empty_day_says_so() {
        let now = noon();
        let mut calendar = calendar(now, &meeting_at(now + HOUR, "Work sync", ""));
        calendar.set("links", &json!(["https://calendar.google.com/a.ics", "webcal://outlook.example/b.ics"])).unwrap();
        assert_eq!(calendar.fetches().len(), 2);
        let personal = ics(&meeting_at(now + 2 * HOUR, "Dentist", "")).replace("Work", "Personal");
        calendar.take("https://outlook.example/b.ics", Some(&personal), now);
        let names: Vec<String> = calendar.slots(now).into_iter().map(|slot| slot.name).collect();
        assert_eq!(names, ["Work sync", "Dentist"]);
        let Kind::Links { names, .. } = &calendar.fields()[0].kind else {
            panic!("the first field lists the calendars");
        };
        assert_eq!(names, &["Work \u{b7} calendar.google.com", "Personal \u{b7} outlook.example"]);
        calendar.set("links", &json!(["https://outlook.example/b.ics"])).unwrap();
        assert_eq!(calendar.slots(now).len(), 1, "a removed calendar takes its events with it");
        calendar.flip(5, now);
        assert!(matches!(&calendar.sections(Instant::now())[0], Section::Rows(rows) if rows[0].name == "Nothing on this day"));
        calendar.set("link", &json!("https://calendar.google.com/a.ics")).unwrap();
        assert_eq!(calendar.settings()["links"], json!(["https://outlook.example/b.ics", "https://calendar.google.com/a.ics"]));
    }

    #[test]
    fn a_zoned_event_follows_its_zone() {
        let text = ics("BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Call\r\nDTSTART;TZID=America/Sao_Paulo:20261202T090000\r\nDURATION:PT30M\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 12, 1, 0, 0), at(2026, 12, 9, 0, 0));
        assert_eq!(events[0].start, at(2026, 12, 2, 12, 0));
        assert_eq!(events[0].end, at(2026, 12, 2, 12, 30));
    }

    #[test]
    fn a_weekly_meeting_repeats_on_its_days_and_skips_exceptions() {
        let text = ics("BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Standup\r\nDTSTART:20250106T100000Z\r\nDTEND:20250106T101500Z\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR\r\nEXDATE:20261202T100000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nRECURRENCE-ID:20261204T100000Z\r\nSUMMARY:Standup (moved)\r\nDTSTART:20261204T140000Z\r\nDTEND:20261204T141500Z\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 11, 30, 0, 0), at(2026, 12, 8, 0, 0));
        let starts: Vec<(i64, &str)> = events.iter().map(|e| (e.start, e.name.as_str())).collect();
        assert_eq!(
            starts,
            [
                (at(2026, 11, 30, 10, 0), "Standup"),
                (at(2026, 12, 4, 14, 0), "Standup (moved)"),
                (at(2026, 12, 7, 10, 0), "Standup"),
            ]
        );
    }

    #[test]
    fn counts_untils_and_monthly_weekdays() {
        let text = ics("BEGIN:VEVENT\r\nUID:d\r\nSUMMARY:Daily\r\nDTSTART:20261130T080000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:e\r\nSUMMARY:Review\r\nDTSTART:20260101T170000Z\r\nRRULE:FREQ=MONTHLY;BYDAY=1TU\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:f\r\nSUMMARY:Gone\r\nDTSTART:20260101T170000Z\r\nRRULE:FREQ=DAILY;UNTIL=20261130T000000Z\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 11, 30, 0, 0), at(2026, 12, 9, 0, 0));
        let names: Vec<(&str, i64)> = events.iter().map(|e| (e.name.as_str(), e.start)).collect();
        assert_eq!(
            names,
            [
                ("Daily", at(2026, 11, 30, 8, 0)),
                ("Daily", at(2026, 12, 1, 8, 0)),
                ("Review", at(2026, 12, 1, 17, 0)),
                ("Daily", at(2026, 12, 2, 8, 0)),
            ]
        );
    }

    #[test]
    fn cancelled_events_are_dropped_and_all_day_events_kept() {
        let text = ics("BEGIN:VEVENT\r\nUID:g\r\nSUMMARY:Off\r\nSTATUS:CANCELLED\r\nDTSTART:20261201T100000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:h\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261203\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 11, 30, 0, 0), at(2026, 12, 9, 0, 0));
        assert_eq!(events.len(), 1);
        assert!(events[0].all_day);
        assert_eq!(events[0].end - events[0].start, DAY);
    }

    #[test]
    fn durations_and_weekday_codes() {
        assert_eq!(duration("PT1H30M"), Some(5400));
        assert_eq!(duration("P1D"), Some(DAY));
        assert_eq!(duration("-PT15M"), Some(-900));
        assert_eq!(weekday_code("-1FR"), Some((-1, 5)));
        assert_eq!(weekday_code("MO"), Some((0, 1)));
    }
}
