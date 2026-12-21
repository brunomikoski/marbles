use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::draw::Rgba;
use crate::hardware::{BatteryInfo, Remote, Snapshot, SAMPLE_PATH};
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{
    Action, BarList, BarRow, Check, Command, Glyph, Hero, Integration, Item, Meter, Pager, Part, Section, SeriesStyle, Status, Tile, Tone,
};
use crate::toggles;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const ON_ISLAND: usize = 3;
const HISTORY_LIMIT: usize = 30;
const ALERT_PCT: f32 = 80.0;
const METER_DISKS: usize = 2;
const DEFAULT_METRICS: [&str; 3] = ["cpu", "gpu", "memory"];
const INTERVALS: [&str; 4] = ["2", "3", "5", "10"];
const TEMP_UNITS: [&str; 2] = ["c", "f"];
const KIB: f64 = 1024.0;
const MIB: f64 = KIB * 1024.0;
const GIB: f64 = MIB * 1024.0;
const TIB: f64 = GIB * 1024.0;

const METRIC_IDS: [&str; 8] = ["cpu", "gpu", "memory", "vram", "temp", "net", "disk", "battery"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TempUnit {
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    fn id(self) -> &'static str {
        match self {
            TempUnit::Celsius => "c",
            TempUnit::Fahrenheit => "f",
        }
    }

    fn from_id(value: &str) -> Option<Self> {
        match value {
            "c" => Some(TempUnit::Celsius),
            "f" => Some(TempUnit::Fahrenheit),
            _ => None,
        }
    }
}

struct MetricEntry {
    label: &'static str,
    value: String,
    usage: Option<f32>,
}

pub struct Hardware {
    remote: Option<Remote>,
    metrics: Vec<&'static str>,
    interval: u64,
    temp_unit: TempUnit,
    current: Option<Snapshot>,
    cpu_history: VecDeque<f32>,
    gpu_history: VecDeque<f32>,
    mem_history: VecDeque<f32>,
    net_history: VecDeque<f32>,
    page: usize,
    awake: bool,
    screen: bool,
    calm: Option<u128>,
    quick: Option<u128>,
    games: bool,
}

impl Hardware {
    pub fn new(remote: Option<Remote>) -> Self {
        Self {
            remote,
            metrics: DEFAULT_METRICS.to_vec(),
            interval: 3,
            temp_unit: TempUnit::Celsius,
            current: None,
            cpu_history: VecDeque::with_capacity(HISTORY_LIMIT),
            gpu_history: VecDeque::with_capacity(HISTORY_LIMIT),
            mem_history: VecDeque::with_capacity(HISTORY_LIMIT),
            net_history: VecDeque::with_capacity(HISTORY_LIMIT),
            page: 0,
            awake: false,
            screen: false,
            calm: None,
            quick: None,
            games: false,
        }
    }

    fn switches(&self, snap: &Snapshot) -> Vec<Check> {
        let switch = |key: &str, label: &str, on: bool| Check { key: key.into(), label: label.into(), on };
        let mut switches = vec![switch("awake", "Keep PC awake", self.awake), switch("screen", "Keep screen on", self.screen)];
        if let Some(on) = snap.fast_plan {
            switches.push(switch("fast", "High performance", on));
        }
        if let Some(on) = snap.mic_muted {
            switches.push(switch("mic", "Mute microphone", on));
        }
        switches
    }

    fn hold(&mut self, awake: bool, screen: bool) {
        self.awake = awake;
        self.screen = screen;
        toggles::hold(awake, screen);
    }

    fn flip_plan(&mut self) {
        let Some(on) = self.current.as_ref().and_then(|snap| snap.fast_plan).map(|fast| !fast) else {
            return;
        };
        let back = match on {
            true => self.quick,
            false => self.calm,
        };
        let Some(target) = toggles::pick(on, &toggles::plans(), back) else {
            return;
        };
        let left = toggles::active();
        if !toggles::switch(target) {
            note!("hardware: power plan {target:032x} refused");
            return;
        }
        match on {
            true => self.calm = left.or(self.calm),
            false => self.quick = left.or(self.quick),
        }
        if let Some(snap) = &mut self.current {
            snap.fast_plan = Some(on);
        }
    }

    fn flip_mic(&mut self) {
        let Some(on) = self.current.as_ref().and_then(|snap| snap.mic_muted).map(|muted| !muted) else {
            return;
        };
        let Some(mic) = toggles::microphone() else {
            return;
        };
        if !toggles::mute(&mic, on) {
            note!("hardware: microphone refused to change");
            return;
        }
        if let Some(snap) = &mut self.current {
            snap.mic_muted = Some(on);
        }
    }

