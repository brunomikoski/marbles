use std::time::Instant;

use serde_json::{json, Map, Value};
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_CLOSE};

use crate::card::Hit;
use crate::draft::{Edit, Stroke};
use crate::group::Lane;
use crate::machine;
use crate::menu::Answer;
use crate::spot::{Seat, Spot};
use crate::status::{CalloutState, CheckState, Item, Part, Section, SeriesStyle, Status};
use crate::update;
use crate::{App, CLOSE_MS};

impl App {
    pub(crate) fn control(&mut self, path: &str, body: &[u8]) -> Result<bool> {
        let (command, query) = path.split_once('?').unwrap_or((path, ""));
        match command {
            "state" => {}
            "type" => {
                if self.focus_field(false)? {
                    self.stroke(Stroke::Edit(Edit::Type(String::from_utf8_lossy(body).into_owned())))?;
                }
            }
            "key" => {
                let stroke = param(query, "name").and_then(|name| Stroke::named(&name));
                if let Some(stroke) = stroke.filter(|_| self.card.field_key().is_some()) {
                    self.focus_field(false)?;
                    self.stroke(stroke)?;
                }
            }
            "card/close" => self.close_card()?,
            "hello" => {
                if self.lanes.get(self.focus).is_some() {
                    self.summon(self.focus)?;
                }
            }
            "card/turn" => {
                let step = param(query, "step").and_then(|step| step.parse().ok()).unwrap_or(0);
                self.turn_card(step)?;
            }
            "quit" => unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? },
            "press" => {
                let key = param(query, "key").unwrap_or_default();
                let answer = param(query, "answer").and_then(|a| a.parse().ok());
                let value = param(query, "value").and_then(|v| v.parse().ok());
                let hit = match (answer, value) {
                    (Some(index), _) => Hit::Answer(key, index),
                    (None, Some(value)) => Hit::Slide(key, value),
                    (None, None) if self.card.presses(&key) => Hit::Press(key),
                    (None, None) => Hit::Open(key),
                };
                self.choose(hit)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(crate) fn place_route(&mut self, path: &str) -> Result<Option<Answer>> {
        let (command, query) = path.split_once('?').unwrap_or((path, ""));
        let outcome = match command {
            "move" => self.move_island(query)?,
            "pointer" => self.pointer(query)?,
            "card/open" => self.open_card_of(query)?,
            _ => return Ok(None),
        };
        match outcome {
            Ok(()) => Ok(Some(Answer::State)),
            Err(reason) => Ok(Some(Answer::Now(json!({ "error": reason }).to_string()))),
        }
    }

    fn open_card_of(&mut self, query: &str) -> Result<std::result::Result<(), String>> {
        let Some(id) = param(query, "island") else {
            self.open_card()?;
            return Ok(Ok(()));
        };
        if self.index(&id).is_none() {
            return Ok(Err(format!("there is no island \"{id}\"")));
        }
        let Some(lane) = self.lane_of(&id) else {
            return Ok(Err(format!("\"{id}\" is not on the taskbar: tick it under Show first (marbles-cli pick show:{id})")));
        };
        self.summon(lane)?;
        Ok(Ok(()))
    }

    fn bar_named(&self, name: &str) -> Option<usize> {
        if let Ok(at) = name.parse::<usize>() {
            return Some(at).filter(|at| *at < self.rails.len());
        }
        let name = name.to_lowercase();
        self.rails.iter().position(|rail| [&rail.bar.screen, &rail.bar.id].iter().any(|id| id.to_lowercase().ends_with(&name)))
    }

    fn move_island(&mut self, query: &str) -> Result<std::result::Result<(), String>> {
        let id = param(query, "island").unwrap_or_default();
        if self.index(&id).is_none() {
            return Ok(Err(format!("there is no island \"{id}\"")));
        }
        let x = param(query, "x").unwrap_or_default();
        if x == "auto" {
            self.set_spot(&id, None);
            note!("{id} goes back to the row");
            self.keep();
            self.place(self.statuses())?;
            return Ok(Ok(()));
        }
        let Ok(offset) = x.parse::<f32>() else {
            let reason = format!(
                "\"{x}\" is not a place: give pixels from the start of the taskbar, a negative number to count from its end, or auto"
            );
            return Ok(Err(reason));
        };
        let mut rail = self.lane_of(&id).map_or(0, |lane| self.lanes[lane].rail);
        if let Some(name) = param(query, "bar") {
            let Some(found) = self.bar_named(&name) else {
                return Ok(Err(format!("there is no taskbar \"{name}\": marbles-cli state lists them under bars")));
            };
            rail = found;
        }
        if !self.rails[rail].read {
            return Ok(Err("the dock is still reading that taskbar: try again in a moment".into()));
        }
        let before = self.spot(&id).cloned();
        let spot = Spot { bar: self.rails[rail].bar.id.clone(), from_end: x.starts_with('-'), offset: offset.abs() };
        self.set_spot(&id, Some(spot.clone()));
        let Some(lane) = self.lane_of(&id) else {
            self.keep();
            return Ok(Ok(()));
        };
        self.look(rail);
        self.rehome()?;
        let bar = &self.rails[rail].bar;
        let size = self.lanes[lane].seat.map_or(self.rails[rail].capsule, |seat| seat.length);
        let centre = spot.wish(bar.length(&bar.rect()?) as f32, size, bar.scale) + size / 2.0;
        self.put(lane, centre)?;
        if self.lanes[lane].seat.is_some() {
            return Ok(Ok(()));
        }
        self.set_spot(&id, before);
        self.keep();
        self.place(self.statuses())?;
        Ok(Err("that taskbar has no free space for an island".into()))
    }

    fn pointer(&mut self, query: &str) -> Result<std::result::Result<(), String>> {
        let number = |name: &str| param(query, name).and_then(|text| text.parse::<i32>().ok()).unwrap_or_default();
        let point = POINT { x: number("x"), y: number("y") };
        if self.sheet.is_open() {
            return self.point_sheet(query, point);
        }
        match param(query, "do").as_deref() {
            Some("down") => {
                let Some(rail) = self.rail_under(point) else {
                    return Ok(Err("that point is on no screen with a taskbar".into()));
                };
                self.press(rail, point, true)?;
                if self.grab.is_none() {
                    return Ok(Err("there is no island at that point".into()));
                }
            }
            Some("move") => self.drag(point)?,
            Some("up") => self.release(true)?,
            Some("hold") => self.hold()?,
            _ => return Ok(Err("pointer takes down, move, up or hold".into())),
        }
        Ok(Ok(()))
    }

    fn point_sheet(&mut self, query: &str, at: POINT) -> Result<std::result::Result<(), String>> {
        let (x, y) = self.sheet.local(at);
        match param(query, "do").as_deref() {
            Some("down") => {
                if self.sheet.press(x, y, true)? {
                    self.linger(CLOSE_MS);
                }
            }
            Some("move") => self.sheet.hover(x, y)?,
            Some("up") => {
                let (x, y) = match param(query, "x") {
                    Some(_) => (x, y),
                    None => self.sheet.last_pointer(),
                };
                self.sheet_click(x, y)?;
            }
            _ => return Ok(Err("while the settings popup is open, pointer takes down, move or up".into())),
        }
        Ok(Ok(()))
    }

    pub(crate) fn seat_rect(&self, lane: &Lane) -> Option<RECT> {
        let rail = &self.rails[lane.rail];
        if !rail.shown {
            return None;
        }
        let seat = lane.seat?;
        let bar = rail.bar.rect().ok()?;
        Some(rail.bar.place(&bar, seat.along.floor() as i32, seat.length.ceil() as i32))
    }

    fn marble_buttons(&self, lane: &Lane) -> Vec<Value> {
        let buttons = lane.island.buttons().unwrap_or_default();
        let points = self.marble_points(lane, buttons.iter().map(|(_, offset)| *offset));
        buttons.iter().zip(points).map(|((button, _), at)| json!({ "key": button.key, "live": button.live, "at": at })).collect()
    }

    fn marble_points(&self, lane: &Lane, offsets: impl IntoIterator<Item = f32>) -> Vec<[i32; 2]> {
        let Some(seat) = self.seat_rect(lane) else {
            return Vec::new();
        };
        let (x, y) = ((seat.left + seat.right) / 2, (seat.top + seat.bottom) / 2);
        let horizontal = self.rails[lane.rail].bar.horizontal();
        let point = |offset: f32| match horizontal {
            true => [x + offset.round() as i32, y],
            false => [x, y + offset.round() as i32],
        };
        offsets.into_iter().map(point).collect()
    }

    pub(crate) fn state(&self) -> Value {
        let home = self.home();
        let island = self
            .lanes
            .iter()
            .filter(|lane| lane.rail == home)
            .filter_map(|lane| self.seat_rect(lane))
            .reduce(|a, b| RECT {
                left: a.left.min(b.left),
                top: a.top.min(b.top),
                right: a.right.max(b.right),
                bottom: a.bottom.max(b.bottom),
            })
            .map(rect);
        let card = self.card.open.then(|| {
            let mut r = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.card.hwnd(), &mut r);
            }
            rect(r)
        });
        let content = self.content(Instant::now());
        let items: Vec<Value> = content.items().iter().map(item).collect();
        let sections: Vec<Value> = content.sections.iter().map(section).collect();
        let focus = self.lanes.get(self.focus);
        json!({
            "source": focus.map(|lane| lane.key()),
            "sources": self.sources.iter().map(|s| s.id()).collect::<Vec<_>>(),
            "paused": self.paused,
            "quiet": crate::quiet::Quiet::read().quiet(),
            "resting": self.rest.map(crate::rest::Rest::word),
            "hardware": self.hardware_state.map(|(measuring, fast)| json!({ "measuring": measuring, "fast": fast })),
            "refresh": self.refreshers.describe(Instant::now()),
            "packages_folder": crate::catalog::packages_dir().map(|dir| dir.display().to_string()),
            "bars": self.bars(),
            "held": self.grab.as_ref().filter(|grab| grab.moved).map(|grab| grab.key.clone()),
            "floating": self.grab.as_ref().is_some_and(|grab| grab.moved && !grab.out && grab.slot.is_none() && grab.onto.is_none()),
            "removing": self.grab.as_ref().is_some_and(|grab| grab.moved && grab.out),
            "lanes": self.plan(),
            "visible": self.lanes.iter().map(|lane| lane.ids.clone()).collect::<Vec<_>>(),
            "pinned": self.pinned,
            "running": self.presence.names(),
            "detected": self.detected,
            "islands": self.islands(true),
            "island": { "shown": self.shown(), "rect": island, "status": focus.map(|lane| status(lane.island.status())) },
            "card": {
                "open": self.card.open,
                "rect": card,
                "question": content.asked.as_ref().map(|asked| asked.key.clone()),
                "result": self.outcome.as_ref().map(|outcome| outcome.title.clone()),
                "page": content.pager.as_ref().map(|pager| json!({ "title": pager.title, "detail": pager.detail, "back": pager.back, "forward": pager.forward })),
                "notice": content.noted.as_ref().map(|noted| json!({ "key": noted.key, "chip": noted.chip, "text": noted.text, "join": noted.join })),
                "typing": self.card.typing(),
                "sending": self.card.sending(),
                "painted": self.card.painted().map(|(key, text)| (key.to_string(), json!(text))).collect::<serde_json::Map<_, _>>(),
            },
            "menu": self.popup.describe(),
            "settings": self.sheet.describe(),
            "current": focus.and_then(|lane| lane.current.iter().flatten().next().cloned()),
            "items": items,
            "sections": sections,
            "queue": self.asking,
        })
    }

