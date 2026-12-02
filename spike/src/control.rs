use std::time::Instant;

use serde_json::{json, Value};
use windows::core::Result;
use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, PostMessageW, WM_CLOSE};

use crate::card::Hit;
use crate::status::{Item, Part, Status};
use crate::App;

impl App {
    pub(crate) fn control(&mut self, path: &str) -> Result<bool> {
        let (command, query) = path.split_once('?').unwrap_or((path, ""));
        match command {
            "state" => {}
            "card/open" => self.open_card()?,
            "card/close" => self.close_card()?,
            "quit" => unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))? },
            "reveal" => self.stage.reveal(param(query, "on").as_deref() == Some("1"))?,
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

    pub(crate) fn state(&self) -> Value {
        let island = match (self.slot, self.bar.rect()) {
            (Some(slot), Ok(bar)) if self.shown => Some(rect(self.bar.place(&bar, slot.along, slot.length))),
            _ => None,
        };
        let card = self.card.open.then(|| {
            let mut r = RECT::default();
            unsafe {
                let _ = GetWindowRect(self.card.hwnd(), &mut r);
            }
            rect(r)
        });
        let items: Vec<Value> = self.content(Instant::now()).items.iter().map(item).collect();
        let focus = self.lanes.get(self.focus);
        let islands: Vec<Value> =
            self.lanes.iter().map(|lane| json!({ "ids": lane.ids, "status": status(lane.island.status()) })).collect();
        json!({
            "source": focus.map(|lane| lane.key()),
            "sources": self.sources.iter().map(|s| s.id()).collect::<Vec<_>>(),
            "paused": self.paused,
            "refraction": self.stage.refracting(),
            "lanes": self.plan(),
            "islands": islands,
            "island": { "shown": self.shown, "rect": island, "status": focus.map(|lane| status(lane.island.status())) },
            "card": { "open": self.card.open, "rect": card },
            "menu": self.popup.describe(),
            "current": focus.and_then(|lane| lane.current.clone()),
            "items": items,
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

fn param(query: &str, name: &str) -> Option<String> {
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| value.to_string())
}
