use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::clock;
use crate::draw::Rgba;
use crate::fetch;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::settings::{Choice, Field, Kind as FieldKind};
use crate::status::{
    Action, BarList, BarRow, Callout, CalloutState, Cell, CheckItem, CheckState, Checklist, Glyph, Hero, Integration, Item, Meter, Note,
    Notice, Pager, Part, PhaseBadge, Phases, Row, RowKind, Section, SeriesStyle, Slot, Status, Strip, Tile, Tone, LINGER, MAX_SEGMENTS,
    TEXT_LIMIT,
};
use crate::zone;

const PREFIX: &str = "island/";
const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 0.92);
const LIT: Duration = Duration::from_secs(8);
const KEEP: Duration = Duration::from_secs(30 * 60);
const MERGE: Duration = Duration::from_secs(1);
const ISLAND_LIMIT: usize = 16;
const ITEM_LIMIT: usize = 32;
const PART_LIMIT: usize = 4;
const ID_LIMIT: usize = 32;
const KEY_LIMIT: usize = 64;
pub(crate) const ISLAND_FIELDS: [&str; 24] = [
    "kind",
    "title",
    "summary",
    "accent",
    "icon",
    "app",
    "tone",
    "parts",
    "items",
    "hero",
    "agenda",
    "phases",
    "checklist",
    "callout",
    "bars",
    "strip",
    "tiles",
    "meters",
    "notes",
    "pages",
    "notice",
    "fields",
    "fresh_for",
    "show_for",
];
const LEAST_MINUTES: f64 = 0.1;
const MOST_MINUTES: f64 = 7.0 * 24.0 * 60.0;
const HERO_FIELDS: [&str; 6] = ["value", "note", "badge", "series", "style", "open"];
const SERIES_MIN: usize = 2;
const SERIES_LIMIT: usize = 16;
const PHASES_FIELDS: [&str; 9] = ["label", "detail", "eta", "steps", "current", "progress", "badges", "action", "open"];
const PHASE_BADGE_FIELDS: [&str; 2] = ["label", "color"];
const PHASES_MIN: usize = 2;
const PHASES_LIMIT: usize = 8;
const BADGE_LIMIT: usize = 10;
const BADGE_TEXT_LIMIT: usize = 3;
const ACTION_LIMIT: usize = 24;
const CHECKLIST_FIELDS: [&str; 3] = ["heading", "detail", "items"];
const CHECK_ITEM_FIELDS: [&str; 5] = ["key", "label", "state", "tag", "open"];
const CHECKLIST_LIMIT: usize = 8;
const TAG_LIMIT: usize = 16;
const CALLOUT_FIELDS: [&str; 6] = ["eyebrow", "title", "text", "badge", "state", "open"];
const CALLOUT_TEXT_LIMIT: usize = 240;
const BARS_FIELDS: [&str; 2] = ["heading", "rows"];
const BAR_ROW_FIELDS: [&str; 6] = ["key", "label", "detail", "value", "fill", "open"];
const BAR_LIMIT: usize = 6;
const STRIP_FIELDS: [&str; 6] = ["label", "value", "cells", "start", "end", "open"];
const STRIP_MIN: usize = 2;
const STRIP_LIMIT: usize = 30;
const STRIP_EDGE_LIMIT: usize = 24;
const METER_FIELDS: [&str; 5] = ["label", "used", "pending", "value", "note"];
const METER_LIMIT: usize = 6;
const PAGE_FIELDS: [&str; 12] =
    ["title", "detail", "hero", "agenda", "phases", "checklist", "callout", "bars", "strip", "tiles", "meters", "notes"];
