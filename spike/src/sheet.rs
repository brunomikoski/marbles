use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use serde_json::{json, Value};
use windows::core::{h, Interface, Result};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VIRTUAL_KEY, VK_BACK, VK_NEXT, VK_PRIOR, VK_SPACE, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_SHOWWINDOW, SW_HIDE,
};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionEffectBrush, CompositionObject, CompositionRoundedRectangleGeometry, Compositor, ContainerVisual,
    InsetClip, LayerVisual, ShapeVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::card::clip;
use crate::catalog::{CatalogEntry, Origin};
use crate::draw::{self, Painter, Rgba};
use crate::fetch;
use crate::glass::{argb, Host, Shared, SwitchColors, BLUR_AMOUNT};
use crate::island::{draw_glyph, glyph_ink, DARK, INK, INK2, INK3, LIGHT_INK, LIGHT_INK2, LIGHT_INK3};
use crate::morph::{Frame, Shape, Shell, Spring, K, TEMPO};
use crate::popup::Key;
use crate::settings::{Choice, Field, Kind};
use crate::status::Glyph;
use crate::taskbar::{Edge, Theme};

const MARGIN: f32 = 10.0;
const RADIUS: f32 = 20.0;
const ISLAND_WIDTH: f32 = 364.0;
const APP_WIDTH: f32 = 448.0;
const MAX_BODY_H: f32 = 430.0;
const PAD: f32 = 16.0;
const HEAD_H: f32 = 46.0;
const TABS_H: f32 = 34.0;
const ROW_H: f32 = 36.0;
const CATALOG_ROW_H: f32 = 48.0;
const TILE_SIZE: f32 = 28.0;
const CHOICE_H: f32 = 30.0;
const PILL_H: f32 = 26.0;
const SEARCH_H: f32 = 32.0;
const BTN_H: f32 = 30.0;
const LINK_ROW: f32 = 32.0;
const ICON_BTN: f32 = 28.0;
const SWITCH_W: f32 = 38.0;
const SWITCH_H: f32 = 22.0;
const THUMB: f32 = 16.0;
const GAP: f32 = 8.0;
const SECTION_GAP: f32 = 12.0;
const SEED: Vector2 = Vector2 { X: 36.0, Y: 24.0 };
const SHOW_AFTER_MS: f32 = 50.0;
const SHRINK_AFTER_MS: f32 = 45.0;
const RISE_BLUR: f32 = 7.0;
const SHARP: f32 = 0.985;
const LONGEST_FRAME: f32 = 0.034;
const FLAT: Frame = Frame { edge: Edge::Bottom, depth: 0.0 };
const SEARCH_THRESHOLD: usize = 6;
const SLIDE_PX: f32 = 16.0;
const BAR_THIN: f32 = 3.0;
const BAR_WIDE: f32 = 6.0;
const BAR_EDGE: f32 = 3.0;
const BAR_REACH: f32 = 12.0;
const BAR_PAD: f32 = 6.0;
const BAR_SHORTEST: f32 = 24.0;

#[derive(Clone, Copy)]
struct Palette {
    ink: Rgba,
    ink2: Rgba,
    ink3: Rgba,
    solid_ink: Rgba,
    solid_bg: Color,
    well: Color,
    well_edge: Color,
    pill_active: Color,
    pill_active_ink: Rgba,
    pill_active_edge: Option<Color>,
    switches: SwitchColors,
    hair: Color,
    glow: Color,
    notice_bg: Color,
    scroll_thumb: Color,
}

impl Palette {
    fn new(light: bool) -> Self {
        if light {
            return Self {
                ink: LIGHT_INK,
                ink2: LIGHT_INK2,
                ink3: LIGHT_INK3,
                solid_ink: INK,
                solid_bg: argb(235, 17, 24, 39),
                well: argb(12, 15, 23, 42),
                well_edge: argb(20, 15, 23, 42),
                pill_active: argb(235, 255, 255, 255),
                pill_active_ink: LIGHT_INK,
                pill_active_edge: Some(argb(26, 15, 23, 42)),
                switches: SwitchColors::new(light),
                hair: argb(24, 15, 23, 42),
                glow: argb(20, 15, 23, 42),
                notice_bg: argb(26, 15, 23, 42),
                scroll_thumb: argb(64, 15, 23, 42),
            };
        }
        Self {
            ink: INK,
            ink2: INK2,
            ink3: INK3,
            solid_ink: DARK,
            solid_bg: argb(242, 255, 255, 255),
            well: argb(14, 255, 255, 255),
            well_edge: argb(22, 255, 255, 255),
            pill_active: argb(46, 255, 255, 255),
            pill_active_ink: INK,
            pill_active_edge: Some(argb(38, 255, 255, 255)),
            switches: SwitchColors::new(light),
            hair: argb(26, 255, 255, 255),
            glow: argb(26, 255, 255, 255),
            notice_bg: argb(86, 0, 0, 0),
            scroll_thumb: argb(80, 255, 255, 255),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Integrations,
    General,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Integrations => "Marbles",
            Tab::General => "General",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tab::Integrations => "integrations",
            Tab::General => "general",
        }
    }

