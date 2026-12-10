use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::{h, IInspectable, Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE};
use windows::UI::Color;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionBatchCompletedEventArgs, CompositionBatchTypes, CompositionColorBrush, CompositionMappingMode,
    CompositionObject, CompositionRoundedRectangleGeometry, CompositionSpriteShape, CompositionStrokeCap, Compositor, ContainerVisual,
    InsetClip, ShapeVisual, SpriteVisual,
};
use windows_numerics::{Matrix3x2, Vector2, Vector3};

use crate::clock::epoch;
use crate::draw::{self, Painter, Rgba, Symbol};
use crate::glass::{argb, color, ms, Motion, Shared};
use crate::icon::Icon;
use crate::island::{draw_part, DARK, INK, INK2, LIGHT_INK, LIGHT_INK2, LIGHT_TRACK, LIMIT_RED, TRACK};
use crate::status::{
    Ask, BarList, Callout, CalloutState, Cell, Check, CheckState, Checklist, Compose, Delivery, Glyph, Hero, Item, Meter, Note, Outcome,
    Pager, Part, Phases, Player, Sample, Section, SeriesStyle, Sky, Slot, Strip, Tile, Timeline, Tone, WeatherCard, AGENDA_WINDOW,
};
use crate::tally::{self, Digits, Odometer, Run};
use crate::weather_art;
use crate::zone;

const MIN_WIDTH: f32 = 280.0;
const ASK_WIDTH: f32 = 360.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 42.0;
const SPACE: f32 = 4.0;
const ROW: f32 = 34.0;
const FOOT: f32 = 8.0;
const GUTTER: f32 = 20.0;
const RADIUS: f32 = 22.0;
const INSET: f32 = 6.0;
const DOT: f32 = 7.0;
const DOT_SLOT: f32 = 16.0;
const TEXT_GAP: f32 = 7.0;
const ASK_LIFT: f32 = 6.0;
const ASK_GAP: f32 = 8.0;
const ASK_FOOT: f32 = 12.0;
const ACTIONS_GAP: f32 = 14.0;
const BUTTON_H: f32 = 30.0;
const BUTTON_PAD: f32 = 15.0;
const BUTTON_GAP: f32 = 8.0;
const HINT_GAP: f32 = 8.0;
const PRESS_X: f32 = 0.94;
const PRESS_Y: f32 = 0.92;
const KNOB_PRESS: f32 = 1.22;
const CODE_PAD: Vector2 = Vector2 { X: 10.0, Y: 6.0 };
const CODE_RADIUS: f32 = 10.0;
const ROW_RADIUS: f32 = 10.0;
const TILE_RADIUS: f32 = 12.0;
const LABEL_LIMIT: usize = 24;
const NAME_LIMIT: usize = 32;
const ACTIVITY_LIMIT: usize = 56;
const TILE_TEXT_LIMIT: usize = 22;
const SUB: f32 = 18.0;
const SUB_GAP: f32 = 1.0;
const ROWS: usize = 6;
const SECTION_GAP: f32 = 8.0;
const TILE_COLUMNS: usize = 3;
const TILE_GAP: f32 = 8.0;
const TILE_PAD: f32 = 11.0;
const TILE_LINE_GAP: f32 = 2.0;
const TILE_SMALL: f32 = 16.0;
const TILE_BIG: f32 = 30.0;
const TILE_TINT: f32 = 0.14;
const TILE_TINT_EDGE: f32 = 0.28;
const METER_ROW: f32 = 28.0;
const METER_BAR: f32 = 5.0;
const METER_GAP: f32 = 10.0;
const METER_MIN_BAR: f32 = 96.0;
const METER_WARN: f32 = 0.8;
const HERO_MIN_WIDTH: f32 = 340.0;
const HERO_GAP: f32 = 14.0;
const HERO_PAD_Y: f32 = 3.0;
const HERO_NOTE_GAP: f32 = 2.0;
const HERO_CHIP_H: f32 = 20.0;
const HERO_CHIP_PAD: f32 = 8.0;
const SPARK_BAR_W: f32 = 5.0;
const SPARK_BAR_MAX_W: f32 = 10.0;
const SPARK_W: f32 = 84.0;
const SPARK_PAST: f32 = 0.38;
const SPARK_GAP: f32 = 3.0;
const SPARK_H: f32 = 26.0;
const SPARK_MIN_H: f32 = 3.0;
const SPARK_RADIUS: f32 = 2.0;
const SPARK_LINE_H: f32 = 28.0;
const SPARK_LINE_STEP: f32 = 8.0;
const SPARK_LINE_MIN_W: f32 = 64.0;
const SPARK_LINE_MAX_W: f32 = 128.0;
const STRIP_MIN_WIDTH: f32 = 280.0;
const STRIP_BAR_H: f32 = 18.0;
const STRIP_GAP: f32 = 3.0;
const STRIP_TIGHT_GAP: f32 = 2.0;
const STRIP_RADIUS: f32 = 3.0;
const STRIP_ROW_GAP: f32 = 6.0;
const BAR_HEADING_GAP: f32 = 6.0;
const BAR_ROW_GAP: f32 = 8.0;
const BAR_TRACK_H: f32 = 4.0;
const BAR_TRACK_GAP: f32 = 4.0;
const BAR_COL_GAP: f32 = 10.0;
const ODO_ROLL_MS: u32 = 420;
const ODO_STAGGER_MS: u32 = 18;
const SHIMMER_MS: u32 = 2200;
const PHASE_BADGE_D: f32 = 20.0;
const PHASE_BADGE_STEP: f32 = 15.0;
const PHASE_ROW_GAP: f32 = 7.0;
const PHASE_ACTION_H: f32 = 20.0;
const PHASE_ACTION_PAD: f32 = 8.0;
const RIPPLE_MS: u32 = 420;
const CHECKLIST_ROW_H: f32 = 24.0;
const CHECKLIST_ICON: f32 = 12.0;
const CHECKLIST_TAG_H: f32 = 18.0;
const CHECKLIST_TAG_PAD: f32 = 7.0;
const CALLOUT_ACCENT_W: f32 = 2.5;
const CALLOUT_BAR_INSET: f32 = 10.0;
const CALLOUT_PAD_Y: f32 = 10.0;
const CALLOUT_PAD_X: f32 = 18.0;
const CALLOUT_GAP: f32 = 4.0;
const CALLOUT_EMBLEM: f32 = 16.0;
const EQ_BARS: usize = 5;
const EQ_BAR_W: f32 = 2.0;
const EQ_BAR_GAP: f32 = 2.0;
const EQ_BAR_H: f32 = 12.0;
const SAMPLE_INSET: f32 = 10.0;
const SAMPLE_BADGE_H: f32 = 18.0;
const SAMPLE_BADGE_PAD: f32 = 8.0;
const SAMPLE_EYEBROW_GAP: f32 = 7.0;
const SAMPLE_HEAD_H: f32 = 28.0;
const SAMPLE_PAD_Y: f32 = 10.0;
const SAMPLE_SECTION_GAP: f32 = 7.0;
const SAMPLE_CAPTION_GAP: f32 = 6.0;
const GEAR: f32 = 28.0;
const QUESTION_WIDTH: f32 = 376.0;
const QUESTION_PAD: Vector2 = Vector2 { X: 18.0, Y: 16.0 };
const QUESTION_GAP: f32 = 10.0;
const CHIP_H: f32 = 24.0;
const CHIP_PAD: f32 = 10.0;
const RESULT_PAD: f32 = 22.0;
const RESULT_ICON: f32 = 30.0;
const RESULT_GAP: f32 = 14.0;
const RESULT_H: f32 = 64.0;
const RESULT_LIMIT: usize = 44;
const CHECK: [[(f32, f32); 2]; 2] = [[(9.5, 15.5), (13.5, 19.5)], [(13.5, 19.5), (20.5, 11.0)]];
const CROSS: [[(f32, f32); 2]; 2] = [[(10.5, 10.5), (19.5, 19.5)], [(19.5, 10.5), (10.5, 19.5)]];
const DRAW_MS: [(u32, u32); 2] = [(90, 160), (170, 250)];
const AGENDA_ROW: f32 = 32.0;
const AGENDA_GAP: f32 = 10.0;
const AGENDA_RAIL_W: f32 = 2.0;
const AGENDA_RAIL_H: f32 = 14.0;
const DAY_ROW: f32 = 30.0;
const DAY_CHIP_H: f32 = 22.0;
const DAY_CHIP_PAD: f32 = 10.0;
const DAY_CHIP_GAP: f32 = 6.0;
const DAY_CHIPS_WIDTH: f32 = 360.0;
const LANE_TOP: f32 = 8.0;
const LANE_H: f32 = 7.0;
const LANE_NOW: f32 = 10.0;
const LANE_TICK: f32 = 4.0;
const LANE_LABEL_GAP: f32 = 3.0;
const LANE_LABEL: f32 = 15.0;
const LANE_FOOT: f32 = 6.0;
const LANE_MIN_WIDTH: f32 = 300.0;
const LANE_LATER: f32 = 0.36;
const SPOTLIGHT_PAD_Y: f32 = 10.0;
const SPOTLIGHT_PAD_X: f32 = 14.0;
const SPOTLIGHT_GAP: f32 = 4.0;
const SPOTLIGHT_BAR_W: f32 = 3.0;
const SPOTLIGHT_BAR_INSET: f32 = 10.0;
const ROW_CHIP_H: f32 = 20.0;
const ROW_CHIP_PAD: f32 = 8.0;
const LANE_SHOW_MS: u32 = 120;
const LANE_OPEN_MS: u32 = 300;
const LANE_SWEEP_MS: u32 = 640;
const LANE_FADE_MS: u32 = 220;
const LANE_POP_MS: u32 = 360;
const LANE_POP: f32 = 0.4;
const HOUR_S: i64 = 3600;
const NAV_BOX: f32 = 28.0;
const NAV_REACH: f32 = 10.0;
const NOTICE_WIDTH: f32 = 300.0;
const NOTES_WIDTH: f32 = 360.0;
const NOTE_PAD_Y: f32 = 5.0;
const BULLET: f32 = 14.0;
const NOTICE_GAP: f32 = 8.0;
const SLIDE: f32 = 16.0;
const SLIDE_FADE_MS: u32 = 160;
const PLAYER_WIDTH: f32 = 320.0;
const ART: f32 = 64.0;
const ART_RADIUS: f32 = 10.0;
const ART_GAP: f32 = 14.0;
const ART_GLYPH: f32 = 26.0;
const TRACK_LIMIT: usize = 40;
const SEEK_GAP: f32 = 16.0;
const BAR: f32 = 4.0;
const BAR_REACH: f32 = 9.0;
const TIME_GAP: f32 = 5.0;
const TIME_H: f32 = 16.0;
const KEYS_GAP: f32 = 10.0;
const KEY: f32 = 38.0;
const PLAY: f32 = 48.0;
const KEY_SPACE: f32 = 24.0;
const KEY_GLYPH: f32 = 17.0;
const PLAY_GLYPH: f32 = 21.0;
const VOLUME_GAP: f32 = 8.0;
const VOLUME_ROW: f32 = 32.0;
const SPEAKER: f32 = 28.0;
const SPEAKER_GLYPH: f32 = 16.0;
const KNOB: f32 = 12.0;
const DIM: f32 = 0.32;
const LOUD: f32 = 0.5;
const LONGEST_RUN_MS: u128 = 86_400_000;
const COMPOSE_WIDTH: f32 = 360.0;
const FIELD_PAD: Vector2 = Vector2 { X: 12.0, Y: 10.0 };
const FIELD_RADIUS: f32 = 12.0;
const FIELD_LINES: f32 = 3.0;
const FIELD_GAP: f32 = 10.0;
const CHECK_ROW: f32 = 28.0;
const CHECK_BOX: f32 = 16.0;
const CHECK_RADIUS: f32 = 5.0;
const TICK: [[(f32, f32); 2]; 2] = [[(4.2, 8.4), (6.9, 11.0)], [(6.9, 11.0), (11.9, 5.4)]];
const CHECK_LIMIT: usize = 44;
const SWITCH_ROW: f32 = 30.0;
const SWITCH_W: f32 = 34.0;
const SWITCH_H: f32 = 20.0;
const THUMB: f32 = 14.0;
const CARET: f32 = 1.5;
const BLINK_MS: u32 = 1060;
const FOCUS_MS: u32 = 120;
const SWEEP_MS: u32 = 1100;
const SWEEP: f32 = 0.32;
const SWEEP_H: f32 = 2.0;
const DIM_MS: u32 = 220;
const SENDING_DIM: f32 = 0.5;
const WEATHER_WIDTH: f32 = 348.0;
const HERO_BANNER_H: f32 = 108.0;
const HERO_RADIUS: f32 = 16.0;
const METRIC_H: f32 = 56.0;
const HOURLY_CURVE_H: f32 = 24.0;
const FORECAST_ROW_H: f32 = 26.0;
const WEATHER_DOT_RING_DARK: Color = Color { A: 245, R: 34, G: 38, B: 46 };
const WEATHER_DOT_RING_LIGHT: Color = Color { A: 245, R: 250, G: 250, B: 252 };

const INK3: Rgba = Rgba(0.922, 0.922, 0.961, 0.46);
const LIGHT_INK3: Rgba = Rgba(0.059, 0.078, 0.110, 0.40);
const AMBER: Rgba = Rgba(1.0, 0.831, 0.361, 1.0);
const LIGHT_AMBER: Rgba = Rgba(0.604, 0.357, 0.0, 1.0);
const GREEN: Rgba = Rgba(0.188, 0.820, 0.345, 1.0);
const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 0.92);
const GREY: Rgba = Rgba(1.0, 1.0, 1.0, 0.34);
const LIGHT_GREY: Rgba = Rgba(0.059, 0.078, 0.110, 0.30);
const DONE_DISC: Color = Color { A: 41, R: 50, G: 215, B: 75 };

#[derive(Clone, Copy)]
struct Palette {
    ink: Rgba,
    ink2: Rgba,
    ink3: Rgba,
    track: Rgba,
    amber: Rgba,
    busy_dot: Rgba,
    idle_dot: Rgba,
    primary_ink: Rgba,
    well: Color,
    well_edge: Color,
    code_bg: Color,
    code_edge: Color,
    hair: Color,
    bar_track: Color,
    bar_fill: Color,
    glow: Color,
    chip: Color,
    denied_disc: Color,
    sample_bg: Color,
    sample_edge: Color,
    sample_badge_bg: Color,
    switch_off: Color,
    switch_on: Color,
    thumb_off: Color,
    thumb_on: Color,
    light: bool,
}

