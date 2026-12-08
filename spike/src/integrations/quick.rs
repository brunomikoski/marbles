use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::quick::{Order, Remote};
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tile, Tone};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const SPEAKER: &str = "M3 9H7L12 5V19L7 15H3Z\
    M15.39 8.61A4.8 4.8 0 0 1 15.39 15.39L14.26 14.26A3.2 3.2 0 0 0 14.26 9.74Z\
    M17.66 6.34A8 8 0 0 1 17.66 17.66L16.53 16.53A6.4 6.4 0 0 0 16.53 7.47Z";
static ICON: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(SPEAKER, Rule::NonZero));
const AWAKE: &str = "awake";
const OUTPUT: &str = "output:";
const INPUT: &str = "input:";
const SLEEP: &str = "Sleep";
const STAYS_AWAKE: &str = "Stays awake";
const SLEEPS: &str = "Sleeps as usual";
const SCREENS: &str = "Screens still turn off";
const CLICK_TO_KEEP: &str = "Click to keep it awake";
const AWAKE_SHORT: &str = "Awake";

#[derive(Clone, PartialEq, Debug)]
struct Device {
    id: String,
    name: String,
    via: String,
}

impl Device {
    fn row(&self, prefix: &str, current: bool) -> Item {
        let tone = match current {
            true => Tone::Success,
            false => Tone::Calm,
        };
        let mut parts = vec![Part::Title(self.name.clone())];
        if !self.via.is_empty() {
            parts.push(Part::Detail(self.via.clone()));
        }
        Item {
            key: format!("{prefix}{}", self.id),
            status: Status::new(tone, parts),
            busy: false,
            source: "",
            name: self.name.clone(),
            activity: None,
            ask: None,
        }
    }
}

pub struct Quick {
    remote: Option<Remote>,
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    output: Option<String>,
    input: Option<String>,
    awake: bool,
}

impl Quick {
    pub const ID: &str = "quick";

    pub fn new(remote: Option<Remote>) -> Self {
        Self { remote, outputs: Vec::new(), inputs: Vec::new(), output: None, input: None, awake: false }
    }

    fn send(&self, order: Order) {
        if let Some(remote) = &self.remote {
            remote.send(order);
        }
    }

    fn take(&mut self, body: &Value) -> Result<(), String> {
        let outputs = devices(&body["outputs"])?;
        let inputs = devices(&body["inputs"])?;
        self.output = current(&body["output"], &outputs);
        self.input = current(&body["input"], &inputs);
        self.outputs = outputs;
        self.inputs = inputs;
        Ok(())
    }

    fn playing(&self) -> Option<&Device> {
        let id = self.output.as_ref()?;
        self.outputs.iter().find(|device| device.id == *id)
    }

    fn rows(&self, devices: &[Device], prefix: &str, current: Option<&String>) -> Vec<Item> {
        devices.iter().map(|device| device.row(prefix, current == Some(&device.id))).collect()
    }

    fn sleep_tile(&self) -> Tile {
        let (value, note, tone) = match self.awake {
            true => (STAYS_AWAKE, SCREENS, Tone::Success),
            false => (SLEEPS, CLICK_TO_KEEP, Tone::Calm),
        };
        Tile { key: AWAKE.into(), label: SLEEP.into(), value: value.into(), note: note.into(), tone, clickable: true }
    }

    fn pick(&mut self, key: &str) -> bool {
        if key == AWAKE {
            self.awake = !self.awake;
            self.send(Order::Awake(self.awake));
            return true;
        }
        if let Some(id) = key.strip_prefix(OUTPUT) {
            if !self.outputs.iter().any(|device| device.id == id) {
                return false;
            }
            self.output = Some(id.to_string());
            self.send(Order::Default(id.to_string()));
            return true;
        }
        let Some(id) = key.strip_prefix(INPUT) else {
            return false;
        };
        if !self.inputs.iter().any(|device| device.id == id) {
            return false;
        }
        self.input = Some(id.to_string());
        self.send(Order::Default(id.to_string()));
        true
    }
}