const PAGE_MIN: usize = 2;
const PAGE_LIMIT: usize = 12;
const NOTE_FIELDS: [&str; 4] = ["key", "text", "heading", "open"];
const NOTE_LIMIT: usize = 8;
const AGENDA_LIMIT: usize = 32;
const AGENDA_FIELDS: [&str; 9] = ["key", "when", "name", "note", "hot", "all_day", "start", "end", "open"];
const TILE_LIMIT: usize = 6;
const TILE_FIELDS: [&str; 6] = ["key", "label", "value", "note", "tone", "open"];
const NOTICE_FIELDS: [&str; 5] = ["key", "name", "chip", "text", "open"];
const ICON_FIELDS: [&str; 2] = ["path", "rule"];
const APP_LIMIT: usize = 64;
const ITEM_FIELDS: [&str; 7] = ["key", "name", "tone", "parts", "activity", "open", "focus"];
const FIELD_LIMIT: usize = 8;
const CHOICE_LIMIT: usize = 40;
const LABEL_LIMIT: usize = 40;
const DESC_LIMIT: usize = 120;
const TOGGLE_FIELDS: [&str; 5] = ["key", "label", "description", "kind", "default"];
const PICK_FIELDS: [&str; 7] = ["key", "label", "description", "kind", "choices", "many", "default"];
const LINK_FIELDS: [&str; 5] = ["key", "label", "description", "help", "kind"];
const CHOICE_FIELDS: [&str; 3] = ["value", "label", "group"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Activity,
    Own,
    Widget,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Show {
    Always,
    For(Duration),
    Seen,
}

pub struct Custom {
    id: String,
    name: String,
    kind: Kind,
    title: String,
    summary: String,
    look: Look,
    app: Option<String>,
    resting: Option<Status>,
    entries: Vec<Entry>,
    body: CardBody,
    pages: Vec<CardPage>,
    page: usize,
    notice: Option<(Notice, Action)>,
    fields: Vec<Field>,
    values: Map<String, Value>,
    fresh: Option<Duration>,
    show: Show,
    leaves: Option<Instant>,
    written: Option<Written>,
    hint: Option<String>,
}

struct Written {
    at: Instant,
    age: Duration,
    stamp: u64,
    since: String,
}

impl Written {
    fn new(age: Duration, now: Instant) -> Written {
        let stamp = clock::epoch().saturating_sub(age.as_secs());
        Written { at: now, age, stamp, since: clock::local_time(stamp) }
    }

    fn after(&self, span: Duration) -> Instant {
        self.at + span.saturating_sub(self.age)
    }
}

struct Look {
    accent: Rgba,
    explicit_accent: Option<Rgba>,
    icon: Option<Arc<Icon>>,
}

impl Look {
    fn glyph(&self) -> Glyph {
        match &self.icon {
            Some(icon) => Glyph::Icon(icon.clone()),
            None => Glyph::Spark,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Entry {
    key: String,
    name: String,
    status: Status,
    activity: Option<String>,
    action: Action,
    ended: Option<Instant>,
}

type BarSpec = (BarList, Vec<(String, Action)>);
type ChecklistSpec = (Checklist, Vec<(String, Action)>);

#[derive(Default)]
struct CardBody {
    hero: Option<(Hero, Action)>,
    agenda: Vec<(Slot, Action)>,
    phases: Option<(Phases, Action)>,
    checklist: Option<ChecklistSpec>,
    callout: Option<(Callout, Action)>,
    bars: Option<BarSpec>,
    strip: Option<(Strip, Action)>,
    tiles: Vec<(Tile, Action)>,
    meters: Vec<Meter>,
    notes: Vec<(Note, Action)>,
}

impl CardBody {
    fn is_empty(&self) -> bool {
        self.hero.is_none()
            && self.agenda.is_empty()
            && self.phases.is_none()
            && self.checklist.is_none()
            && self.callout.is_none()
            && self.bars.is_none()
            && self.strip.is_none()
            && self.tiles.is_empty()
            && self.meters.is_empty()
            && self.notes.is_empty()
    }

    fn line_count(&self) -> usize {
        usize::from(self.hero.is_some())
            + self.agenda.len()
            + usize::from(self.phases.is_some())
            + self.checklist.as_ref().map_or(0, |(c, _)| c.items.len())
            + usize::from(self.callout.is_some())
            + self.bars.as_ref().map_or(0, |(b, _)| b.rows.len())
            + usize::from(self.strip.is_some())
            + self.tiles.len()
            + self.meters.len()
            + self.notes.len()
    }

    fn clear(&mut self) {
        self.hero = None;
        self.agenda.clear();
        self.phases = None;
        self.checklist = None;
        self.callout = None;
        self.bars = None;
        self.strip = None;
        self.tiles.clear();
        self.meters.clear();
        self.notes.clear();
    }

    fn linked(&self, key: &str) -> Option<&Action> {
        let linked = |action: &Action| !matches!(action, Action::None);
        let hero = self.hero.as_ref().filter(|(h, action)| h.key == key && linked(action)).map(|(_, action)| action);
        let slot = self.agenda.iter().find(|(slot, action)| slot.key == key && linked(action)).map(|(_, action)| action);
        let phases = self.phases.as_ref().filter(|(p, action)| p.key == key && linked(action)).map(|(_, action)| action);
        let check = self
            .checklist
            .as_ref()
            .and_then(|(_, actions)| actions.iter().find(|(k, action)| k == key && linked(action)).map(|(_, action)| action));
        let callout = self.callout.as_ref().filter(|(c, action)| c.key == key && linked(action)).map(|(_, action)| action);
        let bar = self
            .bars
            .as_ref()
            .and_then(|(_, actions)| actions.iter().find(|(k, action)| k == key && linked(action)).map(|(_, action)| action));
        let strip = self.strip.as_ref().filter(|(st, action)| st.key == key && linked(action)).map(|(_, action)| action);
        let tile = self.tiles.iter().find(|(tile, action)| tile.key == key && linked(action)).map(|(_, action)| action);
        let note = self.notes.iter().find(|(note, action)| note.key == key && linked(action)).map(|(_, action)| action);
        hero.or(slot).or(phases).or(check).or(callout).or(bar).or(strip).or(tile).or(note)
    }
}

struct CardPage {
    title: String,
    detail: String,
    body: CardBody,
}

struct Spec {
    kind: Kind,
    title: String,
    summary: String,
    look: Look,
    app: Option<String>,
    resting: Option<Status>,
    entries: Vec<Entry>,
    body: CardBody,
    pages: Vec<CardPage>,
    notice: Option<(Notice, Action)>,
    fields: Vec<(Field, Value)>,
    fresh: Option<Duration>,
    show: Show,
}

#[derive(Default)]
pub struct Merge {
    drawn: Option<Instant>,
}

impl Merge {
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let due = self.drawn? + MERGE;
        due.checked_duration_since(now).filter(|wait| !wait.is_zero())
    }

    pub fn drew(&mut self, now: Instant) {
        self.drawn = Some(now);
    }
}

pub fn deliver(sources: &mut Vec<Box<dyn Integration>>, path: &str, body: &[u8], reply: Reply, now: Instant) {
    let (name, rest) = path.split_once('/').unwrap_or((path, ""));
    let id = format!("{PREFIX}{name}");
    if let Some(source) = sources.iter_mut().find(|source| source.id() == id) {
        source.receive(rest, body, reply, now);
        return;
    }
    let mut island = match Custom::named(name) {
        Ok(island) => island,
        Err(error) => return send(&id, reply, Err(error)),
    };
    let outcome = island.take(rest, body, now);
    if island.gone(now) {
        return send(&id, reply, outcome);
    }
    let pushed = sources.iter().filter(|source| source.id().starts_with(PREFIX)).count();
    if pushed >= ISLAND_LIMIT {
        let error = format!("the dock already holds {ISLAND_LIMIT} pushed islands; clear one with /island/<id>/clear");
        return send(&id, reply, Err(error));
    }
    send(&id, reply, outcome);
    note!("{id} arrived");
    sources.push(Box::new(island));
}

fn send(id: &str, reply: Reply, outcome: Result<String, String>) {
    match outcome {
        Ok(text) => reply.send(text),
        Err(error) => {
            note!("{id} refused: {error}");
            reply.send(json!({ "error": error }).to_string());
        }
    }
}

impl Custom {
    fn named(name: &str) -> Result<Custom, String> {
        if name.is_empty() {
            return Err("the route needs an island id, such as /island/render".into());
        }
        if name.chars().count() > ID_LIMIT {
            return Err(format!("island id \"{name}\" is over {ID_LIMIT} characters"));
        }
        if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return Err(format!("island id \"{name}\" may use only a-z, 0-9 and -"));
        }
        Ok(Custom {
            id: format!("{PREFIX}{name}"),
            name: name.to_string(),
            kind: Kind::Activity,
            title: name.to_string(),
            summary: String::new(),
            look: Look { accent: WHITE, explicit_accent: None, icon: None },
            app: None,
            resting: None,
            entries: Vec::new(),
            body: CardBody::default(),
            pages: Vec::new(),
            page: 0,
            notice: None,
            fields: Vec::new(),
            values: Map::new(),
            fresh: None,
            show: Show::Always,
            leaves: None,
            written: None,
            hint: None,
        })
    }

    fn take(&mut self, path: &str, body: &[u8], now: Instant) -> Result<String, String> {
        match path {
            "" => {
                let value: Value = serde_json::from_slice(body).map_err(|error| format!("the body is not JSON: {error}"))?;
                let spec = read(&self.name, &value)?;
                self.apply(spec, now);
                Ok("ok".into())
            }
            "clear" => {
                self.resting = None;
                self.entries.clear();
                self.body.clear();
                self.pages.clear();
                self.page = 0;
                self.notice = None;
                self.written = None;
                Ok("ok".into())
            }
            _ => Err(format!("unknown route /{}/{path}; post to /{0} or /{0}/clear", self.id)),
        }
    }

    fn apply(&mut self, spec: Spec, now: Instant) {
        let entries: Vec<Entry> = spec
            .entries
            .into_iter()
            .map(|mut entry| {
                entry.ended = self.ended(&entry, spec.kind, now);
                entry
            })
            .collect();
        self.kind = spec.kind;
        self.title = spec.title;
        self.summary = spec.summary;
        self.look = spec.look;
        self.app = spec.app;
        self.resting = spec.resting;
        self.entries = entries;
        self.body = spec.body;
        self.pages = spec.pages;
        self.page = if self.pages.is_empty() { 0 } else { self.page.min(self.pages.len() - 1) };
        self.notice = spec.notice;
        self.values = spec
            .fields
            .iter()
            .map(|(field, default)| {
                let kept = self.values.get(&field.key).and_then(|old| field.check(old).ok());
                (field.key.clone(), kept.unwrap_or_else(|| default.clone()))
            })
            .collect();
        self.fields = spec.fields.into_iter().map(|(field, _)| field).collect();
        self.fresh = spec.fresh;
        self.show = spec.show;
        self.leaves = None;
        self.written = Some(Written::new(Duration::ZERO, now));
    }

    fn after(&self, span: Option<Duration>) -> Option<Instant> {
        let written = self.written.as_ref()?;
        Some(written.after(span?))
    }

    fn old(&self, now: Instant) -> bool {
        self.after(self.fresh).is_some_and(|until| now >= until)
    }

    fn shown(&self, status: Status, now: Instant) -> Status {
        if !self.old(now) {
            return status;
        }
        status.aged()
    }

    fn ended(&self, entry: &Entry, kind: Kind, now: Instant) -> Option<Instant> {
        if !ends(entry.status.tone, kind) {
            return None;
        }
        let before = self.entries.iter().find(|old| old.key == entry.key && old.status.tone == entry.status.tone);
        Some(before.and_then(|old| old.ended).unwrap_or(now))
    }

    fn item(&self, entry: &Entry, now: Instant) -> Item {
        let mut status = entry.status.clone();
        if dimmed(entry, now) {
            status.tone = Tone::Calm;
        }
        let running = entry.ended.is_none() && entry.status.tone == Tone::Calm;
        Item {
            key: entry.key.clone(),
            status: self.shown(status, now),
            busy: self.kind == Kind::Activity && running,
            source: "",
            name: entry.name.clone(),
            activity: entry.activity.clone(),
            row: if entry.action == Action::None && entry.ended.is_none() {
                Row { kind: RowKind::ReadOnly, ..Row::default() }
            } else {
                Row::default()
            },
            ask: None,
        }
    }

    fn active(&self) -> &CardBody {
        self.pages.get(self.page).map_or(&self.body, |page| &page.body)
    }

    fn linked(&self, key: &str) -> Action {
        let linked = |action: &Action| !matches!(action, Action::None);
        let notice = self.notice.iter().find(|(notice, action)| notice.key == key && linked(action)).map(|(_, action)| action);
        let Some(action) = self.active().linked(key).or(notice) else {
            return Action::None;
        };
        note!("{} open {key}", self.id);
        action.clone()
    }

    fn listed(&self, field: &Field) -> Field {
        let FieldKind::Links { help, .. } = &field.kind else {
            return field.clone();
        };
        let links = self.values.get(&field.key).and_then(Value::as_array).cloned().unwrap_or_default();
        let names = links.iter().filter_map(Value::as_str).map(|link| fetch::host(link).to_string()).collect();
        Field { kind: FieldKind::Links { help: help.clone(), names }, ..field.clone() }
    }
}

impl Integration for Custom {
    fn id(&self) -> &str {
        &self.id
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn summary(&self) -> &str {
        &self.summary
    }

    fn widget(&self) -> bool {
        self.kind == Kind::Widget
    }

    fn apps(&self) -> Vec<&str> {
        self.app.iter().map(String::as_str).collect()
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        let outcome = self.take(path, body, now);
        send(&self.id, reply, outcome);
    }

    fn items(&self, now: Instant) -> Vec<Item> {
        self.entries.iter().filter(|entry| !expired(entry, now)).map(|entry| self.item(entry, now)).collect()
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let body = self.active();
        let mut shown = Vec::new();
        if let Some((hero, _)) = &body.hero {
            shown.push(Section::Hero(Box::new(hero.clone())));
        }
        shown.push(Section::Rows(self.items(now)));
        shown.push(Section::Agenda(body.agenda.iter().map(|(slot, _)| slot.clone()).collect()));
        if let Some((phases, _)) = &body.phases {
            shown.push(Section::Phases(Box::new(phases.clone())));
        }
        if let Some((checklist, _)) = &body.checklist {
            shown.push(Section::Checklist(Box::new(checklist.clone())));
        }
        if let Some((callout, _)) = &body.callout {
            shown.push(Section::Callout(Box::new(callout.clone())));
        }
        if let Some((bars, _)) = &body.bars {
            shown.push(Section::Bars(bars.clone()));
        }
        if let Some((strip, _)) = &body.strip {
            shown.push(Section::Strip(Box::new(strip.clone())));
        }
        shown.push(Section::Tiles(body.tiles.iter().map(|(tile, _)| tile.clone()).collect()));
        shown.push(Section::Meters(body.meters.clone()));
        let mut notes: Vec<Note> = body.notes.iter().map(|(note, _)| note.clone()).collect();
        if notes.is_empty() && shown.iter().all(Section::is_empty) {
            if let Some(status) = &self.resting {
                notes = status_notes(status);
                if notes.is_empty() {
                    let text = if self.summary.is_empty() { "No details yet".into() } else { self.summary.clone() };
                    notes.push(Note { key: String::new(), text, heading: false });
                }
            }
        }
        notes.extend(self.written.iter().filter(|_| self.old(now)).map(stale));
        notes.extend(self.hint.iter().map(|text| Note { key: String::new(), text: text.clone(), heading: false }));
        shown.push(Section::Notes(notes));
        let shown: Vec<Section> = shown.into_iter().filter(|section| !section.is_empty()).collect();
        if shown.is_empty() {
            return vec![Section::Rows(Vec::new())];
        }
        shown
    }

    fn pager(&self, _: Instant) -> Option<Pager> {
        if self.pages.len() < 2 {
            return None;
        }
        let current = self.pages.get(self.page)?;
        Some(Pager {
            title: current.title.clone(),
            detail: current.detail.clone(),
            back: self.page > 0,
            forward: self.page + 1 < self.pages.len(),
            away: self.page > 0,
            tabs: true,
        })
    }

    fn turn(&mut self, step: i32, _: Instant) {
        if self.pages.len() < 2 {
            return;
        }
        if step == 0 {
            self.page = 0;
            return;
        }
        self.page = (self.page as i32 + step).clamp(0, (self.pages.len() - 1) as i32) as usize;
    }

    fn notice(&self, _: Instant) -> Option<Notice> {
        self.notice.as_ref().map(|(notice, _)| notice.clone())
    }

    fn idle(&self, now: Instant) -> Status {
        let status = match &self.resting {
            Some(status) => status.clone(),
            None => Status::new(Tone::Calm, vec![Part::Glyph(self.look.glyph(), self.look.accent), Part::Title(self.title.clone())]),
        };
        self.shown(status, now)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        let Some(index) = self.entries.iter().position(|entry| entry.key == key) else {
            return self.linked(key);
        };
        note!("{} open {key}", self.id);
        let action = self.entries[index].action.clone();
        if self.entries[index].ended.is_some() {
            self.entries.remove(index);
        }
        action
    }

    fn seen(&mut self, key: &str, now: Instant) {
        if self.show == Show::Seen {
            note!("{} seen: it leaves after {} s without a look", self.id, LINGER.as_secs());
            self.leaves = Some(now + LINGER);
        }
        let Some(index) = self.entries.iter().position(|entry| entry.key == key) else {
            return;
        };
        if self.entries[index].status.tone != Tone::Success {
            return;
        }
        note!("{} saw {key}", self.id);
        self.entries.remove(index);
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let shown = match self.show {
            Show::For(span) => Some(span),
            Show::Always | Show::Seen => None,
        };
        let promises = [self.after(self.fresh), self.after(shown), self.leaves].into_iter().flatten();
        let ahead = promises.filter_map(|until| until.checked_duration_since(now)).filter(|wait| !wait.is_zero());
        self.entries.iter().filter_map(|entry| next(entry, now)).chain(ahead).min()
    }

    fn backdate(&mut self, age: Duration, now: Instant) {
        if self.written.is_none() {
            return;
        }
        self.written = Some(Written::new(age, now));
    }

    fn hint(&mut self, hint: Option<String>) {
        self.hint = hint;
    }

    fn rests(&self) -> bool {
        self.show != Show::Always
    }

    fn away(&self, now: Instant) -> bool {
        match self.show {
            Show::Always => false,
            Show::For(span) => self.after(Some(span)).is_some_and(|until| now >= until),
            Show::Seen => self.leaves.is_some_and(|at| now >= at),
        }
    }

    fn save(&self, _: Instant) -> Value {
        if self.leaves.is_none() {
            return Value::Null;
        }
        let Some(written) = &self.written else {
            return Value::Null;
        };
        json!({ "read": written.stamp })
    }

    fn restore(&mut self, state: &Value, now: Instant) {
        let Some(stamp) = state["read"].as_u64() else {
            return;
        };
        let Some(written) = &self.written else {
            return;
        };
        // A package's age is counted in whole seconds at each load, so the same write can land a second apart.
        if stamp.abs_diff(written.stamp) > 1 {
            return;
        }
        self.leaves = Some(now);
    }

    fn gone(&self, now: Instant) -> bool {
        if self.resting.is_some() {
            return false;
        }
        self.entries.iter().all(|entry| expired(entry, now))
    }

    fn fields(&self) -> Vec<Field> {
        self.fields.iter().map(|field| self.listed(field)).collect()
    }

    fn settings(&self) -> Value {
        if self.fields.is_empty() {
            return Value::Null;
        }
        Value::Object(self.values.clone())
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        let Some(field) = self.fields.iter().find(|field| field.key == key) else {
            return Err(format!("{} has no setting \"{key}\"", self.title));
        };
        let value = field.check(value)?;
        self.values.insert(key.to_string(), value);
        Ok(())
    }
}

fn ends(tone: Tone, kind: Kind) -> bool {
    match tone {
        Tone::Success => true,
        Tone::Alert => kind == Kind::Activity,
        Tone::Calm | Tone::Attention => false,
    }
}

fn dimmed(entry: &Entry, now: Instant) -> bool {
    if entry.status.tone != Tone::Success {
        return false;
    }
    entry.ended.is_some_and(|at| now >= at + LIT)
}

fn expired(entry: &Entry, now: Instant) -> bool {
    entry.ended.is_some_and(|at| now >= at + KEEP)
}

fn next(entry: &Entry, now: Instant) -> Option<Duration> {
    let at = entry.ended?;
    let lit = at + LIT;
    if entry.status.tone == Tone::Success && now < lit {
        return Some(lit - now);
    }
    (at + KEEP).checked_duration_since(now).filter(|wait| !wait.is_zero())
}

fn status_notes(status: &Status) -> Vec<Note> {
    status
        .parts
        .split(|part| *part == Part::Divider)
        .filter_map(|parts| {
            let values: Vec<_> = parts
                .iter()
                .filter_map(|part| match part {
                    Part::Title(t) | Part::Detail(t) => Some(t.clone()),
                    Part::Usage(_) | Part::Progress(_) => crate::status::progress_label(parts, ""),
                    _ => None,
                })
                .collect();
            (!values.is_empty()).then(|| Note { key: String::new(), text: values.join(" · "), heading: false })
        })
        .collect()
}

fn stale(written: &Written) -> Note {
    Note { key: String::new(), text: format!("Not updated since {}", written.since), heading: false }
}

fn read(name: &str, value: &Value) -> Result<Spec, String> {
    let Some(map) = value.as_object() else {
        return Err("the body must be a JSON object, such as {\"kind\": \"activity\", \"title\": \"Blender\", ...}".into());
    };
    known(map, &ISLAND_FIELDS, "the island")?;
    let kind = kind(map.get("kind"))?;
    let title = title(map.get("title"))?;
    let summary = optional_text(map.get("summary"), "the island", "summary", DESC_LIMIT)?;
    let explicit_accent = map.contains_key("accent").then(|| accent(map.get("accent"))).transpose()?;
    let look = Look { accent: explicit_accent.unwrap_or(WHITE), explicit_accent, icon: icon(map.get("icon"))? };
    let app = app(map.get("app"))?;
    if map.contains_key("tone") && !map.contains_key("parts") {
        return Err("tone needs parts: send both, or neither".into());
    }
    let status = match map.get("parts") {
        Some(_) => Some(status(map, kind, &look, "the status")?),
        None => None,
    };
    let items = entries(map.get("items"), kind, &look)?;
    let (resting, entries) = shape(name, kind, &title, status, items)?;
    let body = card_body(map, kind, look.explicit_accent)?;
    let pages = pages(map.get("pages"), kind, look.explicit_accent)?;
    if !pages.is_empty() && !body.is_empty() {
        return Err("put card sections inside each page, not beside pages".into());
    }
    let notice = match map.get("notice") {
        Some(value) => Some(notice(value)?),
        None => None,
    };
    let fields = declared(map.get("fields"))?;
    let fresh = minutes(map.get("fresh_for"), "fresh_for is how many minutes the value stays true", 90)?;
    let show = show(map.get("show_for"))?;
    let card_lines = entries.len() + body.line_count() + pages.iter().map(|p| p.body.line_count()).sum::<usize>();
    seen_needs_a_card(show, card_lines)?;
    Ok(Spec { kind, title, summary, look, app, resting, entries, body, pages, notice, fields, fresh, show })
}

fn card_body(map: &Map<String, Value>, kind: Kind, accent: Option<Rgba>) -> Result<CardBody, String> {
    Ok(CardBody {
        hero: hero(map.get("hero"), accent)?,
        agenda: agenda(map.get("agenda"))?,
        phases: phases(map.get("phases"), accent)?,
        checklist: checklist(map.get("checklist"), kind, accent)?,
        callout: callout(map.get("callout"), kind, accent)?,
        bars: bars(map.get("bars"), accent)?,
        strip: strip(map.get("strip"), kind, accent)?,
        tiles: tiles(map.get("tiles"), kind)?,
        meters: meters(map.get("meters"))?,
        notes: notes(map.get("notes"))?,
    })
}

fn pages(value: Option<&Value>, kind: Kind, accent: Option<Rgba>) -> Result<Vec<CardPage>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("pages must be a list of 2 to 12 page objects with title and card sections".into());
    };
    if list.len() < PAGE_MIN || list.len() > PAGE_LIMIT {
        return Err(format!("{} pages; an island holds {PAGE_MIN} to {PAGE_LIMIT} pages", list.len()));
    }
    let mut out = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let place = format!("page {}", index + 1);
        let Some(map) = item.as_object() else {
            return Err(format!("{place} must be an object with title and card sections"));
        };
        known(map, &PAGE_FIELDS, &place)?;
        let title = words(map.get("title"), &place, "title", "Today", LABEL_LIMIT)?;
        let detail = optional_text(map.get("detail"), &place, "detail", LABEL_LIMIT)?;
        let body = card_body(map, kind, accent).map_err(|error| format!("{place}: {error}"))?;
        if body.is_empty() {
            return Err(format!(
                "{place} needs at least one section: hero, agenda, phases, checklist, callout, bars, strip, tiles, meters or notes"
            ));
        }
        out.push(CardPage { title, detail, body });
    }
    Ok(out)
}
fn minutes(value: Option<&Value>, meaning: &str, example: u32) -> Result<Option<Duration>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let problem = || format!("{meaning}, a number from {LEAST_MINUTES} to {MOST_MINUTES} (a week), such as {example}");
    let minutes = value.as_f64().ok_or_else(problem)?;
    if minutes < LEAST_MINUTES {
        return Err(problem());
    }
    if minutes > MOST_MINUTES {
        return Err(problem());
    }
    Ok(Some(Duration::from_secs_f64(minutes * 60.0)))
}

fn show(value: Option<&Value>) -> Result<Show, String> {
    let Some(text) = value.and_then(Value::as_str) else {
        let span = minutes(value, "show_for is how many minutes the marble stays on the dock after each update", 10)?;
        return Ok(span.map_or(Show::Always, Show::For));
    };
    if text != "seen" {
        return Err(format!(
            "show_for is a number of minutes, such as 10, or \"seen\" to keep the marble on the dock until its card has been opened; \"{text}\" is neither"
        ));
    }
    Ok(Show::Seen)
}

fn seen_needs_a_card(show: Show, lines: usize) -> Result<(), String> {
    if show != Show::Seen {
        return Ok(());
    }
    if lines > 0 {
        return Ok(());
    }
    Err("show_for \"seen\" keeps the marble until its card has been opened, so give the card something to show: items, tiles, agenda, hero, phases, checklist, callout, bars, strip, meters, notes or pages"
        .into())
}

fn hero(value: Option<&Value>, accent: Option<Rgba>) -> Result<Option<(Hero, Action)>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "the hero";
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with value, and optionally note, badge, series, style and open"));
    };
    known(map, &HERO_FIELDS, place)?;
    let val = words(map.get("value"), place, "value", "$4,486", DESC_LIMIT)?;
    let note = optional_text(map.get("note"), place, "note", DESC_LIMIT)?;
    let badge = optional_text(map.get("badge"), place, "badge", TEXT_LIMIT)?;
    let series = series(map.get("series"), place)?;
    let style = match map.get("style") {
        None => SeriesStyle::Bars,
        Some(value) => {
            if series.is_empty() {
                return Err(format!("{place}: style needs series"));
            }
            match value.as_str() {
                Some("bars") => SeriesStyle::Bars,
                Some("line") => SeriesStyle::Line,
                _ => return Err(format!("{place}: style must be \"bars\" or \"line\"")),
            }
        }
    };
    let action = action(map, place)?;
    let clickable = !matches!(action, Action::None);
    Ok(Some((Hero { key: "hero".into(), value: val, note, badge, series, style, accent, clickable }, action)))
}

fn series(value: Option<&Value>, place: &str) -> Result<Vec<f32>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let problem = || format!("{place}: series must be a list of {SERIES_MIN} to {SERIES_LIMIT} non-negative numbers");
    let list = value.as_array().ok_or_else(problem)?;
    if list.len() < SERIES_MIN || list.len() > SERIES_LIMIT {
        return Err(problem());
    }
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let Some(number) = item.as_f64().filter(|n| n.is_finite() && *n >= 0.0) else {
            return Err(problem());
        };
        out.push(number as f32);
    }
    Ok(out)
}