    pub(crate) fn setup(&self) -> Value {
        let marbles: Map<String, Value> = self
            .sources
            .iter()
            .map(|source| (source.id().to_string(), plain(&source.settings())))
            .filter(|(_, values)| !values.is_null())
            .collect();
        json!({
            "version": update::VERSION,
            "channel": update::channel(),
            "pc": machine::describe(),
            "bars": self.bars(),
            "lanes": self.plan(),
            "visible": self.lanes.iter().map(|lane| lane.ids.clone()).collect::<Vec<_>>(),
            "islands": self.islands(false),
            "pinned": self.pinned,
            "sources": self.sources.iter().map(|s| s.id()).collect::<Vec<_>>(),
            "packages": self.packages,
            "settings": marbles,
            "running": self.presence.names(),
            "detected": self.detected,
            "paused": self.paused,
            "auto_detect": self.auto_detect,
        })
    }

    fn bars(&self) -> Vec<Value> {
        self.rails
            .iter()
            .map(|rail| {
                let bar = rail.bar.rect().unwrap_or_default();
                let free: Option<Vec<Value>> = rail.read.then(|| {
                    let spans = rail.open_spans();
                    spans.iter().map(|(start, end)| rect(rail.bar.place(&bar, *start as i32, (*end - *start) as i32))).collect()
                });
                json!({
                    "id": rail.bar.id,
                    "screen": rail.bar.screen,
                    "rect": rect(bar),
                    "edge": format!("{:?}", rail.bar.edge),
                    "scale": rail.bar.scale,
                    "shown": rail.shown,
                    "free": free,
                })
            })
            .collect()
    }

