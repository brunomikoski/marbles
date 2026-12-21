use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use serde_json::{json, Map, Value};
use windows::core::Result;

use crate::card::{Asked, Content, Noted};
use crate::icon::Icon;
use crate::island::Island;
use crate::presence;
use crate::settings::{self, DOCK};
use crate::spot::{self, Seat, Spot};
use crate::status::{Ask, CheckItem, CheckState, Glyph, Item, Pager, Part, Section, Tone};
use crate::App;

const ROWS_EACH: usize = 3;
const FIRST: &str = "claude";

pub struct Lane {
    pub ids: Vec<String>,
    pub island: Island,
    pub current: Vec<Option<String>>,
    pub rail: usize,
    pub seat: Option<Seat>,
    pub widest: f32,
    pub visit: Option<Spot>,
}

impl Lane {
    pub fn key(&self) -> &str {
        &self.ids[0]
    }
}

pub fn load(saved: &Value) -> Vec<Vec<String>> {
    let lanes = read(&saved[DOCK]["lanes"], 1);
    if !lanes.is_empty() {
        return lanes;
    }
    let mut lanes = vec![vec![FIRST.to_string()]];
    lanes.extend(read(&saved[DOCK]["groups"], 2));
    lanes
}

fn read(value: &Value, least: usize) -> Vec<Vec<String>> {
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_array)
        .map(|lane| lane.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>())
        .filter(|lane| lane.len() >= least)
        .collect()
}

pub fn pinned(saved: &Value) -> Vec<String> {
    saved[DOCK]["pinned"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

pub fn of(lanes: &[Vec<String>], id: &str) -> Option<usize> {
    lanes.iter().position(|lane| lane.iter().any(|member| member == id))
}

fn remove(lanes: &mut Vec<Vec<String>>, id: &str) {
    for lane in lanes.iter_mut() {
        lane.retain(|member| member != id);
    }
    lanes.retain(|lane| !lane.is_empty());
}

pub fn merge(lanes: &mut Vec<Vec<String>>, into: &str, id: &str) {
    if into == id {
        return;
    }
    remove(lanes, id);
    match of(lanes, into) {
        Some(at) => lanes[at].push(id.to_string()),
        None => lanes.push(vec![into.to_string(), id.to_string()]),
    }
}

pub fn split(lanes: &mut Vec<Vec<String>>, id: &str) {
    let Some(at) = of(lanes, id) else {
        return;
    };
    let lane = lanes.remove(at);
    for (offset, member) in lane.into_iter().enumerate() {
        lanes.insert(at + offset, vec![member]);
    }
}

pub fn detach(lanes: &mut Vec<Vec<String>>, id: &str) {
    let Some(at) = of(lanes, id) else {
        return;
    };
    if lanes[at].len() < 2 {
        return;
    }
    lanes[at].retain(|member| member != id);
    lanes.insert(at + 1, vec![id.to_string()]);
}

pub fn toggle(lanes: &mut Vec<Vec<String>>, id: &str) {
    if of(lanes, id).is_some() {
        remove(lanes, id);
        return;
    }
    lanes.push(vec![id.to_string()]);
}

pub fn tidy(section: Section, id: &str, queue: &[String], merged: bool) -> Section {
    let own = |key: &str| format!("{id}|{key}");
    match section {
        Section::Hero(mut hero) => {
            if !hero.key.is_empty() {
                hero.key = own(&hero.key);
            }
            Section::Hero(hero)
        }
        Section::Weather(mut weather) => {
            if !weather.key.is_empty() {
                weather.key = own(&weather.key);
            }
            Section::Weather(weather)
        }
        Section::Rows(mut items) => {
            for item in &mut items {
                item.key = own(&item.key);
            }
            let place = |item: &Item| queue.iter().position(|key| *key == item.key).unwrap_or(usize::MAX);
            items.sort_by_key(|item| (item.priority(), place(item)));
            if merged && !sessions(&items) {
                items.truncate(ROWS_EACH);
            }
            Section::Rows(items)
        }
        Section::Agenda(mut slots) => {
            for slot in &mut slots {
                slot.key = own(&slot.key);
            }
            if merged {
                let mut timed = 0;
                slots.retain(|slot| {
                    timed += usize::from(!slot.all_day);
                    slot.all_day || timed <= ROWS_EACH
                });
            }
            Section::Agenda(slots)
        }
        Section::Phases(mut phases) => {
            if !phases.key.is_empty() {
                phases.key = own(&phases.key);
            }
            Section::Phases(phases)
        }
        Section::Checklist(mut list) => {
            for item in &mut list.items {
                if !item.key.is_empty() {
                    item.key = own(&item.key);
                }
            }
            if merged && list.items.len() > ROWS_EACH {
                list.items = keep_checklist(&list.items, ROWS_EACH);
            }
            Section::Checklist(list)
        }
        Section::Callout(mut callout) => {
            if !callout.key.is_empty() {
                callout.key = own(&callout.key);
            }
            Section::Callout(callout)
        }
        Section::Bars(mut bars) => {
            for row in &mut bars.rows {
                if !row.key.is_empty() {
                    row.key = own(&row.key);
                }
            }
            if merged {
                bars.rows.truncate(ROWS_EACH);
            }
            Section::Bars(bars)
        }
        Section::Strip(mut strip) => {
            if !strip.key.is_empty() {
                strip.key = own(&strip.key);
            }
            Section::Strip(strip)
        }
        Section::Tiles(mut tiles) => {
            for tile in &mut tiles {
                tile.key = own(&tile.key);
            }
            Section::Tiles(tiles)
        }
        Section::Meters(mut meters) => {
            for meter in &mut meters {
                if !meter.key.is_empty() {
                    meter.key = own(&meter.key);
                }
            }
            Section::Meters(meters)
        }
        Section::Switches(mut switches) => {
            for switch in &mut switches {
                switch.key = own(&switch.key);
            }
            Section::Switches(switches)
        }
        Section::Notes(mut notes) => {
            for note in notes.iter_mut().filter(|note| !note.key.is_empty()) {
                note.key = own(&note.key);
            }
            Section::Notes(notes)
        }
        Section::Player(mut player) => {
            player.owner = id.to_string();
            Section::Player(player)
        }
        Section::Sample(mut sample) => {
            sample.sections = sample.sections.into_iter().map(|s| tidy(s, id, queue, merged)).collect();
            Section::Sample(sample)
        }
    }
}

fn keep_checklist(items: &[CheckItem], limit: usize) -> Vec<CheckItem> {
    let mut ranked: Vec<(usize, u8)> = items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let tier = match item.state {
                CheckState::Failed => 0,
                CheckState::Active => 1,
                CheckState::Pending => 2,
                CheckState::Done => 3,
            };
            (index, tier)
        })
        .collect();
    ranked.sort_by_key(|&(index, tier)| (tier, index));
    ranked.truncate(limit);
    ranked.sort_by_key(|&(index, _)| index);
    ranked.into_iter().map(|(index, _)| items[index].clone()).collect()
}