fn phases(value: Option<&Value>, accent: Option<Rgba>) -> Result<Option<(Phases, Action)>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "phases";
    let Some(map) = value.as_object() else {
        return Err("phases must be an object with label, steps and current".into());
    };
    known(map, &PHASES_FIELDS, place)?;
    let label = words(map.get("label"), place, "label", "Reading 12 pages", DESC_LIMIT)?;
    let detail = optional_text(map.get("detail"), place, "detail", LABEL_LIMIT)?;
    let eta = optional_text(map.get("eta"), place, "eta", TEXT_LIMIT)?;
    let steps = map
        .get("steps")
        .and_then(Value::as_u64)
        .filter(|n| (*n as usize) >= PHASES_MIN && (*n as usize) <= PHASES_LIMIT)
        .map(|n| n as u8)
        .ok_or_else(|| format!("{place}: steps must be a whole number from {PHASES_MIN} to {PHASES_LIMIT}"))?;
    let current = map
        .get("current")
        .and_then(Value::as_u64)
        .filter(|n| *n <= u64::from(steps))
        .map(|n| n as u8)
        .ok_or_else(|| format!("{place}: current must be a whole number from 0 to {steps}"))?;
    let progress = match map.get("progress") {
        Some(v) => meter(Some(v), "progress").map_err(|error| format!("{place}: {error}"))?,
        None => 0.0,
    };
    let progress = if current == steps { 1.0 } else { progress };
    let badges = phase_badges(map.get("badges"), place)?;
    let action_text = optional_text(map.get("action"), place, "action", ACTION_LIMIT)?;
    let act = action(map, place)?;
    if !action_text.is_empty() && matches!(act, Action::None) {
        return Err(format!("{place}: action needs open"));
    }
    let clickable = !matches!(act, Action::None);
    Ok(Some((
        Phases { key: "phases".into(), label, detail, eta, steps, current, progress, badges, action: action_text, accent, clickable },
        act,
    )))
}

fn phase_badges(value: Option<&Value>, place: &str) -> Result<Vec<PhaseBadge>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err(format!("{place}: badges must be a list of up to {BADGE_LIMIT} objects with label"));
    };
    if list.len() > BADGE_LIMIT {
        return Err(format!("{place}: {} badges; an island holds at most {BADGE_LIMIT}", list.len()));
    }
    let mut out = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let at = format!("{place}, badge {}", index + 1);
        let Some(map) = item.as_object() else {
            return Err(format!("{at} must be an object with label and optional color"));
        };
        known(map, &PHASE_BADGE_FIELDS, &at)?;
        let label = words(map.get("label"), &at, "label", "V", BADGE_TEXT_LIMIT)?;
        let color = map.contains_key("color").then(|| accent(map.get("color"))).transpose().map_err(|e| format!("{at}: {e}"))?;
        out.push(PhaseBadge { label, color });
    }
    Ok(out)
}

fn checklist(value: Option<&Value>, kind: Kind, accent: Option<Rgba>) -> Result<Option<ChecklistSpec>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "checklist";
    let Some(map) = value.as_object() else {
        return Err("checklist must be an object with items, and optionally heading and detail".into());
    };
    known(map, &CHECKLIST_FIELDS, place)?;
    let heading = optional_text(map.get("heading"), place, "heading", LABEL_LIMIT)?;
    let detail = optional_text(map.get("detail"), place, "detail", LABEL_LIMIT)?;
    let Some(list) = map.get("items").and_then(Value::as_array) else {
        return Err(format!("{place}: items must be a list of 1 to {CHECKLIST_LIMIT} objects with key and label"));
    };
    if list.is_empty() {
        return Err(format!("{place}: items needs at least one item"));
    }
    if list.len() > CHECKLIST_LIMIT {
        return Err(format!("{place}: {} items; an island holds at most {CHECKLIST_LIMIT}", list.len()));
    }
    let mut items = Vec::with_capacity(list.len());
    let mut actions = Vec::new();
    for (index, item) in list.iter().enumerate() {
        let (row, act) = check_item(index, item, kind)?;
        if items.iter().any(|other: &CheckItem| other.key == row.key) {
            return Err(format!("checklist item {}: key \"{}\" is used twice; keys must be unique", index + 1, row.key));
        }
        if !matches!(act, Action::None) {
            actions.push((row.key.clone(), act));
        }
        items.push(row);
    }
    Ok(Some((Checklist { heading, detail, items, accent }, actions)))
}

fn check_item(index: usize, value: &Value, kind: Kind) -> Result<(CheckItem, Action), String> {
    let place = format!("checklist item {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key and label"));
    };
    let key = token(map.get("key"), &place, "key", "tests")?;
    let place = format!("{place} ({key})");
    known(map, &CHECK_ITEM_FIELDS, &place)?;
    let label = words(map.get("label"), &place, "label", "Run the test suite", DESC_LIMIT)?;
    let state = match map.get("state") {
        None => CheckState::Pending,
        Some(v) => match v.as_str() {
            Some("pending") => CheckState::Pending,
            Some("active") => CheckState::Active,
            Some("done") => CheckState::Done,
            Some("failed") => {
                if kind == Kind::Widget {
                    return Err(format!("{place}: a widget is always calm, so its checklist cannot use state \"failed\""));
                }
                CheckState::Failed
            }
            _ => return Err(format!("{place}: state must be \"pending\", \"active\", \"done\" or \"failed\"")),
        },
    };
    let tag = optional_text(map.get("tag"), &place, "tag", TAG_LIMIT)?;
    let act = action(map, &place)?;
    let clickable = !matches!(act, Action::None);
    Ok((CheckItem { key, label, state, tag, clickable }, act))
}

fn callout(value: Option<&Value>, kind: Kind, accent: Option<Rgba>) -> Result<Option<(Callout, Action)>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "callout";
    let Some(map) = value.as_object() else {
        return Err("callout must be an object with title or text".into());
    };
    known(map, &CALLOUT_FIELDS, place)?;
    let eyebrow = optional_text(map.get("eyebrow"), place, "eyebrow", LABEL_LIMIT)?;
    let title_text = optional_text(map.get("title"), place, "title", DESC_LIMIT)?;
    let body_text = optional_text(map.get("text"), place, "text", CALLOUT_TEXT_LIMIT)?;
    if title_text.is_empty() && body_text.is_empty() {
        return Err(format!("{place}: give title or text"));
    }
    let badge = optional_text(map.get("badge"), place, "badge", TEXT_LIMIT)?;
    let state = match map.get("state") {
        None => CalloutState::Calm,
        Some(v) => match v.as_str() {
            Some("calm") => CalloutState::Calm,
            Some("working") => CalloutState::Working,
            Some("done") => CalloutState::Done,
            Some("alert") => CalloutState::Alert,
            _ => return Err(format!("{place}: state must be \"calm\", \"working\", \"done\" or \"alert\"")),
        },
    };
    if kind == Kind::Widget && state != CalloutState::Calm {
        return Err(format!("{place}: a widget is always calm, so its callout takes only state \"calm\""));
    }
    let act = action(map, place)?;
    let clickable = !matches!(act, Action::None);
    Ok(Some((Callout { key: "callout".into(), eyebrow, title: title_text, text: body_text, badge, state, accent, clickable }, act)))
}

fn bars(value: Option<&Value>, accent: Option<Rgba>) -> Result<Option<BarSpec>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "bars";
    let Some(map) = value.as_object() else {
        return Err("bars must be an object with rows, and optionally heading".into());
    };
    known(map, &BARS_FIELDS, place)?;
    let heading = optional_text(map.get("heading"), place, "heading", LABEL_LIMIT)?;
    let Some(list) = map.get("rows").and_then(Value::as_array) else {
        return Err("bars: rows must be a list of 1 to 6 objects with key, label and value".into());
    };
    if list.is_empty() {
        return Err("bars: rows needs at least one row".into());
    }
    if list.len() > BAR_LIMIT {
        return Err(format!("bars: {} rows; an island holds at most {BAR_LIMIT}", list.len()));
    }
    let mut rows = Vec::with_capacity(list.len());
    let mut actions = Vec::new();
    for (index, item) in list.iter().enumerate() {
        let (row, act) = bar_row(index, item)?;
        if rows.iter().any(|other: &BarRow| other.key == row.key) {
            return Err(format!("bar row {}: key \"{}\" is used twice; keys must be unique", index + 1, row.key));
        }
        if !matches!(act, Action::None) {
            actions.push((row.key.clone(), act));
        }
        rows.push(row);
    }
    Ok(Some((BarList { heading, rows, accent }, actions)))
}

fn bar_row(index: usize, value: &Value) -> Result<(BarRow, Action), String> {
    let place = format!("bar row {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key, label and value"));
    };
    let key = token(map.get("key"), &place, "key", "mat")?;
    let place = format!("{place} ({key})");
    known(map, &BAR_ROW_FIELDS, &place)?;
    let label = words(map.get("label"), &place, "label", "Studio Desk Mat", DESC_LIMIT)?;
    let detail = optional_text(map.get("detail"), &place, "detail", DESC_LIMIT)?;
    let val = words(map.get("value"), &place, "value", "$1,620", DESC_LIMIT)?;
    let fill = match map.get("fill") {
        Some(v) => Some(meter(Some(v), "fill").map_err(|error| format!("{place}: {error}"))?),
        None => None,
    };
    let action = action(map, &place)?;
    let clickable = !matches!(action, Action::None);
    Ok((BarRow { key, label, detail, value: val, fill, clickable }, action))
}

fn strip(value: Option<&Value>, kind: Kind, accent: Option<Rgba>) -> Result<Option<(Strip, Action)>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let place = "strip";
    let Some(map) = value.as_object() else {
        return Err("strip must be an object with cells, and optionally label, value, start, end and open".into());
    };
    known(map, &STRIP_FIELDS, place)?;
    let label = optional_text(map.get("label"), place, "label", LABEL_LIMIT)?;
    let val = optional_text(map.get("value"), place, "value", LABEL_LIMIT)?;
    let start = optional_text(map.get("start"), place, "start", STRIP_EDGE_LIMIT)?;
    let end = optional_text(map.get("end"), place, "end", STRIP_EDGE_LIMIT)?;
    let problem = || format!("{place}: cells must be a list of {STRIP_MIN} to {STRIP_LIMIT} values");
    let list = map.get("cells").and_then(Value::as_array).ok_or_else(problem)?;
    if list.len() < STRIP_MIN || list.len() > STRIP_LIMIT {
        return Err(problem());
    }
    let mut cells = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        cells.push(cell(item, kind, &format!("{place} cell {}", index + 1))?);
    }
    let action = action(map, place)?;
    let clickable = !matches!(action, Action::None);
    Ok(Some((Strip { key: "strip".into(), label, value: val, cells, start, end, accent, clickable }, action)))
}

fn cell(value: &Value, kind: Kind, place: &str) -> Result<Cell, String> {
    if let Some(number) = value.as_f64() {
        if !number.is_finite() || !(0.0..=1.0).contains(&number) {
            return Err(format!("{place}: cell must be a fraction from 0 to 1, or a state name"));
        }
        return Ok(if number == 0.0 { Cell::Empty } else { Cell::Level(number as f32) });
    }
    let Some(name) = value.as_str() else {
        return Err(format!(
            "{place}: cell must be a fraction from 0 to 1, or \"empty\", \"calm\", \"success\", \"attention\" or \"alert\""
        ));
    };
    let cell = match name {
        "empty" => Cell::Empty,
        "calm" => Cell::Tone(Tone::Calm),
        "success" => Cell::Tone(Tone::Success),
        "attention" => Cell::Tone(Tone::Attention),
        "alert" => Cell::Tone(Tone::Alert),
        _ => return Err(format!("{place}: cell \"{name}\" must be \"empty\", \"calm\", \"success\", \"attention\" or \"alert\"")),
    };
    if kind == Kind::Widget {
        return Err(format!(
            "{place}: a widget is always calm, so its strip uses numbers from 0 to 1; use kind \"own\" for attention, alert or success cells"
        ));
    }
    Ok(cell)
}

fn meters(value: Option<&Value>) -> Result<Vec<Meter>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("meters must be a list of 1 to 6 objects with label, used and value".into());
    };
    if list.is_empty() {
        return Err("meters needs at least one row, or leave it out".into());
    }
    if list.len() > METER_LIMIT {
        return Err(format!("{} meters; an island holds at most {METER_LIMIT}", list.len()));
    }
    let mut out = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let place = format!("meter {}", index + 1);
        let Some(map) = item.as_object() else {
            return Err(format!("{place} must be an object with label, used and value"));
        };
        known(map, &METER_FIELDS, &place)?;
        let label = words(map.get("label"), &place, "label", "Monthly budget", DESC_LIMIT)?;
        let used = meter(map.get("used"), "used").map_err(|error| format!("{place}: {error}"))?;
        let pending = match map.get("pending") {
            Some(v) => Some(meter(Some(v), "pending").map_err(|error| format!("{place}: {error}"))?),
            None => None,
        };
        if pending.is_some_and(|p| used + p > 1.0 + 1e-4) {
            return Err(format!("{place}: used plus pending cannot exceed 1"));
        }
        let val = words(map.get("value"), &place, "value", "42%", DESC_LIMIT)?;
        let note = optional_text(map.get("note"), &place, "note", DESC_LIMIT)?;
        out.push(Meter { key: format!("meter-{}", index + 1), label, used, pending, value: val, note });
    }
    Ok(out)
}
fn notes(value: Option<&Value>) -> Result<Vec<(Note, Action)>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("notes must be a list of 1 to 8 objects with key and text".into());
    };
    if list.is_empty() {
        return Err("notes needs at least one line, or leave it out".into());
    }
    if list.len() > NOTE_LIMIT {
        return Err(format!("{} notes; an island holds at most {NOTE_LIMIT}", list.len()));
    }
    let mut keys: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let place = format!("note {}", index + 1);
        let Some(map) = item.as_object() else {
            return Err(format!("{place} must be an object with key and text"));
        };
        let key = token(map.get("key"), &place, "key", "story-1")?;
        let place = format!("{place} ({key})");
        known(map, &NOTE_FIELDS, &place)?;
        if keys.contains(&key) {
            return Err(format!("note {}: key \"{key}\" is used twice; keys must be unique", index + 1));
        }
        keys.push(key.clone());
        let text = words(map.get("text"), &place, "text", "Show HN: Marbles for Windows 11", DESC_LIMIT)?;
        let heading = match map.get("heading") {
            Some(v) => v.as_bool().ok_or_else(|| format!("{place}: heading must be true or false"))?,
            None => false,
        };
        let action = action(map, &place)?;
        let note_key = match action {
            Action::None => String::new(),
            _ => key,
        };
        out.push((Note { key: note_key, text, heading }, action));
    }
    Ok(out)
}
fn agenda(value: Option<&Value>) -> Result<Vec<(Slot, Action)>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("agenda must be a list, such as [{\"key\": \"standup\", \"when\": \"14:00\", \"name\": \"Standup\"}]".into());
    };
    if list.len() > AGENDA_LIMIT {
        return Err(format!("{} agenda lines; an island holds at most {AGENDA_LIMIT}", list.len()));
    }
    let mut out: Vec<(Slot, Action)> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let line = slot(index, value)?;
        if out.iter().any(|(other, _)| other.key == line.0.key) {
            return Err(format!("agenda line {}: key \"{}\" is used twice; keys must be unique", index + 1, line.0.key));
        }
        out.push(line);
    }
    Ok(out)
}
fn slot(index: usize, value: &Value) -> Result<(Slot, Action), String> {
    let place = format!("agenda line {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key, when and name"));
    };
    let key = token(map.get("key"), &place, "key", "standup")?;
    let place = format!("{place} ({key})");
    known(map, &AGENDA_FIELDS, &place)?;
    let when = words(map.get("when"), &place, "when", "14:00", TEXT_LIMIT)?;
    let name = words(map.get("name"), &place, "name", "Standup", DESC_LIMIT)?;
    let note = optional_text(map.get("note"), &place, "note", DESC_LIMIT)?;
    let hot = match map.get("hot") {
        Some(value) => value.as_bool().ok_or_else(|| format!("{place}: hot must be true or false"))?,
        None => false,
    };
    let all_day = match map.get("all_day") {
        Some(value) => value.as_bool().ok_or_else(|| format!("{place}: all_day must be true or false"))?,
        None => false,
    };
    let span = span(map, &place)?;
    if all_day && span.is_some() {
        return Err(format!("{place}: an all_day line takes no start or end"));
    }
    let action = action(map, &place)?;
    let clickable = action != Action::None;
    Ok((Slot { key, when, name, note, hot, all_day, span, clickable, ..Slot::default() }, action))
}

fn span(map: &Map<String, Value>, place: &str) -> Result<Option<(i64, i64)>, String> {
    let at = |name: &str| -> Result<Option<i64>, String> {
        let Some(value) = map.get(name) else {
            return Ok(None);
        };
        let example = "2026-12-08T15:00:00-03:00";
        let text = value.as_str().ok_or_else(|| format!("{place}: {name} must be a time with its offset, such as \"{example}\""))?;
        zone::instant(text).map(Some).ok_or_else(|| format!("{place}: {name} must be a time with its offset, such as \"{example}\""))
    };
    let (start, end) = match (at("start")?, at("end")?) {
        (None, None) => return Ok(None),
        (Some(start), Some(end)) => (start, end),
        _ => return Err(format!("{place}: start and end come together")),
    };
    if end <= start {
        return Err(format!("{place}: end must come after start"));
    }
    Ok(Some((start, end)))
}