    fn order(self) -> usize {
        match self {
            Tab::Integrations => 0,
            Tab::General => 1,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum View {
    Island { members: Vec<String>, active: usize, from_app: Option<Tab> },
    App { tab: Tab },
}

pub struct IslandSheet {
    pub id: String,
    pub title: String,
    pub glyph: Option<(Glyph, Rgba)>,
    pub members: Vec<(String, String)>,
    pub active_member: usize,
    pub fields: Vec<Field>,
    pub values: Value,
    pub commands: Vec<(String, String)>,
    pub keep: Option<(&'static str, &'static str)>,
    pub pinned: bool,
}

pub struct CatalogView {
    pub entry: CatalogEntry,
    pub glyph: Option<(Glyph, Rgba)>,
}

pub struct SheetData {
    pub island: Option<IslandSheet>,
    pub catalog: Vec<CatalogView>,
    pub paused: bool,
    pub login: Option<bool>,
    pub version: &'static str,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SheetAction {
    None,
    Close,
    Refresh,
    Pick(String),
    Set(String, String, Value),
    DetectApps,
    OpenPackagesFolder,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn contains(&self, p: Vector2) -> bool {
        p.X >= self.x && p.X < self.x + self.w && p.Y >= self.y && p.Y < self.y + self.h
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum HitKind {
    Disabled,
    Close,
    Back,
    OpenApp(Tab),
    OpenIsland(String),
    OpenPicker(String),
    SetCustomLocation(String, String),
    Member(usize),
    Tab(Tab),
    Pick(String),
    Choice(String),
    GroupFilter(String, String),
    ClearSearch,
    FocusSearch,
    DetectApps,
    OpenPackagesFolder,
}

impl HitKind {
    fn name(&self) -> String {
        match self {
            Self::Close => "close".into(),
            Self::Back => "back".into(),
            Self::OpenApp(tab) | Self::Tab(tab) => tab.name().into(),
            Self::OpenIsland(id) => format!("settings:{id}"),
            Self::OpenPicker(field) => format!("picker:{field}"),
            Self::SetCustomLocation(..) => "location".into(),
            Self::Member(idx) => format!("member:{idx}"),
            Self::Pick(id) | Self::Choice(id) => id.clone(),
            Self::GroupFilter(_, group) => format!("group:{group}"),
            Self::ClearSearch => "clear".into(),
            Self::FocusSearch => "search".into(),
            Self::DetectApps => "detect".into(),
            Self::OpenPackagesFolder => "packages".into(),
            Self::Disabled => String::new(),
        }
    }
}

struct HitBox {
    rect: Rect,
    radius: f32,
    in_body: bool,
    kind: HitKind,
}

fn adjacent(hits: &[HitBox], body_top: f32, current: usize, key: Key) -> usize {
    let center = |h: &HitBox| {
        let top = if h.in_body { body_top } else { 0.0 };
        (h.rect.x + h.rect.w * 0.5, top + h.rect.y + h.rect.h * 0.5)
    };
    let (x, y) = center(&hits[current]);
    hits.iter()
        .enumerate()
        .filter_map(|(i, hit)| {
            let (cx, cy) = center(hit);
            let (dx, dy) = (cx - x, cy - y);
            let distance = match key {
                Key::Down if dy > GAP => (dy, dx.abs()),
                Key::Up if dy < -GAP => (-dy, dx.abs()),
                Key::Right if dy.abs() <= GAP && dx > 0.0 => (dx, 0.0),
                Key::Left if dy.abs() <= GAP && dx < 0.0 => (-dx, 0.0),
                _ => return None,
            };
            Some(((distance.0.round() as u32, distance.1.round() as u32), i))
        })
        .min()
        .map_or(current, |(_, i)| i)
}

struct SheetUi {
    hwnd: HWND,
    shell: Shell,
    root: ContainerVisual,
    layer: LayerVisual,
    layer_blur: CompositionEffectBrush,
    chrome: ContainerVisual,
    body_clip: ContainerVisual,
    clip_rect: InsetClip,
    body: ContainerVisual,
    hover_header: ShapeVisual,
    hover_header_geo: CompositionRoundedRectangleGeometry,
    hover_header_brush: CompositionColorBrush,
    hover_body: ShapeVisual,
    hover_body_geo: CompositionRoundedRectangleGeometry,
    hover_body_brush: CompositionColorBrush,
    scrollbar: ShapeVisual,
    scrollbar_geo: CompositionRoundedRectangleGeometry,
    scrollbar_brush: CompositionColorBrush,
    _target: DesktopWindowTarget,
}

pub struct SettingsSheet {
    comp: Compositor,
    shared: Shared,
    make: Host,
    painter: Rc<Painter>,
    ui: Option<SheetUi>,
    scale: f32,
    theme: Theme,
    palette: Palette,
    view: Option<View>,
    picker: Option<String>,
    search: String,
    has_search: bool,
    catalog_search: String,
    catalog_scroll: f32,
    island_scroll: f32,
    down: Option<HitKind>,
    focus: Option<usize>,
    ring: Option<ShapeVisual>,
    caret: Option<ShapeVisual>,
    group_filters: HashMap<String, String>,
    notice: Option<String>,
    hits: Vec<HitBox>,
    hot: Option<usize>,
    prev_hot_in_body: Option<bool>,
    slide_dir: f32,
    prev_switches: HashMap<String, bool>,
    prev_segments: HashMap<String, f32>,
    body_top: f32,
    body_h: f32,
    content_h: f32,
    scroll_y: f32,
    drawn: Spring,
    bar: Spring,
    held: Option<f32>,
    over_bar: bool,
    pointer: Vector2,
    rect: Rect,
    anchor: Vector2,
    region: RECT,
    point: POINT,
    w: Spring,
    h: Spring,
    fade: Spring,
    show_at: Option<f32>,
    shrink_at: Option<f32>,
    want: bool,
    previous: Option<HWND>,
    handed_back: bool,
    clock: f32,
    last: Instant,
    dirty: bool,
    shown: bool,
}

impl SettingsSheet {
    pub fn new(comp: &Compositor, shared: &Shared, make: Host, painter: Rc<Painter>, scale: f32, theme: Theme) -> Result<Self> {
        let palette = Palette::new(theme.light);
        Ok(Self {
            comp: comp.clone(),
            shared: shared.clone(),
            make,
            painter,
            ui: None,
            scale,
            theme,
            palette,
            view: None,
            picker: None,
            search: String::new(),
            has_search: false,
            catalog_search: String::new(),
            catalog_scroll: 0.0,
            island_scroll: 0.0,
            down: None,
            focus: None,
            ring: None,
            caret: None,
            group_filters: HashMap::new(),
            notice: None,
            hits: Vec::new(),
            hot: None,
            prev_hot_in_body: None,
            slide_dir: 0.0,
            prev_switches: HashMap::new(),
            prev_segments: HashMap::new(),
            body_top: 0.0,
            body_h: 0.0,
            content_h: 0.0,
            scroll_y: 0.0,
            drawn: Spring::new(0.0, 0.36, 1.0),
            bar: Spring::new(BAR_THIN, 0.3, 1.0),
            held: None,
            over_bar: false,
            pointer: Vector2::new(0.0, 0.0),
            rect: Rect { x: 0.0, y: 0.0, w: ISLAND_WIDTH, h: 120.0 },
            anchor: Vector2::new(0.0, 0.0),
            region: RECT::default(),
            point: POINT::default(),
            w: Spring::new(0.0, 0.50, 0.68),
            h: Spring::new(0.0, 0.42, 0.76),
            fade: Spring::new(0.0, 0.26, 1.0),
            show_at: None,
            shrink_at: None,
            want: false,
            previous: None,
            handed_back: false,
            clock: 0.0,
            last: Instant::now(),
            dirty: false,
            shown: false,
        })
    }

    fn ensure_ui(&mut self) -> Result<()> {
        if self.ui.is_some() {
            return Ok(());
        }
        let comp = &self.comp;
        let (hwnd, target, root) = (self.make)(comp)?;
        let shell = Shell::new(comp, &self.shared, self.scale, self.theme)?;
        root.Children()?.InsertAtTop(&shell.root)?;
        let layer_blur = self.shared.blur.brush(0.0)?;
        let layer = comp.CreateLayerVisual()?;
        let chrome = comp.CreateContainerVisual()?;
        let body_clip = comp.CreateContainerVisual()?;
        let clip_rect = comp.CreateInsetClip()?;
        body_clip.SetClip(&clip_rect)?;
        let body = comp.CreateContainerVisual()?;
        let (hover_header, hover_header_geo, hover_header_brush) = make_hover(comp, self.palette.glow)?;
        let (hover_body, hover_body_geo, hover_body_brush) = make_hover(comp, self.palette.glow)?;
        let (scrollbar, scrollbar_geo, scrollbar_brush) = make_hover(comp, self.palette.scroll_thumb)?;
        body_clip.Children()?.InsertAtTop(&body)?;
        body_clip.Children()?.InsertAtTop(&scrollbar)?;
        layer.Children()?.InsertAtTop(&chrome)?;
        layer.Children()?.InsertAtTop(&hover_header)?;
        layer.Children()?.InsertAtTop(&body_clip)?;
        shell.content.Children()?.InsertAtTop(&layer)?;
        self.ui = Some(SheetUi {
            hwnd,
            shell,
            root,
            layer,
            layer_blur,
            chrome,
            body_clip,
            clip_rect,
            body,
            hover_header,
            hover_header_geo,
            hover_header_brush,
            hover_body,
            hover_body_geo,
            hover_body_brush,
            scrollbar,
            scrollbar_geo,
            scrollbar_brush,
            _target: target,
        });
        Ok(())
    }

    pub fn rescale(&mut self, painter: Rc<Painter>, scale: f32, theme: Theme) -> Result<()> {
        self.reset()?;
        self.palette = Palette::new(theme.light);
        self.painter = painter;
        self.scale = scale;
        self.theme = theme;
        if let Some(ui) = &mut self.ui {
            ui.root.Children()?.RemoveAll()?;
            ui.shell.content.Children()?.Remove(&ui.layer)?;
            ui.shell = Shell::new(&self.comp, &self.shared, scale, theme)?;
            ui.root.Children()?.InsertAtTop(&ui.shell.root)?;
            ui.hover_header_brush.SetColor(self.palette.glow)?;
            ui.hover_body_brush.SetColor(self.palette.glow)?;
            ui.scrollbar_brush.SetColor(self.palette.scroll_thumb)?;
            ui.shell.content.Children()?.InsertAtTop(&ui.layer)?;
        }
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.want
    }

    pub fn view(&self) -> Option<&View> {
        self.view.as_ref()
    }

    pub fn open(&mut self, view: View, data: &SheetData, at: POINT, region: RECT, picker: Option<&str>) -> Result<()> {
        self.ensure_ui()?;
        let was_open = self.want;
        self.view = Some(view);
        self.picker = picker.map(str::to_owned);
        self.region = region;
        self.point = at;
        self.catalog_search.clear();
        self.catalog_scroll = 0.0;
        self.island_scroll = 0.0;
        self.down = None;
        self.focus = None;
        self.search.clear();
        self.group_filters.clear();
        self.notice = None;
        self.scroll_y = 0.0;
        self.drawn.snap(0.0);
        self.hot = None;
        self.prev_hot_in_body = None;
        self.slide_dir = 0.0;
        self.prev_switches.clear();
        self.prev_segments.clear();
        self.build(data)?;
        let target = Vector2::new(self.rect.w, self.rect.h);
        let s = self.scale;
        let pt = Vector2::new((at.x - region.left) as f32 / s, (at.y - region.top) as f32 / s);
        let (rect, anchor) = place_sheet(pt, target, self.room());
        self.settle(rect, anchor)?;
        if !was_open {
            self.h = Spring::new(SEED.Y, 0.42, 0.76);
            self.h.to(rect.h, 0.42, 0.76);
            self.w = Spring::new(SEED.X, 0.50, 0.68);
            self.w.to(rect.w, 0.50, 0.68);
            self.fade = Spring::new(0.0, 0.26, 1.0);
            self.over_bar = false;
            self.bar.snap(BAR_THIN);
            self.show_at = Some(self.clock + SHOW_AFTER_MS * TEMPO / 1000.0);
            self.shrink_at = None;
            self.want = true;
            self.place_layer()?;
            self.draw()?;
            let Some(hwnd) = self.ui.as_ref().map(|ui| ui.hwnd) else {
                return Ok(());
            };
            unsafe {
                let previous = GetForegroundWindow();
                self.previous = Some(previous).filter(|was| !was.is_invalid() && *was != hwnd);
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    region.left,
                    region.top,
                    region.right - region.left,
                    region.bottom - region.top,
                    SWP_SHOWWINDOW,
                )?;
                let _ = SetForegroundWindow(hwnd);
            }
            self.shown = true;
        } else {
            self.w.to(rect.w, 0.44, 0.74);
            self.h.to(rect.h, 0.40, 0.78);
            self.draw()?;
        }
        self.wake();
        Ok(())
    }

    pub fn sync(&mut self, data: &SheetData) -> Result<()> {
        if !self.want {
            return Ok(());
        }
        self.build(data)?;
        let target = Vector2::new(self.rect.w, self.rect.h);
        let s = self.scale;
        let pt = Vector2::new((self.point.x - self.region.left) as f32 / s, (self.point.y - self.region.top) as f32 / s);
        let (rect, anchor) = place_sheet(pt, target, self.room());
        self.settle(rect, anchor)?;
        self.w.to(rect.w, 0.44, 0.74);
        self.h.to(rect.h, 0.40, 0.78);
        self.draw()?;
        self.wake();
        Ok(())
    }

    pub fn notify(&mut self, message: impl Into<String>, data: &SheetData) -> Result<()> {
        self.notice = Some(message.into());
        self.sync(data)
    }

    pub fn close(&mut self, restore: bool) {
        if !self.want {
            return;
        }
        self.let_go();
        self.want = false;
        self.show_at = None;
        if let Some(ui) = &self.ui {
            let _ = ui.shell.hover(None);
        }
        self.fade.to(0.0, 0.12, 1.0);
        self.shrink_at = Some(self.clock + SHRINK_AFTER_MS * TEMPO / 1000.0);
        self.wake();
        let previous = self.previous.take();
        if !restore {
            return;
        }
        let Some(previous) = previous else {
            return;
        };
        let Some(hwnd) = self.ui.as_ref().map(|ui| ui.hwnd) else {
            return;
        };
        unsafe {
            if GetForegroundWindow() != hwnd {
                return;
            }
            let _ = SetForegroundWindow(previous);
        }
        self.handed_back = true;
    }

    pub fn take_handed_back(&mut self) -> bool {
        std::mem::take(&mut self.handed_back)
    }

    pub fn busy(&self) -> bool {
        self.dirty
            || self.show_at.is_some()
            || self.shrink_at.is_some()
            || self.w.moving()
            || self.h.moving()
            || self.fade.moving()
            || self.bar.moving()
            || self.drawn.moving()
    }

    pub fn tick(&mut self) -> Result<()> {
        if !self.busy() {
            return Ok(());
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(LONGEST_FRAME);
        self.last = now;
        self.clock += dt;
        self.dirty = false;
        if self.shrink_at.is_some_and(|at| at <= self.clock) {
            self.shrink_at = None;
            self.w.to(0.0, 0.26, 0.96);
            self.h.to(0.0, 0.26, 0.96);
        }
        let sliding = self.bar.moving() || self.drawn.moving();
        self.w.step(dt);
        self.h.step(dt);
        if self.want
            && self.fade.target() < 0.5
            && (self.h.x / self.rect.h.max(1.0) >= 0.48 || self.show_at.is_some_and(|at| at <= self.clock))
        {
            self.show_at = None;
            self.fade.to(1.0, 0.26, 1.0);
        }
        self.fade.step(dt);
        self.bar.step(dt);
        self.drawn.step(dt);
        if !self.want && !self.busy() {
            self.hide();
            self.view = None;
            self.clear_body()?;
            return Ok(());
        }
        if sliding {
            self.apply_scroll()?;
        }
        self.draw()
    }

    pub fn hover(&mut self, x: f32, y: f32) -> Result<()> {
        if !self.want {
            return Ok(());
        }
        self.pointer = Vector2::new(x, y);
        let p = Vector2::new(x / self.scale, y / self.scale);
        let inside = self.rect.contains(p);
        if let Some(ui) = &self.ui {
            ui.shell.hover(inside.then_some(Vector2::new(x, y)))?;
        }
        if let Some(grip) = self.held {
            return self.drag(p.Y - self.rect.y - self.body_top - grip);
        }
        self.over_bar = self.on_bar(p);
        self.widen();
        let hit = self.hit_index(x, y);
        if hit == self.hot {
            return Ok(());
        }
        self.hot = hit;
        self.update_hover()
    }

    pub fn press(&mut self, x: f32, y: f32, left: bool) -> Result<bool> {
        if !self.want {
            return Ok(false);
        }
        self.blur()?;
        self.pointer = Vector2::new(x, y);
        let p = Vector2::new(x / self.scale, y / self.scale);
        self.down = None;
        if !self.rect.contains(p) {
            self.close(true);
            return Ok(true);
        }
        if !left {
            return Ok(false);
        }
        if !self.on_bar(p) {
            self.down = self.hit_index(x, y).map(|i| self.hits[i].kind.clone());
            return Ok(false);
        }
        let Some(thumb) = thumb(self.body_h, self.content_h, self.drawn.x) else {
            return Ok(false);
        };
        let at = p.Y - self.rect.y - self.body_top;
        if thumb.holds(at) {
            self.held = Some(at - thumb.top);
            self.scroll_y = self.drawn.x;
            if let Some(ui) = &self.ui {
                unsafe { SetCapture(ui.hwnd) };
            }
            self.widen();
            self.apply_scroll()?;
            return Ok(false);
        }
        self.scroll_y = thumb.page(self.scroll_y, at);
        self.drawn.to(self.scroll_y, 0.36, 1.0);
        self.wake();
        self.hot = None;
        self.update_hover()?;
        Ok(false)
    }

    pub fn let_go(&mut self) {
        if self.held.take().is_none() {
            return;
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        self.widen();
    }

    pub fn local(&self, at: POINT) -> (f32, f32) {
        ((at.x - self.region.left) as f32, (at.y - self.region.top) as f32)
    }

    pub fn last_pointer(&self) -> (f32, f32) {
        (self.pointer.X, self.pointer.Y)
    }

    pub fn click(&mut self, x: f32, y: f32) -> SheetAction {
        if !self.want {
            return SheetAction::None;
        }
        if self.held.is_some() {
            self.let_go();
            return SheetAction::None;
        }
        let Some(pressed) = self.down.take() else {
            return SheetAction::None;
        };
        let Some(index) = self.hit_index(x, y) else {
            return SheetAction::None;
        };
        if pressed != self.hits[index].kind {
            return SheetAction::None;
        }
        self.activate(pressed)
    }

    fn activate(&mut self, kind: HitKind) -> SheetAction {
        self.notice = None;
        match kind {
            HitKind::Disabled => SheetAction::None,
            HitKind::Close => SheetAction::Close,
            HitKind::Back => {
                if self.picker.take().is_some() {
                    return self.change_view(-1.0, self.island_scroll, String::new());
                }
                if let Some(View::Island { from_app: Some(tab), .. }) = self.view {
                    self.view = Some(View::App { tab });
                    return self.change_view(-1.0, self.catalog_scroll, self.catalog_search.clone());
                }
                SheetAction::Close
            }
            HitKind::OpenApp(tab) => {
                self.picker = None;
                self.view = Some(View::App { tab });
                self.change_view(-1.0, 0.0, String::new())
            }
            HitKind::OpenIsland(id) => {
                let from = match self.view {
                    Some(View::App { tab }) => Some(tab),
                    _ => None,
                };
                self.catalog_scroll = self.scroll_y;
                self.catalog_search.clone_from(&self.search);
                self.view = Some(View::Island { members: vec![id], active: 0, from_app: from });
                self.picker = None;
                self.change_view(1.0, 0.0, String::new())
            }
            HitKind::OpenPicker(key) => {
                self.island_scroll = self.scroll_y;
                self.picker = Some(key);
                self.change_view(1.0, 0.0, String::new())
            }
            HitKind::SetCustomLocation(island, query) => {
                self.picker = None;
                self.change_view(-1.0, self.island_scroll, String::new());
                SheetAction::Set(island, "city".into(), json!(format!("custom:{query}")))
            }
            HitKind::Member(index) => {
                if let Some(View::Island { active, .. }) = self.view.as_mut() {
                    let prev = *active;
                    *active = index;
                    self.picker = None;
                    self.search.clear();
                    self.group_filters.clear();
                    self.scroll_y = 0.0;
                    self.drawn.snap(0.0);
                    self.slide_dir = if index > prev {
                        1.0
                    } else if index < prev {
                        -1.0
                    } else {
                        0.0
                    };
                    self.prev_switches.clear();
                    return SheetAction::Refresh;
                }
                SheetAction::None
            }
            HitKind::Tab(tab) => {
                let Some(View::App { tab: current }) = self.view else {
                    return SheetAction::None;
                };
                if current == tab {
                    return SheetAction::None;
                }
                if current == Tab::Integrations {
                    self.catalog_scroll = self.scroll_y;
                    self.catalog_search.clone_from(&self.search);
                }
                self.view = Some(View::App { tab });
                let (scroll, search) = match tab {
                    Tab::Integrations => (self.catalog_scroll, self.catalog_search.clone()),
                    Tab::General => (0.0, String::new()),
                };
                self.change_view(if tab.order() > current.order() { 1.0 } else { -1.0 }, scroll, search)
            }
            HitKind::Pick(id) | HitKind::Choice(id) => SheetAction::Pick(id),
            HitKind::GroupFilter(field, group) => {
                if group.is_empty() {
                    self.group_filters.remove(&field);
                } else {
                    self.group_filters.insert(field, group);
                }
                self.scroll_y = 0.0;
                SheetAction::Refresh
            }
            HitKind::ClearSearch => {
                if !self.search.is_empty() {
                    self.search.clear();
                    return self.search_changed();
                }
                SheetAction::None
            }
            HitKind::FocusSearch => {
                self.focus = self.hits.iter().position(|hit| hit.kind == HitKind::FocusSearch);
                SheetAction::Refresh
            }
            HitKind::DetectApps => SheetAction::DetectApps,
            HitKind::OpenPackagesFolder => SheetAction::OpenPackagesFolder,
        }
    }

    pub fn wheel(&mut self, delta: i16) -> Result<()> {
        if !self.want {
            return Ok(());
        }
        let max_scroll = (self.content_h - self.body_h).max(0.0);
        if max_scroll <= 0.0 {
            return Ok(());
        }
        let step = -(delta as f32 / 120.0) * 44.0;
        let next = (self.scroll_y + step).clamp(0.0, max_scroll);
        if (next - self.scroll_y).abs() < 0.1 {
            return Ok(());
        }
        self.blur()?;
        self.scroll_y = next;
        self.drawn.to(next, 0.22, 1.0);
        self.wake();
        self.hot = None;
        self.update_hover()
    }

    fn change_view(&mut self, direction: f32, scroll: f32, search: String) -> SheetAction {
        self.search = search;
        self.group_filters.clear();
        self.scroll_y = scroll;
        self.drawn.snap(scroll);
        self.slide_dir = direction;
        self.prev_switches.clear();
        if !matches!(self.view, Some(View::App { .. })) {
            self.prev_segments.clear();
        }
        SheetAction::Refresh
    }

    fn blur(&mut self) -> Result<()> {
        self.focus = None;
        if let Some(caret) = &self.caret {
            caret.SetOpacity(0.0)?;
        }
        if let Some(ring) = self.ring.take() {
            ring.Parent()?.Children()?.Remove(&ring)?;
        }
        Ok(())
    }

    fn focus_hit(&mut self, index: usize) -> Result<()> {
        self.blur()?;
        self.focus = Some(index);
        let hit = &self.hits[index];
        if hit.kind == HitKind::FocusSearch {
            if let Some(caret) = &self.caret {
                caret.SetOpacity(1.0)?;
            }
        }
        if let Some(ui) = &self.ui {
            let parent = if hit.in_body { &ui.body } else { &ui.chrome };
            let ring = self.plate_visual(parent, hit.rect, hit.radius, argb(0, 0, 0, 0), Some(self.palette.switches.on))?;
            let shape: windows::UI::Composition::CompositionSpriteShape = ring.Shapes()?.GetAt(0)?.cast()?;
            shape.SetStrokeThickness((1.5 * self.scale).round())?;
            self.shared.motion.fade(&ring.cast()?, 1.0, 90, 0)?;
            self.ring = Some(ring);
        }
        if hit.in_body {
            let top = hit.rect.y;
            let bottom = top + hit.rect.h;
            let next = if top < self.scroll_y {
                (top - GAP).max(0.0)
            } else if bottom > self.scroll_y + self.body_h {
                (bottom - self.body_h + GAP).min((self.content_h - self.body_h).max(0.0))
            } else {
                self.scroll_y
            };
            if self.scroll_y != next {
                self.scroll_y = next;
                self.drawn.to(next, 0.22, 1.0);
                self.wake();
            }
        }
        Ok(())
    }

    fn first_result(&self) -> Option<usize> {
        self.hits.iter().position(|hit| match &hit.kind {
            HitKind::OpenIsland(_) | HitKind::SetCustomLocation(..) | HitKind::Choice(_) => true,
            HitKind::Pick(id) => id.starts_with("show:"),
            _ => false,
        })
    }

    pub fn navigate(&mut self, key: Key) -> Result<SheetAction> {
        if !self.want {
            return Ok(SheetAction::None);
        }
        if key == Key::Escape {
            return Ok(self.activate(if self.search.is_empty() { HitKind::Back } else { HitKind::ClearSearch }));
        }
        let current = self.focus;
        if key == Key::Enter {
            let target = current
                .filter(|&i| self.hits[i].kind != HitKind::FocusSearch)
                .or_else(|| (!self.search.trim().is_empty()).then(|| self.first_result()).flatten());
            return Ok(match target {
                Some(i) => self.activate(self.hits[i].kind.clone()),
                None => SheetAction::None,
            });
        }
        if self.hits.is_empty() {
            return Ok(SheetAction::None);
        }
        let start = || self.hits.iter().position(|h| h.in_body || h.kind == HitKind::FocusSearch).unwrap_or(0);
        let index = match key {
            Key::Home => start(),
            Key::End => self.hits.len() - 1,
            Key::Down if !self.search.is_empty() && current.is_none_or(|i| self.hits[i].kind == HitKind::FocusSearch) => {
                self.first_result().unwrap_or_else(start)
            }
            _ => current.map(|i| adjacent(&self.hits, self.body_top, i, key)).unwrap_or_else(start),
        };
        self.focus_hit(index)?;
        Ok(SheetAction::None)
    }

    pub fn key_down(&mut self, code: usize, shift: bool) -> Result<SheetAction> {
        match VIRTUAL_KEY(code as u16) {
            VK_TAB if !self.hits.is_empty() => {
                let len = self.hits.len();
                let index = match self.focus {
                    Some(i) if shift => (i + len - 1) % len,
                    Some(i) => (i + 1) % len,
                    None if shift => len - 1,
                    None => return self.navigate(Key::Home),
                };
                self.focus_hit(index)?;
                Ok(SheetAction::None)
            }
            VK_BACK if self.has_search && !self.search.is_empty() => {
                self.search.pop();
                Ok(self.search_changed())
            }
            VK_PRIOR | VK_NEXT => {
                let delta = if VIRTUAL_KEY(code as u16) == VK_PRIOR { 1 } else { -1 };
                self.wheel(delta * (self.body_h * 120.0 / 44.0).round() as i16)?;
                Ok(SheetAction::None)
            }
            VK_SPACE => Ok(SheetAction::None),
            _ => match Key::from_code(code) {
                Some(key) => self.navigate(key),
                None => Ok(SheetAction::None),
            },
        }
    }

    fn search_changed(&mut self) -> SheetAction {
        self.notice = None;
        self.group_filters.clear();
        self.focus = self.hits.iter().position(|h| h.kind == HitKind::FocusSearch);
        self.scroll_y = 0.0;
        SheetAction::Refresh
    }

    pub fn can_search(&self) -> bool {
        self.want && self.has_search
    }

    pub fn search(&mut self, text: &str) -> Option<SheetAction> {
        if !self.can_search() {
            return None;
        }
        self.search = text.lines().next().unwrap_or_default().chars().filter(|ch| !ch.is_control()).take(32).collect();
        Some(self.search_changed())
    }

    pub fn char_input(&mut self, ch: char) -> SheetAction {
        if !self.want || ch.is_control() {
            return SheetAction::None;
        }
        if ch == ' ' {
            if let Some(i) = self.focus.filter(|&i| self.hits[i].kind != HitKind::FocusSearch) {
                return self.activate(self.hits[i].kind.clone());
            }
        }
        if !self.has_search || self.search.chars().count() >= 32 {
            return SheetAction::None;
        }
        self.search.push(ch);
        self.search_changed()
    }

    pub fn describe(&self) -> Value {
        if !self.want {
            return json!({ "open": false });
        }
        let s = self.scale;
        let r = self.region;
        let at = |v: f32| (v * s).round() as i32;
        let rect = [
            r.left + at(self.rect.x),
            r.top + at(self.rect.y),
            r.left + at(self.rect.x + self.rect.w),
            r.top + at(self.rect.y + self.rect.h),
        ];
        let (mode, target) = match &self.view {
            Some(View::Island { members, active, .. }) => ("island", members.get(*active).cloned().unwrap_or_default()),
            Some(View::App { tab }) => ("app", tab.name().to_string()),
            None => ("", String::new()),
        };
        let scroll = thumb(self.body_h, self.content_h, self.scroll_y).map(|thumb| {
            let left = r.left + at(self.rect.x + self.rect.w - BAR_REACH);
            let right = r.left + at(self.rect.x + self.rect.w);
            let top = self.rect.y + self.body_top;
            json!({
                "y": self.scroll_y,
                "max": thumb.max,
                "view": self.body_h,
                "held": self.held.is_some(),
                "thumb": [left, r.top + at(top + thumb.top), right, r.top + at(top + thumb.top + thumb.h)],
                "track": [left, r.top + at(top), right, r.top + at(top + self.body_h)],
            })
        });
        json!({
            "open": true,
            "mode": mode,
            "target": target,
            "rect": rect,
            "search": self.search,
            "picker": self.picker,
            "focus": self.focus.map(|i| self.hits[i].kind.name()),
            "notice": self.notice,
            "scroll": scroll,
        })
    }

    fn reset(&mut self) -> Result<()> {
        self.let_go();
        self.want = false;
        self.show_at = None;
        self.shrink_at = None;
        self.previous = None;
        self.view = None;
        self.picker = None;
        self.prev_switches.clear();
        self.prev_segments.clear();
        self.prev_hot_in_body = None;
        self.slide_dir = 0.0;
        self.clear_body()?;
        self.hide();
        Ok(())
    }

    fn clear_body(&mut self) -> Result<()> {
        if let Some(ui) = &self.ui {
            ui.chrome.Children()?.RemoveAll()?;
            ui.body.Children()?.RemoveAll()?;
            ui.hover_header.SetOpacity(0.0)?;
            ui.hover_body.SetOpacity(0.0)?;
            ui.scrollbar.SetOpacity(0.0)?;
        }
        self.hits.clear();
        self.focus = None;
        self.ring = None;
        self.caret = None;
        self.hot = None;
        self.notice = None;
        Ok(())
    }

    fn hide(&mut self) {
        if !self.shown {
            return;
        }
        self.shown = false;
        let Some(ui) = &self.ui else {
            return;
        };
        let _ = ui.shell.conceal();
        unsafe {
            let _ = ShowWindow(ui.hwnd, SW_HIDE);
        }
    }

    fn wake(&mut self) {
        if !self.busy() {
            self.last = Instant::now();
        }
        self.dirty = true;
    }

    fn room(&self) -> Vector2 {
        let r = self.region;
        Vector2::new((r.right - r.left) as f32 / self.scale, (r.bottom - r.top) as f32 / self.scale)
    }

    fn settle(&mut self, rect: Rect, anchor: Vector2) -> Result<()> {
        self.rect = rect;
        self.anchor = anchor;
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let s = self.scale;
        ui.layer.SetSize(Vector2::new((rect.w * s).ceil(), (rect.h * s).ceil()))?;
        ui.layer.SetOffset(Vector3::new((rect.x * s).round(), (rect.y * s).round(), 0.0))?;
        ui.layer.SetCenterPoint(Vector3::new((anchor.X - rect.x) * s, (anchor.Y - rect.y) * s, 0.0))
    }

    fn shape(&self) -> Shape {
        let w = self.w.x.max(0.0);
        let h = self.h.x.max(0.0);
        let rw = self.rect.w.max(1.0);
        let rh = self.rect.h.max(1.0);
        let left = self.anchor.X + (self.rect.x - self.anchor.X) * w / rw;
        let top = self.anchor.Y + (self.rect.y - self.anchor.Y) * h / rh;
        Shape { cx: left + w / 2.0, cy: top + h / 2.0, hw: w / 2.0, hh: h / 2.0, r: RADIUS.min(w / 2.0).min(h / 2.0), group: 0, k: K }
    }

    fn draw(&self) -> Result<()> {
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let s = self.scale;
        let shape = self.shape();
        let shapes = if shape.hw > 0.5 && shape.hh > 0.5 { vec![shape] } else { Vec::new() };
        let below = self.room().Y + RADIUS * 8.0;
        ui.shell.paint(&shapes, below, None, &[], FLAT, s)?;
        self.place_layer()
    }

    fn place_layer(&self) -> Result<()> {
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let f = self.fade.x.clamp(0.0, 1.0);
        let grow = 0.95 + 0.05 * f;
        ui.layer.SetOpacity(f)?;
        ui.layer.SetScale(Vector3::new(grow, grow, 1.0))?;
        if f > SHARP {
            return ui.layer.SetEffect(None);
        }
        ui.layer_blur.Properties()?.InsertScalar(BLUR_AMOUNT, (1.0 - f) * RISE_BLUR * self.scale)?;
        ui.layer.SetEffect(&ui.layer_blur)
    }

    fn hit_index(&self, x: f32, y: f32) -> Option<usize> {
        let local = Vector2::new(x / self.scale - self.rect.x, y / self.scale - self.rect.y);
        if local.X < 0.0 || local.Y < 0.0 || local.X >= self.rect.w || local.Y >= self.rect.h {
            return None;
        }
        let in_viewport = local.Y >= self.body_top && local.Y < self.body_top + self.body_h;
        self.hits.iter().rposition(|hit| {
            if hit.in_body {
                if !in_viewport {
                    return false;
                }
                let shifted = Vector2::new(local.X, local.Y - self.body_top + self.drawn.x);
                hit.rect.contains(shifted)
            } else {
                hit.rect.contains(local)
            }
        })
    }

    fn update_hover(&mut self) -> Result<()> {
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let s = self.scale;
        let Some(index) = self.hot else {
            self.prev_hot_in_body = None;
            self.shared.motion.fade(&ui.hover_header.cast()?, 0.0, 110, 0)?;
            self.shared.motion.fade(&ui.hover_body.cast()?, 0.0, 110, 0)?;
            return Ok(());
        };
        let hit = &self.hits[index];
        let (active, inactive, geo) = match hit.in_body {
            true => (&ui.hover_body, &ui.hover_header, &ui.hover_body_geo),
            false => (&ui.hover_header, &ui.hover_body, &ui.hover_header_geo),
        };
        self.shared.motion.fade(&inactive.cast()?, 0.0, 90, 0)?;
        let span = Vector2::new((hit.rect.w * s).round(), (hit.rect.h * s).round());
        let r = (hit.radius * s).round();
        geo.SetSize(span)?;
        geo.SetCornerRadius(Vector2::new(r, r))?;
        active.SetSize(span)?;
        let tx = (hit.rect.x * s).round();
        let ty = (hit.rect.y * s).round();
        if self.prev_hot_in_body == Some(hit.in_body) {
            let obj: windows::UI::Composition::CompositionObject = active.cast()?;
            self.shared.motion.spring(&obj, h!("Offset.X"), tx, 0.24, 0.80)?;
            self.shared.motion.spring(&obj, h!("Offset.Y"), ty, 0.24, 0.80)?;
        } else {
            active.StopAnimation(h!("Offset.X"))?;
            active.StopAnimation(h!("Offset.Y"))?;
            active.SetOffset(Vector3::new(tx, ty, 0.0))?;
        }
        self.prev_hot_in_body = Some(hit.in_body);
        self.shared.motion.fade(&active.cast()?, 1.0, 90, 0)
    }

    fn on_bar(&self, p: Vector2) -> bool {
        if self.content_h <= self.body_h {
            return false;
        }
        let reach = Rect { x: self.rect.x + self.rect.w - BAR_REACH, y: self.rect.y + self.body_top, w: BAR_REACH, h: self.body_h };
        reach.contains(p)
    }

    fn widen(&mut self) {
        let to = if self.held.is_some() || self.over_bar { BAR_WIDE } else { BAR_THIN };
        if self.bar.target() == to {
            return;
        }
        self.bar.to(to, 0.3, 1.0);
        self.wake();
    }

    fn drag(&mut self, top: f32) -> Result<()> {
        let Some(thumb) = thumb(self.body_h, self.content_h, self.scroll_y) else {
            return Ok(());
        };
        let next = thumb.scroll_for(top);
        if next == self.scroll_y {
            return Ok(());
        }
        self.scroll_y = next;
        self.apply_scroll()
    }

    fn apply_scroll(&mut self) -> Result<()> {
        if self.drawn.target() != self.scroll_y {
            self.drawn.snap(self.scroll_y);
        }
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let s = self.scale;
        ui.body.SetOffset(Vector3::new(0.0, (-self.drawn.x * s).round(), 0.0))?;
        let Some(thumb) = thumb(self.body_h, self.content_h, self.drawn.x) else {
            ui.scrollbar.SetOpacity(0.0)?;
            return Ok(());
        };
        let span = Vector2::new((self.bar.x * s).round().max(2.0), (thumb.h * s).round());
        ui.scrollbar_geo.SetSize(span)?;
        ui.scrollbar_geo.SetCornerRadius(Vector2::new(span.X / 2.0, span.X / 2.0))?;
        ui.scrollbar.SetSize(span)?;
        ui.scrollbar.SetOffset(Vector3::new(((self.rect.w - BAR_EDGE) * s).round() - span.X, (thumb.top * s).round(), 0.0))?;
        ui.scrollbar.SetOpacity(1.0)
    }

    fn build(&mut self, data: &SheetData) -> Result<()> {
        let Some((chrome, body, body_clip, clip_rect)) = self.ui.as_ref().map(|ui| {
            let _ = ui.hover_header.SetOpacity(0.0);
            let _ = ui.hover_body.SetOpacity(0.0);
            (ui.chrome.clone(), ui.body.clone(), ui.body_clip.clone(), ui.clip_rect.clone())
        }) else {
            return Ok(());
        };
        chrome.Children()?.RemoveAll()?;
        body.Children()?.RemoveAll()?;
        let plates = self.comp.CreateContainerVisual()?;
        body.Children()?.InsertAtTop(&plates)?;
        let focus = self.focus.filter(|_| self.slide_dir == 0.0).and_then(|i| self.hits.get(i).map(|hit| (i, hit.kind.clone())));
        self.down = None;
        self.hits.clear();
        self.focus = None;
        self.ring = None;
        self.caret = None;
        self.hot = None;
        self.prev_hot_in_body = None;
        self.has_search = false;

        let Some(view) = self.view.clone() else {
            return Ok(());
        };
        let width = match view {
            View::Island { .. } => ISLAND_WIDTH,
            View::App { .. } => APP_WIDTH,
        };

        let header_h = self.build_header(&chrome, &view, data, width)?;
        let content_h = self.build_body(&body, &plates, &view, data, width)?;
        if let Some(ui) = &self.ui {
            body.Children()?.InsertAtTop(&ui.hover_body)?;
        }
        let notice_h = self.build_notice(&chrome, width, header_h)?;
        let header_h = header_h + notice_h;
        let available = (self.room().Y - header_h - MARGIN * 2.0).max(ROW_H);
        let (body_h, inset) = viewport(&self.hits, content_h, available);
        let total_h = (header_h + body_h + inset).ceil();
        self.body_top = header_h;
        self.body_h = body_h;
        self.content_h = content_h;
        self.scroll_y = self.scroll_y.clamp(0.0, (content_h - body_h).max(0.0));
        self.rect.w = width;
        self.rect.h = total_h;

        let s = self.scale;
        body_clip.SetOffset(Vector3::new(0.0, (header_h * s).round(), 0.0))?;
        body_clip.SetSize(Vector2::new((width * s).ceil(), (body_h * s).ceil()))?;
        clip_rect.SetLeftInset(0.0)?;
        clip_rect.SetTopInset(0.0)?;
        clip_rect.SetRightInset(0.0)?;
        clip_rect.SetBottomInset(0.0)?;
        self.apply_scroll()?;
        if let Some((i, kind)) = focus {
            if let Some(index) = self.hits.iter().enumerate().filter(|(_, h)| h.kind == kind).map(|(j, _)| j).min_by_key(|j| j.abs_diff(i))
            {
                self.focus_hit(index)?;
            }
        }

        let dir = std::mem::take(&mut self.slide_dir);
        if dir != 0.0 && self.want && self.shown {
            body.StopAnimation(h!("Offset.X"))?;
            body.StopAnimation(h!("Opacity"))?;
            body.SetOffset(Vector3::new((dir * SLIDE_PX * s).round(), (-self.drawn.x * s).round(), 0.0))?;
            body.SetOpacity(0.0)?;
            let obj: windows::UI::Composition::CompositionObject = body.cast()?;
            self.shared.motion.spring(&obj, h!("Offset.X"), 0.0, 0.30, 0.90)?;
            self.shared.motion.fade(&obj, 1.0, 160, 0)?;
        } else {
            body.StopAnimation(h!("Offset.X"))?;
            body.StopAnimation(h!("Opacity"))?;
            body.SetOpacity(1.0)?;
        }
        Ok(())
    }

    fn fit(&self, text: &str, width: f32, item: impl Fn(String) -> draw::Item) -> Result<String> {
        let room = (width * self.scale).floor();
        if self.painter.measure(&[item(text.into())])? <= room {
            return Ok(text.into());
        }
        let (mut low, mut high) = (1, text.chars().count());
        while high > low + 1 {
            let mid = (high + low) / 2;
            if self.painter.measure(&[item(clip(text, mid))])? <= room {
                low = mid;
            } else {
                high = mid;
            }
        }
        Ok(clip(text, low))
    }

    fn draw_search(&mut self, parent: &ContainerVisual, rect: Rect, hint: &str) -> Result<()> {
        self.has_search = true;
        let s = self.scale;
        let h = self.painter.line_height();
        let active = !self.search.is_empty();
        self.plate(
            parent,
            rect,
            10.0,
            self.palette.well,
            Some(if active { self.palette.pill_active_edge.unwrap_or(self.palette.well_edge) } else { self.palette.well_edge }),
        )?;
        let icon = self.painter.line(&[draw::Item::Search(self.palette.ink2)], h)?;
        self.put(parent, &icon, rect.x + 10.0, rect.y + (rect.h - h / s) / 2.0)?;
        let x = rect.x + 17.0 + icon.width / s;
        let w = rect.w - (x - rect.x) - if active { 30.0 } else { 10.0 };
        let ink = if active { self.palette.ink } else { self.palette.ink2 };
        let prompt = if active {
            let mut typed = self.search.as_str();
            while !typed.is_empty() && self.painter.measure(&[draw::Item::Small(typed.into(), ink)])? > (w - 3.0) * s {
                typed = &typed[typed.chars().next().unwrap().len_utf8()..];
            }
            typed.to_string()
        } else {
            self.fit(hint, w, |text| draw::Item::Small(text, ink))?
        };
        let line = self.painter.line(&[draw::Item::Small(prompt, ink)], h)?;
        self.put(parent, &line, x, rect.y + (rect.h - h / s) / 2.0)?;
        let cursor = if active { x + line.width / s + 1.0 } else { x - 2.0 };
        let mark = Rect { x: cursor, y: rect.y + (rect.h - 14.0) * 0.5, w: 1.0, h: 14.0 };
        let caret = self.plate_visual(parent, mark, 0.0, self.palette.switches.on, None)?;
        caret.SetOpacity(0.0)?;
        self.caret = Some(caret);
        self.hits.push(HitBox { rect, radius: 10.0, in_body: false, kind: HitKind::FocusSearch });
        if active {
            let clear = Rect { x: rect.x + rect.w - 29.0, y: rect.y + 2.0, w: 27.0, h: rect.h - 4.0 };
            let close = self.painter.line(&[draw::Item::Close(self.palette.ink2)], h)?;
            self.put(parent, &close, clear.x + (clear.w - close.width / s) / 2.0, clear.y + (clear.h - h / s) / 2.0)?;
            self.hits.push(HitBox { rect: clear, radius: 8.0, in_body: false, kind: HitKind::ClearSearch });
        }
        Ok(())
    }

    fn build_header(&mut self, chrome: &ContainerVisual, view: &View, data: &SheetData, width: f32) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let mut x = PAD;
        let mut right = width - PAD;

        let close_rect = Rect { x: right - ICON_BTN, y: (HEAD_H - ICON_BTN) / 2.0, w: ICON_BTN, h: ICON_BTN };
        let close_icon = self.painter.line(&[draw::Item::Close(self.palette.ink2)], line_h)?;
        self.put(chrome, &close_icon, close_rect.x + (ICON_BTN - close_icon.width / s) / 2.0, (HEAD_H - line_h / s) / 2.0)?;
        self.hits.push(HitBox { rect: close_rect, radius: ICON_BTN / 2.0, in_body: false, kind: HitKind::Close });
        right = close_rect.x - 6.0;

        match view {
            View::Island { from_app, .. } => {
                let picker_field =
                    self.picker.as_ref().and_then(|key| data.island.as_ref().and_then(|isl| isl.fields.iter().find(|f| &f.key == key)));
                if let Some(field) = picker_field {
                    let back_rect = Rect { x: x - 4.0, y: (HEAD_H - ICON_BTN) / 2.0, w: ICON_BTN, h: ICON_BTN };
                    let back_icon = self.painter.line(&[draw::Item::Back(self.palette.ink2)], line_h)?;
                    self.put(chrome, &back_icon, back_rect.x + (ICON_BTN - back_icon.width / s) / 2.0, (HEAD_H - line_h / s) / 2.0)?;
                    self.hits.push(HitBox { rect: back_rect, radius: ICON_BTN / 2.0, in_body: false, kind: HitKind::Back });
                    x += ICON_BTN + 2.0;

                    let item = |text| draw::Item::Text { text, bold: true, color: self.palette.ink };
                    let title = self.painter.line(&[item(self.fit(&field.label, right - x, item)?)], line_h)?;
                    self.put(chrome, &title, x, (HEAD_H - line_h / s) / 2.0)?;
                    let mut y = HEAD_H;
                    if matches!(&field.kind, Kind::Pick { choices, .. } if choices.len() >= SEARCH_THRESHOLD) {
                        let hint = if field.key == "city" {
                            "Find a city or enter a location".to_string()
                        } else {
                            format!("Search {}", field.label.to_lowercase())
                        };
                        self.draw_search(chrome, Rect { x: PAD, y, w: width - PAD * 2.0, h: SEARCH_H }, &hint)?;
                        y += SEARCH_H + 10.0;
                    }
                    self.rule(chrome, PAD, y - 1.0, width - PAD * 2.0)?;
                    return Ok(y);
                }

                if from_app.is_some() {
                    let back_rect = Rect { x: x - 4.0, y: (HEAD_H - ICON_BTN) / 2.0, w: ICON_BTN, h: ICON_BTN };
                    let back_icon = self.painter.line(&[draw::Item::Back(self.palette.ink2)], line_h)?;
                    self.put(chrome, &back_icon, back_rect.x + (ICON_BTN - back_icon.width / s) / 2.0, (HEAD_H - line_h / s) / 2.0)?;
                    self.hits.push(HitBox { rect: back_rect, radius: ICON_BTN / 2.0, in_body: false, kind: HitKind::Back });
                    x += ICON_BTN + 2.0;
                } else {
                    let all_line = self.painter.line(&[draw::Item::SmallBold("All settings".into(), self.palette.ink2)], line_h)?;
                    let pill_w = (all_line.width / s + 18.0).ceil();
                    let pill_rect = Rect { x: right - pill_w, y: (HEAD_H - PILL_H) / 2.0, w: pill_w, h: PILL_H };
                    right = pill_rect.x - 8.0;
                    self.plate(chrome, pill_rect, PILL_H / 2.0, self.palette.well, Some(self.palette.well_edge))?;
                    self.put(chrome, &all_line, pill_rect.x + 9.0, pill_rect.y + (PILL_H - line_h / s) / 2.0)?;
                    self.hits.push(HitBox {
                        rect: pill_rect,
                        radius: PILL_H / 2.0,
                        in_body: false,
                        kind: HitKind::OpenApp(Tab::Integrations),
                    });
                }
                let mut items = Vec::new();
                if let Some(island) = &data.island {
                    if let Some((glyph, color)) = &island.glyph {
                        items.push(draw_glyph(glyph, glyph_ink(*color, self.palette.ink)));
                    }
                    let room = right - x - if items.is_empty() { 0.0 } else { self.painter.measure(&items)? / s + 8.0 };
                    let item = |text| draw::Item::Text { text, bold: true, color: self.palette.ink };
                    items.push(item(self.fit(&island.title, room, item)?));
                } else {
                    items.push(draw::Item::Text { text: "Settings".into(), bold: true, color: self.palette.ink });
                }
                let title = self.painter.line(&items, line_h)?;
                self.put(chrome, &title, x, (HEAD_H - line_h / s) / 2.0)?;

                let mut y = HEAD_H;
                if let Some(island) = &data.island {
                    if (2..=3).contains(&island.members.len()) {
                        let items: Vec<(String, HitKind)> =
                            island.members.iter().enumerate().map(|(idx, (_, name))| (name.clone(), HitKind::Member(idx))).collect();
                        self.draw_segmented_bar(
                            chrome,
                            "members",
                            Rect { x: PAD, y, w: width - PAD * 2.0, h: TABS_H },
                            &items,
                            island.active_member,
                            false,
                        )?;
                        y += TABS_H + 10.0;
                    }
                }
                self.rule(chrome, PAD, y - 1.0, width - PAD * 2.0)?;
                Ok(y)
            }
            View::App { tab } => {
                let head = self.painter.line(
                    &[
                        draw::Item::Sliders(self.palette.ink),
                        draw::Item::Text { text: "Marbles Settings".into(), bold: true, color: self.palette.ink },
                    ],
                    line_h,
                )?;
                self.put(chrome, &head, x, (HEAD_H - line_h / s) / 2.0)?;

                if *tab == Tab::Integrations {
                    let start = (x + head.width / s + 14.0).max(right - 184.0);
                    self.draw_search(
                        chrome,
                        Rect { x: start, y: (HEAD_H - SEARCH_H) / 2.0, w: right - start, h: SEARCH_H },
                        "Search marbles",
                    )?;
                }
                let tabs = [Tab::Integrations, Tab::General];
                let active_idx = tabs.iter().position(|t| t == tab).unwrap_or(0);
                let items: Vec<(String, HitKind)> = tabs.into_iter().map(|t| (t.label().to_string(), HitKind::Tab(t))).collect();
                self.draw_segmented_bar(
                    chrome,
                    "tabs",
                    Rect { x: PAD, y: HEAD_H, w: width - PAD * 2.0, h: TABS_H },
                    &items,
                    active_idx,
                    false,
                )?;
                let y = HEAD_H + TABS_H + 10.0;
                self.rule(chrome, PAD, y - 1.0, width - PAD * 2.0)?;
                Ok(y)
            }
        }
    }

    fn build_body(&mut self, body: &ContainerVisual, plates: &ContainerVisual, view: &View, data: &SheetData, width: f32) -> Result<f32> {
        match view {
            View::Island { .. } => self.build_island_body(body, plates, data, width),
            View::App { tab: Tab::Integrations } => self.build_integrations_body(body, plates, data, width),
            View::App { tab: Tab::General } => self.build_general_body(body, plates, data, width),
        }
    }

    fn draw_segmented_bar(
        &mut self,
        parent: &ContainerVisual,
        key: &str,
        bar: Rect,
        items: &[(String, HitKind)],
        active_idx: usize,
        in_body: bool,
    ) -> Result<()> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        self.plate(parent, bar, 10.0, self.palette.well, Some(self.palette.well_edge))?;
        let seg_w = (bar.w - 6.0) / items.len().max(1) as f32;
        if let Some((idx, _)) = items.iter().enumerate().find(|(i, _)| *i == active_idx) {
            let seg = Rect { x: bar.x + 3.0 + idx as f32 * seg_w, y: bar.y + 3.0, w: seg_w, h: bar.h - 6.0 };
            let prev_x = self.prev_segments.insert(key.to_string(), seg.x);
            let visual = self.plate_visual(parent, seg, 7.0, self.palette.pill_active, self.palette.pill_active_edge)?;
            visual.SetCenterPoint(Vector3::new((seg.w * s).round() / 2.0, (seg.h * s).round() / 2.0, 0.0))?;
            if self.slide_dir == 0.0 {
                if let Some(old_x) = prev_x.filter(|old| (*old - seg.x).abs() > 1.0) {
                    visual.SetOffset(Vector3::new((old_x * s).round(), (seg.y * s).round(), 0.0))?;
                    let obj: CompositionObject = visual.cast()?;
                    self.shared.motion.spring(&obj, h!("Offset.X"), (seg.x * s).round(), 0.32, 0.70)?;
                    self.shared.motion.spring_kicked(&obj, h!("Scale.X"), 1.0, 0.28, 0.60, 1.6)?;
                    self.shared.motion.spring_kicked(&obj, h!("Scale.Y"), 1.0, 0.32, 0.58, -0.9)?;
                }
            }
        }
        for (idx, (title, kind)) in items.iter().enumerate() {
            let seg = Rect { x: bar.x + 3.0 + idx as f32 * seg_w, y: bar.y + 3.0, w: seg_w, h: bar.h - 6.0 };
            let active = idx == active_idx;
            let ink = if active { self.palette.pill_active_ink } else { self.palette.ink2 };
            let label = self.fit(title, seg.w - 8.0, |t| draw::Item::SmallBold(t, ink))?;
            let label = self.painter.line(&[draw::Item::SmallBold(label, ink)], line_h)?;
            self.put(parent, &label, seg.x + (seg.w - label.width / s) / 2.0, seg.y + (seg.h - line_h / s) / 2.0)?;
            self.hits.push(HitBox { rect: seg, radius: 7.0, in_body, kind: kind.clone() });
        }
        Ok(())
    }

    fn build_island_body(&mut self, body: &ContainerVisual, plates: &ContainerVisual, data: &SheetData, width: f32) -> Result<f32> {
        let Some(island) = &data.island else {
            return Ok(PAD * 2.0);
        };
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;

        if let Some(picker_key) = self.picker.clone() {
            if let Some(field) = island.fields.iter().find(|f| f.key == picker_key) {
                let mut y = 12.0;
                let value = if island.id == "weather" && picker_key == "city" && island.values["custom_location"].is_string() {
                    &island.values["custom_location"]
                } else {
                    &island.values[field.key.as_str()]
                };
                y = self.draw_field(body, &island.id, field, value, y, width)?;
                if island.id == "weather" && picker_key == "city" {
                    let needle = self.search.trim();
                    let exact_preset = match &field.kind {
                        Kind::Pick { choices, .. } => choices.iter().any(|c| search_key(&c.label) == search_key(needle)),
                        _ => false,
                    };
                    if !needle.is_empty() && !exact_preset {
                        y += 10.0;
                        let cta = format!("Use \"{}\"", clip(needle, 24));
                        let btn_line = self.painter.line(&[draw::Item::SmallBold(cta, self.palette.solid_ink)], line_h)?;
                        let btn_w = (btn_line.width / s + 24.0).min(inner_w).ceil();
                        let btn_rect = Rect { x: PAD, y, w: btn_w, h: BTN_H };
                        self.plate(body, btn_rect, BTN_H / 2.0, self.palette.solid_bg, None)?;
                        self.put(body, &btn_line, btn_rect.x + 12.0, btn_rect.y + (BTN_H - line_h / s) / 2.0)?;
                        self.hits.push(HitBox {
                            rect: btn_rect,
                            radius: BTN_H / 2.0,
                            in_body: true,
                            kind: HitKind::SetCustomLocation(island.id.clone(), needle.to_string()),
                        });
                        y += BTN_H;
                    }
                }
                return Ok((y + 14.0).max(48.0));
            }
            self.picker = None;
        }

        let mut y = 12.0;
        if island.members.len() > 3 {
            let options = island
                .members
                .iter()
                .enumerate()
                .map(|(idx, (_, name))| (name.as_str(), idx == island.active_member, HitKind::Member(idx)));
            y = self.draw_filters(body, options, width, y)?;
        }
        let mut drew = false;
        let connect_cta = island.id == "calendar"
            && island.commands.iter().any(|(k, _)| k == "add-google")
            && !island.fields.iter().any(|f| f.key.starts_with("google-"));
        if connect_cta {
            let cta_line = self.painter.line(&[draw::Item::SmallBold("Connect Google Calendar".into(), self.palette.solid_ink)], line_h)?;
            let cta_rect = Rect { x: PAD, y, w: inner_w, h: BTN_H + 4.0 };
            self.plate(body, cta_rect, (BTN_H + 4.0) / 2.0, self.palette.solid_bg, None)?;
            self.put(body, &cta_line, cta_rect.x + (cta_rect.w - cta_line.width / s) / 2.0, cta_rect.y + (cta_rect.h - line_h / s) / 2.0)?;
            self.hits.push(HitBox {
                rect: cta_rect,
                radius: (BTN_H + 4.0) / 2.0,
                in_body: true,
                kind: HitKind::Pick("do:calendar:add-google".into()),
            });
            y += cta_rect.h + SECTION_GAP;
            drew = true;
        }

        let mut grouped_start: Option<f32> = None;
        let row_inset = 10.0;

        for field in &island.fields {
            let value = &island.values[field.key.as_str()];
            let is_disclosure = match &field.kind {
                Kind::Pick { choices, .. } => choices.len() > 4,
                Kind::Links { .. } => true,
                _ => false,
            };
            let is_row = is_disclosure || matches!(field.kind, Kind::Toggle);
            if is_row {
                if grouped_start.is_none() {
                    grouped_start = Some(y);
                } else {
                    self.rule(body, PAD + row_inset, y, inner_w - row_inset * 2.0)?;
                }
                if is_disclosure {
                    let summary = picker_summary(&island.id, field, value, &island.values);
                    y = self.draw_disclosure_row(
                        body,
                        &field.label,
                        &summary,
                        HitKind::OpenPicker(field.key.clone()),
                        y,
                        width,
                        row_inset,
                    )?;
                } else {
                    y = self.draw_toggle_row_inset(
                        body,
                        &format!("{}:{}", island.id, field.key),
                        &field.label,
                        &field.description,
                        value.as_bool() == Some(true),
                        HitKind::Pick(format!("set:{}:{}", island.id, field.key)),
                        (y, width),
                        row_inset,
                    )?;
                }
                drew = true;
            } else {
                self.flush_group(plates, &mut grouped_start, &mut y, inner_w)?;
                y = self.draw_field(body, &island.id, field, value, y, width)?;
                y += SECTION_GAP;
                drew = true;
            }
        }

        let cmds: Vec<&(String, String)> = island.commands.iter().filter(|(k, _)| !(connect_cta && k == "add-google")).collect();
        if !cmds.is_empty() {
            if grouped_start.is_none() {
                grouped_start = Some(y);
            } else {
                self.rule(body, PAD + row_inset, y, inner_w - row_inset * 2.0)?;
            }
            for (idx, (key, label)) in cmds.iter().enumerate() {
                if idx > 0 {
                    self.rule(body, PAD + row_inset, y, inner_w - row_inset * 2.0)?;
                }
                y = self.draw_command_row_inset(body, label, format!("do:{}:{key}", island.id), y, width, row_inset)?;
            }
            drew = true;
        }

        if let Some((label, description)) = island.keep {
            if grouped_start.is_none() {
                grouped_start = Some(y);
            } else {
                self.rule(body, PAD + row_inset, y, inner_w - row_inset * 2.0)?;
            }
            y = self.draw_toggle_row_inset(
                body,
                &format!("pin:{}", island.id),
                label,
                description,
                island.pinned,
                HitKind::Pick(format!("pin:{}", island.id)),
                (y, width),
                row_inset,
            )?;
            drew = true;
        }

        self.flush_group(plates, &mut grouped_start, &mut y, inner_w)?;

        if !drew {
            let line = self.painter.note("This marble has no configurable settings yet.", self.palette.ink2, inner_w * s)?;
            self.put(body, &line, PAD, y)?;
            y += line.height / s + PAD;
        }
        Ok(y.max(48.0))
    }

    fn flush_group(&self, plates: &ContainerVisual, start: &mut Option<f32>, y: &mut f32, inner_w: f32) -> Result<()> {
        if let Some(top) = start.take() {
            if *y > top {
                self.plate(
                    plates,
                    Rect { x: PAD, y: top, w: inner_w, h: *y - top },
                    14.0,
                    self.palette.well,
                    Some(self.palette.well_edge),
                )?;
            }
            *y += SECTION_GAP;
        }
        Ok(())
    }

    fn draw_field(&mut self, body: &ContainerVisual, island_id: &str, field: &Field, value: &Value, top: f32, width: f32) -> Result<f32> {
        match &field.kind {
            Kind::Toggle => self.draw_toggle_row(
                body,
                &format!("{island_id}:{}", field.key),
                &field.label,
                &field.description,
                value.as_bool() == Some(true),
                HitKind::Pick(format!("set:{island_id}:{}", field.key)),
                (top, width),
            ),
            Kind::Pick { choices, .. } => self.draw_choices(body, island_id, field, choices, value, (top, width)),
            Kind::Link { help } => self.draw_link_field(body, island_id, field, help, value, (top, width)),
            Kind::Links { names, .. } => self.draw_links_field(body, island_id, field, names, top, width),
        }
    }

    fn draw_links_field(
        &mut self,
        body: &ContainerVisual,
        island_id: &str,
        field: &Field,
        names: &[String],
        top: f32,
        width: f32,
    ) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;
        let mut y = top;
        if !field.description.is_empty() {
            let desc = self.painter.note(&field.description, self.palette.ink2, inner_w * s)?;
            self.put(body, &desc, PAD, y)?;
            y += desc.height / s + 8.0;
        } else {
            y += 5.0;
        }
        if names.is_empty() {
            let empty = Rect { x: PAD, y, w: inner_w, h: LINK_ROW };
            self.plate(body, empty, 10.0, self.palette.well, Some(self.palette.well_edge))?;
            let text = self.painter.line(&[draw::Item::Small("Nothing added yet".into(), self.palette.ink3)], line_h)?;
            self.put(body, &text, empty.x + 10.0, empty.y + (LINK_ROW - line_h / s) / 2.0)?;
            y += LINK_ROW + 6.0;
        }
        for (at, name) in names.iter().enumerate() {
            let row = Rect { x: PAD, y, w: inner_w, h: LINK_ROW };
            self.plate(body, row, 10.0, self.palette.well, Some(self.palette.well_edge))?;
            let text = self.painter.line(
                &[draw::Item::Small(self.fit(name, inner_w - 44.0, |t| draw::Item::Small(t, self.palette.ink))?, self.palette.ink)],
                line_h,
            )?;
            self.put(body, &text, row.x + 10.0, row.y + (LINK_ROW - line_h / s) / 2.0)?;
            let remove = Rect { x: row.x + row.w - 30.0, y: row.y + 2.0, w: 28.0, h: LINK_ROW - 4.0 };
            let cross = self.painter.line(&[draw::Item::Close(self.palette.ink2)], line_h)?;
            self.put(body, &cross, remove.x + (remove.w - cross.width / s) / 2.0, remove.y + (remove.h - line_h / s) / 2.0)?;
            self.hits.push(HitBox {
                rect: remove,
                radius: 8.0,
                in_body: true,
                kind: HitKind::Pick(format!("drop:{island_id}:{}:{at}", field.key)),
            });
            y += LINK_ROW + 6.0;
        }
        y += 2.0;
        let paste_label = self.painter.line(&[draw::Item::SmallBold("Paste link".into(), self.palette.solid_ink)], line_h)?;
        let paste_w = (paste_label.width / s + 24.0).ceil();
        let paste_rect = Rect { x: PAD, y, w: paste_w, h: BTN_H };
        self.plate(body, paste_rect, BTN_H / 2.0, self.palette.solid_bg, None)?;
        self.put(body, &paste_label, paste_rect.x + 12.0, paste_rect.y + (BTN_H - line_h / s) / 2.0)?;
        self.hits.push(HitBox {
            rect: paste_rect,
            radius: BTN_H / 2.0,
            in_body: true,
            kind: HitKind::Pick(format!("paste:{island_id}:{}", field.key)),
        });
        if island_id == "calendar" {
            let help = self.painter.line(
                &[draw::Item::SmallBold("Google iCal help".into(), self.palette.ink2), draw::Item::Chevron(self.palette.ink2)],
                line_h,
            )?;
            let rect = Rect { x: PAD + paste_w + GAP, y, w: help.width / s + 16.0, h: BTN_H };
            self.put(body, &help, rect.x + 8.0, y + (BTN_H - line_h / s) / 2.0)?;
            self.hits.push(HitBox { rect, radius: 10.0, in_body: true, kind: HitKind::Pick("do:calendar:help".into()) });
        }
        Ok(y + BTN_H)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        body: &ContainerVisual,
        key: &str,
        label: &str,
        description: &str,
        on: bool,
        kind: HitKind,
        (top, width): (f32, f32),
    ) -> Result<f32> {
        self.draw_toggle_row_inset(body, key, label, description, on, kind, (top, width), 0.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row_inset(
        &mut self,
        body: &ContainerVisual,
        key: &str,
        label: &str,
        description: &str,
        on: bool,
        kind: HitKind,
        (top, width): (f32, f32),
        inset: f32,
    ) -> Result<f32> {
        let s = self.scale;
        let left = PAD + inset;
        let right = width - PAD - inset;
        let inner_w = right - left;
        let control = if kind == HitKind::Disabled { 84.0 } else { SWITCH_W };
        let text_w = (inner_w - control - 14.0).max(80.0);
        let title = self.painter.block(label, false, self.palette.ink, text_w * s)?;
        let title_h = title.height / s;
        let desc = if description.is_empty() { None } else { Some(self.painter.note(description, self.palette.ink2, text_w * s)?) };
        let desc_h = desc.as_ref().map_or(0.0, |d| d.height / s + 3.0);
        let content_h = (title_h + desc_h).max(SWITCH_H);
        let row_h = (content_h + 12.0).max(ROW_H);
        let hit_pad = if inset > 0.0 { 0.0 } else { 6.0 };
        let row_rect = Rect { x: PAD - hit_pad, y: top, w: width - PAD * 2.0 + hit_pad * 2.0, h: row_h };
        let text_y = top + (row_h - (title_h + desc_h)) / 2.0;
        self.put(body, &title, left, text_y)?;
        if let Some(desc) = &desc {
            self.put(body, desc, left, text_y + title_h + 3.0)?;
        }
        let sw_x = right - SWITCH_W;
        let sw_y = top + (row_h - SWITCH_H) / 2.0;
        if kind == HitKind::Disabled {
            let unavailable =
                self.painter.line(&[draw::Item::Small("Unavailable".into(), self.palette.ink2)], self.painter.line_height())?;
            self.put(body, &unavailable, right - unavailable.width / s, top + (row_h - unavailable.height / s) / 2.0)?;
            return Ok(top + row_h);
        }
        self.draw_switch(body, key, sw_x, sw_y, on)?;
        self.hits.push(HitBox { rect: row_rect, radius: 10.0, in_body: true, kind });
        Ok(top + row_h)
    }

    fn draw_switch(&mut self, parent: &ContainerVisual, key: &str, x: f32, y: f32, on: bool) -> Result<()> {
        let s = self.scale;
        let track = Rect { x, y, w: SWITCH_W, h: SWITCH_H };
        let bg = if on { self.palette.switches.on } else { self.palette.switches.off };
        let edge = if on { None } else { Some(self.palette.well_edge) };
        self.plate(parent, track, SWITCH_H / 2.0, bg, edge)?;
        let pad = (SWITCH_H - THUMB) / 2.0;
        let tx = if on { x + SWITCH_W - pad - THUMB } else { x + pad };
        let thumb = Rect { x: tx, y: y + pad, w: THUMB, h: THUMB };
        let thumb_color = if on { self.palette.switches.thumb_on } else { self.palette.switches.thumb_off };
        let prev = self.prev_switches.insert(key.to_string(), on);
        let visual = self.plate_visual(parent, thumb, THUMB / 2.0, thumb_color, None)?;
        visual.SetCenterPoint(Vector3::new((thumb.w * s).round() / 2.0, (thumb.h * s).round() / 2.0, 0.0))?;
        if self.slide_dir == 0.0 && prev == Some(!on) {
            let old_x = if on { x + pad } else { x + SWITCH_W - pad - THUMB };
            visual.SetOffset(Vector3::new((old_x * s).round(), (thumb.y * s).round(), 0.0))?;
            let obj: CompositionObject = visual.cast()?;
            self.shared.motion.spring(&obj, h!("Offset.X"), (tx * s).round(), 0.30, 0.68)?;
            self.shared.motion.spring_kicked(&obj, h!("Scale.X"), 1.0, 0.26, 0.58, 2.8)?;
            self.shared.motion.spring_kicked(&obj, h!("Scale.Y"), 1.0, 0.30, 0.56, -1.4)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_disclosure_row(
        &mut self,
        body: &ContainerVisual,
        label: &str,
        summary: &[String],
        kind: HitKind,
        top: f32,
        width: f32,
        inset: f32,
    ) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let left = PAD + inset;
        let right = width - PAD - inset;
        let row_h = ROW_H + 4.0;
        let hit_pad = if inset > 0.0 { 0.0 } else { 6.0 };
        let row_rect = Rect { x: PAD - hit_pad, y: top, w: width - PAD * 2.0 + hit_pad * 2.0, h: row_h };
        let room = if summary.is_empty() { right - left - 22.0 } else { (right - left) * 0.56 };
        let title = self.fit(label, room, |text| draw::Item::Text { text, bold: false, color: self.palette.ink })?;
        let title = self.painter.line(&[draw::Item::Text { text: title, bold: false, color: self.palette.ink }], line_h)?;
        self.put(body, &title, left, top + (row_h - line_h / s) / 2.0)?;
        let chevron = self.painter.line(&[draw::Item::Chevron(self.palette.ink2)], line_h)?;
        let chev_x = right - chevron.width / s;
        self.put(body, &chevron, chev_x, top + (row_h - line_h / s) / 2.0)?;
        if !summary.is_empty() {
            let space = chev_x - left - title.width / s - 16.0;
            let item = |text| draw::Item::Small(text, self.palette.ink2);
            let mut value = self.fit(summary.last().unwrap(), space, item)?;
            for option in &summary[..summary.len() - 1] {
                if self.painter.measure(&[item(option.clone())])? <= space * s {
                    value.clone_from(option);
                    break;
                }
            }
            let sum = self.painter.line(&[draw::Item::Small(value, self.palette.ink2)], line_h)?;
            let sum_x = (chev_x - 6.0 - sum.width / s).max(left + title.width / s + 10.0);
            self.put(body, &sum, sum_x, top + (row_h - line_h / s) / 2.0)?;
        }
        self.hits.push(HitBox { rect: row_rect, radius: 10.0, in_body: true, kind });
        Ok(top + row_h)
    }

    fn draw_command_row_inset(&mut self, body: &ContainerVisual, label: &str, id: String, top: f32, width: f32, inset: f32) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let left = PAD + inset;
        let right = width - PAD - inset;
        let row_h = ROW_H;
        let hit_pad = if inset > 0.0 { 0.0 } else { 6.0 };
        let row_rect = Rect { x: PAD - hit_pad, y: top, w: width - PAD * 2.0 + hit_pad * 2.0, h: row_h };
        let text = self.painter.block(label, false, self.palette.ink, (right - left - 24.0) * s)?;
        let row_h = row_h.max(text.height / s + 12.0);
        let row_rect = Rect { h: row_h, ..row_rect };
        let chevron = self.painter.line(&[draw::Item::Chevron(self.palette.ink2)], line_h)?;
        self.put(body, &text, left, top + (row_h - text.height / s) / 2.0)?;
        self.put(body, &chevron, right - chevron.width / s, top + (row_h - line_h / s) / 2.0)?;
        self.hits.push(HitBox { rect: row_rect, radius: 10.0, in_body: true, kind: HitKind::Pick(id) });
        Ok(top + row_h)
    }

    fn draw_filters<'a>(
        &mut self,
        body: &ContainerVisual,
        options: impl Iterator<Item = (&'a str, bool, HitKind)>,
        width: f32,
        mut y: f32,
    ) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let mut x = PAD;
        for (name, active, kind) in options {
            let ink = if active { self.palette.pill_active_ink } else { self.palette.ink2 };
            let item = |text| draw::Item::SmallBold(text, ink);
            let text = self.painter.line(&[item(self.fit(name, width - PAD * 2.0 - 16.0, item)?)], line_h)?;
            let w = (text.width / s + 16.0).ceil();
            if x > PAD && x + w > width - PAD {
                x = PAD;
                y += PILL_H + 6.0;
            }
            let pill = Rect { x, y, w, h: PILL_H };
            let bg = if active { self.palette.pill_active } else { self.palette.well };
            let edge = if active { self.palette.pill_active_edge } else { Some(self.palette.well_edge) };
            self.plate(body, pill, PILL_H / 2.0, bg, edge)?;
            self.put(body, &text, x + 8.0, y + (PILL_H - line_h / s) / 2.0)?;
            self.hits.push(HitBox { rect: pill, radius: PILL_H / 2.0, in_body: true, kind });
            x += w + 6.0;
        }
        Ok(y + PILL_H + 8.0)
    }

    fn draw_choices(
        &mut self,
        body: &ContainerVisual,
        island_id: &str,
        field: &Field,
        choices: &[Choice],
        value: &Value,
        (top, width): (f32, f32),
    ) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;
        let mut y = top;
        let many = matches!(field.kind, Kind::Pick { many: true, .. });
        let selected: Vec<&str> = value.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if self.picker.is_none() {
            let label =
                self.painter.line(&[draw::Item::Text { text: field.label.clone(), bold: true, color: self.palette.ink }], line_h)?;
            self.put(body, &label, PAD, y)?;
            y += line_h / s + 4.0;
        } else if many {
            let count = format!("{} selected", selected.len());
            let badge = self.painter.line(&[draw::Item::SmallBold(count, self.palette.ink)], line_h)?;
            self.put(body, &badge, PAD, y)?;
            y += line_h / s + 4.0;
        }
        if !field.description.is_empty() && self.search.is_empty() {
            let desc = self.painter.note(&field.description, self.palette.ink2, inner_w * s)?;
            self.put(body, &desc, PAD, y)?;
            y += desc.height / s + 8.0;
        }
        let current = value.as_str().unwrap_or("");
        if !many && choices.len() <= 4 {
            let active_idx = choices.iter().position(|c| c.value == current).unwrap_or(0);
            let items: Vec<(String, HitKind)> =
                choices.iter().map(|c| (c.label.clone(), HitKind::Pick(format!("set:{island_id}:{}:{}", field.key, c.value)))).collect();
            self.draw_segmented_bar(
                body,
                &format!("seg:{island_id}:{}", field.key),
                Rect { x: PAD, y, w: inner_w, h: TABS_H },
                &items,
                active_idx,
                true,
            )?;
            return Ok(y + TABS_H);
        }
        if many && !selected.is_empty() && self.search.is_empty() {
            let mut px = PAD;
            let mut py = y;
            for &id in &selected {
                let Some(choice) = choices.iter().find(|c| c.value == id) else {
                    continue;
                };
                let text = self.painter.line(
                    &[
                        draw::Item::SmallBold(clip(&choice.label, 18), self.palette.pill_active_ink),
                        draw::Item::Close(self.palette.pill_active_ink),
                    ],
                    line_h,
                )?;
                let pw = (text.width / s + 16.0).min(inner_w).ceil();
                if px > PAD && px + pw > width - PAD {
                    px = PAD;
                    py += PILL_H + 6.0;
                }
                let pill = Rect { x: px, y: py, w: pw, h: PILL_H };
                self.plate(body, pill, PILL_H / 2.0, self.palette.pill_active, self.palette.pill_active_edge)?;
                self.put(body, &text, pill.x + 8.0, pill.y + (PILL_H - line_h / s) / 2.0)?;
                self.hits.push(HitBox {
                    rect: pill,
                    radius: PILL_H / 2.0,
                    in_body: true,
                    kind: HitKind::Pick(format!("set:{island_id}:{}:{}", field.key, choice.value)),
                });
                px += pw + 6.0;
            }
            y = py + PILL_H + 10.0;
        }

        let mut groups: Vec<&str> = Vec::new();
        for choice in choices {
            if !choice.group.is_empty() && !groups.contains(&choice.group.as_str()) {
                groups.push(choice.group.as_str());
            }
        }
        let active_group = self.group_filters.get(&field.key).cloned().unwrap_or_default();
        if groups.len() > 1 && self.search.is_empty() {
            let options = std::iter::once("").chain(groups).map(|group| {
                let name = if group.is_empty() { "All" } else { short_group(group) };
                (name, active_group == group, HitKind::GroupFilter(field.key.clone(), group.to_string()))
            });
            y = self.draw_filters(body, options, width, y)?;
        }

        let needle = search_key(&self.search);
        let filtered: Vec<&Choice> = choices
            .iter()
            .filter(|c| active_group.is_empty() || c.group == active_group)
            .filter(|c| matches_search(&needle, &[&c.label, &c.value, &c.group]))
            .collect();

        if filtered.is_empty() {
            if island_id == "weather" && field.key == "city" && !needle.is_empty() {
                return Ok(y);
            }
            let hint = if !active_group.is_empty() {
                "No matches in this group. Choose All to see every group."
            } else {
                "No matches. Try another name or press Esc to clear."
            };
            let empty = self.painter.note(hint, self.palette.ink2, inner_w * s)?;
            self.put(body, &empty, PAD + 4.0, y + 4.0)?;
            return Ok(y + empty.height / s + 12.0);
        }

        let col_w = (inner_w - GAP) / 2.0;
        for (idx, choice) in filtered.iter().enumerate() {
            let col = idx % 2;
            let row = idx / 2;
            let cell = Rect { x: PAD + col as f32 * (col_w + GAP), y: y + row as f32 * (CHOICE_H + 6.0), w: col_w, h: CHOICE_H };
            let picked = if many { selected.contains(&choice.value.as_str()) } else { choice.value == current };
            let bg = if picked { self.palette.pill_active } else { self.palette.well };
            let edge = if picked { self.palette.pill_active_edge } else { Some(self.palette.well_edge) };
            self.plate(body, cell, 9.0, bg, edge)?;
            let txt_ink = if picked { self.palette.pill_active_ink } else { self.palette.ink };
            let mut items = Vec::new();
            if picked {
                items.push(draw::Item::Check(txt_ink));
            } else if many {
                items.push(draw::Item::Plus(self.palette.ink2));
            }
            let room = cell.w - 18.0 - if items.is_empty() { 0.0 } else { 20.0 };
            let label = self.fit(&choice.label, room, |t| draw::Item::Small(t, txt_ink))?;
            items.push(draw::Item::Small(label, txt_ink));
            let text = self.painter.line(&items, line_h)?;
            self.put(body, &text, cell.x + 8.0, cell.y + (CHOICE_H - line_h / s) / 2.0)?;
            self.hits.push(HitBox {
                rect: cell,
                radius: 9.0,
                in_body: true,
                kind: HitKind::Choice(format!("set:{island_id}:{}:{}", field.key, choice.value)),
            });
        }
        let rows = filtered.len().div_ceil(2) as f32;
        Ok(y + rows * (CHOICE_H + 6.0) - 6.0)
    }

    fn draw_link_field(
        &mut self,
        body: &ContainerVisual,
        island_id: &str,
        field: &Field,
        _help: &str,
        value: &Value,
        (top, width): (f32, f32),
    ) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;
        let mut y = top;
        let label = self.painter.line(&[draw::Item::Text { text: field.label.clone(), bold: true, color: self.palette.ink }], line_h)?;
        self.put(body, &label, PAD, y)?;
        y += line_h / s + 3.0;
        if !field.description.is_empty() {
            let desc = self.painter.note(&field.description, self.palette.ink2, inner_w * s)?;
            self.put(body, &desc, PAD, y)?;
            y += desc.height / s + 8.0;
        } else {
            y += 5.0;
        }
        let status_text = match value.as_str() {
            Some(url) => format!("Connected \u{b7} {}", fetch::host(url)),
            None => "Not connected yet".to_string(),
        };
        let status_box = Rect { x: PAD, y, w: inner_w, h: 32.0 };
        self.plate(body, status_box, 10.0, self.palette.well, Some(self.palette.well_edge))?;
        let status_ink = if value.is_string() { self.palette.ink } else { self.palette.ink3 };
        let status = self.painter.line(&[draw::Item::Small(clip(&status_text, 40), status_ink)], line_h)?;
        self.put(body, &status, status_box.x + 10.0, status_box.y + (32.0 - line_h / s) / 2.0)?;
        y += 32.0 + 8.0;

        let mut bx = PAD;
        let paste_label = self.painter.line(&[draw::Item::SmallBold("Paste link".into(), self.palette.solid_ink)], line_h)?;
        let paste_w = (paste_label.width / s + 24.0).ceil();
        let paste_rect = Rect { x: bx, y, w: paste_w, h: BTN_H };
        self.plate(body, paste_rect, BTN_H / 2.0, self.palette.solid_bg, None)?;
        self.put(body, &paste_label, paste_rect.x + 12.0, paste_rect.y + (BTN_H - line_h / s) / 2.0)?;
        self.hits.push(HitBox {
            rect: paste_rect,
            radius: BTN_H / 2.0,
            in_body: true,
            kind: HitKind::Pick(format!("paste:{island_id}:{}", field.key)),
        });
        bx += paste_w + 8.0;

        if value.is_string() {
            let remove_label = self.painter.line(&[draw::Item::SmallBold("Remove".into(), self.palette.ink)], line_h)?;
            let remove_w = (remove_label.width / s + 22.0).ceil();
            let remove_rect = Rect { x: bx, y, w: remove_w, h: BTN_H };
            self.plate(body, remove_rect, BTN_H / 2.0, self.palette.well, Some(self.palette.well_edge))?;
            self.put(body, &remove_label, remove_rect.x + 11.0, remove_rect.y + (BTN_H - line_h / s) / 2.0)?;
            self.hits.push(HitBox {
                rect: remove_rect,
                radius: BTN_H / 2.0,
                in_body: true,
                kind: HitKind::Pick(format!("clear:{island_id}:{}", field.key)),
            });
        }
        Ok(y + BTN_H)
    }

    fn build_integrations_body(&mut self, body: &ContainerVisual, plates: &ContainerVisual, data: &SheetData, width: f32) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;
        let mut y = 12.0;

        let needle = search_key(&self.search);
        let unadded_detected = data.catalog.iter().filter(|c| c.entry.detected && !c.entry.enabled).count();
        if unadded_detected > 0 && needle.is_empty() {
            let summary_text = match unadded_detected {
                1 => "Found 1 app you can add".to_string(),
                n => format!("Found {n} apps you can add"),
            };
            let scan_label = self.painter.line(&[draw::Item::SmallBold("Add".into(), self.palette.solid_ink)], line_h)?;
            let scan_w = (scan_label.width / s + 20.0).ceil();
            let bar = Rect { x: PAD, y, w: inner_w, h: 38.0 };
            self.plate(plates, bar, 12.0, self.palette.well, Some(self.palette.well_edge))?;
            let info = self.painter.line(&[draw::Item::Small(clip(&summary_text, 34), self.palette.ink2)], line_h)?;
            self.put(body, &info, bar.x + 12.0, bar.y + (38.0 - line_h / s) / 2.0)?;
            let scan_rect = Rect { x: bar.x + bar.w - scan_w - 6.0, y: bar.y + (38.0 - PILL_H) / 2.0, w: scan_w, h: PILL_H };
            self.plate(body, scan_rect, PILL_H / 2.0, self.palette.solid_bg, None)?;
            self.put(body, &scan_label, scan_rect.x + 10.0, scan_rect.y + (PILL_H - line_h / s) / 2.0)?;
            self.hits.push(HitBox { rect: scan_rect, radius: PILL_H / 2.0, in_body: true, kind: HitKind::DetectApps });
            y += 38.0 + 14.0;
        }

        let visible: Vec<&CatalogView> = data
            .catalog
            .iter()
            .filter(|c| c.entry.origin != Origin::Developer || c.entry.enabled)
            .filter(|c| catalog_matches(&needle, &c.entry))
            .collect();
        if visible.is_empty() {
            let title = self
                .painter
                .line(&[draw::Item::Text { text: "No matching marbles".into(), bold: true, color: self.palette.ink }], line_h)?;
            self.put(body, &title, PAD + 4.0, y + 4.0)?;
            let help = self.painter.note("Try another name or press Esc to clear the search.", self.palette.ink2, (inner_w - 8.0) * s)?;
            self.put(body, &help, PAD + 4.0, y + line_h / s + 8.0)?;
            return Ok(y + (line_h + help.height) / s + 24.0);
        }
        for heading in ["AI Agents", "Widgets", "Your Marbles"] {
            let group: Vec<_> = visible.iter().filter(|item| catalog_group(&item.entry) == heading).collect();
            if group.is_empty() {
                continue;
            }
            let head = self.painter.line(&[draw::Item::SmallBold(heading.into(), self.palette.ink2)], line_h)?;
            self.put(body, &head, PAD + 4.0, y)?;
            y += line_h / s + 6.0;
            let top = y;
            for (idx, item) in group.iter().enumerate() {
                if idx > 0 {
                    self.rule(body, PAD + 50.0, y, inner_w - 60.0)?;
                }
                y = self.draw_catalog_row(body, item, y, width)?;
            }
            self.plate(plates, Rect { x: PAD, y: top, w: inner_w, h: y - top }, 14.0, self.palette.well, Some(self.palette.well_edge))?;
            y += 14.0;
        }

        if !needle.is_empty() {
            return Ok(y);
        }
        let note = self.painter.note("Ask your AI to build a custom marble.", self.palette.ink2, (inner_w - 140.0) * s)?;
        let open_line = self.painter.line(&[draw::Item::SmallBold("Packages folder".into(), self.palette.ink2)], line_h)?;
        let open_w = (open_line.width / s + 18.0).ceil();
        let row_h = (note.height / s).max(PILL_H);
        self.put(body, &note, PAD + 4.0, y + (row_h - note.height / s) / 2.0)?;
        let open_rect = Rect { x: width - PAD - open_w, y: y + (row_h - PILL_H) / 2.0, w: open_w, h: PILL_H };
        self.plate(body, open_rect, PILL_H / 2.0, self.palette.well, Some(self.palette.well_edge))?;
        self.put(body, &open_line, open_rect.x + 9.0, open_rect.y + (PILL_H - line_h / s) / 2.0)?;
        self.hits.push(HitBox { rect: open_rect, radius: PILL_H / 2.0, in_body: true, kind: HitKind::OpenPackagesFolder });
        Ok(y + row_h + 14.0)
    }

    fn draw_icon_tile(&self, parent: &ContainerVisual, glyph: &Option<(Glyph, Rgba)>, x: f32, y: f32) -> Result<()> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let (bg, edge, ink) = match glyph {
            Some((_, color)) if (color.0 - color.1).abs() >= 0.08 || (color.1 - color.2).abs() >= 0.08 => {
                let tint = argb(40, (color.0 * 255.0).round() as u8, (color.1 * 255.0).round() as u8, (color.2 * 255.0).round() as u8);
                let border = argb(70, (color.0 * 255.0).round() as u8, (color.1 * 255.0).round() as u8, (color.2 * 255.0).round() as u8);
                (tint, Some(border), *color)
            }
            Some((_, color)) => (self.palette.well, Some(self.palette.well_edge), glyph_ink(*color, self.palette.ink)),
            None => (self.palette.well, Some(self.palette.well_edge), self.palette.ink),
        };
        self.plate(parent, Rect { x, y, w: TILE_SIZE, h: TILE_SIZE }, 8.0, bg, edge)?;
        if let Some((g, _)) = glyph {
            let line = self.painter.line(&[draw_glyph(g, ink)], line_h)?;
            self.put(parent, &line, x + (TILE_SIZE - line.width / s) / 2.0, y + (TILE_SIZE - line.height / s) / 2.0)?;
        }
        Ok(())
    }

