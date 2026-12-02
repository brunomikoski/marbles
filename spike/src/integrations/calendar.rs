use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::fetch::{self, Fetch};
use crate::inbox::Reply;
use crate::settings::{self, Field, Kind};
use crate::status::{Action, Command, Glyph, Integration, Item, Part, Status, Tone};
use crate::zone::{self, civil_from_days, days_from_civil, weekday};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const EVERY: Duration = Duration::from_secs(10 * 60);
const DAY: i64 = 86_400;
const BEHIND: i64 = DAY;
const AHEAD: i64 = 8 * DAY;
const SOON: i64 = 15 * 60;
const HOUR: i64 = 3600;
const MINUTE: i64 = 60;
const ROWS: usize = 6;
const STEPS: usize = 20_000;
const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const HELP: &str = "https://support.google.com/calendar/answer/37648";

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub name: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Problem {
    Offline,
    NotCalendar,
}

pub struct Calendar {
    link: Option<String>,
    events: Vec<Event>,
    loaded: bool,
    problem: Option<Problem>,
    hour24: bool,
}

impl Calendar {
    pub fn new() -> Self {
        Self { link: None, events: Vec::new(), loaded: false, problem: None, hour24: zone::hour24() }
    }

    fn next(&self, now: i64) -> Option<&Event> {
        let timed = || self.events.iter().filter(|event| !event.all_day);
        let soon = timed().find(|event| event.start > now && event.start - now <= SOON);
        let current = timed().find(|event| event.start <= now && event.end > now);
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
        if event.start <= now && event.end > now {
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
}

impl Integration for Calendar {
    fn id(&self) -> &str {
        "calendar"
    }

    fn title(&self) -> &str {
        "Calendar"
    }

    fn summary(&self) -> &str {
        "Next meetings from any iCal link"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send(json!({ "error": "set the calendar link with settings/calendar" }).to_string());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let now = epoch() as i64;
        let row = |key: String, name: String, detail: String| {
            let mut parts = vec![Part::Title(name.clone())];
            if !detail.is_empty() {
                parts.push(Part::Detail(detail));
            }
            Item { key, status: Status::new(Tone::Calm, parts), busy: false, source: "", name, activity: None, ask: None }
        };
        if self.link.is_none() {
            let mut help = row("help".into(), "Add your calendar".into(), "click for help".into());
            help.activity = Some("Copy its iCal link, then pick Paste under the gear".into());
            return vec![help];
        }
        let rows: Vec<Item> = self
            .events
            .iter()
            .filter(|event| event.end > now)
            .take(ROWS)
            .map(|event| row(format!("at-{}", event.start), event.name.clone(), self.when(event, now)))
            .collect();
        if !rows.is_empty() {
            return rows;
        }
        let (name, detail, how) = match (self.loaded, self.problem) {
            (true, _) => ("Nothing in the next 8 days", "", None),
            (false, Some(Problem::Offline)) => ("Calendar offline", "trying again", None),
            (false, Some(Problem::NotCalendar)) => {
                ("Not an iCal link", "click for help", Some("Copy the secret address in iCal format, then paste again"))
            }
            (false, None) => ("Loading your calendar", "", None),
        };
        let key = if how.is_some() { "help" } else { "web" };
        let mut only = row(key.into(), name.into(), detail.into());
        only.activity = how.map(str::to_string);
        vec![only]
    }

    fn idle(&self, _: Instant) -> Status {
        let now = epoch() as i64;
        let glyph = Part::Glyph(Glyph::Calendar, INK);
        if self.link.is_none() {
            return Status::new(Tone::Calm, vec![glyph, Part::Title("Add your calendar".into())]);
        }
        if !self.loaded {
            let text = match self.problem {
                Some(Problem::Offline) => "calendar offline",
                Some(Problem::NotCalendar) => "not an iCal link",
                None => "loading",
            };
            return Status::new(Tone::Calm, vec![glyph, Part::Detail(text.into())]);
        }
        let Some(event) = self.next(now) else {
            return Status::new(Tone::Calm, vec![glyph, Part::Detail("nothing coming up".into())]);
        };
        Status::new(Tone::Calm, vec![glyph, Part::Title(event.name.clone()), Part::Detail(self.when(event, now))])
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if key == "help" {
            return Action::Open(HELP.into());
        }
        let Some(link) = &self.link else {
            return Action::None;
        };
        if fetch::host(link) == "calendar.google.com" {
            return Action::Open("https://calendar.google.com/calendar/r".into());
        }
        if fetch::host(link).starts_with("outlook.") {
            return Action::Open("https://outlook.live.com/calendar/".into());
        }
        Action::None
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        let now = epoch() as i64;
        let near = self.events.iter().any(|event| !event.all_day && event.end > now && event.start - now < DAY);
        if !near {
            return None;
        }
        Some(Duration::from_secs((MINUTE - now % MINUTE) as u64))
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field::new("link", "Calendar link", Kind::Link { help: HELP.into() })
            .with_description("Secret iCal address from Google Calendar, Outlook or iCloud")]
    }

    fn settings(&self) -> Value {
        json!({ "link": self.link })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        if key != "link" {
            return Err(format!("Calendar has no setting \"{key}\""));
        }
        let link = settings::link(value)?;
        if link != self.link {
            self.events.clear();
            self.loaded = false;
            self.problem = None;
        }
        self.link = link;
        Ok(())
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
        self.link.iter().map(|url| Fetch { url: url.clone(), every: EVERY }).collect()
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        if self.link.as_deref() != Some(url) {
            return;
        }
        let Some(body) = body else {
            self.problem = Some(Problem::Offline);
            return;
        };
        if !body.contains("BEGIN:VCALENDAR") {
            note!("calendar: the link answered with something that is not a calendar");
            self.problem = Some(Problem::NotCalendar);
            return;
        }
        let now = epoch() as i64;
        let started = Instant::now();
        self.events = parse(body, now - BEHIND, now + AHEAD);
        self.loaded = true;
        self.problem = None;
        note!("calendar: {} events in the next 8 days, parsed in {} ms", self.events.len(), started.elapsed().as_millis());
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
}

impl Raw {
    fn read(&mut self, name: &str, params: &str, value: &str, zones: &mut HashMap<String, Zone>) {
        match name {
            "UID" => self.uid = value.to_string(),
            "SUMMARY" => self.name = unescape(value),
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

pub fn parse(text: &str, from: i64, to: i64) -> Vec<Event> {
    let mut zones = HashMap::new();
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
    expand(&raws, from, to)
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
        let mut add = |begin: i64| {
            if begin < to && begin + length.max(1) > from {
                events.push(Event { name: name.clone(), start: begin, end: begin + length, all_day });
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
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:Europe/Lisbon\r\nBEGIN:STANDARD\r\nTZNAME:WET\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n{events}END:VCALENDAR\r\n")
    }

    #[test]
    fn a_single_event_in_utc_with_a_folded_summary() {
        let text = ics("BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Design\r\n  review\\, round 2\r\nDTSTART:20261201T150000Z\r\nDTEND:20261201T160000Z\r\nBEGIN:VALARM\r\nSUMMARY:alarm\r\nEND:VALARM\r\nEND:VEVENT\r\n");
        let events = parse(&text, at(2026, 12, 1, 0, 0), at(2026, 12, 9, 0, 0));
        assert_eq!(events, [Event { name: "Design review, round 2".into(), start: at(2026, 12, 1, 15, 0), end: at(2026, 12, 1, 16, 0), all_day: false }]);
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