fn tiles(value: Option<&Value>, kind: Kind) -> Result<Vec<(Tile, Action)>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("tiles must be a list, such as [{\"key\": \"shop\", \"label\": \"Visitors today\", \"value\": \"1,284\"}]".into());
    };
    if list.len() > TILE_LIMIT {
        return Err(format!("{} tiles; an island holds at most {TILE_LIMIT}", list.len()));
    }
    let mut out: Vec<(Tile, Action)> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let tile = tile(index, value, kind)?;
        if out.iter().any(|(other, _)| other.key == tile.0.key) {
            return Err(format!("tile {}: key \"{}\" is used twice; keys must be unique", index + 1, tile.0.key));
        }
        out.push(tile);
    }
    Ok(out)
}
fn tile(index: usize, value: &Value, kind: Kind) -> Result<(Tile, Action), String> {
    let place = format!("tile {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key, label and value"));
    };
    let key = token(map.get("key"), &place, "key", "shop")?;
    let place = format!("{place} ({key})");
    known(map, &TILE_FIELDS, &place)?;
    let label = words(map.get("label"), &place, "label", "Visitors today", DESC_LIMIT)?;
    let value = words(map.get("value"), &place, "value", "1,284", DESC_LIMIT)?;
    let note = optional_text(map.get("note"), &place, "note", DESC_LIMIT)?;
    let tone = tile_tone(map.get("tone"), kind).map_err(|error| format!("{place}: {error}"))?;
    let action = action(map, &place)?;
    let clickable = !matches!(action, Action::None);
    Ok((Tile { key, label, value, note, tone, clickable }, action))
}

fn tile_tone(value: Option<&Value>, kind: Kind) -> Result<Tone, String> {
    let Some(value) = value else {
        return Ok(Tone::Calm);
    };
    let tone = match value.as_str() {
        Some("calm") => Tone::Calm,
        Some("attention") => Tone::Attention,
        Some("alert") => Tone::Alert,
        _ => return Err("tone must be \"attention\" (it needs the user), \"alert\" (something is wrong) or \"calm\" (the default)".into()),
    };
    match (kind, tone) {
        (_, Tone::Calm) => Ok(tone),
        (Kind::Own, _) => Ok(tone),
        (Kind::Widget, _) => {
            Err("a widget is always calm, so its tiles take no tone; use kind \"own\" for a tile that needs the user".into())
        }
        (Kind::Activity, _) => Err("only an own island's tiles take a tone; use kind \"own\" for a tile that needs the user".into()),
    }
}

fn notice(value: &Value) -> Result<(Notice, Action), String> {
    let place = "the notice";
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be one object with key, name, chip and text"));
    };
    if map.contains_key("tone") {
        return Err(format!("{place}: a heads-up is always calm and takes no tone; it never tints or pulses"));
    }
    known(map, &NOTICE_FIELDS, place)?;
    let key = token(map.get("key"), place, "key", "standup-1400")?;
    let name = words(map.get("name"), place, "name", "Standup", DESC_LIMIT)?;
    let chip = words(map.get("chip"), place, "chip", "in 2 min", TEXT_LIMIT)?;
    let text = words(map.get("text"), place, "text", "Google Meet · 4 people", DESC_LIMIT)?;
    let action = action(map, place)?;
    Ok((Notice { key, name, chip, text, join: false }, action))
}

fn words(value: Option<&Value>, place: &str, name: &str, example: &str, limit: usize) -> Result<String, String> {
    let Some(text) = value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()) else {
        return Err(format!("{place}: {name} must be text, such as \"{example}\""));
    };
    if text.chars().count() > limit {
        return Err(format!("{place}: {name} is over {limit} characters"));
    }
    Ok(text.to_string())
}

fn shape(
    name: &str,
    kind: Kind,
    title: &str,
    status: Option<Status>,
    items: Option<Vec<Entry>>,
) -> Result<(Option<Status>, Vec<Entry>), String> {
    match (kind, status, items) {
        (Kind::Widget, None, _) => Err("a widget needs tone and parts: the value it shows".into()),
        (Kind::Widget, Some(_), Some(_)) => {
            Err("a widget shows one value and has no items; use kind \"own\" or \"activity\" for items".into())
        }
        (Kind::Widget, Some(status), None) => Ok((Some(status), Vec::new())),
        (Kind::Own, None, _) => Err("an own island needs tone and parts: what it shows while no item is live".into()),
        (Kind::Own, Some(status), items) => Ok((Some(status), items.unwrap_or_default())),
        (Kind::Activity, Some(_), Some(_)) => Err("an activity sends one status or a list of items, not both".into()),
        (Kind::Activity, None, None) => Err("an activity needs tone and parts, or items".into()),
        (Kind::Activity, None, Some(items)) => Ok((None, items)),
        (Kind::Activity, Some(status), None) => {
            let row = headline(&status).unwrap_or(title).to_string();
            let entry = Entry { key: name.to_string(), name: row, status, activity: None, action: Action::None, ended: None };
            Ok((None, vec![entry]))
        }
    }
}

fn headline(status: &Status) -> Option<&str> {
    status.parts.iter().find_map(|part| match part {
        Part::Title(text) => Some(text.as_str()),
        _ => None,
    })
}

pub(crate) fn known(map: &Map<String, Value>, fields: &[&str], place: &str) -> Result<(), String> {
    let Some(field) = map.keys().find(|key| !fields.contains(&key.as_str())) else {
        return Ok(());
    };
    Err(format!("{place}: unknown field \"{field}\"; fields are {}", fields.join(", ")))
}

fn kind(value: Option<&Value>) -> Result<Kind, String> {
    match value.and_then(Value::as_str) {
        Some("activity") => Ok(Kind::Activity),
        Some("own") => Ok(Kind::Own),
        Some("widget") => Ok(Kind::Widget),
        _ => {
            Err("kind must be \"activity\" (a task with a start and an end), \"own\" (can need the user) or \"widget\" (a calm value)"
                .into())
        }
    }
}

fn title(value: Option<&Value>) -> Result<String, String> {
    match value.and_then(Value::as_str) {
        Some(text) if !text.trim().is_empty() => Ok(text.to_string()),
        _ => Err("title must name the island, such as \"Blender\"".into()),
    }
}

pub(crate) fn app(value: Option<&Value>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let problem = || "app must name the program the island belongs to, such as \"blender.exe\"".to_string();
    let name = value.as_str().ok_or_else(problem)?.to_lowercase();
    if !name.ends_with(".exe") {
        return Err(problem());
    }
    if name.len() > APP_LIMIT {
        return Err(problem());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        return Err(problem());
    }
    Ok(Some(name))
}

pub(crate) fn accent(value: Option<&Value>) -> Result<Rgba, String> {
    let Some(value) = value else {
        return Ok(WHITE);
    };
    let problem = || "accent must be a colour such as \"#e87d0d\"".to_string();
    let hex = value.as_str().and_then(|text| text.strip_prefix('#')).ok_or_else(problem)?;
    if hex.len() != 6 {
        return Err(problem());
    }
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(problem());
    }
    let rgb = u32::from_str_radix(hex, 16).map_err(|_| problem())?;
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Ok(Rgba(channel(16), channel(8), channel(0), 1.0))
}

pub(crate) fn icon(value: Option<&Value>) -> Result<Option<Arc<Icon>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let problem = || "icon must be an SVG path, such as \"M12 2L22 22H2Z\", or {\"path\": \"M12 2...\", \"rule\": \"evenodd\"}".to_string();
    let (path, rule) = match value {
        Value::String(path) => (path.as_str(), Rule::NonZero),
        Value::Object(map) => {
            known(map, &ICON_FIELDS, "the icon")?;
            let path = map.get("path").and_then(Value::as_str).ok_or_else(problem)?;
            (path, rule(map.get("rule"))?)
        }
        _ => return Err(problem()),
    };
    let icon = Icon::parse(path, rule).map_err(|error| format!("icon: {error}"))?;
    Ok(Some(Arc::new(icon)))
}

fn rule(value: Option<&Value>) -> Result<Rule, String> {
    let Some(value) = value else {
        return Ok(Rule::NonZero);
    };
    match value.as_str() {
        Some("nonzero") => Ok(Rule::NonZero),
        Some("evenodd") => Ok(Rule::EvenOdd),
        _ => Err("the icon: rule must be \"nonzero\" (the default) or \"evenodd\", as the SVG's fill-rule says".into()),
    }
}

fn entries(value: Option<&Value>, kind: Kind, look: &Look) -> Result<Option<Vec<Entry>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let Some(list) = value.as_array() else {
        return Err("items must be a list of objects".into());
    };
    if list.len() > ITEM_LIMIT {
        return Err(format!("{} items; an island holds at most {ITEM_LIMIT}", list.len()));
    }
    let mut out: Vec<Entry> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let entry = entry(index, value, kind, look)?;
        if out.iter().any(|other| other.key == entry.key) {
            return Err(format!("item {}: key \"{}\" is used twice; keys must be unique", index + 1, entry.key));
        }
        out.push(entry);
    }
    Ok(Some(out))
}

fn entry(index: usize, value: &Value, kind: Kind, look: &Look) -> Result<Entry, String> {
    let place = format!("item {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key, name, tone and parts"));
    };
    known(map, &ITEM_FIELDS, &place)?;
    let key = token(map.get("key"), &place, "key", "shot-12")?;
    let place = format!("{place} ({key})");
    let Some(name) = map.get("name").and_then(Value::as_str) else {
        return Err(format!("{place}: name must be the row's name on the card, such as \"Shot 12\""));
    };
    let activity = match map.get("activity") {
        Some(value) => Some(value.as_str().ok_or_else(|| format!("{place}: activity must be text"))?.to_string()),
        None => None,
    };
    let status = status(map, kind, look, &place)?;
    let action = action(map, &place)?;
    Ok(Entry { key, name: name.to_string(), status, activity, action, ended: None })
}

fn token(value: Option<&Value>, place: &str, name: &str, example: &str) -> Result<String, String> {
    let Some(token) = value.and_then(Value::as_str) else {
        return Err(format!("{place}: {name} must be text, such as \"{example}\""));
    };
    if token.is_empty() {
        return Err(format!("{place}: {name} is empty"));
    }
    if token.chars().count() > KEY_LIMIT {
        return Err(format!("{place}: {name} is over {KEY_LIMIT} characters"));
    }
    if !token.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
        return Err(format!("{place}: {name} \"{token}\" may use only letters, digits, - _ and ."));
    }
    Ok(token.to_string())
}

fn declared(value: Option<&Value>) -> Result<Vec<(Field, Value)>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = value.as_array() else {
        return Err("fields must be a list, such as [{\"key\": \"notify\", \"label\": \"Notify me\", \"kind\": \"toggle\"}]".into());
    };
    if list.len() > FIELD_LIMIT {
        return Err(format!("{} fields; an island has at most {FIELD_LIMIT}", list.len()));
    }
    let mut out: Vec<(Field, Value)> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let (field, default) = setting(index, value)?;
        if out.iter().any(|(other, _)| other.key == field.key) {
            return Err(format!("field {}: key \"{}\" is used twice; keys must be unique", index + 1, field.key));
        }
        out.push((field, default));
    }
    Ok(out)
}
fn setting(index: usize, value: &Value) -> Result<(Field, Value), String> {
    let place = format!("field {}", index + 1);
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with key, label and kind"));
    };
    let key = token(map.get("key"), &place, "key", "notify")?;
    let place = format!("{place} ({key})");
    let name = map.get("kind").and_then(Value::as_str).unwrap_or_default();
    let allowed: &[&str] = match name {
        "toggle" => &TOGGLE_FIELDS,
        "pick" => &PICK_FIELDS,
        "link" | "links" => &LINK_FIELDS,
        _ => {
            let kinds = "\"toggle\" (on or off), \"pick\" (from its choices), \"link\" (a web link) or \"links\" (a list of web links)";
            return Err(format!("{place}: kind must be {kinds}"));
        }
    };
    known(map, allowed, &place)?;
    let label = label(map.get("label"), &place, "label")?;
    let description = optional_text(map.get("description"), &place, "description", DESC_LIMIT)?;
    let kind = match name {
        "pick" => pick(map, &place)?,
        "link" => FieldKind::Link { help: optional_text(map.get("help"), &place, "help", DESC_LIMIT)? },
        "links" => FieldKind::Links { help: optional_text(map.get("help"), &place, "help", DESC_LIMIT)?, names: Vec::new() },
        _ => FieldKind::Toggle,
    };
    let field = Field { key, label, description, kind };
    let default = match map.get("default") {
        Some(value) => field.check(value).map_err(|error| format!("{place}: default: {error}"))?,
        None => blank(&field.kind),
    };
    Ok((field, default))
}

fn pick(map: &Map<String, Value>, place: &str) -> Result<FieldKind, String> {
    let many = match map.get("many") {
        Some(value) => value.as_bool().ok_or_else(|| format!("{place}: many must be true or false"))?,
        None => false,
    };
    let Some(list) = map.get("choices").and_then(Value::as_array) else {
        return Err(format!("{place}: choices must be a list, such as [{{\"value\": \"draft\", \"label\": \"Draft\"}}]"));
    };
    if list.is_empty() {
        return Err(format!("{place}: a pick needs at least one choice"));
    }
    if list.len() > CHOICE_LIMIT {
        return Err(format!("{place}: {} choices; a pick has at most {CHOICE_LIMIT}", list.len()));
    }
    let mut choices: Vec<Choice> = Vec::new();
    for (index, value) in list.iter().enumerate() {
        let choice = choice(value, &format!("{place}, choice {}", index + 1))?;
        if choices.iter().any(|other| other.value == choice.value) {
            return Err(format!("{place}: choice \"{}\" is listed twice", choice.value));
        }
        choices.push(choice);
    }
    Ok(FieldKind::Pick { choices, many })
}

fn choice(value: &Value, place: &str) -> Result<Choice, String> {
    let Some(map) = value.as_object() else {
        return Err(format!("{place} must be an object with value and label"));
    };
    known(map, &CHOICE_FIELDS, place)?;
    let value = token(map.get("value"), place, "value", "draft")?;
    let group = match map.get("group") {
        Some(_) => label(map.get("group"), place, "group")?,
        None => String::new(),
    };
    let label = label(map.get("label"), place, "label")?;
    Ok(Choice { value, label, group })
}

fn optional_text(value: Option<&Value>, place: &str, name: &str, limit: usize) -> Result<String, String> {
    let Some(value) = value else {
        return Ok(String::new());
    };
    let Some(text) = value.as_str().map(str::trim) else {
        return Err(format!("{place}: {name} must be text"));
    };
    if text.chars().count() > limit {
        return Err(format!("{place}: {name} is over {limit} characters"));
    }
    Ok(text.to_string())
}

fn label(value: Option<&Value>, place: &str, name: &str) -> Result<String, String> {
    let Some(text) = value.and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()) else {
        return Err(format!("{place}: {name} must be the text the gear panel shows"));
    };
    if text.chars().count() > LABEL_LIMIT {
        return Err(format!("{place}: {name} is over {LABEL_LIMIT} characters"));
    }
    Ok(text.to_string())
}

fn blank(kind: &FieldKind) -> Value {
    match kind {
        FieldKind::Toggle => json!(false),
        FieldKind::Pick { choices, many: false } => choices.first().map_or(Value::Null, |choice| json!(choice.value)),
        FieldKind::Pick { many: true, .. } => json!([]),
        FieldKind::Link { .. } => Value::Null,
        FieldKind::Links { .. } => json!([]),
    }
}

fn action(map: &Map<String, Value>, place: &str) -> Result<Action, String> {
    match (map.get("open"), map.get("focus")) {
        (Some(_), Some(_)) => Err(format!("{place}: give open or focus, not both")),
        (Some(value), None) => link(value).map(Action::Open).map_err(|error| format!("{place}: {error}")),
        (None, Some(value)) => value
            .as_u64()
            .and_then(|pid| u32::try_from(pid).ok())
            .filter(|pid| *pid > 0)
            .map(Action::Focus)
            .ok_or_else(|| format!("{place}: focus takes a process id, such as 4242")),
        (None, None) => Ok(Action::None),
    }
}

