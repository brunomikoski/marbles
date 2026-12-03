use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tile, Tone};
use crate::zone::{self, Wall};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const ON_ISLAND: usize = 2;
const MINUTE: u64 = 60;
const AMERICAS: &str = "Americas";
const EUROPE: &str = "Europe and Africa";
const ASIA: &str = "Asia and Pacific";
const DEFAULT: [&str; 3] = ["london", "san-francisco", "tokyo"];

struct City {
    id: &'static str,
    name: &'static str,
    short: &'static str,
    zone: &'static str,
    group: &'static str,
}

const fn city(id: &'static str, name: &'static str, short: &'static str, zone: &'static str, group: &'static str) -> City {
    City { id, name, short, zone, group }
}

const CITIES: [City; 40] = [
    city("honolulu", "Honolulu", "Honolulu", "Pacific/Honolulu", AMERICAS),
    city("anchorage", "Anchorage", "Anchorage", "America/Anchorage", AMERICAS),
    city("san-francisco", "San Francisco", "SF", "America/Los_Angeles", AMERICAS),
    city("los-angeles", "Los Angeles", "LA", "America/Los_Angeles", AMERICAS),
    city("vancouver", "Vancouver", "Vancouver", "America/Vancouver", AMERICAS),
    city("denver", "Denver", "Denver", "America/Denver", AMERICAS),
    city("mexico-city", "Mexico City", "Mexico City", "America/Mexico_City", AMERICAS),
    city("chicago", "Chicago", "Chicago", "America/Chicago", AMERICAS),
    city("toronto", "Toronto", "Toronto", "America/Toronto", AMERICAS),
    city("new-york", "New York", "NY", "America/New_York", AMERICAS),
    city("bogota", "Bogotá", "Bogotá", "America/Bogota", AMERICAS),
    city("lima", "Lima", "Lima", "America/Lima", AMERICAS),
    city("santiago", "Santiago", "Santiago", "America/Santiago", AMERICAS),
    city("buenos-aires", "Buenos Aires", "Buenos Aires", "America/Argentina/Buenos_Aires", AMERICAS),
    city("sao-paulo", "São Paulo", "São Paulo", "America/Sao_Paulo", AMERICAS),
    city("rio", "Rio de Janeiro", "Rio", "America/Sao_Paulo", AMERICAS),
    city("lisbon", "Lisbon", "Lisbon", "Europe/Lisbon", EUROPE),
    city("london", "London", "London", "Europe/London", EUROPE),
    city("dublin", "Dublin", "Dublin", "Europe/Dublin", EUROPE),
    city("madrid", "Madrid", "Madrid", "Europe/Madrid", EUROPE),
    city("paris", "Paris", "Paris", "Europe/Paris", EUROPE),
    city("amsterdam", "Amsterdam", "Amsterdam", "Europe/Amsterdam", EUROPE),
    city("berlin", "Berlin", "Berlin", "Europe/Berlin", EUROPE),
    city("rome", "Rome", "Rome", "Europe/Rome", EUROPE),
    city("stockholm", "Stockholm", "Stockholm", "Europe/Stockholm", EUROPE),
    city("athens", "Athens", "Athens", "Europe/Athens", EUROPE),
    city("istanbul", "Istanbul", "Istanbul", "Europe/Istanbul", EUROPE),
    city("moscow", "Moscow", "Moscow", "Europe/Moscow", EUROPE),
    city("lagos", "Lagos", "Lagos", "Africa/Lagos", EUROPE),
    city("cairo", "Cairo", "Cairo", "Africa/Cairo", EUROPE),
    city("johannesburg", "Johannesburg", "Joburg", "Africa/Johannesburg", EUROPE),
    city("dubai", "Dubai", "Dubai", "Asia/Dubai", ASIA),
    city("mumbai", "Mumbai", "Mumbai", "Asia/Kolkata", ASIA),
    city("bangkok", "Bangkok", "Bangkok", "Asia/Bangkok", ASIA),
    city("singapore", "Singapore", "Singapore", "Asia/Singapore", ASIA),
    city("hong-kong", "Hong Kong", "Hong Kong", "Asia/Hong_Kong", ASIA),
    city("shanghai", "Shanghai", "Shanghai", "Asia/Shanghai", ASIA),
    city("seoul", "Seoul", "Seoul", "Asia/Seoul", ASIA),
    city("tokyo", "Tokyo", "Tokyo", "Asia/Tokyo", ASIA),
    city("sydney", "Sydney", "Sydney", "Australia/Sydney", ASIA),
];