    fn draw_catalog_row(&mut self, body: &ContainerVisual, item: &CatalogView, top: f32, width: f32) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let entry = &item.entry;
        let row_h = CATALOG_ROW_H;
        let left = PAD + 10.0;
        let right = width - PAD - 10.0;

        self.draw_icon_tile(body, &item.glyph, left, top + (row_h - TILE_SIZE) / 2.0)?;

        let text_x = left + TILE_SIZE + 10.0;
        let sw_x = right - SWITCH_W;
        let sw_y = top + (row_h - SWITCH_H) / 2.0;
        let label_w = sw_x - text_x - if entry.has_settings { 36.0 } else { 12.0 };
        let tag = status_tag(entry);
        let tag_w = if tag.is_empty() { 0.0 } else { self.painter.measure(&[draw::Item::Small(tag.into(), self.palette.ink2)])? / s + 9.0 };
        let title = self.fit(&entry.title, label_w - tag_w, |text| draw::Item::Text { text, bold: true, color: self.palette.ink })?;
        let mut head_items = vec![draw::Item::Text { text: title, bold: true, color: self.palette.ink }];
        if !tag.is_empty() {
            head_items.push(draw::Item::Small(tag.to_string(), self.palette.ink2));
        }
        let title_line = self.painter.line(&head_items, line_h)?;
        self.put(body, &title_line, text_x, top + 6.0)?;