fn devices(list: &Value) -> Result<Vec<Device>, String> {
    let Some(list) = list.as_array() else {
        return Err("send \"outputs\" and \"inputs\" as lists of { id, name, via }".into());
    };
    let mut devices = Vec::with_capacity(list.len());
    for entry in list {
        let id = entry["id"].as_str().unwrap_or_default().trim();
        let name = entry["name"].as_str().unwrap_or_default().trim();
        if id.is_empty() || name.is_empty() {
            return Err("every device needs an \"id\" and a \"name\"".into());
        }
        let via = entry["via"].as_str().unwrap_or_default().trim();
        devices.push(Device { id: id.into(), name: name.into(), via: via.into() });
    }
    devices.sort_by(|a, b| (&a.name, &a.via, &a.id).cmp(&(&b.name, &b.via, &b.id)));
    Ok(devices)
}

fn current(id: &Value, devices: &[Device]) -> Option<String> {
    let id = id.as_str()?;
    devices.iter().find(|device| device.id == id).map(|device| device.id.clone())
}

impl Integration for Quick {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Quick settings"
    }

    fn summary(&self) -> &str {
        "Keep the PC awake, and pick where sound plays and which mic listens"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, _: Instant) {
        if path != "devices" {
            reply.send(json!({ "error": format!("unknown quick settings route \"{path}\"") }).to_string());
            return;
        }
        let parsed = match serde_json::from_slice::<Value>(body) {
            Ok(value) => self.take(&value),
            Err(_) => Err("send the devices as a JSON object".into()),
        };
        match parsed {
            Ok(()) => reply.send("ok".into()),
            Err(error) => reply.send(json!({ "error": error }).to_string()),
        }
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let mut items = self.rows(&self.outputs, OUTPUT, self.output.as_ref());
        items.extend(self.rows(&self.inputs, INPUT, self.input.as_ref()));
        items
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        let mut sections = vec![Section::Tiles(vec![self.sleep_tile()])];
        let outputs = self.rows(&self.outputs, OUTPUT, self.output.as_ref());
        if !outputs.is_empty() {
            sections.push(Section::Rows(outputs));
        }
        let inputs = self.rows(&self.inputs, INPUT, self.input.as_ref());
        if !inputs.is_empty() {
            sections.push(Section::Rows(inputs));
        }
        sections
    }

    fn idle(&self, _: Instant) -> Status {
        let mut parts = vec![Part::Glyph(Glyph::Icon(ICON.clone()), INK)];
        match (self.playing(), self.awake) {
            (Some(device), true) => parts.extend([Part::Title(device.name.clone()), Part::Detail(AWAKE_SHORT.into())]),
            (Some(device), false) => parts.push(Part::Title(device.name.clone())),
            (None, true) => parts.push(Part::Title(AWAKE_SHORT.into())),
            (None, false) => {}
        }
        Status::new(Tone::Calm, parts)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if !self.pick(key) {
            note!("quick settings: nothing to do for {key}");
        }
        Action::None
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn save(&self, _: Instant) -> Value {
        if !self.awake {
            return Value::Null;
        }
        json!({ "awake": true })
    }

    fn restore(&mut self, saved: &Value, _: Instant) {
        if saved["awake"].as_bool() != Some(true) {
            return;
        }
        self.awake = true;
        self.send(Order::Awake(true));
    }

    fn widget(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox;

    fn post(quick: &mut Quick, body: Value) -> String {
        let (reply, answer) = inbox::reply();
        quick.receive("devices", body.to_string().as_bytes(), reply, Instant::now());
        answer.recv().unwrap()
    }

    fn desk() -> Value {
        json!({
            "outputs": [
                { "id": "{0.0.0}.speakers", "name": "Speakers", "via": "Realtek(R) Audio" },
                { "id": "{0.0.0}.headset", "name": "Headphones", "via": "Arctis Nova 7" }
            ],
            "inputs": [{ "id": "{0.0.1}.mic", "name": "Microphone", "via": "Arctis Nova 7" }],
            "output": "{0.0.0}.speakers",
            "input": "{0.0.1}.mic"
        })
    }

    fn current(items: &[Item]) -> Vec<&str> {
        items.iter().filter(|item| item.status.tone == Tone::Success).map(|item| item.name.as_str()).collect()
    }

    #[test]
    fn the_marble_names_where_sound_plays_and_says_when_the_pc_stays_awake() {
        let mut quick = Quick::new(None);
        let at = Instant::now();
        assert_eq!(post(&mut quick, desk()), "ok");
        assert_eq!(quick.idle(at).parts[1..], [Part::Title("Speakers".into())]);
        quick.open(AWAKE, at);
        assert_eq!(quick.idle(at).parts[1..], [Part::Title("Speakers".into()), Part::Detail(AWAKE_SHORT.into())]);
    }

    #[test]
    fn picking_a_device_marks_it_at_once_and_only_known_devices_are_picked() {
        let mut quick = Quick::new(None);
        let at = Instant::now();
        post(&mut quick, desk());
        assert_eq!(current(&quick.items(at)), ["Speakers", "Microphone"]);
        quick.open("output:{0.0.0}.headset", at);
        assert_eq!(current(&quick.items(at)), ["Headphones", "Microphone"]);
        assert!(!quick.pick("output:{0.0.1}.mic"), "a mic is not a place for sound to play");
        assert!(!quick.pick("input:gone"));
        assert_eq!(current(&quick.items(at)), ["Headphones", "Microphone"]);
    }

    #[test]
    fn the_card_toggles_sleep_and_lists_outputs_then_mics() {
        let mut quick = Quick::new(None);
        let at = Instant::now();
        post(&mut quick, desk());
        let sections = quick.sections(at);
        let [Section::Tiles(tiles), Section::Rows(outputs), Section::Rows(inputs)] = &sections[..] else {
            panic!("a sleep tile, then sound, then mics");
        };
        assert_eq!((tiles[0].value.as_str(), tiles[0].tone), (SLEEPS, Tone::Calm));
        assert_eq!(outputs.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Headphones", "Speakers"]);
        assert_eq!(inputs.len(), 1);
        quick.open(AWAKE, at);
        let Section::Tiles(tiles) = &quick.sections(at)[0] else {
            panic!("the sleep tile comes first");
        };
        assert_eq!((tiles[0].value.as_str(), tiles[0].tone), (STAYS_AWAKE, Tone::Success));
    }

    #[test]
    fn staying_awake_is_kept_across_restarts_and_sleeping_saves_nothing() {
        let mut quick = Quick::new(None);
        let at = Instant::now();
        assert!(quick.save(at).is_null());
        quick.open(AWAKE, at);
        let saved = quick.save(at);
        let mut again = Quick::new(None);
        again.restore(&saved, at);
        assert!(again.awake);
    }

    #[test]
    fn with_no_devices_the_card_keeps_only_the_sleep_tile() {
        let mut quick = Quick::new(None);
        let at = Instant::now();
        assert_eq!(post(&mut quick, json!({ "outputs": [], "inputs": [], "output": null, "input": null })), "ok");
        assert!(matches!(&quick.sections(at)[..], [Section::Tiles(_)]));
        assert_eq!(quick.idle(at).parts.len(), 1);
    }

    #[test]
    fn a_broken_device_list_is_refused_and_changes_nothing() {
        let mut quick = Quick::new(None);
        post(&mut quick, desk());
        let answer = post(&mut quick, json!({ "outputs": [{ "id": "x" }], "inputs": [] }));
        assert!(answer.contains("error"), "{answer}");
        assert_eq!(quick.outputs.len(), 2);
        assert!(post(&mut quick, json!({ "inputs": [] })).contains("error"));
    }
}