pub struct Clocks {
    cities: Vec<&'static str>,
    hour24: bool,
    rotate: bool,
}

impl Clocks {
    pub fn new() -> Self {
        Self { cities: DEFAULT.to_vec(), hour24: zone::hour24(), rotate: true }
    }

    fn picked(&self) -> impl Iterator<Item = &'static City> + '_ {
        self.cities.iter().filter_map(|id| CITIES.iter().find(|city| city.id == *id))
    }

    fn page_status(&self, cities: &[&'static City], now: i64) -> Status {
        let mut parts = vec![Part::Glyph(Glyph::Clock, INK)];
        for city in cities {
            let Some(there) = zone::wall(Some(city.zone), now) else {
                continue;
            };
            if parts.len() > 1 {
                parts.push(Part::Divider);
            }
            parts.push(Part::Detail(city.short.into()));
            parts.push(Part::Title(self.time(&there)));
        }
        if parts.len() == 1 {
            parts.push(Part::Title("Add a city".into()));
        }
        Status::new(Tone::Calm, parts)
    }

    fn time(&self, wall: &Wall) -> String {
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
}

fn choices() -> Vec<Choice> {
    CITIES.iter().map(|city| Choice::new(city.id, city.name, city.group)).collect()
}

fn ids() -> Vec<&'static str> {
    CITIES.iter().map(|city| city.id).collect()
}

pub fn relative(there: &Wall, here: &Wall) -> String {
    let minutes = (there.offset - here.offset) / 60;
    let mut text = match minutes {
        0 => "same time".to_string(),
        _ => {
            let sign = if minutes > 0 { "+" } else { "\u{2212}" };
            let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
            match rest {
                0 => format!("{sign}{hours}h"),
                _ => format!("{sign}{hours}h{rest:02}"),
            }
        }
    };
    match there.days() - here.days() {
        1 => text.push_str(", tomorrow"),
        -1 => text.push_str(", yesterday"),
        _ => {}
    }
    text
}

impl Integration for Clocks {
    fn id(&self) -> &str {
        "clocks"
    }

    fn title(&self) -> &str {
        "World clock"
    }

    fn summary(&self) -> &str {
        "Timezones and clocks around the world"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send(json!({ "error": "set cities with settings/clocks" }).to_string());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let now = epoch() as i64;
        let Some(here) = zone::wall(None, now) else {
            return Vec::new();
        };
        self.picked()
            .filter_map(|city| {
                let there = zone::wall(Some(city.zone), now)?;
                Some(Item {
                    key: city.id.into(),
                    status: Status::new(Tone::Calm, vec![Part::Title(city.name.into()), Part::Detail(self.time(&there))]),
                    busy: false,
                    source: "",
                    name: city.name.into(),
                    activity: Some(relative(&there, &here)),
                    ask: None,
                })
            })
            .collect()
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let at = epoch() as i64;
        let Some(here) = zone::wall(None, at) else {
            return vec![Section::Rows(self.items(now))];
        };
        let tiles: Vec<Tile> = self
            .picked()
            .filter_map(|city| {
                let there = zone::wall(Some(city.zone), at)?;
                Some(Tile {
                    key: city.id.into(),
                    label: city.name.into(),
                    value: self.time(&there),
                    note: relative(&there, &here),
                    tone: Tone::Calm,
                })
            })
            .collect();
        if tiles.is_empty() {
            let add = Item {
                key: "add".into(),
                status: Status::new(Tone::Calm, vec![Part::Title("Add a city".into())]),
                busy: false,
                source: "",
                name: "Add a city".into(),
                activity: Some("Pick cities under the gear at the top right".into()),
                ask: None,
            };
            return vec![Section::Rows(vec![add])];
        }
        vec![Section::Tiles(tiles)]
    }