fn sessions(items: &[Item]) -> bool {
    items.iter().any(|item| item.row.owner.is_some())
}

fn decision_order(sections: &[Section], queue: &[String]) -> (bool, usize) {
    sections
        .iter()
        .filter_map(|section| match section {
            Section::Rows(items) => Some(items),
            _ => None,
        })
        .flatten()
        .filter(|item| item.status.tone == Tone::Attention)
        .filter_map(|item| queue.iter().position(|key| *key == item.key).map(|at| (item.row.dismissible, at)))
        .min()
        .unwrap_or((true, usize::MAX))
}

fn page_sessions(content: &mut Content, requested: usize, merged: bool) -> Option<usize> {
    if content.asked.is_some() || content.noted.is_some() {
        return None;
    }
    let limit = if merged { ROWS_EACH } else { crate::card::ROWS };
    let pages = content
        .sections
        .iter()
        .filter_map(|section| match section {
            Section::Rows(rows) if sessions(rows) => Some(rows.len().div_ceil(limit)),
            _ => None,
        })
        .max()?;
    if pages <= 1 {
        return None;
    }
    let page = requested.min(pages - 1);
    let start = page * limit;
    content.sections.retain_mut(|section| {
        let Section::Rows(rows) = section else {
            return true;
        };
        if !sessions(rows) {
            return true;
        }
        if start >= rows.len() {
            return false;
        }
        rows.truncate(start + limit);
        rows.drain(..start);
        true
    });
    content.pager = Some(Pager {
        title: "Page".into(),
        detail: format!("{} of {pages}", page + 1),
        back: page > 0,
        forward: page + 1 < pages,
        away: page > 0,
        tabs: false,
    });
    Some(page)
}

const TILE_LIMIT: usize = 9;
const PRICE_LIMIT: usize = 5;
const GROUP_ROWS: usize = 12;

fn room_for(section: &Section) -> usize {
    match section {
        Section::Weather(_) => 11,
        Section::Player(_) => 6,
        Section::Hero(_) => 2,
        Section::Tiles(tiles) => tiles.len().div_ceil(3) * 2,
        Section::Agenda(slots) => slots.len(),
        Section::Rows(items) => items.len().min(ROWS_EACH),
        Section::Checklist(list) => list.items.len(),
        Section::Bars(bars) => bars.rows.len(),
        Section::Meters(meters) => meters.len(),
        Section::Switches(switches) => switches.len(),
        Section::Notes(notes) => notes.len(),
        Section::Sample(sample) => sample.sections.iter().map(room_for).sum::<usize>() + 2,
        Section::Phases(_) | Section::Callout(_) | Section::Strip(_) => 3,
    }
}

fn needs_detail(section: &Section) -> bool {
    match section {
        Section::Rows(items) => !sessions(items) && items.len() > ROWS_EACH,
        Section::Agenda(slots) => slots.iter().filter(|slot| !slot.all_day).count() > ROWS_EACH,
        Section::Checklist(list) => list.items.len() > ROWS_EACH,
        Section::Bars(bars) => bars.rows.len() > ROWS_EACH,
        _ => false,
    }
}

fn list_size(sections: &[Section]) -> (&'static str, usize) {
    let mut largest = ("Page", 1);
    let mut charts: usize = 0;
    for section in sections {
        let (label, pages) = match section {
            Section::Tiles(tiles) => ("Cities", tiles.len().div_ceil(TILE_LIMIT)),
            Section::Agenda(slots) => ("Events", slots.len().div_ceil(crate::card::ROWS)),
            Section::Rows(items) if !sessions(items) => ("Items", items.len().div_ceil(crate::card::ROWS)),
            Section::Hero(_) => {
                charts += 1;
                ("Prices", charts.div_ceil(PRICE_LIMIT))
            }
            _ => continue,
        };
        if pages > largest.1 {
            largest = (label, pages);
        }
    }
    largest
}

