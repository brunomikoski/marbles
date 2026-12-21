use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::fetch::{self, Fetch};
use crate::inbox::Reply;
use crate::secure;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{
    Action, Ask, Command, Glyph, Integration, Item, Notice, Outcome, Pager, Part, Section, Slot, Status, Tone, AGENDA_WINDOW,
};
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
const GOOGLE_WEB: &str = "https://calendar.google.com/calendar/r";
const CONNECT: &str = "connect";
const ADD: &str = "add-google";
const LINKED: &str = "linked";
const NO_GOOGLE: &str = "This build runs without Google Calendar. Add an iCal link here.";
const REMOVE: &str = "remove-";
const PICK: &str = "google-";
const LIST: &str = "https://www.googleapis.com/calendar/v3/users/me/calendarList?minAccessRole=reader&fields=items(id,summary,summaryOverride,primary,selected)";
const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/";
const EVENT_FIELDS: &str = "items(status,summary,location,description,start,end,hangoutLink,attendees(email,self,responseStatus),conferenceData(entryPoints(entryPointType,uri)))";
const LIST_EVERY: Duration = Duration::from_secs(30 * 60);
const GOOGLE_EVERY: Duration = Duration::from_secs(5 * 60);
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

    fn joinable(&self, now: i64) -> bool {
        !self.all_day && self.link.is_some() && self.running(now)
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

#[derive(Clone, PartialEq, Debug)]
struct Listed {
    id: String,
    name: String,
    primary: bool,
    selected: bool,
}

struct Book {
    id: String,
    raws: Vec<Raw>,
    loaded: bool,
    problem: Option<Problem>,
}

struct Google {
    id: String,
    email: String,
    listed: Option<Vec<Listed>>,
    picked: Option<Vec<String>>,
    books: Vec<Book>,
    problem: Option<Problem>,
}

impl Google {
    fn new(id: String, email: String) -> Self {
        Self { id, email, listed: None, picked: None, books: Vec::new(), problem: None }
    }

    fn name(&self) -> String {
        if !self.email.is_empty() {
            return self.email.clone();
        }
        let primary = self.listed.iter().flatten().find(|calendar| calendar.primary);
        primary.map_or_else(|| "Google account".to_string(), |calendar| calendar.id.clone())
    }

    fn key(&self) -> String {
        format!("{PICK}{}", self.id)
    }

    fn list_url(&self) -> String {
        format!("{LIST}#{}", self.id)
    }

    fn picks(&self) -> Value {
        match (&self.picked, &self.listed) {
            (Some(picked), _) => json!(picked),
            (None, Some(_)) => json!(self.chosen().iter().map(|calendar| calendar.id.as_str()).collect::<Vec<_>>()),
            (None, None) => Value::Null,
        }
    }

    fn chosen(&self) -> Vec<&Listed> {
        let Some(listed) = &self.listed else {
            return Vec::new();
        };
        match &self.picked {
            Some(picked) => listed.iter().filter(|calendar| picked.contains(&calendar.id)).collect(),
            None => listed.iter().filter(|calendar| calendar.primary || calendar.selected).collect(),
        }
    }

    fn shelve(&mut self, taken: &mut HashSet<String>) {
        let wanted: Vec<String> = self.chosen().iter().map(|calendar| calendar.id.clone()).filter(|id| taken.insert(id.clone())).collect();
        let mut old = std::mem::take(&mut self.books);
        for id in wanted {
            let book = match old.iter().position(|book| book.id == id) {
                Some(at) => old.swap_remove(at),
                None => Book { id, raws: Vec::new(), loaded: false, problem: None },
            };
            self.books.push(book);
        }
    }

    fn loaded(&self) -> bool {
        if self.listed.is_none() {
            return false;
        }
        if self.books.is_empty() {
            return true;
        }
        self.books.iter().any(|book| book.loaded)
    }

    fn problem(&self) -> Option<Problem> {
        self.problem.or_else(|| self.books.iter().find_map(|book| book.problem))
    }
}

pub struct Calendar {
    feeds: Vec<Feed>,
    connectable: bool,
    google: Vec<Google>,
    lead: i64,
    near: Vec<Event>,
    shown: Option<i64>,
    page: Vec<Event>,
    hour24: bool,
    answered: Vec<i64>,
    cached_fetches: RefCell<Option<(Option<i64>, Vec<Fetch>)>>,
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

fn ranked(mut events: Vec<&Event>, until: i64) -> Vec<&Event> {
    events.sort_by_key(|event| match (event.all_day, event.start < until) {
        (false, true) => 0,
        (true, _) => 1,
        (false, false) => 2,
    });
    events
}

fn date(day: i64) -> String {
    let (_, month, date) = civil_from_days(day);
    format!("{} {date} {}", DAYS[weekday(day) as usize], MONTHS[month as usize - 1])
}

impl Calendar {
    pub fn new() -> Self {
        Self {
            feeds: Vec::new(),
            connectable: false,
            google: Vec::new(),
            lead: LEAD,
            near: Vec::new(),
            shown: None,
            page: Vec::new(),
            hour24: zone::hour24(),
            answered: Vec::new(),
            cached_fetches: RefCell::new(None),
        }
    }

    pub const ID: &'static str = "calendar";

    pub fn google(mut self, accounts: Vec<(String, String)>, connectable: bool) -> Self {
        self.connectable = connectable;
        self.link(accounts);
        self
    }

    fn link(&mut self, accounts: Vec<(String, String)>) {
        let mut kept = std::mem::take(&mut self.google);
        for (id, email) in accounts {
            let google = match kept.iter().position(|google| google.id == id) {
                Some(at) => kept.remove(at),
                None => Google::new(id, email),
            };
            self.google.push(google);
        }
        *self.cached_fetches.borrow_mut() = None;
    }

    fn offer(&self) -> bool {
        self.connectable && self.google.is_empty() && self.feeds.is_empty()
    }

    fn ready(&self) -> bool {
        self.feeds.iter().any(|feed| feed.loaded) || self.google.iter().any(Google::loaded)
    }

    fn empty(&self) -> bool {
        self.feeds.is_empty() && self.google.is_empty()
    }

    fn problem(&self) -> Option<Problem> {
        self.feeds.iter().find_map(|feed| feed.problem).or_else(|| self.google.iter().find_map(Google::problem))
    }

    fn account(&mut self, id: &str) -> Option<&mut Google> {
        self.google.iter_mut().find(|google| google.id == id)
    }

    fn shelve(&mut self) {
        let mut taken = HashSet::new();
        for google in &mut self.google {
            google.shelve(&mut taken);
        }
    }

    fn take_list(&mut self, account: &str, body: Option<&str>, now: i64) {
        let Some(google) = self.account(account) else {
            return;
        };
        let Some(listed) = body.and_then(listed) else {
            google.problem = Some(Problem::Offline);
            self.rebuild(now);
            return;
        };
        google.listed = Some(listed);
        google.problem = None;
        self.shelve();
        *self.cached_fetches.borrow_mut() = None;
        let books: usize = self.google.iter().map(|google| google.books.len()).sum();
        note!("calendar: {} Google accounts, {books} calendars shown", self.google.len());
        *self.cached_fetches.borrow_mut() = None;
        self.rebuild(now);
    }

    fn take_book(&mut self, account: &str, url: &str, body: Option<&str>, now: i64) {
        let Some(id) = book_id(url) else {
            return;
        };
        let Some(google) = self.account(account) else {
            return;
        };
        let Some(book) = google.books.iter_mut().find(|book| book.id == id) else {
            return;
        };
        let Some(raws) = body.and_then(google_raws) else {
            book.problem = Some(Problem::Offline);
            self.rebuild(now);
            return;
        };
        book.raws = raws;
        book.loaded = true;
        book.problem = None;
        self.rebuild(now);
        note!("calendar: {} events in the next 8 days", self.near.len());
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
        *self.cached_fetches.borrow_mut() = None;
        self.rebuild(now);
    }

    fn expand(&self, from: i64, to: i64) -> Vec<Event> {
        let ical = self.feeds.iter().map(|feed| &feed.raws);
        let google = self.google.iter().flat_map(|google| &google.books).map(|book| &book.raws);
        let mut events: Vec<Event> = ical.chain(google).flat_map(|raws| expand(raws, from, to)).collect();
        events.sort_by(|a, b| (a.start, &a.name, a.end).cmp(&(b.start, &b.name, b.end)));
        events.dedup_by(|a, b| a.start == b.start && a.end == b.end && a.name == b.name);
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
        *self.cached_fetches.borrow_mut() = None;
        self.rebuild(now);
    }

    fn listed(&self, now: i64) -> Vec<&Event> {
        if self.shown.is_some() {
            return ranked(self.page.iter().collect(), i64::MAX);
        }
        let Some((from, to)) = today(now).and_then(bounds) else {
            return Vec::new();
        };
        let left = self.near.iter().filter(|event| event.start < to && event.over() > from && event.over() > now).collect();
        ranked(left, now + AGENDA_WINDOW)
    }

    fn next(&self, now: i64) -> Option<&Event> {
        let timed = || self.near.iter().filter(|event| !event.all_day);
        let soon = timed().find(|event| event.start > now && event.start - now <= SOON);
        let current = timed().find(|event| event.running(now));
        let upcoming = timed().find(|event| event.start > now);
        soon.or(current).or(upcoming)
    }

    fn urgent(&self, event: &Event, now: i64) -> bool {
        if self.answered.contains(&event.start) {
            return false;
        }
        event.hot(now) || event.joinable(now)
    }

    fn on_now(&self, now: i64) -> Option<String> {
        self.near.iter().find(|event| event.joinable(now)).map(|event| event.name.clone())
    }

    fn joining(&self, now: i64) -> Option<&Event> {
        self.near.iter().find(|event| event.joinable(now) && !self.answered.contains(&event.start))
    }

    fn settle(&mut self, start: i64, now: i64) {
        self.answered.retain(|answered| *answered > now - DAY);
        if !self.answered.contains(&start) {
            self.answered.push(start);
        }
    }

    fn join(&self, now: i64) -> Option<Item> {
        let event = self.joining(now)?;
        let started = format!("Started at {}", self.time(event.start));
        let text = match event.place.as_str() {
            "" => started,
            place => format!("{started} on {place}"),
        };
        let parts = vec![Part::Glyph(Glyph::Calendar, INK), Part::Title(event.name.clone()), Part::Detail("join now".into()), Part::Beacon];
        let ask = Ask { text, options: vec!["Join".into(), "Dismiss".into()], held: true, ..Ask::default() };
        Some(Item {
            key: format!("meet-{}", event.start),
            status: Status::new(Tone::Attention, parts),
            busy: false,
            source: "",
            name: event.name.clone(),
            activity: None,
            row: Default::default(),
            ask: Some(ask),
        })
    }

    fn prompt(&self, now: i64) -> Option<Item> {
        if let Some(join) = self.join(now) {
            return Some(join);
        }
        let event = self.next(now).filter(|event| self.urgent(event, now))?;
        let lead = match event.running(now) {
            true => "Started",
            false => "Starts",
        };
        let at = format!("{lead} at {}", self.time(event.start));
        let text = match (event.place.as_str(), &event.link) {
            ("", _) => at,
            (place, Some(_)) => format!("{at} on {place}"),
            (place, None) => format!("{at} \u{b7} {place}"),
        };
        let options = match event.link {
            Some(_) => vec!["Join".into(), "Dismiss".into()],
            None => vec!["Dismiss".into()],
        };
        let parts = vec![Part::Glyph(Glyph::Calendar, INK), Part::Title(event.name.clone()), Part::Detail(self.when(event, now))];
        let ask = Ask { text, options, held: true, ..Ask::default() };
        Some(Item {
            key: format!("meet-{}", event.start),
            // Calm on purpose: an Attention item raises the card by itself, which only an online meeting's start may do.
            status: Status::new(Tone::Calm, parts),
            busy: false,
            source: "",
            name: event.name.clone(),
            activity: None,
            row: Default::default(),
            ask: Some(ask),
        })
    }

    fn reply(&mut self, key: &str, index: usize, now: i64) -> (Action, Option<Outcome>) {
        let Some(event) = self.target(key, now).cloned() else {
            return (Action::None, None);
        };
        self.settle(event.start, now);
        let Some(link) = event.link.filter(|_| index == 0) else {
            return (Action::None, None);
        };
        (Action::Open(link), Some(Outcome::new(true, &event.name, &format!("Opening {}", event.place))))
    }

    fn follow(&mut self, key: &str, now: i64) -> Action {
        let Some(event) = self.target(key, now).cloned() else {
            return self.web();
        };
        let Some(link) = event.link.clone() else {
            return self.web();
        };
        if self.urgent(&event, now) {
            self.settle(event.start, now);
        }
        Action::Open(link)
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

    fn format_range(&self, start: i64, end: i64) -> String {
        if end <= start {
            return String::new();
        }
        let (a, b) = (self.time(start), self.time(end));
        if a.is_empty() || b.is_empty() {
            return String::new();
        }
        if !self.hour24 {
            for suffix in [" AM", " PM"] {
                if let (Some(left), true) = (a.strip_suffix(suffix), b.ends_with(suffix)) {
                    return format!("{left} \u{2013} {b}");
                }
            }
        }
        format!("{a} \u{2013} {b}")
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
        let can_feature = self.shown.is_none() && self.prompt(now).is_none();
        let can_open = self.web() != Action::None;
        let mut featured_used = false;
        let mut out = Vec::new();
        for (at, event) in self.listed(now).iter().enumerate() {
            let when = match event.all_day {
                true => "all day".to_string(),
                false => self.time(event.start),
            };
            let (note, hot) = self.note(event, now);
            let span = match event.all_day {
                true => None,
                false => Some((event.start, event.over())),
            };
            let live = !event.all_day && event.running(now);
            let joinable = !event.all_day && event.link.is_some();
            let range = if event.all_day { String::new() } else { self.format_range(event.start, event.end) };
            let place = event.place.clone();
            let featured = can_feature && !event.all_day && !featured_used;
            if featured {
                featured_used = true;
            }
            out.push(Slot {
                key: match self.shown {
                    Some(day) => format!("ev-{at}@{day}"),
                    None => format!("ev-{at}"),
                },
                when,
                name: event.name.clone(),
                note,
                hot,
                all_day: event.all_day,
                span,
                range,
                place,
                live,
                featured,
                joinable,
                clickable: can_open || event.link.is_some(),
            });
        }
        out
    }

    fn rows(&self, now: i64) -> Vec<Item> {
        let ical = || Item::row("help", "Add a calendar", "via iCal", Some("Use a private link from Outlook, iCloud or Google.".into()));
        if self.offer() {
            let how = "Allow both read-only calendar permissions.";
            return vec![Item::row(CONNECT, "Connect calendar", "with Google", Some(how.into())), ical()];
        }
        if self.empty() && !self.connectable {
            return vec![Item::row("help", "Add your calendar", "iCal link", Some(NO_GOOGLE.into()))];
        }
        if self.empty() {
            return vec![ical()];
        }
        let info = |label: &str, detail: &str, how| {
            let mut item = Item::row("web", label, detail, how);
            if self.web() == Action::None {
                item.row.kind = crate::status::RowKind::ReadOnly;
            }
            item
        };
        if !self.ready() {
            let only = match self.problem() {
                Some(Problem::Offline) => info("Calendar offline", "trying again", None),
                Some(Problem::NotCalendar) => {
                    let how = "Copy the secret address in iCal format, then paste again";
                    Item::row("help", "Invalid calendar link", "Edit links", Some(how.into()))
                }
                None => info("Loading your calendar", "", None),
            };
            return vec![only];
        }
        if self.problem().is_some() {
            return vec![info("No events to show", "", Some("Some calendars could not refresh.".into()))];
        }
        if self.shown.is_some() {
            return vec![info("Nothing on this day", "", None)];
        }
        let next = self.next(now).map(|event| format!("Next: {}, {}", event.name, self.when(event, now)));
        vec![info("Nothing left today", "", next)]
    }

    fn status(&self, now: i64) -> Status {
        let glyph = Part::Glyph(Glyph::Calendar, INK);
        if self.offer() {
            return Status::new(Tone::Calm, vec![glyph, Part::Title("Connect calendar".into())]);
        }
        if self.empty() {
            return Status::new(Tone::Calm, vec![glyph, Part::Title("Add your calendar".into())]);
        }
        if !self.ready() {
            let text = match self.problem() {
                Some(Problem::Offline) => "calendar offline",
                Some(Problem::NotCalendar) => "not an iCal link",
                None => "loading",
            };
            return Status::new(Tone::Calm, vec![glyph, Part::Detail(text.into())]);
        }
        let Some(event) = self.joining(now).or_else(|| self.next(now)) else {
            if self.problem().is_some() {
                return Status::new(Tone::Calm, vec![glyph, Part::Detail("sync incomplete".into())]);
            }
            return Status::new(Tone::Calm, vec![glyph, Part::Detail("nothing coming up".into())]);
        };
        let (name, when) = (Part::Title(event.name.clone()), self.when(event, now));
        if !self.urgent(event, now) {
            return Status::new(Tone::Calm, vec![glyph, name, Part::Detail(when)]);
        }
        Status::new(Tone::Attention, vec![glyph, name, Part::Title(when), Part::Beacon])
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
        Some(Notice {
            key: format!("meet-{}", event.start),
            name: event.name.clone(),
            chip,
            text: facts.join(" \u{b7} "),
            join: event.link.is_some(),
        })
    }

    fn pages(&self, now: i64) -> Option<Pager> {
        if self.empty() {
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
        Some(Pager { title, detail, back: day - today > -BACK, forward: day - today < FORWARD, away: day != today, tabs: false })
    }

    fn tail(&self, now: i64) -> Vec<Part> {
        if !self.ready() {
            return Vec::new();
        }
        if self.problem().is_some() {
            return vec![Part::Detail("May be out of date".into())];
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
        let target = key.strip_prefix("ev-")?;
        let (at, day) = match target.split_once('@') {
            Some((at, day)) => (at, Some(day.parse::<i64>().ok()?)),
            None => (target, None),
        };
        if day != self.shown {
            return None;
        }
        self.listed(now).get(at.parse::<usize>().ok()?).copied()
    }

    fn web(&self) -> Action {
        if !self.google.is_empty() {
            return Action::Open(GOOGLE_WEB.into());
        }
        for feed in &self.feeds {
            let host = fetch::host(&feed.url);
            if host == "calendar.google.com" {
                return Action::Open(GOOGLE_WEB.into());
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
        Self::ID
    }

    fn title(&self) -> &str {
        "Calendar"
    }

    fn summary(&self) -> &str {
        "Your day, and a heads-up before each meeting"
    }

    fn receive(&mut self, path: &str, _: &[u8], reply: Reply, _: Instant) {
        if path != LINKED {
            reply.send(json!({ "error": "set the calendar links with settings/calendar" }).to_string());
            return;
        }
        reply.send("{}".into());
        self.link(crate::google::accounts());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let now = epoch() as i64;
        if let Some(prompt) = self.prompt(now) {
            return vec![prompt];
        }
        if self.ready() && !self.listed(now).is_empty() {
            return Vec::new();
        }
        self.rows(now)
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        let now = epoch() as i64;
        let mut sections: Vec<Section> = self.prompt(now).into_iter().map(|prompt| Section::Rows(vec![prompt])).collect();
        let slots = self.slots(now);
        if !self.ready() || slots.is_empty() {
            sections.push(Section::Rows(self.rows(now)));
            return sections;
        }
        sections.push(Section::Agenda(slots));
        sections
    }

    fn idle(&self, _: Instant) -> Status {
        let status = self.status(epoch() as i64);
        if self.ready() && self.problem().is_some() {
            return status.aged();
        }
        status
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

    fn meeting(&self, _: Instant) -> Option<String> {
        self.on_now(epoch() as i64)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if key == "help" {
            return Action::Picker("links");
        }
        if key == CONNECT {
            return Action::Connect;
        }
        self.follow(key, epoch() as i64)
    }

    fn answer(&mut self, key: &str, index: usize, _: Instant) -> (Action, Option<Outcome>) {
        self.reply(key, index, epoch() as i64)
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        next_wake(&self.near, self.lead, epoch() as i64)
    }

    fn save(&self, _: Instant) -> Value {
        json!({ "answered": self.answered })
    }

    fn restore(&mut self, state: &Value, _: Instant) {
        let since = epoch() as i64 - DAY;
        let Some(answered) = state["answered"].as_array() else {
            return;
        };
        self.answered = answered.iter().filter_map(Value::as_i64).filter(|start| *start > since).collect();
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let names = self.feeds.iter().map(Feed::label).collect();
        let mut fields = Vec::new();
        for google in &self.google {
            let listed = google.listed.as_deref().unwrap_or_default();
            if listed.is_empty() {
                continue;
            }
            let choices = listed.iter().map(|calendar| Choice::new(&calendar.id, &calendar.name, "")).collect();
            let label = match self.google.len() {
                1 => "Google calendars".to_string(),
                _ => google.name(),
            };
            let mut field = Field::new(&google.key(), &label, Kind::Pick { choices, many: true });
            if fields.is_empty() {
                field = field.with_description("Pick the calendars to show. Marbles only reads them.");
            }
            fields.push(field);
        }
        fields.push(Field::new("lead", "Meeting heads-up", Kind::Toggle).with_description("Card rises 2 minutes before a meeting starts"));
        let (label, about) = match self.google.is_empty() {
            false => ("Other calendars (iCal)", "Paste a secret iCal address from Outlook or iCloud to add it"),
            true => ("Calendars (iCal)", "Copy a secret iCal address from Google Calendar, Outlook or iCloud, then paste it here"),
        };
        fields.push(Field::new("links", label, Kind::Links { help: HELP.into(), names }).with_description(about));
        fields
    }

    fn settings(&self) -> Value {
        let mut values = json!({ "links": self.links(), "lead": self.lead > 0 });
        for google in &self.google {
            values[google.key()] = google.picks();
        }
        values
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
            key if key.starts_with(PICK) => {
                let Some(google) = self.google.iter_mut().find(|google| google.key() == key) else {
                    return Err(format!("Calendar has no setting \"{key}\""));
                };
                google.picked = match value {
                    Value::Null => None,
                    Value::Array(ids) => Some(ids.iter().filter_map(|id| id.as_str().map(str::to_string)).collect()),
                    _ => return Err("send a list of calendar ids".into()),
                };
                self.shelve();
                *self.cached_fetches.borrow_mut() = None;
                self.rebuild(now);
                Ok(())
            }
            "lead" => {
                if let Some(on) = value.as_bool() {
                    self.lead = if on { LEAD } else { 0 };
                    return Ok(());
                }
                let allowed: Vec<&str> = LEADS.iter().map(|(value, _, _)| *value).collect();
                let picked = settings::one(&allowed, value)?;
                self.lead = LEADS.iter().find(|(value, _, _)| *value == picked).map_or(LEAD, |(_, _, seconds)| *seconds);
                Ok(())
            }
            _ => Err(format!("Calendar has no setting \"{key}\"")),
        }
    }

    fn commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        if self.connectable {
            let add = match self.google.is_empty() {
                true => "Connect Google Calendar",
                false => "Add another Google account",
            };
            commands.push(Command { key: ADD.into(), label: add.into() });
        }
        for google in &self.google {
            commands.push(Command { key: format!("{REMOVE}{}", google.id), label: format!("Disconnect {}", google.name()) });
        }
        commands.push(Command { key: "help".into(), label: "How to get your calendar link".into() });
        commands
    }

    fn command(&mut self, key: &str, _: Instant) -> Action {
        if key == "help" {
            return Action::Open(HELP.into());
        }
        if key == ADD && self.connectable {
            return Action::Connect;
        }
        let Some(id) = key.strip_prefix(REMOVE) else {
            return Action::None;
        };
        let Some(at) = self.google.iter().position(|google| google.id == id) else {
            return Action::None;
        };
        self.google.remove(at);
        self.shelve();
        *self.cached_fetches.borrow_mut() = None;
        self.rebuild(epoch() as i64);
        Action::Disconnect(id.to_string())
    }

    fn fetches(&self) -> Vec<Fetch> {
        let today = today(epoch() as i64);
        if let Some((day, cached)) = self.cached_fetches.borrow().as_ref() {
            if *day == today {
                return cached.clone();
            }
        }
        let mut fetches: Vec<Fetch> = self.feeds.iter().map(|feed| Fetch { url: feed.url.clone(), every: EVERY }).collect();
        for google in &self.google {
            fetches.push(Fetch { url: google.list_url(), every: LIST_EVERY });
            let Some(today) = today else {
                continue;
            };
            for book in &google.books {
                fetches.push(Fetch { url: format!("{}#{}", book_url(&book.id, today), google.id), every: GOOGLE_EVERY });
            }
        }
        *self.cached_fetches.borrow_mut() = Some((today, fetches.clone()));
        fetches
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        let now = epoch() as i64;
        let Some((google, account)) = url.split_once('#').filter(|_| fetch::google(url)) else {
            self.take(url, body, now);
            return;
        };
        if google == LIST {
            self.take_list(account, body, now);
            return;
        }
        self.take_book(account, google, body, now);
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

fn listed(body: &str) -> Option<Vec<Listed>> {
    let value: Value = serde_json::from_str(body).ok()?;
    let items = value.get("items")?.as_array()?;
    let calendars = items
        .iter()
        .filter_map(|item| {
            let id = item["id"].as_str()?.to_string();
            let name = item["summaryOverride"].as_str().or(item["summary"].as_str()).unwrap_or(&id).to_string();
            let primary = item["primary"].as_bool().unwrap_or(false);
            let selected = item["selected"].as_bool().unwrap_or(false);
            Some(Listed { id, name, primary, selected })
        })
        .collect();
    Some(calendars)
}

fn book_url(id: &str, today: i64) -> String {
    let from = bounds(today - BACK).map_or(0, |(start, _)| start);
    let to = bounds(today + FORWARD).map_or(0, |(_, end)| end);
    format!(
        "{EVENTS}{}/events?singleEvents=true&orderBy=startTime&maxResults=2500&timeMin={}&timeMax={}&fields={}",
        secure::escape(id),
        rfc3339(from),
        rfc3339(to),
        secure::escape(EVENT_FIELDS),
    )
}

fn book_id(url: &str) -> Option<String> {
    let rest = url.strip_prefix(EVENTS)?;
    let (id, _) = rest.split_once("/events")?;
    Some(secure::unescape(id))
}

fn rfc3339(at: i64) -> String {
    let (year, month, day) = civil_from_days(at.div_euclid(DAY));
    let second = at.rem_euclid(DAY);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", second / HOUR, second % HOUR / MINUTE, second % MINUTE)
}

fn google_raws(body: &str) -> Option<Vec<Raw>> {
    let value: Value = serde_json::from_str(body).ok()?;
    let items = value.get("items")?.as_array()?;
    Some(items.iter().filter_map(google_raw).collect())
}

fn google_raw(item: &Value) -> Option<Raw> {
    let attendees = item["attendees"].as_array();
    let declined =
        attendees.is_some_and(|people| people.iter().any(|person| person["self"] == true && person["responseStatus"] == "declined"));
    if declined {
        return None;
    }
    let start = google_stamp(&item["start"])?;
    let end = google_stamp(&item["end"]);
    let place = item["location"].as_str().unwrap_or("").to_string();
    let video = item["conferenceData"]["entryPoints"]
        .as_array()
        .and_then(|points| points.iter().find(|point| point["entryPointType"] == "video"))
        .and_then(|point| point["uri"].as_str());
    let texts = [item["hangoutLink"].as_str(), video, Some(place.as_str()), item["description"].as_str()];
    let link = texts.into_iter().flatten().find_map(meeting);
    Some(Raw {
        name: item["summary"].as_str().unwrap_or("").to_string(),
        start: Some(start),
        end,
        cancelled: item["status"] == "cancelled",
        place,
        link,
        people: attendees.map_or(0, Vec::len),
        ..Raw::default()
    })
}

fn google_stamp(value: &Value) -> Option<Stamp> {
    if let Some(date) = value["date"].as_str() {
        let mut parts = date.splitn(3, '-').map(str::parse::<u32>);
        let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
        return Some(Stamp { year: year as i32, month, day, time: None, zone: Zone::Floating });
    }
    let at = zone::instant(value["dateTime"].as_str()?)?;
    let (year, month, day) = civil_from_days(at.div_euclid(DAY));
    let clock = at.rem_euclid(DAY);
    let time = Some(((clock / HOUR) as u32, (clock % HOUR / MINUTE) as u32, (clock % MINUTE) as u32));
    Some(Stamp { year, month, day, time, zone: Zone::Utc })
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

fn next_wake(near: &[Event], lead: i64, now: i64) -> Option<Duration> {
    if near.is_empty() {
        return None;
    }
    let mut next: Option<i64> = None;
    let mut consider = |at: i64| {
        if at > now && next.is_none_or(|best| at < best) {
            next = Some(at);
        }
    };
    if let Some((_, midnight)) = today(now).and_then(bounds) {
        consider(midnight);
    }
    for event in near.iter().filter(|event| !event.all_day && event.over() > now) {
        for at in
            [event.start - HOUR, event.start - SOON, event.start - HOT, event.start, event.start + LATE, event.start + HOT, event.over()]
        {
            consider(at);
        }
        if lead > 0 {
            consider(event.start - lead);
        }
        if event.start > now && event.start - now <= HOUR {
            consider(now + (MINUTE - now % MINUTE));
        }
    }
    next.map(|at| Duration::from_secs((at - now) as u64))
}

fn expand(raws: &[Raw], from: i64, to: i64) -> Vec<Event> {
    let mut zones = HashMap::new();
    let has_moved = raws.iter().any(|raw| raw.recurrence.is_some());
    let moved: HashSet<(String, i64)> = if has_moved {
        raws.iter().filter_map(|raw| Some((raw.uid.clone(), raw.recurrence.as_ref()?.utc()?))).collect()
    } else {
        HashSet::new()
    };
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
        let rule = raw.rule.as_deref().filter(|_| raw.recurrence.is_none()).and_then(|text| rule(text, &mut zones));
        if rule.is_none() && (first >= to || first + length.max(1) <= from) {
            continue;
        }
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
        let Some(rule) = rule else {
            add(first);
            continue;
        };
        let skip: HashSet<i64> = raw.exdates.iter().filter_map(Stamp::utc).collect();
        for begin in rule.instances(start, from - length, to) {
            if skip.contains(&begin) || (!moved.is_empty() && moved.contains(&(raw.uid.clone(), begin))) {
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
        format!(
            "BEGIN:VEVENT\r\nUID:{name}\r\nSUMMARY:{name}\r\nDTSTART:{}\r\nDTEND:{}\r\n{extra}END:VEVENT\r\n",
            stamp(start),
            stamp(start + 1800)
        )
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

    const LISTED: &str = r#"{"items":[{"id":"me@gmail.com","summary":"me@gmail.com","primary":true},{"id":"pt.brazilian#holiday@group.v.calendar.google.com","summary":"Holidays","selected":true},{"id":"team@group.calendar.google.com","summary":"Team","summaryOverride":"Work team"}]}"#;
    const WORK: &str = r#"{"items":[{"id":"ana@work.example","summary":"ana@work.example","primary":true},{"id":"pt.brazilian#holiday@group.v.calendar.google.com","summary":"Holidays","selected":true},{"id":"sprint@group.calendar.google.com","summary":"Sprint"}]}"#;

    fn accounts(ids: &[(&str, &str)]) -> Calendar {
        let mut calendar = Calendar::new().google(ids.iter().map(|(id, email)| (id.to_string(), email.to_string())).collect(), true);
        calendar.hour24 = true;
        calendar
    }

    fn deliver(calendar: &mut Calendar, url: &str, body: &str) {
        calendar.fetched(url, Some(body), Instant::now());
    }

    fn events(events: &str) -> String {
        format!(r#"{{"items":[{events}]}}"#)
    }

    fn google(now: i64, events: &str) -> Calendar {
        let mut calendar = accounts(&[("a", "")]);
        calendar.take_list("a", Some(LISTED), now);
        let url = book_url("me@gmail.com", today(now).unwrap());
        calendar.take_book("a", &url, Some(&format!(r#"{{"items":[{events}]}}"#)), now);
        calendar
    }

    fn shown(calendar: &Calendar) -> Vec<(String, String)> {
        calendar.google.iter().flat_map(|google| google.books.iter().map(|book| (google.id.clone(), book.id.clone()))).collect()
    }

    fn urls(calendar: &Calendar) -> Vec<String> {
        calendar.fetches().into_iter().map(|fetch| fetch.url).collect()
    }

    #[test]
    fn google_events_read_offsets_all_day_dates_and_meeting_links() {
        let body = r#"{"items":[
            {"summary":"Standup","start":{"dateTime":"2026-12-01T09:30:00-03:00"},"end":{"dateTime":"2026-12-01T10:00:00-03:00"},"hangoutLink":"https://meet.google.com/abc-defg-hij","attendees":[{"email":"a@x.example"},{"email":"b@x.example"}]},
            {"summary":"Holiday","start":{"date":"2026-12-02"},"end":{"date":"2026-12-03"}},
            {"summary":"Moved","status":"cancelled","start":{"dateTime":"2026-12-01T11:00:00Z"},"end":{"dateTime":"2026-12-01T12:00:00Z"}},
            {"summary":"Declined","start":{"dateTime":"2026-12-01T16:00:00Z"},"end":{"dateTime":"2026-12-01T17:00:00Z"},"attendees":[{"email":"me@x.example","self":true,"responseStatus":"declined"},{"email":"b@x.example","responseStatus":"accepted"}]},
            {"summary":"Maybe","start":{"dateTime":"2026-12-01T18:00:00Z"},"end":{"dateTime":"2026-12-01T19:00:00Z"},"attendees":[{"email":"me@x.example","self":true,"responseStatus":"needsAction"},{"email":"b@x.example","responseStatus":"declined"}]},
            {"summary":"Client","location":"https://evil.example/x","start":{"dateTime":"2026-12-01T14:00:00.000Z"},"end":{"dateTime":"2026-12-01T15:00:00.000Z"},"conferenceData":{"entryPoints":[{"entryPointType":"phone","uri":"tel:+1"},{"entryPointType":"video","uri":"https://us02web.zoom.us/j/123"}]}}
        ]}"#;
        let raws = google_raws(body).unwrap();
        let events = expand(&raws, at(2026, 11, 30, 0, 0), at(2026, 12, 5, 0, 0));
        let names: Vec<&str> = events.iter().map(|event| event.name.as_str()).collect();
        assert!(!names.contains(&"Moved"), "the cancelled event is dropped");
        assert!(!names.contains(&"Declined"), "a meeting you declined is dropped");
        assert!(names.contains(&"Maybe"), "someone else declining leaves it in");
        assert_eq!(events.len(), 4);
        let standup = events.iter().find(|event| event.name == "Standup").unwrap();
        assert_eq!((standup.start, standup.end), (at(2026, 12, 1, 12, 30), at(2026, 12, 1, 13, 0)));
        assert_eq!(standup.link.as_deref(), Some("https://meet.google.com/abc-defg-hij"));
        assert_eq!(standup.people, 2);
        let client = events.iter().find(|event| event.name == "Client").unwrap();
        assert_eq!(client.start, at(2026, 12, 1, 14, 0));
        assert_eq!(client.place, "Zoom");
        let holiday = events.iter().find(|event| event.name == "Holiday").unwrap();
        assert!(holiday.all_day);
        assert_eq!(holiday.end - holiday.start, DAY);
    }

    #[test]
    fn google_shows_the_primary_and_ticked_calendars_until_you_pick() {
        let now = noon();
        let mut calendar = google(now, "");
        let shown: Vec<&str> = calendar.google[0].books.iter().map(|book| book.id.as_str()).collect();
        assert_eq!(shown, ["me@gmail.com", "pt.brazilian#holiday@group.v.calendar.google.com"]);
        assert_eq!(calendar.settings()["google-a"], json!(["me@gmail.com", "pt.brazilian#holiday@group.v.calendar.google.com"]));
        let field = calendar.fields().into_iter().find(|field| field.key == "google-a").unwrap();
        assert_eq!(field.label, "Google calendars");
        calendar.set("google-a", &json!(["team@group.calendar.google.com"])).unwrap();
        let shown: Vec<&str> = calendar.google[0].books.iter().map(|book| book.id.as_str()).collect();
        assert_eq!(shown, ["team@group.calendar.google.com"]);
        let urls = urls(&calendar);
        assert_eq!(urls[0], format!("{LIST}#a"));
        assert_eq!(book_id(&urls[1]).as_deref(), Some("team@group.calendar.google.com"));
        assert!(urls[1].ends_with("#a"), "each Google call names the account it is for");
        calendar.set("google-a", &json!([])).unwrap();
        assert!(calendar.ready(), "no calendars picked is a quiet day, not a load that never ends");
        assert!(calendar.set("google", &json!([])).is_err());
    }

    #[test]
    fn two_google_accounts_list_their_own_calendars_and_a_shared_one_is_read_once() {
        let now = noon();
        let mut calendar = accounts(&[("a", "me@gmail.com"), ("b", "ana@work.example")]);
        deliver(&mut calendar, &format!("{LIST}#a"), LISTED);
        deliver(&mut calendar, &format!("{LIST}#b"), WORK);
        let holiday = "pt.brazilian#holiday@group.v.calendar.google.com";
        let pairs = [("a", "me@gmail.com"), ("a", holiday), ("b", "ana@work.example")];
        assert_eq!(shown(&calendar), pairs.map(|(account, id)| (account.to_string(), id.to_string())));
        let labels: Vec<String> = calendar.fields().into_iter().map(|field| field.label).collect();
        assert_eq!(labels[..2], ["me@gmail.com", "ana@work.example"]);
        let start = now + 30 * MINUTE;
        let meeting = |name: &str| {
            format!(
                r#"{{"summary":"{name}","start":{{"dateTime":"{}"}},"end":{{"dateTime":"{}"}}}}"#,
                rfc3339(start),
                rfc3339(start + HOUR)
            )
        };
        let today = today(now).unwrap();
        deliver(&mut calendar, &format!("{}#b", book_url("ana@work.example", today)), &events(&meeting("Sprint review")));
        deliver(&mut calendar, &format!("{}#a", book_url("me@gmail.com", today)), &events(&meeting("Dentist")));
        let names: Vec<&str> = calendar.near.iter().map(|event| event.name.as_str()).collect();
        assert_eq!(names, ["Dentist", "Sprint review"]);
        deliver(&mut calendar, &format!("{}#b", book_url("me@gmail.com", today)), &events(&meeting("Not hers")));
        assert_eq!(calendar.near.len(), 2, "a calendar answers only for the account that asked");
    }

    #[test]
    fn an_account_you_add_later_shows_its_main_calendars_after_you_picked_for_another() {
        let now = noon();
        let mut calendar = accounts(&[("a", "me@gmail.com"), ("b", "ana@work.example")]);
        calendar.set("google-a", &json!(["team@group.calendar.google.com"])).unwrap();
        calendar.take_list("a", Some(LISTED), now);
        calendar.take_list("b", Some(WORK), now);
        let books: Vec<String> = shown(&calendar).into_iter().map(|(_, id)| id).collect();
        assert_eq!(books, ["team@group.calendar.google.com", "ana@work.example", "pt.brazilian#holiday@group.v.calendar.google.com"]);
        calendar.set("google-b", &json!([])).unwrap();
        assert_eq!(shown(&calendar).len(), 1, "unticking every calendar of an account keeps it empty");
    }

    #[test]
    fn the_gear_adds_and_disconnects_google_accounts_in_plain_words() {
        let now = noon();
        let labels = |calendar: &Calendar| calendar.commands().into_iter().map(|command| command.label).collect::<Vec<_>>();
        let mut none = accounts(&[]);
        assert_eq!(labels(&none), ["Connect Google Calendar", "How to get your calendar link"]);
        assert_eq!(none.command(ADD, Instant::now()), Action::Connect);
        assert_eq!(
            labels(&Calendar::new()),
            ["How to get your calendar link"],
            "a build without the Google key offers no Google to connect"
        );
        assert_eq!(Calendar::new().command(ADD, Instant::now()), Action::None);
        let mut two = accounts(&[("a", ""), ("b", "ana@work.example")]);
        two.take_list("a", Some(LISTED), now);
        two.take_list("b", Some(WORK), now);
        let named =
            ["Add another Google account", "Disconnect me@gmail.com", "Disconnect ana@work.example", "How to get your calendar link"];
        assert_eq!(labels(&two), named, "an account saved without its address is named by its main calendar");
        let keys: Vec<String> = two.commands().into_iter().map(|command| command.key).collect();
        assert_eq!(two.command(&keys[2], Instant::now()), Action::Disconnect("b".into()));
        assert!(!urls(&two).iter().any(|url| url.ends_with("#b")));
        assert!(two.settings().get("google-b").is_none());
        assert_eq!(labels(&two).len(), 3);
        assert_eq!(two.command(&keys[2], Instant::now()), Action::None, "a second click has nothing left to disconnect");
        let only = two.commands().into_iter().map(|command| command.key).nth(1).unwrap();
        two.command(&only, Instant::now());
        assert_eq!(two.status(now).conform().summary(), "Calm [Connect calendar]");
    }

    #[test]
    fn a_google_calendar_id_survives_the_events_url() {
        let id = "pt.brazilian#holiday@group.v.calendar.google.com";
        let url = book_url(id, days_from_civil(2026, 12, 2));
        assert!(url.contains("pt.brazilian%23holiday%40group"));
        assert!(url.contains("timeMin=2026-11-02T"));
        assert_eq!(book_id(&url).as_deref(), Some(id));
        assert_eq!(rfc3339(at(2026, 12, 2, 3, 4) + 5), "2026-12-02T03:04:05Z");
    }

    #[test]
    fn a_connected_google_calendar_fills_the_card() {
        let now = noon();
        let start = now + 30 * MINUTE;
        let event = format!(
            r#"{{"summary":"Design review","start":{{"dateTime":"{}"}},"end":{{"dateTime":"{}"}}}}"#,
            rfc3339(start),
            rfc3339(start + HOUR)
        );
        let calendar = google(now, &event);
        assert!(calendar.ready());
        assert_eq!(calendar.next(now).map(|event| event.name.as_str()), Some("Design review"));
        assert_eq!(calendar.web(), Action::Open(GOOGLE_WEB.into()));
    }

    #[test]
    fn the_same_meeting_from_an_ical_link_and_google_shows_once() {
        let now = noon();
        let start = now + 30 * MINUTE;
        let event = format!(
            r#"{{"summary":"Standup","start":{{"dateTime":"{}"}},"end":{{"dateTime":"{}"}}}}"#,
            rfc3339(start),
            rfc3339(start + 1800)
        );
        let mut calendar = google(now, &event);
        calendar.connect(vec!["https://calendar.google.com/a.ics".into()], now);
        calendar.take("https://calendar.google.com/a.ics", Some(&ics(&meeting_at(start, "Standup", ""))), now);
        assert_eq!(calendar.near.iter().filter(|event| event.name == "Standup").count(), 1);
    }

    #[test]
    fn a_google_calendar_that_fails_says_so() {
        let now = noon();
        let mut calendar = accounts(&[("a", "")]);
        calendar.take_list("a", None, now);
        assert!(!calendar.ready());
        assert_eq!(calendar.problem(), Some(Problem::Offline));
    }

    #[test]
    fn with_nothing_linked_the_calendar_offers_google_or_an_ical_link() {
        let now = noon();
        let mut calendar = Calendar::new().google(Vec::new(), true);
        assert_eq!(calendar.status(now).conform().summary(), "Calm [Connect calendar]");
        let keys: Vec<String> = calendar.rows(now).into_iter().map(|row| row.key).collect();
        assert_eq!(keys, [CONNECT, "help"]);
        assert_eq!(calendar.open("help", Instant::now()), Action::Picker("links"));
        assert_eq!(calendar.command("help", Instant::now()), Action::Open(HELP.into()));
        assert_eq!(calendar.open(CONNECT, Instant::now()), Action::Connect);
        assert!(calendar.fetches().is_empty());
        let keyless = Calendar::new().google(Vec::new(), false);
        assert_eq!(keyless.status(now).conform().summary(), "Calm [Add your calendar]");
        let rows = keyless.rows(now);
        assert_eq!(rows.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(), ["help"], "no Google to offer, only the iCal link");
        assert!(rows[0].activity.as_deref().is_some_and(|how| how.contains("without Google Calendar") && how.contains("iCal")));
    }

    #[test]
    fn a_google_account_connected_while_the_dock_runs_joins_and_keeps_the_others() {
        let now = noon();
        let mut calendar = accounts(&[("a", "")]);
        calendar.take_list("a", Some(LISTED), now);
        calendar.link(vec![("a".into(), "".into()), ("b".into(), "ana@work.example".into())]);
        assert_eq!(calendar.google.iter().map(|google| google.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(calendar.google[0].listed.is_some(), "the account already there keeps its calendars");
        assert!(
            calendar.fetches().iter().any(|fetch| fetch.url == calendar.google[1].list_url()),
            "the new one is asked for its calendars"
        );
    }

    #[test]
    fn a_single_event_in_utc_with_a_folded_summary() {
        let text = ics("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Design\r\n  review\\, round 2\r\nDTSTART:20261201T150000Z\r\nDTEND:20261201T160000Z\r\nBEGIN:VALARM\r\nSUMMARY:alarm\r\nEND:VALARM\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 12, 1, 0, 0), at(2026, 12, 9, 0, 0));
        let expected =
            Event { name: "Design review, round 2".into(), start: at(2026, 12, 1, 15, 0), end: at(2026, 12, 1, 16, 0), ..Event::default() };
        assert_eq!(events, [expected]);
    }

    #[test]
    fn an_event_knows_its_meeting_link_place_and_people() {
        let meet = "LOCATION:Room 4\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc-defg-hij\r\nATTENDEE;CN=A:mailto:a@x.example\r\nATTENDEE;CN=B:mailto:b@x.example\r\n";
        let teams = "DESCRIPTION:Join here\\n<https://teams.microsoft.com/l/meetup-join/19%3a>.\\nBring notes https://evil.example/x\r\n";
        let gym = "LOCATION:Smart Fit\r\nDESCRIPTION:See https://evil.example/login\r\n";
        let start = at(2026, 12, 1, 15, 0);
        let text =
            ics(&[meeting_at(start, "Standup", meet), meeting_at(start + 3600, "Review", teams), meeting_at(start + 7200, "Gym", gym)]
                .concat());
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
    fn the_island_turns_yellow_five_minutes_before_a_meeting() {
        let now = noon();
        let calendar = calendar(now, &meeting_at(now + 12 * MINUTE, "Standup", ""));
        let far = calendar.status(now);
        assert_eq!(far.tone, Tone::Calm);
        assert_eq!(far.parts[1..], [Part::Title("Standup".into()), Part::Detail("in 12m".into())]);
        assert_eq!(calendar.status(now + 6 * MINUTE).tone, Tone::Calm);
        let close = calendar.status(now + 7 * MINUTE);
        assert_eq!(close.tone, Tone::Attention);
        assert_eq!(close.parts[1..], [Part::Title("Standup".into()), Part::Title("in 5m".into()), Part::Beacon]);
        let begun = calendar.status(now + 13 * MINUTE);
        assert_eq!((begun.tone, &begun.parts[2]), (Tone::Attention, &Part::Title("now".into())));
        let settled = calendar.status(now + 20 * MINUTE);
        assert_eq!((settled.tone, &settled.parts[2]), (Tone::Calm, &Part::Detail("now".into())), "a room meeting settles five minutes in");
        assert!(calendar.join(now + 13 * MINUTE).is_none(), "a meeting with no link has nothing to join");
    }

    #[test]
    fn an_online_meeting_asks_to_join_from_its_start_until_answered() {
        let now = noon();
        let meet = "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n";
        let events = meeting_at(now + 10 * MINUTE, "Standup", meet);
        let mut joined = calendar(now, &events);
        let start = now + 10 * MINUTE;
        assert!(joined.join(start - 1).is_none(), "it asks only once the meeting starts");
        let item = joined.join(start).unwrap();
        assert_eq!(item.status.tone, Tone::Attention);
        let ask = item.ask.clone().unwrap();
        assert_eq!(ask.text, format!("Started at {} on Google Meet", joined.time(start)));
        assert_eq!(ask.options, ["Join", "Dismiss"]);
        assert!(ask.held, "a hover brings the prompt back until it is answered");
        let late = start + 20 * MINUTE;
        assert_eq!(joined.status(late).tone, Tone::Attention, "unanswered, it stays yellow past the first five minutes");
        let (action, outcome) = joined.reply(&item.key, 0, late);
        assert_eq!(action, Action::Open("https://meet.google.com/abc".into()));
        assert_eq!(outcome, Some(Outcome::new(true, "Standup", "Opening Google Meet")));
        assert!(joined.join(late).is_none());
        assert_eq!(joined.status(late).tone, Tone::Calm, "joined, the island settles");
        let mut fresh = Calendar::new();
        fresh.restore(&joined.save(Instant::now()), Instant::now());
        fresh.connect(vec!["https://calendar.google.com/a.ics".into()], now);
        fresh.take("https://calendar.google.com/a.ics", Some(&ics(&events)), now);
        assert!(fresh.join(late).is_none(), "an answer outlives a restart");
        let mut dismissed = calendar(now, &events);
        assert_eq!(dismissed.reply(&item.key, 1, start), (Action::None, None), "dismissed, the card just closes");
        assert!(dismissed.join(start).is_none());
        assert_eq!(dismissed.status(start).tone, Tone::Calm, "dismissed, it stops asking");
    }

    #[test]
    fn a_yellow_meeting_without_a_link_offers_dismiss_on_the_card() {
        let now = noon();
        let start = now + 10 * MINUTE;
        let mut calendar = calendar(now, &meeting_at(start, "Gira", "LOCATION:Room 4\r\n"));
        assert!(calendar.prompt(start - 6 * MINUTE).is_none(), "a calm island has nothing to dismiss");
        let soon = calendar.prompt(start - 2 * MINUTE).unwrap();
        assert_eq!(soon.status.tone, Tone::Calm, "it waits on the card instead of raising it");
        let ask = soon.ask.as_ref().unwrap();
        assert_eq!(ask.text, format!("Starts at {} \u{b7} Room 4", calendar.time(start)));
        assert_eq!(ask.options, ["Dismiss"], "a meeting with no link has nothing to join");
        let begun = start + MINUTE;
        assert_eq!(calendar.prompt(begun).unwrap().ask.unwrap().text, format!("Started at {} \u{b7} Room 4", calendar.time(start)));
        assert!(calendar.slots(begun).iter().all(|slot| !slot.featured), "the prompt stands in for the spotlight");
        assert_eq!(calendar.reply(&soon.key, 0, begun), (Action::None, None));
        assert_eq!(calendar.status(begun).tone, Tone::Calm, "dismissed, the island settles");
        assert!(calendar.prompt(begun).is_none());
        assert!(calendar.slots(begun)[0].featured, "dismissed, the spotlight comes back");
    }

    #[test]
    fn an_online_meeting_can_be_joined_or_dismissed_while_it_is_yellow_before_its_start() {
        let now = noon();
        let start = now + 10 * MINUTE;
        let events = meeting_at(start, "Standup", "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n");
        let mut early = calendar(now, &events);
        let item = early.prompt(start - 2 * MINUTE).unwrap();
        assert_eq!(item.status.tone, Tone::Calm, "only the start raises the card");
        assert_eq!(item.ask.as_ref().unwrap().options, ["Join", "Dismiss"]);
        assert_eq!(early.reply(&item.key, 0, start - 2 * MINUTE).0, Action::Open("https://meet.google.com/abc".into()));
        assert!(early.prompt(start).is_none(), "joined early, it does not ask again at the start");
        let mut dismissed = calendar(now, &events);
        assert_eq!(dismissed.reply(&item.key, 1, start - 2 * MINUTE), (Action::None, None));
        assert!(dismissed.prompt(start).is_none(), "dismissed early, it does not ask again at the start");
    }

    #[test]
    fn the_online_meeting_on_now_names_a_call() {
        let now = noon();
        let start = now + 10 * MINUTE;
        let online = calendar(now, &meeting_at(start, "Standup", "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n"));
        assert_eq!(online.on_now(start - 1), None);
        assert_eq!(online.on_now(start + MINUTE), Some("Standup".into()));
        let room = calendar(now, &meeting_at(start, "Lunch", ""));
        assert_eq!(room.on_now(start + MINUTE), None, "a meeting in a room is not a call");
    }

    #[test]
    fn joining_from_the_heads_up_settles_the_island() {
        let now = noon();
        let events = meeting_at(now + 10 * MINUTE, "Standup", "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n");
        let mut joined = calendar(now, &events);
        let notice = joined.heads_up(now + 8 * MINUTE).unwrap();
        assert_eq!(joined.follow(&notice.key, now + 8 * MINUTE), Action::Open("https://meet.google.com/abc".into()));
        assert_eq!(joined.status(now + 8 * MINUTE).tone, Tone::Calm);
        assert!(joined.join(now + 10 * MINUTE).is_none());
        let mut early = calendar(now, &events);
        early.follow("ev-0", now);
        assert!(early.join(now + 10 * MINUTE).is_some(), "opening it long before does not count as joining");
    }

    #[test]
    fn a_heads_up_shows_from_the_lead_time_until_a_minute_after_the_start() {
        let now = noon();
        let extra = "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\nATTENDEE:mailto:a@x.example\r\nATTENDEE:mailto:b@x.example\r\nATTENDEE:mailto:c@x.example\r\n";
        let mut calendar = calendar(now, &meeting_at(now + 10 * MINUTE, "Standup", extra));
        assert_eq!(calendar.heads_up(now + 7 * MINUTE), None);
        let notice = calendar.heads_up(now + 8 * MINUTE).unwrap();
        assert_eq!(
            (notice.name.as_str(), notice.chip.as_str(), notice.text.as_str()),
            ("Standup", "in 2 min", "Google Meet \u{b7} 3 people")
        );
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
    fn only_an_online_meeting_s_heads_up_says_join() {
        let now = noon();
        let events = [
            meeting_at(now + 2 * MINUTE, "Standup", "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n"),
            meeting_at(now + 3 * HOUR, "Lunch", "LOCATION:Room 4\r\n"),
        ]
        .concat();
        let calendar = calendar(now, &events);
        assert!(calendar.heads_up(now).unwrap().join);
        assert!(!calendar.heads_up(now + 3 * HOUR - MINUTE).unwrap().join, "a meeting in a room has nothing to join");
    }

    #[test]
    fn the_card_lists_one_day_and_steps_through_the_days() {
        let now = noon();
        let events = [
            meeting_at(now - 2 * HOUR, "Done already", ""),
            meeting_at(now + 30 * MINUTE, "Standup", "LOCATION:Room 4\r\n"),
            meeting_at(now + 3 * HOUR, "Review", "LOCATION:https://zoom.us/j/123\r\n"),
            meeting_at(now + DAY, "Tomorrow call", ""),
            meeting_at(now - DAY, "Yesterday call", "LOCATION:https://zoom.us/j/9955\r\n"),
        ]
        .concat();
        let mut calendar = calendar(now, &events);
        let names = |calendar: &Calendar| calendar.slots(now).into_iter().map(|slot| (slot.name, slot.note, slot.hot)).collect::<Vec<_>>();
        assert_eq!(
            names(&calendar),
            [("Standup".to_string(), "in 30m".to_string(), false), ("Review".to_string(), "Zoom".to_string(), false)]
        );
        assert_eq!(calendar.pages(now).unwrap().title, "Today");
        assert_eq!(calendar.tail(now), [Part::Detail("2 events".into())]);
        calendar.flip(1, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Tomorrow");
        assert_eq!(names(&calendar), [("Tomorrow call".to_string(), String::new(), false)]);
        calendar.flip(-2, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Yesterday");
        assert_eq!(names(&calendar)[0].0, "Yesterday call");
        let key = calendar.slots(now)[0].key.clone();
        let target = calendar.follow(&key, now);
        assert_eq!(target, Action::Open("https://zoom.us/j/9955".into()));
        calendar.flip(-60, now);
        let far = calendar.pages(now).unwrap();
        assert!(!far.back, "the pager stops 30 days back");
        assert!(far.detail.is_empty());
        calendar.flip(0, now);
        assert_eq!(calendar.pages(now).unwrap().title, "Today");
        assert_eq!(names(&calendar).len(), 2);
        assert!(calendar.target(&key, now).is_none());
        assert_eq!(calendar.target("ev-0", now).unwrap().name, "Standup");
    }

    #[test]
    fn a_reminder_can_cross_midnight_but_only_overlapping_meetings_appear_on_both_days() {
        let midnight = bounds(today(noon()).unwrap()).unwrap().1;
        let now = midnight - 2 * MINUTE;
        let meet = "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n";
        let events = [
            meeting_at(midnight - 30 * MINUTE, "Finishes", ""),
            meeting_at(midnight - MINUTE, "Overnight", meet),
            meeting_at(midnight, "Tomorrow", meet),
        ]
        .concat();
        let mut calendar = calendar(now, &events);
        let today = calendar.slots(now);
        assert_eq!(today.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Finishes", "Overnight"]);
        assert!(today[1].hot && today[1].clickable);
        calendar.flip(1, now);
        let next = calendar.slots(now);
        assert_eq!(next.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Overnight", "Tomorrow"]);
        assert!(next.iter().all(|s| s.clickable && !s.hot));
        calendar.flip(0, midnight);
        let current = calendar.slots(midnight);
        assert_eq!(current.len(), 2);
        assert!(current.iter().all(|s| s.hot && s.live));
    }

    #[test]
    fn the_next_three_hours_come_before_all_day_events_and_later_ones_after() {
        let now = noon();
        let day = today(now).unwrap();
        let whole = |day: i64, name: &str| {
            let (year, month, date) = civil_from_days(day);
            format!("BEGIN:VEVENT\r\nUID:{name}\r\nSUMMARY:{name}\r\nDTSTART;VALUE=DATE:{year:04}{month:02}{date:02}\r\nEND:VEVENT\r\n")
        };
        let events = [
            whole(day, "Holiday"),
            whole(day, "Home"),
            meeting_at(now - 10 * MINUTE, "Running", ""),
            meeting_at(now + 4 * HOUR, "Dinner", ""),
            meeting_at(now + 2 * HOUR, "Photos", ""),
            whole(day, "Feast"),
            whole(day + 1, "Trip"),
            meeting_at(now + DAY + 6 * HOUR, "Flight", ""),
        ]
        .concat();
        let mut calendar = calendar(now, &events);
        let names = |calendar: &Calendar| calendar.slots(now).into_iter().map(|slot| slot.name).collect::<Vec<_>>();
        assert_eq!(names(&calendar), ["Running", "Photos", "Feast", "Holiday", "Home", "Dinner"]);
        assert_eq!(calendar.target("ev-1", now).unwrap().name, "Photos", "a row's key opens the event it shows");
        calendar.flip(1, now);
        assert_eq!(names(&calendar), ["Flight", "Trip"], "another day puts every timed event first");
    }

    #[test]
    fn today_s_first_timed_event_is_featured_with_range_and_place() {
        let now = noon();
        let events = [
            meeting_at(now + 30 * MINUTE, "Standup", "LOCATION:Room 4\r\nX-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n"),
            meeting_at(now + 3 * HOUR, "Design Review", "LOCATION:Figma\r\n"),
        ]
        .concat();
        let mut cal = calendar(now, &events);
        let slots = cal.slots(now);
        assert_eq!(slots.len(), 2);
        assert!(slots[0].featured);
        assert!(slots[0].joinable);
        assert!(!slots[0].live);
        assert_eq!(slots[0].note, "in 30m");
        assert_eq!(slots[0].place, "Google Meet");
        assert!(!slots[0].range.is_empty());
        assert!(!slots[1].featured);

        cal.flip(1, now);
        assert!(cal.slots(now).iter().all(|s| !s.featured), "future pages do not spotlight an event");
    }

    #[test]
    fn active_join_prompt_suppresses_spotlight_to_avoid_duplication() {
        let now = noon();
        let events = meeting_at(now - 5 * MINUTE, "Standup", "X-GOOGLE-CONFERENCE:https://meet.google.com/abc\r\n");
        let cal = calendar(now, &events);
        assert!(cal.join(now).is_some());
        let slots = cal.slots(now);
        assert!(slots[0].live);
        assert!(!slots[0].featured);
    }

    #[test]
    fn format_range_collapses_shared_meridiem_in_12h_and_keeps_both_across_noon() {
        let now = noon();
        let mut cal = calendar(now, "");
        assert_eq!(cal.format_range(now, now + 30 * MINUTE), format!("{} \u{2013} {}", cal.time(now), cal.time(now + 30 * MINUTE)));
        cal.hour24 = false;
        let same = cal.format_range(now + 2 * HOUR, now + 2 * HOUR + 30 * MINUTE);
        let across = cal.format_range(now - HOUR, now + HOUR);
        assert_eq!(same.matches("PM").count(), 1, "{same}");
        assert_eq!(same.matches("AM").count(), 0, "{same}");
        assert!(across.contains("AM") && across.contains("PM"), "{across}");
        assert!(cal.format_range(now, now).is_empty());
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
        calendar.take("https://outlook.example/b.ics", None, now);
        assert!(calendar.idle(Instant::now()).is_old(0));
        assert_eq!(calendar.slots(now).len(), 2);
        assert_ne!(calendar.tail(now), [Part::Detail("2 events".into())]);
        calendar.take("https://outlook.example/b.ics", Some(&personal), now);
        assert!(!calendar.idle(Instant::now()).is_old(0));
        let links_field = calendar.fields().into_iter().find(|field| field.key == "links").unwrap();
        let Kind::Links { names, .. } = &links_field.kind else {
            panic!("the links field lists the calendars");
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
        let text = ics(
            "BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Call\r\nDTSTART;TZID=America/Sao_Paulo:20261202T090000\r\nDURATION:PT30M\r\nEND:VEVENT\r\n",
        );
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
            [(at(2026, 11, 30, 10, 0), "Standup"), (at(2026, 12, 4, 14, 0), "Standup (moved)"), (at(2026, 12, 7, 10, 0), "Standup"),]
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

    #[test]
    fn wake_sleeps_until_the_next_transition_instead_of_every_minute_all_day() {
        let now = at(2026, 12, 1, 9, 0) + 17;
        let far = Event { name: "Afternoon".into(), start: at(2026, 12, 1, 15, 0), end: at(2026, 12, 1, 16, 0), ..Event::default() };
        assert_eq!(next_wake(&[far], LEAD, now), Some(Duration::from_secs(5 * HOUR as u64 - 17)));
        let soon = Event { name: "Standup".into(), start: at(2026, 12, 1, 9, 30), end: at(2026, 12, 1, 10, 0), ..Event::default() };
        assert_eq!(next_wake(&[soon], LEAD, now), Some(Duration::from_secs(43)));
        assert_eq!(next_wake(&[], LEAD, now), None);
    }

    #[test]
    fn the_heads_up_is_a_toggle_and_migrates_legacy_strings() {
        let mut cal = Calendar::new();
        let lead_field = cal.fields().into_iter().find(|f| f.key == "lead").unwrap();
        assert_eq!(lead_field.kind, Kind::Toggle);
        assert_eq!(cal.settings()["lead"], json!(true));
        cal.set("lead", &json!(false)).unwrap();
        assert_eq!(cal.settings()["lead"], json!(false));
        cal.set("lead", &json!("5")).unwrap();
        assert_eq!(cal.settings()["lead"], json!(true));
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn arbitrary_ical_never_panics(
                summary in "\\PC{0,60}",
                dtstart in "[0-9TZ:;=-]{0,30}",
                rrule in "[A-Z0-9;=,-]{0,60}",
                dur in "[-PT0-9DHMS]{0,20}",
                raw in "\\PC{0,250}",
            ) {
                let feed = ics(&format!("BEGIN:VEVENT\r\nSUMMARY:{summary}\r\nDTSTART:{dtstart}\r\nRRULE:{rrule}\r\nDURATION:{dur}\r\nEND:VEVENT\r\n"));
                let from = at(2026, 12, 1, 0, 0);
                let to = at(2026, 12, 8, 0, 0);
                let _ = parse(&feed, from, to);
                let _ = parse(&raw, from, to);
                let _ = duration(&dur);
                let _ = weekday_code(&rrule);
            }
        }
    }
}
