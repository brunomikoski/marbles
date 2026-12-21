use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::draw::{Rgba, Symbol};
use crate::fetch::Fetch;
use crate::icon::Icon;
use crate::inbox::Reply;
use crate::process;
use crate::settings::Field;

pub const TEXT_LIMIT: usize = 18;
pub const AGENDA_WINDOW: i64 = 3 * 3600;
pub const ROOMY_LIMIT: usize = 22;
const MAX_PARTS: usize = 4;
const MAX_TEXTS: usize = 2;
pub const MAX_SEGMENTS: usize = 6;
pub const LINGER: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Calm,
    Attention,
    Success,
    Alert,
}

impl Tone {
    pub fn rank(self, busy: bool) -> u8 {
        match self {
            Tone::Attention => 0,
            Tone::Alert => 1,
            Tone::Success => 2,
            Tone::Calm if busy => 3,
            Tone::Calm => 4,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sky {
    ClearDay,
    ClearNight,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Storm,
    Snow,
    Wind,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Glyph {
    Icon(Arc<Icon>),
    Spark,
    Star,
    Check,
    Clock,
    Calendar,
    Chart,
    Music,
    Mic,
    Cpu,
    Weather(Sky, bool),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Button {
    pub key: String,
    pub symbol: Symbol,
    pub live: bool,
}

impl Button {
    pub fn new(key: &str, symbol: Symbol, live: bool) -> Self {
        Self { key: key.to_string(), symbol, live }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    Glyph(Glyph, Rgba),
    Usage(f32),
    Progress(f32),
    Title(String),
    Detail(String),
    Beacon,
    Count(usize),
    Buttons(Vec<Button>),
    Divider,
}

pub fn progress_label(parts: &[Part], name: &str) -> Option<String> {
    let value = parts.iter().find_map(|part| match part {
        Part::Progress(n) | Part::Usage(n) => Some(format!("{:.0}%", n * 100.0)),
        _ => None,
    })?;
    let stated = parts.iter().any(|part| {
        let text = match part {
            Part::Title(_) if !name.is_empty() => name,
            Part::Title(text) | Part::Detail(text) => text,
            _ => return false,
        };
        text.split(|ch: char| !ch.is_ascii_digit() && ch != '%').any(|word| word == value)
    });
    (!stated).then_some(value)
}

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    None,
    Open(String),
    Focus(u32),
    Select(u32, String),
    Copy(String, Box<Action>),
    Picker(&'static str),
    Connect,
    Disconnect(String),
}

pub struct Command {
    pub key: String,
    pub label: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Ask {
    pub text: String,
    pub open_label: Option<&'static str>,
    pub code: Option<String>,
    pub options: Vec<String>,
    pub held: bool,
    pub hint: Option<String>,
    pub step: Option<(usize, usize)>,
    pub confirm: Option<String>,
    pub picked: Vec<usize>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Outcome {
    pub good: bool,
    pub title: String,
    pub note: String,
}

impl Outcome {
    pub fn new(good: bool, title: &str, note: &str) -> Self {
        Self { good, title: title.to_string(), note: note.to_string() }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Tile {
    pub key: String,
    pub label: String,
    pub value: String,
    pub note: String,
    pub tone: Tone,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Meter {
    pub key: String,
    pub label: String,
    pub used: f32,
    pub pending: Option<f32>,
    pub value: String,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct PhaseBadge {
    pub label: String,
    pub color: Option<Rgba>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Phases {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub eta: String,
    pub steps: u8,
    pub current: u8,
    pub progress: f32,
    pub badges: Vec<PhaseBadge>,
    pub action: String,
    pub accent: Option<Rgba>,
    pub clickable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CheckState {
    #[default]
    Pending,
    Active,
    Done,
    Failed,
}

#[derive(Clone, PartialEq, Debug)]
pub struct CheckItem {
    pub key: String,
    pub label: String,
    pub state: CheckState,
    pub tag: String,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Checklist {
    pub heading: String,
    pub detail: String,
    pub items: Vec<CheckItem>,
    pub accent: Option<Rgba>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CalloutState {
    #[default]
    Calm,
    Working,
    Done,
    Alert,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Callout {
    pub key: String,
    pub eyebrow: String,
    pub title: String,
    pub text: String,
    pub badge: String,
    pub state: CalloutState,
    pub accent: Option<Rgba>,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Slot {
    pub key: String,
    pub when: String,
    pub name: String,
    pub note: String,
    pub hot: bool,
    pub all_day: bool,
    pub span: Option<(i64, i64)>,
    pub range: String,
    pub place: String,
    pub live: bool,
    pub featured: bool,
    pub joinable: bool,
    pub clickable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SeriesStyle {
    #[default]
    Bars,
    Line,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Hero {
    pub key: String,
    pub value: String,
    pub note: String,
    pub badge: String,
    pub series: Vec<f32>,
    pub style: SeriesStyle,
    pub accent: Option<Rgba>,
    pub clickable: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cell {
    Empty,
    Level(f32),
    Tone(Tone),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Strip {
    pub key: String,
    pub label: String,
    pub value: String,
    pub cells: Vec<Cell>,
    pub start: String,
    pub end: String,
    pub accent: Option<Rgba>,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BarRow {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub value: String,
    pub fill: Option<f32>,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BarList {
    pub heading: String,
    pub rows: Vec<BarRow>,
    pub accent: Option<Rgba>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Note {
    pub key: String,
    pub text: String,
    pub heading: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Pager {
    pub title: String,
    pub detail: String,
    pub back: bool,
    pub forward: bool,
    pub away: bool,
    pub tabs: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Notice {
    pub key: String,
    pub name: String,
    pub chip: String,
    pub text: String,
    pub join: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Timeline {
    pub position: Duration,
    pub length: Duration,
    pub since: Instant,
}

impl Timeline {
    pub fn at(&self, now: Instant, playing: bool) -> Duration {
        let mut at = self.position;
        if playing {
            at += now.saturating_duration_since(self.since);
        }
        at.min(self.length)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Player {
    pub owner: String,
    pub title: String,
    pub artist: String,
    pub art: Option<Arc<[u8]>>,
    pub playing: bool,
    pub back: bool,
    pub toggle: bool,
    pub forward: bool,
    pub seek: bool,
    pub timeline: Option<Timeline>,
    pub volume: Option<f32>,
    pub muted: bool,
    pub call: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Check {
    pub key: String,
    pub label: String,
    pub on: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct WeatherMetric {
    pub label: String,
    pub value: String,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct HourPoint {
    pub label: String,
    pub sky: Sky,
    pub temp: String,
    pub temp_c: f32,
    pub rain_pct: Option<u8>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct DayForecast {
    pub label: String,
    pub sky: Sky,
    pub low: String,
    pub high: String,
    pub low_c: f32,
    pub high_c: f32,
    pub rain_pct: Option<u8>,
    pub today: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct WeatherCard {
    pub key: String,
    pub sky: Sky,
    pub animate: bool,
    pub location: String,
    pub condition: String,
    pub temp: String,
    pub unit: char,
    pub feels_like: String,
    pub range: String,
    pub current_c: f32,
    pub week_min_c: f32,
    pub week_max_c: f32,
    pub metrics: Vec<WeatherMetric>,
    pub hourly: Vec<HourPoint>,
    pub daily: Vec<DayForecast>,
    pub clickable: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Sample {
    pub heading: String,
    pub badge: String,
    pub title: String,
    pub detail: String,
    pub caption: String,
    pub sections: Vec<Section>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Section {
    Hero(Box<Hero>),
    Weather(Box<WeatherCard>),
    Rows(Vec<Item>),
    Agenda(Vec<Slot>),
    Phases(Box<Phases>),
    Checklist(Box<Checklist>),
    Callout(Box<Callout>),
    Bars(BarList),
    Strip(Box<Strip>),
    Tiles(Vec<Tile>),
    Notes(Vec<Note>),
    Meters(Vec<Meter>),
    Switches(Vec<Check>),
    Player(Box<Player>),
    Sample(Box<Sample>),
}

impl Section {
    pub fn is_empty(&self) -> bool {
        match self {
            Section::Hero(hero) => hero.value.is_empty(),
            Section::Weather(_) => false,
            Section::Rows(items) => items.is_empty(),
            Section::Agenda(slots) => slots.is_empty(),
            Section::Phases(phases) => phases.label.is_empty() && phases.steps == 0,
            Section::Checklist(list) => list.items.is_empty(),
            Section::Callout(callout) => callout.title.is_empty() && callout.text.is_empty(),
            Section::Bars(bars) => bars.rows.is_empty(),
            Section::Strip(strip) => strip.cells.is_empty(),
            Section::Tiles(tiles) => tiles.is_empty(),
            Section::Notes(notes) => notes.is_empty(),
            Section::Meters(meters) => meters.is_empty(),
            Section::Switches(switches) => switches.is_empty(),
            Section::Player(_) => false,
            Section::Sample(sample) => sample.sections.iter().all(Section::is_empty),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RowKind {
    #[default]
    Status,
    Action,
    ReadOnly,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Row {
    pub kind: RowKind,
    pub owner: Option<String>,
    pub detail: Option<String>,
    pub next_change: Option<Instant>,
    pub dismissible: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub key: String,
    pub row: Row,
    pub status: Status,
    pub busy: bool,
    pub source: &'static str,
    pub name: String,
    pub activity: Option<String>,
    pub ask: Option<Ask>,
}

impl Item {
    pub fn row(key: &str, name: &str, detail: &str, how: Option<String>) -> Self {
        let mut parts = vec![Part::Title(name.to_string())];
        if !detail.is_empty() {
            parts.push(Part::Detail(detail.to_string()));
        }
        Item {
            key: key.into(),
            status: Status::new(Tone::Calm, parts),
            busy: false,
            source: "",
            name: name.into(),
            activity: how,
            row: Row { kind: RowKind::Action, ..Row::default() },
            ask: None,
        }
    }

    pub fn rank(&self) -> u8 {
        self.status.tone.rank(self.busy)
    }

    pub fn priority(&self) -> (u8, bool) {
        (self.rank(), self.row.dismissible && self.status.tone == Tone::Attention)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub tone: Tone,
    pub parts: Vec<Part>,
    pub old: Vec<bool>,
    pub busy: bool,
    pub steady: bool,
    pub owners: Vec<usize>,
}

impl Status {
    pub fn new(tone: Tone, parts: Vec<Part>) -> Self {
        Self { tone, parts, old: Vec::new(), busy: false, steady: false, owners: Vec::new() }
    }

    pub fn steady(mut self) -> Self {
        self.steady = true;
        self
    }

    pub fn rank(&self) -> u8 {
        self.tone.rank(self.busy)
    }

    pub fn aged(mut self) -> Self {
        let segments = self.parts.split(|part| *part == Part::Divider).count();
        self.old = vec![true; segments];
        self
    }

    pub fn is_old(&self, segment: usize) -> bool {
        self.old.get(segment).copied().unwrap_or(false)
    }

    pub fn owner(&self, segment: usize) -> usize {
        self.owners.get(segment).copied().unwrap_or(0)
    }

    pub fn alerts(&self) -> bool {
        self.tone != Tone::Calm
    }

    pub fn conform(self) -> Self {
        self.within(TEXT_LIMIT)
    }

    pub fn roomy(self) -> Self {
        self.within(ROOMY_LIMIT)
    }

    pub fn clipped(&self, limit: usize) -> Self {
        let mut status = self.clone();
        for part in &mut status.parts {
            if let Part::Title(text) | Part::Detail(text) = part {
                *text = clip(text, limit);
            }
        }
        status
    }

    fn within(mut self, limit: usize) -> Self {
        let mut parts = Vec::new();
        let mut old = Vec::new();
        let mut owners = Vec::new();
        for (index, segment) in self.parts.split(|part| *part == Part::Divider).take(MAX_SEGMENTS).enumerate() {
            let kept = fit(segment, self.tone, limit);
            if kept.is_empty() {
                continue;
            }
            if !parts.is_empty() {
                parts.push(Part::Divider);
            }
            parts.extend(kept);
            old.push(self.is_old(index));
            owners.push(self.owner(index));
        }
        self.parts = parts;
        self.old = trimmed(old);
        self.owners = shared(owners);
        self
    }

    pub fn join(statuses: impl IntoIterator<Item = Status>) -> Self {
        let mut parts = Vec::new();
        let mut old = Vec::new();
        let mut tone = Tone::Calm;
        let mut busy = false;
        let mut steady = false;
        let mut owners = Vec::new();
        for (owner, status) in statuses.into_iter().enumerate() {
            if status.tone.rank(false) < tone.rank(false) {
                tone = status.tone;
            }
            busy |= status.busy;
            steady |= status.steady;
            for (index, segment) in status.parts.split(|part| *part == Part::Divider).enumerate() {
                if segment.is_empty() {
                    continue;
                }
                if !parts.is_empty() {
                    parts.push(Part::Divider);
                }
                parts.extend_from_slice(segment);
                old.push(status.is_old(index));
                owners.push(owner);
            }
        }
        Self { tone, parts, old, busy, steady, owners }.conform()
    }

    pub fn summary(&self) -> String {
        let texts: Vec<&str> = self
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Title(text) | Part::Detail(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        let old = match self.old.contains(&true) {
            true => " old",
            false => "",
        };
        format!("{:?}{old} [{}]", self.tone, texts.join(" · "))
    }
}

fn shared(owners: Vec<usize>) -> Vec<usize> {
    if owners.iter().all(|&owner| owner == 0) {
        return Vec::new();
    }
    owners
}

fn trimmed(mut old: Vec<bool>) -> Vec<bool> {
    while old.last() == Some(&false) {
        old.pop();
    }
    old
}

pub trait Integration {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn summary(&self) -> &str {
        ""
    }
    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant);
    fn items(&self, now: Instant) -> Vec<Item>;
    fn sections(&self, now: Instant) -> Vec<Section> {
        vec![Section::Rows(self.items(now))]
    }
    fn idle(&self, now: Instant) -> Status;
    fn pages(&self, now: Instant) -> Vec<Status> {
        vec![self.idle(now)]
    }
    fn header(&self, _: Instant) -> Vec<Part> {
        Vec::new()
    }
    fn list_header(&self, now: Instant, _: &[Section]) -> Vec<Part> {
        self.header(now)
    }
    fn pager(&self, _: Instant) -> Option<Pager> {
        None
    }
    fn turn(&mut self, _: i32, _: Instant) {}
    fn notice(&self, _: Instant) -> Option<Notice> {
        None
    }
    fn open(&mut self, key: &str, now: Instant) -> Action;
    fn copy_result(&mut self, _: bool) {}
    fn seen(&mut self, _: &str, _: Instant) {}
    fn dismiss(&mut self, _: &str, _: Instant) -> bool {
        false
    }
    fn answer(&mut self, _: &str, _: usize, _: Instant) -> (Action, Option<Outcome>) {
        (Action::None, None)
    }
    fn press(&mut self, _: &str, _: Option<f32>, _: Instant) {}
    fn apps(&self) -> Vec<&str> {
        Vec::new()
    }
    fn front(&self) -> Option<u32> {
        self.apps().into_iter().find_map(process::app_window)
    }
    fn pids(&self) -> Vec<u32> {
        Vec::new()
    }
    fn wake(&self, now: Instant) -> Option<Duration>;
    fn backdate(&mut self, _: Duration, _: Instant) {}
    fn hint(&mut self, _: Option<String>) {}
    fn rests(&self) -> bool {
        false
    }
    fn away(&self, _: Instant) -> bool {
        false
    }
    fn meeting(&self, _: Instant) -> Option<String> {
        None
    }
    fn hear_meeting(&mut self, _: Option<&str>) {}
    fn gone(&self, _: Instant) -> bool {
        false
    }
    fn save(&self, _: Instant) -> Value {
        Value::Null
    }
    fn restore(&mut self, _: &Value, _: Instant) {}
    fn removed(&mut self) {}
    fn widget(&self) -> bool {
        false
    }
    fn steady(&self) -> bool {
        false
    }
    fn through_games(&self) -> bool {
        false
    }
    fn fields(&self) -> Vec<Field> {
        Vec::new()
    }
    fn settings(&self) -> Value {
        Value::Null
    }
    fn set(&mut self, key: &str, _: &Value) -> Result<(), String> {
        Err(format!("this island has no setting \"{key}\""))
    }
    fn commands(&self) -> Vec<Command> {
        Vec::new()
    }
    fn command(&mut self, _: &str, _: Instant) -> Action {
        Action::None
    }
    fn fetches(&self) -> Vec<Fetch> {
        Vec::new()
    }
    fn fetched(&mut self, _: &str, _: Option<&str>, _: Instant) {}
}

fn fit(segment: &[Part], tone: Tone, limit: usize) -> Vec<Part> {
    let mut texts = 0;
    let mut kept: Vec<Part> = segment
        .iter()
        .enumerate()
        .filter(|(index, part)| match part {
            Part::Glyph(..) => *index == 0,
            Part::Beacon => tone == Tone::Attention,
            Part::Title(_) | Part::Detail(_) => {
                texts += 1;
                texts <= MAX_TEXTS
            }
            Part::Usage(_) | Part::Progress(_) | Part::Count(_) | Part::Buttons(_) => true,
            Part::Divider => false,
        })
        .map(|(_, part)| part.clone())
        .collect();
    kept.truncate(MAX_PARTS);
    for part in &mut kept {
        if let Part::Title(text) | Part::Detail(text) = part {
            *text = clip(text, limit);
        }
    }
    kept
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(limit - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conform_clips_texts() {
        let status = Status::new(Tone::Calm, vec![Part::Title("Magic Taskbar widget system".into())]).conform();
        assert_eq!(status.parts, [Part::Title("Magic Taskbar wid\u{2026}".into())]);
    }

    #[test]
    fn a_roomy_status_keeps_more_text_and_clips_back_to_the_usual_size() {
        let text = || vec![Part::Title("Magic Taskbar widget system".into())];
        let roomy = Status::new(Tone::Calm, text()).roomy();
        assert_eq!(roomy.parts, [Part::Title("Magic Taskbar widget \u{2026}".into())]);
        assert_eq!(roomy.clipped(TEXT_LIMIT), Status::new(Tone::Calm, text()).conform());
    }

    #[test]
    fn conform_keeps_the_beacon_for_attention_only() {
        let calm = Status::new(Tone::Calm, vec![Part::Title("a".into()), Part::Beacon]).conform();
        assert_eq!(calm.parts, [Part::Title("a".into())]);
        let attention = Status::new(Tone::Attention, vec![Part::Title("a".into()), Part::Beacon]).conform();
        assert_eq!(attention.parts.len(), 2);
    }

    #[test]
    fn conform_keeps_two_texts_and_four_parts() {
        let parts = vec![
            Part::Usage(0.5),
            Part::Title("a".into()),
            Part::Detail("b".into()),
            Part::Detail("c".into()),
            Part::Count(2),
            Part::Count(3),
        ];
        let status = Status::new(Tone::Calm, parts).conform();
        assert_eq!(status.parts, [Part::Usage(0.5), Part::Title("a".into()), Part::Detail("b".into()), Part::Count(2)]);
    }

    #[test]
    fn conform_applies_the_limits_to_each_segment() {
        let parts = vec![
            Part::Glyph(Glyph::Clock, Rgba(1.0, 1.0, 1.0, 1.0)),
            Part::Detail("London".into()),
            Part::Title("14:02".into()),
            Part::Divider,
            Part::Divider,
            Part::Glyph(Glyph::Chart, Rgba(1.0, 1.0, 1.0, 1.0)),
            Part::Detail("BTC".into()),
            Part::Title("$96,120".into()),
            Part::Detail("dropped".into()),
        ];
        let status = Status::new(Tone::Calm, parts).conform();
        let dividers = status.parts.iter().filter(|part| **part == Part::Divider).count();
        assert_eq!(dividers, 1);
        assert_eq!(status.parts.len(), 7);
        assert!(matches!(status.parts[4], Part::Glyph(Glyph::Chart, _)));
    }

    #[test]
    fn join_puts_a_divider_between_statuses() {
        let a = Status::new(Tone::Calm, vec![Part::Title("a".into())]);
        let b = Status::new(Tone::Calm, vec![Part::Title("b".into())]);
        let empty = Status::new(Tone::Calm, Vec::new());
        let joined = Status::join([a, empty, b]);
        assert_eq!(joined.parts, [Part::Title("a".into()), Part::Divider, Part::Title("b".into())]);
    }

    #[test]
    fn a_merged_island_takes_the_most_urgent_tone() {
        let calm = Status::new(Tone::Calm, vec![Part::Title("a".into())]);
        let asking = Status::new(Tone::Attention, vec![Part::Title("b".into())]);
        assert_eq!(Status::join([calm, asking]).tone, Tone::Attention);
    }

    #[test]
    fn a_merged_island_dims_only_the_old_member_s_segments() {
        let fresh = Status::new(Tone::Calm, vec![Part::Title("a".into())]);
        let old = Status::new(Tone::Calm, vec![Part::Title("b".into()), Part::Divider, Part::Title("c".into())]).aged();
        let joined = Status::join([fresh.clone(), Status::new(Tone::Calm, Vec::new()), old]);
        assert_eq!(joined.parts.len(), 5);
        assert_eq!([joined.is_old(0), joined.is_old(1), joined.is_old(2)], [false, true, true]);
        assert!(joined.summary().starts_with("Calm old ["), "{}", joined.summary());
        let alone = Status::join([fresh.clone()]);
        assert_eq!(alone, fresh.conform(), "a fresh status carries no old marks");
    }

    #[test]
    fn each_segment_of_a_merged_island_remembers_its_member() {
        let one = Status::new(Tone::Calm, vec![Part::Title("a".into())]);
        let two = Status::new(Tone::Calm, vec![Part::Title("b".into()), Part::Divider, Part::Title("c".into())]);
        let joined = Status::join([one.clone(), Status::new(Tone::Calm, Vec::new()), two]);
        assert_eq!([joined.owner(0), joined.owner(1), joined.owner(2)], [0, 2, 2]);
        let clipped = Status::join([Status::new(Tone::Calm, vec![Part::Beacon]), one.clone()]);
        assert_eq!(clipped.owner(0), 1, "a member whose segment conform drops leaves no segment behind");
        assert!(Status::join([one]).owners.is_empty(), "one member owns nothing to tell apart");
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn tone() -> impl Strategy<Value = Tone> {
            prop_oneof![Just(Tone::Calm), Just(Tone::Attention), Just(Tone::Success), Just(Tone::Alert)]
        }

        fn part() -> impl Strategy<Value = Part> {
            prop_oneof![
                Just(Part::Glyph(Glyph::Spark, Rgba(1.0, 1.0, 1.0, 1.0))),
                (0.0f32..=1.0).prop_map(Part::Usage),
                (0.0f32..=1.0).prop_map(Part::Progress),
                "\\PC{0,40}".prop_map(Part::Title),
                "\\PC{0,40}".prop_map(Part::Detail),
                Just(Part::Beacon),
                (1usize..=99).prop_map(Part::Count),
                Just(Part::Buttons(vec![Button::new("toggle", Symbol::Play, true)])),
                Just(Part::Divider),
            ]
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn conform_is_idempotent_and_enforces_guidelines_limits(
                tone in tone(),
                parts in prop::collection::vec(part(), 0..=25),
                old in prop::collection::vec(any::<bool>(), 0..=8),
            ) {
                let conformed = Status { tone, parts, old, busy: false, steady: false, owners: Vec::new() }.conform();
                prop_assert_eq!(conformed.clone().conform(), conformed.clone());
                let dividers = conformed.parts.iter().filter(|p| **p == Part::Divider).count();
                prop_assert!(dividers < MAX_SEGMENTS);
                for segment in conformed.parts.split(|p| *p == Part::Divider) {
                    if conformed.parts.is_empty() {
                        continue;
                    }
                    prop_assert!(!segment.is_empty(), "empty segment in {:?}", conformed.parts);
                    prop_assert!(segment.len() <= MAX_PARTS);
                    let mut texts = 0;
                    for (index, part) in segment.iter().enumerate() {
                        match part {
                            Part::Glyph(..) => prop_assert_eq!(index, 0),
                            Part::Beacon => prop_assert_eq!(tone, Tone::Attention),
                            Part::Title(s) | Part::Detail(s) => {
                                texts += 1;
                                prop_assert!(s.chars().count() <= TEXT_LIMIT);
                            }
                            _ => {}
                        }
                    }
                    prop_assert!(texts <= MAX_TEXTS);
                }
            }
        }
    }
}