    fn record(&mut self, snap: Snapshot) {
        push_capped(&mut self.cpu_history, snap.cpu_pct);
        if let Some(gpu) = snap.gpu_pct {
            push_capped(&mut self.gpu_history, gpu);
        }
        push_capped(&mut self.mem_history, snap.mem_pct);
        push_capped(&mut self.net_history, snap.net_down_bps as f32);
        self.current = Some(snap);
    }

    fn resolved_metrics(&self, snap: &Snapshot) -> Vec<MetricEntry> {
        let mut out = Vec::new();
        for &id in &self.metrics {
            match id {
                "cpu" => out.push(MetricEntry {
                    label: "CPU",
                    value: format_pct(snap.cpu_pct),
                    usage: Some((snap.cpu_pct / 100.0).clamp(0.0, 1.0)),
                }),
                "gpu" => {
                    if let Some(pct) = snap.gpu_pct {
                        out.push(MetricEntry { label: "GPU", value: format_pct(pct), usage: Some((pct / 100.0).clamp(0.0, 1.0)) });
                    }
                }
                "memory" => out.push(MetricEntry {
                    label: "RAM",
                    value: format_pct(snap.mem_pct),
                    usage: Some((snap.mem_pct / 100.0).clamp(0.0, 1.0)),
                }),
                "vram" => {
                    if snap.vram_total > 0 {
                        let frac = (snap.vram_used as f64 / snap.vram_total as f64).clamp(0.0, 1.0) as f32;
                        out.push(MetricEntry { label: "VRAM", value: format_pct(frac * 100.0), usage: Some(frac) });
                    }
                }
                "temp" => {
                    if let Some(c) = snap.gpu_temp_c {
                        out.push(MetricEntry { label: "GPU", value: format_temp(c, self.temp_unit), usage: None });
                    }
                }
                "net" => {
                    let peak = snap.net_down_bps.max(snap.net_up_bps);
                    let arrow = if snap.net_up_bps > snap.net_down_bps { "\u{2191}" } else { "\u{2193}" };
                    out.push(MetricEntry { label: "Net", value: format!("{arrow} {}", format_rate(peak)), usage: None });
                }
                "disk" => {
                    if let Some(disk) = snap.disks.first().filter(|d| d.total > 0) {
                        let frac = (disk.used as f64 / disk.total as f64).clamp(0.0, 1.0) as f32;
                        out.push(MetricEntry { label: "Disk", value: format_pct(frac * 100.0), usage: Some(frac) });
                    }
                }
                "battery" => {
                    if let Some(bat) = &snap.battery {
                        out.push(MetricEntry {
                            label: "Bat",
                            value: format!("{:02}%", bat.percent),
                            usage: Some(bat.percent as f32 / 100.0),
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn page_status(&self, entries: &[MetricEntry]) -> Status {
        if entries.is_empty() {
            let title = if self.metrics.is_empty() { "Pick metrics" } else { "No readings" };
            return Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Cpu, INK), Part::Title(title.into())]);
        }
        if entries.len() == 1 {
            let entry = &entries[0];
            let mut parts = vec![Part::Glyph(Glyph::Cpu, INK)];
            if let Some(usage) = entry.usage {
                parts.push(Part::Usage(usage));
            }
            parts.push(Part::Detail(entry.label.into()));
            parts.push(Part::Title(entry.value.clone()));
            return Status::new(Tone::Calm, parts).steady();
        }
        let mut parts = vec![Part::Glyph(Glyph::Cpu, INK)];
        for (index, entry) in entries.iter().enumerate() {
            if index > 0 {
                parts.push(Part::Divider);
            }
            parts.push(Part::Detail(entry.label.into()));
            parts.push(Part::Title(entry.value.clone()));
        }
        Status::new(Tone::Calm, parts).steady()
    }

    fn overview_sections(&self, snap: &Snapshot) -> Vec<Section> {
        let mut sections = Vec::new();
        let cpu_note = match snap.cpu_mhz > 0 {
            true => format_ghz(snap.cpu_mhz),
            false if snap.threads > 0 => format!("{} threads", snap.threads),
            false => snap.cpu_name.clone(),
        };
        let mut tiles = vec![Tile {
            key: "cpu".into(),
            label: "CPU".into(),
            value: format_pct(snap.cpu_pct),
            note: cpu_note,
            tone: tile_tone(snap.cpu_pct),
            clickable: true,
        }];
        if let Some(gpu_pct) = snap.gpu_pct {
            let note = match snap.gpu_temp_c {
                Some(temp) => format_temp(temp, self.temp_unit),
                None => snap.gpu_name.clone(),
            };
            tiles.push(Tile {
                key: "gpu".into(),
                label: "GPU".into(),
                value: format_pct(gpu_pct),
                note,
                tone: tile_tone(gpu_pct),
                clickable: true,
            });
        }
        tiles.push(Tile {
            key: "memory".into(),
            label: "Memory".into(),
            value: format_pct(snap.mem_pct),
            note: format_gb_pair(snap.mem_used, snap.mem_total),
            tone: tile_tone(snap.mem_pct),
            clickable: true,
        });
        sections.push(Section::Tiles(tiles));

        let mut rows = vec![BarRow {
            key: "network".into(),
            label: "Network".into(),
            detail: format!("\u{2191} {}", format_rate(snap.net_up_bps)),
            value: format!("\u{2193} {}", format_rate(snap.net_down_bps)),
            fill: None,
            clickable: true,
        }];
        if let Some(bat) = &snap.battery {
            rows.push(BarRow {
                key: "battery".into(),
                label: "Battery".into(),
                detail: battery_note(bat),
                value: format!("{:02}%", bat.percent),
                fill: Some(bat.percent as f32 / 100.0),
                clickable: true,
            });
        }
        sections.push(Section::Bars(BarList { heading: String::new(), rows, accent: None }));

        let mut meters = Vec::new();
        if snap.vram_total > 0 {
            let used = (snap.vram_used as f64 / snap.vram_total as f64).clamp(0.0, 1.0) as f32;
            meters.push(Meter {
                key: "vram".into(),
                label: "VRAM".into(),
                used,
                pending: None,
                value: format_pct(used * 100.0),
                note: format_gb_pair(snap.vram_used, snap.vram_total),
            });
        }
        for disk in snap.disks.iter().filter(|d| d.total > 0).take(METER_DISKS) {
            let used = (disk.used as f64 / disk.total as f64).clamp(0.0, 1.0) as f32;
            let free = disk.total.saturating_sub(disk.used);
            meters.push(Meter {
                key: format!("disk:{}", disk.letter),
                label: format!("Disk {}:", disk.letter),
                used,
                pending: None,
                value: format_pct(used * 100.0),
                note: format!("{} free", format_bytes_short(free)),
            });
        }
        if !meters.is_empty() {
            sections.push(Section::Meters(meters));
        }
        sections.push(Section::Switches(self.switches(snap)));
        sections
    }

    fn history_sections(&self, snap: &Snapshot) -> Vec<Section> {
        let mut sections = Vec::new();
        let cpu_note = match snap.cpu_name.is_empty() {
            true => "CPU".into(),
            false => format!("CPU · {}", snap.cpu_name),
        };
        let cpu_badge = match snap.cpu_mhz > 0 {
            true => format_ghz(snap.cpu_mhz),
            false => String::new(),
        };
        sections.push(Section::Hero(Box::new(Hero {
            key: "hist-cpu".into(),
            value: format_pct(snap.cpu_pct),
            note: cpu_note,
            badge: cpu_badge,
            series: self.cpu_history.iter().copied().collect(),
            style: SeriesStyle::Line,
            accent: None,
            clickable: true,
        })));

        if let Some(gpu_pct) = snap.gpu_pct {
            let note = match snap.gpu_name.is_empty() {
                true => "GPU".into(),
                false => format!("GPU · {}", snap.gpu_name.trim_start_matches("GeForce ")),
            };
            let badge = match snap.gpu_temp_c {
                Some(temp) => format_temp(temp, self.temp_unit),
                None => String::new(),
            };
            sections.push(Section::Hero(Box::new(Hero {
                key: "hist-gpu".into(),
                value: format_pct(gpu_pct),
                note,
                badge,
                series: self.gpu_history.iter().copied().collect(),
                style: SeriesStyle::Line,
                accent: None,
                clickable: true,
            })));
        }

        let mem_badge = match snap.vram_total > 0 {
            true => format!("VRAM {}", format_bytes_short(snap.vram_used)),
            false => String::new(),
        };
        sections.push(Section::Hero(Box::new(Hero {
            key: "hist-mem".into(),
            value: format_pct(snap.mem_pct),
            note: format!("RAM · {}", format_gb_pair(snap.mem_used, snap.mem_total)),
            badge: mem_badge,
            series: self.mem_history.iter().copied().collect(),
            style: SeriesStyle::Line,
            accent: None,
            clickable: true,
        })));

        sections.push(Section::Hero(Box::new(Hero {
            key: "hist-net".into(),
            value: format!("\u{2193} {}", format_rate(snap.net_down_bps)),
            note: "Network · download".into(),
            badge: format!("\u{2191} {}", format_rate(snap.net_up_bps)),
            series: self.net_history.iter().copied().collect(),
            style: SeriesStyle::Line,
            accent: None,
            clickable: true,
        })));
        sections
    }
}

fn push_capped(history: &mut VecDeque<f32>, value: f32) {
    if history.len() >= HISTORY_LIMIT {
        history.pop_front();
    }
    history.push_back(value);
}

fn tile_tone(pct: f32) -> Tone {
    if pct >= ALERT_PCT {
        Tone::Alert
    } else {
        Tone::Calm
    }
}

fn metric_choices() -> Vec<Choice> {
    vec![
        Choice::new("cpu", "CPU", "Core"),
        Choice::new("gpu", "GPU", "Core"),
        Choice::new("memory", "Memory", "Core"),
        Choice::new("vram", "GPU memory", "Extra"),
        Choice::new("temp", "GPU temperature", "Extra"),
        Choice::new("net", "Network", "Extra"),
        Choice::new("disk", "System disk", "Extra"),
        Choice::new("battery", "Battery", "Extra"),
    ]
}

fn interval_choices() -> Vec<Choice> {
    vec![Choice::new("2", "2s", ""), Choice::new("3", "3s", ""), Choice::new("5", "5s", ""), Choice::new("10", "10s", "")]
}

fn temp_choices() -> Vec<Choice> {
    vec![Choice::new("c", "\u{b0}C", ""), Choice::new("f", "\u{b0}F", "")]
}

pub fn format_pct(pct: f32) -> String {
    let rounded = pct.round().clamp(0.0, 100.0) as u32;
    format!("{rounded:02}%")
}

pub fn format_ghz(mhz: u32) -> String {
    format!("{:.2} GHz", mhz as f64 / 1000.0)
}

fn format_temp(celsius: f32, unit: TempUnit) -> String {
    match unit {
        TempUnit::Celsius => format!("{:.0}\u{b0}C", celsius),
        TempUnit::Fahrenheit => format!("{:.0}\u{b0}F", celsius * 9.0 / 5.0 + 32.0),
    }
}

pub fn format_bytes_short(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= TIB {
        return format!("{:.1} TB", b / TIB);
    }
    if b >= GIB {
        let gb = b / GIB;
        return match gb >= 100.0 {
            true => format!("{:.0} GB", gb),
            false => format!("{:.1} GB", gb),
        };
    }
    if b >= MIB {
        return format!("{:.0} MB", b / MIB);
    }
    format!("{:.0} KB", (b / KIB).max(0.0))
}

pub fn format_gb_pair(used: u64, total: u64) -> String {
    if total == 0 {
        return String::new();
    }
    let used_gb = used as f64 / GIB;
    let total_gb = total as f64 / GIB;
    let total_str = match (total_gb - total_gb.round()).abs() < 0.1 {
        true => format!("{:.0}", total_gb.round()),
        false => format!("{:.1}", total_gb),
    };
    format!("{used_gb:.1} / {total_str} GB")
}

pub fn format_rate(bytes_per_sec: u64) -> String {
    let b = bytes_per_sec as f64;
    if b >= GIB {
        return format!("{:.1} GB/s", b / GIB);
    }
    if b >= MIB {
        let mb = b / MIB;
        return match mb >= 10.0 {
            true => format!("{mb:.0} MB/s"),
            false => format!("{mb:.1} MB/s"),
        };
    }
    if b >= KIB {
        return format!("{:.0} KB/s", b / KIB);
    }
    if bytes_per_sec == 0 {
        return "0 KB/s".into();
    }
    format!("{bytes_per_sec} B/s")
}

pub fn format_uptime(secs: u64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days > 0 {
        return format!("Up {days}d {}h", hours % 24);
    }
    if hours > 0 {
        return format!("Up {hours}h {}m", mins % 60);
    }
    format!("Up {}m", mins.max(1))
}

pub fn battery_note(bat: &BatteryInfo) -> String {
    if bat.charging {
        return "Charging".into();
    }
    if bat.plugged {
        return "Plugged in".into();
    }
    if let Some(secs) = bat.secs_left {
        let mins = secs / 60;
        let hours = mins / 60;
        if hours > 0 {
            return format!("{hours}h {}m left", mins % 60);
        }
        return format!("{mins}m left");
    }
    "On battery".into()
}

impl Integration for Hardware {
    fn id(&self) -> &str {
        "hardware"
    }

    fn title(&self) -> &str {
        "Hardware"
    }

    fn summary(&self) -> &str {
        "Live CPU, GPU, memory, network and disk usage"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, _: Instant) {
        if path != SAMPLE_PATH {
            reply.send(json!({ "error": format!("unknown hardware route \"{path}\"") }).to_string());
            return;
        }
        let Ok(value) = serde_json::from_slice::<Value>(body) else {
            reply.send(json!({ "error": "send the hardware sample as JSON" }).to_string());
            return;
        };
        match Snapshot::from_json(&value) {
            Ok(snap) => {
                self.record(snap);
                reply.send("ok".into());
            }
            Err(err) => {
                reply.send(json!({ "error": err }).to_string());
            }
        }
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let Some(snap) = &self.current else {
            return Vec::new();
        };
        let mut items = vec![
            Item {
                key: "cpu".into(),
                status: Status::new(Tone::Calm, vec![Part::Title("CPU".into()), Part::Detail(format_pct(snap.cpu_pct))]),
                busy: false,
                source: "",
                name: "CPU".into(),
                activity: (snap.cpu_mhz > 0).then(|| format_ghz(snap.cpu_mhz)),
                row: Default::default(),
                ask: None,
            },
            Item {
                key: "memory".into(),
                status: Status::new(Tone::Calm, vec![Part::Title("Memory".into()), Part::Detail(format_pct(snap.mem_pct))]),
                busy: false,
                source: "",
                name: "Memory".into(),
                activity: Some(format_gb_pair(snap.mem_used, snap.mem_total)),
                row: Default::default(),
                ask: None,
            },
        ];
        if let Some(gpu) = snap.gpu_pct {
            items.insert(
                1,
                Item {
                    key: "gpu".into(),
                    status: Status::new(Tone::Calm, vec![Part::Title("GPU".into()), Part::Detail(format_pct(gpu))]),
                    busy: false,
                    source: "",
                    name: "GPU".into(),
                    activity: snap.gpu_temp_c.map(|c| format_temp(c, self.temp_unit)),
                    row: Default::default(),
                    ask: None,
                },
            );
        }
        items
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        let Some(snap) = &self.current else {
            return vec![Section::Rows(vec![Item::row("reading", "Reading hardware…", "Task Manager", None)])];
        };
        if self.page != 0 {
            return self.history_sections(snap);
        }
        let mut sections = self.overview_sections(snap);
        if self.metrics.is_empty() {
            sections.insert(0, Section::Rows(vec![Item::row("metrics", "Choose taskbar metrics", "Select", None)]));
        } else if self.resolved_metrics(snap).is_empty() {
            sections.insert(
                0,
                Section::Rows(vec![Item::row(
                    "metrics",
                    "Readings unavailable",
                    "Change metrics",
                    Some("No data for the selected sensors.".into()),
                )]),
            );
        }
        sections
    }

    fn idle(&self, _: Instant) -> Status {
        let Some(snap) = &self.current else {
            return Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Cpu, INK), Part::Title("Reading\u{2026}".into())]);
        };
        let entries = self.resolved_metrics(snap);
        let end = entries.len().min(ON_ISLAND);
        self.page_status(&entries[..end])
    }

    fn pages(&self, _: Instant) -> Vec<Status> {
        let Some(snap) = &self.current else {
            return vec![self.idle(Instant::now())];
        };
        let entries = self.resolved_metrics(snap);
        if entries.len() <= ON_ISLAND {
            return vec![self.page_status(&entries)];
        }
        entries.chunks(ON_ISLAND).map(|chunk| self.page_status(chunk)).collect()
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        let Some(snap) = &self.current else {
            return Vec::new();
        };
        vec![Part::Detail(format_uptime(snap.uptime_secs))]
    }

    fn pager(&self, _: Instant) -> Option<Pager> {
        self.current.as_ref()?;
        Some(match self.page {
            0 => Pager { title: "Overview".into(), detail: String::new(), back: false, forward: true, away: false, tabs: true },
            _ => Pager {
                title: "History".into(),
                detail: match self.cpu_history.len() {
                    1 => "1 sample".into(),
                    n => format!("{n} samples"),
                },
                back: true,
                forward: false,
                away: true,
                tabs: true,
            },
        })
    }

    fn turn(&mut self, delta: i32, _: Instant) {
        if delta <= 0 {
            self.page = 0;
            return;
        }
        self.page = 1;
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        if key == "metrics" {
            return Action::Picker("metrics");
        }
        if key == "battery" {
            return Action::Open("ms-settings:powersleep".into());
        }
        if let Some(letter) = key.strip_prefix("disk:") {
            if let Some(ch) = letter.chars().next() {
                return Action::Open(format!("{ch}:\\"));
            }
        }
        Action::Open("taskmgr.exe".into())
    }

    fn press(&mut self, key: &str, _: Option<f32>, _: Instant) {
        match key {
            "awake" => self.hold(!self.awake, self.screen),
            "screen" => self.hold(self.awake, !self.screen),
            "fast" => self.flip_plan(),
            "mic" => self.flip_mic(),
            _ => {}
        }
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn save(&self, _: Instant) -> Value {
        json!({
            "awake": self.awake,
            "screen": self.screen,
            "calm": self.calm.map(|id| format!("{id:032x}")),
            "quick": self.quick.map(|id| format!("{id:032x}")),
        })
    }

    fn restore(&mut self, saved: &Value, _: Instant) {
        let plan = |key: &str| saved[key].as_str().and_then(|hex| u128::from_str_radix(hex, 16).ok());
        self.calm = plan("calm");
        self.quick = plan("quick");
        let awake = saved["awake"].as_bool().unwrap_or(false);
        let screen = saved["screen"].as_bool().unwrap_or(false);
        if awake || screen {
            self.hold(awake, screen);
        }
    }

    fn removed(&mut self) {
        if (self.awake, self.screen) == (false, false) {
            return;
        }
        note!("hardware: off the taskbar, so the PC may sleep again");
        self.hold(false, false);
    }

    fn widget(&self) -> bool {
        true
    }

    fn steady(&self) -> bool {
        true
    }

    fn through_games(&self) -> bool {
        self.games
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field::new("metrics", "Taskbar metrics", Kind::Pick { choices: metric_choices(), many: true })
                .with_description("Shows up to three readings at a time. Some sensors depend on your hardware."),
            Field::new("interval", "Taskbar refresh interval", Kind::Pick { choices: interval_choices(), many: false })
                .with_description("The open card refreshes every second."),
            Field::new("temp_unit", "Temperature", Kind::Pick { choices: temp_choices(), many: false }),
            Field::new("games", "Keep updating in games", Kind::Toggle)
                .with_description("Collect readings for History even in fullscreen games."),
        ]
    }

    fn settings(&self) -> Value {
        json!({
            "metrics": self.metrics,
            "interval": self.interval.to_string(),
            "temp_unit": self.temp_unit.id(),
            "games": self.games,
        })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "metrics" => self.metrics = settings::many(&METRIC_IDS, value)?,
            "interval" => {
                let picked = settings::one(&INTERVALS, value)?;
                let secs: u64 = picked.parse().map_err(|_| format!("invalid interval \"{picked}\""))?;
                self.interval = secs;
                if let Some(remote) = &self.remote {
                    remote.set_interval(Duration::from_secs(secs));
                }
            }
            "temp_unit" => {
                let picked = settings::one(&TEMP_UNITS, value)?;
                let Some(unit) = TempUnit::from_id(picked) else {
                    return Err(format!("unknown temperature unit \"{picked}\""));
                };
                self.temp_unit = unit;
            }
            "games" => self.games = settings::toggle(value)?,
            _ => return Err(format!("Hardware has no setting \"{key}\"")),
        }
        Ok(())
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            Command { key: "taskmgr".into(), label: "Open Task Manager".into() },
            Command { key: "resmon".into(), label: "Open Resource Monitor".into() },
        ]
    }

    fn command(&mut self, key: &str, _: Instant) -> Action {
        match key {
            "taskmgr" => Action::Open("taskmgr.exe".into()),
            "resmon" => Action::Open("resmon.exe".into()),
            _ => Action::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hardware::DiskInfo;
    use crate::inbox;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            cpu_pct: 24.4,
            cpu_mhz: 4850,
            cpu_name: "Ryzen 9 7950X".into(),
            threads: 32,
            mem_used: (17.3 * GIB) as u64,
            mem_total: 32 * GIB as u64,
            mem_pct: 54.1,
            gpu_pct: Some(12.2),
            gpu_name: "GeForce RTX 4090".into(),
            vram_used: (4.2 * GIB) as u64,
            vram_total: 24 * GIB as u64,
            gpu_temp_c: Some(46.0),
            gpu_fan_rpm: Some(1200),
            net_down_bps: 12_500_000,
            net_up_bps: 1_200_000,
            disks: vec![
                DiskInfo { letter: "C".into(), used: 420 * GIB as u64, total: 1000 * GIB as u64 },
                DiskInfo { letter: "D".into(), used: 900 * GIB as u64, total: 1000 * GIB as u64 },
            ],
            battery: None,
            uptime_secs: 2 * 86400 + 6 * 3600 + 15 * 60,
            fast_plan: Some(false),
            mic_muted: Some(false),
        }
    }

    fn switches(hw: &Hardware, at: Instant) -> Vec<(String, bool)> {
        let sections = hw.sections(at);
        let Some(Section::Switches(list)) = sections.last() else {
            return Vec::new();
        };
        list.iter().map(|switch| (switch.key.clone(), switch.on)).collect()
    }

    #[test]
    fn the_overview_offers_only_the_switches_this_pc_can_use() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        let mut snap = sample_snapshot();
        post_sample(&mut hw, &snap, at);
        let keys: Vec<String> = switches(&hw, at).into_iter().map(|(key, _)| key).collect();
        assert_eq!(keys, ["awake", "screen", "fast", "mic"]);

        snap.fast_plan = None;
        snap.mic_muted = None;
        post_sample(&mut hw, &snap, at);
        assert_eq!(switches(&hw, at), [("awake".to_string(), false), ("screen".to_string(), false)]);

        snap.fast_plan = Some(true);
        snap.mic_muted = Some(true);
        post_sample(&mut hw, &snap, at);
        assert!(switches(&hw, at).contains(&("fast".to_string(), true)), "the plan Windows reports, not one the dock assumes");
        assert!(switches(&hw, at).contains(&("mic".to_string(), true)));
        hw.turn(1, at);
        assert!(switches(&hw, at).is_empty(), "switches live on the Overview page only");
    }

    #[test]
    fn keeping_the_pc_awake_survives_a_restart() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        post_sample(&mut hw, &sample_snapshot(), at);
        hw.press("screen", None, at);
        assert!(switches(&hw, at).contains(&("screen".to_string(), true)));
        assert!(switches(&hw, at).contains(&("awake".to_string(), false)), "each switch stays its own");

        let mut again = Hardware::new(None);
        again.restore(&hw.save(at), at);
        post_sample(&mut again, &sample_snapshot(), at);
        assert!(switches(&again, at).contains(&("screen".to_string(), true)));

        again.press("screen", None, at);
        let mut off = Hardware::new(None);
        off.restore(&again.save(at), at);
        post_sample(&mut off, &sample_snapshot(), at);
        assert!(switches(&off, at).iter().all(|(_, on)| !on));
        toggles::hold(false, false);
    }

    #[test]
    fn taking_the_marble_off_the_taskbar_lets_the_pc_sleep_again() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        post_sample(&mut hw, &sample_snapshot(), at);
        hw.press("awake", None, at);
        hw.press("screen", None, at);
        hw.removed();
        assert!(switches(&hw, at).iter().all(|(_, on)| !on), "{:?}", switches(&hw, at));

        let mut again = Hardware::new(None);
        again.restore(&hw.save(at), at);
        post_sample(&mut again, &sample_snapshot(), at);
        assert!(switches(&again, at).iter().all(|(_, on)| !on), "a restart keeps it released");
    }

    #[test]
    fn the_power_plan_to_return_to_survives_a_restart() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        hw.calm = Some(toggles::BALANCED);
        hw.quick = Some(0x473b847f_5d7b_40ab_bcde_a693426366ae);
        let mut again = Hardware::new(None);
        again.restore(&hw.save(at), at);
        assert_eq!((again.calm, again.quick), (hw.calm, hw.quick));
    }

    fn post_sample(hw: &mut Hardware, snap: &Snapshot, at: Instant) -> String {
        let (reply, rx) = inbox::reply();
        hw.receive(SAMPLE_PATH, snap.to_json().to_string().as_bytes(), reply, at);
        rx.recv().unwrap()
    }

    #[test]
    fn formatters_render_human_units() {
        assert_eq!(format_pct(0.0), "00%");
        assert_eq!(format_pct(6.2), "06%");
        assert_eq!(format_pct(9.6), "10%");
        assert_eq!(format_pct(100.0), "100%");
        assert_eq!(format_ghz(4850), "4.85 GHz");
        assert_eq!(format_temp(46.0, TempUnit::Celsius), "46°C");
        assert_eq!(format_temp(40.0, TempUnit::Fahrenheit), "104°F");
        assert_eq!(format_bytes_short(512 * MIB as u64), "512 MB");
        assert_eq!(format_bytes_short(580 * GIB as u64), "580 GB");
        assert_eq!(format_gb_pair((17.3 * GIB) as u64, 32 * GIB as u64), "17.3 / 32 GB");
        assert_eq!(format_rate(0), "0 KB/s");
        assert_eq!(format_rate(12_500_000), "12 MB/s");
        assert_eq!(format_rate(2_500_000), "2.4 MB/s");
        assert_eq!(format_uptime(2 * 86400 + 6 * 3600), "Up 2d 6h");
        assert_eq!(format_uptime(3 * 3600 + 14 * 60), "Up 3h 14m");
        assert_eq!(format_uptime(90), "Up 1m");
        assert_eq!(battery_note(&BatteryInfo { percent: 80, plugged: true, charging: true, secs_left: None }), "Charging");
        assert_eq!(battery_note(&BatteryInfo { percent: 100, plugged: true, charging: false, secs_left: None }), "Plugged in");
        assert_eq!(
            battery_note(&BatteryInfo { percent: 64, plugged: false, charging: false, secs_left: Some(4 * 3600 + 12 * 60) }),
            "4h 12m left"
        );
    }

    #[test]
    fn marble_shows_reading_then_three_default_metrics_and_chunks_extras() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        assert_eq!(hw.idle(at).parts, [Part::Glyph(Glyph::Cpu, INK), Part::Title("Reading\u{2026}".into())]);

        assert_eq!(post_sample(&mut hw, &sample_snapshot(), at), "ok");
        assert!(hw.steady());
        let status = hw.idle(at);
        assert!(status.steady);
        assert_eq!(status.tone, Tone::Calm);
        assert_eq!(
            status.parts,
            [
                Part::Glyph(Glyph::Cpu, INK),
                Part::Detail("CPU".into()),
                Part::Title("24%".into()),
                Part::Divider,
                Part::Detail("GPU".into()),
                Part::Title("12%".into()),
                Part::Divider,
                Part::Detail("RAM".into()),
                Part::Title("54%".into()),
            ]
        );
        assert_eq!(hw.pages(at).len(), 1);

        hw.set("metrics", &json!(["cpu", "gpu", "memory", "net"])).unwrap();
        assert_eq!(hw.pages(at).len(), 2);

        hw.set("metrics", &json!(["cpu"])).unwrap();
        assert_eq!(
            hw.idle(at).parts,
            [Part::Glyph(Glyph::Cpu, INK), Part::Usage(0.244), Part::Detail("CPU".into()), Part::Title("24%".into())]
        );

        let mut single_digit = sample_snapshot();
        single_digit.cpu_pct = 6.2;
        post_sample(&mut hw, &single_digit, at);
        assert_eq!(
            hw.idle(at).parts,
            [Part::Glyph(Glyph::Cpu, INK), Part::Usage(0.062), Part::Detail("CPU".into()), Part::Title("06%".into())]
        );

        hw.set("metrics", &json!([])).unwrap();
        assert_eq!(hw.idle(at).parts, [Part::Glyph(Glyph::Cpu, INK), Part::Title("Pick metrics".into())]);
    }

    #[test]
    fn overview_and_history_sections_adapt_to_hardware_presence_and_alerts() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        let mut snap = sample_snapshot();
        snap.cpu_pct = 86.0;
        snap.battery = Some(BatteryInfo { percent: 72, plugged: false, charging: false, secs_left: Some(3600) });

        post_sample(&mut hw, &snap, at);
        let overview = hw.sections(at);
        assert!(
            matches!(&overview[0], Section::Tiles(tiles) if tiles.len() == 3 && tiles[0].tone == Tone::Alert && tiles[1].tone == Tone::Calm)
        );
        assert!(matches!(&overview[1], Section::Bars(bars) if bars.rows.len() == 2 && bars.rows[1].key == "battery"));
        assert!(matches!(&overview[2], Section::Meters(meters) if meters.len() == 3 && meters[0].key == "vram"));

        snap.battery = None;
        snap.gpu_pct = None;
        snap.vram_total = 0;
        post_sample(&mut hw, &snap, at);
        let desktop = hw.sections(at);
        assert!(matches!(&desktop[0], Section::Tiles(tiles) if tiles.len() == 2));
        assert!(matches!(&desktop[1], Section::Bars(bars) if bars.rows.len() == 1));
        assert!(matches!(&desktop[2], Section::Meters(meters) if meters.len() == 2 && meters[0].key == "disk:C"));

        assert_eq!(hw.pager(at).unwrap().title, "Overview");
        hw.turn(1, at);
        assert_eq!(hw.pager(at).unwrap().title, "History");
        let history = hw.sections(at);
        assert!(matches!(&history[0], Section::Hero(h) if h.style == SeriesStyle::Line && h.series.len() == 2));
        assert_eq!(history.len(), 3);
        assert_eq!(hw.net_history.back().copied(), Some(snap.net_down_bps as f32));
        assert!(hw.pager(at).unwrap().detail.contains('2'));
        hw.turn(0, at);
        hw.set("metrics", &json!(["gpu", "battery"])).unwrap();
        let Section::Rows(rows) = &hw.sections(at)[0] else { panic!("missing sensor help") };
        assert_eq!(hw.open(&rows[0].key, at), Action::Picker("metrics"));
        hw.set("metrics", &json!(["cpu", "gpu"])).unwrap();
        assert!(matches!(&hw.sections(at)[0], Section::Tiles(_)));
        hw.turn(0, at);
        assert_eq!(hw.pager(at).unwrap().title, "Overview");
    }

    #[test]
    fn history_ring_caps_at_thirty_samples_and_settings_validate() {
        let mut hw = Hardware::new(None);
        let at = Instant::now();
        let snap = sample_snapshot();
        for _ in 0..40 {
            post_sample(&mut hw, &snap, at);
        }
        assert_eq!(hw.cpu_history.len(), HISTORY_LIMIT);

        assert!(hw.set("metrics", &json!(["bogus"])).is_err());
        assert!(hw.set("interval", &json!("99")).is_err());
        assert!(hw.set("temp_unit", &json!("k")).is_err());
        assert!(hw.set("games", &json!("sometimes")).is_err());
        hw.set("interval", &json!("5")).unwrap();
        hw.set("temp_unit", &json!("f")).unwrap();
        assert_eq!(hw.settings(), json!({ "metrics": ["cpu", "gpu", "memory"], "interval": "5", "temp_unit": "f", "games": false }));
        hw.set("games", &json!(true)).unwrap();
        assert!(hw.through_games());

        assert_eq!(hw.open("cpu", at), Action::Open("taskmgr.exe".into()));
        assert_eq!(hw.open("battery", at), Action::Open("ms-settings:powersleep".into()));
        assert_eq!(hw.open("disk:C", at), Action::Open("C:\\".into()));
    }
}