    fn idle(&self, _: Instant) -> Status {
        let now = epoch() as i64;
        let first: Vec<&'static City> = self.picked().take(ON_ISLAND).collect();
        self.page_status(&first, now)
    }

    fn pages(&self, now: Instant) -> Vec<Status> {
        if !self.rotate {
            return vec![self.idle(now)];
        }
        let at = epoch() as i64;
        let all: Vec<&'static City> = self.picked().collect();
        if all.len() <= ON_ISLAND {
            return vec![self.page_status(&all, at)];
        }
        all.chunks(ON_ISLAND).map(|chunk| self.page_status(chunk, at)).collect()
    }

    fn open(&mut self, _: &str, _: Instant) -> Action {
        Action::Open("ms-clock:".into())
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        Some(Duration::from_secs(MINUTE - epoch() % MINUTE))
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field::new("cities", "Cities", Kind::Pick { choices: choices(), many: true })
                .with_description("Pick timezones to track; more than two alternate on the bubble"),
            Field::new("hour24", "24-hour clock", Kind::Toggle),
            Field::new("rotate", "Alternate on bubble", Kind::Toggle).with_description("Cycle through every picked city two at a time"),
        ]
    }

    fn settings(&self) -> Value {
        json!({ "cities": self.cities, "hour24": self.hour24, "rotate": self.rotate })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "cities" => self.cities = settings::many(&ids(), value)?,
            "hour24" => self.hour24 = settings::toggle(value)?,
            "rotate" => self.rotate = settings::toggle(value)?,
            _ => return Err(format!("World clock has no setting \"{key}\"")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(offset_hours: i64, day: u32) -> Wall {
        Wall { year: 2026, month: 12, day, hour: 12, minute: 0, second: 0, weekday: 2, offset: offset_hours * 3600 }
    }

    #[test]
    fn relative_says_hours_and_the_day() {
        assert_eq!(relative(&wall(0, 1), &wall(0, 1)), "same time");
        assert_eq!(relative(&wall(9, 2), &wall(-3, 1)), "+12h, tomorrow");
        assert_eq!(relative(&wall(-8, 1), &wall(0, 1)), "\u{2212}8h");
        let mumbai = Wall { offset: 5 * 3600 + 1800, ..wall(0, 1) };
        assert_eq!(relative(&mumbai, &wall(0, 1)), "+5h30");
    }

    #[test]
    fn every_city_has_a_known_zone_and_a_unique_id() {
        for city in &CITIES {
            assert!(zone::known(city.zone).is_some(), "{} has an unknown zone {}", city.name, city.zone);
            assert_eq!(CITIES.iter().filter(|other| other.id == city.id).count(), 1, "{} twice", city.id);
        }
    }

    #[test]
    fn the_island_shows_two_cities_and_the_card_all() {
        let clocks = Clocks { cities: DEFAULT.to_vec(), hour24: true, rotate: true };
        let status = clocks.idle(Instant::now()).conform();
        assert_eq!(status.parts.iter().filter(|part| **part == Part::Divider).count(), 1);
        assert_eq!(clocks.items(Instant::now()).len(), 3);
        assert_eq!(clocks.pages(Instant::now()).len(), 2);
    }

    #[test]
    fn settings_refuse_unknown_cities() {
        let mut clocks = Clocks::new();
        assert!(clocks.set("cities", &json!(["atlantis"])).is_err());
        assert!(clocks.set("cities", &json!(["lisbon", "tokyo"])).is_ok());
        assert_eq!(clocks.settings()["cities"], json!(["lisbon", "tokyo"]));
    }
}