        let summary = catalog_summary(entry);
        let summary = self.fit(summary, label_w, |text| draw::Item::Small(text, self.palette.ink2))?;
        let sub_line = self.painter.line(&[draw::Item::Small(summary, self.palette.ink2)], line_h)?;
        self.put(body, &sub_line, text_x, top + 25.0)?;

        if entry.has_settings {
            let chevron = self.painter.line(&[draw::Item::Chevron(self.palette.ink3)], line_h)?;
            self.put(body, &chevron, sw_x - 10.0 - chevron.width / s, top + (row_h - line_h / s) / 2.0)?;
            let row_hit = Rect { x: PAD, y: top, w: sw_x - PAD - 4.0, h: row_h };
            self.hits.push(HitBox { rect: row_hit, radius: 10.0, in_body: true, kind: HitKind::OpenIsland(entry.id.clone()) });
        }

        self.draw_switch(body, &format!("show:{}", entry.id), sw_x, sw_y, entry.enabled)?;
        let start = if entry.has_settings { sw_x - 4.0 } else { PAD };
        let sw_hit = Rect { x: start, y: top + 2.0, w: width - PAD - start, h: row_h - 4.0 };
        self.hits.push(HitBox { rect: sw_hit, radius: 12.0, in_body: true, kind: HitKind::Pick(format!("show:{}", entry.id)) });
        Ok(top + row_h)
    }

    fn build_general_body(&mut self, body: &ContainerVisual, plates: &ContainerVisual, data: &SheetData, width: f32) -> Result<f32> {
        let s = self.scale;
        let line_h = self.painter.line_height();
        let inner_w = width - PAD * 2.0;
        let mut y = 12.0;

        let inset = 10.0;
        let behavior_top = y;
        y = self.draw_toggle_row_inset(
            body,
            "general:pause",
            "Pause alerts",
            "Show updates without pop-ups or pulsing dots.",
            data.paused,
            HitKind::Pick("pause".into()),
            (y, width),
            inset,
        )?;
        self.rule(body, PAD + inset, y, inner_w - inset * 2.0)?;
        let login_note = match data.login {
            Some(_) => "Open Marbles when you sign in to Windows",
            None => "Install Marbles to enable this option.",
        };
        y = self.draw_toggle_row_inset(
            body,
            "general:login",
            "Start Marbles with Windows",
            login_note,
            data.login.unwrap_or(false),
            if data.login.is_some() { HitKind::Pick("login".into()) } else { HitKind::Disabled },
            (y, width),
            inset,
        )?;
        self.plate(
            plates,
            Rect { x: PAD, y: behavior_top, w: inner_w, h: y - behavior_top },
            14.0,
            self.palette.well,
            Some(self.palette.well_edge),
        )?;
        y += 12.0;

        let help_top = y;
        let help_rows =
            [("guide", "How Marbles works"), ("news", "What's new"), ("feedback", "Send feedback on GitHub"), ("log", "Open local log")];
        for (idx, (id, label)) in help_rows.iter().enumerate() {
            if idx > 0 {
                self.rule(body, PAD + inset, y, inner_w - inset * 2.0)?;
            }
            y = self.draw_command_row_inset(body, label, (*id).to_string(), y, width, inset)?;
        }
        self.plate(
            plates,
            Rect { x: PAD, y: help_top, w: inner_w, h: y - help_top },
            14.0,
            self.palette.well,
            Some(self.palette.well_edge),
        )?;
        y += 12.0;

        let ver_line = self.painter.line(&[draw::Item::Small(format!("Marbles v{}", data.version), self.palette.ink2)], line_h)?;
        self.put(body, &ver_line, PAD + 2.0, y + (BTN_H - line_h / s) / 2.0)?;

        let quit_line = self.painter.line(&[draw::Item::SmallBold("Quit Marbles".into(), self.palette.ink)], line_h)?;
        let quit_w = (quit_line.width / s + 22.0).ceil();
        let quit_rect = Rect { x: width - PAD - quit_w, y, w: quit_w, h: BTN_H };
        self.plate(body, quit_rect, BTN_H / 2.0, self.palette.well, Some(self.palette.well_edge))?;
        self.put(body, &quit_line, quit_rect.x + 11.0, quit_rect.y + (BTN_H - line_h / s) / 2.0)?;
        self.hits.push(HitBox { rect: quit_rect, radius: BTN_H / 2.0, in_body: true, kind: HitKind::Pick("quit".into()) });

        Ok(y + BTN_H + 14.0)
    }

    fn build_notice(&self, chrome: &ContainerVisual, width: f32, top: f32) -> Result<f32> {
        let Some(text) = &self.notice else {
            return Ok(0.0);
        };
        let s = self.scale;
        let inner_w = width - PAD * 2.0;
        let block = self.painter.note(text, self.palette.ink, (inner_w - 20.0) * s)?;
        let box_h = (block.height / s + 14.0).ceil();
        let rect = Rect { x: PAD, y: top + 6.0, w: inner_w, h: box_h };
        self.plate(chrome, rect, 10.0, self.palette.notice_bg, Some(self.palette.well_edge))?;
        self.put(chrome, &block, rect.x + 10.0, rect.y + 7.0)?;
        Ok(box_h + 16.0)
    }

    fn put(&self, parent: &ContainerVisual, line: &draw::Line, x: f32, y: f32) -> Result<()> {
        let s = self.scale;
        let visual = self.comp.CreateSpriteVisual()?;
        visual.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        visual.SetSize(Vector2::new(line.width, line.height))?;
        visual.SetOffset(Vector3::new((x * s).round(), (y * s).round(), 0.0))?;
        parent.Children()?.InsertAtTop(&visual)
    }

    fn plate(&self, parent: &ContainerVisual, rect: Rect, radius: f32, fill: Color, edge: Option<Color>) -> Result<()> {
        self.plate_visual(parent, rect, radius, fill, edge).map(|_| ())
    }

    fn plate_visual(&self, parent: &ContainerVisual, rect: Rect, radius: f32, fill: Color, edge: Option<Color>) -> Result<ShapeVisual> {
        let s = self.scale;
        let size = Vector2::new((rect.w * s).round().max(1.0), (rect.h * s).round().max(1.0));
        let r = (radius * s).round();
        let geo = self.comp.CreateRoundedRectangleGeometry()?;
        geo.SetSize(size)?;
        geo.SetCornerRadius(Vector2::new(r, r))?;
        let shape = self.comp.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetFillBrush(&self.comp.CreateColorBrushWithColor(fill)?)?;
        if let Some(stroke) = edge {
            shape.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(stroke)?)?;
            shape.SetStrokeThickness(s.max(1.0).round())?;
        }
        let visual = self.comp.CreateShapeVisual()?;
        visual.SetSize(size)?;
        visual.SetOffset(Vector3::new((rect.x * s).round(), (rect.y * s).round(), 0.0))?;
        visual.Shapes()?.Append(&shape)?;
        parent.Children()?.InsertAtTop(&visual)?;
        Ok(visual)
    }

    fn rule(&self, parent: &ContainerVisual, x: f32, y: f32, w: f32) -> Result<()> {
        let s = self.scale;
        let visual = self.comp.CreateSpriteVisual()?;
        visual.SetBrush(&self.comp.CreateColorBrushWithColor(self.palette.hair)?)?;
        visual.SetSize(Vector2::new((w * s).round(), s.max(1.0).round()))?;
        visual.SetOffset(Vector3::new((x * s).round(), (y * s).round(), 0.0))?;
        parent.Children()?.InsertAtTop(&visual)
    }
}

