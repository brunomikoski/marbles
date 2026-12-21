use std::time::{Duration, Instant};

use serde_json::Value;

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::status::{Action, Ask, Glyph, Integration, Item, Outcome, Part, Status, Tone};

const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 0.92);
const TITLES: [&str; 9] = ["Simulator", "Grok", "Slack", "Unity", "DaVinci render", "Calendar", "Clock", "Bitcoin", "Euro in reais"];
const SOURCES: [&str; 6] = ["CLI", "Desktop", "Routine", "Work", "Personal", "Local"];

pub struct Sim {
    title: &'static str,
    items: Vec<Item>,
    idle: Option<Status>,
    header: Vec<Part>,
}

impl Default for Sim {
    fn default() -> Self {
        Self { title: TITLES[0], items: Vec::new(), idle: None, header: Vec::new() }
    }
}

impl Sim {
    fn load(&mut self, value: &Value) {
        self.title = known(&TITLES, &value["title"]).unwrap_or(TITLES[0]);
        self.items = value["items"]
            .as_array()
            .map(|list| list.iter().enumerate().map(|(index, entry)| item(index, entry)).collect())
            .unwrap_or_default();
        self.idle = value.get("idle").filter(|idle| idle.is_object()).map(status);
        self.header = parts(&value["header"]);
    }
}

impl Integration for Sim {
    fn id(&self) -> &'static str {
        "sim"
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn summary(&self) -> &str {
        "Local HTTP simulator for testing island layouts"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, _: Instant) {
        match path {
            "ping" => reply.send("pong".into()),
            "clear" => {
                *self = Sim::default();
                note!("sim cleared");
                reply.send("ok".into());
            }
            "state" => match serde_json::from_slice::<Value>(body) {
                Ok(value) => {
                    self.load(&value);
                    reply.send(format!("ok {} items", self.items.len()));
                }
                Err(error) => {
                    note!("sim: unreadable state ({error})");
                    reply.send(format!("bad json: {error}"));
                }
            },
            _ => reply.send(format!("unknown /sim/{path}")),
        }
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        self.items.clone()
    }

    fn idle(&self, _: Instant) -> Status {
        match &self.idle {
            Some(status) => status.clone(),
            None => Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Spark, WHITE), Part::Title(TITLES[0].into())]),
        }
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        self.header.clone()
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        note!("sim open {key}");
        Action::None
    }

    fn answer(&mut self, key: &str, index: usize, _: Instant) -> (Action, Option<Outcome>) {
        let Some(item) = self.items.iter_mut().find(|item| item.key == key) else {
            return (Action::None, None);
        };
        let label = item.ask.as_ref().and_then(|ask| ask.options.get(index)).cloned().unwrap_or_default();
        note!("sim answer {key} with {label}");
        item.ask = None;
        (Action::None, Some(Outcome::new(true, &label, "Answered from the dock")))
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }
}

fn known(list: &[&'static str], value: &Value) -> Option<&'static str> {
    let text = value.as_str()?;
    list.iter().copied().find(|entry| *entry == text)
}

fn item(index: usize, value: &Value) -> Item {
    Item {
        key: value["key"].as_str().map(str::to_string).unwrap_or_else(|| format!("sim-{index}")),
        status: status(value),
        busy: value["busy"].as_bool().unwrap_or(false),
        source: known(&SOURCES, &value["source"]).unwrap_or(""),
        name: value["name"].as_str().unwrap_or("").to_string(),
        activity: value["activity"].as_str().map(str::to_string),
        row: Default::default(),
        ask: ask(&value["ask"]),
    }
}

fn status(value: &Value) -> Status {
    let tone = match value["tone"].as_str().unwrap_or("") {
        "attention" => Tone::Attention,
        "success" => Tone::Success,
        "alert" => Tone::Alert,
        _ => Tone::Calm,
    };
    Status::new(tone, parts(&value["parts"]))
}

fn parts(value: &Value) -> Vec<Part> {
    value.as_array().map(|list| list.iter().filter_map(part).collect()).unwrap_or_default()
}

fn part(value: &Value) -> Option<Part> {
    let kind = value.get(0)?.as_str()?;
    let number = || value.get(1).and_then(Value::as_f64).map(|n| n.clamp(0.0, 1.0) as f32);
    let text = || value.get(1).and_then(Value::as_str).map(str::to_string);
    match kind {
        "glyph" => Some(Part::Glyph(glyph(value.get(1)), color(value.get(2)))),
        "usage" => number().map(Part::Usage),
        "progress" => number().map(Part::Progress),
        "title" => text().map(Part::Title),
        "detail" => text().map(Part::Detail),
        "beacon" => Some(Part::Beacon),
        _ => None,
    }
}

// The dock only has the spark and the check so far; every other glyph name draws as the spark.
fn glyph(value: Option<&Value>) -> Glyph {
    match value.and_then(Value::as_str) {
        Some("star") => Glyph::Star,
        Some("check") => Glyph::Check,
        _ => Glyph::Spark,
    }
}

fn color(value: Option<&Value>) -> Rgba {
    let Some(hex) = value.and_then(Value::as_str).and_then(|text| text.strip_prefix('#')) else {
        return WHITE;
    };
    if hex.len() != 6 {
        return WHITE;
    }
    let Ok(rgb) = u32::from_str_radix(hex, 16) else {
        return WHITE;
    };
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Rgba(channel(16), channel(8), channel(0), 1.0)
}

fn ask(value: &Value) -> Option<Ask> {
    let text = value["text"].as_str()?.to_string();
    let options =
        value["options"].as_array().map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let code = value["code"].as_str().map(str::to_string);
    Some(Ask { text, code, options, ..Ask::default() })
}
