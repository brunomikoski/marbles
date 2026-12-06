use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::clock::epoch;
use crate::draw::Rgba;
use crate::fetch::Fetch;
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{
    Action, Command, DayForecast, Glyph, HourPoint, Integration, Item, Part, Section, Sky, Status, Tone, WeatherCard, WeatherMetric,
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
const OWM_WEATHER_URL: &str = "https://api.openweathermap.org/data/2.5/weather";
const OWM_FORECAST_URL: &str = "https://api.openweathermap.org/data/2.5/forecast";
const WEATHERAPI_URL: &str = "https://api.weatherapi.com/v1/forecast.json";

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
enum Provider {
    OpenMeteo,
    OpenWeather,
    WeatherApi,
}

impl Provider {
    fn id(self) -> &'static str {
        match self {
            Provider::OpenMeteo => "open-meteo",
            Provider::OpenWeather => "openweather",
            Provider::WeatherApi => "weatherapi",
        }
    }

    fn from_id(value: &str) -> Option<Self> {
        match value {
            "open-meteo" => Some(Provider::OpenMeteo),
            "openweather" => Some(Provider::OpenWeather),
            "weatherapi" => Some(Provider::WeatherApi),
            _ => None,
        }
    }

    fn needs_key(self) -> bool {
        self != Provider::OpenMeteo
    }
}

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MarbleMode {
    Condition,
    City,
    Compact,
}