fn make_hover(comp: &Compositor, color: Color) -> Result<(ShapeVisual, CompositionRoundedRectangleGeometry, CompositionColorBrush)> {
    let geo = comp.CreateRoundedRectangleGeometry()?;
    geo.SetSize(Vector2::new(1.0, 1.0))?;
    let brush = comp.CreateColorBrushWithColor(color)?;
    let shape = comp.CreateSpriteShapeWithGeometry(&geo)?;
    shape.SetFillBrush(&brush)?;
    let visual = comp.CreateShapeVisual()?;
    visual.SetSize(Vector2::new(1.0, 1.0))?;
    visual.Shapes()?.Append(&shape)?;
    visual.SetOpacity(0.0)?;
    Ok((visual, geo, brush))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    top: f32,
    h: f32,
    travel: f32,
    view: f32,
    max: f32,
}

impl Thumb {
    fn holds(&self, at: f32) -> bool {
        at >= self.top && at < self.top + self.h
    }

    fn scroll_for(&self, top: f32) -> f32 {
        ((top - BAR_PAD) / self.travel * self.max).clamp(0.0, self.max)
    }

    fn page(&self, scroll: f32, at: f32) -> f32 {
        if at < self.top {
            return (scroll - self.view).max(0.0);
        }
        (scroll + self.view).min(self.max)
    }
}