    fn islands(&self, told: bool) -> Vec<Value> {
        self.lanes
            .iter()
            .enumerate()
            .map(|(at, lane)| {
                let spot = self.spot(lane.key());
                let seat = self.seat_rect(lane);
                let full = self.widths(at, lane.island.status()).map_or(0.0, |(_, full)| full);
                let mut island = json!({
                    "ids": lane.ids,
                    "bar": self.rails[lane.rail].bar.id,
                    "rect": seat.map(rect),
                    "round": seat.is_some() && squeezed(lane.seat, full),
                    "placed": spot.is_some(),
                    "visiting": lane.visit.as_ref().map(|visit| visit.bar.clone()),
                    "spinning": lane.island.spinning(),
                    "lit": self.lit(at),
                });
                if told {
                    island["status"] = status(lane.island.status());
                    island["painted"] = status(lane.island.painted());
                    island["buttons"] = json!(self.marble_buttons(lane));
                    island["seams"] = json!(self.marble_points(lane, lane.island.seams().unwrap_or_default()));
                }
                island
            })
            .collect()
    }
}

fn plain(values: &Value) -> Value {
    let Some(values) = values.as_object() else {
        return Value::Null;
    };
    let kept: Map<String, Value> = values
        .iter()
        .map(|(key, value)| match value {
            Value::Bool(_) | Value::Number(_) => (key.clone(), value.clone()),
            _ => (key.clone(), json!("set")),
        })
        .collect();
    Value::Object(kept)
}