pub(crate) fn link(value: &Value) -> Result<String, String> {
    let rule = "open takes a web link that starts with https:// or http://; the dock never opens a file or a program";
    let Some(text) = value.as_str() else {
        return Err(rule.into());
    };
    let Some((scheme, _)) = text.split_once("://") else {
        return Err(rule.into());
    };
    if !matches!(scheme.to_ascii_lowercase().as_str(), "https" | "http") {
        return Err(rule.into());
    }
    Ok(text.to_string())
}

fn status(map: &Map<String, Value>, kind: Kind, look: &Look, place: &str) -> Result<Status, String> {
    let tone = tone(map.get("tone"), place)?;
    allowed(kind, tone).map_err(|error| format!("{place}: {error}"))?;
    let parts = parts(map.get("parts"), look, place)?;
    rules(&parts, tone).map_err(|error| format!("{place}: {error}"))?;
    Ok(Status::new(tone, parts))
}

fn tone(value: Option<&Value>, place: &str) -> Result<Tone, String> {
    let Some(value) = value else {
        return Ok(Tone::Calm);
    };
    match value.as_str() {
        Some("calm") => Ok(Tone::Calm),
        Some("attention") => Ok(Tone::Attention),
        Some("success") => Ok(Tone::Success),
        Some("alert") => Ok(Tone::Alert),
        _ => Err(format!("{place}: tone must be \"calm\", \"attention\", \"success\" or \"alert\"")),
    }
}

fn allowed(kind: Kind, tone: Tone) -> Result<(), String> {
    match (kind, tone) {
        (_, Tone::Calm) => Ok(()),
        (Kind::Widget, _) => Err("a widget is always calm; a price or a KPI moving stays calm too".into()),
        (Kind::Activity, Tone::Attention) => Err("attention means the user must act, and an activity cannot ask; use kind \"own\"".into()),
        _ => Ok(()),
    }
}

fn parts(value: Option<&Value>, look: &Look, place: &str) -> Result<Vec<Part>, String> {
    let Some(list) = value.and_then(Value::as_array) else {
        return Err(format!("{place}: parts must be a list, such as [[\"progress\", 0.4], [\"title\", \"Shot 12\"]]"));
    };
    list.iter()
        .enumerate()
        .map(|(index, value)| part(value, look).map_err(|error| format!("{place}, part {}: {error}", index + 1)))
        .collect()
}

fn part(value: &Value, look: &Look) -> Result<Part, String> {
    let Some(name) = value.get(0).and_then(Value::as_str) else {
        return Err("a part looks like [\"title\", \"Shot 12\"]".into());
    };
    let count = value.as_array().map_or(0, Vec::len);
    if count > 2 && name == "glyph" {
        return Err("\"glyph\" takes one value; the glyph colour is the island's accent".into());
    }
    if count > 2 {
        return Err(format!("\"{name}\" takes one value, and this part has {}: join the text into one string", count - 1));
    }
    let argument = value.get(1);
    match name {
        "glyph" => glyph(argument, look).map(|glyph| Part::Glyph(glyph, look.accent)),
        "usage" => meter(argument, name).map(Part::Usage),
        "progress" => meter(argument, name).map(Part::Progress),
        "title" => text(argument, name).map(Part::Title),
        "detail" => text(argument, name).map(Part::Detail),
        "beacon" => Ok(Part::Beacon),
        "divider" => Ok(Part::Divider),
        _ => Err(format!("unknown part \"{name}\"; parts are glyph, usage, progress, title, detail, beacon and divider")),
    }
}

fn glyph(value: Option<&Value>, look: &Look) -> Result<Glyph, String> {
    match value.and_then(Value::as_str) {
        Some("icon") if look.icon.is_some() => Ok(look.glyph()),
        Some("icon") => Err("glyph \"icon\" draws the island's own icon, and this island has none; add \"icon\" with an SVG path beside \"title\"".into()),
        Some("spark") => Ok(Glyph::Spark),
        Some("star") => Ok(Glyph::Star),
        Some("check") => Ok(Glyph::Check),
        Some("clock") => Ok(Glyph::Clock),
        Some("calendar") => Ok(Glyph::Calendar),
        Some("chart") => Ok(Glyph::Chart),
        Some("music") => Ok(Glyph::Music),
        Some("mic") => Ok(Glyph::Mic),
        Some("cpu") => Ok(Glyph::Cpu),
        _ => Err("glyph must be \"spark\", \"star\", \"check\", \"clock\", \"calendar\", \"chart\", \"music\", \"mic\" or \"cpu\" from the dock's icon set, or \"icon\" for the island's own icon".into()),
    }
}

fn meter(value: Option<&Value>, name: &str) -> Result<f32, String> {
    match value.and_then(Value::as_f64) {
        Some(fraction) if (0.0..=1.0).contains(&fraction) => Ok(fraction as f32),
        _ => Err(format!("{name} takes a fraction from 0 to 1, such as 0.4 for 40%")),
    }
}

fn text(value: Option<&Value>, name: &str) -> Result<String, String> {
    value.and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("{name} takes text"))
}

fn rules(parts: &[Part], tone: Tone) -> Result<(), String> {
    let Some(first) = parts.first() else {
        return Err("parts is empty; the first part must be a glyph, usage or progress".into());
    };
    if !matches!(first, Part::Glyph(..) | Part::Usage(_) | Part::Progress(_)) {
        return Err("the first part must be a glyph, usage or progress, because the smallest island shows only that part".into());
    }
    if parts[1..].iter().any(|part| matches!(part, Part::Glyph(..))) {
        return Err("a glyph may only be the first part".into());
    }
    let segments: Vec<&[Part]> = parts.split(|part| *part == Part::Divider).collect();
    if segments.len() > MAX_SEGMENTS {
        return Err(format!("{} dividers; a status has at most {}", segments.len() - 1, MAX_SEGMENTS - 1));
    }
    for segment in segments {
        segment_rules(segment)?;
    }
    if tone == Tone::Attention {
        return Ok(());
    }
    if parts.iter().any(|part| matches!(part, Part::Beacon)) {
        return Err("a beacon is only for an attention status".into());
    }
    Ok(())
}

fn segment_rules(parts: &[Part]) -> Result<(), String> {
    if parts.is_empty() {
        return Err("a divider needs parts on both sides".into());
    }
    if parts.len() > PART_LIMIT {
        return Err(format!("{} parts; a status has at most four, or four between dividers", parts.len()));
    }
    if count(parts, |part| matches!(part, Part::Usage(_) | Part::Progress(_))) > 1 {
        return Err("at most one meter: usage or progress, not both".into());
    }
    if count(parts, |part| matches!(part, Part::Title(_))) > 1 {
        return Err("at most one title".into());
    }
    if count(parts, |part| matches!(part, Part::Detail(_))) > 1 {
        return Err("at most one detail".into());
    }
    Ok(())
}