impl Palette {
    fn new(light: bool) -> Self {
        if light {
            return Self {
                ink: LIGHT_INK,
                ink2: LIGHT_INK2,
                ink3: LIGHT_INK3,
                track: LIGHT_TRACK,
                amber: LIGHT_AMBER,
                busy_dot: LIGHT_INK,
                idle_dot: LIGHT_GREY,
                primary_ink: INK,
                well: argb(11, 15, 23, 42),
                well_edge: argb(18, 15, 23, 42),
                code_bg: argb(18, 15, 23, 42),
                code_edge: argb(24, 15, 23, 42),
                hair: argb(24, 15, 23, 42),
                bar_track: argb(34, 15, 23, 42),
                bar_fill: argb(232, 17, 24, 39),
                glow: argb(18, 15, 23, 42),
                chip: argb(22, 15, 23, 42),
                denied_disc: argb(24, 15, 23, 42),
                sample_bg: argb(145, 255, 255, 255),
                sample_edge: argb(30, 15, 23, 42),
                sample_badge_bg: argb(16, 15, 23, 42),
                switch_off: argb(30, 15, 23, 42),
                switch_on: argb(190, 17, 24, 39),
                thumb_off: argb(220, 255, 255, 255),
                thumb_on: argb(252, 255, 255, 255),
                light: true,
            };
        }
        Self {
            ink: INK,
            ink2: INK2,
            ink3: INK3,
            track: TRACK,
            amber: AMBER,
            busy_dot: WHITE,
            idle_dot: GREY,
            primary_ink: DARK,
            well: argb(14, 255, 255, 255),
            well_edge: argb(20, 255, 255, 255),
            code_bg: argb(88, 0, 0, 0),
            code_edge: argb(24, 255, 255, 255),
            hair: argb(26, 255, 255, 255),
            bar_track: argb(38, 255, 255, 255),
            bar_fill: argb(235, 255, 255, 255),
            glow: argb(26, 255, 255, 255),
            chip: argb(82, 0, 0, 0),
            denied_disc: argb(38, 255, 255, 255),
            sample_bg: argb(72, 0, 0, 0),
            sample_edge: argb(38, 255, 255, 255),
            sample_badge_bg: argb(26, 255, 255, 255),
            switch_off: argb(30, 255, 255, 255),
            switch_on: argb(104, 255, 255, 255),
            thumb_off: argb(175, 255, 255, 255),
            thumb_on: argb(250, 255, 255, 255),
            light: false,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Content {
    pub head: Vec<Part>,
    pub logos: Vec<Arc<Icon>>,
    pub tail: Vec<Part>,
    pub sections: Vec<Section>,
    pub gear: bool,
    pub asked: Option<Asked>,
    pub pager: Option<Pager>,
    pub noted: Option<Noted>,
    pub floor: f32,
    pub steady: bool,
}

#[derive(Clone, PartialEq)]
pub struct Noted {
    pub key: String,
    pub head: Vec<Part>,
    pub chip: String,
    pub text: String,
    pub join: bool,
}

#[derive(Clone, PartialEq)]
pub struct Asked {
    pub key: String,
    pub head: Vec<Part>,
    pub ask: Ask,
    pub since: Instant,
    pub of: usize,
}

impl Content {
    pub fn empty() -> Self {
        Self {
            head: Vec::new(),
            logos: Vec::new(),
            tail: Vec::new(),
            sections: Vec::new(),
            gear: false,
            asked: None,
            pager: None,
            noted: None,
            floor: 0.0,
            steady: false,
        }
    }

    pub fn items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for section in &self.sections {
            if let Section::Rows(items) = section {
                out.extend(items.iter().cloned());
            }
        }
        out
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Hit {
    Open(String),
    Field(String),
    Submit(String),
    Answer(String, usize),
    Press(String),
    Slide(String, f32),
    Gear,
    Turn(i32),
}

struct Spot {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
    hit: Option<Hit>,
}

struct Button {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    hit: Hit,
    primary: bool,
    on: bool,
    held: bool,
    brush: CompositionColorBrush,
    visual: ShapeVisual,
    springing: Option<Arc<AtomicBool>>,
}

struct GearSpot {
    left: f32,
    top: f32,
    size: f32,
    plate: ShapeVisual,
}

struct Chip {
    since: Instant,
    text: String,
    right: f32,
    top: f32,
    holder: ContainerVisual,
}

struct Planned {
    left: draw::Line,
    right: Option<draw::Line>,
    right_pill: bool,
    sub: Option<draw::Line>,
    dot: Option<(Rgba, bool)>,
    badge: Option<draw::Line>,
    key: Option<String>,
    ask: Option<Ask>,
    busy: bool,
}

struct PlannedHero {
    key: String,
    value: Figure,
    note: Option<Figure>,
    badge: Option<draw::Line>,
    fractions: Vec<f32>,
    curve: Option<draw::Line>,
    accent: Option<Rgba>,
    clickable: bool,
}

struct PlannedStrip {
    key: String,
    label: Option<draw::Line>,
    value: Option<draw::Line>,
    cells: Vec<Cell>,
    start: Option<draw::Line>,
    end: Option<draw::Line>,
    accent: Option<Rgba>,
    clickable: bool,
}

struct PlannedMetric {
    label: draw::TextLayout,
    value: draw::TextLayout,
    note: Option<draw::TextLayout>,
}

struct PlannedHour {
    label: draw::TextLayout,
    sky: Sky,
    temp: draw::TextLayout,
    rain: Option<draw::TextLayout>,
}

struct PlannedDay {
    label: draw::TextLayout,
    sky: Sky,
    rain: Option<draw::TextLayout>,
    low: draw::TextLayout,
    high: draw::TextLayout,
    low_c: f32,
    high_c: f32,
    today: bool,
}

struct PlannedWeather {
    key: String,
    sky: Sky,
    animate: bool,
    line_h: f32,
    temp: Figure,
    condition: draw::TextLayout,
    feels_range: Option<draw::TextLayout>,
    metrics: Vec<PlannedMetric>,
    hourly: Vec<PlannedHour>,
    hourly_temps: Vec<f32>,
    daily_heading: draw::TextLayout,
    daily: Vec<PlannedDay>,
    current_c: f32,
    week_min_c: f32,
    week_max_c: f32,
    clickable: bool,
}

struct PlannedBarRow {
    key: String,
    label: draw::Line,
    detail: Option<Figure>,
    value: Figure,
    fill: Option<f32>,
    clickable: bool,
}

struct PlannedBarList {
    heading: Option<draw::Line>,
    rows: Vec<PlannedBarRow>,
    accent: Option<Rgba>,
}

struct PlannedTile {
    key: String,
    label: draw::Line,
    value: Figure,
    note: Option<Figure>,
    dot: Option<(Rgba, bool)>,
    clickable: bool,
}

struct PlannedSwitch {
    key: String,
    on: bool,
    label: draw::Line,
}

struct PlannedMeter {
    label: draw::Line,
    value: Figure,
    note: Figure,
    used: f32,
    pending: Option<f32>,
}

struct PlannedPhaseBadge {
    chip: draw::Line,
    ripple_color: Rgba,
}

struct PlannedPhases {
    key: String,
    label: draw::Line,
    detail: Option<Figure>,
    eta: Option<draw::Line>,
    steps: u8,
    current: u8,
    progress: f32,
    badges: Vec<PlannedPhaseBadge>,
    action: Option<draw::Line>,
    accent: Option<Rgba>,
    clickable: bool,
}

struct PlannedCheckItem {
    key: String,
    label: draw::Line,
    state: CheckState,
    tag: Option<draw::Line>,
    clickable: bool,
}

struct PlannedChecklist {
    heading: Option<draw::Line>,
    detail: Option<Figure>,
    items: Vec<PlannedCheckItem>,
    accent: Option<Rgba>,
}

struct PlannedCallout {
    key: String,
    eyebrow: Option<draw::Line>,
    title: Option<draw::Line>,
    text: Option<draw::Line>,
    badge: Option<draw::Line>,
    state: CalloutState,
    accent: Option<Rgba>,
    clickable: bool,
}

#[derive(Clone, Copy)]
enum Face {
    Big,
    HeroBig,
    Small,
    SmallBold,
    Bold,
}

impl Face {
    fn line(self, painter: &Painter, text: String, color: Rgba, height: f32) -> Result<draw::Line> {
        match self {
            Face::HeroBig => painter.hero_big(&text, color),
            Face::Big => painter.line(&[draw::Item::Big(text, color)], height),
            Face::Small => painter.line(&[draw::Item::Small(text, color)], height),
            Face::SmallBold => painter.line(&[draw::Item::SmallBold(text, color)], height),
            Face::Bold => painter.line(&[draw::Item::Text { text, bold: true, color }], height),
        }
    }

    fn style(self) -> draw::Style {
        match self {
            Face::HeroBig => draw::Style::HeroBig,
            Face::Big => draw::Style::Big,
            Face::Small => draw::Style::Small,
            Face::SmallBold => draw::Style::SmallBold,
            Face::Bold => draw::Style::Bold,
        }
    }
}

struct Figure {
    key: String,
    text: String,
    line: draw::Line,
    face: Face,
    color: Rgba,
    used: Option<f32>,
    pending: Option<f32>,
}

struct Counter {
    key: String,
    shown: String,
    rolling: Option<(Digits, Instant)>,
    used: Option<f32>,
    pending: Option<f32>,
}

struct PlannedNote {
    line: draw::Line,
    heading: bool,
    key: Option<String>,
}

struct PlannedSpotlight {
    key: String,
    eyebrow: draw::Line,
    range: Option<draw::Line>,
    chip: Option<draw::Line>,
    name: draw::Line,
    place: Option<draw::Line>,
    join: Option<draw::Line>,
    live: bool,
    hot: bool,
}

struct PlannedSlot {
    when: draw::Line,
    name: draw::Line,
    note: Option<draw::Line>,
    hot: bool,
    key: String,
}

struct Unroll {
    clip: InsetClip,
    reach: f32,
    marks: Vec<(SpriteVisual, f32)>,
    now: ShapeVisual,
}

struct PlannedAgenda {
    days: Vec<PlannedAllDay>,
    lane: Option<PlannedLane>,
    spotlight: Option<PlannedSpotlight>,
    later: Option<draw::Line>,
    slots: Vec<PlannedSlot>,
    more: Option<draw::Line>,
}

struct PlannedAllDay {
    line: draw::Line,
    key: String,
}

struct PlannedLane {
    busy: Vec<Busy>,
    hours: Vec<(f32, draw::Line)>,
    now_label: draw::Line,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Busy {
    from: f32,
    to: f32,
    next: bool,
}

struct PlannedPlayer {
    player: Player,
    art: Option<draw::Line>,
    title: draw::Line,
    artist: draw::Line,
    length: Option<draw::Line>,
    keys: [draw::Line; 3],
    speaker: draw::Line,
    level: Option<draw::Line>,
    level_room: f32,
}

struct PlannedCompose {
    compose: Compose,
    text: draw::Line,
    caret: (Vector2, f32),
    checks: Vec<draw::Line>,
    button: draw::Line,
    note: Option<draw::Line>,
    thanks: Option<(draw::Line, draw::Line)>,
}

struct Field {
    key: String,
    edge: CompositionColorBrush,
    caret: SpriteVisual,
}

struct Clock {
    timeline: Timeline,
    playing: bool,
    text: String,
    left: f32,
    top: f32,
    holder: ContainerVisual,
}

type KnownArt = Option<(Arc<[u8]>, Option<draw::Line>)>;

struct Held {
    key: String,
    left: f32,
    width: f32,
}

struct Nav {
    back: draw::Line,
    forward: draw::Line,
    label: draw::Line,
    pager: Pager,
}

struct PlannedSample {
    heading: Option<draw::Line>,
    badge: Option<draw::Line>,
    title: Option<draw::Line>,
    detail: Option<draw::Line>,
    caption: Option<draw::Line>,
    blocks: Vec<Block>,
}

enum Block {
    Hero(Box<PlannedHero>),
    Weather(Box<PlannedWeather>),
    Rows(Vec<Planned>),
    Agenda(Box<PlannedAgenda>),
    Phases(Box<PlannedPhases>),
    Checklist(Box<PlannedChecklist>),
    Callout(Box<PlannedCallout>),
    Bars(PlannedBarList),
    Strip(Box<PlannedStrip>),
    Tiles(Vec<PlannedTile>),
    Notes(Vec<PlannedNote>, draw::Line),
    Meters(Vec<PlannedMeter>),
    Switches(Vec<PlannedSwitch>),
    Player(Box<PlannedPlayer>),
    Compose(Box<PlannedCompose>),
    Sample(Box<PlannedSample>),
}

struct RenderState<'a> {
    spots: &'a mut Vec<Spot>,
    buttons: &'a mut Vec<Button>,
    clock: &'a mut Option<Clock>,
    field: &'a mut Option<Field>,
    volume_knob: &'a mut Option<ShapeVisual>,
    counters: &'a mut Vec<Counter>,
    sparks: &'a mut Vec<(String, Vec<f32>)>,
    phases: &'a mut Vec<(String, u8, f32)>,
    badges: &'a mut Vec<(String, usize)>,
    roll_active: &'a Arc<AtomicBool>,
}

pub struct Card {
    hwnd: HWND,
    comp: Compositor,
    motion: Rc<Motion>,
    painter: Rc<Painter>,
    scale: f32,
    palette: Palette,
    holder: ContainerVisual,
    glow: ShapeVisual,
    glow_shape: CompositionRoundedRectangleGeometry,
    sheet: Option<ContainerVisual>,
    content: Option<Content>,
    spots: Vec<Spot>,
    buttons: Vec<Button>,
    gear: Option<GearSpot>,
    chip: Option<Chip>,
    clock: Option<Clock>,
    counters: Vec<Counter>,
    sparks: Vec<(String, Vec<f32>)>,
    prev_phases: Vec<(String, u8, f32)>,
    prev_badges: Vec<(String, usize)>,
    roll_active: Arc<AtomicBool>,
    held: Option<Held>,
    volume_knob: Option<ShapeVisual>,
    art: RefCell<KnownArt>,
    lanes: RefCell<Vec<Unroll>>,
    hot: Option<usize>,
    hot_button: Option<usize>,
    hot_gear: bool,
    pressed: Option<usize>,
    slide: Option<i32>,
    paged: Option<Vector2>,
    size: Vector2,
    seen: Vec<String>,
    field: Option<Field>,
    typing: Option<String>,
    landed: bool,
    steady: bool,
    pub quiet: bool,
    pub open: bool,
}

impl Card {
    pub fn new(comp: &Compositor, shared: &Shared, hwnd: HWND, painter: Rc<Painter>, scale: f32, light: bool) -> Result<Self> {
        let palette = Palette::new(light);
        let (holder, glow, glow_shape) = dress(comp, scale, palette.glow)?;
        Ok(Self {
            hwnd,
            comp: comp.clone(),
            motion: shared.motion.clone(),
            painter,
            scale,
            palette,
            holder,
            glow,
            glow_shape,
            sheet: None,
            content: None,
            spots: Vec::new(),
            buttons: Vec::new(),
            gear: None,
            chip: None,
            clock: None,
            counters: Vec::new(),
            sparks: Vec::new(),
            prev_phases: Vec::new(),
            prev_badges: Vec::new(),
            roll_active: Arc::new(AtomicBool::new(true)),
            held: None,
            volume_knob: None,
            art: RefCell::new(None),
            lanes: RefCell::new(Vec::new()),
            hot: None,
            hot_button: None,
            hot_gear: false,
            pressed: None,
            slide: None,
            paged: None,
            size: Vector2::new(0.0, 0.0),
            seen: Vec::new(),
            field: None,
            typing: None,
            landed: false,
            steady: false,
            quiet: false,
            open: false,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn presses(&self, key: &str) -> bool {
        self.open && self.spots.iter().any(|spot| matches!(&spot.hit, Some(Hit::Press(pressed)) if pressed == key))
    }

    pub fn holder(&self) -> &ContainerVisual {
        &self.holder
    }

    pub fn size(&self) -> Vector2 {
        self.size
    }

    pub fn rescale(&mut self, painter: Rc<Painter>, scale: f32, light: bool) -> Result<()> {
        self.open = false;
        self.hide();
        let palette = Palette::new(light);
        let (holder, glow, glow_shape) = dress(&self.comp, scale, palette.glow)?;
        self.painter = painter;
        self.scale = scale;
        self.palette = palette;
        self.holder = holder;
        self.glow = glow;
        self.glow_shape = glow_shape;
        self.sheet = None;
        self.content = None;
        self.spots.clear();
        self.buttons.clear();
        self.gear = None;
        self.chip = None;
        self.clock = None;
        self.counters.clear();
        self.sparks.clear();
        self.prev_phases.clear();
        self.prev_badges.clear();
        self.roll_active.store(false, Ordering::Release);
        self.roll_active = Arc::new(AtomicBool::new(true));
        self.held = None;
        self.volume_knob = None;
        self.art.replace(None);
        self.lanes.borrow_mut().clear();
        self.hot = None;
        self.hot_button = None;
        self.hot_gear = false;
        self.pressed = None;
        self.slide = None;
        self.paged = None;
        self.seen.clear();
        self.field = None;
        self.typing = None;
        self.landed = false;
        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        if self.sheet.is_none()
            && self.content.is_none()
            && self.spots.is_empty()
            && self.buttons.is_empty()
            && self.counters.is_empty()
            && self.sparks.is_empty()
            && self.field.is_none()
        {
            return Ok(());
        }
        if let Some(sheet) = self.sheet.take() {
            let _ = sheet.Children().and_then(|children| children.RemoveAll());
            self.holder.Children()?.Remove(&sheet)?;
        }
        self.glow.SetOpacity(0.0)?;
        self.content = None;
        self.spots.clear();
        self.buttons.clear();
        self.gear = None;
        self.chip = None;
        self.clock = None;
        self.counters.clear();
        self.sparks.clear();
        self.prev_phases.clear();
        self.prev_badges.clear();
        self.roll_active.store(false, Ordering::Release);
        self.roll_active = Arc::new(AtomicBool::new(true));
        self.lanes.borrow_mut().clear();
        self.held = None;
        self.volume_knob = None;
        self.hot = None;
        self.hot_button = None;
        self.hot_gear = false;
        self.pressed = None;
        self.slide = None;
        self.field = None;
        self.typing = None;
        self.landed = false;
        self.painter.trim();
        Ok(())
    }

    pub fn take_seen(&mut self) -> Vec<String> {
        std::mem::take(&mut self.seen)
    }

    pub fn gear_point(&self) -> Option<Vector2> {
        let gear = self.gear.as_ref()?;
        Some(Vector2::new(gear.left + gear.size / 2.0, gear.top + gear.size / 2.0))
    }

    pub fn show(&mut self, content: Content) -> Result<()> {
        let slide = self.slide.take();
        if slide.is_some() {
            self.paged.get_or_insert(self.size);
        }
        if self.content.as_ref() == Some(&content) {
            self.saw();
            return Ok(());
        }
        let sheet = self.comp.CreateContainerVisual()?;
        self.steady = content.steady;
        let laned = !self.lanes.borrow().is_empty();
        self.lanes.borrow_mut().clear();
        let mut spots = Vec::new();
        let mut buttons = Vec::new();
        let mut gear = None;
        let mut chip = None;
        let mut clock = None;
        let mut field = None;
        let mut volume_knob = None;
        let mut counters = Vec::new();
        let mut sparks = Vec::new();
        let mut phases = Vec::new();
        let mut badges = Vec::new();
        let roll_active = Arc::new(AtomicBool::new(true));
        let size = match (&content.asked, &content.noted) {
            (Some(asked), _) => {
                let (size, made) = self.question(&sheet, asked, content.floor, &mut spots, &mut buttons)?;
                chip = Some(made);
                size
            }
            (None, Some(noted)) => self.notice(&sheet, noted, content.floor, &mut spots)?,
            (None, None) => {
                let mut state = RenderState {
                    spots: &mut spots,
                    buttons: &mut buttons,
                    clock: &mut clock,
                    field: &mut field,
                    volume_knob: &mut volume_knob,
                    counters: &mut counters,
                    sparks: &mut sparks,
                    phases: &mut phases,
                    badges: &mut badges,
                    roll_active: &roll_active,
                };
                let size = self.list(&sheet, &content, slide, &mut gear, &mut state)?;
                let size = self.paged.map_or(size, |held| Vector2::new(size.X, size.Y.max(held.Y)));
                self.paged = self.paged.map(|_| size);
                size
            }
        };
        self.install(sheet, spots, buttons, gear, chip, volume_knob, size)?;
        self.roll_active.store(false, Ordering::Release);
        self.roll_active = roll_active;
        self.clock = clock;
        self.counters = counters;
        self.sparks = sparks;
        self.prev_phases = phases;
        self.prev_badges = badges;
        self.landed |= delivered(Some(&content)) && !delivered(self.content.as_ref());
        self.content = Some(content);
        self.field = field;
        if self.field.as_ref().map(|field| &field.key) != self.typing.as_ref() {
            self.typing = None;
        }
        self.dress_field()?;
        self.saw();
        if self.open && !laned {
            self.unroll(LANE_SHOW_MS)?;
        }
        Ok(())
    }

    pub fn type_into(&mut self, on: bool) -> Result<bool> {
        let Some(field) = &self.field else {
            self.typing = None;
            return Ok(false);
        };
        let key = on.then(|| field.key.clone());
        if key == self.typing {
            return Ok(on);
        }
        self.typing = key;
        self.dress_field()?;
        Ok(on)
    }

    pub fn typing(&self) -> Option<&str> {
        self.typing.as_deref()
    }

    pub fn field_key(&self) -> Option<&str> {
        self.field.as_ref().map(|field| field.key.as_str())
    }

    pub fn sending(&self) -> bool {
        compose_of(self.content.as_ref()).is_some_and(|compose| compose.delivery == Delivery::Sending)
    }

    pub fn take_landed(&mut self) -> bool {
        std::mem::take(&mut self.landed)
    }

    fn dress_field(&self) -> Result<()> {
        let Some(field) = &self.field else {
            return Ok(());
        };
        let on = self.typing.as_ref() == Some(&field.key);
        let ink = self.palette.ink;
        let (from, to) = match on {
            true => (self.palette.well_edge, color(Rgba(ink.0, ink.1, ink.2, 0.42))),
            false => (color(Rgba(ink.0, ink.1, ink.2, 0.42)), self.palette.well_edge),
        };
        field.edge.SetColor(to)?;
        let change = self.comp.CreateColorKeyFrameAnimation()?;
        change.InsertKeyFrame(0.0, from)?;
        change.InsertKeyFrameWithEasingFunction(1.0, to, &self.motion.ease)?;
        change.SetDuration(ms(FOCUS_MS))?;
        field.edge.StartAnimation(h!("Color"), &change)?;
        let caret: CompositionObject = field.caret.cast()?;
        if !on {
            caret.StopAnimation(h!("Opacity"))?;
            return field.caret.SetOpacity(0.0);
        }
        field.caret.SetOpacity(1.0)?;
        let blink = self.comp.CreateScalarKeyFrameAnimation()?;
        blink.InsertKeyFrame(0.0, 1.0)?;
        blink.InsertKeyFrame(0.46, 1.0)?;
        blink.InsertKeyFrame(0.54, 0.0)?;
        blink.InsertKeyFrame(0.92, 0.0)?;
        blink.InsertKeyFrame(1.0, 1.0)?;
        blink.SetDuration(ms(BLINK_MS))?;
        blink.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        caret.StartAnimation(h!("Opacity"), &blink)
    }

    fn saw(&mut self) {
        record_seen(&self.spots, self.content.as_ref(), &mut self.seen);
    }

    pub fn resolve(&mut self, outcome: &Outcome) -> Result<()> {
        let s = self.scale;
        let pad = (RESULT_PAD * s).round();
        let icon = (RESULT_ICON * s).round();
        let gap = (RESULT_GAP * s).round();
        let height = (RESULT_H * s).round();
        let room = (QUESTION_WIDTH * s).round() - pad * 2.0 - icon - gap;
        let title = self.painter.heading(&clip(&outcome.title, NAME_LIMIT), self.palette.ink, room)?;
        let note = self.painter.note(&clip(&outcome.note, RESULT_LIMIT), self.palette.ink2, room)?;
        let width = (pad * 2.0 + icon + gap + title.width.max(note.width)).ceil();
        let sheet = self.comp.CreateContainerVisual()?;
        self.mark(&sheet, outcome.good, Vector2::new(pad, ((height - icon) / 2.0).round()), icon)?;
        let left = pad + icon + gap;
        let top = ((height - title.height - note.height) / 2.0).round();
        self.put(&sheet, &title, left, top)?;
        self.put(&sheet, &note, left, top + title.height)?;
        self.install(sheet, Vec::new(), Vec::new(), None, None, None, Vector2::new(width, height))?;
        self.clock = None;
        self.sparks.clear();
        self.lanes.borrow_mut().clear();
        self.content = None;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn install(
        &mut self,
        sheet: ContainerVisual,
        spots: Vec<Spot>,
        buttons: Vec<Button>,
        gear: Option<GearSpot>,
        chip: Option<Chip>,
        volume_knob: Option<ShapeVisual>,
        size: Vector2,
    ) -> Result<()> {
        let children = self.holder.Children()?;
        if let Some(old) = self.sheet.take() {
            let _ = old.Children().and_then(|c| c.RemoveAll());
            children.Remove(&old)?;
        }
        children.InsertAtTop(&sheet)?;
        self.sheet = Some(sheet);
        self.spots = spots;
        self.buttons = buttons;
        self.gear = gear;
        self.chip = chip;
        self.volume_knob = volume_knob;
        self.hot = None;
        self.hot_button = None;
        self.hot_gear = false;
        self.pressed = None;
        self.glow.StopAnimation(h!("Opacity"))?;
        self.glow.SetOpacity(0.0)?;
        self.size = size;
        self.holder.SetSize(self.size)
    }

    fn mark(&self, sheet: &ContainerVisual, good: bool, at: Vector2, size: f32) -> Result<()> {
        let k = size / RESULT_ICON;
        let (disc, ink, strokes) = match good {
            true => (DONE_DISC, color(GREEN), CHECK),
            false => (self.palette.denied_disc, color(self.palette.ink), CROSS),
        };
        let visual = self.comp.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(size, size))?;
        visual.SetOffset(Vector3::new(at.X, at.Y, 0.0))?;
        let circle = self.comp.CreateEllipseGeometry()?;
        circle.SetCenter(Vector2::new(size / 2.0, size / 2.0))?;
        circle.SetRadius(Vector2::new(14.0 * k, 14.0 * k))?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
        fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(disc)?)?;
        visual.Shapes()?.Append(&fill)?;
        let brush = self.comp.CreateColorBrushWithColor(ink)?;
        for ([from, to], (duration, delay)) in strokes.into_iter().zip(DRAW_MS) {
            let line = self.comp.CreateLineGeometry()?;
            line.SetStart(Vector2::new(from.0 * k, from.1 * k))?;
            line.SetEnd(Vector2::new(to.0 * k, to.1 * k))?;
            let stroke = self.comp.CreateSpriteShapeWithGeometry(&line)?;
            stroke.SetStrokeBrush(&brush)?;
            stroke.SetStrokeThickness(2.4 * k)?;
            stroke.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            stroke.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            visual.Shapes()?.Append(&stroke)?;
            if good {
                line.SetTrimEnd(0.0)?;
                self.motion.glide(&line.cast()?, h!("TrimEnd"), 1.0, duration, delay)?;
            }
        }
        sheet.Children()?.InsertAtTop(&visual)
    }

    pub fn slide(&mut self, step: i32) {
        self.slide = Some(step.signum());
    }

    pub fn hold(&mut self, size: Vector2) {
        let held = self.paged.unwrap_or(size);
        self.paged = Some(Vector2::new(held.X.max(size.X), held.Y.max(size.Y)));
    }

    pub fn measure(&self, content: &Content) -> Result<Vector2> {
        let sheet = self.comp.CreateContainerVisual()?;
        let lanes = self.lanes.take();
        let roll_active = Arc::new(AtomicBool::new(false));
        let mut state = RenderState {
            spots: &mut Vec::new(),
            buttons: &mut Vec::new(),
            clock: &mut None,
            field: &mut None,
            volume_knob: &mut None,
            counters: &mut Vec::new(),
            sparks: &mut Vec::new(),
            phases: &mut Vec::new(),
            badges: &mut Vec::new(),
            roll_active: &roll_active,
        };
        let size = self.list(&sheet, content, None, &mut None, &mut state);
        self.lanes.replace(lanes);
        size
    }

    pub fn noticing(&self) -> bool {
        self.content.as_ref().is_some_and(|content| content.asked.is_none() && content.noted.is_some())
    }

    fn list(
        &self,
        sheet: &ContainerVisual,
        content: &Content,
        slide: Option<i32>,
        gear: &mut Option<GearSpot>,
        state: &mut RenderState<'_>,
    ) -> Result<Vector2> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let head = self.header(&content.head)?;
        let tail = self.header(&content.tail)?;
        let gear_line = match content.gear {
            true => Some(self.painter.line(&[draw::Item::Gear(self.palette.ink2)], line_h)?),
            false => None,
        };
        let blocks = self.plan(&content.sections, &content.logos, line_h)?;
        let nav = match &content.pager {
            Some(pager) => Some(self.plan_nav(pager, line_h)?),
            None => None,
        };

        let pad = (PAD * s).round();
        let gutter = (GUTTER * s).round();
        let hair = s.max(1.0).round();
        let gear_room = gear_line.as_ref().map_or(0.0, |_| (GEAR * s).round());
        let width_of = |line: &Option<draw::Line>| line.as_ref().map_or(0.0, |l| l.width);
        let held = self.paged.map_or(0.0, |held| held.X);
        let mut width =
            (MIN_WIDTH * s).round().max(content.floor).max(held).max(pad * 2.0 + width_of(&head) + gutter + width_of(&tail) + gear_room);
        for block in &blocks {
            width = width.max(self.natural(block));
        }
        if let Some(nav) = &nav {
            width = width.max(nav.label.width + ((NAV_BOX + NAV_REACH + INSET) * s).round() * 2.0);
        }
        let width = width.ceil();
        let head_h = (HEAD * s).round();
        let centre = |top: f32, span: f32| (top + (span - line_h) / 2.0).round();

        if let Some(line) = &head {
            self.put(sheet, line, pad, centre(0.0, head_h))?;
        }
        let mut right = width - pad;
        if let Some(line) = &gear_line {
            let size = (GEAR * s).round();
            let left = (width - pad + (line.width - size) / 2.0 - line.width).round();
            let top = ((head_h - size) / 2.0).round();
            let plate = self.disc(sheet, Vector2::new(left, top), size)?;
            self.put(sheet, line, width - pad - line.width, centre(0.0, head_h))?;
            *gear = Some(GearSpot { left, top, size, plate });
            right = left - (TEXT_GAP * s).round();
        }
        if let Some(line) = &tail {
            self.put(sheet, line, right - line.width, centre(0.0, head_h))?;
        }
        self.rule(sheet, pad, head_h - hair, width - pad * 2.0)?;

        let body = self.comp.CreateContainerVisual()?;
        sheet.Children()?.InsertAtTop(&body)?;
        let mut y = head_h + (SPACE * s).round();
        if let Some(nav) = nav {
            y = self.nav(sheet, &body, nav, y, width, state.spots)?;
        }
        for (at, block) in blocks.into_iter().enumerate() {
            if at > 0 {
                let gap = (SECTION_GAP * s).round();
                self.rule(&body, pad, y + gap, width - pad * 2.0)?;
                y += gap * 2.0 + hair;
            }
            y = self.render_block(&body, block, y, width, state)?;
        }
        if let Some(from) = slide {
            let target: CompositionObject = body.cast()?;
            body.SetOffset(Vector3::new(from as f32 * (SLIDE * s).round(), 0.0, 0.0))?;
            body.SetOpacity(0.0)?;
            self.motion.spring(&target, h!("Offset.X"), 0.0, 0.32, 0.86)?;
            self.motion.fade(&target, 1.0, SLIDE_FADE_MS, 0)?;
        }
        Ok(Vector2::new(width, (y + (FOOT * s).round()).ceil()))
    }

    fn render_block(&self, body: &ContainerVisual, block: Block, y: f32, width: f32, state: &mut RenderState<'_>) -> Result<f32> {
        match block {
            Block::Hero(planned) => self.hero(body, *planned, y, width, state.spots, state.counters, state.sparks, state.roll_active),
            Block::Weather(planned) => self.weather(body, *planned, y, width, state.spots, state.counters, state.roll_active),
            Block::Rows(rows) => self.rows(body, rows, y, width, state.spots, state.buttons),
            Block::Agenda(agenda) => self.agenda(body, *agenda, y, width, state.spots),
            Block::Phases(planned) => self.phases(body, *planned, y, width, state),
            Block::Checklist(planned) => self.checklist(body, *planned, y, width, state),
            Block::Callout(planned) => self.callout(body, *planned, y, width, state.spots),
            Block::Bars(planned) => self.bars(body, planned, y, width, state.spots, state.counters, state.roll_active),
            Block::Strip(planned) => self.strip(body, *planned, y, width, state.spots),
            Block::Tiles(tiles) => self.tiles(body, tiles, y, width, state),
            Block::Notes(notes, dot) => self.notes(body, notes, &dot, y, width, state.spots),
            Block::Meters(meters) => self.meters(body, meters, y, width, state.counters, state.roll_active),
            Block::Switches(switches) => self.switches(body, switches, y, width, state.spots),
            Block::Player(player) => self.player(body, *player, y, width, state.spots, state.buttons, state.clock, state.volume_knob),
            Block::Compose(planned) => self.compose(body, *planned, y, width, state.spots, state.buttons, state.field),
            Block::Sample(planned) => self.sample(body, *planned, y, width, state),
        }
    }

    fn sample(&self, body: &ContainerVisual, sample: PlannedSample, top: f32, width: f32, state: &mut RenderState<'_>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let hair = s.max(1.0).round();
        let mut y = top;

        if sample.heading.is_some() || sample.badge.is_some() {
            let head_h = sample.heading.as_ref().map_or(0.0, |h| h.height);
            let pill_h = if sample.badge.is_some() { (SAMPLE_BADGE_H * s).round() } else { 0.0 };
            let eyebrow_h = head_h.max(pill_h);
            if let Some(heading) = &sample.heading {
                self.put(body, heading, pad, y + ((eyebrow_h - heading.height) / 2.0).round())?;
            }
            if let Some(badge) = &sample.badge {
                let pill_pad = (SAMPLE_BADGE_PAD * s).round();
                let pill_w = badge.width + pill_pad * 2.0;
                let left = width - pad - pill_w;
                let pill_y = y + ((eyebrow_h - pill_h) / 2.0).round();
                self.plate(
                    body,
                    Vector2::new(left, pill_y),
                    Vector2::new(pill_w, pill_h),
                    pill_h / 2.0,
                    p.sample_badge_bg,
                    Some(p.sample_edge),
                )?;
                self.put(body, badge, left + pill_pad, pill_y + ((pill_h - badge.height) / 2.0).round())?;
            }
            y += eyebrow_h + (SAMPLE_EYEBROW_GAP * s).round();
        }

        let frame_inset = (SAMPLE_INSET * s).round();
        let frame_x = frame_inset;
        let frame_y = y;
        let inner_w = (width - frame_inset * 2.0).max(pad * 2.0 + 16.0);
        let frame = self.comp.CreateContainerVisual()?;
        frame.SetOffset(Vector3::new(frame_x, frame_y, 0.0))?;
        body.Children()?.InsertAtTop(&frame)?;
        let backdrop = self.comp.CreateContainerVisual()?;
        let content = self.comp.CreateContainerVisual()?;
        frame.Children()?.InsertAtTop(&backdrop)?;
        frame.Children()?.InsertAtTop(&content)?;

        let pad_y = (SAMPLE_PAD_Y * s).round();
        let mut iy = if sample.title.is_some() || sample.detail.is_some() {
            let mini_head_h = (SAMPLE_HEAD_H * s).round();
            if let Some(title) = &sample.title {
                self.put(&content, title, pad, ((mini_head_h - title.height) / 2.0).round())?;
            }
            if let Some(detail) = &sample.detail {
                self.put(&content, detail, inner_w - pad - detail.width, ((mini_head_h - detail.height) / 2.0).round())?;
            }
            self.rule(&content, pad, mini_head_h - hair, inner_w - pad * 2.0)?;
            mini_head_h + pad_y
        } else {
            pad_y
        };

        for (at, block) in sample.blocks.into_iter().enumerate() {
            if at > 0 {
                let gap = (SAMPLE_SECTION_GAP * s).round();
                self.rule(&content, pad, iy + gap, inner_w - pad * 2.0)?;
                iy += gap * 2.0 + hair;
            }
            let mut nested_spots = Vec::new();
            let mut nested_state = RenderState {
                spots: &mut nested_spots,
                buttons: state.buttons,
                clock: state.clock,
                field: state.field,
                volume_knob: state.volume_knob,
                counters: state.counters,
                sparks: state.sparks,
                phases: state.phases,
                badges: state.badges,
                roll_active: state.roll_active,
            };
            iy = self.render_block(&content, block, iy, inner_w, &mut nested_state)?;
            for mut spot in nested_spots {
                spot.left += frame_x;
                spot.top += frame_y;
                state.spots.push(spot);
            }
        }
        iy += pad_y;

        self.plate(
            &backdrop,
            Vector2::new(0.0, 0.0),
            Vector2::new(inner_w, iy),
            (TILE_RADIUS * s).round(),
            p.sample_bg,
            Some(p.sample_edge),
        )?;
        y += iy;

        if let Some(caption) = &sample.caption {
            y += (SAMPLE_CAPTION_GAP * s).round();
            self.put(body, caption, pad, y)?;
            y += caption.height;
        }
        Ok(y)
    }

    fn plan_nav(&self, pager: &Pager, line_h: f32) -> Result<Nav> {
        let p = self.palette;
        let ink = |on: bool| match on {
            true => p.ink2,
            false => p.ink3,
        };
        let mut label = vec![draw::Item::Text { text: pager.title.clone(), bold: true, color: p.ink }];
        if !pager.detail.is_empty() {
            label.push(draw::Item::Text { text: pager.detail.clone(), bold: false, color: p.ink2 });
        }
        Ok(Nav {
            back: self.painter.line(&[draw::Item::Earlier(ink(pager.back))], line_h)?,
            forward: self.painter.line(&[draw::Item::Chevron(ink(pager.forward))], line_h)?,
            label: self.painter.line(&label, line_h)?,
            pager: pager.clone(),
        })
    }

    fn nav(&self, sheet: &ContainerVisual, body: &ContainerVisual, nav: Nav, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let inset = (INSET * s).round();
        let row_h = (ROW * s).round();
        let size = (NAV_BOX * s).round();
        let reach = (NAV_REACH * s).round();
        let line_h = self.painter.line_height();
        let line_y = (top + (row_h - line_h) / 2.0).round();
        let box_top = (top + (row_h - size) / 2.0).round();
        let arrows = [(&nav.back, inset, nav.pager.back, -1), (&nav.forward, width - inset - size, nav.pager.forward, 1)];
        for (line, left, on, step) in arrows {
            self.put(sheet, line, left + ((size - line.width) / 2.0).round(), line_y)?;
            spots.push(Spot { left, top: box_top, width: size, height: size, radius: size / 2.0, hit: on.then_some(Hit::Turn(step)) });
        }
        let left = ((width - nav.label.width) / 2.0).round();
        self.put(body, &nav.label, left, line_y)?;
        spots.push(Spot {
            left: left - reach,
            top: box_top,
            width: nav.label.width + reach * 2.0,
            height: size,
            radius: size / 2.0,
            hit: nav.pager.away.then_some(Hit::Turn(0)),
        });
        Ok(top + row_h)
    }

    fn agenda(&self, body: &ContainerVisual, agenda: PlannedAgenda, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let line_h = self.painter.line_height();
        let row_h = (AGENDA_ROW * s).round();
        let PlannedAgenda { days, lane, spotlight, later, slots, more } = agenda;
        let mut y = top;
        if !days.is_empty() {
            y = self.days(body, days, y, width, spots)?;
        }
        if let Some(lane) = &lane {
            y = self.lane(body, lane, y, width)?;
        }
        if let Some(spot) = spotlight {
            y = self.spotlight(body, spot, y, width, spots)?;
        }
        if let Some(heading) = &later {
            y += (8.0 * s).round();
            self.put(body, heading, pad, y)?;
            y += heading.height + (2.0 * s).round();
        }
        let when_w = slots.iter().map(|slot| slot.when.width).fold(0.0, f32::max);
        let rail_x = pad + when_w + (AGENDA_GAP * s).round();
        let rail_w = (AGENDA_RAIL_W * s).round().max(1.5);
        let rail_h = (AGENDA_RAIL_H * s).round();
        let name_left = rail_x + rail_w + (AGENDA_GAP * s).round();
        let chip_h = (ROW_CHIP_H * s).round();
        let chip_pad = (ROW_CHIP_PAD * s).round();
        for slot in slots {
            self.put(body, &slot.when, pad, (y + (row_h - slot.when.height) / 2.0).round())?;
            self.plate(
                body,
                Vector2::new(rail_x, (y + (row_h - rail_h) / 2.0).round()),
                Vector2::new(rail_w, rail_h),
                rail_w / 2.0,
                p.hair,
                None,
            )?;
            self.put(body, &slot.name, name_left, (y + (row_h - line_h) / 2.0).round())?;
            if let Some(note) = &slot.note {
                if slot.hot {
                    let pill_w = note.width + chip_pad * 2.0;
                    let pill_x = width - pad - pill_w;
                    let pill_y = (y + (row_h - chip_h) / 2.0).round();
                    self.plate(body, Vector2::new(pill_x, pill_y), Vector2::new(pill_w, chip_h), chip_h / 2.0, p.chip, None)?;
                    self.put(body, note, pill_x + chip_pad, pill_y + ((chip_h - note.height) / 2.0).round())?;
                } else {
                    self.put(body, note, width - pad - note.width, (y + (row_h - note.height) / 2.0).round())?;
                }
            }
            spots.push(Spot {
                left: inset,
                top: y,
                width: width - inset * 2.0,
                height: row_h,
                radius: (ROW_RADIUS * s).round(),
                hit: Some(Hit::Open(slot.key)),
            });
            y += row_h;
        }
        if let Some(more) = &more {
            self.put(body, more, pad, (y + (row_h - line_h) / 2.0).round())?;
            y += row_h;
        }
        Ok(y)
    }

    fn spotlight(&self, body: &ContainerVisual, spot: PlannedSpotlight, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let inset = (INSET * s).round();
        let pad_y = (SPOTLIGHT_PAD_Y * s).round();
        let pad_x = (SPOTLIGHT_PAD_X * s).round();
        let bar_inset = (SPOTLIGHT_BAR_INSET * s).round();
        let bar_w = (SPOTLIGHT_BAR_W * s).round().max(2.0);
        let gap = (SPOTLIGHT_GAP * s).round();
        let well_w = (width - inset * 2.0).max(40.0);
        let cx = inset + bar_inset + bar_w + (TEXT_GAP * s).round() + (2.0 * s).round();
        let right_edge = inset + well_w - pad_x;

        let chip_h = (ROW_CHIP_H * s).round();
        let chip_pad = (ROW_CHIP_PAD * s).round();
        let top_h =
            spot.eyebrow.height.max(spot.range.as_ref().map_or(0.0, |r| r.height)).max(if spot.chip.is_some() { chip_h } else { 0.0 });
        let meta_h = [spot.place.as_ref(), spot.join.as_ref()].into_iter().flatten().map(|l| l.height).fold(0.0f32, f32::max);
        let mut content_h = top_h + gap + spot.name.height;
        if meta_h > 0.0 {
            content_h += gap + meta_h;
        }
        let well_h = pad_y * 2.0 + content_h;
        let bar_color = if spot.hot { color(p.amber) } else { p.bar_fill };
        self.plate(body, Vector2::new(inset, top), Vector2::new(well_w, well_h), (TILE_RADIUS * s).round(), p.well, Some(p.well_edge))?;
        self.plate(
            body,
            Vector2::new(inset + bar_inset, top + pad_y),
            Vector2::new(bar_w, content_h.max(4.0)),
            bar_w / 2.0,
            bar_color,
            None,
        )?;

        let mut cy = top + pad_y;
        let mut ex = cx;
        if spot.live {
            let dot_d = (6.0 * s).round().max(4.0);
            let dot_tone = if spot.hot { p.amber } else { p.ink };
            let (dot_v, _) = self.plate(
                body,
                Vector2::new(ex, cy + ((top_h - dot_d) / 2.0).round()),
                Vector2::new(dot_d, dot_d),
                dot_d / 2.0,
                color(dot_tone),
                None,
            )?;
            if !self.quiet {
                self.breathe(&dot_v.cast()?)?;
            }
            ex += dot_d + (5.0 * s).round();
        }
        self.put(body, &spot.eyebrow, ex, cy + ((top_h - spot.eyebrow.height) / 2.0).round())?;
        ex += spot.eyebrow.width + (5.0 * s).round();
        if let Some(range) = &spot.range {
            self.put(body, range, ex, cy + ((top_h - range.height) / 2.0).round())?;
        }
        if let Some(chip) = &spot.chip {
            let pill_w = chip.width + chip_pad * 2.0;
            let pill_x = right_edge - pill_w;
            let pill_y = cy + ((top_h - chip_h) / 2.0).round();
            self.plate(body, Vector2::new(pill_x, pill_y), Vector2::new(pill_w, chip_h), chip_h / 2.0, p.chip, None)?;
            self.put(body, chip, pill_x + chip_pad, pill_y + ((chip_h - chip.height) / 2.0).round())?;
        }
        cy += top_h + gap;
        self.put(body, &spot.name, cx, cy)?;
        cy += spot.name.height;
        if meta_h > 0.0 {
            cy += gap;
            if let Some(place) = &spot.place {
                self.put(body, place, cx, cy + ((meta_h - place.height) / 2.0).round())?;
            }
            if let Some(join) = &spot.join {
                self.put(body, join, right_edge - join.width, cy + ((meta_h - join.height) / 2.0).round())?;
            }
        }
        spots.push(Spot {
            left: inset,
            top,
            width: well_w,
            height: well_h,
            radius: (TILE_RADIUS * s).round(),
            hit: Some(Hit::Open(spot.key)),
        });
        Ok(top + well_h)
    }

    fn days(&self, body: &ContainerVisual, days: Vec<PlannedAllDay>, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let chip_h = (DAY_CHIP_H * s).round();
        let chip_pad = (DAY_CHIP_PAD * s).round();
        let gap = (DAY_CHIP_GAP * s).round();
        let row_h = (DAY_ROW * s).round();
        let line_h = self.painter.line_height();
        let more = |count: usize| self.painter.line(&[draw::Item::Text { text: format!("+{count}"), bold: false, color: p.ink2 }], line_h);
        let widths: Vec<f32> = days.iter().map(|day| day.line.width + chip_pad * 2.0).collect();
        let room = width - pad * 2.0;
        let shown = fitting(&widths, gap, room, more(days.len())?.width + chip_pad * 2.0);
        let hidden = days.len() - shown;
        let chip_top = (top + (row_h - chip_h) / 2.0).round();
        let mut x = pad;
        let chip = |line: &draw::Line, x: f32, w: f32| -> Result<()> {
            self.plate(body, Vector2::new(x, chip_top), Vector2::new(w, chip_h), chip_h / 2.0, p.well, Some(p.well_edge))?;
            self.put(body, line, x + chip_pad, chip_top + ((chip_h - line.height) / 2.0).round())
        };
        for (day, w) in days.into_iter().zip(widths).take(shown) {
            let w = w.min(room);
            chip(&day.line, x, w)?;
            spots.push(Spot { left: x, top: chip_top, width: w, height: chip_h, radius: chip_h / 2.0, hit: Some(Hit::Open(day.key)) });
            x += w + gap;
        }
        if hidden > 0 {
            let line = more(hidden)?;
            chip(&line, x, line.width + chip_pad * 2.0)?;
        }
        Ok(top + row_h)
    }

    fn lane(&self, body: &ContainerVisual, lane: &PlannedLane, top: f32, width: f32) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let track_h = (LANE_H * s).round().max(2.0);
        let dot = (LANE_NOW * s).round();
        let hair = s.max(1.0).round();
        let left = pad + dot / 2.0;
        let span = width - pad - left;
        let mid = top + (LANE_TOP * s).round() + dot / 2.0;
        let track_top = (mid - track_h / 2.0).round();
        let round = track_h / 2.0;
        let tick_top = track_top + track_h + hair;
        let tick_h = (LANE_TICK * s).round();
        let label_top = tick_top + tick_h + (LANE_LABEL_GAP * s).round();
        let labels = lane.hours.iter().map(|(_, line)| line.height).fold(lane.now_label.height, f32::max);
        let bottom = (mid + dot / 2.0).max(label_top + labels);
        let sweep = self.comp.CreateContainerVisual()?;
        sweep.SetSize(Vector2::new(width, bottom))?;
        let clip = self.comp.CreateInsetClip()?;
        sweep.SetClip(&clip)?;
        body.Children()?.InsertAtTop(&sweep)?;
        self.plate(&sweep, Vector2::new(left, track_top), Vector2::new(span, track_h), round, p.bar_track, None)?;
        let later = Color { A: (p.bar_fill.A as f32 * LANE_LATER).round() as u8, ..p.bar_fill };
        let order = lane.busy.iter().filter(|busy| !busy.next).chain(lane.busy.iter().filter(|busy| busy.next));
        for busy in order {
            let fill = match busy.next {
                true => p.bar_fill,
                false => later,
            };
            let x = left + span * busy.from;
            let w = (span * (busy.to - busy.from)).max(track_h);
            self.plate(&sweep, Vector2::new(x, track_top), Vector2::new(w, track_h), round, fill, None)?;
        }
        self.put(body, &lane.now_label, pad, label_top)?;
        let now_end = pad + lane.now_label.width + (6.0 * s).round();
        let mut marks = Vec::new();
        for (at, line) in &lane.hours {
            let x = (left + span * at - hair / 2.0).round();
            self.plate(&sweep, Vector2::new(x, tick_top), Vector2::new(hair, tick_h), 0.0, color(p.ink3), None)?;
            let mark_x = (x - line.width / 2.0).clamp(pad, width - pad - line.width);
            if mark_x >= now_end {
                let mark = self.sprite(body, line, mark_x, label_top)?;
                marks.push((mark, at * span / (width - left)));
            }
        }
        let (now, _) = self.plate(
            body,
            Vector2::new(left - dot / 2.0, (mid - dot / 2.0).round()),
            Vector2::new(dot, dot),
            dot / 2.0,
            color(p.ink),
            None,
        )?;
        self.lanes.borrow_mut().push(Unroll { clip, reach: width - left, marks, now });
        Ok(bottom + (LANE_FOOT * s).round())
    }

    fn unroll(&self, delay: u32) -> Result<()> {
        let lanes = self.lanes.borrow();
        if lanes.is_empty() {
            return Ok(());
        }
        let ease = self.comp.CreateCubicBezierEasingFunction(Vector2::new(0.33, 1.0), Vector2::new(0.68, 1.0))?;
        for lane in lanes.iter() {
            lane.clip.SetRightInset(lane.reach)?;
            let wipe = self.comp.CreateScalarKeyFrameAnimation()?;
            wipe.InsertKeyFrameWithEasingFunction(1.0, 0.0, &ease)?;
            wipe.SetDuration(ms(LANE_SWEEP_MS))?;
            wipe.SetDelayTime(ms(delay))?;
            lane.clip.cast::<CompositionObject>()?.StartAnimation(h!("RightInset"), &wipe)?;
            for (mark, at) in &lane.marks {
                mark.SetOpacity(0.0)?;
                let shown = delay + (LANE_SWEEP_MS as f32 * reached(*at)) as u32;
                self.motion.fade(&mark.cast()?, 1.0, LANE_FADE_MS, shown)?;
            }
            let now: CompositionObject = lane.now.cast()?;
            lane.now.SetScale(Vector3::new(LANE_POP, LANE_POP, 1.0))?;
            self.motion.glide(&now, h!("Scale.X"), 1.0, LANE_POP_MS, delay)?;
            self.motion.glide(&now, h!("Scale.Y"), 1.0, LANE_POP_MS, delay)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn notes(
        &self,
        body: &ContainerVisual,
        notes: Vec<PlannedNote>,
        dot: &draw::Line,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
    ) -> Result<f32> {
        let s = self.scale;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let indent = (BULLET * s).round();
        let pad_y = (NOTE_PAD_Y * s).round();
        let row_radius = (ROW_RADIUS * s).round();
        let mut y = top;
        for (at, note) in notes.into_iter().enumerate() {
            if note.heading {
                if at > 0 {
                    y += pad_y;
                }
                self.put(body, &note.line, pad, y)?;
                y += note.line.height;
                continue;
            }
            let (text_y, height) = note_band(y, note.line.height, pad_y);
            self.put(body, dot, pad, text_y)?;
            self.put(body, &note.line, pad + indent, text_y)?;
            if let Some(key) = note.key {
                spots.push(Spot { left: inset, top: y, width: width - inset * 2.0, height, radius: row_radius, hit: Some(Hit::Open(key)) });
            }
            y += height;
        }
        Ok(y)
    }

    fn notice(&self, sheet: &ContainerVisual, noted: &Noted, floor: f32, spots: &mut Vec<Spot>) -> Result<Vector2> {
        let s = self.scale;
        let pad = (QUESTION_PAD.X * s).round();
        let top = (QUESTION_PAD.Y * s).round();
        let inset = (INSET * s).round();
        let chip_h = (CHIP_H * s).round();
        let line_h = self.painter.line_height();
        let parts: Vec<Part> = noted
            .head
            .iter()
            .map(|part| match part {
                Part::Title(text) => Part::Title(clip(text, NAME_LIMIT)),
                other => other.clone(),
            })
            .collect();
        let head = self.header(&parts)?;
        let head_w = head.as_ref().map_or(0.0, |line| line.width);
        let chip_w = self.painter.measure(&[chip_text(&noted.chip, self.palette.ink)])?.ceil() + (CHIP_PAD * s).round() * 2.0;
        let width = (NOTICE_WIDTH * s).round().max(floor).max(pad * 2.0 + head_w + (GUTTER * s).round() + chip_w).ceil();
        if let Some(head) = &head {
            self.put(sheet, head, pad, (top + (chip_h - line_h) / 2.0).round())?;
        }
        let holder = self.comp.CreateContainerVisual()?;
        sheet.Children()?.InsertAtTop(&holder)?;
        self.draw_chip(&holder, &noted.chip, self.palette.ink, width - pad, top)?;
        let mut bottom = top + chip_h;
        if !noted.text.is_empty() {
            let join = noted
                .join
                .then(|| self.painter.line(&[draw::Item::SmallBold("Join \u{2197}".into(), self.palette.ink2)], (TILE_SMALL * s).ceil()))
                .transpose()?;
            let room = join.as_ref().map_or(0.0, |join| join.width + (GUTTER * s).round());
            let text = self.painter.note(&clip(&noted.text, ACTIVITY_LIMIT), self.palette.ink2, width - pad * 2.0 - room)?;
            let y = bottom + (NOTICE_GAP * s).round();
            self.put(sheet, &text, pad, y)?;
            if let Some(join) = &join {
                self.put(sheet, join, width - pad - join.width, y + ((text.height - join.height) / 2.0).round())?;
            }
            bottom = y + text.height;
        }
        let height = (bottom + top).ceil();
        spots.push(Spot {
            left: inset,
            top: inset,
            width: width - inset * 2.0,
            height: height - inset * 2.0,
            radius: ((RADIUS - INSET) * s).round(),
            hit: Some(Hit::Open(noted.key.clone())),
        });
        Ok(Vector2::new(width, height))
    }

    fn question(
        &self,
        sheet: &ContainerVisual,
        asked: &Asked,
        floor: f32,
        spots: &mut Vec<Spot>,
        buttons: &mut Vec<Button>,
    ) -> Result<(Vector2, Chip)> {
        let s = self.scale;
        let pad = (QUESTION_PAD.X * s).round();
        let top = (QUESTION_PAD.Y * s).round();
        let inset = (INSET * s).round();
        let chip_h = (CHIP_H * s).round();
        let line_h = self.painter.line_height();
        let mut parts: Vec<Part> = asked
            .head
            .iter()
            .map(|part| match part {
                Part::Title(text) => Part::Title(clip(text, NAME_LIMIT)),
                other => other.clone(),
            })
            .collect();
        if asked.of > 1 {
            parts.push(Part::Detail(format!("1 of {}", asked.of)));
        }
        let list: Vec<draw::Item> =
            parts.iter().map(|part| draw_part(part, true, self.palette.ink, self.palette.ink2, self.palette.track)).collect();
        let head = self.painter.line(&list, line_h)?;
        let text = waiting(Instant::now().saturating_duration_since(asked.since));
        let chip_w = self.painter.measure(&[chip_text(&text, self.palette.amber)])?.ceil() + (CHIP_PAD * s).round() * 2.0;
        let gutter = (GUTTER * s).round();
        let width = (QUESTION_WIDTH * s).round().max(floor).max(pad * 2.0 + head.width + gutter + chip_w).ceil();
        self.put(sheet, &head, pad, (top + (chip_h - line_h) / 2.0).round())?;
        let holder = self.comp.CreateContainerVisual()?;
        sheet.Children()?.InsertAtTop(&holder)?;
        self.draw_chip(&holder, &text, self.palette.amber, width - pad, top)?;
        let below = top + chip_h;
        spots.push(Spot {
            left: inset,
            top: inset,
            width: width - inset * 2.0,
            height: below + top - inset * 2.0,
            radius: ((RADIUS - INSET) * s).round(),
            hit: Some(Hit::Open(asked.key.clone())),
        });
        let body = below + (QUESTION_GAP * s).round();
        let bottom = self.ask(sheet, &asked.ask, &asked.key, (pad, width - pad), body, buttons)?;
        let chip = Chip { since: asked.since, text, right: width - pad, top, holder };
        Ok((Vector2::new(width, (bottom + top).ceil()), chip))
    }

    fn draw_chip(&self, holder: &ContainerVisual, text: &str, ink: Rgba, right: f32, top: f32) -> Result<()> {
        let s = self.scale;
        let height = (CHIP_H * s).round();
        let pad = (CHIP_PAD * s).round();
        holder.Children()?.RemoveAll()?;
        let line = self.painter.line(&[chip_text(text, ink)], height)?;
        let width = line.width + pad * 2.0;
        let left = right - width;
        self.plate(holder, Vector2::new(left, top), Vector2::new(width, height), height / 2.0, self.palette.chip, None)?;
        self.put(holder, &line, left + pad, top)
    }

    pub fn wait(&mut self, now: Instant) -> Result<()> {
        let Some(mut chip) = self.chip.take() else {
            return Ok(());
        };
        let text = waiting(now.saturating_duration_since(chip.since));
        let mut drawn = Ok(());
        if text != chip.text {
            drawn = self.draw_chip(&chip.holder, &text, self.palette.amber, chip.right, chip.top);
            chip.text = text;
        }
        self.chip = Some(chip);
        drawn
    }

    pub fn waiting(&self) -> bool {
        self.chip.is_some()
    }

    pub fn tick(&mut self, now: Instant) -> Result<()> {
        let Some(mut clock) = self.clock.take() else {
            return Ok(());
        };
        let text = elapsed(clock.timeline.at(now, clock.playing));
        let mut drawn = Ok(());
        if text != clock.text {
            let height = (TIME_H * self.scale).ceil();
            let line = self.painter.line(&[draw::Item::Small(text.clone(), self.palette.ink2)], height)?;
            if self.open && !self.quiet {
                if let Some(odo) = Odometer::between(&clock.text, &text) {
                    clock.holder.Children()?.RemoveAll()?;
                    drawn = self.roll_text(
                        &clock.holder,
                        draw::Style::Small,
                        &odo,
                        self.palette.ink2,
                        height,
                        clock.left,
                        clock.top,
                        line,
                        &self.roll_active,
                    );
                } else {
                    drawn = self.draw_elapsed(&clock.holder, &text, clock.left, clock.top);
                }
            } else {
                drawn = self.draw_elapsed(&clock.holder, &text, clock.left, clock.top);
            }
            clock.text = text;
        }
        self.clock = Some(clock);
        drawn
    }

    pub fn ticking(&self) -> bool {
        self.clock.as_ref().is_some_and(|clock| clock.playing)
    }

    pub fn painted(&self) -> impl Iterator<Item = (&str, &str)> {
        self.counters.iter().map(|counter| (counter.key.as_str(), counter.shown.as_str()))
    }

    pub fn rolling(&self) -> bool {
        self.counters.iter().any(|counter| counter.rolling.is_some())
    }

    pub fn roll(&mut self, now: Instant) -> Result<()> {
        for counter in &mut self.counters {
            let Some((digits, start)) = &counter.rolling else {
                continue;
            };
            let mut progress = tally::progress(*start, now);
            if !self.open {
                progress = 1.0;
            }
            let text = digits.at(progress);
            if progress >= 1.0 {
                counter.rolling = None;
            }
            counter.shown = text;
        }
        Ok(())
    }

    fn shown(&self, key: &str) -> Option<&Counter> {
        if !self.open {
            return None;
        }
        self.counters.iter().find(|counter| counter.key == key)
    }

    fn figure(
        &self,
        sheet: &ContainerVisual,
        figure: Figure,
        at: Vector2,
        counters: &mut Vec<Counter>,
        roll_active: &Arc<AtomicBool>,
    ) -> Result<()> {
        let holder = self.comp.CreateContainerVisual()?;
        sheet.Children()?.InsertAtTop(&holder)?;
        let old_shown = self.shown(&figure.key).map(|old| old.shown.clone());
        let rolling = (!self.steady).then(|| old_shown.as_deref().and_then(|old| Digits::between(old, &figure.text))).flatten();
        let odo =
            (!self.quiet && !self.steady).then(|| old_shown.as_deref().and_then(|old| Odometer::between(old, &figure.text))).flatten();
        let mut counter =
            Counter { key: figure.key, shown: figure.text.clone(), rolling: None, used: figure.used, pending: figure.pending };
        if let Some(digits) = rolling {
            counter.shown = digits.at(0.0);
            counter.rolling = Some((digits, Instant::now()));
        }
        match odo {
            Some(odo) => {
                self.roll_text(&holder, figure.face.style(), &odo, figure.color, figure.line.height, at.X, at.Y, figure.line, roll_active)?
            }
            None => self.put(&holder, &figure.line, at.X, at.Y)?,
        }
        counters.push(counter);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn roll_text(
        &self,
        holder: &ContainerVisual,
        style: draw::Style,
        odo: &Odometer,
        color: Rgba,
        height: f32,
        at_x: f32,
        at_y: f32,
        final_line: draw::Line,
        active: &Arc<AtomicBool>,
    ) -> Result<()> {
        let roll_total = odo.runs().iter().filter(|r| matches!(r, Run::Roll { .. })).count();
        let mut roll_idx = 0usize;
        let mut x = at_x;
        let batch = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
        for run in odo.runs() {
            match run {
                Run::Static(text) => {
                    let line = self.painter.text_run(style, text, color, height)?;
                    self.put(holder, &line, x, at_y)?;
                    x += line.width;
                }
                Run::Roll { wheels, up } => {
                    let chars: Vec<char> = if *up { wheels.clone() } else { wheels.iter().copied().rev().collect() };
                    let strip = self.painter.digit_strip(style, &chars, color, height)?;
                    let clip_box = self.comp.CreateContainerVisual()?;
                    clip_box.SetSize(Vector2::new(strip.width, strip.height))?;
                    clip_box.SetOffset(Vector3::new(x.round(), at_y.round(), 0.0))?;
                    clip_box.SetClip(&self.comp.CreateInsetClip()?)?;
                    holder.Children()?.InsertAtTop(&clip_box)?;

                    let sprite = self.comp.CreateSpriteVisual()?;
                    let brush = self.comp.CreateSurfaceBrushWithSurface(&strip.surface)?;
                    brush.SetSnapToPixels(true)?;
                    sprite.SetBrush(&brush)?;
                    sprite.SetSize(Vector2::new(strip.width, strip.height * chars.len() as f32))?;
                    let last_y = -((chars.len().saturating_sub(1)) as f32 * strip.height);
                    let (start_y, end_y) = if *up { (0.0, last_y) } else { (last_y, 0.0) };
                    sprite.SetOffset(Vector3::new(0.0, start_y, 0.0))?;
                    clip_box.Children()?.InsertAtTop(&sprite)?;

                    let delay = roll_total.saturating_sub(1 + roll_idx) as u32 * ODO_STAGGER_MS;
                    roll_idx += 1;
                    let anim = self.comp.CreateScalarKeyFrameAnimation()?;
                    anim.InsertKeyFrame(0.0, start_y)?;
                    anim.InsertKeyFrameWithEasingFunction(1.0, end_y, &self.motion.ease)?;
                    anim.SetDuration(ms(ODO_ROLL_MS))?;
                    anim.SetDelayTime(ms(delay))?;
                    sprite.StartAnimation(h!("Offset.Y"), &anim)?;
                    x += strip.width;
                }
            }
        }
        batch.End()?;
        let comp = self.comp.clone();
        let holder = holder.clone();
        let active = active.clone();
        batch.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
            if !active.load(Ordering::Acquire) {
                return Ok(());
            }
            let _ = holder.Children().and_then(|c| c.RemoveAll());
            let Ok(sprite) = comp.CreateSpriteVisual() else {
                return Ok(());
            };
            if let Ok(brush) = comp.CreateSurfaceBrushWithSurface(&final_line.surface) {
                let _ = brush.SetSnapToPixels(true);
                let _ = sprite.SetBrush(&brush);
            }
            let _ = sprite.SetSize(Vector2::new(final_line.width, final_line.height));
            let _ = sprite.SetOffset(Vector3::new(at_x.round(), at_y.round(), 0.0));
            let _ = holder.Children().and_then(|c| c.InsertAtTop(&sprite));
            Ok(())
        }))?;
        Ok(())
    }

    fn shimmer(&self, parent: &ContainerVisual, line: &draw::Line, x: f32, y: f32, base: Rgba, peak: Rgba) -> Result<()> {
        if self.quiet {
            return self.put(parent, line, x, y);
        }
        let mask_brush = self.comp.CreateSurfaceBrushWithSurface(&line.surface)?;
        mask_brush.SetSnapToPixels(true)?;
        let band = (line.width * 0.45).max(36.0 * self.scale);
        let grad = self.comp.CreateLinearGradientBrush()?;
        grad.SetMappingMode(CompositionMappingMode::Absolute)?;
        grad.SetStartPoint(Vector2::new(0.0, 0.0))?;
        grad.SetEndPoint(Vector2::new(band, 0.0))?;
        let stops = grad.ColorStops()?;
        stops.Append(&self.comp.CreateColorGradientStopWithOffsetAndColor(0.0, color(base))?)?;
        stops.Append(&self.comp.CreateColorGradientStopWithOffsetAndColor(0.5, color(peak))?)?;
        stops.Append(&self.comp.CreateColorGradientStopWithOffsetAndColor(1.0, color(base))?)?;
        let mask = self.comp.CreateMaskBrush()?;
        mask.SetSource(&grad)?;
        mask.SetMask(&mask_brush)?;
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&mask)?;
        sprite.SetSize(Vector2::new(line.width, line.height))?;
        sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
        parent.Children()?.InsertAtTop(&sprite)?;

        let sweep = self.comp.CreateVector2KeyFrameAnimation()?;
        let linear = self.comp.CreateLinearEasingFunction()?;
        sweep.InsertKeyFrame(0.0, Vector2::new(-band, 0.0))?;
        sweep.InsertKeyFrameWithEasingFunction(0.65, Vector2::new(line.width, 0.0), &linear)?;
        sweep.InsertKeyFrame(1.0, Vector2::new(line.width, 0.0))?;
        sweep.SetDuration(ms(SHIMMER_MS))?;
        sweep.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        grad.StartAnimation(h!("Offset"), &sweep)
    }

    fn micro_arc(&self, parent: &ContainerVisual, at: Vector2, diameter: f32, ink: Rgba) -> Result<()> {
        let thick = (1.5 * self.scale).max(1.0);
        let r = (diameter / 2.0 - thick / 2.0).max(1.0);
        let geometry = self.comp.CreateEllipseGeometry()?;
        geometry.SetCenter(Vector2::new(diameter / 2.0, diameter / 2.0))?;
        geometry.SetRadius(Vector2::new(r, r))?;
        geometry.SetTrimStart(0.0)?;
        geometry.SetTrimEnd(0.62)?;
        let shape = self.comp.CreateSpriteShapeWithGeometry(&geometry)?;
        shape.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(color(ink))?)?;
        shape.SetStrokeThickness(thick)?;
        shape.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        shape.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        let visual = self.comp.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(diameter, diameter))?;
        visual.SetOffset(Vector3::new(at.X.round(), at.Y.round(), 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        parent.Children()?.InsertAtTop(&visual)?;
        if self.quiet {
            return Ok(());
        }
        let turn = self.comp.CreateScalarKeyFrameAnimation()?;
        turn.InsertKeyFrame(0.0, 0.0)?;
        turn.InsertKeyFrameWithEasingFunction(1.0, 1.0, &self.comp.CreateLinearEasingFunction()?)?;
        turn.SetDuration(ms(1100))?;
        turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        geometry.StartAnimation(h!("TrimOffset"), &turn)
    }

    fn grow(&self, bar: &ShapeVisual, from: f32, to: f32) -> Result<()> {
        let height = bar.Size()?.Y;
        let shape: CompositionSpriteShape = bar.Shapes()?.GetAt(0)?.cast()?;
        let geometry = shape.Geometry()?;
        bar.SetSize(Vector2::new(from.max(to), height))?;
        let ease = self.comp.CreateCubicBezierEasingFunction(Vector2::new(0.33, 1.0), Vector2::new(0.68, 1.0))?;
        let size = self.comp.CreateVector2KeyFrameAnimation()?;
        size.InsertKeyFrame(0.0, Vector2::new(from, height))?;
        size.InsertKeyFrameWithEasingFunction(1.0, Vector2::new(to, height), &ease)?;
        size.SetDuration(ms(tally::COUNT.as_millis() as u32))?;
        geometry.StartAnimation(h!("Size"), &size)
    }

    fn grow_vertical(&self, bar: &ShapeVisual, from_h: f32, to_h: f32, bottom_y: f32) -> Result<()> {
        let width = bar.Size()?.X;
        let x = bar.Offset()?.X;
        let shape: CompositionSpriteShape = bar.Shapes()?.GetAt(0)?.cast()?;
        let geometry = shape.Geometry()?;
        bar.SetSize(Vector2::new(width, from_h.max(to_h)))?;
        let ease = self.comp.CreateCubicBezierEasingFunction(Vector2::new(0.33, 1.0), Vector2::new(0.68, 1.0))?;
        let dur = ms(tally::COUNT.as_millis() as u32);
        let size = self.comp.CreateVector2KeyFrameAnimation()?;
        size.InsertKeyFrame(0.0, Vector2::new(width, from_h))?;
        size.InsertKeyFrameWithEasingFunction(1.0, Vector2::new(width, to_h), &ease)?;
        size.SetDuration(dur)?;
        geometry.StartAnimation(h!("Size"), &size)?;
        let offset = self.comp.CreateVector3KeyFrameAnimation()?;
        offset.InsertKeyFrame(0.0, Vector3::new(x, (bottom_y - from_h).round(), 0.0))?;
        offset.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(x, (bottom_y - to_h).round(), 0.0), &ease)?;
        offset.SetDuration(dur)?;
        bar.StartAnimation(h!("Offset"), &offset)
    }

    fn plan_figure(&self, key: String, text: String, face: Face, color: Rgba, height: f32) -> Result<Figure> {
        let line = face.line(&self.painter, text.clone(), color, height)?;
        Ok(Figure { key, text, line, face, color, used: None, pending: None })
    }

    fn draw_elapsed(&self, holder: &ContainerVisual, text: &str, left: f32, top: f32) -> Result<()> {
        holder.Children()?.RemoveAll()?;
        let line = self.painter.line(&[draw::Item::Small(text.to_string(), self.palette.ink2)], (TIME_H * self.scale).ceil())?;
        self.put(holder, &line, left, top)
    }

    pub fn grab(&mut self, x: f32, y: f32) -> Option<Hit> {
        let spot = &self.spots[self.spot_at(x, y)?];
        let Some(Hit::Slide(key, _)) = &spot.hit else {
            return None;
        };
        let is_volume = key.ends_with("|volume");
        self.held = Some(Held { key: key.clone(), left: spot.left, width: spot.width });
        if is_volume {
            if let Some(knob) = &self.volume_knob {
                if let Ok(target) = knob.cast::<CompositionObject>() {
                    let _ = self.motion.spring(&target, h!("Scale.X"), KNOB_PRESS, 0.24, 0.58);
                    let _ = self.motion.spring(&target, h!("Scale.Y"), KNOB_PRESS, 0.28, 0.54);
                }
            }
        }
        self.drag(x)
    }

    pub fn drag(&self, x: f32) -> Option<Hit> {
        let held = self.held.as_ref()?;
        Some(Hit::Slide(held.key.clone(), fraction(x, held.left, held.width)))
    }

    pub fn release(&mut self) -> bool {
        let Some(held) = self.held.take() else {
            return false;
        };
        if held.key.ends_with("|volume") {
            if let Some(knob) = &self.volume_knob {
                if let Ok(target) = knob.cast::<CompositionObject>() {
                    let _ = self.motion.spring(&target, h!("Scale.X"), 1.0, 0.30, 0.62);
                    let _ = self.motion.spring(&target, h!("Scale.Y"), 1.0, 0.34, 0.58);
                }
            }
        }
        true
    }

    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    pub fn wheel_key(&self) -> Option<String> {
        let content = self.content.as_ref()?;
        if content.asked.is_some() || content.noted.is_some() {
            return None;
        }
        content.sections.iter().find_map(|section| match section {
            Section::Player(player) if player.volume.is_some() => Some(format!("{}|wheel", player.owner)),
            _ => None,
        })
    }

    fn natural(&self, block: &Block) -> f32 {
        let s = self.scale;
        let pad = (PAD * s).round();
        let text_left = pad + ((DOT_SLOT + TEXT_GAP) * s).round();
        match block {
            Block::Hero(hero) => {
                let left_w = hero.value.line.width.max(hero.note.as_ref().map_or(0.0, |note| note.line.width));
                let badge_w = hero.badge.as_ref().map_or(0.0, |badge| badge.width + (HERO_CHIP_PAD * s).round() * 2.0);
                let spark_w = match &hero.curve {
                    Some(curve) => curve.width,
                    None => {
                        let n = hero.fractions.len();
                        match n {
                            0 => 0.0,
                            n => n as f32 * spark_bar_w(n, s) + n.saturating_sub(1) as f32 * (SPARK_GAP * s).round(),
                        }
                    }
                };
                let right_w = badge_w.max(spark_w);
                let gap = if right_w > 0.0 { (HERO_GAP * s).round() } else { 0.0 };
                (pad * 2.0 + left_w + gap + right_w).max((HERO_MIN_WIDTH * s).round())
            }
            Block::Weather(_) => (WEATHER_WIDTH * s).round(),
            Block::Rows(rows) => {
                let chip_pad = (ROW_CHIP_PAD * s).round() * 2.0;
                let mut width: f32 = 0.0;
                for row in rows {
                    let right =
                        row.right.as_ref().map_or(0.0, |r| r.width + if row.right_pill { chip_pad } else { 0.0 } + (GUTTER * s).round());
                    width = width.max(pad * 2.0 + row.left.width + right);
                    width = width.max(text_left + row.sub.as_ref().map_or(0.0, |l| l.width) + pad);
                    if row.ask.is_some() {
                        width = width.max((ASK_WIDTH * s).round());
                    }
                }
                width
            }
            Block::Agenda(agenda) => {
                let when = agenda.slots.iter().map(|slot| slot.when.width).fold(0.0, f32::max);
                let rail_w = (AGENDA_RAIL_W * s).round().max(1.5);
                let chip_pad = (ROW_CHIP_PAD * s).round() * 2.0;
                let note = |slot: &PlannedSlot| {
                    slot.note.as_ref().map_or(0.0, |note| note.width + if slot.hot { chip_pad } else { 0.0 } + (GUTTER * s).round())
                };
                let rest = agenda.slots.iter().map(|slot| slot.name.width + note(slot)).fold(0.0, f32::max);
                let rows_w = if agenda.slots.is_empty() { 0.0 } else { pad * 2.0 + when + (AGENDA_GAP * s).round() * 2.0 + rail_w + rest };
                let mut width = rows_w.max(pad * 2.0 + agenda.more.as_ref().map_or(0.0, |more| more.width));
                if let Some(later) = &agenda.later {
                    width = width.max(pad * 2.0 + later.width);
                }
                if let Some(spot) = &agenda.spotlight {
                    let bar_off = (SPOTLIGHT_BAR_INSET * s).round()
                        + (SPOTLIGHT_BAR_W * s).round().max(2.0)
                        + (TEXT_GAP * s).round()
                        + (2.0 * s).round();
                    let right_pad = (SPOTLIGHT_PAD_X * s).round();
                    let live_w = if spot.live { (6.0 * s).round().max(4.0) + (5.0 * s).round() } else { 0.0 };
                    let range_w = spot.range.as_ref().map_or(0.0, |r| (5.0 * s).round() + r.width);
                    let chip_w = spot.chip.as_ref().map_or(0.0, |c| (TEXT_GAP * s).round() + c.width + chip_pad);
                    let top_w = live_w + spot.eyebrow.width + range_w + chip_w;
                    let meta_w = match (&spot.place, &spot.join) {
                        (Some(pl), Some(j)) => pl.width + (GUTTER * s).round() + j.width,
                        (Some(pl), None) => pl.width,
                        (None, Some(j)) => j.width,
                        (None, None) => 0.0,
                    };
                    let inset = (INSET * s).round();
                    width = width.max(inset * 2.0 + bar_off + right_pad + top_w.max(spot.name.width).max(meta_w));
                }
                if agenda.lane.is_some() {
                    width = width.max((LANE_MIN_WIDTH * s).round());
                }
                let chip = |day: &PlannedAllDay| day.line.width + (DAY_CHIP_PAD * s).round() * 2.0 + (DAY_CHIP_GAP * s).round();
                let chips = agenda.days.iter().map(chip).sum::<f32>();
                width.max(pad * 2.0 + chips.min((DAY_CHIPS_WIDTH * s).round()))
            }
            Block::Phases(phases) => {
                let col_gap = (BAR_COL_GAP * s).round();
                let check_w = if phases.current >= phases.steps { (CHECKLIST_ICON * s).round() + (TEXT_GAP * s).round() } else { 0.0 };
                let right_w = match (&phases.detail, &phases.eta) {
                    (Some(d), Some(e)) => d.line.width + (TEXT_GAP * s).round() + e.width,
                    (Some(d), None) => d.line.width,
                    (None, Some(e)) => e.width,
                    (None, None) => 0.0,
                };
                let head_w = check_w + phases.label.width + if right_w > 0.0 { col_gap + right_w } else { 0.0 };
                let badge_w = if phases.badges.is_empty() {
                    0.0
                } else {
                    (PHASE_BADGE_D * s).round() + (phases.badges.len().saturating_sub(1) as f32) * (PHASE_BADGE_STEP * s).round()
                };
                let action_w = phases.action.as_ref().map_or(0.0, |a| a.width + (PHASE_ACTION_PAD * s).round() * 2.0);
                let mid_gap = if badge_w > 0.0 && action_w > 0.0 { col_gap } else { 0.0 };
                let mid_w = badge_w + mid_gap + action_w;
                (pad * 2.0 + head_w.max(mid_w)).max((MIN_WIDTH * s).round())
            }
            Block::Checklist(list) => {
                let col_gap = (BAR_COL_GAP * s).round();
                let head_w = match (&list.heading, &list.detail) {
                    (Some(h), Some(d)) => h.width + col_gap + d.line.width,
                    (Some(h), None) => h.width,
                    (None, Some(d)) => d.line.width,
                    (None, None) => 0.0,
                };
                let icon_w = (CHECKLIST_ICON * s).round() + (TEXT_GAP * s).round();
                let row_w = list
                    .items
                    .iter()
                    .map(|item| {
                        let tag_w = item.tag.as_ref().map_or(0.0, |t| col_gap + t.width + (CHECKLIST_TAG_PAD * s).round() * 2.0);
                        icon_w + item.label.width + tag_w
                    })
                    .fold(0.0, f32::max);
                (pad * 2.0 + head_w.max(row_w)).max((MIN_WIDTH * s).round())
            }
            Block::Callout(callout) => {
                let inset = (INSET * s).round();
                let bar_off =
                    (CALLOUT_BAR_INSET * s).round() + (CALLOUT_ACCENT_W * s).round().max(2.0) + (TEXT_GAP * s).round() + (2.0 * s).round();
                let right_pad = (CALLOUT_PAD_X * s).round();
                let eyebrow_w = callout.eyebrow.as_ref().map_or(0.0, |e| e.width);
                let badge_w = match &callout.badge {
                    Some(b) => (TEXT_GAP * s).round() + b.width + (CHIP_PAD * s).round() * 2.0,
                    None if callout.state != CalloutState::Calm => (TEXT_GAP * s).round() + (CALLOUT_EMBLEM * s).round(),
                    None => 0.0,
                };
                let top_w = eyebrow_w + badge_w;
                let title_w = callout.title.as_ref().map_or(0.0, |t| t.width);
                let text_w = callout.text.as_ref().map_or(0.0, |t| t.width);
                (inset * 2.0 + bar_off + right_pad + top_w.max(title_w).max(text_w)).max((MIN_WIDTH * s).round())
            }
            Block::Bars(bars) => {
                let col_gap = (BAR_COL_GAP * s).round();
                let label_w = bars.rows.iter().map(|row| row.label.width).fold(0.0, f32::max);
                let detail_w = bars.rows.iter().filter_map(|row| row.detail.as_ref().map(|d| d.line.width)).fold(0.0, f32::max);
                let value_w = bars.rows.iter().map(|row| row.value.line.width).fold(0.0, f32::max);
                let heading_w = bars.heading.as_ref().map_or(0.0, |heading| heading.width);
                let detail_part = if detail_w > 0.0 { detail_w + col_gap } else { 0.0 };
                (pad * 2.0 + (label_w + detail_part + col_gap + value_w).max(heading_w)).max((MIN_WIDTH * s).round())
            }
            Block::Strip(strip) => {
                let header = match (&strip.label, &strip.value) {
                    (Some(l), Some(v)) => l.width + (BAR_COL_GAP * s).round() + v.width,
                    (Some(l), None) => l.width,
                    (None, Some(v)) => v.width,
                    (None, None) => 0.0,
                };
                let footer = match (&strip.start, &strip.end) {
                    (Some(a), Some(b)) => a.width + (BAR_COL_GAP * s).round() + b.width,
                    (Some(a), None) => a.width,
                    (None, Some(b)) => b.width,
                    (None, None) => 0.0,
                };
                (pad * 2.0 + header.max(footer)).max((STRIP_MIN_WIDTH * s).round())
            }
            Block::Tiles(tiles) => {
                let columns = tile_columns(tiles.len()) as f32;
                let note = |tile: &PlannedTile| tile.note.as_ref().map_or(0.0, |note| note.line.width);
                let column = tiles.iter().map(|t| t.label.width.max(t.value.line.width).max(note(t))).fold(0.0, f32::max);
                let inner = column + (TILE_PAD * s).round() * 2.0;
                (INSET * s).round() * 2.0 + inner * columns + (TILE_GAP * s).round() * (columns - 1.0)
            }
            Block::Notes(..) => (NOTES_WIDTH * s).round(),
            Block::Meters(meters) => {
                let widest = |pick: fn(&PlannedMeter) -> f32| meters.iter().map(pick).fold(0.0, f32::max);
                let gap = (METER_GAP * s).round();
                let note_w = widest(|m| m.note.line.width);
                let note_gap = if note_w > 0.0 { gap } else { 0.0 };
                pad * 2.0
                    + widest(|m| m.label.width)
                    + widest(|m| m.value.line.width)
                    + note_w
                    + gap * 2.0
                    + note_gap
                    + (METER_MIN_BAR * s).round()
            }
            Block::Switches(switches) => {
                let label_w = switches.iter().map(|switch| switch.label.width).fold(0.0, f32::max);
                pad * 2.0 + label_w + ((GUTTER + SWITCH_W) * s).round()
            }
            Block::Compose(_) => (COMPOSE_WIDTH * s).round(),
            Block::Player(player) => {
                let eq_extra = if (player.player.playing || player.player.call) && !self.quiet {
                    EQ_BARS as f32 * (EQ_BAR_W * s).round() + (EQ_BARS - 1) as f32 * (EQ_BAR_GAP * s).round() + (TEXT_GAP * s).round()
                } else {
                    0.0
                };
                let text = (player.title.width + eq_extra).max(player.artist.width);
                let wide = pad * 2.0 + (ART * s).round() + (ART_GAP * s).round() + text;
                wide.max((PLAYER_WIDTH * s).round())
            }
            Block::Sample(sample) => {
                let frame_inset = (SAMPLE_INSET * s).round();
                let pill_pad = (SAMPLE_BADGE_PAD * s).round();
                let text_gap = (TEXT_GAP * s).round();
                let heading_w = sample.heading.as_ref().map_or(0.0, |h| h.width);
                let badge_w = sample.badge.as_ref().map_or(0.0, |b| b.width + pill_pad * 2.0);
                let eyebrow_gap = if heading_w > 0.0 && badge_w > 0.0 { text_gap } else { 0.0 };
                let eyebrow_w = pad * 2.0 + heading_w + eyebrow_gap + badge_w;
                let title_w = sample.title.as_ref().map_or(0.0, |t| t.width);
                let detail_w = sample.detail.as_ref().map_or(0.0, |d| d.width);
                let head_gap = if title_w > 0.0 && detail_w > 0.0 { text_gap } else { 0.0 };
                let mini_head_w = frame_inset * 2.0 + pad * 2.0 + title_w + head_gap + detail_w;
                let nested_w = frame_inset * 2.0 + sample.blocks.iter().map(|b| self.natural(b)).fold(0.0, f32::max);
                let caption_w = sample.caption.as_ref().map_or(0.0, |c| pad * 2.0 + c.width);
                eyebrow_w.max(mini_head_w).max(nested_w).max(caption_w)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn player(
        &self,
        sheet: &ContainerVisual,
        planned: PlannedPlayer,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        buttons: &mut Vec<Button>,
        clock: &mut Option<Clock>,
        volume_knob: &mut Option<ShapeVisual>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let line_h = self.painter.line_height();
        let player = &planned.player;
        let key = |action: &str| format!("{}|{action}", player.owner);
        let art = (ART * s).round();
        let mut y = top + (SPACE * s).round();
        match &planned.art {
            Some(line) => self.put(sheet, line, pad, y)?,
            None => {
                self.plate(sheet, Vector2::new(pad, y), Vector2::new(art, art), (ART_RADIUS * s).round(), p.well, Some(p.well_edge))?;
                let symbol = match player.call {
                    true => Symbol::Mic,
                    false => Symbol::Music,
                };
                let glyph = self.painter.symbol(symbol, (ART_GLYPH * s).round(), p.ink3)?;
                self.put(sheet, &glyph, pad + ((art - glyph.width) / 2.0).round(), y + ((art - glyph.height) / 2.0).round())?;
            }
        }
        let text_left = pad + art + (ART_GAP * s).round();
        let text_gap = (2.0 * s).round();
        let text_h = planned.title.height + text_gap + planned.artist.height;
        let text_top = y + ((art - text_h) / 2.0).round();
        self.put(sheet, &planned.title, text_left, text_top)?;
        self.put(sheet, &planned.artist, text_left, text_top + planned.title.height + text_gap)?;
        if (player.playing || player.call) && !self.quiet {
            let eq_w = EQ_BARS as f32 * (EQ_BAR_W * s).round() + (EQ_BARS - 1) as f32 * (EQ_BAR_GAP * s).round();
            let eq_h = (EQ_BAR_H * s).round();
            self.eq_bars(sheet, Vector2::new(width - pad - eq_w, text_top + ((line_h - eq_h) / 2.0).round()))?;
        }
        y += art;

        let bar = (BAR * s).round().max(2.0);
        let reach = (BAR_REACH * s).round();
        let span = width - pad * 2.0;
        if let (Some(timeline), Some(length)) = (player.timeline, &planned.length) {
            y += (SEEK_GAP * s).round();
            self.progress(sheet, Vector2::new(pad, y), Vector2::new(span, bar), timeline, player.playing)?;
            if player.seek {
                let hit = Some(Hit::Slide(key("seek"), 0.0));
                spots.push(Spot { left: pad, top: y - reach, width: span, height: bar + reach * 2.0, radius: 0.0, hit });
            }
            y += bar + (TIME_GAP * s).round();
            let holder = self.comp.CreateContainerVisual()?;
            sheet.Children()?.InsertAtTop(&holder)?;
            let text = elapsed(timeline.at(Instant::now(), player.playing));
            self.draw_elapsed(&holder, &text, pad, y)?;
            self.put(sheet, length, width - pad - length.width, y)?;
            *clock = Some(Clock { timeline, playing: player.playing, text, left: pad, top: y, holder });
            y += (TIME_H * s).ceil();
        }

        if player.call {
            return self.volume_row(sheet, &planned, y, width, spots, volume_knob);
        }
        y += (KEYS_GAP * s).round();
        let key_size = (KEY * s).round();
        let play_size = (PLAY * s).round();
        let space = (KEY_SPACE * s).round();
        let mut x = ((width - key_size * 2.0 - play_size - space * 2.0) / 2.0).round();
        let keys = [("back", player.back, key_size), ("toggle", player.toggle, play_size), ("forward", player.forward, key_size)];
        for ((action, enabled, size), glyph) in keys.into_iter().zip(&planned.keys) {
            let primary = action == "toggle";
            let at = Vector2::new(x, y + ((play_size - size) / 2.0).round());
            let edge = match primary {
                true => None,
                false => Some(p.hair),
            };
            let (visual, brush) = self.plate(sheet, at, Vector2::new(size, size), size / 2.0, fill(p.light, primary, false), edge)?;
            self.put(&visual.cast()?, glyph, ((size - glyph.width) / 2.0).round(), ((size - glyph.height) / 2.0).round())?;
            x += size + space;
            if !enabled {
                visual.SetOpacity(DIM)?;
                continue;
            }
            buttons.push(Button {
                left: at.X,
                top: at.Y,
                width: size,
                height: size,
                hit: Hit::Press(key(action)),
                primary,
                on: false,
                held: false,
                brush,
                visual,
                springing: None,
            });
        }
        y += play_size;
        self.volume_row(sheet, &planned, y, width, spots, volume_knob)
    }

    fn volume_row(
        &self,
        sheet: &ContainerVisual,
        planned: &PlannedPlayer,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        volume_knob: &mut Option<ShapeVisual>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let player = &planned.player;
        let key = |action: &str| format!("{}|{action}", player.owner);
        let bar = (BAR * s).round().max(2.0);
        let mut y = top;
        let Some(volume) = player.volume else {
            return Ok(y);
        };
        y += (VOLUME_GAP * s).round();
        let row = (VOLUME_ROW * s).round();
        let speaker = (SPEAKER * s).round();
        let speaker_left = pad - ((speaker - planned.speaker.width) / 2.0).round();
        let mid = y + row / 2.0;
        self.put(sheet, &planned.speaker, pad, (mid - planned.speaker.height / 2.0).round())?;
        let hit = Some(Hit::Press(key("mute")));
        spots.push(Spot {
            left: speaker_left,
            top: (mid - speaker / 2.0).round(),
            width: speaker,
            height: speaker,
            radius: speaker / 2.0,
            hit,
        });
        let gap = (METER_GAP * s).round();
        let bar_left = pad + planned.speaker.width + gap;
        let bar_w = (width - pad - planned.level_room - gap - bar_left).max(bar * 2.0);
        let bar_top = (mid - bar / 2.0).round();
        self.plate(sheet, Vector2::new(bar_left, bar_top), Vector2::new(bar_w, bar), bar / 2.0, p.bar_track, None)?;
        let mut level = sheet.clone();
        if player.muted {
            level = self.comp.CreateContainerVisual()?;
            level.SetOpacity(DIM)?;
            sheet.Children()?.InsertAtTop(&level)?;
        }
        let knob = (KNOB * s).round();
        let filled = (bar_w * volume.clamp(0.0, 1.0)).round();
        if filled > 0.0 {
            self.plate(&level, Vector2::new(bar_left, bar_top), Vector2::new(filled.max(bar), bar), bar / 2.0, p.bar_fill, None)?;
        }
        let knob_left = (bar_left + filled - knob / 2.0).clamp(bar_left - knob / 2.0, bar_left + bar_w - knob / 2.0);
        let (knob_visual, _) = self.plate(
            &level,
            Vector2::new(knob_left, (mid - knob / 2.0).round()),
            Vector2::new(knob, knob),
            knob / 2.0,
            p.bar_fill,
            Some(p.hair),
        )?;
        if self.held.as_ref().is_some_and(|h| h.key.ends_with("|volume")) {
            knob_visual.SetScale(Vector3::new(KNOB_PRESS, KNOB_PRESS, 1.0))?;
        }
        *volume_knob = Some(knob_visual);
        let hit = Some(Hit::Slide(key("volume"), 0.0));
        spots.push(Spot { left: bar_left, top: y, width: bar_w, height: row, radius: 0.0, hit });
        if let Some(line) = &planned.level {
            self.put(sheet, line, width - pad - line.width, (mid - line.height / 2.0).round())?;
        }
        Ok(y + row)
    }

    fn progress(&self, sheet: &ContainerVisual, at: Vector2, size: Vector2, timeline: Timeline, playing: bool) -> Result<()> {
        let p = self.palette;
        self.plate(sheet, at, size, size.Y / 2.0, p.bar_track, None)?;
        let (fill, _) = self.plate(sheet, at, size, size.Y / 2.0, p.bar_fill, None)?;
        let now = Instant::now();
        let done = timeline.at(now, playing);
        let length = timeline.length.as_secs_f32().max(0.001);
        let clip = self.comp.CreateInsetClip()?;
        clip.SetRightInset(size.X * (1.0 - done.as_secs_f32() / length).clamp(0.0, 1.0))?;
        fill.SetClip(&clip)?;
        let left = timeline.length.saturating_sub(done).as_millis().min(LONGEST_RUN_MS);
        if !playing || left == 0 {
            return Ok(());
        }
        let run = self.comp.CreateScalarKeyFrameAnimation()?;
        run.InsertKeyFrameWithEasingFunction(1.0, 0.0, &self.comp.CreateLinearEasingFunction()?)?;
        run.SetDuration(ms(left as u32))?;
        clip.StartAnimation(h!("RightInset"), &run)
    }

    #[allow(clippy::too_many_arguments)]
    fn hero(
        &self,
        body: &ContainerVisual,
        hero: PlannedHero,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        counters: &mut Vec<Counter>,
        sparks: &mut Vec<(String, Vec<f32>)>,
        roll_active: &Arc<AtomicBool>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let pad_y = (HERO_PAD_Y * s).round();
        let note_gap = hero.note.as_ref().map_or(0.0, |_| (HERO_NOTE_GAP * s).round());
        let val_h = hero.value.line.height;
        let left_h = val_h + hero.note.as_ref().map_or(0.0, |note| note_gap + note.line.height);
        let chip_h = (HERO_CHIP_H * s).round();
        let badge_h = hero.badge.as_ref().map_or(0.0, |_| chip_h);
        let spark_h = match &hero.curve {
            Some(curve) => curve.height,
            None if !hero.fractions.is_empty() => (SPARK_H * s).round(),
            None => 0.0,
        };
        let right_gap = if badge_h > 0.0 && spark_h > 0.0 { (BAR_TRACK_GAP * s).round() * 2.0 } else { 0.0 };
        let right_h = badge_h + right_gap + spark_h;
        let block_h = left_h.max(right_h);

        let inner_top = top + pad_y;
        let left_y = inner_top + ((block_h - left_h) / 2.0).round();
        self.figure(body, hero.value, Vector2::new(pad, left_y), counters, roll_active)?;
        if let Some(note) = hero.note {
            self.figure(body, note, Vector2::new(pad, left_y + val_h + note_gap), counters, roll_active)?;
        }

        let (_, badge_bg, bar_fill) = accent_colors(hero.accent, &p);
        let right_y = inner_top + ((block_h - right_h) / 2.0).round();
        if let Some(badge) = &hero.badge {
            let chip_pad = (HERO_CHIP_PAD * s).round();
            let chip_w = badge.width + chip_pad * 2.0;
            let left = width - pad - chip_w;
            self.plate(body, Vector2::new(left, right_y), Vector2::new(chip_w, chip_h), chip_h / 2.0, badge_bg, None)?;
            self.put(body, badge, left + chip_pad, right_y + ((chip_h - badge.height) / 2.0).round())?;
        }

        if let Some(curve) = &hero.curve {
            let curve_left = width - pad - curve.width;
            let curve_top = right_y + badge_h + right_gap;
            self.put(body, curve, curve_left, curve_top)?;
        } else if !hero.fractions.is_empty() {
            let n = hero.fractions.len();
            let bar_w = spark_bar_w(n, s);
            let gap = (SPARK_GAP * s).round();
            let min_h = (SPARK_MIN_H * s).round();
            let radius = (SPARK_RADIUS * s).round().min(bar_w / 2.0);
            let total_w = n as f32 * bar_w + n.saturating_sub(1) as f32 * gap;
            let spark_left = width - pad - total_w;
            let spark_bottom = right_y + badge_h + right_gap + spark_h;
            let past = Color { A: (bar_fill.A as f32 * SPARK_PAST).round() as u8, ..bar_fill };
            let prev = if self.open { self.sparks.iter().find(|(key, _)| *key == hero.key).map(|(_, f)| f.as_slice()) } else { None };
            for (i, &frac) in hero.fractions.iter().enumerate() {
                let h = (min_h + (spark_h - min_h) * frac.clamp(0.0, 1.0)).round();
                let x = spark_left + i as f32 * (bar_w + gap);
                let fill = if i + 1 == n { bar_fill } else { past };
                let (bar, _) = self.plate(body, Vector2::new(x, spark_bottom - h), Vector2::new(bar_w, h), radius, fill, None)?;
                if let Some(old_h) = prev.and_then(|list| (list.len() == n).then(|| list[i])) {
                    let old_px = (min_h + (spark_h - min_h) * old_h.clamp(0.0, 1.0)).round();
                    if (old_px - h).abs() >= 0.5 {
                        self.grow_vertical(&bar, old_px, h, spark_bottom)?;
                    }
                }
            }
            sparks.push((hero.key.clone(), hero.fractions));
        }

        if hero.clickable {
            let hit_pad = (SPACE * s / 2.0).round();
            spots.push(Spot {
                left: inset,
                top: top - hit_pad,
                width: width - inset * 2.0,
                height: block_h + pad_y * 2.0 + hit_pad * 2.0,
                radius: (ROW_RADIUS * s).round(),
                hit: Some(Hit::Open(hero.key)),
            });
        }
        Ok(top + block_h + pad_y * 2.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn bars(
        &self,
        body: &ContainerVisual,
        bars: PlannedBarList,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        counters: &mut Vec<Counter>,
        roll_active: &Arc<AtomicBool>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let col_gap = (BAR_COL_GAP * s).round();
        let row_gap = (BAR_ROW_GAP * s).round();
        let bar_h = (BAR_TRACK_H * s).round();
        let track_gap = (BAR_TRACK_GAP * s).round();
        let line_h = self.painter.line_height();
        let (_, _, bar_fill) = accent_colors(bars.accent, &p);
        let mut y = top;
        if let Some(heading) = &bars.heading {
            self.put(body, heading, pad, y)?;
            y += heading.height + (BAR_HEADING_GAP * s).round();
        }
        let value_w = bars.rows.iter().map(|row| row.value.line.width).fold(0.0, f32::max);
        let span = (width - pad * 2.0).max(bar_h * 2.0);
        let count = bars.rows.len();
        for (idx, row) in bars.rows.into_iter().enumerate() {
            let row_start = y;
            self.put(body, &row.label, pad, y)?;
            let val_x = width - pad - row.value.line.width;
            let val_y = y + ((line_h - row.value.line.height) / 2.0).round();
            let used = row.fill;
            let val_key = row.value.key.clone();
            self.figure(body, row.value, Vector2::new(val_x, val_y), counters, roll_active)?;
            if let Some(detail) = row.detail {
                let det_x = width - pad - value_w - col_gap - detail.line.width;
                let det_y = y + ((line_h - detail.line.height) / 2.0).round();
                self.figure(body, detail, Vector2::new(det_x, det_y), counters, roll_active)?;
            }
            y += line_h;
            if let Some(used) = used {
                let clamped = used.clamp(0.0, 1.0);
                y += track_gap;
                self.plate(body, Vector2::new(pad, y), Vector2::new(span, bar_h), bar_h / 2.0, p.bar_track, None)?;
                if clamped > 0.0 {
                    let target_w = (span * clamped).max(bar_h);
                    let (bar, _) = self.plate(body, Vector2::new(pad, y), Vector2::new(target_w, bar_h), bar_h / 2.0, bar_fill, None)?;
                    let before = self.shown(&val_key).and_then(|old| old.used).map(|old| old.clamp(0.0, 1.0));
                    if let Some(before) = before.filter(|before| *before != clamped) {
                        self.grow(&bar, (span * before).max(bar_h), target_w)?;
                    }
                }
                y += bar_h;
            }
            if row.clickable {
                let hit_pad = (BAR_ROW_GAP * s / 2.0).round();
                spots.push(Spot {
                    left: inset,
                    top: row_start - hit_pad,
                    width: width - inset * 2.0,
                    height: y - row_start + hit_pad * 2.0,
                    radius: (ROW_RADIUS * s).round(),
                    hit: Some(Hit::Open(row.key)),
                });
            }
            if idx + 1 < count {
                y += row_gap;
            }
        }
        Ok(y)
    }

    fn rows(
        &self,
        sheet: &ContainerVisual,
        rows: Vec<Planned>,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        buttons: &mut Vec<Button>,
    ) -> Result<f32> {
        let s = self.scale;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let line_h = self.painter.line_height();
        let row_h = (ROW * s).round();
        let sub_h = (SUB * s).round();
        let sub_gap = (SUB_GAP * s).round();
        let row_radius = (ROW_RADIUS * s).round();
        let text_left = pad + ((DOT_SLOT + TEXT_GAP) * s).round();
        let mut y = top;
        for row in rows {
            let start = y;
            let height = if row.sub.is_some() { row_h + sub_h } else { row_h };
            let line_y = row_line_y(start, height, line_h, row.sub.as_ref().map(|_| sub_gap));
            self.put(sheet, &row.left, pad, line_y)?;
            if let Some(right) = &row.right {
                if row.right_pill {
                    let chip_h = (ROW_CHIP_H * s).round();
                    let chip_pad = (ROW_CHIP_PAD * s).round();
                    let pill_w = right.width + chip_pad * 2.0;
                    let pill_x = width - pad - pill_w;
                    let pill_y = (line_y + (line_h - chip_h) / 2.0).round();
                    self.plate(sheet, Vector2::new(pill_x, pill_y), Vector2::new(pill_w, chip_h), chip_h / 2.0, self.palette.chip, None)?;
                    self.put(sheet, right, pill_x + chip_pad, pill_y + ((chip_h - right.height) / 2.0).round())?;
                } else {
                    self.put(sheet, right, width - pad - right.width, (line_y + (line_h - right.height) / 2.0).round())?;
                }
            }
            match (row.dot, &row.badge) {
                (Some((_, breathe)), Some(badge)) => self.badge(sheet, badge, pad + row.left.slot_x, line_y, breathe)?,
                (Some((tone, breathe)), None) => self.dot(sheet, pad + row.left.slot_x, line_y + line_h / 2.0, tone, breathe)?,
                _ => {}
            }
            if let Some(sub) = &row.sub {
                let sub_y = line_y + line_h + sub_gap;
                if row.busy {
                    self.shimmer(sheet, sub, text_left, sub_y, self.palette.ink3, self.palette.ink)?;
                } else {
                    self.put(sheet, sub, text_left, sub_y)?;
                }
            }
            y += height;
            if let (Some(ask), Some(key)) = (&row.ask, &row.key) {
                let lift = (ASK_LIFT * s).round();
                y = self.ask(sheet, ask, key, (text_left, width - pad), y - lift, buttons)? + (ASK_FOOT * s).round();
            }
            spots.push(Spot {
                left: inset,
                top: start,
                width: width - inset * 2.0,
                height: y - start,
                radius: row_radius,
                hit: row.key.map(Hit::Open),
            });
        }
        Ok(y)
    }

    fn tiles(&self, sheet: &ContainerVisual, tiles: Vec<PlannedTile>, top: f32, width: f32, state: &mut RenderState<'_>) -> Result<f32> {
        let s = self.scale;
        let inset = (INSET * s).round();
        let gap = (TILE_GAP * s).round();
        let tile_pad = (TILE_PAD * s).round();
        let columns = tile_columns(tiles.len());
        let column = ((width - inset * 2.0 - gap * (columns as f32 - 1.0)) / columns as f32).floor();
        let small = (TILE_SMALL * s).ceil();
        let big = (TILE_BIG * s).ceil();
        let line_gap = (TILE_LINE_GAP * s).round();
        let height = small * 2.0 + big + line_gap * 2.0 + tile_pad * 2.0;
        let mut y = top;
        for (at, tile) in tiles.into_iter().enumerate() {
            let col = at % columns;
            if at > 0 && col == 0 {
                y += height + gap;
            }
            let left = inset + (column + gap) * col as f32;
            let (well, edge) = match tile.dot {
                Some((tone, _)) => (tinted(tone, TILE_TINT), tinted(tone, TILE_TINT_EDGE)),
                None => (self.palette.well, self.palette.well_edge),
            };
            self.plate(sheet, Vector2::new(left, y), Vector2::new(column, height), (TILE_RADIUS * s).round(), well, Some(edge))?;
            let x = left + tile_pad;
            self.put(sheet, &tile.label, x, y + tile_pad)?;
            if let Some((tone, breathe)) = tile.dot {
                let slot = DOT_SLOT * s;
                let dot = (DOT * s / 2.0).round() * 2.0;
                let at = left + column - tile_pad - dot - (slot - dot) / 2.0;
                self.dot(sheet, at, y + tile_pad + tile.label.height / 2.0, tone, breathe)?;
            }
            self.figure(sheet, tile.value, Vector2::new(x, y + tile_pad + small + line_gap), state.counters, state.roll_active)?;
            if let Some(note) = tile.note {
                self.figure(sheet, note, Vector2::new(x, y + tile_pad + small + big + line_gap * 2.0), state.counters, state.roll_active)?;
            }
            if tile.clickable {
                state.spots.push(Spot {
                    left,
                    top: y,
                    width: column,
                    height,
                    radius: (TILE_RADIUS * s).round(),
                    hit: Some(Hit::Open(tile.key)),
                });
            }
        }
        Ok(y + height)
    }

    fn strip(&self, body: &ContainerVisual, strip: PlannedStrip, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let mut y = top;
        let header_h = [strip.label.as_ref(), strip.value.as_ref()].into_iter().flatten().map(|l| l.height).fold(0.0f32, f32::max);
        if header_h > 0.0 {
            if let Some(label) = &strip.label {
                self.put(body, label, pad, y + ((header_h - label.height) / 2.0).round())?;
            }
            if let Some(value) = &strip.value {
                self.put(body, value, width - pad - value.width, y + ((header_h - value.height) / 2.0).round())?;
            }
            y += header_h + (STRIP_ROW_GAP * s).round();
        }
        let n = strip.cells.len();
        if n > 0 {
            let span = (width - pad * 2.0).max(8.0);
            let raw_gap = if n > 16 { STRIP_TIGHT_GAP } else { STRIP_GAP };
            let gap = (raw_gap * s).round().max(1.0);
            let cell_w = ((span - gap * n.saturating_sub(1) as f32) / n as f32).max(2.0);
            let cell_h = (STRIP_BAR_H * s).round();
            let radius = (STRIP_RADIUS * s).round().min(cell_w / 2.0);
            let (_, _, bar_fill) = accent_colors(strip.accent, &p);
            for (i, cell) in strip.cells.iter().enumerate() {
                let x = pad + i as f32 * (cell_w + gap);
                let fill = match cell {
                    Cell::Empty => p.bar_track,
                    Cell::Level(v) if *v <= 0.0 => p.bar_track,
                    Cell::Level(v) => {
                        let scale = 0.24 + 0.76 * v.clamp(0.0, 1.0);
                        let alpha = ((bar_fill.A as f32) * scale).round().clamp(1.0, 255.0) as u8;
                        Color { A: alpha, ..bar_fill }
                    }
                    Cell::Tone(Tone::Calm) => bar_fill,
                    Cell::Tone(Tone::Success) => color(GREEN),
                    Cell::Tone(Tone::Attention) => color(p.amber),
                    Cell::Tone(Tone::Alert) => color(LIMIT_RED),
                };
                self.plate(body, Vector2::new(x, y), Vector2::new(cell_w, cell_h), radius, fill, None)?;
            }
            y += cell_h;
        }
        let footer_h = [strip.start.as_ref(), strip.end.as_ref()].into_iter().flatten().map(|l| l.height).fold(0.0f32, f32::max);
        if footer_h > 0.0 {
            y += (BAR_TRACK_GAP * s).round();
            if let Some(start) = &strip.start {
                self.put(body, start, pad, y)?;
            }
            if let Some(end) = &strip.end {
                self.put(body, end, width - pad - end.width, y)?;
            }
            y += footer_h;
        }
        if strip.clickable {
            let hit_pad = (SPACE * s / 2.0).round();
            spots.push(Spot {
                left: inset,
                top: top - hit_pad,
                width: width - inset * 2.0,
                height: (y - top) + hit_pad * 2.0,
                radius: (ROW_RADIUS * s).round(),
                hit: Some(Hit::Open(strip.key)),
            });
        }
        Ok(y)
    }

    fn switches(&self, sheet: &ContainerVisual, switches: Vec<PlannedSwitch>, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let row = (SWITCH_ROW * s).round();
        let size = Vector2::new((SWITCH_W * s).round(), (SWITCH_H * s).round());
        let mut y = top;
        for switch in switches {
            self.put(sheet, &switch.label, pad, (y + (row - switch.label.height) / 2.0).round())?;
            self.switch(sheet, &switch, Vector2::new(width - pad - size.X, (y + (row - size.Y) / 2.0).round()), size)?;
            let radius = (ROW_RADIUS * s).round();
            spots.push(Spot { left: inset, top: y, width: width - inset * 2.0, height: row, radius, hit: Some(Hit::Press(switch.key)) });
            y += row;
        }
        Ok(y)
    }

    fn switch(&self, sheet: &ContainerVisual, switch: &PlannedSwitch, at: Vector2, size: Vector2) -> Result<()> {
        let p = self.palette;
        let (track, edge) = match switch.on {
            true => (p.switch_on, None),
            false => (p.switch_off, Some(p.well_edge)),
        };
        self.plate(sheet, at, size, size.Y / 2.0, track, edge)?;
        let thumb = (THUMB * self.scale).round();
        let inset = ((size.Y - thumb) / 2.0).round();
        let left = |on: bool| match on {
            true => at.X + size.X - inset - thumb,
            false => at.X + inset,
        };
        let tone = match switch.on {
            true => p.thumb_on,
            false => p.thumb_off,
        };
        let (knob, _) =
            self.plate(sheet, Vector2::new(left(switch.on), at.Y + inset), Vector2::new(thumb, thumb), thumb / 2.0, tone, None)?;
        if self.was_on(&switch.key) != Some(!switch.on) {
            return Ok(());
        }
        knob.SetOffset(Vector3::new(left(!switch.on).round(), (at.Y + inset).round(), 0.0))?;
        let target: CompositionObject = knob.cast()?;
        self.motion.spring(&target, h!("Offset.X"), left(switch.on).round(), 0.30, 0.68)?;
        self.motion.spring_kicked(&target, h!("Scale.X"), 1.0, 0.26, 0.58, 2.8)?;
        self.motion.spring_kicked(&target, h!("Scale.Y"), 1.0, 0.30, 0.56, -1.4)
    }

    fn was_on(&self, key: &str) -> Option<bool> {
        if !self.open {
            return None;
        }
        self.content.as_ref()?.sections.iter().find_map(|section| match section {
            Section::Switches(switches) => switches.iter().find(|switch| switch.key == key).map(|switch| switch.on),
            _ => None,
        })
    }

    fn meters(
        &self,
        sheet: &ContainerVisual,
        meters: Vec<PlannedMeter>,
        top: f32,
        width: f32,
        counters: &mut Vec<Counter>,
        roll_active: &Arc<AtomicBool>,
    ) -> Result<f32> {
        let s = self.scale;
        let pad = (PAD * s).round();
        let gap = (METER_GAP * s).round();
        let row_h = (METER_ROW * s).round();
        let bar_h = (METER_BAR * s).round();
        let widest = |pick: fn(&PlannedMeter) -> f32| meters.iter().map(pick).fold(0.0, f32::max);
        let label_w = widest(|m| m.label.width);
        let value_w = widest(|m| m.value.line.width);
        let note_w = widest(|m| m.note.line.width);
        let note_gap = if note_w > 0.0 { gap } else { 0.0 };
        let bar_left = pad + label_w + gap;
        let bar_w = (width - pad * 2.0 - label_w - value_w - note_w - gap * 2.0 - note_gap).max(bar_h * 2.0);
        let mut y = top + (SPACE * s).round();
        for meter in meters {
            let middle = |line: &draw::Line| (y + (row_h - line.height) / 2.0).round();
            self.put(sheet, &meter.label, pad, middle(&meter.label))?;
            let bar_top = (y + (row_h - bar_h) / 2.0).round();
            self.plate(sheet, Vector2::new(bar_left, bar_top), Vector2::new(bar_w, bar_h), bar_h / 2.0, self.palette.bar_track, None)?;
            let used = meter.used.clamp(0.0, 1.0);
            let old = self.shown(&meter.value.key);
            let old_used = old.and_then(|o| o.used).map(|v| v.clamp(0.0, 1.0));
            let old_pending = old.and_then(|o| o.pending).map(|v| v.clamp(0.0, 1.0));
            let used_span = if used > 0.0 { (bar_w * used).max(bar_h) } else { 0.0 };
            if let Some(pending) = meter.pending.filter(|&p| p > 0.0 && used < 1.0) {
                let p = pending.clamp(0.0, 1.0 - used);
                let total_span = (bar_w * (used + p)).min(bar_w).max(used_span);
                let soft = Color { A: (self.palette.bar_fill.A as f32 * 0.42).round() as u8, ..self.palette.bar_fill };
                let (pbar, _) =
                    self.plate(sheet, Vector2::new(bar_left, bar_top), Vector2::new(total_span, bar_h), bar_h / 2.0, soft, None)?;
                if let Some((bu, bp)) = old_used.zip(old_pending) {
                    let prev_total = (bar_w * (bu + bp).min(1.0)).max(if bu > 0.0 { (bar_w * bu).max(bar_h) } else { 0.0 });
                    if (prev_total - total_span).abs() >= 0.5 {
                        self.grow(&pbar, prev_total.max(bar_h), total_span)?;
                    }
                }
            }
            if used > 0.0 {
                let fill = match used >= METER_WARN {
                    true => color(LIMIT_RED),
                    false => self.palette.bar_fill,
                };
                let (bar, _) =
                    self.plate(sheet, Vector2::new(bar_left, bar_top), Vector2::new(used_span, bar_h), bar_h / 2.0, fill, None)?;
                if let Some(before) = old_used.filter(|before| *before != used) {
                    self.grow(&bar, (bar_w * before).max(bar_h), used_span)?;
                }
            }
            let value_right = bar_left + bar_w + gap + value_w;
            let value_at = Vector2::new(value_right - meter.value.line.width, middle(&meter.value.line));
            let note_at = Vector2::new(width - pad - meter.note.line.width, middle(&meter.note.line));
            self.figure(sheet, meter.value, value_at, counters, roll_active)?;
            if !meter.note.text.is_empty() {
                self.figure(sheet, meter.note, note_at, counters, roll_active)?;
            }
            y += row_h;
        }
        Ok(y)
    }

    fn eq_bars(&self, sheet: &ContainerVisual, at: Vector2) -> Result<()> {
        let s = self.scale;
        let bar_w = (EQ_BAR_W * s).round().max(1.0);
        let gap = (EQ_BAR_GAP * s).round().max(1.0);
        let bar_h = (EQ_BAR_H * s).round();
        let brush = self.comp.CreateColorBrushWithColor(color(self.palette.ink2))?;
        let periods = [560u32, 720, 480, 640, 520];
        let delays = [0u32, 110, 40, 170, 90];
        for i in 0..EQ_BARS {
            let x = at.X + i as f32 * (bar_w + gap);
            let rect = self.comp.CreateRoundedRectangleGeometry()?;
            rect.SetSize(Vector2::new(bar_w, bar_h))?;
            rect.SetCornerRadius(Vector2::new(bar_w / 2.0, bar_w / 2.0))?;
            let shape = self.comp.CreateSpriteShapeWithGeometry(&rect)?;
            shape.SetFillBrush(&brush)?;
            let visual = self.comp.CreateShapeVisual()?;
            visual.SetSize(Vector2::new(bar_w, bar_h))?;
            visual.SetOffset(Vector3::new(x, at.Y, 0.0))?;
            visual.SetCenterPoint(Vector3::new(bar_w / 2.0, bar_h, 0.0))?;
            visual.Shapes()?.Append(&shape)?;
            sheet.Children()?.InsertAtTop(&visual)?;

            let anim = self.comp.CreateVector3KeyFrameAnimation()?;
            anim.InsertKeyFrame(0.0, Vector3::new(1.0, 0.3, 1.0))?;
            anim.InsertKeyFrameWithEasingFunction(0.5, Vector3::new(1.0, 1.0, 1.0), &self.motion.ease)?;
            anim.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.0, 0.3, 1.0), &self.motion.ease)?;
            anim.SetDuration(ms(periods[i]))?;
            anim.SetDelayTime(ms(delays[i]))?;
            anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            visual.StartAnimation(h!("Scale"), &anim)?;
        }
        Ok(())
    }

    fn phases(&self, body: &ContainerVisual, phases: PlannedPhases, top: f32, width: f32, state: &mut RenderState<'_>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let line_h = self.painter.line_height();
        let mut y = top;
        let done = phases.current >= phases.steps;

        let mut label_x = pad;
        if done {
            let icon_d = (CHECKLIST_ICON * s).round();
            let check = self.painter.check_circle(color_to_rgba(color(GREEN)), INK, icon_d, false)?;
            self.put(body, &check, label_x, y + ((line_h - icon_d) / 2.0).round())?;
            label_x += icon_d + (TEXT_GAP * s).round();
        }
        if !done && !self.quiet {
            let peak = if p.light { p.ink } else { Rgba(1.0, 1.0, 1.0, 1.0) };
            let base = if p.light { p.ink2 } else { Rgba(p.ink.0, p.ink.1, p.ink.2, p.ink.3 * 0.7) };
            self.shimmer(body, &phases.label, label_x, y, base, peak)?;
        } else {
            self.put(body, &phases.label, label_x, y)?;
        }

        let mut right_x = width - pad;
        if let Some(eta) = &phases.eta {
            right_x -= eta.width;
            self.put(body, eta, right_x, y + ((line_h - eta.height) / 2.0).round())?;
            right_x -= (TEXT_GAP * s).round();
        }
        if let Some(detail) = phases.detail {
            let det_x = right_x - detail.line.width;
            let det_y = y + ((line_h - detail.line.height) / 2.0).round();
            self.figure(body, detail, Vector2::new(det_x, det_y), state.counters, state.roll_active)?;
        }
        y += line_h;

        if !phases.badges.is_empty() || phases.action.is_some() {
            y += (PHASE_ROW_GAP * s).round();
            let badge_d = (PHASE_BADGE_D * s).round();
            let action_h = (PHASE_ACTION_H * s).round();
            let row_h = badge_d.max(if phases.action.is_some() { action_h } else { 0.0 });
            let prev_count = if self.open {
                self.prev_badges.iter().find(|(k, _)| *k == phases.key).map_or(0, |(_, n)| *n)
            } else {
                phases.badges.len()
            };
            let badge_y = y + ((row_h - badge_d) / 2.0).round();
            for (idx, badge) in phases.badges.iter().enumerate() {
                let bx = pad + idx as f32 * (PHASE_BADGE_STEP * s).round();
                self.put(body, &badge.chip, bx, badge_y)?;
                if idx >= prev_count && !self.quiet {
                    self.ripple(body, Vector2::new(bx + badge_d / 2.0, badge_y + badge_d / 2.0), badge_d / 2.0, badge.ripple_color)?;
                }
            }
            if let Some(action) = &phases.action {
                let pill_pad = (PHASE_ACTION_PAD * s).round();
                let pill_w = action.width + pill_pad * 2.0;
                let pill_x = width - pad - pill_w;
                let pill_y = y + ((row_h - action_h) / 2.0).round();
                let (_, pill_bg, _) = accent_colors(phases.accent, &p);
                self.plate(body, Vector2::new(pill_x, pill_y), Vector2::new(pill_w, action_h), action_h / 2.0, pill_bg, Some(p.well_edge))?;
                self.put(body, action, pill_x + pill_pad, pill_y + ((action_h - action.height) / 2.0).round())?;
            }
            y += row_h;
        }
        state.badges.push((phases.key.clone(), phases.badges.len()));

        y += (PHASE_ROW_GAP * s).round();
        let seg_h = (BAR_TRACK_H * s).round().max(2.0);
        let seg_gap = (STRIP_GAP * s).round().max(1.0);
        let span = (width - pad * 2.0).max(8.0);
        let seg_w = ((span - seg_gap * (phases.steps as f32 - 1.0)) / phases.steps as f32).max(4.0);
        let (_, _, accent_fill) = accent_colors(phases.accent, &p);
        let fill_color = if done { color(GREEN) } else { accent_fill };
        let prev =
            if self.open { self.prev_phases.iter().find(|(k, _, _)| *k == phases.key).map(|(_, cur, prog)| (*cur, *prog)) } else { None };
        let seg_frac = |step: u8, cur: u8, prog: f32| -> f32 {
            if step < cur {
                1.0
            } else if step == cur {
                prog.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        for step in 0..phases.steps {
            let sx = pad + step as f32 * (seg_w + seg_gap);
            self.plate(body, Vector2::new(sx, y), Vector2::new(seg_w, seg_h), seg_h / 2.0, p.bar_track, None)?;
            let frac = seg_frac(step, phases.current, phases.progress);
            if frac > 0.0 {
                let target_w = (seg_w * frac).max(seg_h);
                let (bar, _) = self.plate(body, Vector2::new(sx, y), Vector2::new(target_w, seg_h), seg_h / 2.0, fill_color, None)?;
                if !self.quiet {
                    if let Some((prev_cur, prev_prog)) = prev {
                        let old_frac = seg_frac(step, prev_cur, prev_prog);
                        if (old_frac - frac).abs() > 0.002 {
                            let from_w = if old_frac > 0.0 { (seg_w * old_frac).max(seg_h) } else { seg_h * 0.5 };
                            self.grow(&bar, from_w, target_w)?;
                        }
                    }
                }
            }
        }
        state.phases.push((phases.key.clone(), phases.current, phases.progress));
        y += seg_h;

        if phases.clickable {
            let hit_pad = (SPACE * s / 2.0).round();
            state.spots.push(Spot {
                left: inset,
                top: top - hit_pad,
                width: width - inset * 2.0,
                height: (y - top) + hit_pad * 2.0,
                radius: (ROW_RADIUS * s).round(),
                hit: Some(Hit::Open(phases.key)),
            });
        }
        Ok(y)
    }

    fn ripple(&self, parent: &ContainerVisual, center: Vector2, radius: f32, tint: Rgba) -> Result<()> {
        let side = (radius * 2.0).ceil();
        let circle = self.comp.CreateEllipseGeometry()?;
        circle.SetCenter(Vector2::new(radius, radius))?;
        circle.SetRadius(Vector2::new(radius, radius))?;
        let stroke = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
        stroke.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(color(tint))?)?;
        stroke.SetStrokeThickness((1.6 * self.scale).max(1.0))?;
        let visual = self.comp.CreateShapeVisual()?;
        visual.SetSize(Vector2::new(side, side))?;
        visual.SetOffset(Vector3::new((center.X - radius).round(), (center.Y - radius).round(), 0.0))?;
        visual.SetCenterPoint(Vector3::new(radius, radius, 0.0))?;
        visual.SetOpacity(0.65)?;
        visual.Shapes()?.Append(&stroke)?;
        parent.Children()?.InsertAtTop(&visual)?;

        let batch = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
        let scale_anim = self.comp.CreateVector3KeyFrameAnimation()?;
        scale_anim.InsertKeyFrame(0.0, Vector3::new(1.0, 1.0, 1.0))?;
        scale_anim.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(1.48, 1.48, 1.0), &self.motion.ease)?;
        scale_anim.SetDuration(ms(RIPPLE_MS))?;
        visual.StartAnimation(h!("Scale"), &scale_anim)?;
        self.motion.fade(&visual.clone().cast()?, 0.0, RIPPLE_MS, 0)?;
        batch.End()?;
        let parent = parent.clone();
        batch.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
            let _ = parent.Children().and_then(|c| c.Remove(&visual));
            Ok(())
        }))?;
        Ok(())
    }

    fn checklist(&self, body: &ContainerVisual, list: PlannedChecklist, top: f32, width: f32, state: &mut RenderState<'_>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let row_h = (CHECKLIST_ROW_H * s).round();
        let icon_d = (CHECKLIST_ICON * s).round();
        let mut y = top;

        let head_h =
            [list.heading.as_ref(), list.detail.as_ref().map(|d| &d.line)].into_iter().flatten().map(|l| l.height).fold(0.0f32, f32::max);
        if head_h > 0.0 {
            if let Some(heading) = &list.heading {
                self.put(body, heading, pad, y + ((head_h - heading.height) / 2.0).round())?;
            }
            if let Some(detail) = list.detail {
                let det_x = width - pad - detail.line.width;
                let det_y = y + ((head_h - detail.line.height) / 2.0).round();
                self.figure(body, detail, Vector2::new(det_x, det_y), state.counters, state.roll_active)?;
            }
            y += head_h + (BAR_TRACK_GAP * s).round();
        }

        let (accent_ink, _, accent_bar) = accent_colors(list.accent, &p);
        let done_fill = color_to_rgba(accent_bar);
        let text_x = pad + icon_d + (TEXT_GAP * s).round();
        let tag_h = (CHECKLIST_TAG_H * s).round();
        let tag_pad = (CHECKLIST_TAG_PAD * s).round();
        for item in list.items {
            let icon_y = y + ((row_h - icon_d) / 2.0).round();
            match item.state {
                CheckState::Pending => {
                    let thick = (1.3 * s).max(1.0);
                    let r = (icon_d / 2.0 - thick / 2.0).max(1.0);
                    let circle = self.comp.CreateEllipseGeometry()?;
                    circle.SetCenter(Vector2::new(icon_d / 2.0, icon_d / 2.0))?;
                    circle.SetRadius(Vector2::new(r, r))?;
                    let shape = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
                    shape.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(color(p.ink3))?)?;
                    shape.SetStrokeThickness(thick)?;
                    let visual = self.comp.CreateShapeVisual()?;
                    visual.SetSize(Vector2::new(icon_d, icon_d))?;
                    visual.SetOffset(Vector3::new(pad, icon_y, 0.0))?;
                    visual.Shapes()?.Append(&shape)?;
                    body.Children()?.InsertAtTop(&visual)?;
                }
                CheckState::Active => self.micro_arc(body, Vector2::new(pad, icon_y), icon_d, accent_ink)?,
                CheckState::Done => {
                    let check = self.painter.check_circle(done_fill, p.primary_ink, icon_d, false)?;
                    self.put(body, &check, pad, icon_y)?;
                }
                CheckState::Failed => {
                    let cross = self.painter.check_circle(LIMIT_RED, INK, icon_d, true)?;
                    self.put(body, &cross, pad, icon_y)?;
                }
            }
            let label_y = y + ((row_h - item.label.height) / 2.0).round();
            if item.state == CheckState::Active && !self.quiet {
                let peak = if p.light { p.ink } else { Rgba(1.0, 1.0, 1.0, 1.0) };
                let base = if p.light { p.ink2 } else { Rgba(p.ink.0, p.ink.1, p.ink.2, p.ink.3 * 0.72) };
                self.shimmer(body, &item.label, text_x, label_y, base, peak)?;
            } else {
                self.put(body, &item.label, text_x, label_y)?;
            }
            if let Some(tag) = &item.tag {
                let pill_w = tag.width + tag_pad * 2.0;
                let pill_x = width - pad - pill_w;
                let pill_y = y + ((row_h - tag_h) / 2.0).round();
                self.plate(body, Vector2::new(pill_x, pill_y), Vector2::new(pill_w, tag_h), tag_h / 2.0, p.chip, None)?;
                self.put(body, tag, pill_x + tag_pad, pill_y + ((tag_h - tag.height) / 2.0).round())?;
            }
            if item.clickable {
                state.spots.push(Spot {
                    left: inset,
                    top: y,
                    width: width - inset * 2.0,
                    height: row_h,
                    radius: (ROW_RADIUS * s).round(),
                    hit: Some(Hit::Open(item.key)),
                });
            }
            y += row_h;
        }
        Ok(y)
    }

    fn callout(&self, body: &ContainerVisual, callout: PlannedCallout, top: f32, width: f32, spots: &mut Vec<Spot>) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let inset = (INSET * s).round();
        let pad_y = (CALLOUT_PAD_Y * s).round();
        let pad_x = (CALLOUT_PAD_X * s).round();
        let bar_inset = (CALLOUT_BAR_INSET * s).round();
        let bar_w = (CALLOUT_ACCENT_W * s).round().max(2.0);
        let gap = (CALLOUT_GAP * s).round();
        let well_w = (width - inset * 2.0).max(40.0);
        let cx = inset + bar_inset + bar_w + (TEXT_GAP * s).round() + (2.0 * s).round();

        let (accent_ink, badge_bg, accent_bar) = accent_colors(callout.accent, &p);
        let bar_color = match callout.state {
            CalloutState::Done => color(GREEN),
            CalloutState::Alert => color(LIMIT_RED),
            CalloutState::Calm | CalloutState::Working => accent_bar,
        };

        let mut content_h = 0.0f32;
        let top_h = [
            callout.eyebrow.as_ref().map(|e| e.height),
            callout.badge.as_ref().map(|_| (CHIP_H * s).round()),
            (callout.state != CalloutState::Calm && callout.badge.is_none()).then_some((CALLOUT_EMBLEM * s).round()),
        ]
        .into_iter()
        .flatten()
        .fold(0.0f32, f32::max);
        if top_h > 0.0 {
            content_h += top_h;
        }
        if let Some(title) = &callout.title {
            if content_h > 0.0 {
                content_h += gap;
            }
            content_h += title.height;
        }
        if let Some(text) = &callout.text {
            if content_h > 0.0 {
                content_h += gap;
            }
            content_h += text.height;
        }
        let well_h = pad_y * 2.0 + content_h;
        self.plate(body, Vector2::new(inset, top), Vector2::new(well_w, well_h), (TILE_RADIUS * s).round(), p.well, Some(p.well_edge))?;
        self.plate(
            body,
            Vector2::new(inset + bar_inset, top + pad_y),
            Vector2::new(bar_w, content_h.max(4.0)),
            bar_w / 2.0,
            bar_color,
            None,
        )?;

        let mut cy = top + pad_y;
        if top_h > 0.0 {
            if let Some(eyebrow) = &callout.eyebrow {
                let ey = cy + ((top_h - eyebrow.height) / 2.0).round();
                if callout.state == CalloutState::Working && !self.quiet {
                    self.shimmer(body, eyebrow, cx, ey, p.ink3, p.ink)?;
                } else {
                    self.put(body, eyebrow, cx, ey)?;
                }
            }
            let right_edge = inset + well_w - pad_x + (4.0 * s).round();
            if let Some(badge) = &callout.badge {
                let chip_h = (CHIP_H * s).round();
                let chip_pad = (CHIP_PAD * s).round();
                let chip_w = badge.width + chip_pad * 2.0;
                let bx = right_edge - chip_w;
                let by = cy + ((top_h - chip_h) / 2.0).round();
                self.plate(body, Vector2::new(bx, by), Vector2::new(chip_w, chip_h), chip_h / 2.0, badge_bg, None)?;
                self.put(body, badge, bx + chip_pad, by + ((chip_h - badge.height) / 2.0).round())?;
            } else if callout.state != CalloutState::Calm {
                let d = (CALLOUT_EMBLEM * s).round();
                let ex = right_edge - d;
                let ey = cy + ((top_h - d) / 2.0).round();
                match callout.state {
                    CalloutState::Working => self.micro_arc(body, Vector2::new(ex, ey), d, accent_ink)?,
                    CalloutState::Done => {
                        let check = self.painter.check_circle(GREEN, INK, d, false)?;
                        self.put(body, &check, ex, ey)?;
                    }
                    CalloutState::Alert => {
                        let cross = self.painter.check_circle(LIMIT_RED, INK, d, true)?;
                        self.put(body, &cross, ex, ey)?;
                    }
                    CalloutState::Calm => {}
                }
            }
            cy += top_h;
        }
        if let Some(title) = &callout.title {
            if top_h > 0.0 {
                cy += gap;
            }
            self.put(body, title, cx, cy)?;
            cy += title.height;
        }
        if let Some(text) = &callout.text {
            if top_h > 0.0 || callout.title.is_some() {
                cy += gap;
            }
            self.put(body, text, cx, cy)?;
        }

        if callout.clickable {
            spots.push(Spot {
                left: inset,
                top,
                width: well_w,
                height: well_h,
                radius: (TILE_RADIUS * s).round(),
                hit: Some(Hit::Open(callout.key)),
            });
        }
        Ok(top + well_h)
    }