fn page_range(total: usize, page: usize, pages: usize) -> Range<usize> {
    let base = total / pages;
    let extra = total % pages;
    let start = page * base + page.min(extra);
    start..start + base + usize::from(page < extra)
}

fn slice_page<T>(items: &mut Vec<T>, page: usize, pages: usize) {
    let range = page_range(items.len(), page, pages);
    items.truncate(range.end);
    items.drain(..range.start);
}

fn keep_page(sections: &mut Vec<Section>, page: usize, pages: usize) {
    if pages == 1 {
        return;
    }
    let charts = sections.iter().filter(|s| matches!(s, Section::Hero(_))).count();
    let range = page_range(charts, page, pages);
    let mut chart = 0;
    sections.retain_mut(|section| {
        match section {
            Section::Hero(_) if charts > PRICE_LIMIT => {
                let keep = range.contains(&chart);
                chart += 1;
                return keep;
            }
            Section::Tiles(tiles) if tiles.len() > TILE_LIMIT => slice_page(tiles, page, pages),
            Section::Agenda(slots) if slots.len() > crate::card::ROWS => slice_page(slots, page, pages),
            Section::Rows(items) if items.len() > crate::card::ROWS && !sessions(items) => slice_page(items, page, pages),
            _ => return true,
        }
        !section.is_empty()
    });
}

fn list_pager(title: String, page: usize, pages: usize) -> Pager {
    Pager { title, detail: format!("{} of {pages}", page + 1), back: page > 0, forward: page + 1 < pages, away: page > 0, tabs: false }
}

pub(crate) fn member_start(content: &Content, source: usize) -> usize {
    let mut pages = usize::from(content.overview_end.is_some());
    for (index, span) in &content.members {
        if *index == source {
            return pages;
        }
        pages += list_size(&content.sections[span.clone()]).1;
    }
    0
}

fn page_list(content: &mut Content, requested: usize, header: impl Fn(usize, &[Section]) -> (String, Vec<Part>)) -> usize {
    if content.asked.is_some() || content.noted.is_some() {
        return 0;
    }
    let members = std::mem::take(&mut content.members);
    let Some((_, last)) = members.last() else {
        return 0;
    };
    let overview = content.overview_end.is_some();
    let mut pages = usize::from(overview);
    let mut selected = None;
    for (index, span) in &members {
        let (label, count) = list_size(&content.sections[span.clone()]);
        if requested >= pages {
            selected = Some((*index, span.clone(), label, requested - pages, count));
        }
        pages += count;
    }
    let Some((index, span, label, offset, count)) = selected else {
        content.list = Some(list_pager("Overview".into(), 0, pages));
        return 0;
    };
    let page = requested.min(pages - 1);
    content.seen_on_open.retain(|(source, _)| *source == index);
    content.sections.drain(span.end..content.overview_end.unwrap_or(last.end));
    content.sections.drain(..span.start);
    keep_page(&mut content.sections, offset.min(count - 1), count);
    let (name, tail) = header(index, &content.sections);
    content.tail = tail;
    let grouped = members.len() > 1 || overview || content.page_owner.is_some();
    if grouped {
        content.page_owner = Some(index);
    }
    content.list = Some(list_pager(if grouped { name } else { label.into() }, page, pages));
    page
}

pub fn question<'a>(sections: &'a [Section], alert: bool, heeded: &HashSet<String>) -> Option<(&'a Item, &'a Ask, usize)> {
    let asks: Vec<(&Item, &Ask)> = sections
        .iter()
        .filter_map(|section| match section {
            Section::Rows(items) => Some(items),
            _ => None,
        })
        .flatten()
        .filter(|item| item.status.tone == Tone::Attention)
        .filter(|item| !heeded.contains(&item.key))
        .filter_map(|item| item.ask.as_ref().filter(|ask| alert || ask.held).map(|ask| (item, ask)))
        .collect();
    let &(item, ask) = asks.iter().min_by_key(|(item, _)| item.priority())?;
    Some((item, ask, asks.len()))
}

fn heading(item: &Item) -> Vec<Part> {
    let mut head: Vec<Part> = item.status.parts.iter().filter(|part| matches!(part, Part::Glyph(..))).take(1).cloned().collect();
    let title = item.status.parts.iter().find_map(|part| match part {
        Part::Title(text) => Some(text.clone()),
        _ => None,
    });
    let name = match item.name.as_str() {
        "" => title.unwrap_or_default(),
        name => name.to_string(),
    };
    head.push(Part::Title(name));
    head
}