fn rect(r: RECT) -> Value {
    json!([r.left, r.top, r.right, r.bottom])
}

fn squeezed(seat: Option<Seat>, full: f32) -> bool {
    seat.is_some_and(|seat| seat.length + 0.5 < full)
}

fn status(s: &Status) -> Value {
    let texts: Vec<&str> = s
        .parts
        .iter()
        .filter_map(|part| match part {
            Part::Title(text) | Part::Detail(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    json!({ "tone": format!("{:?}", s.tone), "texts": texts, "old": s.old.contains(&true) })
}

fn item(i: &Item) -> Value {
    json!({
        "key": i.key,
        "status": status(&i.status.clone().conform()),
        "busy": i.busy,
        "source": i.source,
        "name": i.name,
        "activity": i.activity,
        "ask": i.ask.as_ref().map(|a| json!({ "text": a.text, "code": a.code, "options": a.options, "step": a.step, "confirm": a.confirm, "picked": a.picked })),
    })
}

fn section(s: &Section) -> Value {
    match s {
        Section::Hero(h) => json!({
            "hero": {
                "key": h.key,
                "value": h.value,
                "note": h.note,
                "badge": h.badge,
                "series": h.series,
                "style": match h.style {
                    SeriesStyle::Bars => "bars",
                    SeriesStyle::Line => "line",
                },
            }
        }),
        Section::Weather(w) => json!({
            "weather": {
                "key": w.key,
                "sky": format!("{:?}", w.sky),
                "animate": w.animate,
                "location": w.location,
                "condition": w.condition,
                "temp": w.temp,
                "feels_like": w.feels_like,
                "range": w.range,
                "metrics": w.metrics.len(),
                "hourly": w.hourly.len(),
                "daily": w.daily.len(),
            }
        }),
        Section::Rows(items) => json!({ "rows": items.iter().map(|i| i.key.clone()).collect::<Vec<_>>() }),
        Section::Agenda(slots) => json!({
            "agenda": slots
                .iter()
                .map(|s| {
                    let mut obj = json!({ "key": s.key, "when": s.when, "name": s.name, "note": s.note, "hot": s.hot, "all_day": s.all_day, "span": s.span });
                    if let Some(map) = obj.as_object_mut() {
                        if !s.range.is_empty() {
                            map.insert("range".into(), json!(s.range));
                        }
                        if !s.place.is_empty() {
                            map.insert("place".into(), json!(s.place));
                        }
                        if s.live {
                            map.insert("live".into(), json!(true));
                        }
                        if s.featured {
                            map.insert("featured".into(), json!(true));
                        }
                        if s.joinable {
                            map.insert("joinable".into(), json!(true));
                        }
                    }
                    obj
                })
                .collect::<Vec<_>>()
        }),
        Section::Phases(p) => json!({
            "phases": {
                "key": p.key,
                "label": p.label,
                "detail": p.detail,
                "eta": p.eta,
                "steps": p.steps,
                "current": p.current,
                "progress": p.progress,
                "badges": p.badges.iter().map(|b| json!({ "label": b.label })).collect::<Vec<_>>(),
                "action": p.action,
            }
        }),
        Section::Checklist(c) => json!({
            "checklist": {
                "heading": c.heading,
                "detail": c.detail,
                "items": c.items.iter().map(|i| json!({
                    "key": i.key,
                    "label": i.label,
                    "state": match i.state {
                        CheckState::Pending => "pending",
                        CheckState::Active => "active",
                        CheckState::Done => "done",
                        CheckState::Failed => "failed",
                    },
                    "tag": i.tag,
                })).collect::<Vec<_>>(),
            }
        }),
        Section::Callout(c) => json!({
            "callout": {
                "key": c.key,
                "eyebrow": c.eyebrow,
                "title": c.title,
                "text": c.text,
                "badge": c.badge,
                "state": match c.state {
                    CalloutState::Calm => "calm",
                    CalloutState::Working => "working",
                    CalloutState::Done => "done",
                    CalloutState::Alert => "alert",
                },
            }
        }),
        Section::Bars(b) => json!({
            "bars": {
                "heading": b.heading,
                "rows": b.rows.iter().map(|r| json!({ "key": r.key, "label": r.label, "detail": r.detail, "value": r.value, "fill": r.fill })).collect::<Vec<_>>(),
            }
        }),
        Section::Strip(st) => json!({
            "strip": {
                "key": st.key,
                "label": st.label,
                "value": st.value,
                "cells": st.cells.len(),
                "start": st.start,
                "end": st.end,
            }
        }),
        Section::Tiles(tiles) => json!({
            "tiles": tiles
                .iter()
                .map(|t| json!({ "key": t.key, "label": t.label, "value": t.value, "note": t.note, "tone": format!("{:?}", t.tone) }))
                .collect::<Vec<_>>()
        }),
        Section::Notes(notes) => json!({
            "notes": notes.iter().map(|n| json!({ "key": n.key, "text": n.text, "heading": n.heading })).collect::<Vec<_>>()
        }),
        Section::Meters(meters) => json!({
            "meters": meters.iter().map(|m| {
                let mut obj = json!({ "label": m.label, "used": m.used, "value": m.value, "note": m.note });
                if let Some(pending) = m.pending {
                    obj["pending"] = json!(pending);
                }
                obj
            }).collect::<Vec<_>>()
        }),
        Section::Switches(switches) => json!({
            "switches": switches.iter().map(|s| json!({ "key": s.key, "label": s.label, "on": s.on })).collect::<Vec<_>>()
        }),
        Section::Compose(c) => json!({
            "compose": {
                "key": c.key, "text": c.draft.text, "caret": c.draft.caret, "hint": c.hint,
                "checks": c.checks.iter().map(|k| json!({ "key": k.key, "label": k.label, "on": k.on })).collect::<Vec<_>>(),
                "note": c.note, "warn": c.warn, "button": c.button, "delivery": format!("{:?}", c.delivery).to_lowercase(),
            }
        }),
        Section::Player(p) => {
            let now = std::time::Instant::now();
            json!({
                "player": {
                    "title": p.title, "artist": p.artist, "art": p.art.is_some(), "playing": p.playing,
                    "back": p.back, "toggle": p.toggle, "forward": p.forward, "seek": p.seek,
                    "position": p.timeline.map(|t| t.at(now, p.playing).as_millis() as u64),
                    "length": p.timeline.map(|t| t.length.as_millis() as u64),
                    "volume": p.volume, "muted": p.muted, "call": p.call,
                }
            })
        }
        Section::Sample(sample) => json!({
            "sample": {
                "heading": sample.heading,
                "badge": sample.badge,
                "title": sample.title,
                "detail": sample.detail,
                "caption": sample.caption,
                "sections": sample.sections.iter().map(section).collect::<Vec<_>>(),
            }
        }),
    }
}

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_island_is_round_only_when_drawn_smaller_than_its_usual_size() {
        assert!(squeezed(Some(Seat { along: 0.0, length: 50.0 }), 320.0));
        assert!(!squeezed(Some(Seat { along: 0.0, length: 320.0 }), 320.0));
        assert!(!squeezed(Some(Seat { along: 0.0, length: 50.0 }), 50.0), "a glyph alone is round by nature");
        assert!(!squeezed(None, 320.0));
    }

    #[test]
    fn a_setup_keeps_switches_and_numbers_but_never_typed_text() {
        let values = json!({ "show_limits": false, "every": 10, "links": ["https://calendar.example/private.ics"], "name": "Ana" });
        assert_eq!(plain(&values), json!({ "show_limits": false, "every": 10, "links": "set", "name": "set" }));
        assert_eq!(plain(&Value::Null), Value::Null);
    }
}
