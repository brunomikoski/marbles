use std::time::Instant;

use serde_json::{json, Value};
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_CLOSE};

use crate::card::Hit;
use crate::group::Lane;
use crate::menu::Answer;
use crate::spot::Spot;
use crate::status::{Item, Part, Section, Status};
use crate::App;

impl App {
    pub(crate) fn control(&mut self, path: &str) -> Result<bool> {
        let (command, query) = path.split_once('?').unwrap_or((path, ""));
        match command {
            "state" => {}
            "card/open" => match param(query, "island").and_then(|id| self.lane_of(&id)) {
                Some(lane) => self.summon(lane)?,
                None => self.open_card()?,
            },
            "card/close" => self.close_card()?,
            "card/turn" => {
                let step = param(query, "step").and_then(|step| step.parse().ok()).unwrap_or(0);
                self.turn_card(step)?;
            }
            "quit" => unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? },
            "reveal" => {
                for rail in &mut self.rails {
                    rail.stage.reveal(param(query, "on").as_deref() == Some("1"))?;
                }
            }
            "refraction" => self.refract(param(query, "on").as_deref() == Some("1"))?,
            "press" => {
                let key = param(query, "key").unwrap_or_default();
                let hit = match param(query, "answer").and_then(|a| a.parse().ok()) {
                    Some(index) => Hit::Answer(key, index),
                    None => Hit::Open(key),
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
            "resize" => self.resize_island(query)?,
            "pointer" => self.pointer(query)?,
            _ => return Ok(None),
        };
        match outcome {
            Ok(()) => Ok(Some(Answer::State)),
            Err(reason) => Ok(Some(Answer::Now(json!({ "error": reason }).to_string()))),
        }
    }

    fn bar_named(&self, name: &str) -> Option<usize> {
        if let Ok(at) = name.parse::<usize>() {
            return Some(at).filter(|at| *at < self.rails.len());
        }
        let name = name.to_lowercase();
        self.rails.iter().position(|rail| rail.bar.id.to_lowercase().ends_with(&name))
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
            let reason = format!("\"{x}\" is not a place: give pixels from the start of the taskbar, a negative number to count from its end, or auto");
            return Ok(Err(reason));
        };
        let mut rail = self.lane_of(&id).map_or(0, |lane| self.lanes[lane].rail);
        if let Some(name) = param(query, "bar") {
            let Some(found) = self.bar_named(&name) else {
                return Ok(Err(format!("there is no taskbar \"{name}\": dock state lists them under bars")));
            };
            rail = found;
        }
        let before = self.spot(&id).cloned();
        let width = before.as_ref().and_then(|spot| spot.width);
        let spot = Spot { bar: self.rails[rail].bar.id.clone(), from_end: x.starts_with('-'), offset: offset.abs(), width };
        self.set_spot(&id, Some(spot.clone()));
        let Some(lane) = self.lane_of(&id) else {
            self.keep();
            return Ok(Ok(()));
        };
        self.rails[rail].scan(&self.scanner)?;
        self.rehome()?;
        let bar = &self.rails[rail].bar;
        let wish = spot.wish(bar.length(&bar.rect()?) as f32, self.full(lane)?, bar.scale);
        self.land(lane, wish)?;
        if self.lanes[lane].seat.is_some() {
            return Ok(Ok(()));
        }
        self.set_spot(&id, before);
        self.keep();
        self.place(self.statuses())?;
        Ok(Err("that taskbar has no free space for an island".into()))
    }

    fn resize_island(&mut self, query: &str) -> Result<std::result::Result<(), String>> {
        let id = param(query, "island").unwrap_or_default();
        let Some(lane) = self.lane_of(&id) else {
            return Ok(Err(format!("\"{id}\" is not on the dock: show it first")));
        };
        let rail = &self.rails[self.lanes[lane].rail];
        if !rail.bar.horizontal() {
            return Ok(Err("islands on a side taskbar stay round".into()));
        }
        let Some(seat) = self.lanes[lane].seat else {
            return Ok(Err(format!("\"{id}\" has no room on the taskbar right now")));
        };
        let text = param(query, "width").unwrap_or_default();
        let mut width = None;
        if text != "auto" {
            let Ok(pixels) = text.parse::<f32>() else {
                return Ok(Err(format!("\"{text}\" is not a width: give pixels, or auto to fit the text")));
            };
            width = Some(pixels.max(rail.capsule / rail.bar.scale));
        }
        let placed = self.spot(&id).cloned();
        if width.is_none() && placed.is_none() {
            return Ok(Ok(()));
        }
        let length = rail.bar.length(&rail.bar.rect()?) as f32;
        let mut spot = placed.unwrap_or_else(|| Spot::at(&rail.bar.id, seat, length, rail.bar.scale, None));
        spot.width = width;
        note!("{id} resized: width {width:?}");
        self.set_spot(&id, Some(spot));
        self.land(lane, seat.along)?;
        Ok(Ok(()))
    }