pub fn queue(before: &[String], now: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = before.iter().filter(|key| now.contains(key)).cloned().collect();
    for key in now {
        if !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

impl App {
    pub(crate) fn index(&self, id: &str) -> Option<usize> {
        self.sources.iter().position(|source| source.id() == id)
    }

    pub(crate) fn plan(&self) -> Vec<Vec<String>> {
        self.layout.clone()
    }

    pub(crate) fn lane_of(&self, id: &str) -> Option<usize> {
        self.lanes.iter().position(|lane| lane.ids.iter().any(|member| member == id))
    }

    pub(crate) fn looked_at(&self, id: &str) -> bool {
        self.card.open && self.lane_of(id) == Some(self.focus)
    }

    pub(crate) fn present(&self, id: &str, now: Instant) -> bool {
        let Some(index) = self.index(id) else {
            return false;
        };
        let pinned = self.pinned.iter().any(|pin| pin == id);
        if pinned {
            return true;
        }
        let source = &self.sources[index];
        let apps = source.apps();
        let away = source.away(now) && !self.looked_at(id);
        if !away && (apps.is_empty() || apps.iter().any(|app| self.presence.running(app))) {
            return true;
        }
        let busy = source.items(now).iter().any(|item| item.busy || item.status.tone == Tone::Attention);
        presence::visible(&apps, |app| self.presence.running(app), pinned, busy, away)
    }

    pub(crate) fn arrange(&mut self, plan: Vec<Vec<String>>) -> Result<()> {
        let mut plan: Vec<Vec<String>> = plan
            .into_iter()
            .map(|lane| lane.into_iter().filter(|id| self.index(id).is_some()).collect::<Vec<_>>())
            .filter(|lane| !lane.is_empty())
            .collect();
        if plan.is_empty() {
            plan.push(vec![FIRST.to_string()]);
        }
        self.layout = plan;
        self.watchers.ensure(&self.layout);
        self.project()
    }

    pub(crate) fn project(&mut self) -> Result<()> {
        let now = Instant::now();
        let visible: Vec<Vec<String>> = self
            .layout
            .iter()
            .map(|lane| lane.iter().filter(|id| self.present(id, now)).cloned().collect::<Vec<_>>())
            .filter(|lane| !lane.is_empty())
            .collect();
        let current: Vec<Vec<String>> = self.lanes.iter().map(|lane| lane.ids.clone()).collect();
        if visible == current {
            return Ok(());
        }
        note!("islands on the dock: {visible:?}");
        let mut old: Vec<Option<Lane>> = std::mem::take(&mut self.lanes).into_iter().map(Some).collect();
        let mut lanes = Vec::new();
        for ids in visible {
            let at = old.iter().position(|lane| lane.as_ref().is_some_and(|lane| lane.key() == ids[0]));
            let lane = match at.and_then(|at| old[at].take()) {
                Some(mut lane) => {
                    lane.ids = ids;
                    lane
                }
                None => {
                    let members: Vec<usize> = ids.iter().filter_map(|id| self.index(id)).collect();
                    let status = self.choice(&members, Instant::now()).status;
                    let at = self.rail_for(&ids[0]);
                    let rail = &self.rails[at];
                    let island = Island::new(
                        &self.comp,
                        &self.shared,
                        rail.painter.clone(),
                        rail.bar.scale,
                        rail.capsule,
                        status,
                        rail.bar.theme.light,
                    )?;
                    Lane { ids, island, current: Vec::new(), rail: at, seat: None, widest: 0.0, visit: None }
                }
            };
            lanes.push(lane);
        }
        self.lanes = lanes;
        self.focus = self.focus.min(self.lanes.len().saturating_sub(1));
        self.arranged = true;
        self.seat()
    }

    pub(crate) fn seat(&mut self) -> Result<()> {
        for rail in &mut self.rails {
            rail.stage.clear()?;
        }
        for (at, rail) in self.rails.iter_mut().enumerate() {
            let islands: Vec<(&str, &Island)> =
                self.lanes.iter().filter(|lane| lane.rail == at).map(|lane| (lane.key(), &lane.island)).collect();
            let mut card = None;
            if at == self.card_rail {
                card = Some(&self.card);
            }
            rail.stage.hold(&islands, card)?;
        }
        Ok(())
    }

    pub(crate) fn join(&mut self, into: &str, id: &str) -> Result<std::result::Result<(), String>> {
        for name in [into, id] {
            if self.index(name).is_none() {
                return Ok(Err(format!("there is no island \"{name}\"")));
            }
        }
        let mut plan = self.plan();
        if let Some(lane) = self.lane_of(id).filter(|lane| self.lanes[*lane].key() == id) {
            let onto = self.lane_of(into).map_or(into, |lane| self.lanes[lane].key()).to_string();
            self.rails[self.lanes[lane].rail].stage.melt(id, &onto);
        }
        if of(&plan, id).is_some_and(|lane| plan[lane].len() == 1) {
            self.set_spot(id, None);
        }
        merge(&mut plan, into, id);
        note!("merged {id} into {into}'s island");
        self.arrange(plan)?;
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn part(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        let mut plan = self.plan();
        let freed = of(&plan, id).map(|lane| plan[lane].clone()).unwrap_or_default();
        let from = self.lane_of(id).map(|lane| (self.lanes[lane].key().to_string(), self.lanes[lane].rail, self.lanes[lane].seat));
        let home = self.spot(id).cloned();
        split(&mut plan, id);
        note!("split {id}'s island apart");
        if let Some((key, rail, Some(seat))) = from {
            let stage = &mut self.rails[rail].stage;
            for member in freed.iter().filter(|member| **member != key) {
                stage.bud(member, &key, seat.centre());
            }
        }
        self.arrange(plan)?;
        if let Some(home) = home {
            for member in &freed {
                self.set_spot(member, Some(home.clone()));
            }
        }
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn unplace(&mut self, id: &str) -> std::result::Result<(), String> {
        if self.index(id).is_none() {
            return Err(format!("there is no island \"{id}\""));
        }
        self.set_spot(id, None);
        note!("{id} goes back to the row");
        self.arranged = true;
        self.keep();
        Ok(())
    }

    pub(crate) fn show(&mut self, id: &str) -> Result<std::result::Result<(), String>> {
        if self.index(id).is_none() {
            return Ok(Err(format!("there is no island \"{id}\"")));
        }
        let mut plan = self.plan();
        if of(&plan, id).is_some() && self.lane_of(id).is_none() {
            self.pinned.push(id.to_string());
            note!("keep {id} on the dock while its app is closed");
            self.project()?;
            self.keep();
            return Ok(Ok(()));
        }
        toggle(&mut plan, id);
        self.pinned.retain(|pin| pin != id || of(&plan, id).is_some());
        if plan.is_empty() {
            return Ok(Err("Show another marble first: one has to stay on the taskbar".into()));
        }
        note!("show {id}: {}", of(&plan, id).is_some());
        self.arrange(plan)?;
        self.keep();
        Ok(Ok(()))
    }

    pub(crate) fn pin(&mut self, id: &str) -> std::result::Result<(), String> {
        if self.index(id).is_none() {
            return Err(format!("there is no island \"{id}\""));
        }
        match self.pinned.iter().position(|pin| pin == id) {
            Some(at) => {
                self.pinned.remove(at);
            }
            None => self.pinned.push(id.to_string()),
        }
        note!("{id} kept on the dock: {}", self.pinned.iter().any(|pin| pin == id));
        self.keep();
        Ok(())
    }

    pub(crate) fn adopt(&mut self, before: &[String]) -> Result<()> {
        let fresh: Vec<String> = self
            .sources
            .iter()
            .filter(|source| !source.widget())
            .map(|source| source.id().to_string())
            .filter(|id| !before.contains(id))
            .collect();
        if fresh.is_empty() {
            return Ok(());
        }
        let mut plan = self.plan();
        for id in fresh {
            plan.push(vec![id]);
        }
        self.arrange(plan)?;
        self.keep();
        Ok(())
    }

    pub(crate) fn point(&mut self, lane: usize) {
        let Some((key, rail)) = self.lanes.get(lane).map(|lane| (lane.key().to_string(), lane.rail)) else {
            return;
        };
        self.focus = lane;
        self.rails[rail].stage.focus(&key);
    }

    pub(crate) fn members(&self, lane: usize) -> Vec<usize> {
        let Some(lane) = self.lanes.get(lane) else {
            return Vec::new();
        };
        lane.ids.iter().filter_map(|id| self.index(id)).collect()
    }

    pub(crate) fn route<'a>(&self, key: &'a str) -> (usize, &'a str) {
        let fallback = self.members(self.focus).first().copied().unwrap_or(0);
        let Some((id, rest)) = key.split_once('|') else {
            return (fallback, key);
        };
        match self.index(id) {
            Some(index) => (index, rest),
            None => (fallback, key),
        }
    }

    pub(crate) fn list_view(&self, content: &mut Content) -> usize {
        let now = Instant::now();
        let page = page_list(content, self.list_page, |index, sections| {
            let source = &self.sources[index];
            (source.title().to_owned(), source.list_header(now, sections))
        });
        if let Some(index) = content.page_owner {
            content.pager = self.sources[index].pager(now);
        }
        page
    }

    pub(crate) fn session_view(&self, content: &mut Content) -> Option<usize> {
        page_sessions(content, self.session_page, self.lanes.get(self.focus).is_some_and(|lane| lane.ids.len() > 1))
    }

    pub(crate) fn lane_content(&self, lane: usize, now: Instant, alert: bool) -> Content {
        let members = self.members(lane);
        let Some(&first) = members.first() else {
            return Content::empty();
        };
        let mut content = Content::empty();
        let mut prepare = |index: usize, group: Vec<Section>, compact: bool| {
            let source = &self.sources[index];
            let group: Vec<_> = group.into_iter().map(|section| tidy(section, source.id(), &self.asking, compact)).collect();
            if source.rests()
                && matches!(&group[..], [Section::Notes(notes)] if !notes.is_empty() && notes.iter().all(|n| n.key.is_empty()))
            {
                content.seen_on_open.push((index, format!("{}|", source.id())));
            }
            group
        };
        if members.len() == 1 {
            let source = &self.sources[first];
            content.head = self.glyph(first, now);
            content.head.push(Part::Title(source.title().to_string()));
            content.tail = source.header(now);
            content.sections = prepare(first, source.sections(now), false);
            if list_size(&content.sections).1 > 1 {
                content.members.push((first, 0..content.sections.len()));
            }
            content.pager = source.pager(now);
        } else {
            let titles: Vec<_> = members.iter().map(|&index| self.sources[index].title()).collect();
            content.head.push(Part::Title(titles.join(" · ")));
            let groups: Vec<_> = members
                .iter()
                .filter_map(|&index| {
                    let mut group = self.sources[index].sections(now);
                    group.retain(|section| !section.is_empty());
                    (!group.is_empty()).then_some((index, group))
                })
                .collect();
            let split = (groups.len() > 1 && groups.iter().flat_map(|(_, g)| g).map(room_for).sum::<usize>() > GROUP_ROWS)
                || groups.iter().any(|(_, group)| list_size(group).1 > 1);
            let overview = groups.len() > 1 && !split;
            if let [(index, _)] = groups.as_slice() {
                content.page_owner = Some(*index);
                content.tail = self.sources[*index].header(now);
            }
            let mut groups: Vec<_> = groups
                .into_iter()
                .map(|(index, group)| {
                    let detail = split || (overview && (group.iter().any(needs_detail) || self.sources[index].pager(now).is_some()));
                    (index, prepare(index, group, overview && self.list_page == 0), detail)
                })
                .collect();
            groups.sort_by_key(|(_, group, _)| decision_order(group, &self.asking));
            for (index, group, detail) in groups {
                let start = content.sections.len();
                content.sections.extend(group);
                if detail {
                    content.members.push((index, start..content.sections.len()));
                }
            }
            if overview && !content.members.is_empty() {
                content.overview_end = Some(content.sections.len());
            }
        }
        if let Some(game) = self.game_name().filter(|_| !self.lit(lane)) {
            content.sections.push(crate::rest::economy_note(game));
        }
        content.asked = question(&content.sections, alert, &self.heeded).map(|(item, ask, of)| Asked {
            key: item.key.clone(),
            follow_up: item.row.detail.clone().filter(|_| item.row.dismissible),
            head: heading(item),
            ask: ask.clone(),
            since: self.since.get(&item.key).copied().unwrap_or(now),
            of,
        });
        if alert {
            content.noted = members.iter().find_map(|&index| self.noted(index, now));
        }
        content.logos = self.logos(&members, now);
        content.gear = !self.gear_for(lane).is_empty();
        content.floor = self.lanes.get(lane).and_then(|lane| lane.seat).map_or(0.0, |seat| seat.length);
        content.steady = members.iter().any(|&index| self.sources[index].steady());
        content
    }

    fn logos(&self, members: &[usize], now: Instant) -> Vec<Arc<Icon>> {
        let glyphs = members.iter().flat_map(|&index| self.glyph(index, now));
        glyphs
            .filter_map(|part| match part {
                Part::Glyph(Glyph::Icon(icon), _) => Some(icon),
                _ => None,
            })
            .collect()
    }

    fn glyph(&self, index: usize, now: Instant) -> Vec<Part> {
        self.sources[index].idle(now).parts.into_iter().take(1).filter(|part| matches!(part, Part::Glyph(..))).collect()
    }

    fn noted(&self, index: usize, now: Instant) -> Option<Noted> {
        let source = &self.sources[index];
        let notice = source.notice(now)?;
        let mut head = self.glyph(index, now);
        head.push(Part::Title(notice.name));
        Some(Noted { key: format!("{}|{}", source.id(), notice.key), head, chip: notice.chip, text: notice.text, join: notice.join })
    }

    pub(crate) fn keep(&self) {
        let mut all = match settings::load() {
            Value::Object(saved) => saved,
            _ => Map::new(),
        };
        for source in &self.sources {
            let values = source.settings();
            if !values.is_null() {
                all.insert(source.id().to_string(), values);
            }
        }
        let dock = json!({
            "lanes": self.plan(),
            "spots": spot::store(&self.spots),
            "pinned": self.pinned,
            "auto_detect": self.auto_detect,
            "refresh": self.refreshers.store(),
        });
        all.insert(DOCK.to_string(), dock);
        settings::store(&all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(lanes: &[Vec<String>]) -> Vec<Vec<&str>> {
        lanes.iter().map(|lane| lane.iter().map(String::as_str).collect()).collect()
    }

    fn lanes(list: &[&[&str]]) -> Vec<Vec<String>> {
        list.iter().map(|lane| lane.iter().map(|id| id.to_string()).collect()).collect()
    }

    #[test]
    fn showing_adds_an_island_at_the_end_and_again_hides_it() {
        let mut row = lanes(&[&["claude"]]);
        toggle(&mut row, "clocks");
        toggle(&mut row, "markets");
        assert_eq!(ids(&row), [vec!["claude"], vec!["clocks"], vec!["markets"]]);
        toggle(&mut row, "clocks");
        assert_eq!(ids(&row), [vec!["claude"], vec!["markets"]]);
    }

    #[test]
    fn merging_pulls_an_island_into_another_one_in_order() {
        let mut row = lanes(&[&["claude"], &["clocks"], &["markets"]]);
        merge(&mut row, "claude", "markets");
        merge(&mut row, "claude", "clocks");
        assert_eq!(ids(&row), [vec!["claude", "markets", "clocks"]]);
    }

    #[test]
    fn merging_a_hidden_island_shows_it_inside_the_other() {
        let mut row = lanes(&[&["claude"]]);
        merge(&mut row, "claude", "calendar");
        assert_eq!(ids(&row), [vec!["claude", "calendar"]]);
    }

    #[test]
    fn pulling_one_member_out_leaves_the_rest_together() {
        let mut row = lanes(&[&["a", "b", "c"], &["d"]]);
        detach(&mut row, "b");
        assert_eq!(ids(&row), [vec!["a", "c"], vec!["b"], vec!["d"]]);
        detach(&mut row, "a");
        assert_eq!(ids(&row), [vec!["c"], vec!["a"], vec!["b"], vec!["d"]]);
        detach(&mut row, "d");
        assert_eq!(ids(&row).len(), 4, "an island on its own has nothing to leave");
    }

    #[test]
    fn splitting_frees_every_member_where_the_island_was() {
        let mut row = lanes(&[&["a", "b", "c"], &["d"]]);
        split(&mut row, "b");
        assert_eq!(ids(&row), [vec!["a"], vec!["b"], vec!["c"], vec!["d"]]);
        assert_eq!(of(&row, "c"), Some(2));
    }

    fn row(key: &str, tone: crate::status::Tone) -> Item {
        Item {
            key: key.into(),
            status: crate::status::Status::new(tone, Vec::new()),
            busy: false,
            source: "",
            name: String::new(),
            activity: None,
            row: Default::default(),
            ask: None,
        }
    }

    fn keys(section: &Section) -> Vec<String> {
        let Section::Rows(items) = section else {
            return Vec::new();
        };
        items.iter().map(|item| item.key.clone()).collect()
    }

    #[test]
    fn decisions_wait_their_turn_in_the_order_they_arrived() {
        let queue = queue(&["a|old".into(), "a|gone".into()], vec!["a|new".into(), "a|old".into()]);
        assert_eq!(queue, ["a|old", "a|new"]);
        use crate::status::Tone::{Attention, Calm};
        let rows = Section::Rows(vec![row("calm", Calm), row("new", Attention), row("old", Attention)]);
        assert_eq!(keys(&tidy(rows, "a", &queue, false)), ["a|old", "a|new", "a|calm"]);
    }

    fn asking(key: &str, held: bool) -> Item {
        let mut item = row(key, crate::status::Tone::Attention);
        item.ask = Some(Ask { text: "Run it?".into(), options: vec!["Yes".into()], held, ..Ask::default() });
        item
    }

    #[test]
    fn the_card_turns_into_the_question_that_called_it_or_one_that_holds_claude() {
        use crate::status::Tone::Calm;
        let rows = vec![Section::Rows(vec![asking("closing", false), asking("permission", true), row("calm", Calm)])];
        let (item, _, of) = question(&rows, true, &HashSet::new()).expect("a question that just arrived fills the card");
        assert_eq!((item.key.as_str(), of), ("closing", 2));
        let (item, _, of) = question(&rows, false, &HashSet::new()).expect("a held prompt fills the card on hover");
        assert_eq!((item.key.as_str(), of), ("permission", 1));
        let closing = vec![Section::Rows(vec![asking("closing", false)])];
        assert!(question(&closing, false, &HashSet::new()).is_none(), "an old closing question leaves the session list on hover");
    }

    #[test]
    fn a_live_request_precedes_old_follow_ups_even_on_a_merged_marble() {
        let mut follow_up = asking("codex|old", false);
        follow_up.row.dismissible = true;
        let rows = vec![Section::Rows(vec![follow_up]), Section::Rows(vec![asking("claude|live", true)])];
        let (first, _, count) = question(&rows, true, &HashSet::new()).unwrap();
        assert_eq!((first.key.as_str(), count), ("claude|live", 2));
    }

    #[test]
    fn a_dismissed_question_never_takes_the_card_again() {
        let rows = vec![Section::Rows(vec![asking("a|old", true), asking("a|new", false)])];
        let heeded = HashSet::from(["a|old".to_string()]);
        let (item, _, of) = question(&rows, true, &heeded).expect("the new question still calls the card");
        assert_eq!((item.key.as_str(), of), ("a|new", 1));
        assert!(question(&rows, false, &heeded).is_none(), "a hover does not bring the dismissed prompt back");
    }

    #[test]
    fn a_calm_offer_stays_a_row_even_when_the_card_is_called() {
        let mut offer = asking("connect", false);
        offer.status.tone = crate::status::Tone::Calm;
        let rows = vec![Section::Rows(vec![offer])];
        assert!(question(&rows, true, &HashSet::new()).is_none());
        assert!(question(&rows, false, &HashSet::new()).is_none());
    }

    #[test]
    fn the_question_card_is_titled_with_the_session_name() {
        let mut item = asking("s", true);
        item.status.parts =
            vec![Part::Glyph(crate::status::Glyph::Spark, crate::draw::Rgba(1.0, 0.5, 0.0, 1.0)), Part::Title("folder".into())];
        assert_eq!(heading(&item)[1], Part::Title("folder".into()));
        item.name = "Fix the hover".into();
        assert_eq!(heading(&item)[1], Part::Title("Fix the hover".into()));
        assert!(matches!(heading(&item)[0], Part::Glyph(..)));
    }

    #[test]
    fn list_pages_show_every_row_and_event_once_and_keep_other_members_unseen() {
        let header = |index: usize, _: &[Section]| (index.to_string(), vec![]);
        for total in 1..=32 {
            let keys: Vec<_> = (0..total).map(|n| n.to_string()).collect();
            let items = Section::Rows(keys.iter().map(|key| row(key, Tone::Calm)).collect());
            let agenda = Section::Agenda(keys.iter().map(|key| crate::status::Slot { key: key.clone(), ..Default::default() }).collect());
            let notes = Section::Notes(vec![crate::status::Note { key: String::new(), heading: false, text: "Digest".into() }]);
            let full = Content {
                sections: vec![items, agenda, notes],
                members: vec![(0, 0..1), (1, 1..2), (2, 2..3)],
                seen_on_open: vec![(2, "digest|".into())],
                ..Content::empty()
            };
            let pages = keys.len().div_ceil(crate::card::ROWS);
            let mut rows = Vec::new();
            let mut slots = Vec::new();
            let mut previous = usize::MAX;
            for page in 0..pages * 2 {
                let mut card = full.clone();
                assert_eq!(page_list(&mut card, page, header), page);
                assert!(card.list.as_ref().unwrap().forward);
                assert!(card.seen_on_open.is_empty());
                let len = match &card.sections[..] {
                    [Section::Rows(items)] if page < pages => {
                        rows.extend(items.iter().map(|item| item.key.clone()));
                        items.len()
                    }
                    [Section::Agenda(events)] if page >= pages => {
                        slots.extend(events.iter().map(|slot| slot.key.clone()));
                        events.len()
                    }
                    _ => panic!("a page belongs to one member"),
                };
                assert!((1..=crate::card::ROWS).contains(&len));
                assert!(page == pages || len <= previous, "the largest page comes first");
                previous = len;
            }
            assert_eq!(rows, keys);
            assert_eq!(slots, keys);
            let mut last = full.clone();
            assert_eq!(page_list(&mut last, usize::MAX, header), pages * 2);
            assert!(!last.list.unwrap().forward);
            assert_eq!(last.seen_on_open, full.seen_on_open);
            assert!(matches!(&last.sections[..], [Section::Notes(_)]));
        }
    }

    #[test]
    fn a_merged_island_keeps_a_few_rows_of_each_member() {
        use crate::status::Tone::Calm;
        let rows = Section::Rows((0..5).map(|n| row(&n.to_string(), Calm)).collect());
        assert_eq!(keys(&tidy(rows.clone(), "x", &[], true)).len(), ROWS_EACH);
        assert_eq!(keys(&tidy(rows, "x", &[], false)).len(), 5);
        let tile = crate::status::Tile {
            key: "btc".into(),
            label: String::new(),
            value: String::new(),
            note: String::new(),
            tone: Calm,
            clickable: true,
        };
        let Section::Tiles(tiles) = tidy(Section::Tiles(vec![tile]), "markets", &[], true) else {
            panic!("tiles stay tiles");
        };
        assert_eq!(tiles[0].key, "markets|btc");
        let hero = crate::status::Hero {
            key: "hero".into(),
            value: "$4,486".into(),
            note: String::new(),
            badge: String::new(),
            series: vec![1.0, 2.0],
            style: crate::status::SeriesStyle::Bars,
            accent: None,
            clickable: true,
        };
        let Section::Hero(h) = tidy(Section::Hero(Box::new(hero)), "sales", &[], true) else {
            panic!("hero stays hero");
        };
        assert_eq!(h.key, "sales|hero");
        let bar_rows = (0..5)
            .map(|n| crate::status::BarRow {
                key: format!("r{n}"),
                label: "Item".into(),
                detail: String::new(),
                value: "$10".into(),
                fill: Some(0.5),
                clickable: true,
            })
            .collect();
        let Section::Bars(bars) =
            tidy(Section::Bars(crate::status::BarList { heading: String::new(), rows: bar_rows, accent: None }), "sales", &[], true)
        else {
            panic!("bars stay bars");
        };
        assert_eq!(bars.rows.len(), ROWS_EACH);
        assert_eq!(bars.rows[0].key, "sales|r0");
    }

    #[test]
    fn a_merged_agenda_keeps_its_all_day_chips_and_a_few_timed_lines() {
        let slot = |key: &str, all_day: bool| crate::status::Slot { key: key.into(), all_day, ..Default::default() };
        let slots = vec![slot("a", false), slot("holiday", true), slot("b", false), slot("c", false), slot("home", true), slot("d", false)];
        let Section::Agenda(kept) = tidy(Section::Agenda(slots), "calendar", &[], true) else {
            panic!("an agenda stays an agenda");
        };
        let keys: Vec<&str> = kept.iter().map(|slot| slot.key.as_str()).collect();
        assert_eq!(keys, ["calendar|a", "calendar|holiday", "calendar|b", "calendar|c", "calendar|home"]);
    }

    #[test]
    fn saved_lanes_win_and_old_groups_are_brought_over() {
        let saved = json!({ "dock": { "lanes": [["clocks"], ["claude", "markets"], []] } });
        assert_eq!(ids(&load(&saved)), [vec!["clocks"], vec!["claude", "markets"]]);
        let old = json!({ "dock": { "groups": [["clocks", "markets"], ["calendar"]] } });
        assert_eq!(ids(&load(&old)), [vec!["claude"], vec!["clocks", "markets"]]);
        assert_eq!(ids(&load(&Value::Null)), [vec!["claude"]]);
    }

    #[test]
    fn merged_checklist_prioritizes_failed_and_active_items_and_prefixes_section_keys() {
        let item =
            |key: &str, state: CheckState| CheckItem { key: key.into(), label: key.into(), state, tag: String::new(), clickable: true };
        let list = crate::status::Checklist {
            heading: "Plan".into(),
            detail: "2/5".into(),
            items: vec![
                item("d1", CheckState::Done),
                item("a1", CheckState::Active),
                item("p1", CheckState::Pending),
                item("f1", CheckState::Failed),
                item("d2", CheckState::Done),
            ],
            accent: None,
        };
        let Section::Checklist(kept) = tidy(Section::Checklist(Box::new(list)), "ci", &[], true) else {
            panic!("checklist stays checklist");
        };
        let kept_keys: Vec<&str> = kept.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(kept_keys, ["ci|a1", "ci|p1", "ci|f1"]);

        let phases = crate::status::Phases {
            key: "phases".into(),
            label: "Build".into(),
            detail: String::new(),
            eta: String::new(),
            steps: 3,
            current: 1,
            progress: 0.5,
            badges: Vec::new(),
            action: String::new(),
            accent: None,
            clickable: true,
        };
        let Section::Phases(p) = tidy(Section::Phases(Box::new(phases)), "ci", &[], true) else {
            panic!("phases stay phases");
        };
        assert_eq!(p.key, "ci|phases");

        let callout = crate::status::Callout {
            key: "callout".into(),
            eyebrow: String::new(),
            title: "Report".into(),
            text: String::new(),
            badge: String::new(),
            state: crate::status::CalloutState::Calm,
            accent: None,
            clickable: true,
        };
        let Section::Callout(c) = tidy(Section::Callout(Box::new(callout)), "ci", &[], true) else {
            panic!("callout stays callout");
        };
        assert_eq!(c.key, "ci|callout");
    }
}