    fn ask(
        &self,
        sheet: &ContainerVisual,
        ask: &Ask,
        key: &str,
        (left, right): (f32, f32),
        top: f32,
        buttons: &mut Vec<Button>,
    ) -> Result<f32> {
        let s = self.scale;
        let room = right - left;
        let gap = (ASK_GAP * s).round();
        let mut y = top;
        if let Some((at, of)) = ask.step {
            let step = draw::Item::Small(format!("Question {at} of {of}"), self.palette.ink2);
            let line = self.painter.line(&[step], self.painter.line_height())?;
            self.put(sheet, &line, left, y)?;
            y += line.height + (SUB_GAP * s).round();
        }
        if !ask.text.is_empty() {
            let ink = match ask.code {
                Some(_) => self.palette.ink2,
                None => self.palette.ink,
            };
            let block = self.painter.block(&ask.text, false, ink, room)?;
            self.put(sheet, &block, left, y)?;
            y += block.height + gap;
        }
        if let Some(code) = &ask.code {
            let inset = Vector2::new((CODE_PAD.X * s).round(), (CODE_PAD.Y * s).round());
            let block = self.painter.code(code, self.palette.ink, room - inset.X * 2.0)?;
            let size = Vector2::new(block.width + inset.X * 2.0, block.height + inset.Y * 2.0);
            self.plate(sheet, Vector2::new(left, y), size, (CODE_RADIUS * s).round(), self.palette.code_bg, Some(self.palette.code_edge))?;
            self.put(sheet, &block, left + inset.X, y + inset.Y)?;
            y += size.Y + gap;
        }
        if ask.options.is_empty() {
            return Ok(y - gap);
        }
        let line_h = self.painter.line_height();
        let height = (BUTTON_H * s).round();
        let spacing = (BUTTON_GAP * s).round();
        y += ((ACTIONS_GAP - ASK_GAP) * s).round();
        let mut x = right;
        let mut plates: Vec<(&str, usize, Option<bool>)> = Vec::new();
        if let Some(confirm) = &ask.confirm {
            plates.push((confirm, ask.options.len(), None));
        }
        for (index, label) in ask.options.iter().enumerate() {
            plates.push((label, index, ask.confirm.as_ref().map(|_| ask.picked.contains(&index))));
        }
        for (place, &(label, index, toggle)) in plates.iter().enumerate() {
            let primary = place == 0 && toggle.is_none();
            let on = toggle == Some(true);
            let (ink, edge) = match primary {
                true => (self.palette.primary_ink, None),
                false => (self.palette.ink, Some(self.palette.hair)),
            };
            let text = || draw::Item::Text { text: clip(label, LABEL_LIMIT), bold: true, color: ink };
            let line = match on {
                true => self.painter.line(&[draw::Item::Check(ink), text()], line_h)?,
                false => self.painter.line(&[text()], line_h)?,
            };
            let span = match toggle {
                Some(false) => self.painter.measure(&[draw::Item::Check(ink), text()])?,
                _ => line.width,
            };
            let w = (span + (BUTTON_PAD * s).round() * 2.0).min(room).ceil();
            if x < right && x - w < left {
                x = right;
                y += height + spacing;
            }
            x -= w;
            let size = Vector2::new(w, height);
            let (visual, brush) = self.plate(sheet, Vector2::new(x, y), size, height / 2.0, fill(self.palette.light, primary, on), edge)?;
            self.put(&visual.cast()?, &line, ((w - line.width) / 2.0).round(), ((height - line.height) / 2.0).round())?;
            buttons.push(Button {
                left: x,
                top: y,
                width: w,
                height,
                hit: Hit::Answer(key.to_string(), index),
                primary,
                on,
                held: ask.held,
                brush,
                visual,
                springing: None,
            });
            x -= spacing;
        }
        y += height;
        if let Some(hint) = &ask.hint {
            y += (HINT_GAP * s).round();
            let block = self.painter.note(hint, self.palette.ink3, room)?;
            self.put(sheet, &block, right - block.width, y)?;
            y += block.height;
        }
        Ok(y)
    }