fn viewport(hits: &[HitBox], content: f32, available: f32) -> (f32, f32) {
    let limit = MAX_BODY_H.min(available);
    if content <= limit {
        return (content, 0.0);
    }
    let inset = (limit - ROW_H).clamp(0.0, GAP);
    let bottom = limit - inset;
    let edge = hits
        .iter()
        .filter(|hit| hit.in_body)
        .map(|hit| hit.rect)
        .filter(|rect| rect.y >= ROW_H && rect.y < bottom && rect.y + rect.h > bottom)
        .map(|rect| rect.y)
        .fold(bottom, f32::min);
    (edge, inset)
}

fn thumb(view: f32, content: f32, scroll: f32) -> Option<Thumb> {
    let max = content - view;
    if max <= 0.0 {
        return None;
    }
    let track = (view - BAR_PAD * 2.0).max(20.0);
    let h = ((view / content) * track).clamp(BAR_SHORTEST.min(0.75 * track), track - 1.0);
    let travel = track - h;
    Some(Thumb { top: BAR_PAD + scroll / max * travel, h, travel, view, max })
}

fn picker_summary(island_id: &str, field: &Field, value: &Value, all_values: &Value) -> Vec<String> {
    match &field.kind {
        Kind::Pick { choices, many: false } => {
            if island_id == "weather" && field.key == "city" {
                if let Some(custom) = all_values["custom_location"].as_str().filter(|s| !s.is_empty()) {
                    return vec![custom.to_string()];
                }
            }
            let current = value.as_str().unwrap_or("");
            vec![choices.iter().find(|c| c.value == current).map_or_else(|| "Not set".to_string(), |c| c.label.clone())]
        }
        Kind::Pick { choices, many: true } => {
            let selected: Vec<&str> = value.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if selected.is_empty() {
                return vec!["None".into()];
            }
            let labels: Vec<&str> =
                selected.iter().filter_map(|id| choices.iter().find(|c| c.value == *id).map(|c| c.label.as_str())).collect();
            if labels.is_empty() {
                return vec![format!("{} selected", selected.len())];
            }
            if labels.len() == 1 {
                return vec![labels[0].into()];
            }
            let mut options = Vec::new();
            for shown in (1..=labels.len().min(4)).rev() {
                let mut label = labels[..shown].join(", ");
                if shown < labels.len() {
                    label.push_str(&format!(", +{}", labels.len() - shown));
                }
                options.push(label);
            }
            options
        }
        Kind::Links { names, .. } => vec![match names.len() {
            0 => "None".to_string(),
            1 => "1 link".to_string(),
            n => format!("{n} links"),
        }],
        _ => Vec::new(),
    }
}