impl MarbleMode {
    fn id(self) -> &'static str {
        match self {
            MarbleMode::Condition => "condition",
            MarbleMode::City => "city",
            MarbleMode::Compact => "compact",
        }
    }

    fn from_id(value: &str) -> Option<Self> {
        match value {
            "condition" => Some(MarbleMode::Condition),
            "city" => Some(MarbleMode::City),
            "compact" => Some(MarbleMode::Compact),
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
    feels_c: f32,
    high_c: f32,
    low_c: f32,
    wind_kmh: f32,
    wind_dir: String,
    humidity: u8,
    precip_mm: f32,
    uv: Option<f32>,
    hourly: Vec<RawHour>,
    daily: Vec<RawDay>,
    updated_at: String,
}

#[derive(Clone, PartialEq, Debug)]
struct OwmCurrent {
    location: String,
    lat: f64,
    lon: f64,
    sky: Sky,
    condition: String,
    temp_c: f32,
    feels_c: f32,
    high_c: f32,
    low_c: f32,
    wind_kmh: f32,
    wind_dir: String,
    humidity: u8,
    precip_mm: f32,
}

pub struct Weather {
    city: &'static str,
    custom_location: Option<String>,
    provider: Provider,
    api_key: Option<String>,
    units: Units,
    marble: MarbleMode,
    animate: bool,
    resolved: Option<ResolvedPlace>,
    snapshot: Option<Snapshot>,
    owm_current: Option<OwmCurrent>,
    owm_forecast: Option<Value>,
    failed: Option<String>,
    preview: bool,
}

impl Weather {
    pub fn new() -> Self {
        Self {
            city: "auto",
            custom_location: None,
            provider: Provider::OpenMeteo,
            api_key: None,
            units: Units::Metric,
            marble: MarbleMode::Condition,
            animate: true,
            resolved: None,
            snapshot: None,
            owm_current: None,
            owm_forecast: None,
            failed: None,
            preview: false,
        }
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
        self.owm_current = None;
        self.owm_forecast = None;
        self.failed = None;
        self.preview = false;
    }

    fn missing_key(&self) -> bool {
        self.provider.needs_key() && self.api_key.as_deref().is_none_or(str::is_empty)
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
        let week_min_c = snap.daily.iter().map(|d| d.low_c).fold(snap.low_c, f32::min);
        let week_max_c = snap.daily.iter().map(|d| d.high_c).fold(snap.high_c, f32::max);
        let uv_val = snap.uv.map_or("--".to_string(), |u| format!("{}", u.round() as i32));
        let uv_note = snap.uv.map_or("Index".to_string(), uv_label);
        let precip_note = if snap.precip_mm > 0.1 { "Active".to_string() } else { "Dry".to_string() };
        let metrics = vec![
            WeatherMetric {
                label: "Wind".into(),
                value: self.format_wind(snap.wind_kmh),
                note: if snap.wind_dir.is_empty() { "Steady".into() } else { snap.wind_dir.clone() },
            },
            WeatherMetric { label: "Humidity".into(), value: format!("{}%", snap.humidity), note: humidity_note(snap.humidity) },
            WeatherMetric { label: "Rain".into(), value: self.format_precip(snap.precip_mm), note: precip_note },
            WeatherMetric { label: "UV".into(), value: uv_val, note: uv_note },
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
            animate: self.animate,
            location: snap.location.clone(),
            condition: snap.condition.clone(),
            temp: self.format_temp(snap.temp_c),
            feels_like: format!("Feels {}", self.format_temp(snap.feels_c)),
            range: format!("H:{} L:{}", self.format_temp(snap.high_c), self.format_temp(snap.low_c)),
            current_c: snap.temp_c,
            week_min_c,
            week_max_c,
            metrics,
            hourly,
            daily,
            clickable: true,
        }
    }

    fn merge_owm(&mut self) {
        let (Some(cur), Some(fc)) = (&self.owm_current, &self.owm_forecast) else {
            return;
        };
        if let Some(snap) = build_owm_snapshot(cur, fc) {
            self.snapshot = Some(snap);
            self.failed = None;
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
        "Live conditions, hourly curve, and 5-day forecast"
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
        if self.missing_key() {
            return vec![Item {
                key: "setup".into(),
                status: Status::new(Tone::Calm, vec![Part::Title("Add an API key".into())]),
                busy: false,
                source: "",
                name: "Add an API key".into(),
                activity: Some("Open the gear at the top right or switch to Open-Meteo".into()),
                ask: None,
            }];
        }
        if let Some(reason) = &self.failed {
            if self.snapshot.is_none() {
                return vec![Item {
                    key: "offline".into(),
                    status: Status::new(Tone::Calm, vec![Part::Title(reason.clone())]),
                    busy: false,
                    source: "",
                    name: reason.clone(),
                    activity: Some("Check your location, key, or network under the gear".into()),
                    ask: None,
                }];
            }
        }
        vec![Item {
            key: "loading".into(),
            status: Status::new(Tone::Calm, vec![Part::Title("Fetching forecast\u{2026}".into())]),
            busy: false,
            source: "",
            name: "Fetching forecast\u{2026}".into(),
            activity: Some(format!("Loading weather for {}", self.short_location())),
            ask: None,
        }]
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
        let detail =
            if snap.updated_at.is_empty() { snap.location.clone() } else { format!("{} \u{b7} {}", snap.location, snap.updated_at) };
        vec![Part::Detail(detail)]
    }

    fn idle(&self, _: Instant) -> Status {
        if self.missing_key() {
            return Status::new(
                Tone::Calm,
                vec![Part::Glyph(Glyph::Weather(Sky::PartlyCloudyDay, false), INK), Part::Title("Add API key".into())],
            );
        }
        let Some(snap) = &self.snapshot else {
            if self.failed.is_some() {
                return Status::new(
                    Tone::Calm,
                    vec![Part::Glyph(Glyph::Weather(Sky::Cloudy, false), INK), Part::Detail("Weather offline".into())],
                );
            }
            return Status::new(
                Tone::Calm,
                vec![Part::Glyph(Glyph::Weather(Sky::PartlyCloudyDay, self.animate), INK), Part::Detail("Weather\u{2026}".into())],
            );
        };
        let glyph = Part::Glyph(Glyph::Weather(snap.sky, self.animate), INK);
        let temp = self.format_temp(snap.temp_c);
        let parts = match self.marble {
            MarbleMode::Condition => vec![glyph, Part::Title(temp), Part::Detail(snap.condition.clone())],
            MarbleMode::City => vec![glyph, Part::Detail(snap.location.clone()), Part::Title(temp)],
            MarbleMode::Compact => vec![glyph, Part::Title(temp)],
        };
        Status::new(Tone::Calm, parts)
    }

    fn open(&mut self, _: &str, _: Instant) -> Action {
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
        let mut out = vec![
            Field::new("city", "Location", Kind::Pick { choices: city_choices(), many: false })
                .with_description("Pick a city or follow your IP location"),
            Field::new(
                "custom_location",
                "Custom city or coords",
                Kind::Text { placeholder: "City name or lat, lon".into(), secret: false },
            )
            .with_description("Overrides the list above; e.g. Austin or -23.55, -46.63"),
            Field::new("provider", "Weather source", Kind::Pick { choices: provider_choices(), many: false })
                .with_description("Open-Meteo works free without a key"),
        ];
        if self.provider.needs_key() {
            let desc = match self.provider {
                Provider::OpenWeather => "Free API key from openweathermap.org",
                Provider::WeatherApi => "Free API key from weatherapi.com",
                Provider::OpenMeteo => "",
            };
            out.push(
                Field::new("api_key", "API key", Kind::Text { placeholder: "Paste free API key".into(), secret: true })
                    .with_description(desc),
            );
        }
        out.extend([
            Field::new("units", "Units", Kind::Pick { choices: unit_choices(), many: false }),
            Field::new("marble", "On the taskbar", Kind::Pick { choices: marble_choices(), many: false }),
            Field::new("animate", "Animate weather icon", Kind::Toggle).with_description("Subtle motion on the taskbar and expanded card"),
        ]);
        out
    }

    fn settings(&self) -> Value {
        json!({
            "city": self.city,
            "custom_location": self.custom_location,
            "provider": self.provider.id(),
            "api_key": self.api_key,
            "units": self.units.id(),
            "marble": self.marble.id(),
            "animate": self.animate,
        })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "city" => {
                let next = settings::one(&city_ids(), value)?;
                if next != self.city || self.preview {
                    self.city = next;
                    if self.custom_location.is_none() {
                        self.resolved = None;
                        self.clear_weather();
                    }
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
            "provider" => {
                let picked = settings::one(&["open-meteo", "openweather", "weatherapi"], value)?;
                let next = Provider::from_id(picked).unwrap_or(Provider::OpenMeteo);
                if next != self.provider || self.preview {
                    self.provider = next;
                    self.clear_weather();
                }
            }
            "api_key" => {
                let next = settings::text(value)?;
                if next != self.api_key {
                    self.api_key = next;
                    if self.provider.needs_key() {
                        self.clear_weather();
                    }
                }
            }
            "units" => {
                let picked = settings::one(&["metric", "imperial"], value)?;
                self.units = Units::from_id(picked).unwrap_or(Units::Metric);
            }
            "marble" => {
                let picked = settings::one(&["condition", "city", "compact"], value)?;
                self.marble = MarbleMode::from_id(picked).unwrap_or(MarbleMode::Condition);
            }
            "animate" => self.animate = settings::toggle(value)?,
            _ => return Err(format!("Weather has no setting \"{key}\"")),
        }
        Ok(())
    }

    fn commands(&self) -> Vec<Command> {
        let mut out = vec![Command { key: "refresh".into(), label: "Refresh weather now".into() }];
        match self.provider {
            Provider::OpenWeather => out.push(Command { key: "api_help".into(), label: "Get a free OpenWeather key".into() }),
            Provider::WeatherApi => out.push(Command { key: "api_help".into(), label: "Get a free WeatherAPI key".into() }),
            Provider::OpenMeteo => {}
        }
        out
    }

    fn command(&mut self, key: &str, _: Instant) -> Action {
        match key {
            "refresh" => {
                self.failed = None;
                self.preview = false;
                Action::None
            }
            "api_help" => match self.provider {
                Provider::OpenWeather => Action::Open("https://openweathermap.org/api".into()),
                Provider::WeatherApi => Action::Open("https://www.weatherapi.com/signup.aspx".into()),
                Provider::OpenMeteo => Action::None,
            },
            _ => Action::None,
        }
    }

    fn fetches(&self) -> Vec<Fetch> {
        if self.preview || self.missing_key() {
            return Vec::new();
        }
        let Some((name, lat, lon)) = self.coordinates() else {
            if let Some(custom) = &self.custom_location {
                return vec![Fetch { url: geocode_url(custom), every: EVERY }];
            }
            return vec![Fetch { url: GEOJS_URL.into(), every: EVERY }];
        };
        let _ = name;
        match self.provider {
            Provider::OpenMeteo => vec![Fetch { url: open_meteo_url(lat, lon), every: EVERY }],
            Provider::OpenWeather => {
                let key = self.api_key.as_deref().unwrap_or("");
                vec![
                    Fetch { url: owm_current_url(lat, lon, key), every: EVERY },
                    Fetch { url: owm_forecast_url(lat, lon, key), every: EVERY },
                ]
            }
            Provider::WeatherApi => {
                let key = self.api_key.as_deref().unwrap_or("");
                vec![Fetch { url: weatherapi_url(lat, lon, key), every: EVERY }]
            }
        }
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        let Some(body) = body else {
            self.failed = Some(if self.provider.needs_key() { "Weather offline or key rejected".into() } else { "Weather offline".into() });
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
        if url.starts_with(OPEN_METEO_URL) {
            if let Some(snap) = parse_open_meteo(&value, &name) {
                self.snapshot = Some(snap);
                self.failed = None;
            } else {
                self.failed = Some("Weather data incomplete".into());
            }
            return;
        }
        if url.starts_with(OWM_WEATHER_URL) {
            if let Some(cur) = parse_owm_current(&value, &name) {
                self.owm_current = Some(cur);
                self.merge_owm();
            } else {
                self.failed = Some("OpenWeather response invalid".into());
            }
            return;
        }
        if url.starts_with(OWM_FORECAST_URL) {
            self.owm_forecast = Some(value);
            self.merge_owm();
            return;
        }
        if url.starts_with(WEATHERAPI_URL) {
            if let Some(snap) = parse_weatherapi(&value, &name) {
                self.snapshot = Some(snap);
                self.failed = None;
            } else {
                self.failed = Some("WeatherAPI response invalid".into());
            }
        }
    }
}

fn city_choices() -> Vec<Choice> {
    PLACES.iter().map(|p| Choice::new(p.id, p.name, p.group)).collect()
}

fn city_ids() -> Vec<&'static str> {
    PLACES.iter().map(|p| p.id).collect()
}

fn provider_choices() -> Vec<Choice> {
    vec![
        Choice::new("open-meteo", "Open-Meteo", ""),
        Choice::new("openweather", "OpenWeather", ""),
        Choice::new("weatherapi", "WeatherAPI", ""),
    ]
}

fn unit_choices() -> Vec<Choice> {
    vec![Choice::new("metric", "\u{b0}C \u{b7} km/h", ""), Choice::new("imperial", "\u{b0}F \u{b7} mph", "")]
}

fn marble_choices() -> Vec<Choice> {
    vec![Choice::new("condition", "Temp + sky", ""), Choice::new("city", "City + temp", ""), Choice::new("compact", "Temp only", "")]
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

fn owm_current_url(lat: f64, lon: f64, key: &str) -> String {
    format!("{OWM_WEATHER_URL}?lat={lat:.4}&lon={lon:.4}&units=metric&appid={}", encode_query(key))
}

fn owm_forecast_url(lat: f64, lon: f64, key: &str) -> String {
    format!("{OWM_FORECAST_URL}?lat={lat:.4}&lon={lon:.4}&units=metric&appid={}", encode_query(key))
}

fn weatherapi_url(lat: f64, lon: f64, key: &str) -> String {
    format!("{WEATHERAPI_URL}?key={}&q={lat:.4},{lon:.4}&days=5&aqi=no&alerts=no", encode_query(key))
}

pub fn parse_coords(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.trim().split_once(',')?;
    let lat: f64 = a.trim().parse().ok()?;
    let lon: f64 = b.trim().parse().ok()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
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
    let city = value["city"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let region = value["region"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let name = city.or(region).unwrap_or("Local").to_string();
    Some(ResolvedPlace { query: query.to_string(), name, lat, lon })
}

fn parse_geocode(value: &Value, query: &str) -> Option<ResolvedPlace> {
    let first = value["results"].as_array()?.first()?;
    let lat = num(&first["latitude"])?;
    let lon = num(&first["longitude"])?;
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

pub fn sky_from_owm(id: i64, is_day: bool, wind_kmh: f32) -> (Sky, &'static str) {
    match id {
        200..=299 => (Sky::Storm, "Thunderstorm"),
        300..=399 => (Sky::Drizzle, "Drizzle"),
        500..=531 => (Sky::Rain, "Rain"),
        600..=699 => (Sky::Snow, "Snow"),
        700..=781 => (Sky::Fog, "Mist"),
        800 if wind_kmh >= 38.0 => (Sky::Wind, "Windy"),
        800 => (if is_day { Sky::ClearDay } else { Sky::ClearNight }, "Clear"),
        801 | 802 => (if is_day { Sky::PartlyCloudyDay } else { Sky::PartlyCloudyNight }, "Partly cloudy"),
        803 | 804 => (Sky::Cloudy, "Cloudy"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}

pub fn sky_from_weatherapi(code: i64, is_day: bool) -> Sky {
    match code {
        1000 => {
            if is_day {
                Sky::ClearDay
            } else {
                Sky::ClearNight
            }
        }
        1003 => {
            if is_day {
                Sky::PartlyCloudyDay
            } else {
                Sky::PartlyCloudyNight
            }
        }
        1006 | 1009 => Sky::Cloudy,
        1030 | 1135 | 1147 => Sky::Fog,
        1063 | 1150 | 1153 | 1168 | 1171 => Sky::Drizzle,
        1087 | 1273 | 1276 | 1279 | 1282 => Sky::Storm,
        1066 | 1069 | 1072 | 1114 | 1117 | 1204..=1237 | 1249..=1264 => Sky::Snow,
        _ => Sky::Rain,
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
    let feels_c = cur.get("apparent_temperature").and_then(Value::as_f64).unwrap_or(temp_c as f64) as f32;
    let humidity = cur.get("relative_humidity_2m").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 100.0).round() as u8;
    let precip_mm = cur.get("precipitation").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let wind_kmh = cur.get("wind_speed_10m").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let wind_dir = cur.get("wind_direction_10m").and_then(Value::as_f64).map(compass).unwrap_or_default();
    let is_day = cur.get("is_day").and_then(Value::as_i64).unwrap_or(1) != 0;
    let code = cur.get("weather_code").and_then(Value::as_i64).unwrap_or(0);
    let (sky, condition) = sky_from_wmo(code, is_day, wind_kmh);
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
        let cur_hour = &cur_time[..cur_time.len().min(13)];
        if let Some(pos) = times.iter().position(|t| t.as_str().is_some_and(|s| s.starts_with(cur_hour) || s >= cur_time)) {
            start_idx = pos;
        }
    }
    let uv = h_uvs.and_then(|list| list.get(start_idx)).and_then(Value::as_f64).map(|u| u.max(0.0) as f32);

    let mut hourly = Vec::new();
    if let (Some(times), Some(temps)) = (h_times, h_temps) {
        for offset in 0..6 {
            let idx = start_idx + offset;
            let Some(t_c) = temps.get(idx).and_then(Value::as_f64) else {
                break;
            };
            let label = if offset == 0 {
                "Now".to_string()
            } else {
                times.get(idx).and_then(Value::as_str).map(iso_hour_label).unwrap_or_default()
            };
            let h_code = h_codes.and_then(|l| l.get(idx)).and_then(Value::as_i64).unwrap_or(code);
            let h_day = h_days.and_then(|l| l.get(idx)).and_then(Value::as_i64).unwrap_or(1) != 0;
            let (h_sky, _) = sky_from_wmo(h_code, h_day, 0.0);
            let rain_pct = h_probs.and_then(|l| l.get(idx)).and_then(Value::as_f64).map(|p| p.clamp(0.0, 100.0).round() as u8);
            hourly.push(RawHour { label, sky: h_sky, temp_c: t_c as f32, rain_pct });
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

    let (high_c, low_c) = daily.first().map_or((temp_c, temp_c), |d| (d.high_c, d.low_c));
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
        high_c,
        low_c,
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

fn parse_owm_current(value: &Value, fallback_name: &str) -> Option<OwmCurrent> {
    let main = value.get("main")?.as_object()?;
    let temp_c = main.get("temp")?.as_f64()? as f32;
    let feels_c = main.get("feels_like").and_then(Value::as_f64).unwrap_or(temp_c as f64) as f32;
    let low_c = main.get("temp_min").and_then(Value::as_f64).unwrap_or(temp_c as f64) as f32;
    let high_c = main.get("temp_max").and_then(Value::as_f64).unwrap_or(temp_c as f64) as f32;
    let humidity = main.get("humidity").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 100.0).round() as u8;
    let wind_ms = value["wind"]["speed"].as_f64().unwrap_or(0.0);
    let wind_kmh = (wind_ms * 3.6) as f32;
    let wind_dir = value["wind"]["deg"].as_f64().map(compass).unwrap_or_default();
    let precip_mm =
        value["rain"]["1h"].as_f64().or_else(|| value["rain"]["3h"].as_f64()).or_else(|| value["snow"]["1h"].as_f64()).unwrap_or(0.0)
            as f32;
    let w = value["weather"].as_array().and_then(|a| a.first());
    let id = w.and_then(|e| e["id"].as_i64()).unwrap_or(800);
    let icon = w.and_then(|e| e["icon"].as_str()).unwrap_or("01d");
    let is_day = !icon.ends_with('n');
    let (sky, default_cond) = sky_from_owm(id, is_day, wind_kmh);
    let condition = w.and_then(|e| e["main"].as_str()).filter(|s| !s.is_empty()).unwrap_or(default_cond).to_string();
    let name = value["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(fallback_name).to_string();
    let lat = value["coord"]["lat"].as_f64().unwrap_or(0.0);
    let lon = value["coord"]["lon"].as_f64().unwrap_or(0.0);
    Some(OwmCurrent { location: name, lat, lon, sky, condition, temp_c, feels_c, high_c, low_c, wind_kmh, wind_dir, humidity, precip_mm })
}

fn build_owm_snapshot(cur: &OwmCurrent, fc: &Value) -> Option<Snapshot> {
    let list = fc["list"].as_array()?;
    let mut hourly = Vec::with_capacity(6);
    hourly.push(RawHour {
        label: "Now".into(),
        sky: cur.sky,
        temp_c: cur.temp_c,
        rain_pct: list.first().and_then(|e| e["pop"].as_f64()).map(|p| (p * 100.0).round() as u8),
    });
    for item in list.iter().take(5) {
        let Some(t_c) = item["main"]["temp"].as_f64() else {
            continue;
        };
        let dt_txt = item["dt_txt"].as_str().unwrap_or("");
        let label = dt_txt.split_once(' ').map_or("".into(), |(_, t)| t.get(..5).unwrap_or(t).to_string());
        let w = item["weather"].as_array().and_then(|a| a.first());
        let id = w.and_then(|e| e["id"].as_i64()).unwrap_or(800);
        let is_day = w.and_then(|e| e["icon"].as_str()).is_none_or(|i| !i.ends_with('n'));
        let (sky, _) = sky_from_owm(id, is_day, 0.0);
        let rain_pct = item["pop"].as_f64().map(|p| (p * 100.0).clamp(0.0, 100.0).round() as u8);
        hourly.push(RawHour { label, sky, temp_c: t_c as f32, rain_pct });
    }

    let mut days: Vec<(String, f32, f32, Sky, u8)> = Vec::new();
    for item in list {
        let dt_txt = item["dt_txt"].as_str().unwrap_or("");
        let Some((date, _)) = dt_txt.split_once(' ') else {
            continue;
        };
        let Some(t_min) = item["main"]["temp_min"].as_f64() else {
            continue;
        };
        let t_max = item["main"]["temp_max"].as_f64().unwrap_or(t_min);
        let w = item["weather"].as_array().and_then(|a| a.first());
        let id = w.and_then(|e| e["id"].as_i64()).unwrap_or(800);
        let (sky, _) = sky_from_owm(id, true, 0.0);
        let pop = item["pop"].as_f64().map(|p| (p * 100.0).clamp(0.0, 100.0).round() as u8).unwrap_or(0);
        if let Some(last) = days.last_mut().filter(|d| d.0 == date) {
            last.1 = last.1.min(t_min as f32);
            last.2 = last.2.max(t_max as f32);
            last.4 = last.4.max(pop);
            if dt_txt.contains("12:00") {
                last.3 = sky;
            }
        } else {
            days.push((date.to_string(), t_min as f32, t_max as f32, sky, pop));
        }
    }

    let daily: Vec<RawDay> = days
        .into_iter()
        .take(5)
        .enumerate()
        .map(|(i, (date, lo, hi, sky, pop))| RawDay {
            label: if i == 0 { "Today".into() } else { weekday_for_iso(&date) },
            sky,
            low_c: if i == 0 { lo.min(cur.low_c) } else { lo },
            high_c: if i == 0 { hi.max(cur.high_c) } else { hi },
            rain_pct: (pop > 0).then_some(pop),
            today: i == 0,
        })
        .collect();
    let (high_c, low_c) = daily.first().map_or((cur.high_c, cur.low_c), |d| (d.high_c, d.low_c));
    Some(Snapshot {
        location: cur.location.clone(),
        lat: cur.lat,
        lon: cur.lon,
        sky: cur.sky,
        condition: cur.condition.clone(),
        temp_c: cur.temp_c,
        feels_c: cur.feels_c,
        high_c,
        low_c,
        wind_kmh: cur.wind_kmh,
        wind_dir: cur.wind_dir.clone(),
        humidity: cur.humidity,
        precip_mm: cur.precip_mm,
        uv: None,
        hourly,
        daily,
        updated_at: crate::clock::local_time(epoch()),
    })
}

fn parse_weatherapi(value: &Value, fallback_name: &str) -> Option<Snapshot> {
    let cur = value.get("current")?.as_object()?;
    let loc = value.get("location")?.as_object()?;
    let name = loc.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(fallback_name).to_string();
    let lat = loc.get("lat").and_then(Value::as_f64).unwrap_or(0.0);
    let lon = loc.get("lon").and_then(Value::as_f64).unwrap_or(0.0);
    let localtime = loc.get("localtime").and_then(Value::as_str).unwrap_or("");
    let updated_at = localtime.split_once(' ').map_or_else(String::new, |(_, t)| t.to_string());

    let temp_c = cur.get("temp_c")?.as_f64()? as f32;
    let feels_c = cur.get("feelslike_c").and_then(Value::as_f64).unwrap_or(temp_c as f64) as f32;
    let humidity = cur.get("humidity").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 100.0).round() as u8;
    let wind_kmh = cur.get("wind_kph").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let wind_dir = cur.get("wind_dir").and_then(Value::as_str).unwrap_or("").to_string();
    let precip_mm = cur.get("precip_mm").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let uv = cur.get("uv").and_then(Value::as_f64).map(|u| u.max(0.0) as f32);
    let is_day = cur.get("is_day").and_then(Value::as_i64).unwrap_or(1) != 0;
    let code = cur.get("condition").and_then(|c| c["code"].as_i64()).unwrap_or(1000);
    let condition = cur.get("condition").and_then(|c| c["text"].as_str()).filter(|s| !s.is_empty()).unwrap_or("Clear").to_string();
    let sky = sky_from_weatherapi(code, is_day);

    let forecast_days = value["forecast"]["forecastday"].as_array()?;
    let mut all_hours: Vec<&Value> = Vec::new();
    for day in forecast_days.iter().take(2) {
        if let Some(hours) = day["hour"].as_array() {
            all_hours.extend(hours.iter());
        }
    }
    let cur_hour_prefix = localtime.split_once(':').map_or(localtime, |(prefix, _)| prefix);
    let start_idx =
        all_hours.iter().position(|h| h["time"].as_str().is_some_and(|t| t.starts_with(cur_hour_prefix) || t >= localtime)).unwrap_or(0);
    let mut hourly = Vec::new();
    for (offset, h) in all_hours.iter().skip(start_idx).take(6).enumerate() {
        let Some(t_c) = h["temp_c"].as_f64() else {
            continue;
        };
        let label = if offset == 0 {
            "Now".to_string()
        } else {
            h["time"].as_str().and_then(|s| s.split_once(' ').map(|(_, t)| t.to_string())).unwrap_or_default()
        };
        let h_code = h["condition"]["code"].as_i64().unwrap_or(code);
        let h_day = h["is_day"].as_i64().unwrap_or(1) != 0;
        let rain_pct = h["chance_of_rain"].as_f64().map(|p| p.clamp(0.0, 100.0).round() as u8);
        hourly.push(RawHour { label, sky: sky_from_weatherapi(h_code, h_day), temp_c: t_c as f32, rain_pct });
    }

    let daily: Vec<RawDay> = forecast_days
        .iter()
        .take(5)
        .enumerate()
        .filter_map(|(i, d)| {
            let day = d.get("day")?;
            let hi = day["maxtemp_c"].as_f64()? as f32;
            let lo = day["mintemp_c"].as_f64()? as f32;
            let d_code = day["condition"]["code"].as_i64().unwrap_or(code);
            let rain_pct = day["daily_chance_of_rain"].as_f64().map(|p| p.clamp(0.0, 100.0).round() as u8);
            let date = d["date"].as_str().unwrap_or("");
            Some(RawDay {
                label: if i == 0 { "Today".into() } else { weekday_for_iso(date) },
                sky: sky_from_weatherapi(d_code, true),
                low_c: lo,
                high_c: hi,
                rain_pct,
                today: i == 0,
            })
        })
        .collect();
    let (high_c, low_c) = daily.first().map_or((temp_c, temp_c), |d| (d.high_c, d.low_c));
    Some(Snapshot {
        location: name,
        lat,
        lon,
        sky,
        condition,
        temp_c,
        feels_c,
        high_c,
        low_c,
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
        feels_c: temp_c + 1.0,
        high_c: temp_c + 3.0,
        low_c: temp_c - 5.0,
        wind_kmh,
        wind_dir: "NE".into(),
        humidity,
        precip_mm,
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

        w.set("units", &json!("imperial")).unwrap();
        let status = w.idle(Instant::now()).conform();
        assert_eq!(status.summary(), "Calm [76\u{b0} \u{b7} Partly cloudy]");
    }

    #[test]
    fn parses_openweather_current_and_forecast() {
        let mut w = Weather::new();
        w.set("city", &json!("london")).unwrap();
        w.set("provider", &json!("openweather")).unwrap();
        assert!(w.fields().iter().any(|f| f.key == "api_key"));
        assert!(w.fetches().is_empty(), "keyed provider waits for an API key");

        w.set("api_key", &json!("demo-key")).unwrap();
        let fetches = w.fetches();
        assert_eq!(fetches.len(), 2);

        let cur = json!({
            "coord": { "lat": 51.51, "lon": -0.13 },
            "name": "London",
            "main": { "temp": 12.2, "feels_like": 10.5, "temp_min": 10.0, "temp_max": 14.0, "humidity": 78 },
            "wind": { "speed": 5.0, "deg": 270.0 },
            "weather": [{ "id": 500, "main": "Rain", "icon": "10d" }],
            "rain": { "1h": 1.5 }
        });
        let fc = json!({
            "list": [
                { "dt_txt": "2026-12-06 15:00:00", "main": { "temp": 13.0, "temp_min": 12.0, "temp_max": 13.5 }, "pop": 0.6, "weather": [{ "id": 500, "icon": "10d" }] },
                { "dt_txt": "2026-12-07 12:00:00", "main": { "temp": 11.0, "temp_min": 8.0, "temp_max": 12.0 }, "pop": 0.2, "weather": [{ "id": 801, "icon": "02d" }] }
            ]
        });
        w.fetched(&fetches[0].url, Some(&cur.to_string()), Instant::now());
        w.fetched(&fetches[1].url, Some(&fc.to_string()), Instant::now());
        let Section::Weather(card) = &w.sections(Instant::now())[0] else {
            panic!("expected weather card");
        };
        assert_eq!(card.sky, Sky::Rain);
        assert_eq!(card.metrics[0].value, "18 km/h");
        assert_eq!(card.metrics[0].note, "W");
        assert_eq!(card.daily.len(), 2);
    }

    #[test]
    fn parses_weatherapi_forecast() {
        let mut w = Weather::new();
        w.set("city", &json!("tokyo")).unwrap();
        w.set("provider", &json!("weatherapi")).unwrap();
        w.set("api_key", &json!("wa-key")).unwrap();
        let url = w.fetches()[0].url.clone();
        let body = json!({
            "location": { "name": "Tokyo", "lat": 35.68, "lon": 139.65, "localtime": "2026-12-06 21:15" },
            "current": {
                "temp_c": 9.5,
                "feelslike_c": 8.0,
                "humidity": 52,
                "wind_kph": 11.0,
                "wind_dir": "NW",
                "precip_mm": 0.0,
                "uv": 0.0,
                "is_day": 0,
                "condition": { "code": 1000, "text": "Clear" }
            },
            "forecast": {
                "forecastday": [{
                    "date": "2026-12-06",
                    "day": { "maxtemp_c": 14.0, "mintemp_c": 6.0, "daily_chance_of_rain": 0, "condition": { "code": 1000 } },
                    "hour": [
                        { "time": "2026-12-06 21:00", "temp_c": 9.5, "is_day": 0, "chance_of_rain": 0, "condition": { "code": 1000 } },
                        { "time": "2026-12-06 22:00", "temp_c": 8.9, "is_day": 0, "chance_of_rain": 0, "condition": { "code": 1000 } }
                    ]
                }]
            }
        });
        w.fetched(&url, Some(&body.to_string()), Instant::now());
        let Section::Weather(card) = &w.sections(Instant::now())[0] else {
            panic!("expected weather card");
        };
        assert_eq!(card.sky, Sky::ClearNight);
        assert_eq!(card.location, "Tokyo");
        assert_eq!(card.temp, "10\u{b0}");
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
        w.set("marble", &json!("city")).unwrap();
        assert_eq!(w.idle(Instant::now()).conform().summary(), "Calm [Miami \u{b7} 19\u{b0}]");
    }
}