fn count(parts: &[Part], test: impl Fn(&Part) -> bool) -> usize {
    parts.iter().filter(|part| test(part)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox;

    fn render(tone: &str, fraction: f64, detail: &str) -> Value {
        json!({
            "kind": "activity",
            "title": "Blender",
            "accent": "#e87d0d",
            "tone": tone,
            "parts": [["glyph", "spark"], ["progress", fraction], ["title", "Shot 12"], ["detail", detail]],
        })
    }

    fn refusal(value: Value) -> String {
        match read("render", &value) {
            Ok(_) => panic!("accepted {value}"),
            Err(error) => error,
        }
    }

    fn island(value: Value, now: Instant) -> Custom {
        let mut island = Custom::named("render").unwrap();
        island.take("", value.to_string().as_bytes(), now).unwrap();
        island
    }

    fn push(sources: &mut Vec<Box<dyn Integration>>, path: &str, value: Value) -> String {
        let (reply, answer) = inbox::reply();
        deliver(sources, path, value.to_string().as_bytes(), reply, Instant::now());
        answer.recv().unwrap()
    }

    #[test]
    fn an_activity_status_is_one_running_item() {
        let now = Instant::now();
        let items = island(render("calm", 0.4, "40%"), now).items(now);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].key, "render");
        assert_eq!(items[0].name, "Shot 12");
        assert!(items[0].busy);
        assert_eq!(items[0].rank(), 3);
        assert_eq!(items[0].status.parts[1], Part::Progress(0.4));
    }

    #[test]
    fn success_holds_eight_seconds_then_stays_calm_until_half_an_hour() {
        let start = Instant::now();
        let mut island = island(render("calm", 0.4, "40%"), start);
        island.take("", render("success", 1.0, "done").to_string().as_bytes(), start).unwrap();
        assert_eq!(island.items(start)[0].status.tone, Tone::Success);
        assert_eq!(island.wake(start), Some(LIT));
        let later = start + LIT;
        assert_eq!(island.items(later)[0].status.tone, Tone::Calm);
        assert!(!island.items(later)[0].busy);
        assert_eq!(island.wake(later), Some(KEEP - LIT));
        assert!(!island.gone(later));
        assert!(island.items(start + KEEP).is_empty());
        assert!(island.gone(start + KEEP));
    }

    #[test]
    fn a_repeated_success_keeps_its_first_time() {
        let start = Instant::now();
        let mut island = island(render("success", 1.0, "done"), start);
        island.take("", render("success", 1.0, "done").to_string().as_bytes(), start + LIT).unwrap();
        assert_eq!(island.items(start + LIT)[0].status.tone, Tone::Calm);
    }

    #[test]
    fn opening_a_finished_item_removes_it() {
        let now = Instant::now();
        let mut island = island(render("success", 1.0, "done"), now);
        island.open("render", now);
        assert!(island.gone(now));
    }

    #[test]
    fn a_success_leaves_once_the_card_has_shown_it() {
        let now = Instant::now();
        let mut island = island(render("calm", 0.4, "40%"), now);
        island.seen("render", now);
        assert_eq!(island.items(now).len(), 1, "seeing a running item keeps it");
        island.take("", render("alert", 0.4, "failed").to_string().as_bytes(), now).unwrap();
        island.seen("render", now);
        assert_eq!(island.items(now).len(), 1, "a failure waits until it is opened");
        island.take("", render("success", 1.0, "done").to_string().as_bytes(), now).unwrap();
        island.seen("render", now);
        assert!(island.gone(now));
    }

    #[test]
    fn clear_empties_the_island() {
        let now = Instant::now();
        let mut island = island(render("calm", 0.4, "40%"), now);
        island.take("clear", b"", now).unwrap();
        assert!(island.gone(now));
    }

    #[test]
    fn items_carry_their_name_activity_and_link() {
        let now = Instant::now();
        let value = json!({
            "kind": "activity",
            "title": "Renders",
            "items": [{
                "key": "shot-12",
                "name": "Shot 12",
                "activity": "Frame 96 of 240",
                "open": "https://example.com/renders",
                "parts": [["progress", 0.4], ["title", "Shot 12"]],
            }],
        });
        let mut island = island(value, now);
        let items = island.items(now);
        assert_eq!(items[0].activity.as_deref(), Some("Frame 96 of 240"));
        assert_eq!(island.open("shot-12", now), Action::Open("https://example.com/renders".into()));
    }

    #[test]
    fn a_widget_rests_on_its_status() {
        let now = Instant::now();
        let value = json!({ "kind": "widget", "title": "Sales", "parts": [["glyph", "spark"], ["title", "R$ 4.210"]] });
        let island = island(value, now);
        assert!(island.items(now).is_empty());
        assert!(!island.gone(now));
        assert_eq!(island.idle(now).parts[1], Part::Title("R$ 4.210".into()));
        let sections = island.sections(now);
        let [Section::Notes(lines)] = &sections[..] else { panic!("a widget without a card should show its value") };
        assert_eq!(lines[0].text, "R$ 4.210");
        assert!(lines[0].key.is_empty());
    }

    #[test]
    fn an_island_s_own_icon_is_its_glyph_and_what_it_rests_on() {
        let now = Instant::now();
        let value = json!({
            "kind": "activity",
            "title": "Renders",
            "icon": { "path": "M0 0h4v4h-4zM1 1h2v2h-2z", "rule": "evenodd" },
            "items": [{ "key": "shot-12", "name": "Shot 12", "parts": [["glyph", "icon"], ["title", "Shot 12"]] }],
        });
        let island = island(value, now);
        let Part::Glyph(Glyph::Icon(shown), _) = &island.items(now)[0].status.parts[0] else {
            panic!("the item shows no icon");
        };
        assert_eq!(shown.rule, Rule::EvenOdd);
        assert_eq!(shown.figures.len(), 2);
        assert_eq!(island.idle(now).parts[0], Part::Glyph(Glyph::Icon(shown.clone()), WHITE));
    }

    #[test]
    fn the_rules_refuse_with_plain_words() {
        let cases = [
            (
                json!({ "kind": "activity", "title": "a", "parts": [["progress", 0.4], ["title", "a"], ["detail", "b"], ["beacon"], ["title", "c"]] }),
                "at most four",
            ),
            (json!({ "kind": "activity", "title": "a", "parts": [["title", "a"]] }), "first part must be"),
            (json!({ "kind": "activity", "title": "a", "parts": [["progress", 0.4], ["glyph", "spark"]] }), "glyph may only be the first"),
            (json!({ "kind": "activity", "title": "a", "parts": [["progress", 0.4], ["usage", 0.5]] }), "one meter"),
            (json!({ "kind": "activity", "title": "a", "parts": [["progress", 0.4], ["title", "a"], ["title", "b"]] }), "one title"),
            (json!({ "kind": "activity", "title": "a", "parts": [["progress", 40]] }), "0.4 for 40%"),
            (json!({ "kind": "own", "title": "a", "parts": [["glyph", "spark"], ["beacon"]] }), "beacon is only"),
            (json!({ "kind": "activity", "title": "a", "tone": "attention", "parts": [["glyph", "spark"]] }), "use kind \"own\""),
            (json!({ "kind": "widget", "title": "a", "tone": "success", "parts": [["glyph", "spark"]] }), "always calm"),
            (json!({ "kind": "activity", "title": "a", "parts": [["glyph", "film"]] }), "\"spark\", \"star\", \"check\""),
            (json!({ "kind": "activity", "title": "a", "parts": [["glyph", "spark", "#ffffff"]] }), "glyph colour is the island's accent"),
            (
                json!({ "kind": "activity", "title": "a", "parts": [["glyph", "spark"], ["title", "blog", " slow"]] }),
                "\"title\" takes one value, and this part has 2: join the text into one string",
            ),
            (json!({ "kind": "activity", "title": "a", "parts": [["glyph", "icon"]] }), "this island has none"),
            (json!({ "kind": "activity", "title": "a", "icon": 4, "parts": [["glyph", "icon"]] }), "icon must be an SVG path"),
            (
                json!({ "kind": "activity", "title": "a", "icon": "L2 2z", "parts": [["glyph", "icon"]] }),
                "icon: the path must start with M",
            ),
            (
                json!({ "kind": "activity", "title": "a", "icon": { "d": "M0 0h4v4z" }, "parts": [["glyph", "icon"]] }),
                "the icon: unknown field \"d\"",
            ),
            (
                json!({ "kind": "activity", "title": "a", "icon": { "path": "M0 0h4v4z", "rule": "odd" }, "parts": [["glyph", "icon"]] }),
                "rule must be",
            ),
            (json!({ "kind": "activity", "title": "a", "parts": [["ring", 0.4]] }), "unknown part"),
            (
                json!({ "kind": "widget", "title": "a", "parts": [["glyph", "clock"], ["divider"], ["divider"], ["title", "b"]] }),
                "both sides",
            ),
            (
                json!({ "kind": "widget", "title": "a", "parts": [["glyph", "clock"], ["divider"], ["glyph", "chart"]] }),
                "glyph may only be the first",
            ),
            (
                json!({ "kind": "widget", "title": "a", "parts": [["glyph", "clock"], ["title", "a"], ["detail", "b"], ["title", "c"], ["divider"], ["title", "d"]] }),
                "one title",
            ),
            (
                json!({ "kind": "widget", "title": "a", "parts": [["glyph", "clock"], ["divider"], ["title", "1"], ["divider"], ["title", "2"], ["divider"], ["title", "3"], ["divider"], ["title", "4"], ["divider"], ["title", "5"], ["divider"], ["title", "6"]] }),
                "at most 5",
            ),
            (json!({ "kind": "activity", "title": "a", "progress": 0.4 }), "unknown field \"progress\""),
            (json!({ "kind": "bar", "title": "a" }), "kind must be"),
            (json!({ "kind": "activity", "parts": [["glyph", "spark"]] }), "title must"),
            (json!({ "kind": "activity", "title": "a", "accent": "orange", "parts": [["glyph", "spark"]] }), "accent must"),
            (json!({ "kind": "activity", "title": "a" }), "needs tone and parts, or items"),
            (json!({ "kind": "widget", "title": "a", "parts": [["glyph", "spark"]], "items": [] }), "no items"),
            (json!({ "kind": "own", "title": "a", "items": [] }), "own island needs"),
            (
                json!({ "kind": "widget", "title": "a", "fresh_for": "90", "parts": [["glyph", "spark"]] }),
                "fresh_for is how many minutes the value stays true, a number from 0.1 to 10080 (a week), such as 90",
            ),
            (json!({ "kind": "widget", "title": "a", "fresh_for": 0, "parts": [["glyph", "spark"]] }), "fresh_for is how many minutes"),
            (json!({ "kind": "widget", "title": "a", "fresh_for": -30, "parts": [["glyph", "spark"]] }), "fresh_for is how many minutes"),
            (json!({ "kind": "widget", "title": "a", "fresh_for": 20000, "parts": [["glyph", "spark"]] }), "10080 (a week)"),
            (json!({ "kind": "widget", "title": "a", "fresh": 90, "parts": [["glyph", "spark"]] }), "unknown field \"fresh\""),
            (
                json!({ "kind": "own", "title": "a", "show_for": true, "parts": [["glyph", "spark"]] }),
                "show_for is how many minutes the marble stays on the dock after each update, a number from 0.1 to 10080 (a week), such as 10",
            ),
            (
                json!({ "kind": "own", "title": "a", "show_for": "10", "parts": [["glyph", "spark"]] }),
                "show_for is a number of minutes, such as 10, or \"seen\" to keep the marble on the dock until its card has been opened; \"10\" is neither",
            ),
            (
                json!({ "kind": "own", "title": "a", "show_for": "seen", "parts": [["glyph", "spark"]] }),
                "so give the card something to show: items, tiles, agenda, hero, phases, checklist, callout, bars, strip, meters, notes or pages",
            ),
            (json!({ "kind": "own", "title": "a", "show_for": 0.05, "parts": [["glyph", "spark"]] }), "show_for is how many minutes"),
            (json!({ "kind": "own", "title": "a", "show_for": 10081, "parts": [["glyph", "spark"]] }), "10080 (a week)"),
            (json!({ "kind": "own", "title": "a", "show": 10, "parts": [["glyph", "spark"]] }), "unknown field \"show\""),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    fn uptime(text: &str) -> Value {
        json!({
            "kind": "widget",
            "title": "Uptime",
            "fresh_for": 90,
            "parts": [["glyph", "chart"], ["title", text]],
            "tiles": [{ "key": "shop", "label": "shop.example.com", "value": "Up" }],
        })
    }

    #[test]
    fn a_value_goes_old_after_fresh_for_and_the_next_write_brings_it_back() {
        let start = Instant::now();
        let span = Duration::from_secs(90 * 60);
        let mut island = island(uptime("All 3 up"), start);
        assert_eq!(island.wake(start), Some(span), "the dock wakes once, when the value goes old");
        assert!(!island.idle(start).is_old(0));
        assert_eq!(island.sections(start).len(), 1);

        let late = start + span;
        assert!(island.idle(late).is_old(0));
        assert_eq!(island.idle(late).tone, Tone::Calm, "an old widget stays calm");
        assert_eq!(island.wake(late), None, "an old value has nothing left to wake for");
        let sections = island.sections(late);
        let [Section::Tiles(_), Section::Notes(notes)] = &sections[..] else {
            panic!("the card says the value is old under its tiles: {sections:?}");
        };
        assert!(notes[0].text.starts_with("Not updated since "), "{}", notes[0].text);

        assert!(island.take("", b"{}", late).is_err());
        assert!(island.idle(late).is_old(0), "a refused write leaves the value old");
        post(&mut island, uptime("All 3 up"));
        assert!(!island.idle(late).is_old(0), "the next accepted write brings it back");
        let mut promise_dropped = uptime("All 3 up");
        promise_dropped.as_object_mut().unwrap().remove("fresh_for");
        post(&mut island, promise_dropped);
        assert_eq!(island.wake(Instant::now() + span * 2), None);
        assert!(!island.idle(Instant::now() + span * 2).is_old(0));
    }

    #[test]
    fn a_package_file_s_age_counts_against_its_fresh_for() {
        let now = Instant::now();
        let mut job = render("calm", 0.4, "40%");
        job["fresh_for"] = json!(0.5);
        assert!(island(job, now).items(now + Duration::from_secs(30))[0].status.is_old(0), "an activity's rows go old too");
        let mut widget = island(uptime("All 3 up"), now);
        widget.backdate(Duration::from_secs(60 * 60), now);
        assert_eq!(widget.wake(now), Some(Duration::from_secs(30 * 60)));
        widget.backdate(Duration::from_secs(5 * 60 * 60), now);
        assert!(widget.idle(now).is_old(0), "a file older than its promise is old as soon as it loads");
    }

    #[test]
    fn a_marble_with_show_for_rests_after_it_and_each_write_shows_it_again() {
        let start = Instant::now();
        let span = Duration::from_secs(10 * 60);
        let mut visitors = json!({ "kind": "own", "title": "Visitors", "parts": [["glyph", "chart"], ["title", "37 now"]] });
        let always = island(visitors.clone(), start);
        assert!(!always.rests(), "without show_for a marble never rests");
        assert!(!always.away(start + span * 100));
        visitors["show_for"] = json!(10);
        let mut island = island(visitors.clone(), start);
        assert!(island.rests());
        assert!(!island.away(start + span - Duration::from_secs(1)));
        assert!(island.away(start + span));
        assert_eq!(island.wake(start), Some(span), "the dock wakes once, when it is time to leave");
        assert_eq!(island.wake(start + span), None, "a resting marble has nothing to wake for");
        assert!(!island.gone(start + span), "it rests, it does not leave for good");

        let later = Instant::now();
        post(&mut island, visitors);
        assert!(!island.away(later + span - Duration::from_secs(1)), "the next write shows it again");
        island.backdate(Duration::from_secs(60 * 60), later);
        assert!(island.away(later), "a package file written an hour ago loads resting");
        island.take("clear", b"", later).unwrap();
        assert!(!island.away(later));
    }

    fn signups() -> Value {
        json!({ "kind": "own", "title": "Sign-ups", "show_for": "seen",
                "parts": [["glyph", "star"], ["title", "New sign-up"]],
                "items": [{ "key": "ana", "name": "ana@example.com", "parts": [["glyph", "star"], ["title", "ana"]] }] })
    }

    #[test]
    fn a_marble_shown_until_seen_rests_once_its_card_has_shown_it_and_each_write_shows_it_again() {
        let now = Instant::now();
        let mut island = island(signups(), now);
        assert!(island.rests(), "it offers \"Keep between updates\"");
        assert!(!island.away(now + Duration::from_secs(7 * 24 * 60 * 60)), "unseen, it stays however long it takes");
        assert_eq!(island.wake(now), None, "nothing to wake for: the user ends it");
        assert_eq!(island.save(now), Value::Null, "nothing to remember before it is seen");

        island.seen("ana", now);
        assert!(!island.away(now), "seen, it stays a while in case the user looks again");
        assert_eq!(island.wake(now), Some(LINGER), "the dock wakes to let it go");
        let again = now + LINGER / 2;
        island.seen("ana", again);
        assert!(!island.away(now + LINGER), "another look starts the wait over");
        assert!(island.away(again + LINGER), "after a while without a look, it rests");
        assert!(!island.gone(again + LINGER), "it rests, it does not leave for good");
        assert_eq!(island.items(now).len(), 1, "its rows stay for the next time it comes back");

        post(&mut island, signups());
        assert!(!island.away(again + LINGER), "the next write shows it again");
    }

    #[test]
    fn a_seen_package_stays_away_after_a_restart_until_its_next_write() {
        let now = Instant::now();
        let hour = Duration::from_secs(60 * 60);
        let mut before = island(signups(), now);
        before.backdate(hour, now);
        before.seen("ana", now);
        let saved = before.save(now);

        let mut again = island(signups(), now);
        again.backdate(hour, now);
        again.restore(&saved, now);
        assert!(again.away(now), "the write the user saw stays away after a restart");

        let mut newer = island(signups(), now);
        newer.backdate(Duration::from_secs(60), now);
        newer.restore(&saved, now);
        assert!(!newer.away(now), "a newer write shows even though an older one was seen");
    }

    #[test]
    fn item_rules_name_the_item() {
        let item = |extra: Value| {
            let mut entry = json!({ "key": "shot-12", "name": "Shot 12", "parts": [["progress", 0.4]] });
            entry.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            json!({ "kind": "activity", "title": "a", "items": [entry] })
        };
        assert!(refusal(item(json!({ "open": "C:/Windows/notepad.exe" }))).contains("item 1 (shot-12): open takes a web link"));
        assert!(refusal(item(json!({ "open": "file:///C:/x" }))).contains("never opens a file"));
        assert!(refusal(item(json!({ "open": "https://a.b", "focus": 4 }))).contains("not both"));
        assert!(refusal(item(json!({ "focus": -1 }))).contains("process id"));
        assert!(refusal(item(json!({ "key": "shot 12" }))).contains("may use only"));
        let twice = json!({ "kind": "activity", "title": "a", "items": [
            { "key": "a", "name": "A", "parts": [["progress", 0.1]] },
            { "key": "a", "name": "B", "parts": [["progress", 0.2]] },
        ] });
        assert!(refusal(twice).contains("used twice"));
    }

    fn blender(fields: Value) -> Value {
        json!({
            "kind": "activity",
            "title": "Blender",
            "parts": [["glyph", "spark"], ["progress", 0.4], ["title", "Shot 12"]],
            "fields": fields,
        })
    }

    fn quality(choices: &[&str]) -> Value {
        let list: Vec<Value> = choices.iter().map(|value| json!({ "value": value, "label": value.to_uppercase() })).collect();
        json!({ "key": "quality", "label": "Preview quality", "kind": "pick", "choices": list })
    }

    fn post(island: &mut Custom, value: Value) {
        island.take("", value.to_string().as_bytes(), Instant::now()).unwrap();
    }

    #[test]
    fn declared_fields_start_at_their_defaults() {
        let island = island(
            blender(json!([
                { "key": "notify", "label": "Tell me when a render ends", "kind": "toggle", "default": true },
                quality(&["draft", "final"]),
                { "key": "shots", "label": "Shots", "kind": "pick", "many": true, "choices": [{ "value": "a", "label": "A" }] },
                { "key": "farm", "label": "Render farm link", "kind": "link" },
            ])),
            Instant::now(),
        );
        assert_eq!(island.fields().len(), 4);
        assert_eq!(island.settings(), json!({ "notify": true, "quality": "draft", "shots": [], "farm": null }));
    }

    #[test]
    fn the_user_s_value_outlives_new_posts_until_its_field_changes() {
        let mut island = island(blender(json!([quality(&["draft", "final"])])), Instant::now());
        island.set("quality", &json!("final")).unwrap();
        post(&mut island, blender(json!([quality(&["draft", "final"])])));
        assert_eq!(island.settings()["quality"], "final");
        post(&mut island, blender(json!([quality(&["draft", "best"])])));
        assert_eq!(island.settings()["quality"], "draft");
        post(&mut island, render("calm", 0.5, "50%"));
        assert!(island.fields().is_empty());
        assert_eq!(island.settings(), Value::Null);
    }

    #[test]
    fn a_setting_holds_to_its_field() {
        let fields = json!([quality(&["draft", "final"]), { "key": "farm", "label": "Farm", "kind": "link" }]);
        let mut island = island(blender(fields), Instant::now());
        assert!(island.set("quality", &json!("ultra")).unwrap_err().contains("not one of the choices"));
        assert!(island.set("volume", &json!(1)).unwrap_err().contains("Blender has no setting \"volume\""));
        assert!(island.set("farm", &json!("file:///c:/x")).is_err());
        island.set("farm", &json!("webcal://farm.example/a.ics")).unwrap();
        assert_eq!(island.settings()["farm"], "https://farm.example/a.ics");
    }

    #[test]
    fn the_gear_panel_shows_a_pushed_island_s_fields() {
        let fields = json!([
            { "key": "notify", "label": "Notify", "kind": "toggle" },
            quality(&["draft", "final"]),
            { "key": "farm", "label": "Farm", "kind": "link" },
        ]);
        let island = island(blender(fields), Instant::now());
        let entries: Vec<Value> = crate::menu::island(&island).iter().map(crate::menu::Entry::describe).collect();
        let text = Value::Array(entries).to_string();
        for id in ["set:island/render:notify", "set:island/render:quality:final", "paste:island/render:farm"] {
            assert!(text.contains(id), "{id} is missing from {text}");
        }
    }

    #[test]
    fn field_rules_refuse_with_plain_words() {
        let toggle = |extra: Value| {
            let mut field = json!({ "key": "notify", "label": "Notify", "kind": "toggle" });
            field.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            field
        };
        let pick = |extra: Value| {
            let mut field = json!({ "key": "q", "label": "Q", "kind": "pick", "choices": [{ "value": "a", "label": "A" }] });
            field.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            field
        };
        let nine: Vec<Value> = (0..9).map(|index| json!({ "key": format!("k{index}"), "label": "K", "kind": "toggle" })).collect();
        let crowd: Vec<Value> = (0..41).map(|index| json!({ "value": format!("v{index}"), "label": "V" })).collect();
        let cases = [
            (json!("notify"), "fields must be a list"),
            (Value::Array(nine), "at most 8"),
            (json!([toggle(json!({})), toggle(json!({}))]), "used twice"),
            (json!([toggle(json!({ "kind": "slider" }))]), "kind must be \"toggle\""),
            (json!([toggle(json!({ "choices": [] }))]), "field 1 (notify): unknown field \"choices\""),
            (json!([toggle(json!({ "label": "x".repeat(41) }))]), "over 40 characters"),
            (json!([toggle(json!({ "label": "  " }))]), "label must be the text"),
            (json!([toggle(json!({ "default": "yes" }))]), "default: expected true or false"),
            (json!([toggle(json!({ "key": "turn on" }))]), "may use only"),
            (json!([pick(json!({ "choices": [] }))]), "at least one choice"),
            (json!([pick(json!({ "choices": crowd }))]), "at most 40"),
            (json!([pick(json!({ "choices": [{ "value": "a b", "label": "A" }] }))]), "choice 1: value \"a b\" may use only"),
            (json!([quality(&["draft", "draft"])]), "listed twice"),
            (json!([pick(json!({ "default": "ultra" }))]), "default: \"ultra\" is not one of the choices"),
            (json!([pick(json!({ "many": "yes" }))]), "many must be true or false"),
            (json!([{ "key": "farm", "label": "Farm", "kind": "link", "default": "https://a.example" }]), "unknown field \"default\""),
        ];
        for (fields, words) in cases {
            let error = refusal(blender(fields));
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    fn day(extra: Value) -> Value {
        let mut body = json!({
            "kind": "widget",
            "title": "Shifts",
            "parts": [["glyph", "calendar"], ["title", "Standup"], ["detail", "in 2m"]],
            "agenda": [
                { "key": "standup", "when": "14:00", "name": "Standup", "note": "in 2m", "hot": true,
                  "open": "https://meet.example/abc" },
                { "key": "review", "when": "16:30", "name": "Design review", "note": "Room 4" },
            ],
            "notice": { "key": "standup-1400", "name": "Standup", "chip": "in 2 min", "text": "Meet · 4 people",
                        "open": "https://meet.example/abc" },
        });
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        body
    }

    #[test]
    fn a_widget_shows_its_agenda_and_raises_a_calm_heads_up() {
        let now = Instant::now();
        let mut island = island(day(json!({})), now);
        let Section::Agenda(slots) = &island.sections(now)[0] else {
            panic!("the card shows no agenda");
        };
        assert_eq!(island.sections(now).len(), 1);
        assert_eq!(
            slots[0],
            Slot {
                key: "standup".into(),
                when: "14:00".into(),
                name: "Standup".into(),
                note: "in 2m".into(),
                hot: true,
                clickable: true,
                ..Slot::default()
            }
        );
        assert_eq!(slots[1].note, "Room 4");
        assert!(!slots[1].hot);
        assert!(!slots[1].clickable);
        let notice = island.notice(now).unwrap();
        assert_eq!((notice.chip.as_str(), notice.text.as_str()), ("in 2 min", "Meet · 4 people"));
        assert_eq!(island.idle(now).tone, Tone::Calm);
        assert_eq!(island.open("standup", now), Action::Open("https://meet.example/abc".into()));
        assert_eq!(island.open("standup-1400", now), Action::Open("https://meet.example/abc".into()));
        assert_eq!(island.open("review", now), Action::None);
        assert!(!island.gone(now), "opening a line keeps it");
        let mut later = day(json!({}));
        later.as_object_mut().unwrap().remove("notice");
        post(&mut island, later);
        assert_eq!(island.notice(now), None);
        island.take("clear", b"", now).unwrap();
        assert!(island.sections(now).iter().all(Section::is_empty));
    }

    #[test]
    fn rows_come_before_the_agenda() {
        let now = Instant::now();
        let value = json!({
            "kind": "own", "title": "Shifts", "parts": [["glyph", "spark"]],
            "items": [{ "key": "swap", "name": "Swap request", "parts": [["glyph", "spark"], ["title", "Swap"]] }],
            "agenda": [{ "key": "late", "when": "18:00", "name": "Late shift" }],
        });
        let sections = island(value, now).sections(now);
        assert!(matches!(&sections[..], [Section::Rows(rows), Section::Agenda(slots)] if rows.len() == 1 && slots.len() == 1));
    }

    #[test]
    fn tiles_follow_the_agenda_and_open_their_links() {
        let now = Instant::now();
        let tiles = json!([
            { "key": "shop", "label": "shop.example.com", "value": "1,284", "note": "▲ 12.5%", "open": "https://shop.example.com/stats" },
            { "key": "blog", "label": "blog.example.com", "value": "311" },
        ]);
        let mut island = island(day(json!({ "tiles": tiles })), now);
        let sections = island.sections(now);
        let [Section::Agenda(_), Section::Tiles(tiles)] = &sections[..] else {
            panic!("the card shows the agenda, then the tiles: {sections:?}");
        };
        let shop = Tile {
            key: "shop".into(),
            label: "shop.example.com".into(),
            value: "1,284".into(),
            note: "▲ 12.5%".into(),
            tone: Tone::Calm,
            clickable: true,
        };
        assert_eq!(tiles[0], shop);
        assert!(!tiles[1].clickable);
        assert_eq!(tiles[1].note, "");
        assert_eq!(island.open("shop", now), Action::Open("https://shop.example.com/stats".into()));
        assert_eq!(island.open("blog", now), Action::None);
        island.take("clear", b"", now).unwrap();
        assert!(island.sections(now).iter().all(Section::is_empty));
    }

    #[test]
    fn tile_rules_refuse_with_plain_words() {
        let tile = |extra: Value| {
            let mut tile = json!({ "key": "a", "label": "A", "value": "1" });
            tile.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            day(json!({ "tiles": [tile] }))
        };
        let crowd: Vec<Value> = (0..7).map(|n| json!({ "key": format!("k{n}"), "label": "K", "value": "1" })).collect();
        let twice = json!([{ "key": "a", "label": "A", "value": "1" }, { "key": "a", "label": "B", "value": "2" }]);
        let cases = [
            (day(json!({ "tiles": "shop" })), "tiles must be a list"),
            (day(json!({ "tiles": crowd })), "at most 6"),
            (day(json!({ "tiles": twice })), "used twice"),
            (tile(json!({ "value": "" })), "tile 1 (a): value must be text"),
            (tile(json!({ "tone": "alert" })), "tile 1 (a): a widget is always calm"),
            (tile(json!({ "tone": "attention" })), "its tiles take no tone"),
            (tile(json!({ "tone": "success" })), "tile 1 (a): tone must be \"attention\""),
            (tile(json!({ "tone": true })), "tone must be"),
            (tile(json!({ "beacon": true })), "unknown field \"beacon\"; fields are key, label, value, note, tone, open"),
            (tile(json!({ "focus": 4 })), "unknown field \"focus\""),
            (tile(json!({ "open": "file:///C:/x" })), "never opens a file"),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    #[test]
    fn an_own_island_s_tile_carries_its_tone() {
        let now = Instant::now();
        let tiles = json!([
            { "key": "shop", "label": "shop.example.com", "value": "Up", "tone": "calm" },
            { "key": "blog", "label": "blog.example.com", "value": "Down", "tone": "alert" },
            { "key": "docs", "label": "docs.example.com", "value": "Up" },
        ]);
        let uptime = json!({ "kind": "own", "title": "Uptime", "tone": "alert", "parts": [["glyph", "spark"], ["title", "1 down"]], "tiles": tiles });
        let sections = island(uptime, now).sections(now);
        let [Section::Tiles(tiles)] = &sections[..] else {
            panic!("the card shows the tiles alone: {sections:?}");
        };
        let tones: Vec<Tone> = tiles.iter().map(|tile| tile.tone).collect();
        assert_eq!(tones, [Tone::Calm, Tone::Alert, Tone::Calm]);
        let tile = json!([{ "key": "a", "label": "A", "value": "1", "tone": "alert" }]);
        let deploy = json!({ "kind": "activity", "title": "Deploy", "parts": [["glyph", "spark"]], "tiles": tile });
        let error = refusal(deploy);
        assert!(error.contains("tile 1 (a): only an own island's tiles take a tone"), "{error}");
    }

    #[test]
    fn agenda_lines_carry_all_day_and_their_time_span() {
        let now = Instant::now();
        let agenda = json!([
            { "key": "holiday", "when": "all day", "name": "Holiday", "all_day": true },
            { "key": "standup", "when": "14:00", "name": "Standup", "start": "2026-12-08T14:00:00-03:00", "end": "2026-12-08T14:30:00.000-03:00" },
        ]);
        let island = island(day(json!({ "agenda": agenda })), now);
        let Section::Agenda(slots) = &island.sections(now)[0] else {
            panic!("the card shows no agenda");
        };
        let five = zone::days_from_civil(2026, 12, 8) * 86_400 + 17 * 3600;
        assert!(slots[0].all_day);
        assert_eq!(slots[0].span, None);
        assert_eq!(slots[1].span, Some((five, five + 1800)));
    }

    #[test]
    fn agenda_and_notice_rules_refuse_with_plain_words() {
        let line = |extra: Value| {
            let mut slot = json!({ "key": "a", "when": "14:00", "name": "A" });
            slot.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            day(json!({ "agenda": [slot] }))
        };
        let heads = |extra: Value| {
            let mut notice = json!({ "key": "a", "name": "A", "chip": "in 2 min", "text": "Meet" });
            notice.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            day(json!({ "notice": notice }))
        };
        let crowd: Vec<Value> = (0..33).map(|n| json!({ "key": format!("k{n}"), "when": "9:00", "name": "K" })).collect();
        let cases = [
            (day(json!({ "agenda": "standup" })), "agenda must be a list"),
            (day(json!({ "agenda": crowd })), "at most 32"),
            (
                day(json!({ "agenda": [{ "key": "a", "when": "9:00", "name": "A" }, { "key": "a", "when": "10:00", "name": "B" }] })),
                "used twice",
            ),
            (line(json!({ "tone": "alert" })), "agenda line 1 (a): unknown field \"tone\""),
            (line(json!({ "focus": 4 })), "unknown field \"focus\""),
            (line(json!({ "when": "the fourteenth hour of the day" })), "when is over 18 characters"),
            (line(json!({ "name": " " })), "name must be text"),
            (line(json!({ "hot": "yes" })), "hot must be true or false"),
            (line(json!({ "all_day": 1 })), "all_day must be true or false"),
            (line(json!({ "start": "15:00", "end": "16:00" })), "start must be a time with its offset"),
            (line(json!({ "start": "2026-12-08T15:00:00Z" })), "start and end come together"),
            (line(json!({ "start": "2026-12-08T15:00:00Z", "end": "2026-12-08T14:00:00Z" })), "end must come after start"),
            (line(json!({ "all_day": true, "start": "2026-12-08T15:00:00Z", "end": "2026-12-08T16:00:00Z" })), "takes no start or end"),
            (line(json!({ "open": "file:///C:/x" })), "never opens a file"),
            (line(json!({ "key": "a b" })), "may use only"),
            (day(json!({ "notice": [] })), "must be one object"),
            (heads(json!({ "tone": "attention" })), "always calm"),
            (heads(json!({ "chip": "starting in about two minutes" })), "chip is over 18 characters"),
            (heads(json!({ "text": "" })), "text must be text"),
            (heads(json!({ "beacon": true })), "the notice: unknown field \"beacon\""),
            (heads(json!({ "open": "ms-teams:/l/meetup" })), "open takes a web link"),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    #[test]
    fn a_links_field_lists_each_link_by_its_host() {
        let links = json!({ "key": "feeds", "label": "Calendars", "kind": "links", "help": "https://help.example" });
        let mut island = island(blender(json!([links])), Instant::now());
        assert_eq!(island.settings(), json!({ "feeds": [] }));
        island.set("feeds", &json!(["webcal://cal.example/a.ics", "https://shifts.example/b.ics"])).unwrap();
        assert_eq!(island.settings()["feeds"], json!(["https://cal.example/a.ics", "https://shifts.example/b.ics"]));
        let FieldKind::Links { names, help } = &island.fields()[0].kind else {
            panic!("not a links field");
        };
        assert_eq!(
            (names.as_slice(), help.as_str()),
            (["cal.example".to_string(), "shifts.example".to_string()].as_slice(), "https://help.example")
        );
        assert!(island.set("feeds", &json!(["file:///c:/x.ics"])).is_err());
        let text = Value::Array(crate::menu::island(&island).iter().map(crate::menu::Entry::describe).collect()).to_string();
        assert!(text.contains("drop:island/render:feeds:1"), "{text}");
        let refused = refusal(blender(json!([{ "key": "feeds", "label": "Feeds", "kind": "links", "default": [] }])));
        assert!(refused.contains("unknown field \"default\""), "{refused}");
    }

    #[test]
    fn deliver_adds_updates_and_clears_an_island() {
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        assert_eq!(push(&mut sources, "render", render("calm", 0.4, "40%")), "ok");
        assert_eq!(push(&mut sources, "render", render("calm", 0.5, "50%")), "ok");
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].id(), "island/render");
        assert_eq!(push(&mut sources, "render/clear", json!({})), "ok");
        assert!(sources[0].gone(Instant::now()));
    }

    #[test]
    fn deliver_refuses_without_adding() {
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        let bad = push(&mut sources, "render", json!({ "kind": "activity" }));
        assert!(bad.contains("\"error\""), "{bad}");
        assert!(push(&mut sources, "Render!", render("calm", 0.4, "40%")).contains("may use only"));
        assert!(push(&mut sources, "", render("calm", 0.4, "40%")).contains("needs an island id"));
        assert_eq!(push(&mut sources, "render/clear", json!({})), "ok");
        assert!(sources.is_empty());
    }

    #[test]
    fn deliver_caps_the_number_of_islands() {
        let mut sources: Vec<Box<dyn Integration>> = Vec::new();
        for index in 0..ISLAND_LIMIT {
            assert_eq!(push(&mut sources, &format!("job-{index}"), render("calm", 0.4, "40%")), "ok");
        }
        assert!(push(&mut sources, "one-more", render("calm", 0.4, "40%")).contains("clear one"));
        assert_eq!(sources.len(), ISLAND_LIMIT);
    }

    #[test]
    fn the_guide_examples_pass_the_rules() {
        let guide = include_str!("../../../GUIDELINES.md");
        let section = guide.split("## Build an island").nth(1).unwrap().split("## Connect an AI agent").next().unwrap();
        let blocks: Vec<&str> = section.split("```json").skip(1).filter_map(|block| block.split("```").next()).collect();
        assert_eq!(blocks.len(), 11);
        for block in blocks {
            let value: Value = serde_json::from_str(block).unwrap();
            if let Err(error) = read("example", &value) {
                panic!("{error}\n{block}");
            }
        }
    }

    #[test]
    fn the_skill_examples_pass_the_rules() {
        let skill = include_str!("../../../skills/marbles/SKILL.md");
        let blocks: Vec<&str> = skill.split("```json").skip(1).filter_map(|block| block.split("```").next()).collect();
        assert!(!blocks.is_empty());
        for block in blocks {
            let value: Value = serde_json::from_str(block).unwrap();
            if let Err(error) = read("example", &value) {
                panic!("{error}\n{block}");
            }
        }
    }

    fn says(guide: &str, phrase: &str) {
        assert!(guide.contains(phrase), "GUIDELINES.md no longer says \"{phrase}\": make the guide match the code");
    }

    #[test]
    fn the_guide_states_the_limits_the_dock_enforces() {
        let guide = include_str!("../../../GUIDELINES.md");
        let words = ["no", "one", "two", "three", "four", "five", "six"];
        says(guide, &format!("At most {} parts", words[PART_LIMIT]));
        says(guide, &format!("at most {} dividers", words[MAX_SEGMENTS - 1]));
        says(
            guide,
            &format!("At most {ITEM_LIMIT} items, {AGENDA_LIMIT} agenda lines and {TILE_LIMIT} tiles per island, and {ISLAND_LIMIT} pushed islands"),
        );
        says(
            guide,
            &format!(
                "Also at most {BAR_LIMIT} rows in `bars` (heading up to {LABEL_LIMIT} characters, `fill` from 0 to 1), {METER_LIMIT} rows in `meters` (`used` from 0 to 1, `label` and `value` required, optional `note`), `strip` with {STRIP_MIN} to {STRIP_LIMIT} `cells` (`label`/`value` up to {LABEL_LIMIT} characters, `start`/`end` up to {STRIP_EDGE_LIMIT}), {NOTE_LIMIT} lines in `notes`, {SERIES_MIN} to {SERIES_LIMIT} non-negative numbers in `hero.series` (`style` `\"bars\"` or `\"line\"`, requiring `series`), and {PAGE_MIN} to {PAGE_LIMIT} `pages` (`title`/`detail` up to {LABEL_LIMIT} characters, each with at least one card section)"
            ),
        );
        says(guide, &format!("Keys and choice values are at most {KEY_LIMIT} characters"));
        says(guide, &format!("a tile's label, value and note are at most {DESC_LIMIT} characters"));
        says(guide, &format!("At most {FIELD_LIMIT} settings fields"));
        says(guide, &format!("a label of up to {LABEL_LIMIT} characters"));
        says(guide, &format!("A pick has 1 to {CHOICE_LIMIT} choices"));
        says(guide, &format!("at most {},{:03} characters", crate::icon::PATH_LIMIT / 1000, crate::icon::PATH_LIMIT % 1000));
        says(
            guide,
            &format!("`when` and a notice's `chip` are at most {TEXT_LIMIT} characters; names, notes and the notice's `text` at most {DESC_LIMIT}"),
        );
        says(guide, &format!("minutes from {LEAST_MINUTES} to {MOST_MINUTES}"));
        says(guide, &format!("Up to {APP_LIMIT} characters of letters"));
        says(guide, &format!("Holds `success` for {} s", LIT.as_secs()));
        says(guide, &format!("leaves when it is opened or after {} minutes", KEEP.as_secs() / 60));
        says(guide, &format!("holds a heads-up for {} s", crate::HOLD_MS / 1000));
    }

    #[test]
    fn the_guide_body_table_lists_every_island_field() {
        let guide = include_str!("../../../GUIDELINES.md").replace("\r\n", "\n");
        let names = |section: &str| -> Vec<String> {
            let table = guide.split(section).nth(1).unwrap().split("\n\n").find(|block| block.starts_with("| Field")).unwrap();
            table
                .lines()
                .filter_map(|row| row.strip_prefix("| `"))
                .flat_map(|row| row.split(" |").next().unwrap_or("").split('`').step_by(2).map(str::to_string).collect::<Vec<_>>())
                .filter(|name| !name.is_empty() && !name.starts_with(','))
                .collect()
        };
        let mut body = names("### Body");
        body.sort();
        let mut fields = ISLAND_FIELDS.map(str::to_string).to_vec();
        fields.sort();
        assert_eq!(body, fields);
        for name in names("### Settings for your island") {
            let known =
                TOGGLE_FIELDS.contains(&name.as_str()) || PICK_FIELDS.contains(&name.as_str()) || LINK_FIELDS.contains(&name.as_str());
            assert!(known, "GUIDELINES.md documents a settings field the dock refuses: {name}");
        }
    }

    #[test]
    fn hero_bars_and_notes_order_links_and_seen_work() {
        let now = Instant::now();
        let sales = json!({
            "kind": "widget",
            "title": "Website sales",
            "accent": "#30D158",
            "parts": [["glyph", "chart"], ["detail", "Sales"], ["title", "$4,486"]],
            "show_for": "seen",
            "hero": {
                "value": "$4,486",
                "note": "68 orders today",
                "badge": "+21.6%",
                "series": [36, 52, 44, 68, 58, 76, 70, 96],
                "open": "https://shop.example.com/stats"
            },
            "bars": {
                "heading": "Top sellers",
                "rows": [
                    { "key": "mat", "label": "Studio Desk Mat", "detail": "27 sold", "value": "$1,620", "fill": 0.92, "open": "https://shop.example.com/mat" },
                    { "key": "caps", "label": "Aluminum Keycap Set", "value": "$1,340", "fill": 0.76 }
                ]
            },
            "notes": [
                { "key": "hl", "text": "Highlights", "heading": true },
                { "key": "n1", "text": "Record conversion rate today", "open": "https://shop.example.com/conv" },
                { "key": "n2", "text": "No open link stays static" }
            ]
        });
        let mut island = island(sales, now);
        let sections = island.sections(now);
        assert!(
            matches!(&sections[0], Section::Hero(h) if h.value == "$4,486" && h.series.len() == 8 && h.clickable && h.accent.is_some())
        );
        assert!(
            matches!(&sections[1], Section::Bars(b) if b.heading == "Top sellers" && b.rows.len() == 2 && b.rows[0].clickable && !b.rows[1].clickable)
        );
        assert!(matches!(&sections[2], Section::Notes(n) if n.len() == 3 && n[0].heading && n[1].key == "n1" && n[2].key.is_empty()));
        assert_eq!(island.open("hero", now), Action::Open("https://shop.example.com/stats".into()));
        assert_eq!(island.open("mat", now), Action::Open("https://shop.example.com/mat".into()));
        assert_eq!(island.open("caps", now), Action::None);
        assert_eq!(island.open("n1", now), Action::Open("https://shop.example.com/conv".into()));
        island.take("clear", b"", now).unwrap();
        assert!(island.sections(now).iter().all(Section::is_empty));
    }

    #[test]
    fn hero_bars_and_notes_rules_refuse_with_plain_words() {
        let base = |extra: Value| {
            let mut body = json!({
                "kind": "widget",
                "title": "Sales",
                "parts": [["glyph", "chart"], ["title", "$4,210"]]
            });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            body
        };
        let too_many_bars: Vec<Value> = (0..7).map(|n| json!({ "key": format!("k{n}"), "label": "Item", "value": "$10" })).collect();
        let too_many_notes: Vec<Value> = (0..9).map(|n| json!({ "key": format!("n{n}"), "text": "Line" })).collect();
        let cases = [
            (base(json!({ "hero": [] })), "the hero must be an object"),
            (base(json!({ "hero": { "value": "" } })), "the hero: value must be text"),
            (base(json!({ "hero": { "value": "$10", "series": [1] } })), "2 to 16 non-negative numbers"),
            (base(json!({ "hero": { "value": "$10", "series": [1, -2] } })), "2 to 16 non-negative numbers"),
            (base(json!({ "hero": { "value": "$10", "focus": 42 } })), "the hero: unknown field \"focus\""),
            (base(json!({ "bars": "top" })), "bars must be an object"),
            (base(json!({ "bars": { "rows": [] } })), "rows needs at least one row"),
            (base(json!({ "bars": { "rows": too_many_bars } })), "at most 6"),
            (
                base(
                    json!({ "bars": { "rows": [{ "key": "a", "label": "A", "value": "1" }, { "key": "a", "label": "B", "value": "2" }] } }),
                ),
                "used twice",
            ),
            (base(json!({ "bars": { "rows": [{ "key": "a", "label": "A", "value": "1", "fill": 1.5 }] } })), "fraction from 0 to 1"),
            (base(json!({ "notes": [] })), "notes needs at least one line"),
            (base(json!({ "notes": too_many_notes })), "at most 8"),
            (base(json!({ "notes": [{ "key": "a", "text": "One" }, { "key": "a", "text": "Two" }] })), "used twice"),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    #[test]
    fn linked_ignores_unlinked_items_with_the_same_key() {
        let now = Instant::now();
        let sales = json!({
            "kind": "widget",
            "title": "Website sales",
            "parts": [["glyph", "chart"], ["title", "$4,486"]],
            "hero": { "value": "$4,486" },
            "bars": {
                "rows": [
                    { "key": "hero", "label": "Hero product", "value": "$1,620", "fill": 0.9, "open": "https://shop.example.com/hero" }
                ]
            }
        });
        let mut island = island(sales, now);
        assert_eq!(island.open("hero", now), Action::Open("https://shop.example.com/hero".into()));
    }

    #[test]
    fn meters_strip_and_line_hero_parse_and_validate() {
        let now = Instant::now();
        let body = json!({
            "kind": "widget",
            "title": "API usage",
            "accent": "#4F8CFF",
            "show_for": "seen",
            "parts": [["glyph", "chart"], ["usage", 0.42], ["title", "$42 / $100"]],
            "hero": {
                "value": "$42",
                "note": "of $100 cap",
                "badge": "-8%",
                "style": "line",
                "series": [28, 32, 35, 34, 39, 42]
            },
            "strip": {
                "label": "Last 7 days",
                "value": "99.9%",
                "start": "7d ago",
                "end": "today",
                "cells": [0.0, 0.25, 0.5, 0.75, 0.9, 1.0, 0.42],
                "open": "https://console.example.com/usage"
            },
            "meters": [
                { "label": "Monthly budget", "used": 0.42, "value": "42%", "note": "$58 left" },
                { "label": "Burst", "used": 0.85, "value": "85%" }
            ]
        });
        let mut custom = island(body, now);
        let sections = custom.sections(now);
        assert!(matches!(&sections[0], Section::Hero(h) if h.style == SeriesStyle::Line && h.series.len() == 6));
        assert!(matches!(&sections[1], Section::Strip(st) if st.cells.len() == 7 && st.cells[0] == Cell::Empty && st.clickable));
        assert!(matches!(&sections[2], Section::Meters(m) if m.len() == 2 && m[1].note.is_empty()));
        assert_eq!(custom.open("strip", now), Action::Open("https://console.example.com/usage".into()));

        let own_strip = json!({
            "kind": "own",
            "title": "CI",
            "parts": [["glyph", "spark"], ["title", "CI"]],
            "strip": { "cells": ["success", "success", "attention", "alert", "empty"] }
        });
        let own = island(own_strip, now);
        assert!(matches!(
            &own.sections(now)[0],
            Section::Strip(st) if st.cells == [Cell::Tone(Tone::Success), Cell::Tone(Tone::Success), Cell::Tone(Tone::Attention), Cell::Tone(Tone::Alert), Cell::Empty]
        ));
    }

    #[test]
    fn meters_strip_and_hero_style_refusals_use_plain_words() {
        let base = |extra: Value| {
            let mut body = json!({
                "kind": "widget",
                "title": "API",
                "parts": [["glyph", "chart"], ["title", "OK"]]
            });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            body
        };
        let too_many_meters: Vec<Value> = (0..7).map(|n| json!({ "label": format!("M{n}"), "used": 0.5, "value": "50%" })).collect();
        let too_many_cells: Vec<f64> = vec![0.5; 31];
        let cases = [
            (base(json!({ "hero": { "value": "$10", "style": "line" } })), "style needs series"),
            (base(json!({ "hero": { "value": "$10", "series": [1, 2], "style": "dots" } })), "style must be \"bars\" or \"line\""),
            (base(json!({ "meters": [] })), "meters needs at least one row"),
            (base(json!({ "meters": too_many_meters })), "at most 6"),
            (base(json!({ "meters": [{ "label": "Cap", "used": 1.2, "value": "120%" }] })), "fraction from 0 to 1"),
            (base(json!({ "strip": { "cells": [0.5] } })), "2 to 30 values"),
            (base(json!({ "strip": { "cells": too_many_cells } })), "2 to 30 values"),
            (base(json!({ "strip": { "cells": [0.5, 1.5] } })), "fraction from 0 to 1"),
            (base(json!({ "strip": { "cells": ["success", "alert"] } })), "a widget is always calm"),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }

    #[test]
    fn pages_switch_route_links_and_validate() {
        let now = Instant::now();
        let make = |titles: &[(&str, &str)]| {
            let pages: Vec<Value> = titles
                .iter()
                .map(|(title, link)| {
                    json!({
                        "title": title,
                        "detail": "View",
                        "hero": { "value": title, "open": link }
                    })
                })
                .collect();
            json!({
                "kind": "widget",
                "title": "Dashboard",
                "parts": [["glyph", "chart"], ["title", "Live"]],
                "pages": pages
            })
        };
        let mut custom = island(
            make(&[("Today", "https://example.com/today"), ("7 days", "https://example.com/7d"), ("30 days", "https://example.com/30d")]),
            now,
        );
        assert_eq!(
            custom.pager(now),
            Some(Pager { title: "Today".into(), detail: "View".into(), back: false, forward: true, away: false, tabs: true })
        );
        assert_eq!(custom.open("hero", now), Action::Open("https://example.com/today".into()));

        custom.turn(1, now);
        assert_eq!(
            custom.pager(now),
            Some(Pager { title: "7 days".into(), detail: "View".into(), back: true, forward: true, away: true, tabs: true })
        );
        assert_eq!(custom.open("hero", now), Action::Open("https://example.com/7d".into()));

        custom.turn(5, now);
        assert_eq!(custom.pager(now).unwrap().title, "30 days");

        let shrunk = make(&[("Today", "https://example.com/today"), ("7 days", "https://example.com/7d")]);
        custom.take("", shrunk.to_string().as_bytes(), now).unwrap();
        assert_eq!(custom.pager(now).unwrap().title, "7 days");

        custom.turn(0, now);
        assert_eq!(custom.pager(now).unwrap().title, "Today");

        let mixed = json!({
            "kind": "widget",
            "title": "Bad",
            "parts": [["glyph", "chart"], ["title", "Bad"]],
            "hero": { "value": "1" },
            "pages": [
                { "title": "A", "tiles": [{ "key": "x", "label": "X", "value": "1" }] },
                { "title": "B", "tiles": [{ "key": "y", "label": "Y", "value": "2" }] }
            ]
        });
        assert!(refusal(mixed).contains("inside each page, not beside pages"));
        let one_page = make(&[("Only", "https://example.com/only")]);
        assert!(refusal(one_page).contains("2 to 12 pages"));
        let empty_page = json!({
            "kind": "widget",
            "title": "Empty",
            "parts": [["glyph", "chart"], ["title", "Empty"]],
            "pages": [{ "title": "A" }, { "title": "B", "notes": [{ "key": "n1", "text": "Hi" }] }]
        });
        assert!(refusal(empty_page).contains("needs at least one section"));
    }

    #[test]
    fn merge_waits_out_the_rest_of_a_second() {
        let start = Instant::now();
        let mut merge = Merge::default();
        assert_eq!(merge.wait(start), None);
        merge.drew(start);
        assert_eq!(merge.wait(start + Duration::from_millis(300)), Some(Duration::from_millis(700)));
        assert_eq!(merge.wait(start + MERGE), None);
    }

    #[test]
    fn phases_checklist_callout_and_pending_meters_parse_and_validate() {
        let now = Instant::now();
        let body = json!({
            "kind": "activity",
            "title": "Deep research",
            "accent": "#30D158",
            "show_for": "seen",
            "parts": [["glyph", "spark"], ["progress", 0.65], ["title", "EV batteries"]],
            "phases": {
                "label": "Reading 12 pages",
                "detail": "16 sources",
                "eta": "~4m left",
                "steps": 4,
                "current": 1,
                "progress": 0.65,
                "badges": [{ "label": "V", "color": "#30D158" }, { "label": "A" }],
                "action": "Open report",
                "open": "https://research.example.com/ev"
            },
            "checklist": {
                "heading": "Plan",
                "detail": "1/3",
                "items": [
                    { "key": "s1", "label": "Search sources", "state": "done" },
                    { "key": "s2", "label": "Compare yields", "state": "active", "tag": "16 docs", "open": "https://research.example.com/s2" },
                    { "key": "s3", "label": "Write report" }
                ]
            },
            "callout": {
                "eyebrow": "Writing artifact",
                "title": "EV Battery Report",
                "text": "Drafting summary findings.",
                "badge": "Draft",
                "state": "working",
                "open": "https://research.example.com/doc"
            },
            "meters": [
                { "label": "Tokens", "used": 0.4, "pending": 0.25, "value": "65%", "note": "active" }
            ]
        });
        let mut custom = island(body, now);
        let sections = custom.sections(now);
        assert!(matches!(&sections[0], Section::Rows(_)));
        assert!(matches!(&sections[1], Section::Phases(p) if p.steps == 4 && p.current == 1 && p.badges.len() == 2 && p.clickable));
        assert!(
            matches!(&sections[2], Section::Checklist(c) if c.items.len() == 3 && c.items[0].state == CheckState::Done && c.items[1].state == CheckState::Active && c.items[2].state == CheckState::Pending)
        );
        assert!(matches!(&sections[3], Section::Callout(c) if c.state == CalloutState::Working && c.clickable));
        assert!(matches!(&sections[4], Section::Meters(m) if m[0].pending == Some(0.25)));
        assert_eq!(custom.open("phases", now), Action::Open("https://research.example.com/ev".into()));
        assert_eq!(custom.open("s2", now), Action::Open("https://research.example.com/s2".into()));
        assert_eq!(custom.open("callout", now), Action::Open("https://research.example.com/doc".into()));

        let paged = json!({
            "kind": "widget",
            "title": "Pipelines",
            "parts": [["glyph", "chart"], ["title", "Live"]],
            "pages": [
                { "title": "Build", "phases": { "label": "Compiling", "steps": 3, "current": 1 } },
                { "title": "Tasks", "checklist": { "items": [{ "key": "a", "label": "Lint", "state": "done" }] }, "callout": { "title": "Ready" } }
            ]
        });
        let mut paged_island = island(paged, now);
        assert!(matches!(&paged_island.sections(now)[0], Section::Phases(_)));
        paged_island.turn(1, now);
        assert!(matches!(&paged_island.sections(now)[0], Section::Checklist(_)));
        assert!(matches!(&paged_island.sections(now)[1], Section::Callout(_)));
    }

    #[test]
    fn phases_checklist_callout_and_pending_meter_refusals_use_plain_words() {
        let base = |kind: &str, extra: Value| {
            let mut body = json!({
                "kind": kind,
                "title": "Test",
                "parts": [["glyph", "spark"], ["title", "OK"]]
            });
            body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            body
        };
        let too_many_badges: Vec<Value> = (0..11).map(|i| json!({ "label": format!("{i}") })).collect();
        let too_many_check: Vec<Value> = (0..9).map(|i| json!({ "key": format!("k{i}"), "label": "Task" })).collect();
        let cases = [
            (base("activity", json!({ "phases": { "label": "Run", "steps": 1, "current": 0 } })), "2 to 8"),
            (base("activity", json!({ "phases": { "label": "Run", "steps": 3, "current": 4 } })), "0 to 3"),
            (base("activity", json!({ "phases": { "label": "Run", "steps": 3, "current": 1, "action": "Open" } })), "action needs open"),
            (base("activity", json!({ "phases": { "label": "Run", "steps": 3, "current": 1, "badges": too_many_badges } })), "at most 10"),
            (base("activity", json!({ "checklist": { "items": [] } })), "at least one item"),
            (base("activity", json!({ "checklist": { "items": too_many_check } })), "at most 8"),
            (base("widget", json!({ "checklist": { "items": [{ "key": "a", "label": "Fail", "state": "failed" }] } })), "always calm"),
            (base("widget", json!({ "callout": { "title": "Work", "state": "working" } })), "always calm"),
            (base("activity", json!({ "callout": { "eyebrow": "Only" } })), "give title or text"),
            (base("widget", json!({ "meters": [{ "label": "Cap", "used": 0.7, "pending": 0.4, "value": "70%" }] })), "cannot exceed 1"),
        ];
        for (value, words) in cases {
            let error = refusal(value);
            assert!(error.contains(words), "expected \"{words}\" in: {error}");
        }
    }
}