fn catalog_group(entry: &CatalogEntry) -> &'static str {
    if entry.category == "AI agents" || entry.id.starts_with("agent/") {
        return "AI Agents";
    }
    match entry.category.as_str() {
        "Productivity" | "Finance" | "Media" | "System" => "Widgets",
        _ => "Your Marbles",
    }
}

fn catalog_summary(entry: &CatalogEntry) -> &str {
    if !entry.summary.is_empty() {
        return &entry.summary;
    }
    match entry.origin {
        Origin::Package => "Updates from your Packages folder",
        Origin::Custom => "Updates from an app or script",
        _ => &entry.category,
    }
}

fn catalog_matches(needle: &str, entry: &CatalogEntry) -> bool {
    matches_search(needle, &[&entry.id, &entry.title, &entry.category, catalog_group(entry), catalog_summary(entry), status_tag(entry)])
}

fn status_tag(entry: &CatalogEntry) -> &'static str {
    if entry.enabled && !entry.shown {
        return if entry.category == "AI agents" || entry.id.starts_with("agent/") { "· When app opens" } else { "· Hidden" };
    }
    if entry.running {
        return "\u{b7} Running";
    }
    if entry.detected {
        return "\u{b7} Detected";
    }
    match entry.origin {
        Origin::Package => "\u{b7} Package",
        Origin::Custom => "\u{b7} Custom",
        Origin::Developer => "\u{b7} Dev",
        Origin::Verified | Origin::Internal => "",
    }
}