    pub fn press(&mut self, point: Option<(f32, f32)>) -> Result<()> {
        let button = point.and_then(|(x, y)| self.button_at(x, y));
        if button == self.pressed {
            return Ok(());
        }
        if let Some(old) = self.pressed.and_then(|i| self.buttons.get_mut(i)) {
            let active = Arc::new(AtomicBool::new(true));
            old.springing = Some(active.clone());
            let visual = old.visual.clone();
            let target: CompositionObject = visual.cast()?;
            let batch = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
            self.motion.spring(&target, h!("Scale.X"), 1.0, 0.30, 0.56)?;
            self.motion.spring(&target, h!("Scale.Y"), 1.0, 0.36, 0.52)?;
            batch.End()?;
            batch.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
                if active.load(Ordering::Acquire) {
                    let _ = visual.SetScale(Vector3::new(1.0, 1.0, 1.0));
                }
                Ok(())
            }))?;
        }
        if let Some(new) = button.and_then(|i| self.buttons.get_mut(i)) {
            if let Some(flag) = new.springing.take() {
                flag.store(false, Ordering::Release);
            }
            let target: CompositionObject = new.visual.cast()?;
            self.motion.glide(&target, h!("Scale.X"), PRESS_X, 75, 0)?;
            self.motion.glide(&target, h!("Scale.Y"), PRESS_Y, 75, 0)?;
        }
        self.pressed = button;
        Ok(())
    }

    pub fn open_at(&mut self, rect: RECT) -> Result<()> {
        let fresh = !self.open;
        self.open = true;
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?
        };
        if !fresh {
            return Ok(());
        }
        self.unroll(LANE_OPEN_MS)
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hot = None;
        self.paged = None;
    }

    pub fn hide(&self) {
        if self.open {
            return;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn hover(&mut self, point: Option<(f32, f32)>) -> Result<()> {
        let button = point.and_then(|(x, y)| self.button_at(x, y));
        if button != self.hot_button {
            if let Some(old) = self.hot_button.and_then(|i| self.buttons.get(i)) {
                self.tint(&old.brush, fill(self.palette.light, old.primary, old.on))?;
            }
            if let Some(new) = button.and_then(|i| self.buttons.get(i)) {
                self.tint(&new.brush, fill(self.palette.light, new.primary, true))?;
            }
            self.hot_button = button;
        }
        let on_gear = button.is_none() && point.is_some_and(|(x, y)| self.on_gear(x, y));
        if on_gear != self.hot_gear {
            self.hot_gear = on_gear;
            if let Some(gear) = &self.gear {
                let target: CompositionObject = gear.plate.cast()?;
                let to = match on_gear {
                    true => 1.0,
                    false => 0.0,
                };
                self.motion.fade(&target, to, 120, 0)?;
            }
        }
        let hot = point
            .and_then(|(x, y)| self.spot_at(x, y))
            .filter(|&i| self.spots[i].hit.as_ref().is_some_and(|hit| !matches!(hit, Hit::Slide(..))))
            .filter(|_| self.held.is_none());
        if hot == self.hot {
            return Ok(());
        }
        let was = self.hot;
        self.hot = hot;
        let glow: CompositionObject = self.glow.cast()?;
        let Some(index) = hot else {
            return self.motion.fade(&glow, 0.0, 140, 0);
        };
        let spot = &self.spots[index];
        let size = Vector2::new(spot.width, spot.height);
        let (left, top) = (spot.left, spot.top);
        let radius = glow_radius(spot.radius, size.X, size.Y);
        self.glow.SetSize(size)?;
        self.glow_shape.SetSize(size)?;
        self.glow_shape.SetCornerRadius(Vector2::new(radius, radius))?;
        if was.is_some() {
            self.motion.spring(&glow, h!("Offset.X"), left, 0.32, 0.86)?;
            return self.motion.spring(&glow, h!("Offset.Y"), top, 0.32, 0.86);
        }
        self.glow.StopAnimation(h!("Offset.X"))?;
        self.glow.StopAnimation(h!("Offset.Y"))?;
        self.glow.SetOffset(Vector3::new(left, top, 0.0))?;
        self.motion.fade(&glow, 1.0, 120, 0)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(button) = self.button_at(x, y).and_then(|i| self.buttons.get(i)) {
            return Some(button.hit.clone());
        }
        if self.on_gear(x, y) {
            return Some(Hit::Gear);
        }
        let spot = &self.spots[self.spot_at(x, y)?];
        match &spot.hit {
            Some(Hit::Slide(key, _)) => Some(Hit::Slide(key.clone(), fraction(x, spot.left, spot.width))),
            hit => hit.clone(),
        }
    }

    pub fn holds(&self) -> bool {
        self.buttons.iter().any(|button| button.held)
    }

    pub fn asks(&self) -> bool {
        self.buttons.iter().any(|button| matches!(button.hit, Hit::Answer(..)))
    }

    fn button_at(&self, x: f32, y: f32) -> Option<usize> {
        self.buttons.iter().position(|b| x >= b.left && x < b.left + b.width && y >= b.top && y < b.top + b.height)
    }

    fn on_gear(&self, x: f32, y: f32) -> bool {
        let Some(gear) = &self.gear else {
            return false;
        };
        x >= gear.left && x < gear.left + gear.size && y >= gear.top && y < gear.top + gear.size
    }

    fn spot_at(&self, x: f32, y: f32) -> Option<usize> {
        self.spots.iter().position(|spot| x >= spot.left && x < spot.left + spot.width && y >= spot.top && y < spot.top + spot.height)
    }

    fn header(&self, parts: &[Part]) -> Result<Option<draw::Line>> {
        if parts.is_empty() {
            return Ok(None);
        }
        let list: Vec<draw::Item> =
            parts.iter().map(|part| draw_part(part, true, self.palette.ink, self.palette.ink2, self.palette.track)).collect();
        Ok(Some(self.painter.line(&list, self.painter.line_height())?))
    }

    fn plan(&self, sections: &[Section], logos: &[Arc<Icon>], line_h: f32) -> Result<Vec<Block>> {
        let mut blocks = Vec::new();
        let mut expanded = false;
        let asks = sections
            .iter()
            .map(|section| match section {
                Section::Rows(items) => items.iter().take(ROWS).filter(|item| item.ask.is_some()).count(),
                _ => 0,
            })
            .sum::<usize>();
        for section in sections {
            blocks.push(self.plan_section(section, logos, line_h, asks, &mut expanded)?);
        }
        if blocks.is_empty() {
            blocks.push(Block::Rows(self.plan_rows(&[], logos, line_h, 0, &mut expanded)?));
        }
        Ok(blocks)
    }

    fn plan_section(&self, section: &Section, logos: &[Arc<Icon>], line_h: f32, asks: usize, expanded: &mut bool) -> Result<Block> {
        Ok(match section {
            Section::Hero(hero) => Block::Hero(Box::new(self.plan_hero(hero)?)),
            Section::Weather(weather) => Block::Weather(Box::new(self.plan_weather(weather, line_h)?)),
            Section::Rows(items) => Block::Rows(self.plan_rows(items, logos, line_h, asks, expanded)?),
            Section::Agenda(slots) => self.plan_agenda(slots, line_h)?,
            Section::Phases(phases) => Block::Phases(Box::new(self.plan_phases(phases, line_h)?)),
            Section::Checklist(list) => Block::Checklist(Box::new(self.plan_checklist(list, line_h)?)),
            Section::Callout(callout) => Block::Callout(Box::new(self.plan_callout(callout, line_h)?)),
            Section::Bars(bars) => Block::Bars(self.plan_bars(bars, line_h)?),
            Section::Strip(strip) => Block::Strip(Box::new(self.plan_strip(strip)?)),
            Section::Tiles(tiles) => Block::Tiles(self.plan_tiles(tiles)?),
            Section::Notes(notes) => self.plan_notes(notes, line_h)?,
            Section::Meters(meters) => Block::Meters(self.plan_meters(meters, line_h)?),
            Section::Switches(switches) => Block::Switches(self.plan_switches(switches, line_h)?),
            Section::Player(player) => Block::Player(Box::new(self.plan_player(player, line_h)?)),
            Section::Compose(compose) => Block::Compose(Box::new(self.plan_compose(compose, line_h)?)),
            Section::Sample(sample) => Block::Sample(Box::new(self.plan_sample(sample, logos, line_h)?)),
        })
    }

    fn plan_phases(&self, phases: &Phases, line_h: f32) -> Result<PlannedPhases> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let label_text = clip(&phases.label, NAME_LIMIT);
        let label_ink = if phases.current < phases.steps && !self.quiet { Rgba(1.0, 1.0, 1.0, 1.0) } else { p.ink };
        let label = self.painter.line(&[draw::Item::Text { text: label_text.clone(), bold: true, color: label_ink }], line_h)?;
        let detail = match phases.detail.is_empty() {
            true => None,
            false => {
                Some(self.plan_figure(format!("{}|detail", phases.key), clip(&phases.detail, LABEL_LIMIT), Face::Small, p.ink2, small)?)
            }
        };
        let eta = match phases.eta.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::Small(clip(&phases.eta, crate::status::TEXT_LIMIT), p.ink3)], small)?),
        };
        let badge_d = (PHASE_BADGE_D * s).round();
        let ring = if p.light { Rgba(0.96, 0.96, 0.98, 1.0) } else { Rgba(0.14, 0.14, 0.16, 1.0) };
        let (_, _, default_fill) = accent_colors(phases.accent, &p);
        let fallback_fill = color_to_rgba(default_fill);
        let mut badges = Vec::with_capacity(phases.badges.len());
        for badge in &phases.badges {
            let fill = badge.color.unwrap_or(fallback_fill);
            let lum = 0.2126 * fill.0 + 0.7152 * fill.1 + 0.0722 * fill.2;
            let ink = if lum > 0.56 { DARK } else { INK };
            let chip = self.painter.badge_chip(&badge.label, fill, ring, ink, badge_d)?;
            badges.push(PlannedPhaseBadge { chip, ripple_color: fill });
        }
        let (action_ink, _, _) = accent_colors(phases.accent, &p);
        let action = match phases.action.is_empty() {
            true => None,
            false => Some(
                self.painter.line(&[draw::Item::SmallBold(clip(&phases.action, LABEL_LIMIT), action_ink)], (PHASE_ACTION_H * s).round())?,
            ),
        };
        Ok(PlannedPhases {
            key: phases.key.clone(),
            label,
            detail,
            eta,
            steps: phases.steps,
            current: phases.current,
            progress: phases.progress,
            badges,
            action,
            accent: phases.accent,
            clickable: phases.clickable,
        })
    }

    fn plan_checklist(&self, list: &Checklist, line_h: f32) -> Result<PlannedChecklist> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let heading = match list.heading.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::SmallBold(clip(&list.heading, LABEL_LIMIT), p.ink2)], small)?),
        };
        let detail = match list.detail.is_empty() {
            true => None,
            false => Some(self.plan_figure(
                format!("checklist|{}|detail", list.heading),
                clip(&list.detail, LABEL_LIMIT),
                Face::Small,
                p.ink2,
                small,
            )?),
        };
        let mut items = Vec::with_capacity(list.items.len());
        for item in &list.items {
            let text = clip(&item.label, NAME_LIMIT);
            let label = match item.state {
                CheckState::Done => self.painter.line_struck(&text, p.ink3, line_h)?,
                CheckState::Active => {
                    let ink = if self.quiet { p.ink } else { Rgba(1.0, 1.0, 1.0, 1.0) };
                    self.painter.line(&[draw::Item::Text { text, bold: true, color: ink }], line_h)?
                }
                CheckState::Failed => self.painter.line(&[draw::Item::Text { text, bold: true, color: p.ink }], line_h)?,
                CheckState::Pending => self.painter.line(&[draw::Item::Text { text, bold: false, color: p.ink2 }], line_h)?,
            };
            let tag = match item.tag.is_empty() {
                true => None,
                false => Some(self.painter.line(&[draw::Item::Small(clip(&item.tag, 16), p.ink2)], (CHECKLIST_TAG_H * s).round())?),
            };
            items.push(PlannedCheckItem { key: item.key.clone(), label, state: item.state, tag, clickable: item.clickable });
        }
        Ok(PlannedChecklist { heading, detail, items, accent: list.accent })
    }

    fn plan_callout(&self, callout: &Callout, line_h: f32) -> Result<PlannedCallout> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let eyebrow = match callout.eyebrow.is_empty() {
            true => None,
            false => {
                let eyebrow_ink = if callout.state == CalloutState::Working && !self.quiet { Rgba(1.0, 1.0, 1.0, 1.0) } else { p.ink3 };
                Some(self.painter.line(&[draw::Item::SmallBold(clip(&callout.eyebrow, LABEL_LIMIT), eyebrow_ink)], small)?)
            }
        };
        let title = match callout.title.is_empty() {
            true => None,
            false => {
                Some(self.painter.line(&[draw::Item::Text { text: clip(&callout.title, NAME_LIMIT), bold: true, color: p.ink }], line_h)?)
            }
        };
        let bar_off =
            (CALLOUT_BAR_INSET * s).round() + (CALLOUT_ACCENT_W * s).round().max(2.0) + (TEXT_GAP * s).round() + (2.0 * s).round();
        let text_w = (MIN_WIDTH * s).round() - (INSET * s).round() * 2.0 - bar_off - (CALLOUT_PAD_X * s).round();
        let text = match callout.text.is_empty() {
            true => None,
            false => Some(self.painter.block(&clip(&callout.text, 160), false, p.ink2, text_w.max(120.0))?),
        };
        let (badge_ink, _, _) = accent_colors(callout.accent, &p);
        let badge = match callout.badge.is_empty() {
            true => None,
            false => {
                Some(self.painter.line(&[chip_text(&clip(&callout.badge, crate::status::TEXT_LIMIT), badge_ink)], (CHIP_H * s).round())?)
            }
        };
        Ok(PlannedCallout {
            key: callout.key.clone(),
            eyebrow,
            title,
            text,
            badge,
            state: callout.state,
            accent: callout.accent,
            clickable: callout.clickable,
        })
    }

    fn plan_sample(&self, sample: &Sample, logos: &[Arc<Icon>], line_h: f32) -> Result<PlannedSample> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let heading = (!sample.heading.is_empty())
            .then(|| self.painter.line(&[draw::Item::SmallBold(clip(&sample.heading, LABEL_LIMIT), p.ink2)], small))
            .transpose()?;
        let badge = (!sample.badge.is_empty())
            .then(|| self.painter.line(&[chip_text(&clip(&sample.badge, 18), p.ink2)], (SAMPLE_BADGE_H * s).round()))
            .transpose()?;
        let title = (!sample.title.is_empty())
            .then(|| self.painter.line(&[draw::Item::SmallBold(clip(&sample.title, LABEL_LIMIT), p.ink)], small))
            .transpose()?;
        let detail = (!sample.detail.is_empty())
            .then(|| self.painter.line(&[draw::Item::Small(clip(&sample.detail, NAME_LIMIT), p.ink3)], small))
            .transpose()?;
        let caption = (!sample.caption.is_empty())
            .then(|| self.painter.line(&[draw::Item::Small(clip(&sample.caption, ACTIVITY_LIMIT), p.ink3)], small))
            .transpose()?;
        let mut expanded = false;
        let mut blocks = Vec::new();
        for section in &sample.sections {
            if section.is_empty() || matches!(section, Section::Sample(_)) {
                continue;
            }
            blocks.push(self.plan_section(section, logos, line_h, 0, &mut expanded)?);
        }
        Ok(PlannedSample { heading, badge, title, detail, caption, blocks })
    }

    fn plan_weather(&self, weather: &WeatherCard, line_h: f32) -> Result<PlannedWeather> {
        let s = self.scale;
        let p = self.palette;
        let temp = self.plan_figure(format!("{}|temp", weather.key), clip(&weather.temp, 10), Face::HeroBig, p.ink, (42.0 * s).round())?;
        let condition = self.painter.layout_text(draw::Style::Bold, &clip(&weather.condition, 24))?;
        let feels_text = match (weather.feels_like.is_empty(), weather.range.is_empty()) {
            (false, false) => format!("{} \u{b7} {}", weather.feels_like, weather.range),
            (false, true) => weather.feels_like.clone(),
            (true, false) => weather.range.clone(),
            (true, true) => String::new(),
        };
        let feels_range = match feels_text.is_empty() {
            true => None,
            false => Some(self.painter.layout_text(draw::Style::Small, &clip(&feels_text, 28))?),
        };
        let mut metrics = Vec::with_capacity(weather.metrics.len());
        for metric in weather.metrics.iter().take(4) {
            let label = self.painter.layout_text(draw::Style::Micro, &clip(&metric.label, 12))?;
            let value = self.painter.layout_text(draw::Style::SmallBold, &clip(&metric.value, 14))?;
            let note = match metric.note.is_empty() {
                true => None,
                false => Some(self.painter.layout_text(draw::Style::Micro, &clip(&metric.note, 14))?),
            };
            metrics.push(PlannedMetric { label, value, note });
        }
        let mut hourly = Vec::with_capacity(weather.hourly.len().min(6));
        let mut hourly_temps = Vec::with_capacity(weather.hourly.len().min(6));
        for (i, pt) in weather.hourly.iter().take(6).enumerate() {
            let style = if i == 0 { draw::Style::SmallBold } else { draw::Style::Micro };
            let label = self.painter.layout_text(style, &clip(&pt.label, 8))?;
            let temp_line = self.painter.layout_text(draw::Style::SmallBold, &clip(&pt.temp, 8))?;
            let rain = pt
                .rain_pct
                .filter(|&pct| pct >= 10)
                .map(|pct| self.painter.layout_text(draw::Style::Micro, &format!("{pct}%")))
                .transpose()?;
            hourly.push(PlannedHour { label, sky: pt.sky, temp: temp_line, rain });
            hourly_temps.push(pt.temp_c);
        }
        let daily_heading = self.painter.layout_text(draw::Style::SmallBold, "5-day forecast")?;
        let mut daily = Vec::with_capacity(weather.daily.len().min(5));
        for day in weather.daily.iter().take(5) {
            let style = if day.today { draw::Style::SmallBold } else { draw::Style::Small };
            let label = self.painter.layout_text(style, &clip(&day.label, 12))?;
            let rain = day
                .rain_pct
                .filter(|&pct| pct >= 15)
                .map(|pct| self.painter.layout_text(draw::Style::Micro, &format!("{pct}%")))
                .transpose()?;
            let low = self.painter.layout_text(draw::Style::Small, &clip(&day.low, 8))?;
            let high = self.painter.layout_text(draw::Style::SmallBold, &clip(&day.high, 8))?;
            daily.push(PlannedDay { label, sky: day.sky, rain, low, high, low_c: day.low_c, high_c: day.high_c, today: day.today });
        }
        Ok(PlannedWeather {
            key: weather.key.clone(),
            sky: weather.sky,
            animate: weather.animate,
            line_h,
            temp,
            condition,
            feels_range,
            metrics,
            hourly,
            hourly_temps,
            daily_heading,
            daily,
            current_c: weather.current_c,
            week_min_c: weather.week_min_c,
            week_max_c: weather.week_max_c,
            clickable: weather.clickable,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn weather(
        &self,
        body: &ContainerVisual,
        weather: PlannedWeather,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        counters: &mut Vec<Counter>,
        roll_active: &Arc<AtomicBool>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let micro_h = (13.0 * s).ceil();
        let icon_s = (16.0 * s).round();
        let icon_side = icon_s.ceil();
        let rain_ink = weather_art::sky_accent(Sky::Rain, p.light);
        let pad = (PAD * s).round();
        let inset = (INSET * s).round();
        let inner_w = (width - pad * 2.0).max(120.0);
        let mut y = top + (4.0 * s).round();

        let mut texts: Vec<(draw::TextLayout, f32, f32, f32, Rgba)> = Vec::new();
        let mut icons: Vec<(Sky, f32, f32)> = Vec::new();
        let mut curve: Option<(f32, f32, f32, f32, Rgba)> = None;

        let banner_h = (HERO_BANNER_H * s).round();
        let banner_r = (HERO_RADIUS * s).round();
        let banner_size = Vector2::new(inner_w, banner_h);
        let scene_w = (108.0 * s).round();
        let scene_h = (banner_h - 12.0 * s).round();
        let scene_box = (inner_w - scene_w - (8.0 * s).round(), (6.0 * s).round(), scene_w, scene_h);
        let scene = weather_art::build_hero_scene(
            &self.comp,
            &self.painter,
            weather.sky,
            banner_size,
            scene_box,
            banner_r,
            s,
            p.light,
            weather.animate && !self.quiet,
        )?;
        scene.SetOffset(Vector3::new(pad, y, 0.0))?;
        body.Children()?.InsertAtTop(&scene)?;
        self.plate(body, Vector2::new(pad, y), banner_size, banner_r, argb(0, 0, 0, 0), Some(p.well_edge))?;

        let text_x = pad + (14.0 * s).round();
        let temp_y = y + (10.0 * s).round();
        let cond_y = temp_y + weather.temp.line.height + (2.0 * s).round();
        self.figure(body, weather.temp, Vector2::new(text_x, temp_y), counters, roll_active)?;
        texts.push((weather.condition, text_x, cond_y - top, weather.line_h, p.ink));
        if let Some(feels) = weather.feels_range {
            texts.push((feels, text_x, cond_y + weather.line_h + (1.0 * s).round() - top, small, p.ink2));
        }
        if weather.clickable {
            spots.push(Spot {
                left: pad,
                top: y,
                width: inner_w,
                height: banner_h,
                radius: banner_r,
                hit: Some(Hit::Open(weather.key.clone())),
            });
        }
        y += banner_h;

        if !weather.metrics.is_empty() {
            y += (10.0 * s).round();
            let count = weather.metrics.len();
            let gap = (6.0 * s).round();
            let tile_w = ((inner_w - gap * (count as f32 - 1.0)) / count as f32).floor();
            let tile_h = (METRIC_H * s).round();
            let tile_r = (TILE_RADIUS * s).round();
            let tile_pad = (6.0 * s).round();
            for (idx, metric) in weather.metrics.into_iter().enumerate() {
                let tx = pad + idx as f32 * (tile_w + gap);
                self.plate(body, Vector2::new(tx, y), Vector2::new(tile_w, tile_h), tile_r, p.well, Some(p.well_edge))?;
                let inner_x = tx + (8.0 * s).round();
                texts.push((metric.label, inner_x, y + tile_pad - top, micro_h, p.ink2));
                let val_y = y + tile_pad + micro_h + (1.0 * s).round();
                texts.push((metric.value, inner_x, val_y - top, small, p.ink));
                if let Some(note) = metric.note {
                    texts.push((note, inner_x, val_y + small + (1.0 * s).round() - top, micro_h, p.ink3));
                }
            }
            y += tile_h;
        }

        if !weather.hourly.is_empty() {
            y += (10.0 * s).round();
            let any_rain = weather.hourly.iter().any(|pt| pt.rain.is_some());
            let curve_h = if weather.hourly_temps.len() >= 2 { (HOURLY_CURVE_H * s).round() } else { 0.0 };
            let head_h = (60.0 * s).round() + if any_rain { (16.0 * s).round() } else { 0.0 };
            let box_h = head_h + curve_h + (4.0 * s).round();
            let box_r = (14.0 * s).round();
            self.plate(body, Vector2::new(pad, y), Vector2::new(inner_w, box_h), box_r, p.well, Some(p.well_edge))?;
            let col_w = inner_w / weather.hourly.len() as f32;
            for (idx, pt) in weather.hourly.into_iter().enumerate() {
                let cx = pad + col_w * (idx as f32 + 0.5);
                let (label_h, label_color) = if idx == 0 { (small, p.ink) } else { (micro_h, p.ink2) };
                let label_w = pt.label.width.ceil().max(1.0);
                texts.push((pt.label, cx - label_w / 2.0, y + (7.0 * s).round() - top, label_h, label_color));
                icons.push((pt.sky, cx - icon_side / 2.0, y + (23.0 * s).round() - top));
                let temp_w = pt.temp.width.ceil().max(1.0);
                texts.push((pt.temp, cx - temp_w / 2.0, y + (42.0 * s).round() - top, small, p.ink));
                if let Some(rain) = pt.rain {
                    let rain_w = rain.width.ceil().max(1.0);
                    texts.push((rain, cx - rain_w / 2.0, y + (58.0 * s).round() - top, micro_h, rain_ink));
                }
            }
            if curve_h > 0.0 {
                let accent = weather_art::sky_accent(weather.sky, p.light);
                curve = Some((pad, y + head_h - top, inner_w.ceil().max(1.0), curve_h.ceil().max(1.0), accent));
            }
            y += box_h;
        }

        if !weather.daily.is_empty() {
            let gap = (SECTION_GAP * s).round();
            let hair = s.max(1.0).round();
            self.rule(body, pad, y + gap, inner_w)?;
            y += gap * 2.0 + hair;
            texts.push((weather.daily_heading, pad, y - top, small, p.ink2));
            y += small + (6.0 * s).round();

            let forecast_top = y;
            let row_h = (FORECAST_ROW_H * s).round();
            let bar_w = (88.0 * s).round();
            let bar_h = (5.0 * s).round().max(3.0);
            let temp_slot = self.painter.layout_text(draw::Style::SmallBold, "100\u{b0}")?.width.ceil().max((30.0 * s).round());
            let bar_right = width - pad - temp_slot - (6.0 * s).round();
            let bar_left = bar_right - bar_w;
            let dot_ring = if p.light { WEATHER_DOT_RING_LIGHT } else { WEATHER_DOT_RING_DARK };

            for day in weather.daily {
                let mid = y + row_h / 2.0;
                texts.push((day.label, pad, (mid - small / 2.0).round() - top, small, p.ink));
                let icon_x = pad + (58.0 * s).round();
                icons.push((day.sky, icon_x, (mid - icon_side / 2.0).round() - top));
                if let Some(rain) = day.rain {
                    texts.push((rain, icon_x + icon_side + (4.0 * s).round(), (mid - micro_h / 2.0).round() - top, micro_h, rain_ink));
                }
                let low_w = day.low.width.ceil().max(1.0);
                texts.push((day.low, bar_left - (7.0 * s).round() - low_w, (mid - small / 2.0).round() - top, small, p.ink2));
                let bar = weather_art::build_temp_bar(
                    &self.comp,
                    bar_w,
                    bar_h,
                    day.low_c,
                    day.high_c,
                    weather.week_min_c,
                    weather.week_max_c,
                    day.today.then_some(weather.current_c),
                    p.bar_track,
                    color(p.ink),
                    dot_ring,
                )?;
                let bar_sz = bar.Size()?;
                bar.SetOffset(Vector3::new(bar_left, (mid - bar_sz.Y / 2.0).round(), 0.0))?;
                body.Children()?.InsertAtTop(&bar)?;
                let high_w = day.high.width.ceil().max(1.0);
                texts.push((day.high, width - pad - high_w, (mid - small / 2.0).round() - top, small, p.ink));
                y += row_h;
            }
            if weather.clickable {
                spots.push(Spot {
                    left: inset,
                    top: forecast_top,
                    width: width - inset * 2.0,
                    height: y - forecast_top,
                    radius: (ROW_RADIUS * s).round(),
                    hit: Some(Hit::Open(weather.key)),
                });
            }
        }

        let surf_w = width.ceil().max(1.0);
        let surf_h = (y - top).ceil().max(1.0);
        let icon_pad = (icon_side - icon_s) / 2.0;
        let hourly_temps = weather.hourly_temps;
        let light = p.light;
        let ink = p.ink;
        let surface = self.painter.custom_surface(surf_w, surf_h, |factory, dc, round| unsafe {
            for (layout, x, ty, box_h, col) in &texts {
                self.painter.draw_text_at(dc, layout, *x, *ty, *box_h, *col)?;
            }
            for &(sky, x, iy) in &icons {
                weather_art::draw_glyph(
                    factory,
                    dc,
                    round,
                    sky,
                    Vector2::new(x.round() + icon_pad, iy.round() + icon_pad),
                    icon_s,
                    ink,
                    true,
                    light,
                )?;
            }
            if let Some((cx, cy, cw, ch, accent)) = curve {
                let mut base = Matrix3x2::default();
                dc.GetTransform(&mut base);
                let mut shifted = base;
                shifted.M31 += cx.round();
                shifted.M32 += cy.round();
                dc.SetTransform(&shifted);
                let drawn = weather_art::draw_temp_curve(factory, dc, round, &hourly_temps, cw, ch, s, accent, light);
                dc.SetTransform(&base);
                drawn?;
            }
            Ok(())
        })?;
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&surface)?)?;
        sprite.SetSize(Vector2::new(surf_w, surf_h))?;
        sprite.SetOffset(Vector3::new(0.0, top, 0.0))?;
        body.Children()?.InsertAtTop(&sprite)?;
        Ok(y)
    }

    fn plan_hero(&self, hero: &Hero) -> Result<PlannedHero> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let big = (TILE_BIG * s).ceil();
        let value = self.plan_figure(format!("{}|value", hero.key), clip(&hero.value, TILE_TEXT_LIMIT), Face::Big, p.ink, big)?;
        let note = match hero.note.is_empty() {
            true => None,
            false => {
                Some(self.plan_figure(format!("{}|note", hero.key), clip(&hero.note, TILE_TEXT_LIMIT), Face::SmallBold, p.ink2, small)?)
            }
        };
        let (badge_ink, _, _) = accent_colors(hero.accent, &p);
        let badge = match hero.badge.is_empty() {
            true => None,
            false => Some(
                self.painter
                    .line(&[draw::Item::SmallBold(clip(&hero.badge, crate::status::TEXT_LIMIT), badge_ink)], (HERO_CHIP_H * s).round())?,
            ),
        };
        let (fractions, curve) = match hero.style {
            SeriesStyle::Line if hero.series.len() >= 2 => {
                let w = ((hero.series.len() as f32 * SPARK_LINE_STEP).clamp(SPARK_LINE_MIN_W, SPARK_LINE_MAX_W) * s).round();
                let h = (SPARK_LINE_H * s).round();
                (Vec::new(), Some(self.painter.sparkline(&hero.series, w, h, badge_ink, p.light)?))
            }
            _ => {
                let max_val = hero.series.iter().copied().fold(0.0f32, f32::max);
                let fractions = hero.series.iter().map(|&v| if max_val > 0.0 { (v / max_val).clamp(0.0, 1.0) } else { 0.0 }).collect();
                (fractions, None)
            }
        };
        Ok(PlannedHero { key: hero.key.clone(), value, note, badge, fractions, curve, accent: hero.accent, clickable: hero.clickable })
    }

    fn plan_strip(&self, strip: &Strip) -> Result<PlannedStrip> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let label = match strip.label.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::SmallBold(clip(&strip.label, LABEL_LIMIT), p.ink2)], small)?),
        };
        let value = match strip.value.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::SmallBold(clip(&strip.value, LABEL_LIMIT), p.ink)], small)?),
        };
        let start = match strip.start.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::Small(clip(&strip.start, LABEL_LIMIT), p.ink3)], small)?),
        };
        let end = match strip.end.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::Small(clip(&strip.end, LABEL_LIMIT), p.ink3)], small)?),
        };
        Ok(PlannedStrip {
            key: strip.key.clone(),
            label,
            value,
            cells: strip.cells.clone(),
            start,
            end,
            accent: strip.accent,
            clickable: strip.clickable,
        })
    }

    fn plan_bars(&self, bars: &BarList, line_h: f32) -> Result<PlannedBarList> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let heading = match bars.heading.is_empty() {
            true => None,
            false => Some(self.painter.line(&[draw::Item::SmallBold(clip(&bars.heading, LABEL_LIMIT), p.ink2)], small)?),
        };
        let mut rows = Vec::with_capacity(bars.rows.len());
        for row in &bars.rows {
            let label = self.painter.line(&[draw::Item::Text { text: clip(&row.label, NAME_LIMIT), bold: false, color: p.ink }], line_h)?;
            let detail = match row.detail.is_empty() {
                true => None,
                false => Some(self.plan_figure(
                    format!("{}|detail", row.key),
                    clip(&row.detail, TILE_TEXT_LIMIT),
                    Face::Small,
                    p.ink2,
                    line_h,
                )?),
            };
            let mut value = self.plan_figure(format!("{}|value", row.key), clip(&row.value, TILE_TEXT_LIMIT), Face::Bold, p.ink, line_h)?;
            value.used = row.fill;
            rows.push(PlannedBarRow { key: row.key.clone(), label, detail, value, fill: row.fill, clickable: row.clickable });
        }
        Ok(PlannedBarList { heading, rows, accent: bars.accent })
    }

    fn plan_rows(&self, items: &[Item], logos: &[Arc<Icon>], line_h: f32, asks: usize, expanded: &mut bool) -> Result<Vec<Planned>> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let quiet = |text: String| draw::Item::Text { text, bold: false, color: p.ink3 };
        if items.is_empty() {
            let left = self.painter.line(&[draw::Item::Slot(DOT_SLOT), quiet("Nothing running".into())], line_h)?;
            return Ok(vec![Planned {
                left,
                right: None,
                right_pill: false,
                sub: None,
                dot: None,
                badge: None,
                key: None,
                ask: None,
                busy: false,
            }]);
        }
        let mut planned = Vec::new();
        for item in items.iter().take(ROWS) {
            let status = item.status.clone().conform();
            let mut ask = None;
            let mut right = None;
            let mut right_pill = false;
            if item.ask.is_some() && !*expanded {
                *expanded = true;
                ask = item.ask.clone();
                if asks > 1 {
                    let line = self.painter.line(&[draw::Item::Small(format!("1 of {asks}"), p.ink2)], line_h)?;
                    right = Some(line);
                }
            }
            let activity = ask.is_none().then_some(item.activity.as_deref()).flatten();
            let mut shown_activity = false;
            let promote_detail = right.is_none()
                && status.parts.iter().any(|part| matches!(part, Part::Title(_)))
                && status.parts.iter().filter(|part| matches!(part, Part::Detail(_))).count() == 1;
            let mut list = vec![draw::Item::Slot(DOT_SLOT)];
            if !item.source.is_empty() {
                list.push(quiet(item.source.into()));
            }
            for part in &status.parts {
                match part {
                    Part::Title(text) => {
                        let name = match item.name.as_str() {
                            "" => text.clone(),
                            name => clip(name, NAME_LIMIT),
                        };
                        list.push(draw::Item::Text { text: name, bold: true, color: p.ink });
                    }
                    Part::Detail(text) => match detail_fit(text, activity) {
                        DetailFit::Distinct => {
                            if promote_detail {
                                if status.tone != Tone::Calm && ask.is_none() {
                                    let ink = match status.tone {
                                        Tone::Attention => p.amber,
                                        Tone::Success => GREEN,
                                        Tone::Alert => LIMIT_RED,
                                        Tone::Calm => p.ink2,
                                    };
                                    right = Some(self.painter.line(&[draw::Item::SmallBold(text.clone(), ink)], (ROW_CHIP_H * s).round())?);
                                    right_pill = true;
                                } else {
                                    right = Some(self.painter.line(&[draw::Item::Small(text.clone(), p.ink2)], small)?);
                                }
                            } else {
                                list.push(draw::Item::Text { text: text.clone(), bold: false, color: p.ink2 });
                            }
                        }
                        DetailFit::Exact => {
                            shown_activity = true;
                            list.push(draw::Item::Text { text: text.clone(), bold: false, color: p.ink2 });
                        }
                        DetailFit::Clipped => {}
                    },
                    _ => {}
                }
            }
            let busy = item.busy && item.status.tone == Tone::Calm && ask.is_none();
            let sub = match (activity, shown_activity) {
                (Some(text), false) => {
                    let clipped = clip(text, ACTIVITY_LIMIT);
                    let ink = if busy && !self.quiet { Rgba(1.0, 1.0, 1.0, 1.0) } else { p.ink3 };
                    Some(self.painter.line(&[draw::Item::Small(clipped, ink)], small)?)
                }
                _ => None,
            };
            let dot = state(item, &p);
            let badge = match own_badge(item, logos) {
                Some((icon, ink)) => Some(self.painter.line(&[draw::Item::Icon(icon, badge_tint(item, dot.0, ink))], line_h)?),
                None => None,
            };
            planned.push(Planned {
                left: self.painter.line(&list, line_h)?,
                right,
                right_pill,
                sub,
                dot: Some(dot),
                badge,
                key: Some(item.key.clone()),
                ask,
                busy,
            });
        }
        if items.len() > ROWS {
            let more = format!("+{} more", items.len() - ROWS);
            let left = self.painter.line(&[draw::Item::Slot(DOT_SLOT), quiet(more)], line_h)?;
            planned.push(Planned {
                left,
                right: None,
                right_pill: false,
                sub: None,
                dot: None,
                badge: None,
                key: None,
                ask: None,
                busy: false,
            });
        }
        Ok(planned)
    }

    fn plan_agenda(&self, slots: &[Slot], line_h: f32) -> Result<Block> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let chip_h = (ROW_CHIP_H * s).round();
        let text = |text: String, bold: bool, color: Rgba| self.painter.line(&[draw::Item::Text { text, bold, color }], line_h);
        let mut days = Vec::new();
        for slot in slots.iter().filter(|slot| slot.all_day) {
            days.push(PlannedAllDay {
                line: self.painter.line(&[draw::Item::SmallBold(clip(&slot.name, LABEL_LIMIT), p.ink2)], (DAY_CHIP_H * s).round())?,
                key: slot.key.clone(),
            });
        }
        let timed: Vec<&Slot> = slots.iter().filter(|slot| !slot.all_day).collect();
        let lane = self.plan_lane(&timed)?;
        let shown: Vec<&Slot> = timed.iter().copied().take(ROWS).collect();
        let (spotlight, rest) = if let Some(first) = shown.first().copied().filter(|slot| slot.featured) {
            let eyebrow_label = if first.live { "NOW" } else { "UP NEXT" };
            let eyebrow = self.painter.line(&[draw::Item::SmallBold(eyebrow_label.into(), p.ink2)], small)?;
            let range_str = if !first.range.is_empty() {
                format!("\u{b7} {}", first.range)
            } else if !first.when.is_empty() {
                format!("\u{b7} {}", first.when)
            } else {
                String::new()
            };
            let range = (!range_str.is_empty()).then(|| self.painter.line(&[draw::Item::Small(range_str, p.ink3)], small)).transpose()?;
            let chip_str = if first.live {
                "Live"
            } else if !first.note.is_empty() && first.note != first.place {
                &first.note
            } else {
                &first.when
            };
            let chip_ink = if first.hot { p.amber } else { p.ink };
            let chip = (!chip_str.is_empty())
                .then(|| self.painter.line(&[draw::Item::SmallBold(clip(chip_str, TILE_TEXT_LIMIT), chip_ink)], chip_h))
                .transpose()?;
            let name = text(clip(&first.name, NAME_LIMIT), true, p.ink)?;
            let place = (!first.place.is_empty())
                .then(|| self.painter.line(&[draw::Item::Small(clip(&first.place, TILE_TEXT_LIMIT), p.ink2)], small))
                .transpose()?;
            let join =
                first.joinable.then(|| self.painter.line(&[draw::Item::SmallBold("Join \u{2197}".into(), p.ink2)], small)).transpose()?;
            (
                Some(PlannedSpotlight {
                    key: first.key.clone(),
                    eyebrow,
                    range,
                    chip,
                    name,
                    place,
                    join,
                    live: first.live,
                    hot: first.hot,
                }),
                &shown[1..],
            )
        } else {
            (None, &shown[..])
        };
        let mut planned = Vec::with_capacity(rest.len());
        for slot in rest {
            let note = match slot.note.is_empty() {
                true => None,
                false if slot.hot => Some(self.painter.line(&[draw::Item::SmallBold(clip(&slot.note, TILE_TEXT_LIMIT), p.amber)], chip_h)?),
                false => Some(self.painter.line(&[draw::Item::Small(clip(&slot.note, TILE_TEXT_LIMIT), p.ink3)], small)?),
            };
            planned.push(PlannedSlot {
                when: self.painter.line(&[draw::Item::Small(slot.when.clone(), p.ink2)], small)?,
                name: text(clip(&slot.name, NAME_LIMIT), true, p.ink)?,
                note,
                hot: slot.hot,
                key: slot.key.clone(),
            });
        }
        let later = (spotlight.is_some() && !planned.is_empty())
            .then(|| self.painter.line(&[draw::Item::SmallBold("Later today".into(), p.ink3)], small))
            .transpose()?;
        let more = match timed.len() > ROWS {
            true => Some(self.painter.line(&[draw::Item::Small(format!("+{} more", timed.len() - ROWS), p.ink3)], small)?),
            false => None,
        };
        Ok(Block::Agenda(Box::new(PlannedAgenda { days, lane, spotlight, later, slots: planned, more })))
    }

    fn plan_lane(&self, timed: &[&Slot]) -> Result<Option<PlannedLane>> {
        let now = epoch() as i64;
        let spans: Vec<(i64, i64)> = timed.iter().filter_map(|slot| slot.span).collect();
        let busy = busy(&spans, now, AGENDA_WINDOW);
        if busy.is_empty() {
            return Ok(None);
        }
        let Some(wall) = zone::wall(None, now) else {
            return Ok(None);
        };
        let hour24 = zone::hour24();
        let height = (LANE_LABEL * self.scale).round();
        let mut hours = Vec::new();
        for offset in hours_ahead(i64::from(wall.minute * 60 + wall.second), AGENDA_WINDOW) {
            let Some(at) = zone::wall(None, now + offset) else {
                continue;
            };
            let line = self.painter.line(&[draw::Item::Small(hour_label(at.hour, hour24), self.palette.ink3)], height)?;
            hours.push((offset as f32 / AGENDA_WINDOW as f32, line));
        }
        let now_label = self.painter.line(&[draw::Item::Small("Now".into(), self.palette.ink3)], height)?;
        Ok(Some(PlannedLane { busy, hours, now_label }))
    }

    fn plan_notes(&self, notes: &[Note], line_h: f32) -> Result<Block> {
        let p = self.palette;
        let room = ((NOTES_WIDTH - PAD * 2.0 - BULLET) * self.scale).round();
        let mut planned = Vec::new();
        for note in notes {
            let line = match note.heading {
                true => self.painter.line(&[draw::Item::SmallBold(note.text.clone(), p.ink2)], line_h)?,
                false => self.painter.block(&note.text, false, p.ink, room)?,
            };
            let key = Some(note.key.clone()).filter(|key| !key.is_empty());
            planned.push(PlannedNote { line, heading: note.heading, key });
        }
        let dot = self.painter.block("\u{2022}", false, p.ink3, (BULLET * self.scale).round())?;
        Ok(Block::Notes(planned, dot))
    }

    fn plan_tiles(&self, tiles: &[Tile]) -> Result<Vec<PlannedTile>> {
        let s = self.scale;
        let p = self.palette;
        let small = (TILE_SMALL * s).ceil();
        let big = (TILE_BIG * s).ceil();
        let mut planned = Vec::new();
        for tile in tiles {
            let dot = tone_dot(tile.tone, &p);
            let note = match tile.note.is_empty() {
                true => None,
                false => {
                    let text = clip(&tile.note, TILE_TEXT_LIMIT);
                    Some(self.plan_figure(format!("{}|note", tile.key), text, Face::Small, p.ink3, small)?)
                }
            };
            let mut label = vec![draw::Item::SmallBold(clip(&tile.label, TILE_TEXT_LIMIT), p.ink2)];
            if dot.is_some() {
                label.push(draw::Item::Slot(DOT_SLOT));
            }
            planned.push(PlannedTile {
                key: tile.key.clone(),
                label: self.painter.line(&label, small)?,
                value: self.plan_figure(format!("{}|value", tile.key), clip(&tile.value, TILE_TEXT_LIMIT), Face::Big, p.ink, big)?,
                note,
                dot,
                clickable: tile.clickable,
            });
        }
        Ok(planned)
    }

    fn plan_player(&self, player: &Player, line_h: f32) -> Result<PlannedPlayer> {
        let s = self.scale;
        let p = self.palette;
        let text = |text: &str, bold: bool, color: Rgba| {
            self.painter.line(&[draw::Item::Text { text: clip(text, TRACK_LIMIT), bold, color }], line_h)
        };
        let small = |text: String, color: Rgba| self.painter.line(&[draw::Item::Small(text, color)], (TIME_H * s).ceil());
        let length = match player.timeline {
            Some(timeline) => Some(small(elapsed(timeline.length), p.ink3)?),
            None => None,
        };
        let toggle = match player.playing {
            true => Symbol::Pause,
            false => Symbol::Play,
        };
        let keys = [
            self.painter.symbol(Symbol::Previous, (KEY_GLYPH * s).round(), p.ink)?,
            self.painter.symbol(toggle, (PLAY_GLYPH * s).round(), p.primary_ink)?,
            self.painter.symbol(Symbol::Next, (KEY_GLYPH * s).round(), p.ink)?,
        ];
        let level = player.volume.unwrap_or(0.0);
        let speaker = match (player.muted, level) {
            (true, _) => Symbol::Muted,
            (false, level) if level <= 0.0 => Symbol::Speaker(0),
            (false, level) if level < LOUD => Symbol::Speaker(1),
            _ => Symbol::Speaker(2),
        };
        let percent = |level: f32| format!("{}%", (level * 100.0).round() as u32);
        let (level_line, level_room) = match player.volume {
            Some(volume) => {
                let room = self.painter.measure(&[draw::Item::Small(percent(1.0), p.ink3)])?;
                let shown = match player.muted {
                    true => "Muted".to_string(),
                    false => percent(volume),
                };
                let line = small(shown, p.ink3)?;
                let room = room.max(line.width);
                (Some(line), room)
            }
            None => (None, 0.0),
        };
        Ok(PlannedPlayer {
            player: player.clone(),
            art: self.art_line(player.art.as_ref())?,
            title: text(&player.title, true, p.ink)?,
            artist: self.painter.line(&[draw::Item::Small(clip(&player.artist, TRACK_LIMIT), p.ink2)], (TILE_SMALL * s).ceil())?,
            length,
            keys,
            speaker: self.painter.symbol(speaker, (SPEAKER_GLYPH * s).round(), p.ink2)?,
            level: level_line,
            level_room,
        })
    }

    fn art_line(&self, bytes: Option<&Arc<[u8]>>) -> Result<Option<draw::Line>> {
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        if let Some((known, line)) = self.art.borrow().as_ref() {
            if Arc::ptr_eq(known, bytes) {
                return Ok(line.clone());
            }
        }
        let s = self.scale;
        let line = match self.painter.art(bytes, (ART * s).round(), (ART_RADIUS * s).round()) {
            Ok(line) => Some(line),
            Err(e) => {
                note!("album art not drawn: {e:?}");
                None
            }
        };
        self.art.replace(Some((bytes.clone(), line.clone())));
        Ok(line)
    }

    fn plan_meters(&self, meters: &[Meter], line_h: f32) -> Result<Vec<PlannedMeter>> {
        let p = self.palette;
        let mut planned = Vec::new();
        for meter in meters {
            let key = if meter.key.is_empty() { format!("meter|{}", meter.label) } else { format!("meter|{}", meter.key) };
            let mut value = self.plan_figure(format!("{key}|value"), clip(&meter.value, TILE_TEXT_LIMIT), Face::Bold, p.ink, line_h)?;
            value.used = Some(meter.used);
            value.pending = meter.pending;
            planned.push(PlannedMeter {
                label: self.painter.line(&[draw::Item::SmallBold(clip(&meter.label, TILE_TEXT_LIMIT), p.ink2)], line_h)?,
                value,
                note: self.plan_figure(format!("{key}|note"), clip(&meter.note, TILE_TEXT_LIMIT), Face::Small, p.ink3, line_h)?,
                used: meter.used,
                pending: meter.pending,
            });
        }
        Ok(planned)
    }

    fn plan_switches(&self, switches: &[Check], line_h: f32) -> Result<Vec<PlannedSwitch>> {
        let ink = self.palette.ink;
        switches
            .iter()
            .map(|switch| {
                let text = draw::Item::Text { text: clip(&switch.label, LABEL_LIMIT), bold: false, color: ink };
                Ok(PlannedSwitch { key: switch.key.clone(), on: switch.on, label: self.painter.line(&[text], line_h)? })
            })
            .collect()
    }

    fn plan_compose(&self, compose: &Compose, line_h: f32) -> Result<PlannedCompose> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let width = (COMPOSE_WIDTH * s).round();
        let room = width - pad * 2.0 - (FIELD_PAD.X * s).round() * 2.0;
        let (text, at, caret_h) = match compose.draft.text.is_empty() {
            true => self.painter.field(&compose.hint, 0, p.ink3, room)?,
            false => self.painter.field(&compose.draft.text, compose.draft.caret, p.ink, room)?,
        };
        let label = |text: &str, bold: bool, ink: Rgba| draw::Item::Text { text: clip(text, CHECK_LIMIT), bold, color: ink };
        let mut checks = Vec::new();
        for check in &compose.checks {
            checks.push(self.painter.line(&[label(&check.label, false, p.ink)], line_h)?);
        }
        let ink = match compose.delivery {
            Delivery::Writing => p.primary_ink,
            Delivery::Sending | Delivery::Sent => p.ink2,
        };
        let button = self.painter.line(&[label(&clip(&compose.button, LABEL_LIMIT), true, ink)], line_h)?;
        let beside = width - pad * 2.0 - button.width - (BUTTON_PAD * s).round() * 2.0 - (BUTTON_GAP * s).round();
        let note = match compose.note.is_empty() {
            true => None,
            false => {
                let ink = match compose.warn {
                    true => p.amber,
                    false => p.ink3,
                };
                Some(self.painter.note(&compose.note, ink, beside)?)
            }
        };
        let mut thanks = None;
        if compose.delivery == Delivery::Sent {
            let room = width - pad * 2.0 - ((RESULT_ICON + RESULT_GAP) * s).round();
            let title = self.painter.heading(&clip(&compose.thanks.0, NAME_LIMIT), p.ink, room)?;
            let note = self.painter.note(&clip(&compose.thanks.1, RESULT_LIMIT), p.ink2, room)?;
            thanks = Some((title, note));
        }
        Ok(PlannedCompose { compose: compose.clone(), text, caret: (at, caret_h), checks, button, note, thanks })
    }

    #[allow(clippy::too_many_arguments)]
    fn compose(
        &self,
        sheet: &ContainerVisual,
        planned: PlannedCompose,
        top: f32,
        width: f32,
        spots: &mut Vec<Spot>,
        buttons: &mut Vec<Button>,
        field: &mut Option<Field>,
    ) -> Result<f32> {
        let s = self.scale;
        let p = self.palette;
        let pad = (PAD * s).round();
        let gap = (FIELD_GAP * s).round();
        let compose = &planned.compose;
        let writing = compose.delivery == Delivery::Writing;
        let mut y = top + gap;
        if let Some((title, note)) = &planned.thanks {
            let icon = (RESULT_ICON * s).round();
            let text_h = title.height + note.height;
            let block = icon.max(text_h);
            self.mark(sheet, true, Vector2::new(pad, y + ((block - icon) / 2.0).round()), icon)?;
            let left = pad + icon + (RESULT_GAP * s).round();
            let text_top = y + ((block - text_h) / 2.0).round();
            self.put(sheet, title, left, text_top)?;
            self.put(sheet, note, left, text_top + title.height)?;
            return Ok(y + block + gap);
        }

        let inset = Vector2::new((FIELD_PAD.X * s).round(), (FIELD_PAD.Y * s).round());
        let (at, caret_h) = planned.caret;
        let size = Vector2::new(width - pad * 2.0, planned.text.height.max(caret_h * FIELD_LINES).ceil() + inset.Y * 2.0);
        let holder = self.comp.CreateContainerVisual()?;
        holder.SetOffset(Vector3::new(pad, y, 0.0))?;
        holder.SetSize(size)?;
        sheet.Children()?.InsertAtTop(&holder)?;
        let radius = (FIELD_RADIUS * s).round();
        let edge = self.well(&holder, size, radius)?;
        self.put(&holder, &planned.text, inset.X, inset.Y)?;
        let caret = self.comp.CreateSpriteVisual()?;
        caret.SetBrush(&self.comp.CreateColorBrushWithColor(color(p.ink))?)?;
        caret.SetSize(Vector2::new((CARET * s).round().max(1.0), caret_h.round()))?;
        caret.SetOffset(Vector3::new((inset.X + at.X).round(), (inset.Y + at.Y).round(), 0.0))?;
        caret.SetOpacity(0.0)?;
        holder.Children()?.InsertAtTop(&caret)?;
        match writing {
            true => {
                spots.push(Spot { left: pad, top: y, width: size.X, height: size.Y, radius, hit: Some(Hit::Field(compose.key.clone())) });
                *field = Some(Field { key: compose.key.clone(), edge, caret });
            }
            false => {
                holder.SetOpacity(SENDING_DIM)?;
                let dim = self.comp.CreateScalarKeyFrameAnimation()?;
                dim.InsertKeyFrame(0.0, 1.0)?;
                dim.InsertKeyFrameWithEasingFunction(1.0, SENDING_DIM, &self.motion.ease)?;
                dim.SetDuration(ms(DIM_MS))?;
                holder.StartAnimation(h!("Opacity"), &dim)?;
                self.sweep(sheet, Vector2::new(pad + radius, y + size.Y - (SWEEP_H * s).round() * 2.0), size.X - radius * 2.0)?;
            }
        }
        y += size.Y + (SPACE * s).round();

        let row = (CHECK_ROW * s).round();
        let inset_x = (INSET * s).round();
        for (check, line) in compose.checks.iter().zip(&planned.checks) {
            let box_size = (CHECK_BOX * s).round();
            self.tick_box(sheet, Vector2::new(pad, y + ((row - box_size) / 2.0).round()), box_size, check.on)?;
            self.put(sheet, line, pad + box_size + (TEXT_GAP * s).round(), y + ((row - line.height) / 2.0).round())?;
            if writing {
                spots.push(Spot {
                    left: inset_x,
                    top: y,
                    width: width - inset_x * 2.0,
                    height: row,
                    radius: (ROW_RADIUS * s).round(),
                    hit: Some(Hit::Press(check.key.clone())),
                });
            }
            y += row;
        }

        y += (SPACE * s).round();
        let height = (BUTTON_H * s).round();
        let w = (planned.button.width + (BUTTON_PAD * s).round() * 2.0).ceil();
        let x = width - pad - w;
        let row_h = height.max(planned.note.as_ref().map_or(0.0, |note| note.height));
        let (visual, brush) = self.plate(
            sheet,
            Vector2::new(x, y + ((row_h - height) / 2.0).round()),
            Vector2::new(w, height),
            height / 2.0,
            fill(p.light, writing, false),
            (!writing).then_some(p.hair),
        )?;
        self.put(
            &visual.cast()?,
            &planned.button,
            ((w - planned.button.width) / 2.0).round(),
            ((height - planned.button.height) / 2.0).round(),
        )?;
        if writing {
            let hit = Hit::Submit(compose.key.clone());
            buttons.push(Button {
                left: x,
                top: y,
                width: w,
                height,
                hit,
                primary: true,
                on: false,
                held: false,
                brush,
                visual,
                springing: None,
            });
        }
        if let Some(note) = &planned.note {
            self.put(sheet, note, pad, y + ((row_h - note.height) / 2.0).round())?;
        }
        Ok(y + row_h)
    }

    fn well(&self, holder: &ContainerVisual, size: Vector2, radius: f32) -> Result<CompositionColorBrush> {
        let hair = self.scale.max(1.0).round();
        let shape = self.comp.CreateRoundedRectangleGeometry()?;
        shape.SetSize(size)?;
        shape.SetCornerRadius(Vector2::new(radius, radius))?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&shape)?;
        fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(self.palette.well)?)?;
        let line = self.comp.CreateRoundedRectangleGeometry()?;
        line.SetOffset(Vector2::new(hair / 2.0, hair / 2.0))?;
        line.SetSize(Vector2::new(size.X - hair, size.Y - hair))?;
        line.SetCornerRadius(Vector2::new(radius - hair / 2.0, radius - hair / 2.0))?;
        let edge = self.comp.CreateColorBrushWithColor(self.palette.well_edge)?;
        let stroke = self.comp.CreateSpriteShapeWithGeometry(&line)?;
        stroke.SetStrokeBrush(&edge)?;
        stroke.SetStrokeThickness(hair)?;
        let v = self.comp.CreateShapeVisual()?;
        v.SetSize(size)?;
        v.Shapes()?.Append(&fill)?;
        v.Shapes()?.Append(&stroke)?;
        holder.Children()?.InsertAtTop(&v)?;
        Ok(edge)
    }

    fn tick_box(&self, sheet: &ContainerVisual, at: Vector2, size: f32, on: bool) -> Result<()> {
        let p = self.palette;
        let radius = (CHECK_RADIUS * self.scale).round();
        let (tone, edge) = match on {
            true => (color(p.ink), None),
            false => (p.well, Some(p.well_edge)),
        };
        let (visual, _) = self.plate(sheet, at, Vector2::new(size, size), radius, tone, edge)?;
        if !on {
            return Ok(());
        }
        let k = size / CHECK_BOX;
        let brush = self.comp.CreateColorBrushWithColor(color(p.primary_ink))?;
        for [from, to] in TICK {
            let line = self.comp.CreateLineGeometry()?;
            line.SetStart(Vector2::new(from.0 * k, from.1 * k))?;
            line.SetEnd(Vector2::new(to.0 * k, to.1 * k))?;
            let stroke = self.comp.CreateSpriteShapeWithGeometry(&line)?;
            stroke.SetStrokeBrush(&brush)?;
            stroke.SetStrokeThickness(1.8 * k)?;
            stroke.SetStrokeStartCap(CompositionStrokeCap::Round)?;
            stroke.SetStrokeEndCap(CompositionStrokeCap::Round)?;
            visual.Shapes()?.Append(&stroke)?;
        }
        Ok(())
    }

    fn sweep(&self, sheet: &ContainerVisual, at: Vector2, length: f32) -> Result<()> {
        let thick = (SWEEP_H * self.scale).round().max(1.0);
        let lane = self.comp.CreateContainerVisual()?;
        lane.SetOffset(Vector3::new(at.X, at.Y, 0.0))?;
        lane.SetSize(Vector2::new(length, thick))?;
        lane.SetClip(&self.comp.CreateInsetClip()?)?;
        sheet.Children()?.InsertAtTop(&lane)?;
        let span = (length * SWEEP).round();
        let ink = self.palette.ink;
        let bar = self.comp.CreateSpriteVisual()?;
        bar.SetBrush(&self.comp.CreateColorBrushWithColor(color(Rgba(ink.0, ink.1, ink.2, 0.7)))?)?;
        bar.SetSize(Vector2::new(span, thick))?;
        bar.SetOffset(Vector3::new(((length - span) / 2.0).round(), 0.0, 0.0))?;
        lane.Children()?.InsertAtTop(&bar)?;
        let run = self.comp.CreateScalarKeyFrameAnimation()?;
        run.InsertKeyFrame(0.0, -span)?;
        run.InsertKeyFrameWithEasingFunction(1.0, length, &self.motion.ease)?;
        run.SetDuration(ms(SWEEP_MS))?;
        run.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        bar.StartAnimation(h!("Offset.X"), &run)
    }

    fn put(&self, sheet: &ContainerVisual, line: &draw::Line, x: f32, y: f32) -> Result<()> {
        self.sprite(sheet, line, x, y).map(|_| ())
    }

    fn sprite(&self, sheet: &ContainerVisual, line: &draw::Line, x: f32, y: f32) -> Result<SpriteVisual> {
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        sprite.SetSize(Vector2::new(line.width, line.height))?;
        sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
        sheet.Children()?.InsertAtTop(&sprite)?;
        Ok(sprite)
    }

    fn rule(&self, sheet: &ContainerVisual, left: f32, top: f32, width: f32) -> Result<()> {
        let hair = self.scale.max(1.0).round();
        let rule = self.comp.CreateSpriteVisual()?;
        rule.SetBrush(&self.comp.CreateColorBrushWithColor(self.palette.hair)?)?;
        rule.SetSize(Vector2::new(width, hair))?;
        rule.SetOffset(Vector3::new(left, top, 0.0))?;
        sheet.Children()?.InsertAtTop(&rule)
    }

    fn disc(&self, sheet: &ContainerVisual, at: Vector2, size: f32) -> Result<ShapeVisual> {
        let (visual, _) = self.plate(sheet, at, Vector2::new(size, size), size / 2.0, self.palette.glow, None)?;
        visual.SetOpacity(0.0)?;
        Ok(visual)
    }

    fn plate(
        &self,
        sheet: &ContainerVisual,
        at: Vector2,
        size: Vector2,
        radius: f32,
        tone: Color,
        edge: Option<Color>,
    ) -> Result<(ShapeVisual, CompositionColorBrush)> {
        let shape = self.comp.CreateRoundedRectangleGeometry()?;
        shape.SetSize(size)?;
        shape.SetCornerRadius(Vector2::new(radius, radius))?;
        let brush = self.comp.CreateColorBrushWithColor(tone)?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&shape)?;
        fill.SetFillBrush(&brush)?;
        let v = self.comp.CreateShapeVisual()?;
        v.SetSize(size)?;
        v.SetOffset(Vector3::new(at.X.round(), at.Y.round(), 0.0))?;
        v.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
        v.Shapes()?.Append(&fill)?;
        if let Some(edge) = edge {
            let hair = self.scale.max(1.0).round();
            let line = self.comp.CreateRoundedRectangleGeometry()?;
            line.SetOffset(Vector2::new(hair / 2.0, hair / 2.0))?;
            line.SetSize(Vector2::new(size.X - hair, size.Y - hair))?;
            line.SetCornerRadius(Vector2::new(radius - hair / 2.0, radius - hair / 2.0))?;
            let stroke = self.comp.CreateSpriteShapeWithGeometry(&line)?;
            stroke.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(edge)?)?;
            stroke.SetStrokeThickness(hair)?;
            v.Shapes()?.Append(&stroke)?;
        }
        sheet.Children()?.InsertAtTop(&v)?;
        Ok((v, brush))
    }

    fn tint(&self, brush: &CompositionColorBrush, to: Color) -> Result<()> {
        let change = self.comp.CreateColorKeyFrameAnimation()?;
        change.InsertKeyFrameWithEasingFunction(1.0, to, &self.motion.ease)?;
        change.SetDuration(ms(120))?;
        brush.StartAnimation(h!("Color"), &change)
    }

    fn dot(&self, sheet: &ContainerVisual, x: f32, mid: f32, tone: Rgba, breathe: bool) -> Result<()> {
        let r = (DOT * self.scale / 2.0).round();
        let circle = self.comp.CreateEllipseGeometry()?;
        circle.SetCenter(Vector2::new(r, r))?;
        circle.SetRadius(Vector2::new(r, r))?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
        fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(color(tone))?)?;
        let v = self.comp.CreateShapeVisual()?;
        v.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
        let left = x + (DOT_SLOT * self.scale - r * 2.0) / 2.0;
        v.SetOffset(Vector3::new(left.round(), (mid - r).round(), 0.0))?;
        v.Shapes()?.Append(&fill)?;
        sheet.Children()?.InsertAtTop(&v)?;
        if !breathe {
            return Ok(());
        }
        self.breathe(&v.cast()?)
    }

    fn badge(&self, sheet: &ContainerVisual, line: &draw::Line, x: f32, y: f32, breathe: bool) -> Result<()> {
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        sprite.SetSize(Vector2::new(line.width, line.height))?;
        let left = x + (DOT_SLOT * self.scale - line.width) / 2.0;
        sprite.SetOffset(Vector3::new(left.round(), y.round(), 0.0))?;
        sheet.Children()?.InsertAtTop(&sprite)?;
        if !breathe {
            return Ok(());
        }
        self.breathe(&sprite.cast()?)
    }

    fn breathe(&self, target: &CompositionObject) -> Result<()> {
        let beat = self.comp.CreateScalarKeyFrameAnimation()?;
        beat.InsertKeyFrame(0.0, 1.0)?;
        beat.InsertKeyFrame(0.5, 0.35)?;
        beat.InsertKeyFrame(1.0, 1.0)?;
        beat.SetDuration(ms(1600))?;
        beat.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        target.StartAnimation(h!("Opacity"), &beat)
    }
}

