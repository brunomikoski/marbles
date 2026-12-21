use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::draw::Rgba;
use crate::fetch::Fetch;
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{
    Action, DayForecast, Glyph, HourPoint, Integration, Item, Part, Section, Sky, Status, Tone, WeatherCard, WeatherMetric,
};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const EVERY: Duration = Duration::from_secs(15 * 60);
const AUTO_GROUP: &str = "Automatic";
const AMERICAS: &str = "Americas";
const EUROPE: &str = "Europe and Africa";
const ASIA: &str = "Asia and Pacific";

const GEOJS_URL: &str = "https://get.geojs.io/v1/ip/geo.json";
const GEOCODE_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const OPEN_METEO_URL: &str = "https://api.open-meteo.com/v1/forecast";

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const COMPASS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

struct Place {
    id: &'static str,
    name: &'static str,
    short: &'static str,
    lat: f64,
    lon: f64,
    group: &'static str,
}

const fn place(id: &'static str, name: &'static str, short: &'static str, lat: f64, lon: f64, group: &'static str) -> Place {
    Place { id, name, short, lat, lon, group }
}

const PLACES: [Place; 46] = [
    place("auto", "My location (auto)", "Local", 0.0, 0.0, AUTO_GROUP),
    place("sao-paulo", "S\u{e3}o Paulo", "S\u{e3}o Paulo", -23.5505, -46.6333, AMERICAS),
    place("rio", "Rio de Janeiro", "Rio", -22.9068, -43.1729, AMERICAS),
    place("florianopolis", "Florian\u{f3}polis", "Floripa", -27.5954, -48.5480, AMERICAS),
    place("curitiba", "Curitiba", "Curitiba", -25.4284, -49.2733, AMERICAS),
    place("buenos-aires", "Buenos Aires", "Buenos Aires", -34.6037, -58.3816, AMERICAS),
    place("santiago", "Santiago", "Santiago", -33.4489, -70.6693, AMERICAS),
    place("lima", "Lima", "Lima", -12.0464, -77.0428, AMERICAS),
    place("bogota", "Bogot\u{e1}", "Bogot\u{e1}", 4.7110, -74.0721, AMERICAS),
    place("mexico-city", "Mexico City", "Mexico City", 19.4326, -99.1332, AMERICAS),
    place("new-york", "New York", "NY", 40.7128, -74.0060, AMERICAS),
    place("san-francisco", "San Francisco", "SF", 37.7749, -122.4194, AMERICAS),
    place("los-angeles", "Los Angeles", "LA", 34.0522, -118.2437, AMERICAS),
    place("seattle", "Seattle", "Seattle", 47.6062, -122.3321, AMERICAS),
    place("chicago", "Chicago", "Chicago", 41.8781, -87.6298, AMERICAS),
    place("austin", "Austin", "Austin", 30.2672, -97.7431, AMERICAS),
    place("miami", "Miami", "Miami", 25.7617, -80.1918, AMERICAS),
    place("denver", "Denver", "Denver", 39.7392, -104.9903, AMERICAS),
    place("toronto", "Toronto", "Toronto", 43.6532, -79.3832, AMERICAS),
    place("vancouver", "Vancouver", "Vancouver", 49.2827, -123.1207, AMERICAS),
    place("london", "London", "London", 51.5074, -0.1278, EUROPE),
    place("lisbon", "Lisbon", "Lisbon", 38.7223, -9.1393, EUROPE),
    place("dublin", "Dublin", "Dublin", 53.3498, -6.2603, EUROPE),
    place("madrid", "Madrid", "Madrid", 40.4168, -3.7038, EUROPE),
    place("paris", "Paris", "Paris", 48.8566, 2.3522, EUROPE),
    place("amsterdam", "Amsterdam", "Amsterdam", 52.3676, 4.9041, EUROPE),
    place("berlin", "Berlin", "Berlin", 52.5200, 13.4050, EUROPE),
    place("zurich", "Zurich", "Zurich", 47.3769, 8.5417, EUROPE),
    place("rome", "Rome", "Rome", 41.9028, 12.4964, EUROPE),
    place("stockholm", "Stockholm", "Stockholm", 59.3293, 18.0686, EUROPE),
    place("athens", "Athens", "Athens", 37.9838, 23.7275, EUROPE),
    place("istanbul", "Istanbul", "Istanbul", 41.0082, 28.9784, EUROPE),
    place("cairo", "Cairo", "Cairo", 30.0444, 31.2357, EUROPE),
    place("lagos", "Lagos", "Lagos", 6.5244, 3.3792, EUROPE),
    place("johannesburg", "Johannesburg", "Joburg", -26.2041, 28.0473, EUROPE),
    place("dubai", "Dubai", "Dubai", 25.2048, 55.2708, ASIA),
    place("mumbai", "Mumbai", "Mumbai", 19.0760, 72.8777, ASIA),
    place("bangkok", "Bangkok", "Bangkok", 13.7563, 100.5018, ASIA),
    place("singapore", "Singapore", "Singapore", 1.3521, 103.8198, ASIA),
    place("hong-kong", "Hong Kong", "Hong Kong", 22.3193, 114.1694, ASIA),
    place("shanghai", "Shanghai", "Shanghai", 31.2304, 121.4737, ASIA),
    place("seoul", "Seoul", "Seoul", 37.5665, 126.9780, ASIA),
    place("tokyo", "Tokyo", "Tokyo", 35.6762, 139.6503, ASIA),
    place("sydney", "Sydney", "Sydney", -33.8688, 151.2093, ASIA),
    place("melbourne", "Melbourne", "Melbourne", -37.8136, 144.9631, ASIA),
    place("auckland", "Auckland", "Auckland", -36.8485, 174.7633, ASIA),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Units {
    Metric,
    Imperial,
}

impl Units {
    fn id(self) -> &'static str {
        match self {
            Units::Metric => "metric",
            Units::Imperial => "imperial",
        }
    }

    fn from_id(value: &str) -> Option<Self> {
        match value {
            "metric" => Some(Units::Metric),
            "imperial" => Some(Units::Imperial),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct ResolvedPlace {
    query: String,
    name: String,
    lat: f64,
    lon: f64,
}

#[derive(Clone, PartialEq, Debug)]
struct RawHour {
    label: String,
    sky: Sky,
    temp_c: f32,
    rain_pct: Option<u8>,
}

#[derive(Clone, PartialEq, Debug)]
struct RawDay {
    label: String,
    sky: Sky,
    low_c: f32,
    high_c: f32,
    rain_pct: Option<u8>,
    today: bool,
}

#[derive(Clone, PartialEq, Debug)]
struct Snapshot {
    location: String,
    lat: f64,
    lon: f64,
    sky: Sky,
    condition: String,
    temp_c: f32,
    feels_c: Option<f32>,
    wind_kmh: Option<f32>,
    wind_dir: String,
    humidity: Option<u8>,
    precip_mm: Option<f32>,
    uv: Option<f32>,
    hourly: Vec<RawHour>,
    daily: Vec<RawDay>,
    updated_at: String,
}

pub struct Weather {
    city: &'static str,
    custom_location: Option<String>,
    units: Units,
    resolved: Option<ResolvedPlace>,
    snapshot: Option<Snapshot>,
    failed: Option<String>,
    preview: bool,
}

impl Weather {
    pub fn new() -> Self {
        let units = match crate::zone::metric() {
            true => Units::Metric,
            false => Units::Imperial,
        };
        Self { city: "auto", custom_location: None, units, resolved: None, snapshot: None, failed: None, preview: false }
    }

    fn query_key(&self) -> String {
        if let Some(custom) = &self.custom_location {
            return format!("custom:{custom}");
        }
        format!("city:{}", self.city)
    }

    fn coordinates(&self) -> Option<(String, f64, f64)> {
        if let Some(custom) = &self.custom_location {
            if let Some((lat, lon)) = parse_coords(custom) {
                return Some((format!("{lat:.2}, {lon:.2}"), lat, lon));
            }
            let key = self.query_key();
            return self.resolved.as_ref().filter(|r| r.query == key).map(|r| (r.name.clone(), r.lat, r.lon));
        }
        if self.city == "auto" {
            let key = self.query_key();
            return self.resolved.as_ref().filter(|r| r.query == key).map(|r| (r.name.clone(), r.lat, r.lon));
        }
        PLACES.iter().find(|p| p.id == self.city).map(|p| (p.name.to_string(), p.lat, p.lon))
    }

    fn short_location(&self) -> String {
        if let Some(snap) = &self.snapshot {
            return snap.location.clone();
        }
        if let Some(custom) = &self.custom_location {
            return custom.clone();
        }
        PLACES.iter().find(|p| p.id == self.city).map_or("Local".into(), |p| p.short.to_string())
    }

    fn clear_weather(&mut self) {
        self.snapshot = None;
        self.failed = None;
        self.preview = false;
    }

    fn format_temp(&self, celsius: f32) -> String {
        let v = match self.units {
            Units::Metric => celsius,
            Units::Imperial => celsius * 9.0 / 5.0 + 32.0,
        };
        format!("{}\u{b0}", v.round() as i32)
    }

    fn format_wind(&self, kmh: f32) -> String {
        match self.units {
            Units::Metric => format!("{} km/h", kmh.round() as i32),
            Units::Imperial => format!("{} mph", (kmh * 0.621_371).round() as i32),
        }
    }

    fn format_precip(&self, mm: f32) -> String {
        match self.units {
            Units::Metric => {
                if mm < 0.05 {
                    "0 mm".into()
                } else {
                    format!("{mm:.1} mm")
                }
            }
            Units::Imperial => {
                let inches = mm / 25.4;
                if inches < 0.01 {
                    "0 in".into()
                } else {
                    format!("{inches:.2} in")
                }
            }
        }
    }

    fn card_from(&self, snap: &Snapshot) -> WeatherCard {
        let week_min_c = snap.daily.iter().map(|d| d.low_c).fold(snap.temp_c, f32::min);
        let week_max_c = snap.daily.iter().map(|d| d.high_c).fold(snap.temp_c, f32::max);
        let metric = |label: &str, data: Option<(String, String)>| {
            let (value, note) = data.unwrap_or_else(|| ("—".into(), "No data".into()));
            WeatherMetric { label: label.into(), value, note }
        };
        let metrics = vec![
            metric("Wind", snap.wind_kmh.map(|v| (self.format_wind(v), snap.wind_dir.clone()))),
            metric("Humidity", snap.humidity.map(|v| (format!("{v}%"), humidity_note(v)))),
            metric("Precip.", snap.precip_mm.map(|v| (self.format_precip(v), if v > 0.0 { "Now" } else { "Dry" }.into()))),
            metric("UV index", snap.uv.map(|v| (format!("{}", v.round() as i32), uv_label(v)))),
        ];
        let hourly = snap
            .hourly
            .iter()
            .take(6)
            .map(|h| HourPoint {
                label: h.label.clone(),
                sky: h.sky,
                temp: self.format_temp(h.temp_c),
                temp_c: h.temp_c,
                rain_pct: h.rain_pct,
            })
            .collect();
        let daily = snap
            .daily
            .iter()
            .take(5)
            .map(|d| DayForecast {
                label: d.label.clone(),
                sky: d.sky,
                low: self.format_temp(d.low_c),
                high: self.format_temp(d.high_c),
                low_c: d.low_c,
                high_c: d.high_c,
                rain_pct: d.rain_pct,
                today: d.today,
            })
            .collect();
        WeatherCard {
            key: "forecast".into(),
            sky: snap.sky,
            animate: self.failed.is_none(),
            location: snap.location.clone(),
            condition: snap.condition.clone(),
            temp: self.format_temp(snap.temp_c),
            unit: match self.units {
                Units::Metric => 'C',
                Units::Imperial => 'F',
            },
            feels_like: snap.feels_c.map_or_else(String::new, |v| format!("Feels {}", self.format_temp(v))),
            range: snap
                .daily
                .first()
                .filter(|d| d.today)
                .map_or_else(String::new, |d| format!("↑ {}  ↓ {}", self.format_temp(d.high_c), self.format_temp(d.low_c))),
            current_c: snap.temp_c,
            week_min_c,
            week_max_c,
            metrics,
            hourly,
            daily,
            clickable: true,
        }
    }
}

impl Integration for Weather {
    fn id(&self) -> &str {
        "weather"
    }

    fn title(&self) -> &str {
        "Weather"
    }

    fn summary(&self) -> &str {
        "Current conditions, hourly and 5-day forecasts"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, _: Instant) {
        if path != "preview" {
            reply.send(json!({ "error": "configure weather with settings/weather" }).to_string());
            return;
        }
        let parsed: Value = if body.is_empty() {
            json!({})
        } else if let Ok(v) = serde_json::from_slice(body) {
            v
        } else {
            reply.send(json!({ "error": "preview expects a JSON object" }).to_string());
            return;
        };
        self.preview = true;
        self.failed = None;
        self.snapshot = Some(preview_snapshot(&parsed));
        reply.send("ok".into());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        if let Some(reason) = &self.failed {
            if self.snapshot.is_none() {
                let how = if self.coordinates().is_none() {
                    "Choose a city or enter coordinates."
                } else {
                    "Check your connection. Marbles will try again."
                };
                return vec![Item::row("offline", reason, "Set location", Some(how.into()))];
            }
        }
        vec![Item::row("loading", "Fetching forecast…", "Set location", Some(format!("Looking up {}", self.short_location())))]
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        if let Some(snap) = &self.snapshot {
            return vec![Section::Weather(Box::new(self.card_from(snap)))];
        }
        vec![Section::Rows(self.items(now))]
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        let Some(snap) = &self.snapshot else {
            return Vec::new();
        };
        let mut detail = snap.location.clone();
        if self.preview {
            detail.push_str(" · Preview");
        }
        if self.failed.is_some() {
            detail.push_str(" · Last known");
        }
        if !snap.updated_at.is_empty() {
            detail.push_str(" · ");
            detail.push_str(&snap.updated_at);
        }
        vec![Part::Detail(detail)]
    }

    fn idle(&self, _: Instant) -> Status {
        let Some(snap) = &self.snapshot else {
            if let Some(reason) = &self.failed {
                return Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Weather(Sky::Cloudy, false), INK), Part::Detail(reason.clone())]);
            }
            return Status::new(
                Tone::Calm,
                vec![Part::Glyph(Glyph::Weather(Sky::PartlyCloudyDay, true), INK), Part::Detail("Weather\u{2026}".into())],
            );
        };
        let glyph = Part::Glyph(Glyph::Weather(snap.sky, true), INK);
        let temp = self.format_temp(snap.temp_c);
        if self.failed.is_some() {
            return Status::new(Tone::Calm, vec![glyph, Part::Title(temp), Part::Detail("Last known".into())]).aged();
        }
        Status::new(Tone::Calm, vec![glyph, Part::Title(temp), Part::Detail(snap.condition.clone())])
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if matches!(key, "offline" | "loading") {
            return Action::Picker("city");
        }
        if let Some((_, lat, lon)) = self.coordinates() {
            return Action::Open(format!("https://www.windy.com/?{lat:.3},{lon:.3},10"));
        }
        if let Some(snap) = &self.snapshot {
            return Action::Open(format!("https://www.windy.com/?{:.3},{:.3},10", snap.lat, snap.lon));
        }
        Action::Open("https://open-meteo.com/".into())
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field::new("city", "Location", Kind::Pick { choices: city_choices(), many: false })
                .with_description("Automatic uses your IP address. You can also enter a city or latitude, longitude."),
            Field::new("units", "Units", Kind::Pick { choices: unit_choices(), many: false }),
        ]
    }

    fn settings(&self) -> Value {
        json!({
            "city": self.city,
            "custom_location": self.custom_location,
            "units": self.units.id(),
        })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "city" => {
                if let Some(custom) = value.as_str().and_then(|s| s.strip_prefix("custom:")) {
                    let trimmed = custom.trim();
                    if trimmed.is_empty() {
                        return Err("enter a city name or coordinates".into());
                    }
                    self.custom_location = Some(trimmed.to_string());
                    self.city = "auto";
                    self.resolved = None;
                    self.clear_weather();
                    return Ok(());
                }
                let next = settings::one(&city_ids(), value)?;
                if next != self.city || self.custom_location.is_some() || self.preview {
                    self.city = next;
                    self.custom_location = None;
                    self.resolved = None;
                    self.clear_weather();
                }
            }
            "custom_location" => {
                let next = settings::text(value)?;
                if next != self.custom_location || self.preview {
                    self.custom_location = next;
                    self.resolved = None;
                    self.clear_weather();
                }
            }
            "units" => {
                let picked = settings::one(&["metric", "imperial"], value)?;
                self.units = Units::from_id(picked).unwrap_or(Units::Metric);
            }
            _ => return Err(format!("Weather has no setting \"{key}\"")),
        }
        Ok(())
    }

    fn fetches(&self) -> Vec<Fetch> {
        if self.preview {
            return Vec::new();
        }
        let Some((_, lat, lon)) = self.coordinates() else {
            if let Some(custom) = &self.custom_location {
                return vec![Fetch { url: geocode_url(custom), every: EVERY }];
            }
            return vec![Fetch { url: GEOJS_URL.into(), every: EVERY }];
        };
        vec![Fetch { url: open_meteo_url(lat, lon), every: EVERY }]
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        if !self.fetches().iter().any(|f| f.url == url) {
            return;
        }
        let Some(body) = body else {
            self.failed = Some("Weather offline".into());
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            self.failed = Some("Weather data unreadable".into());
            return;
        };

        if url == GEOJS_URL {
            if let Some(place) = parse_geojs(&value, &self.query_key()) {
                self.resolved = Some(place);
                self.failed = None;
            } else {
                self.failed = Some("Could not detect location".into());
            }
            return;
        }
        if url.starts_with(GEOCODE_URL) {
            if let Some(place) = parse_geocode(&value, &self.query_key()) {
                self.resolved = Some(place);
                self.failed = None;
            } else {
                self.failed = Some("Location not found".into());
            }
            return;
        }

        let name = self.coordinates().map_or_else(|| self.short_location(), |(n, _, _)| n);
        if !url.starts_with(OPEN_METEO_URL) {
            return;
        }
        if let Some(snap) = parse_open_meteo(&value, &name) {
            self.snapshot = Some(snap);
            self.failed = None;
        } else {
            self.failed = Some("Weather data incomplete".into());
        }
    }
}