    fn pointer(&mut self, query: &str) -> Result<std::result::Result<(), String>> {
        let number = |name: &str| param(query, name).and_then(|text| text.parse::<i32>().ok()).unwrap_or_default();
        let point = POINT { x: number("x"), y: number("y") };
        match param(query, "do").as_deref() {
            Some("down") => {
                let Some(rail) = self.rail_under(point) else {
                    return Ok(Err("that point is on no screen with a taskbar".into()));
                };
                self.press(rail, point)?;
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

    pub(crate) fn seat_rect(&self, lane: &Lane) -> Option<RECT> {
        let rail = &self.rails[lane.rail];
        if !rail.shown {
            return None;
        }
        let seat = lane.seat?;
        let bar = rail.bar.rect().ok()?;
        Some(rail.bar.place(&bar, seat.along.floor() as i32, seat.length.ceil() as i32))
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
        let bars: Vec<Value> = self
            .rails
            .iter()
            .map(|rail| {
                let bar = rail.bar.rect().unwrap_or_default();
                let free: Vec<Value> = rail
                    .open_spans()
                    .iter()
                    .map(|(start, end)| rect(rail.bar.place(&bar, *start as i32, (*end - *start) as i32)))
                    .collect();
                json!({
                    "id": rail.bar.id,
                    "rect": rect(bar),
                    "edge": format!("{:?}", rail.bar.edge),
                    "scale": rail.bar.scale,
                    "shown": rail.shown,
                    "free": free,
                })
            })
            .collect();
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
        let islands: Vec<Value> = self
            .lanes
            .iter()
            .map(|lane| {
                let spot = self.spot(lane.key());
                json!({
                    "ids": lane.ids,
                    "status": status(lane.island.status()),
                    "bar": self.rails[lane.rail].bar.id,
                    "rect": self.seat_rect(lane).map(rect),
                    "placed": spot.is_some(),
                    "width": spot.and_then(|spot| spot.width),
                })
            })
            .collect();
        json!({
            "source": focus.map(|lane| lane.key()),
            "sources": self.sources.iter().map(|s| s.id()).collect::<Vec<_>>(),
            "paused": self.paused,
            "refraction": self.refracting(),
            "bars": bars,
            "held": self.grab.as_ref().filter(|grab| grab.moved).map(|grab| grab.key.clone()),
            "lanes": self.plan(),
            "visible": self.lanes.iter().map(|lane| lane.ids.clone()).collect::<Vec<_>>(),
            "pinned": self.pinned,
            "running": self.presence.names(),
            "detected": self.detected,
            "islands": islands,
            "island": { "shown": self.shown(), "rect": island, "status": focus.map(|lane| status(lane.island.status())) },
            "card": {
                "open": self.card.open,
                "rect": card,
                "question": content.asked.as_ref().map(|asked| asked.key.clone()),
                "result": self.outcome.as_ref().map(|outcome| outcome.title.clone()),
                "page": content.pager.as_ref().map(|pager| json!({ "title": pager.title, "detail": pager.detail, "back": pager.back, "forward": pager.forward })),
                "notice": content.noted.as_ref().map(|noted| json!({ "key": noted.key, "chip": noted.chip, "text": noted.text })),
            },
            "menu": self.popup.describe(),
            "settings": self.sheet.describe(),
            "current": focus.and_then(|lane| lane.current.clone()),
            "items": items,
            "sections": sections,
            "queue": self.asking,
        })
    }
}

fn rect(r: RECT) -> Value {
    json!([r.left, r.top, r.right, r.bottom])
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
    json!({ "tone": format!("{:?}", s.tone), "texts": texts })
}

fn item(i: &Item) -> Value {
    json!({
        "key": i.key,
        "status": status(&i.status.clone().conform()),
        "busy": i.busy,
        "source": i.source,
        "name": i.name,
        "activity": i.activity,
        "ask": i.ask.as_ref().map(|a| json!({ "text": a.text, "code": a.code, "options": a.options })),
    })
}

fn section(s: &Section) -> Value {
    match s {
        Section::Rows(items) => json!({ "rows": items.iter().map(|i| i.key.clone()).collect::<Vec<_>>() }),
        Section::Agenda(slots) => json!({
            "agenda": slots.iter().map(|s| json!({ "key": s.key, "when": s.when, "name": s.name, "note": s.note, "hot": s.hot })).collect::<Vec<_>>()
        }),
        Section::Tiles(tiles) => json!({
            "tiles": tiles.iter().map(|t| json!({ "key": t.key, "label": t.label, "value": t.value, "note": t.note })).collect::<Vec<_>>()
        }),
        Section::Meters(meters) => json!({
            "meters": meters.iter().map(|m| json!({ "label": m.label, "used": m.used, "value": m.value, "note": m.note })).collect::<Vec<_>>()
        }),
    }
}

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
}