fn compose_of(content: Option<&Content>) -> Option<&Compose> {
    content?.sections.iter().find_map(|section| match section {
        Section::Compose(compose) => Some(compose.as_ref()),
        _ => None,
    })
}

fn delivered(content: Option<&Content>) -> bool {
    compose_of(content).is_some_and(|compose| compose.delivery == Delivery::Sent)
}

fn fill(light: bool, primary: bool, hot: bool) -> Color {
    match (light, primary, hot) {
        (false, true, false) => argb(255, 255, 255, 255),
        (false, true, true) => argb(255, 230, 230, 235),
        (false, false, false) => argb(26, 255, 255, 255),
        (false, false, true) => argb(44, 255, 255, 255),
        (true, true, false) => argb(255, 17, 24, 39),
        (true, true, true) => argb(255, 34, 44, 62),
        (true, false, false) => argb(18, 15, 23, 42),
        (true, false, true) => argb(34, 15, 23, 42),
    }
}

fn elapsed(at: Duration) -> String {
    let seconds = at.as_secs();
    if seconds >= 3600 {
        return format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
    }
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn fraction(x: f32, left: f32, width: f32) -> f32 {
    ((x - left) / width.max(1.0)).clamp(0.0, 1.0)
}

fn waiting(waited: Duration) -> String {
    let seconds = waited.as_secs();
    format!("Waiting {}:{:02}", seconds / 60, seconds % 60)
}

fn busy(spans: &[(i64, i64)], now: i64, window: i64) -> Vec<Busy> {
    let seen: Vec<(i64, i64)> = spans.iter().copied().filter(|(start, end)| *start < now + window && *end > now).collect();
    let Some(first) = seen.iter().map(|(start, _)| *start).min() else {
        return Vec::new();
    };
    let at = |time: i64| (time - now).clamp(0, window) as f32 / window as f32;
    let mut marked = false;
    let mut busy = Vec::new();
    for (start, end) in seen {
        let next = !marked && start == first;
        marked |= next;
        busy.push(Busy { from: at(start), to: at(end), next });
    }
    busy
}

fn reached(at: f32) -> f32 {
    1.0 - (1.0 - at.clamp(0.0, 1.0)).cbrt()
}

fn hours_ahead(into_hour: i64, window: i64) -> Vec<i64> {
    let mut at = HOUR_S - into_hour.rem_euclid(HOUR_S);
    let mut hours = Vec::new();
    while at <= window {
        hours.push(at);
        at += HOUR_S;
    }
    hours
}

fn hour_label(hour: u32, hour24: bool) -> String {
    if hour24 {
        return format!("{hour:02}:00");
    }
    let twelve = match hour % 12 {
        0 => 12,
        other => other,
    };
    let half = match hour < 12 {
        true => "AM",
        false => "PM",
    };
    format!("{twelve} {half}")
}

fn fitting(widths: &[f32], gap: f32, room: f32, more: f32) -> usize {
    let total = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    if total <= room {
        return widths.len();
    }
    let mut used = 0.0;
    let mut count = 0;
    for width in widths {
        if used + width + gap + more > room {
            break;
        }
        used += width + gap;
        count += 1;
    }
    count
}

fn chip_text(text: &str, color: Rgba) -> draw::Item {
    draw::Item::Text { text: text.to_string(), bold: true, color }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum DetailFit {
    Distinct,
    Exact,
    Clipped,
}

fn detail_fit(detail: &str, activity: Option<&str>) -> DetailFit {
    let Some(activity) = activity else {
        return DetailFit::Distinct;
    };
    let flat = clip(activity, ACTIVITY_LIMIT);
    if detail == flat {
        return DetailFit::Exact;
    }
    if let Some(prefix) = detail.strip_suffix('\u{2026}') {
        if !prefix.is_empty() && flat.starts_with(prefix) {
            return DetailFit::Clipped;
        }
    }
    DetailFit::Distinct
}

pub fn clip(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    let mut cut: String = flat.chars().take(limit - 1).collect();
    cut.push('\u{2026}');
    cut
}

fn own_badge(item: &Item, logos: &[Arc<Icon>]) -> Option<(Arc<Icon>, Rgba)> {
    let (icon, ink) = item.status.parts.iter().find_map(|part| match part {
        Part::Glyph(Glyph::Icon(icon), ink) => Some((icon.clone(), *ink)),
        _ => None,
    })?;
    if logos.iter().any(|logo| Arc::ptr_eq(logo, &icon)) {
        return None;
    }
    Some((icon, ink))
}

fn badge_tint(item: &Item, tone: Rgba, ink: Rgba) -> Rgba {
    match (item.status.tone, item.busy) {
        (Tone::Calm, false) => ink,
        _ => tone,
    }
}

fn state(item: &Item, p: &Palette) -> (Rgba, bool) {
    if let Some(dot) = tone_dot(item.status.tone, p) {
        return dot;
    }
    if item.busy {
        return (p.busy_dot, true);
    }
    let done = item.status.parts.iter().any(|part| matches!(part, Part::Glyph(Glyph::Check, _)));
    if done {
        return (GREEN, false);
    }
    (p.idle_dot, false)
}

fn tone_dot(tone: Tone, p: &Palette) -> Option<(Rgba, bool)> {
    match tone {
        Tone::Attention => Some((p.amber, true)),
        Tone::Alert => Some((LIMIT_RED, false)),
        Tone::Success => Some((GREEN, false)),
        Tone::Calm => None,
    }
}

fn tinted(tone: Rgba, alpha: f32) -> Color {
    color(Rgba(tone.0, tone.1, tone.2, tone.3 * alpha))
}

fn record_seen(spots: &[Spot], content: Option<&Content>, seen: &mut Vec<String>) {
    let mut push = |key: &str| {
        if !key.is_empty() && !seen.iter().any(|existing| existing == key) {
            seen.push(key.to_string());
        }
    };
    for spot in spots {
        if let Some(Hit::Open(key)) = &spot.hit {
            push(key);
        }
    }
    let Some(content) = content else {
        return;
    };
    for section in &content.sections {
        collect_section_keys(section, &mut push);
    }
}

fn collect_section_keys(section: &Section, push: &mut impl FnMut(&str)) {
    match section {
        Section::Hero(hero) => push(&hero.key),
        Section::Weather(weather) => push(&weather.key),
        Section::Phases(phases) => push(&phases.key),
        Section::Checklist(list) => {
            for item in &list.items {
                push(&item.key);
            }
        }
        Section::Callout(callout) => push(&callout.key),
        Section::Bars(bars) => {
            for row in &bars.rows {
                push(&row.key);
            }
        }
        Section::Strip(strip) => push(&strip.key),
        Section::Tiles(tiles) => {
            for tile in tiles {
                push(&tile.key);
            }
        }
        Section::Meters(meters) => {
            for meter in meters {
                push(&meter.key);
            }
        }
        Section::Notes(notes) => {
            for note in notes {
                push(&note.key);
            }
        }
        Section::Sample(sample) => {
            for inner in &sample.sections {
                collect_section_keys(inner, push);
            }
        }
        _ => {}
    }
}

fn tile_columns(count: usize) -> usize {
    if count == 4 {
        2
    } else {
        count.clamp(1, TILE_COLUMNS)
    }
}

fn color_to_rgba(c: Color) -> Rgba {
    Rgba(c.R as f32 / 255.0, c.G as f32 / 255.0, c.B as f32 / 255.0, c.A as f32 / 255.0)
}

fn accent_colors(accent: Option<Rgba>, p: &Palette) -> (Rgba, Color, Color) {
    let Some(c) = accent else {
        return (p.ink, p.chip, p.bar_fill);
    };
    let lum = 0.2126 * c.0 + 0.7152 * c.1 + 0.0722 * c.2;
    let badge_ink = match p.light && lum > 0.45 {
        true => Rgba(c.0 * 0.62, c.1 * 0.62, c.2 * 0.62, 1.0),
        false => Rgba(c.0, c.1, c.2, 1.0),
    };
    let bar_rgba = match p.light && lum > 0.55 {
        true => Rgba(c.0 * 0.72, c.1 * 0.72, c.2 * 0.72, 1.0),
        false => Rgba(c.0, c.1, c.2, 1.0),
    };
    let badge_bg = tinted(c, if p.light { 0.16 } else { 0.18 });
    (badge_ink, badge_bg, color(bar_rgba))
}

fn spark_bar_w(n: usize, s: f32) -> f32 {
    let room = SPARK_W - SPARK_GAP * n.saturating_sub(1) as f32;
    ((room / n.max(1) as f32).clamp(SPARK_BAR_W, SPARK_BAR_MAX_W) * s).round()
}

fn glow_radius(radius: f32, width: f32, height: f32) -> f32 {
    radius.max(0.0).min(width / 2.0).min(height / 2.0)
}

fn note_band(y: f32, text_height: f32, pad_y: f32) -> (f32, f32) {
    (y + pad_y, text_height + pad_y * 2.0)
}

fn row_line_y(start: f32, height: f32, line_h: f32, sub_gap: Option<f32>) -> f32 {
    match sub_gap {
        Some(gap) => (start + (height - line_h * 2.0 - gap) / 2.0).round(),
        None => (start + (height - line_h) / 2.0).round(),
    }
}

fn dress(comp: &Compositor, scale: f32, tint: Color) -> Result<(ContainerVisual, ShapeVisual, CompositionRoundedRectangleGeometry)> {
    let holder = comp.CreateContainerVisual()?;
    let shape = comp.CreateRoundedRectangleGeometry()?;
    let r = (ROW_RADIUS * scale).round();
    shape.SetCornerRadius(Vector2::new(r, r))?;
    let fill = comp.CreateSpriteShapeWithGeometry(&shape)?;
    fill.SetFillBrush(&comp.CreateColorBrushWithColor(tint)?)?;
    let glow = comp.CreateShapeVisual()?;
    glow.Shapes()?.Append(&fill)?;
    glow.SetOpacity(0.0)?;
    holder.Children()?.InsertAtTop(&glow)?;
    Ok((holder, glow, shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_states_where_the_card_clips() {
        let guide = include_str!("../../GUIDELINES.md");
        let clips = format!(
            "{} characters on the island, {NAME_LIMIT} for a card row's name or an agenda line's name, {TILE_TEXT_LIMIT} for an agenda line's note and for each line of a tile, {ACTIVITY_LIMIT} for a row's second line or a heads-up's line",
            crate::status::TEXT_LIMIT
        );
        assert!(guide.contains(&clips), "GUIDELINES.md no longer says \"{clips}\": make the guide match the code");
        let rows = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight"][ROWS];
        assert!(guide.contains(&format!("Shows {rows} agenda lines")), "GUIDELINES.md gives another number of agenda lines than {ROWS}");
        let hours = AGENDA_WINDOW / HOUR_S;
        assert!(
            guide.contains(&format!("the next {hours} hours as a strip")),
            "GUIDELINES.md gives another agenda strip than {hours} hours"
        );
    }

    fn tokens(doc: &str) -> String {
        doc.replace("\r\n", "\n").split("---").nth(1).unwrap().to_string()
    }

    fn token(group: &str, name: &str) -> String {
        let front = tokens(include_str!("../../DESIGN.md"));
        let block = front.split(&format!("\n{group}:\n")).nth(1).unwrap_or_else(|| panic!("DESIGN.md has no {group}"));
        let line = block
            .lines()
            .take_while(|line| line.starts_with(' '))
            .map(str::trim)
            .find(|line| line.starts_with(&format!("{name}:")))
            .unwrap_or_else(|| panic!("DESIGN.md has no {group}.{name}"));
        line.split('"').nth(1).unwrap().to_string()
    }

    fn hex(color: Rgba) -> String {
        let byte = |channel: f32| (channel * 255.0).round() as u8;
        format!("#{:02X}{:02X}{:02X}", byte(color.0), byte(color.1), byte(color.2))
    }

    #[test]
    fn the_design_doc_names_the_colours_and_radii_the_card_draws() {
        for (name, color) in
            [("tint-wait", AMBER), ("waiting-amber", AMBER), ("tint-done", GREEN), ("finished-green", GREEN), ("limit-red", LIMIT_RED)]
        {
            assert_eq!(token("colors", name), hex(color), "DESIGN.md colors.{name} differs from the code");
        }
        assert_eq!(token("rounded", "head"), format!("{RADIUS}px"), "DESIGN.md rounded.head differs from the card's RADIUS");
        assert_eq!(token("rounded", "command"), format!("{CODE_RADIUS}px"), "DESIGN.md rounded.command differs from CODE_RADIUS");
        assert_eq!(
            tokens(include_str!("../../.impeccable/design-full.md")),
            tokens(include_str!("../../DESIGN.md")),
            "the tokens in .impeccable/design-full.md differ from DESIGN.md's"
        );
    }

    #[test]
    fn times_read_as_minutes_and_hours() {
        assert_eq!(elapsed(Duration::from_secs(7)), "0:07");
        assert_eq!(elapsed(Duration::from_secs(222)), "3:42");
        assert_eq!(elapsed(Duration::from_secs(3_725)), "1:02:05");
    }

    #[test]
    fn a_slider_reads_the_pointer_as_a_fraction_of_its_bar() {
        assert_eq!(fraction(150.0, 100.0, 200.0), 0.25);
        assert_eq!(fraction(20.0, 100.0, 200.0), 0.0);
        assert_eq!(fraction(400.0, 100.0, 200.0), 1.0);
    }

    #[test]
    fn clip_flattens_and_cuts() {
        assert_eq!(clip("cargo  build\n --release", 40), "cargo build --release");
        let cut = clip("Run the stand-in inbox to preview the panel", 12);
        assert_eq!(cut.chars().count(), 12);
        assert!(cut.ends_with('\u{2026}'));
    }

    #[test]
    fn content_items_come_from_every_row_section() {
        let item = |key: &str| Item {
            key: key.into(),
            status: crate::status::Status::new(Tone::Calm, Vec::new()),
            busy: false,
            source: "",
            name: String::new(),
            activity: None,
            ask: None,
        };
        let tile = Tile { key: "t".into(), label: "a".into(), value: "b".into(), note: "c".into(), tone: Tone::Calm, clickable: false };
        let content = Content {
            head: Vec::new(),
            logos: Vec::new(),
            tail: Vec::new(),
            sections: vec![Section::Rows(vec![item("a")]), Section::Tiles(vec![tile]), Section::Rows(vec![item("b")])],
            gear: false,
            asked: None,
            pager: None,
            noted: None,
            floor: 0.0,
            steady: false,
        };
        let keys: Vec<String> = content.items().into_iter().map(|i| i.key).collect();
        assert_eq!(keys, ["a", "b"]);
    }

    #[test]
    fn a_row_with_its_own_icon_shows_it_in_place_of_the_dot() {
        let logo = Icon::built("M0 0H10V10Z", crate::icon::Rule::NonZero);
        let own = Icon::built("M0 0H10V10H0Z", crate::icon::Rule::NonZero);
        let orange = Rgba(1.0, 0.5, 0.0, 1.0);
        let row = |icon: &Arc<Icon>, tone: Tone, busy: bool| Item {
            key: "r".into(),
            status: crate::status::Status::new(tone, vec![Part::Glyph(Glyph::Icon(icon.clone()), orange), Part::Title("Routine".into())]),
            busy,
            source: "",
            name: String::new(),
            activity: None,
            ask: None,
        };
        let logos = [logo.clone()];
        assert!(own_badge(&row(&logo, Tone::Calm, false), &logos).is_none());
        let Some((shown, ink)) = own_badge(&row(&own, Tone::Calm, false), &logos) else {
            panic!("the row's own icon is not shown");
        };
        assert!(Arc::ptr_eq(&shown, &own));
        assert_eq!(ink, orange);
        let p = Palette::new(false);
        let ran = row(&own, Tone::Success, false);
        assert_eq!(badge_tint(&ran, state(&ran, &p).0, orange), GREEN);
        let running = row(&own, Tone::Calm, true);
        assert_eq!(badge_tint(&running, state(&running, &p).0, orange), p.busy_dot);
        let idle = row(&own, Tone::Calm, false);
        assert_eq!(badge_tint(&idle, state(&idle, &p).0, orange), orange);
    }

    #[test]
    fn the_waiting_chip_counts_minutes_and_seconds() {
        assert_eq!(waiting(Duration::from_millis(900)), "Waiting 0:00");
        assert_eq!(waiting(Duration::from_secs(65)), "Waiting 1:05");
        assert_eq!(waiting(Duration::from_secs(3600)), "Waiting 60:00");
    }

    #[test]
    fn light_and_dark_palettes_flip_ink_polarity() {
        let dark = Palette::new(false);
        let light = Palette::new(true);
        assert!(dark.ink.0 > 0.9);
        assert!(light.ink.0 < 0.2);
        assert_eq!(fill(false, true, false), argb(255, 255, 255, 255));
        assert_eq!(fill(true, true, false), argb(255, 17, 24, 39));
    }

    #[test]
    fn detail_fit_deduplicates_matching_activity_lines() {
        assert_eq!(detail_fit("working 3m", Some("2/3 \u{b7} Write the fix")), DetailFit::Distinct);
        assert_eq!(detail_fit("Editing card.rs", Some("Editing card.rs")), DetailFit::Exact);
        assert_eq!(
            detail_fit("2/4 \u{b7} Finish and \u{2026}", Some("2/4 \u{b7} Finish and test Optical Marble Tier 1")),
            DetailFit::Clipped
        );
        assert_eq!(detail_fit("working", None), DetailFit::Distinct);
    }

    #[test]
    fn bright_accents_darken_on_light_cards_for_contrast() {
        let dark = Palette::new(false);
        let light = Palette::new(true);
        let bright = Rgba(0.95, 0.92, 0.25, 1.0);
        let (d_ink, _, d_bar) = accent_colors(Some(bright), &dark);
        let (l_ink, _, l_bar) = accent_colors(Some(bright), &light);
        assert_eq!(d_ink, bright);
        assert!(l_ink.1 < bright.1);
        assert!(l_bar.G < d_bar.G);
        let (none_ink, none_bg, none_bar) = accent_colors(None, &dark);
        assert_eq!(none_ink, dark.ink);
        assert_eq!(none_bg, dark.chip);
        assert_eq!(none_bar, dark.bar_fill);
    }

    #[test]
    fn seen_tracks_non_clickable_hero_and_bars() {
        let content = Content {
            head: Vec::new(),
            logos: Vec::new(),
            tail: Vec::new(),
            sections: vec![
                Section::Hero(Box::new(Hero {
                    key: "sales|hero".into(),
                    value: "$4,486".into(),
                    note: String::new(),
                    badge: String::new(),
                    series: Vec::new(),
                    style: SeriesStyle::Bars,
                    accent: None,
                    clickable: false,
                })),
                Section::Phases(Box::new(Phases {
                    key: "sales|phases".into(),
                    label: "Reading".into(),
                    detail: String::new(),
                    eta: String::new(),
                    steps: 3,
                    current: 1,
                    progress: 0.5,
                    badges: Vec::new(),
                    action: String::new(),
                    accent: None,
                    clickable: false,
                })),
                Section::Checklist(Box::new(Checklist {
                    heading: String::new(),
                    detail: String::new(),
                    items: vec![crate::status::CheckItem {
                        key: "sales|c1".into(),
                        label: "Step 1".into(),
                        state: CheckState::Done,
                        tag: String::new(),
                        clickable: false,
                    }],
                    accent: None,
                })),
                Section::Callout(Box::new(Callout {
                    key: "sales|callout".into(),
                    eyebrow: String::new(),
                    title: "Done".into(),
                    text: String::new(),
                    badge: String::new(),
                    state: CalloutState::Calm,
                    accent: None,
                    clickable: false,
                })),
                Section::Bars(BarList {
                    heading: String::new(),
                    rows: vec![crate::status::BarRow {
                        key: "sales|mat".into(),
                        label: "Desk Mat".into(),
                        detail: String::new(),
                        value: "$1,620".into(),
                        fill: Some(0.8),
                        clickable: false,
                    }],
                    accent: None,
                }),
                Section::Strip(Box::new(Strip {
                    key: "sales|strip".into(),
                    label: "14d".into(),
                    value: "99%".into(),
                    cells: vec![Cell::Level(0.5), Cell::Level(0.9)],
                    start: String::new(),
                    end: String::new(),
                    accent: None,
                    clickable: false,
                })),
                Section::Tiles(vec![Tile {
                    key: "sales|t1".into(),
                    label: "Orders".into(),
                    value: "68".into(),
                    note: String::new(),
                    tone: Tone::Calm,
                    clickable: false,
                }]),
                Section::Meters(vec![Meter {
                    key: "sales|m1".into(),
                    label: "Quota".into(),
                    used: 0.5,
                    pending: None,
                    value: "50%".into(),
                    note: String::new(),
                }]),
                Section::Notes(vec![Note { key: String::new(), text: "Static".into(), heading: false }]),
            ],
            gear: false,
            asked: None,
            pager: None,
            noted: None,
            floor: 0.0,
            steady: false,
        };
        let mut seen = Vec::new();
        record_seen(&[], Some(&content), &mut seen);
        assert_eq!(seen, ["sales|hero", "sales|phases", "sales|c1", "sales|callout", "sales|mat", "sales|strip", "sales|t1", "sales|m1"]);
    }

    #[test]
    fn the_lane_marks_the_first_meeting_in_the_window_and_leaves_the_rest_off() {
        let now = 1_000_000;
        let window = 3 * HOUR_S;
        let spans = [
            (now + 2 * HOUR_S, now + 4 * HOUR_S),
            (now - 600, now + 900),
            (now + 5 * HOUR_S, now + 6 * HOUR_S),
            (now - HOUR_S, now - 60),
            (now - 600, now + 1800),
        ];
        let lane = busy(&spans, now, window);
        assert_eq!(lane.len(), 3, "a meeting that is over or beyond the window stays off the lane");
        assert_eq!(lane[0], Busy { from: 2.0 / 3.0, to: 1.0, next: false });
        assert_eq!(lane[1], Busy { from: 0.0, to: 900.0 / window as f32, next: true });
        assert!(!lane[2].next, "only one meeting is the next one");
        assert!(busy(&[], now, window).is_empty());
    }

    #[test]
    fn an_hour_label_shows_when_the_wipe_reaches_it() {
        assert_eq!(reached(0.0), 0.0);
        assert_eq!(reached(1.0), 1.0);
        assert!((reached(0.875) - 0.5).abs() < 1e-6, "the wipe eases out, so it reaches seven eighths at half its time");
        assert!(reached(0.3) < 0.3, "an ease-out wipe passes each mark early");
    }

    #[test]
    fn hour_marks_fall_on_the_full_hours_ahead() {
        assert_eq!(hours_ahead(52 * 60, 3 * HOUR_S), [8 * 60, 68 * 60, 128 * 60]);
        assert_eq!(hours_ahead(0, 3 * HOUR_S), [HOUR_S, 2 * HOUR_S, 3 * HOUR_S]);
        assert_eq!(hour_label(9, true), "09:00");
        assert_eq!(hour_label(0, false), "12 AM");
        assert_eq!(hour_label(13, false), "1 PM");
    }

    #[test]
    fn all_day_chips_keep_room_for_the_count_of_the_rest() {
        assert_eq!(fitting(&[100.0, 60.0], 6.0, 166.0, 30.0), 2, "chips that fit need no count");
        assert_eq!(fitting(&[100.0, 60.0, 80.0], 6.0, 200.0, 30.0), 1);
        assert_eq!(fitting(&[100.0, 50.0, 80.0], 6.0, 200.0, 30.0), 2);
        assert_eq!(fitting(&[], 6.0, 200.0, 30.0), 0);
    }

    #[test]
    fn four_tiles_lay_out_as_two_by_two() {
        assert_eq!(tile_columns(1), 1);
        assert_eq!(tile_columns(2), 2);
        assert_eq!(tile_columns(3), 3);
        assert_eq!(tile_columns(4), 2);
        assert_eq!(tile_columns(5), 3);
        assert_eq!(tile_columns(6), 3);
    }

    #[test]
    fn sample_section_emptiness_and_seen_keys_recurse_into_inner_sections() {
        let empty = Section::Sample(Box::new(Sample {
            heading: "Example custom marble".into(),
            badge: "Sample".into(),
            title: "Acme".into(),
            detail: String::new(),
            caption: String::new(),
            sections: Vec::new(),
        }));
        assert!(empty.is_empty());

        let populated = Section::Sample(Box::new(Sample {
            heading: "Example custom marble".into(),
            badge: "Sample".into(),
            title: "Acme API".into(),
            detail: "Line · Strip · Meters".into(),
            caption: "Sample data showing how custom marbles can look.".into(),
            sections: vec![Section::Hero(Box::new(Hero {
                key: "news|sample-hero".into(),
                value: "99.9%".into(),
                note: "Avg 42 ms".into(),
                badge: "Healthy".into(),
                series: vec![48.0, 42.0],
                style: SeriesStyle::Line,
                accent: None,
                clickable: false,
            }))],
        }));
        assert!(!populated.is_empty());

        let content = Content {
            head: Vec::new(),
            logos: Vec::new(),
            tail: Vec::new(),
            sections: vec![populated],
            gear: false,
            asked: None,
            pager: None,
            noted: None,
            floor: 0.0,
            steady: false,
        };
        let mut seen = Vec::new();
        record_seen(&[], Some(&content), &mut seen);
        assert_eq!(seen, ["news|sample-hero"]);
    }

    #[test]
    fn note_band_keeps_equal_vertical_padding_around_text() {
        let (text_y, height) = note_band(40.0, 36.0, 5.0);
        assert_eq!(text_y, 45.0);
        assert_eq!(height, 46.0);
        assert_eq!(text_y - 40.0, (40.0 + height) - (text_y + 36.0));
    }

    #[test]
    fn row_line_y_centers_one_and_two_line_rows_symmetrically() {
        assert_eq!(row_line_y(0.0, 34.0, 20.0, None), 7.0);
        let two = row_line_y(0.0, 52.0, 20.0, Some(1.0));
        assert_eq!(two, 6.0);
        let bottom = 52.0 - (two + 20.0 + 1.0 + 20.0);
        assert!((two - bottom).abs() <= 1.0);
        let even = row_line_y(0.0, 52.0, 20.0, Some(2.0));
        assert_eq!(even, 5.0);
        assert_eq!(even, 52.0 - (even + 20.0 + 2.0 + 20.0));
    }

    #[test]
    fn glow_radius_clamps_to_half_the_shorter_side() {
        assert_eq!(glow_radius(10.0, 200.0, 46.0), 10.0);
        assert_eq!(glow_radius(22.0, 28.0, 28.0), 14.0);
        assert_eq!(glow_radius(16.0, 100.0, 24.0), 12.0);
        assert_eq!(glow_radius(-4.0, 100.0, 24.0), 0.0);
    }
}