fn search_key(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|ch| match ch {
            'á' | 'â' | 'à' | 'ã' | 'ä' | 'å' => Some('a'),
            'é' | 'ê' | 'è' | 'ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' => Some('i'),
            'ó' | 'ô' | 'ò' | 'õ' | 'ö' | 'ø' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' => Some('u'),
            'ñ' => Some('n'),
            'ç' => Some('c'),
            '\u{300}'..='\u{36f}' => None,
            '-' | '_' | '/' => Some(' '),
            other => Some(other),
        })
        .collect()
}

fn matches_search(needle: &str, fields: &[&str]) -> bool {
    if needle.is_empty() {
        return true;
    }
    let label = search_key(&fields.join(" "));
    needle.split_whitespace().all(|word| label.contains(word))
}

fn short_group(group: &str) -> &str {
    match group {
        "Europe and Africa" => "Europe & Africa",
        "Asia and Pacific" => "Asia & Pacific",
        other => other,
    }
}

fn place_sheet(point: Vector2, size: Vector2, room: Vector2) -> (Rect, Vector2) {
    let x = (point.X - size.X / 2.0).clamp(MARGIN, (room.X - size.X - MARGIN).max(MARGIN));
    let above = point.Y - size.Y - 8.0;
    let y = if above >= MARGIN { above } else { (room.Y - size.Y - MARGIN).max(MARGIN) };
    let anchor = Vector2::new(point.X.clamp(x + 24.0, x + size.X - 24.0), (y + size.Y).min(room.Y - MARGIN));
    (Rect { x: x.round(), y: y.round(), w: size.X, h: size.Y }, anchor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_sheet_keeps_popup_inside_screen_bounds() {
        let room = Vector2::new(1920.0, 1032.0);
        let size = Vector2::new(364.0, 420.0);
        let (near_right, _) = place_sheet(Vector2::new(1900.0, 1020.0), size, room);
        assert!(near_right.x + near_right.w <= room.X - MARGIN + 1.0);
        assert!(near_right.y >= MARGIN);
        let (near_top, _) = place_sheet(Vector2::new(500.0, 100.0), size, room);
        assert!(near_top.y >= MARGIN);
        assert!(near_top.y + near_top.h <= room.Y - MARGIN + 1.0);
        let (near_left, _) = place_sheet(Vector2::new(10.0, 900.0), size, room);
        assert!(near_left.x >= MARGIN);
    }

    #[test]
    fn status_tags_prioritize_running_then_detected_then_origin() {
        let base = CatalogEntry {
            id: "claude".into(),
            title: "Claude Code".into(),
            summary: String::new(),
            category: "AI agents".into(),
            origin: Origin::Verified,
            detected: false,
            running: false,
            shown: false,
            enabled: false,
            has_settings: true,
        };
        assert_eq!(status_tag(&base), "");
        assert!(catalog_matches("widgets", &CatalogEntry { category: "Finance".into(), ..base.clone() }));
        assert!(catalog_matches("running claude", &CatalogEntry { running: true, ..base.clone() }));
        assert!(!catalog_matches("running claude", &base));
        assert_eq!(status_tag(&CatalogEntry { enabled: true, ..base.clone() }), "· When app opens");
        assert_eq!(status_tag(&CatalogEntry { enabled: true, shown: true, ..base.clone() }), "");
        assert_eq!(status_tag(&CatalogEntry { detected: true, ..base.clone() }), "\u{b7} Detected");
        assert_eq!(status_tag(&CatalogEntry { detected: true, running: true, ..base.clone() }), "\u{b7} Running");
        assert_eq!(status_tag(&CatalogEntry { origin: Origin::Package, ..base.clone() }), "\u{b7} Package");
        assert_eq!(status_tag(&CatalogEntry { origin: Origin::Custom, ..base }), "\u{b7} Custom");
    }

    #[test]
    fn the_docs_state_the_scrollbar_sizes() {
        let dock = include_str!("../../DOCK.md");
        for phrase in [
            format!("A popup taller than {MAX_BODY_H} px scrolls"),
            format!(
                "a {BAR_THIN} px bar at the right edge that takes the pointer {BAR_REACH} px wide and widens to {BAR_WIDE} px under it"
            ),
        ] {
            assert!(dock.contains(&phrase), "DOCK.md no longer says \"{phrase}\": make it match the code");
        }
    }

    #[test]
    fn the_first_view_fits_whole_rows_and_a_short_track_still_reaches_both_ends() {
        let hit = |top, in_body| HitBox {
            rect: Rect { x: 0.0, y: top, w: 80.0, h: 40.0 },
            radius: 8.0,
            in_body,
            kind: HitKind::OpenIsland("calendar".into()),
        };
        let rows = [hit(235.0, false), hit(210.0, true), hit(250.0, true)];
        assert_eq!(viewport(&rows, 300.0, 300.0), (300.0, 0.0));
        assert_eq!(thumb(300.0, 300.0, 0.0), None);
        assert_eq!(thumb(300.0, 120.0, 0.0), None);
        let (view, pad) = viewport(&rows, 300.0, 280.0);
        assert_eq!(view, 250.0);
        assert!(pad > 0.0 && view + pad <= 280.0);
        let (view, _) = viewport(&rows, 300.0, ROW_H);
        let start = thumb(view, 300.0, 0.0).unwrap();
        assert_eq!(start.scroll_for(start.top), 0.0);
        assert_eq!(start.scroll_for(start.top + start.travel), 300.0 - view);
    }

    #[test]
    fn a_press_on_the_track_turns_one_page_toward_it_and_stops_at_the_ends() {
        let bar = thumb(MAX_BODY_H, 1000.0, 200.0).unwrap();
        assert_eq!(bar.page(200.0, bar.top + bar.h + 1.0), 570.0, "below the thumb, never past the end");
        assert_eq!(bar.page(200.0, bar.top - 1.0), 0.0, "above the thumb, never before the start");
        let top = thumb(MAX_BODY_H, 2000.0, 0.0).unwrap();
        assert_eq!(top.page(0.0, MAX_BODY_H - 1.0), MAX_BODY_H);
    }

    #[test]
    fn searches_across_labels_groups_and_ids_and_formats_picker_summaries() {
        let city = ["São Paulo", "sao-paulo", "Americas"];
        for query in ["Sao Paulo", "americas são", "sao-Paulo", "Sa\u{303}o Paulo"] {
            assert!(matches_search(&search_key(query), &city), "{query}");
        }
        assert!(!matches_search(&search_key("sao paris"), &city));
        assert_eq!(Tab::Integrations.label(), "Marbles");
        let cities = Field::new(
            "cities",
            "Cities",
            Kind::Pick {
                choices: vec![
                    Choice::new("london", "London", ""),
                    Choice::new("sf", "San Francisco", ""),
                    Choice::new("tokyo", "Tokyo", ""),
                ],
                many: true,
            },
        );
        assert_eq!(picker_summary("clocks", &cities, &json!([]), &json!({})), ["None"]);
        assert_eq!(picker_summary("clocks", &cities, &json!(["london", "sf"]), &json!({})), ["London, San Francisco", "London, +1"]);
        assert_eq!(
            picker_summary("clocks", &cities, &json!(["london", "sf", "tokyo"]), &json!({})),
            ["London, San Francisco, Tokyo", "London, San Francisco, +1", "London, +2"]
        );

        let weather_city =
            Field::new("city", "Location", Kind::Pick { choices: vec![Choice::new("auto", "My location (auto)", "")], many: false });
        assert_eq!(picker_summary("weather", &weather_city, &json!("auto"), &json!({ "custom_location": "Reykjavik" })), ["Reykjavik"]);
        assert_eq!(picker_summary("weather", &weather_city, &json!("auto"), &json!({ "custom_location": null })), ["My location (auto)"]);
    }

    #[test]
    fn the_active_pill_keeps_an_edge() {
        assert!(Palette::new(false).pill_active_edge.is_some());
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]

            #[test]
            fn a_dragged_thumb_stays_under_the_pointer_and_inside_its_track(
                content in (MAX_BODY_H + 1.0)..6000.0f32,
                pointer in -2000.0..2000.0f32,
            ) {
                let start = thumb(MAX_BODY_H, content, 0.0).unwrap();
                let scroll = start.scroll_for(pointer);
                prop_assert!((0.0..=start.max).contains(&scroll));
                let moved = thumb(MAX_BODY_H, content, scroll).unwrap();
                let reach = BAR_PAD..=BAR_PAD + start.travel;
                prop_assert!((moved.top - pointer.clamp(*reach.start(), *reach.end())).abs() < 0.01, "{moved:?} for {pointer}");
                prop_assert!(moved.top + moved.h <= MAX_BODY_H - BAR_PAD + 0.01);
                prop_assert!(moved.h >= BAR_SHORTEST);
            }
        }
    }
}