fn city_choices() -> Vec<Choice> {
    PLACES.iter().map(|p| Choice::new(p.id, p.name, p.group)).collect()
}

fn city_ids() -> Vec<&'static str> {
    PLACES.iter().map(|p| p.id).collect()
}

fn unit_choices() -> Vec<Choice> {
    vec![Choice::new("metric", "\u{b0}C \u{b7} km/h", ""), Choice::new("imperial", "\u{b0}F \u{b7} mph", "")]
}

fn encode_query(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.trim().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn geocode_url(query: &str) -> String {
    format!("{GEOCODE_URL}?name={}&count=1&language=en&format=json", encode_query(query))
}

fn open_meteo_url(lat: f64, lon: f64) -> String {
    format!(
        "{OPEN_METEO_URL}?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,is_day,precipitation,weather_code,cloud_cover,wind_speed_10m,wind_direction_10m&hourly=temperature_2m,precipitation_probability,weather_code,is_day,uv_index&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max&timezone=auto&forecast_days=6"
    )
}

fn valid_coords(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
}

pub fn parse_coords(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.trim().split_once(',')?;
    let lat: f64 = a.trim().parse().ok()?;
    let lon: f64 = b.trim().parse().ok()?;
    if !valid_coords(lat, lon) {
        return None;
    }
    Some((lat, lon))
}

fn num(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn parse_geojs(value: &Value, query: &str) -> Option<ResolvedPlace> {
    let lat = num(&value["latitude"])?;
    let lon = num(&value["longitude"])?;
    if !valid_coords(lat, lon) {
        return None;
    }
    let city = value["city"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let region = value["region"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let name = city.or(region).unwrap_or("Local").to_string();
    Some(ResolvedPlace { query: query.to_string(), name, lat, lon })
}

fn parse_geocode(value: &Value, query: &str) -> Option<ResolvedPlace> {
    let first = value["results"].as_array()?.first()?;
    let lat = num(&first["latitude"])?;
    let lon = num(&first["longitude"])?;
    if !valid_coords(lat, lon) {
        return None;
    }
    let name = first["name"].as_str().map(str::trim).filter(|s| !s.is_empty())?.to_string();
    Some(ResolvedPlace { query: query.to_string(), name, lat, lon })
}

pub fn sky_from_wmo(code: i64, is_day: bool, wind_kmh: f32) -> (Sky, &'static str) {
    match code {
        0 if wind_kmh >= 38.0 => (Sky::Wind, "Windy"),
        0 => (if is_day { Sky::ClearDay } else { Sky::ClearNight }, "Clear"),
        1 => (if is_day { Sky::ClearDay } else { Sky::ClearNight }, "Mostly clear"),
        2 => (if is_day { Sky::PartlyCloudyDay } else { Sky::PartlyCloudyNight }, "Partly cloudy"),
        3 => (Sky::Cloudy, "Overcast"),
        45 | 48 => (Sky::Fog, "Foggy"),
        51 | 53 | 55 | 56 | 57 => (Sky::Drizzle, "Drizzle"),
        61 | 63 | 80 | 81 => (Sky::Rain, "Rain"),
        65 | 66 | 67 | 82 => (Sky::Rain, "Heavy rain"),
        71 | 73 | 75 | 77 | 85 | 86 => (Sky::Snow, "Snow"),
        95 | 96 | 99 => (Sky::Storm, "Thunderstorm"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}

fn compass(deg: f64) -> String {
    let idx = ((deg.rem_euclid(360.0) + 22.5) / 45.0).floor() as usize % 8;
    COMPASS[idx].to_string()
}

fn humidity_note(pct: u8) -> String {
    match pct {
        0..=30 => "Dry".into(),
        31..=65 => "Comfortable".into(),
        66..=82 => "Humid".into(),
        _ => "Muggy".into(),
    }
}

fn uv_label(uv: f32) -> String {
    match uv.round() as i32 {
        0..=2 => "Low".into(),
        3..=5 => "Moderate".into(),
        6..=7 => "High".into(),
        8..=10 => "Very high".into(),
        _ => "Extreme".into(),
    }
}

fn weekday_for_iso(date: &str) -> String {
    let mut parts = date.split('-');
    let (Some(y), Some(m), Some(d)) = (
        parts.next().and_then(|s| s.parse::<i32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
        parts.next().and_then(|s| s.parse::<u32>().ok()),
    ) else {
        return date.to_string();
    };
    let days = days_from_civil(y, m, d);
    let idx = (days + 4).rem_euclid(7) as usize;
    DAYS[idx].to_string()
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn iso_hhmm(iso: &str) -> &str {
    iso.split_once('T').map_or(iso, |(_, time)| time.get(..5).unwrap_or(time))
}

fn iso_hour_label(iso: &str) -> String {
    let hhmm = iso_hhmm(iso);
    hhmm.split_once(':').map_or_else(|| hhmm.to_string(), |(h, _)| format!("{h}:00"))
}

fn parse_open_meteo(value: &Value, location: &str) -> Option<Snapshot> {
    let cur = value.get("current")?.as_object()?;
    let temp_c = cur.get("temperature_2m")?.as_f64()? as f32;
    let measurement = |key: &str| cur.get(key).and_then(Value::as_f64).map(|v| v as f32).filter(|v| v.is_finite());
    let feels_c = measurement("apparent_temperature");
    let humidity = measurement("relative_humidity_2m").filter(|v| (0.0..=100.0).contains(v)).map(|v| v.round() as u8);
    let precip_mm = measurement("precipitation").filter(|v| *v >= 0.0);
    let wind_kmh = measurement("wind_speed_10m").filter(|v| *v >= 0.0);
    let wind_dir = cur.get("wind_direction_10m").and_then(Value::as_f64).map(compass).unwrap_or_default();
    let is_day = cur.get("is_day").and_then(Value::as_i64).unwrap_or(1) != 0;
    let code = cur.get("weather_code").and_then(Value::as_i64)?;
    let (sky, condition) = sky_from_wmo(code, is_day, wind_kmh.unwrap_or_default());
    let cur_time = cur.get("time").and_then(Value::as_str).unwrap_or("");
    let updated_at = iso_hhmm(cur_time).to_string();

    let hourly_obj = value.get("hourly");
    let h_times = hourly_obj.and_then(|h| h["time"].as_array());
    let h_temps = hourly_obj.and_then(|h| h["temperature_2m"].as_array());
    let h_probs = hourly_obj.and_then(|h| h["precipitation_probability"].as_array());
    let h_codes = hourly_obj.and_then(|h| h["weather_code"].as_array());
    let h_days = hourly_obj.and_then(|h| h["is_day"].as_array());
    let h_uvs = hourly_obj.and_then(|h| h["uv_index"].as_array());

    let mut start_idx = 0usize;
    if let (Some(times), false) = (h_times, cur_time.is_empty()) {
        let cur_hour = cur_time.get(..13).unwrap_or(cur_time);
        start_idx = times.iter().position(|t| t.as_str().is_some_and(|s| s.starts_with(cur_hour) || s >= cur_time)).unwrap_or(times.len());
    }
    let uv = h_uvs.and_then(|list| list.get(start_idx)).and_then(Value::as_f64).map(|u| u.max(0.0) as f32);

    let mut hourly = Vec::new();
    if let (Some(times), Some(temps)) = (h_times, h_temps) {
        for offset in 0..6 {
            let idx = start_idx + offset;
            let Some(t_c) = temps.get(idx).and_then(Value::as_f64) else {
                break;
            };
            let Some(time) = times.get(idx).and_then(Value::as_str) else {
                break;
            };
            let now = offset == 0 && (cur_time.is_empty() || time.starts_with(cur_time.get(..13).unwrap_or(cur_time)));
            let label = if now { "Now".to_string() } else { iso_hour_label(time) };
            let h_code = h_codes.and_then(|l| l.get(idx)).and_then(Value::as_i64).unwrap_or(code);
            let h_day = h_days.and_then(|l| l.get(idx)).and_then(Value::as_i64).unwrap_or(1) != 0;
            let (h_sky, _) = sky_from_wmo(h_code, h_day, 0.0);
            let rain_pct = h_probs.and_then(|l| l.get(idx)).and_then(Value::as_f64).map(|p| p.clamp(0.0, 100.0).round() as u8);
            hourly.push(RawHour { label, sky: if now { sky } else { h_sky }, temp_c: if now { temp_c } else { t_c as f32 }, rain_pct });
        }
    }

    let daily_obj = value.get("daily");
    let d_times = daily_obj.and_then(|d| d["time"].as_array());
    let d_codes = daily_obj.and_then(|d| d["weather_code"].as_array());
    let d_max = daily_obj.and_then(|d| d["temperature_2m_max"].as_array());
    let d_min = daily_obj.and_then(|d| d["temperature_2m_min"].as_array());
    let d_probs = daily_obj.and_then(|d| d["precipitation_probability_max"].as_array());

    let mut daily = Vec::new();
    if let (Some(times), Some(maxes), Some(mins)) = (d_times, d_max, d_min) {
        for (i, time) in times.iter().take(5).enumerate() {
            let (Some(hi), Some(lo)) = (maxes.get(i).and_then(Value::as_f64), mins.get(i).and_then(Value::as_f64)) else {
                continue;
            };
            let date = time.as_str().unwrap_or("");
            let label = if i == 0 { "Today".to_string() } else { weekday_for_iso(date) };
            let d_code = d_codes.and_then(|l| l.get(i)).and_then(Value::as_i64).unwrap_or(code);
            let (d_sky, _) = sky_from_wmo(d_code, true, 0.0);
            let rain_pct = d_probs.and_then(|l| l.get(i)).and_then(Value::as_f64).map(|p| p.clamp(0.0, 100.0).round() as u8);
            daily.push(RawDay { label, sky: d_sky, low_c: lo as f32, high_c: hi as f32, rain_pct, today: i == 0 });
        }
    }

    let lat = value["latitude"].as_f64().unwrap_or(0.0);
    let lon = value["longitude"].as_f64().unwrap_or(0.0);
    Some(Snapshot {
        location: location.to_string(),
        lat,
        lon,
        sky,
        condition: condition.to_string(),
        temp_c,
        feels_c,
        wind_kmh,
        wind_dir,
        humidity,
        precip_mm,
        uv,
        hourly,
        daily,
        updated_at,
    })
}

fn preview_snapshot(body: &Value) -> Snapshot {
    let sky_name = body["sky"].as_str().unwrap_or("partly-cloudy");
    let (sky, default_cond) = match sky_name {
        "clear-day" => (Sky::ClearDay, "Sunny"),
        "clear-night" => (Sky::ClearNight, "Clear"),
        "partly-cloudy-night" => (Sky::PartlyCloudyNight, "Partly cloudy"),
        "cloudy" => (Sky::Cloudy, "Cloudy"),
        "fog" => (Sky::Fog, "Foggy"),
        "drizzle" => (Sky::Drizzle, "Drizzle"),
        "rain" => (Sky::Rain, "Rain"),
        "storm" => (Sky::Storm, "Thunderstorm"),
        "snow" => (Sky::Snow, "Snow"),
        "wind" => (Sky::Wind, "Windy"),
        _ => (Sky::PartlyCloudyDay, "Partly cloudy"),
    };
    let temp_c = body["temp_c"].as_f64().unwrap_or(23.0) as f32;
    let location = body["city"].as_str().unwrap_or("S\u{e3}o Paulo").to_string();
    let condition = body["condition"].as_str().unwrap_or(default_cond).to_string();
    let wind_kmh = body["wind_kmh"].as_f64().unwrap_or(14.0) as f32;
    let humidity = body["humidity"].as_f64().unwrap_or(58.0) as u8;
    let precip_mm = body["rain_mm"].as_f64().unwrap_or(if matches!(sky, Sky::Rain | Sky::Storm) { 4.2 } else { 0.0 }) as f32;
    let uv = Some(body["uv"].as_f64().unwrap_or(if matches!(sky, Sky::ClearDay | Sky::PartlyCloudyDay) { 6.0 } else { 1.0 }) as f32);
    let rain_pct = matches!(sky, Sky::Drizzle | Sky::Rain | Sky::Storm).then_some(75);
    let hourly = vec![
        RawHour { label: "Now".into(), sky, temp_c, rain_pct },
        RawHour { label: "15:00".into(), sky, temp_c: temp_c + 1.5, rain_pct },
        RawHour { label: "16:00".into(), sky: Sky::PartlyCloudyDay, temp_c: temp_c + 2.0, rain_pct: Some(25) },
        RawHour { label: "17:00".into(), sky: Sky::PartlyCloudyDay, temp_c: temp_c + 0.5, rain_pct: None },
        RawHour { label: "18:00".into(), sky: Sky::ClearNight, temp_c: temp_c - 1.5, rain_pct: None },
        RawHour { label: "19:00".into(), sky: Sky::ClearNight, temp_c: temp_c - 3.0, rain_pct: None },
    ];
    let daily = vec![
        RawDay { label: "Today".into(), sky, low_c: temp_c - 5.0, high_c: temp_c + 3.0, rain_pct, today: true },
        RawDay { label: "Mon".into(), sky: Sky::ClearDay, low_c: temp_c - 6.0, high_c: temp_c + 4.0, rain_pct: None, today: false },
        RawDay {
            label: "Tue".into(),
            sky: Sky::PartlyCloudyDay,
            low_c: temp_c - 4.0,
            high_c: temp_c + 2.0,
            rain_pct: Some(20),
            today: false,
        },
        RawDay { label: "Wed".into(), sky: Sky::Rain, low_c: temp_c - 7.0, high_c: temp_c - 1.0, rain_pct: Some(80), today: false },
        RawDay { label: "Thu".into(), sky: Sky::ClearDay, low_c: temp_c - 5.0, high_c: temp_c + 3.5, rain_pct: None, today: false },
    ];
    Snapshot {
        location,
        lat: -23.5505,
        lon: -46.6333,
        sky,
        condition,
        temp_c,
        feels_c: Some(temp_c + 1.0),
        wind_kmh: Some(wind_kmh),
        wind_dir: "NE".into(),
        humidity: Some(humidity),
        precip_mm: Some(precip_mm),
        uv,
        hourly,
        daily,
        updated_at: "14:00".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_meteo_response_and_converts_units_without_refetching() {
        let body = json!({
            "latitude": -23.55,
            "longitude": -46.63,
            "current": {
                "time": "2026-12-06T14:15",
                "temperature_2m": 24.4,
                "apparent_temperature": 25.2,
                "relative_humidity_2m": 61,
                "is_day": 1,
                "precipitation": 0.4,
                "weather_code": 2,
                "wind_speed_10m": 16.0,
                "wind_direction_10m": 45.0
            },
            "hourly": {
                "time": ["2026-12-06T13:00","2026-12-06T14:00","2026-12-06T15:00","2026-12-06T16:00","2026-12-06T17:00","2026-12-06T18:00","2026-12-06T19:00"],
                "temperature_2m": [23.0, 24.4, 25.6, 25.1, 24.0, 22.0, 20.5],
                "precipitation_probability": [10, 20, 35, 30, 15, 5, 0],
                "weather_code": [2, 2, 61, 2, 1, 0, 0],
                "is_day": [1, 1, 1, 1, 1, 0, 0],
                "uv_index": [7.0, 6.2, 4.1, 2.5, 1.0, 0.0, 0.0]
            },
            "daily": {
                "time": ["2026-12-06", "2026-12-07", "2026-12-08", "2026-12-09", "2026-12-10"],
                "weather_code": [2, 0, 61, 95, 1],
                "temperature_2m_max": [27.0, 29.0, 22.0, 21.0, 26.0],
                "temperature_2m_min": [17.0, 18.0, 16.0, 15.0, 16.5],
                "precipitation_probability_max": [35, 5, 80, 90, 10]
            }
        });
        let mut w = Weather::new();
        w.set("units", &json!("metric")).unwrap();
        w.set("city", &json!("sao-paulo")).unwrap();
        let url = w.fetches()[0].url.clone();
        w.fetched(&url, Some(&body.to_string()), Instant::now());

        let status = w.idle(Instant::now()).conform();
        assert_eq!(status.summary(), "Calm [24\u{b0} \u{b7} Partly cloudy]");
        let Section::Weather(card) = &w.sections(Instant::now())[0] else {
            panic!("expected weather card");
        };
        assert_eq!(card.temp, "24\u{b0}");
        assert_eq!(card.metrics.len(), 4);
        assert_eq!(card.metrics[0].value, "16 km/h");
        assert_eq!(card.metrics[0].note, "NE");
        assert_eq!(card.metrics[3].value, "6");
        assert_eq!(card.hourly.len(), 6);
        assert_eq!(card.hourly[0].label, "Now");
        assert_eq!(card.daily.len(), 5);
        assert_eq!(card.daily[0].label, "Today");
        assert_eq!(card.daily[1].label, "Mon");
        assert_eq!(card.unit, 'C');
        assert_eq!(card.hourly[0].temp, card.temp);
        let at = Instant::now();
        w.fetched(&url, None, at);
        assert!(w.idle(at).is_old(0));
        assert!(matches!(&w.sections(at)[0],Section::Weather(stale) if stale.temp==card.temp && !stale.animate));
        let mut partial = body.clone();
        partial["current"]["relative_humidity_2m"] = Value::Null;
        partial["current"]["precipitation"] = Value::Null;
        partial["current"]["wind_speed_10m"] = Value::Null;
        partial["hourly"]["temperature_2m"][1] = json!(19.0);
        w.fetched(&url, Some(&partial.to_string()), at);
        assert!(!w.idle(at).is_old(0));
        let Section::Weather(new) = &w.sections(at)[0] else { panic!() };
        assert!(new.metrics[..3].iter().all(|m| m.value == "—"));
        assert_eq!(new.hourly[0].temp, new.temp);

        w.set("units", &json!("imperial")).unwrap();
        let status = w.idle(Instant::now()).conform();
        assert_eq!(status.summary(), "Calm [76\u{b0} \u{b7} Partly cloudy]");
    }

    #[test]
    fn auto_ip_and_custom_city_geocoding_chain_into_forecast_fetch() {
        let mut w = Weather::new();
        assert_eq!(w.fetches()[0].url, GEOJS_URL);
        w.fetched(GEOJS_URL, Some(r#"{"city":"Florianopolis","latitude":"-27.5954","longitude":"-48.548"}"#), Instant::now());
        assert!(w.fetches()[0].url.starts_with(OPEN_METEO_URL));

        w.set("custom_location", &json!("Reykjavik")).unwrap();
        let geo_url = w.fetches()[0].url.clone();
        assert!(geo_url.starts_with(GEOCODE_URL));
        let at = Instant::now();
        w.fetched(GEOJS_URL, Some(r#"{"city":"Other","latitude":"-20","longitude":"-40"}"#), at);
        assert_eq!(w.fetches()[0].url, geo_url);
        w.fetched(&geo_url, Some(r#"{"results":[{"latitude":111,"longitude":40,"name":"Invalid"}]}"#), at);
        assert_eq!(w.fetches()[0].url, geo_url);
        assert_eq!(w.open(&w.items(at)[0].key, at), Action::Picker("city"));
        w.fetched(&geo_url, Some(r#"{"results":[{"name":"Reykjavik","latitude":64.1355,"longitude":-21.8954}]}"#), Instant::now());
        assert!(w.fetches()[0].url.starts_with(OPEN_METEO_URL));

        w.set("custom_location", &json!("37.77, -122.42")).unwrap();
        assert!(w.fetches()[0].url.contains("latitude=37.7700&longitude=-122.4200"));
    }

    #[test]
    fn preview_populates_every_sky_condition_and_settings_validate() {
        let mut w = Weather::new();
        assert!(w.set("city", &json!("atlantis")).is_err());
        assert!(w.set("provider", &json!("unknown")).is_err());
        let (reply, rx) = crate::inbox::reply();
        w.receive("preview", br#"{"sky":"storm","temp_c":19.0,"city":"Miami"}"#, reply, Instant::now());
        assert_eq!(rx.recv().unwrap(), "ok");
        assert!(w.fetches().is_empty());
        let Section::Weather(card) = &w.sections(Instant::now())[0] else {
            panic!("expected preview weather card");
        };
        assert_eq!(card.sky, Sky::Storm);
        assert_eq!(card.location, "Miami");
        w.fetched(GEOJS_URL, None, Instant::now());
        assert!(!w.idle(Instant::now()).is_old(0));
    }

    #[test]
    fn the_location_picker_takes_a_custom_city() {
        let mut w = Weather::new();
        w.set("city", &json!("custom:Reykjavik")).unwrap();
        assert_eq!(w.settings()["custom_location"], json!("Reykjavik"));
        assert!(w.fetches()[0].url.starts_with(GEOCODE_URL));
        w.set("city", &json!("tokyo")).unwrap();
        assert_eq!(w.settings()["custom_location"], Value::Null);
        assert!(w.set("city", &json!("custom:   ")).is_err());
    }
}
