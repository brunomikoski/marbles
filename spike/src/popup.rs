use std::rc::Rc;
use std::time::Instant;

use serde_json::{json, Value};
use windows::core::{h, Interface, Result};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, KillTimer, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_SHOWWINDOW, SW_HIDE,
};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionEffectBrush, CompositionObject, Compositor, ContainerVisual, LayerVisual, ShapeVisual};
use windows_numerics::{Vector2, Vector3};

use crate::card::clip;
use crate::draw::{self, Painter, Rgba};
use crate::glass::{Host, Shared, BLUR_AMOUNT};
use crate::island::{INK, INK2, LIGHT_INK, LIGHT_INK2};
use crate::menu::Entry;
use crate::morph::{Frame, Shape, Shell, Spring, K, TEMPO};
use crate::taskbar::{Edge, Theme};

const SUB_TIMER: usize = 1;
const SUB_MS: u32 = 220;
const MARGIN: f32 = 4.0;
const PAD: f32 = 6.0;
const INNER: f32 = 10.0;
const ICON: f32 = 16.0;
const ROW: f32 = 31.0;
const SEPARATOR: f32 = 9.0;
const RULE_INSET: f32 = 12.0;
const RADIUS: f32 = 16.0;
const CORNER: f32 = 14.0;
const INNER_NO_GUTTER: f32 = 12.0;
const MIN_WIDTH: f32 = 180.0;
const CHEVRON_GAP: f32 = 24.0;
const SUB_GAP: f32 = 10.0;
const NOTE_WIDTH: f32 = 248.0;
const NOTE_PAD: Vector2 = Vector2 { X: 14.0, Y: 11.0 };
const LABEL_LIMIT: usize = 40;
const SEED: Vector2 = Vector2 { X: 28.0, Y: 20.0 };
const SHOW_AFTER_MS: f32 = 50.0;
const SHRINK_AFTER_MS: f32 = 45.0;
const RISE_BLUR: f32 = 7.0;
const SHARP: f32 = 0.985;
const LONGEST_FRAME: f32 = 0.034;
const FLAT: Frame = Frame { edge: Edge::Bottom, depth: 0.0 };
const GLOW: Color = Color { A: 26, R: 255, G: 255, B: 255 };
const LIGHT_GLOW: Color = Color { A: 18, R: 15, G: 23, B: 42 };
const HAIR: Color = Color { A: 26, R: 255, G: 255, B: 255 };
const LIGHT_HAIR: Color = Color { A: 24, R: 15, G: 23, B: 42 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Home,
    End,
}

impl Key {
    pub fn from_code(code: usize) -> Option<Key> {
        match VIRTUAL_KEY(code as u16) {
            VK_UP => Some(Key::Up),
            VK_DOWN => Some(Key::Down),
            VK_LEFT => Some(Key::Left),
            VK_RIGHT => Some(Key::Right),
            VK_RETURN | VK_SPACE => Some(Key::Enter),
            VK_ESCAPE => Some(Key::Escape),
            VK_HOME => Some(Key::Home),
            VK_END => Some(Key::End),
            _ => None,
        }
    }

    pub fn named(name: &str) -> Option<Key> {
        match name {
            "up" => Some(Key::Up),
            "down" => Some(Key::Down),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "enter" => Some(Key::Enter),
            "esc" => Some(Key::Escape),
            "home" => Some(Key::Home),
            "end" => Some(Key::End),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn right(&self) -> f32 {
        self.x + self.w
    }

    fn bottom(&self) -> f32 {
        self.y + self.h
    }

    fn contains(&self, p: Vector2) -> bool {
        p.X >= self.x && p.X < self.right() && p.Y >= self.y && p.Y < self.bottom()
    }
}

#[derive(Clone)]
enum Kind {
    Command(String),
    Sub,
    Separator,
}

struct Row {
    top: f32,
    height: f32,
    kind: Kind,
    label: String,
}

impl Row {
    fn selectable(&self) -> bool {
        !matches!(self.kind, Kind::Separator)
    }
}

struct Panel {
    path: Vec<usize>,
    from: Option<usize>,
    rows: Vec<Row>,
    note: Option<String>,
    rect: Rect,
    anchor: Vector2,
    rightward: bool,
    w: Spring,
    h: Spring,
    fade: Spring,
    show_at: Option<f32>,
    shrink_at: Option<f32>,
    want: bool,
    hot: Option<usize>,
    layer: LayerVisual,
    blur: CompositionEffectBrush,
    glow: ShapeVisual,
}

impl Panel {
    fn shape(&self) -> Shape {
        let w = self.w.x.max(0.0);
        let h = self.h.x.max(0.0);
        let left = self.anchor.X + (self.rect.x - self.anchor.X) * w / self.rect.w;
        let top = self.anchor.Y + (self.rect.y - self.anchor.Y) * h / self.rect.h;
        Shape { cx: left + w / 2.0, cy: top + h / 2.0, hw: w / 2.0, hh: h / 2.0, r: CORNER.min(w / 2.0).min(h / 2.0), group: 0, k: K }
    }

    fn settle(&mut self, rect: Rect, anchor: Vector2, scale: f32) -> Result<()> {
        self.rect = rect;
        self.anchor = anchor;
        self.layer.SetOffset(Vector3::new((rect.x * scale).round(), (rect.y * scale).round(), 0.0))?;
        self.layer.SetCenterPoint(Vector3::new((anchor.X - rect.x) * scale, (anchor.Y - rect.y) * scale, 0.0))
    }

    fn step(&mut self, dt: f32, clock: f32) {
        if self.shrink_at.is_some_and(|at| at <= clock) {
            self.shrink_at = None;
            self.w.to(0.0, 0.28, 0.96);
            self.h.to(0.0, 0.28, 0.96);
        }
        for spring in [&mut self.w, &mut self.h, &mut self.fade] {
            spring.step(dt);
        }
        if self.want && self.fade.target() < 0.5 {
            let p = if self.from.is_some() { self.w.x / self.rect.w.max(1.0) } else { self.h.x / self.rect.h.max(1.0) };
            if p >= 0.48 || self.show_at.is_some_and(|at| at <= clock) {
                self.show_at = None;
                self.fade.to(1.0, 0.26, 1.0);
            }
        }
    }

    fn moving(&self) -> bool {
        self.show_at.is_some() || self.shrink_at.is_some() || self.w.moving() || self.h.moving() || self.fade.moving()
    }

    fn gone(&self) -> bool {
        !self.want && !self.moving()
    }

    fn leave(&mut self, clock: f32) {
        self.want = false;
        self.show_at = None;
        self.fade.to(0.0, 0.12, 1.0);
        self.shrink_at = Some(clock + SHRINK_AFTER_MS * TEMPO / 1000.0);
    }

    fn place(&self, scale: f32) -> Result<()> {
        let f = self.fade.x.clamp(0.0, 1.0);
        let grow = 0.94 + 0.06 * f;
        self.layer.SetOpacity(f)?;
        self.layer.SetScale(Vector3::new(grow, grow, 1.0))?;
        if f > SHARP {
            return self.layer.SetEffect(None);
        }
        self.blur.Properties()?.InsertScalar(BLUR_AMOUNT, (1.0 - f) * RISE_BLUR * scale)?;
        self.layer.SetEffect(&self.blur)
    }

    fn row_at(&self, y: f32) -> Option<usize> {
        let local = y - self.rect.y;
        self.rows.iter().position(|row| local >= row.top && local < row.top + row.height)
    }
}

struct PopupUi {
    hwnd: HWND,
    shell: Shell,
    root: ContainerVisual,
    _target: DesktopWindowTarget,
}

// The right-click menu, drawn in the island's glass in a window of its own over the work area, so a click
// anywhere off the panels lands here and closes the menu.
pub struct Popup {
    comp: Compositor,
    shared: Shared,
    make: Host,
    painter: Rc<Painter>,
    ui: Option<PopupUi>,
    scale: f32,
    theme: Theme,
    entries: Vec<Entry>,
    live: Vec<Panel>,
    leaving: Vec<Panel>,
    focus: usize,
    region: RECT,
    at: POINT,
    previous: Option<HWND>,
    handed_back: bool,
    picked: Option<(usize, usize)>,
    pending: Option<(usize, usize)>,
    clock: f32,
    last: Instant,
    dirty: bool,
    shown: bool,
}

impl Popup {
    pub fn new(comp: &Compositor, shared: &Shared, make: Host, painter: Rc<Painter>, scale: f32, theme: Theme) -> Result<Self> {
        Ok(Self {
            comp: comp.clone(),
            shared: shared.clone(),
            make,
            painter,
            ui: None,
            scale,
            theme,
            entries: Vec::new(),
            live: Vec::new(),
            leaving: Vec::new(),
            focus: 0,
            region: RECT::default(),
            at: POINT::default(),
            previous: None,
            handed_back: false,
            picked: None,
            pending: None,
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
        let (hwnd, target, root) = (self.make)(&self.comp)?;
        let shell = Shell::new(&self.comp, &self.shared, self.scale, self.theme)?;
        root.Children()?.InsertAtTop(&shell.root)?;
        self.ui = Some(PopupUi { hwnd, shell, root, _target: target });
        Ok(())
    }

    pub fn rescale(&mut self, painter: Rc<Painter>, scale: f32, theme: Theme) -> Result<()> {
        self.reset()?;
        self.painter = painter;
        self.scale = scale;
        self.theme = theme;
        if let Some(ui) = &mut self.ui {
            ui.root.Children()?.RemoveAll()?;
            ui.shell = Shell::new(&self.comp, &self.shared, scale, theme)?;
            ui.root.Children()?.InsertAtTop(&ui.shell.root)?;
        }
        Ok(())
    }

    fn ink(&self) -> (Rgba, Rgba) {
        if self.theme.light {
            return (LIGHT_INK, LIGHT_INK2);
        }
        (INK, INK2)
    }

    pub fn is_open(&self) -> bool {
        !self.live.is_empty()
    }

    pub fn at(&self) -> POINT {
        self.at
    }

    pub fn open(&mut self, entries: Vec<Entry>, at: POINT, region: RECT) -> Result<()> {
        self.ensure_ui()?;
        self.reset()?;
        self.entries = entries;
        self.region = region;
        self.at = at;
        let s = self.scale;
        let point = Vector2::new((at.x - region.left) as f32 / s, (at.y - region.top) as f32 / s);
        let mut panel = self.rows_panel(Vec::new())?;
        let (rect, anchor) = first(point, Vector2::new(panel.rect.w, panel.rect.h), self.room());
        panel.settle(rect, anchor, s)?;
        self.launch(panel)?;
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
        Ok(())
    }

    pub fn close(&mut self, restore: bool) {
        if self.live.is_empty() {
            return;
        }
        self.stop();
        let clock = self.clock;
        let closing: Vec<Panel> = std::mem::take(&mut self.live);
        for mut panel in closing {
            panel.leave(clock);
            self.leaving.push(panel);
        }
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

    pub fn hover(&mut self, x: f32, y: f32) -> Result<()> {
        let Some((level, row)) = self.hit(x, y) else {
            return Ok(());
        };
        if self.live[level].note.is_some() {
            return Ok(());
        }
        for parent in 0..level {
            let from = self.live[parent + 1].from;
            self.light(parent, from)?;
        }
        let Some(row) = row.filter(|&row| self.live[level].rows[row].selectable()) else {
            return Ok(());
        };
        self.focus = level;
        self.light(level, Some(row))?;
        if self.pending == Some((level, row)) {
            return Ok(());
        }
        if self.opened(level, row) {
            self.stop();
            return Ok(());
        }
        self.pending = Some((level, row));
        if let Some(hwnd) = self.ui.as_ref().map(|ui| ui.hwnd) {
            unsafe { SetTimer(Some(hwnd), SUB_TIMER, SUB_MS, None) };
        }
        Ok(())
    }

    pub fn timer(&mut self) -> Result<()> {
        let pending = self.pending;
        self.stop();
        let Some((level, row)) = pending else {
            return Ok(());
        };
        self.follow(level, row)
    }

    pub fn press(&mut self, x: f32, y: f32) {
        if self.hit(x, y).is_some() {
            return;
        }
        self.close(true);
    }

    pub fn click(&mut self, x: f32, y: f32) -> Result<Option<String>> {
        let Some((level, Some(row))) = self.hit(x, y) else {
            return Ok(None);
        };
        self.choose(level, row)
    }

    pub fn key(&mut self, key: Key) -> Result<Option<String>> {
        if self.live.is_empty() {
            return Ok(None);
        }
        let level = self.focus.min(self.live.len() - 1);
        match key {
            Key::Up | Key::Down | Key::Home | Key::End => {
                self.arrow(level, key)?;
                Ok(None)
            }
            Key::Right | Key::Enter => self.enter(level, key),
            Key::Left => {
                self.back(level);
                Ok(None)
            }
            Key::Escape => {
                if self.live.len() > level + 1 || level > 0 {
                    self.back(level);
                    return Ok(None);
                }
                self.close(true);
                Ok(None)
            }
        }
    }

    pub fn refuse(&mut self, reason: &str) -> Result<()> {
        let Some((level, row)) = self.picked.take() else {
            return Ok(());
        };
        if level >= self.live.len() {
            return Ok(());
        }
        self.trim(level);
        let panel = self.note_panel(reason)?;
        self.attach(level, row, panel)
    }

    pub fn busy(&self) -> bool {
        self.dirty || self.live.iter().chain(&self.leaving).any(Panel::moving)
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
        let clock = self.clock;
        for panel in self.live.iter_mut().chain(self.leaving.iter_mut()) {
            panel.step(dt, clock);
        }
        let (gone, kept): (Vec<Panel>, Vec<Panel>) = self.leaving.drain(..).partition(Panel::gone);
        self.leaving = kept;
        if let Some(ui) = &self.ui {
            let children = ui.shell.content.Children()?;
            for panel in gone {
                children.Remove(&panel.layer)?;
            }
        }
        if self.live.is_empty() && self.leaving.is_empty() {
            self.hide();
            return Ok(());
        }
        self.draw()
    }

    pub fn describe(&self) -> Value {
        let s = self.scale;
        let r = self.region;
        let panels: Vec<Value> = self
            .live
            .iter()
            .map(|panel| {
                let at = |v: f32| (v * s).round() as i32;
                let rect =
                    [r.left + at(panel.rect.x), r.top + at(panel.rect.y), r.left + at(panel.rect.right()), r.top + at(panel.rect.bottom())];
                let hot = panel.hot.map(|index| panel.rows[index].label.clone());
                json!({ "rect": rect, "hot": hot, "note": panel.note })
            })
            .collect();
        json!({ "open": self.is_open(), "panels": panels })
    }

    fn reset(&mut self) -> Result<()> {
        self.stop();
        self.previous = None;
        self.picked = None;
        self.focus = 0;
        if let Some(ui) = &self.ui {
            let children = ui.shell.content.Children()?;
            for panel in self.live.drain(..).chain(self.leaving.drain(..)) {
                children.Remove(&panel.layer)?;
            }
        } else {
            self.live.clear();
            self.leaving.clear();
        }
        self.hide();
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

    fn stop(&mut self) {
        self.pending = None;
        let Some(hwnd) = self.ui.as_ref().map(|ui| ui.hwnd) else {
            return;
        };
        unsafe {
            let _ = KillTimer(Some(hwnd), SUB_TIMER);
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

    fn hit(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        let p = Vector2::new(x / self.scale, y / self.scale);
        let level = self.live.iter().rposition(|panel| panel.rect.contains(p))?;
        Some((level, self.live[level].row_at(p.Y)))
    }

    fn opened(&self, level: usize, row: usize) -> bool {
        self.live.get(level + 1).is_some_and(|child| child.from == Some(row))
    }

    fn arrow(&mut self, level: usize, key: Key) -> Result<()> {
        let selectable: Vec<bool> = self.live[level].rows.iter().map(Row::selectable).collect();
        let hot = self.live[level].hot;
        let next = match key {
            Key::Up => step(&selectable, hot, false),
            Key::Down => step(&selectable, hot, true),
            Key::Home => step(&selectable, None, true),
            _ => step(&selectable, None, false),
        };
        self.stop();
        self.trim(level);
        self.light(level, next)
    }

    fn enter(&mut self, level: usize, key: Key) -> Result<Option<String>> {
        let Some(row) = self.live[level].hot else {
            return Ok(None);
        };
        let sub = matches!(self.live[level].rows[row].kind, Kind::Sub);
        if !sub && key == Key::Right {
            return Ok(None);
        }
        let picked = self.choose(level, row)?;
        if !sub {
            return Ok(picked);
        }
        let Some(child) = self.live.get(level + 1) else {
            return Ok(None);
        };
        let selectable: Vec<bool> = child.rows.iter().map(Row::selectable).collect();
        self.light(level + 1, step(&selectable, None, true))?;
        Ok(None)
    }

    fn back(&mut self, level: usize) {
        if self.live.len() > level + 1 {
            self.trim(level);
            return;
        }
        if level == 0 {
            return;
        }
        self.trim(level - 1);
        self.focus = level - 1;
    }

    fn choose(&mut self, level: usize, row: usize) -> Result<Option<String>> {
        let Some(kind) = self.live[level].rows.get(row).map(|row| row.kind.clone()) else {
            return Ok(None);
        };
        match kind {
            Kind::Command(id) => {
                self.picked = Some((level, row));
                Ok(Some(id))
            }
            Kind::Sub => {
                self.stop();
                self.follow(level, row)?;
                self.focus = level + 1;
                Ok(None)
            }
            Kind::Separator => Ok(None),
        }
    }

    fn follow(&mut self, level: usize, row: usize) -> Result<()> {
        if level >= self.live.len() {
            return Ok(());
        }
        if self.opened(level, row) {
            return Ok(());
        }
        self.trim(level);
        if !matches!(self.live[level].rows.get(row).map(|row| &row.kind), Some(Kind::Sub)) {
            return Ok(());
        }
        let mut path = self.live[level].path.clone();
        path.push(row);
        let panel = self.rows_panel(path)?;
        self.attach(level, row, panel)
    }

    fn trim(&mut self, level: usize) {
        if self.live.len() <= level + 1 {
            return;
        }
        let clock = self.clock;
        let closing: Vec<Panel> = self.live.drain(level + 1..).collect();
        for mut panel in closing {
            panel.leave(clock);
            self.leaving.push(panel);
        }
        self.focus = self.focus.min(level);
        self.wake();
    }

    fn light(&mut self, level: usize, row: Option<usize>) -> Result<()> {
        let s = self.scale;
        let Some(panel) = self.live.get_mut(level) else {
            return Ok(());
        };
        if panel.hot == row {
            return Ok(());
        }
        let was = panel.hot;
        panel.hot = row;
        let glow: CompositionObject = panel.glow.cast()?;
        let Some(index) = row else {
            return self.shared.motion.fade(&glow, 0.0, 140, 0);
        };
        let top = (panel.rows[index].top * s).round();
        if was.is_some() {
            return self.shared.motion.spring(&glow, h!("Offset.Y"), top, 0.26, 0.78);
        }
        panel.glow.StopAnimation(h!("Offset.Y"))?;
        panel.glow.SetOffset(Vector3::new((PAD * s).round(), top, 0.0))?;
        self.shared.motion.fade(&glow, 1.0, 120, 0)
    }

    fn attach(&mut self, level: usize, row: usize, mut panel: Panel) -> Result<()> {
        let parent = &self.live[level];
        let at = &parent.rows[row];
        let size = Vector2::new(panel.rect.w, panel.rect.h);
        let (rect, anchor, rightward) = beside(parent.rect, at.top, at.height, size, self.room(), parent.rightward);
        panel.from = Some(row);
        panel.rightward = rightward;
        panel.settle(rect, anchor, self.scale)?;
        self.launch(panel)
    }

    fn launch(&mut self, mut panel: Panel) -> Result<()> {
        if panel.from.is_some() {
            panel.w = Spring::new(SEED.X, 0.42, 0.76);
            panel.w.to(panel.rect.w, 0.42, 0.76);
            panel.h = Spring::new(SEED.Y, 0.50, 0.68);
            panel.h.to(panel.rect.h, 0.50, 0.68);
        } else {
            panel.h = Spring::new(SEED.Y, 0.42, 0.76);
            panel.h.to(panel.rect.h, 0.42, 0.76);
            panel.w = Spring::new(SEED.X, 0.50, 0.68);
            panel.w.to(panel.rect.w, 0.50, 0.68);
        }
        panel.fade = Spring::new(0.0, 0.26, 1.0);
        panel.show_at = Some(self.clock + SHOW_AFTER_MS * TEMPO / 1000.0);
        panel.want = true;
        panel.place(self.scale)?;
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        ui.shell.content.Children()?.InsertAtTop(&panel.layer)?;
        self.live.push(panel);
        self.wake();
        Ok(())
    }

    fn draw(&self) -> Result<()> {
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        let s = self.scale;
        let shapes: Vec<Shape> = self.live.iter().chain(&self.leaving).map(Panel::shape).collect();
        let below = self.room().Y + RADIUS * 8.0;
        ui.shell.paint(&shapes, below, None, &[], FLAT, s)?;
        for panel in self.live.iter().chain(&self.leaving) {
            panel.place(s)?;
        }
        Ok(())
    }

    fn rows_panel(&self, path: Vec<usize>) -> Result<Panel> {
        let s = self.scale;
        let (ink, ink2) = self.ink();
        let line_h = self.painter.line_height();
        let list = list(&self.entries, &path);
        let use_gutter = has_checkable(list);
        let inner = match use_gutter {
            true => INNER,
            false => INNER_NO_GUTTER,
        };
        let chevron = self.painter.line(&[draw::Item::Chevron(ink2)], line_h)?;
        let mut rows = Vec::with_capacity(list.len());
        let mut lines = Vec::with_capacity(list.len());
        let mut widest: f32 = 0.0;
        let mut y = PAD;
        for entry in list {
            let (kind, label, checked) = match entry {
                Entry::Command { id, label, checked } => (Kind::Command(id.clone()), label.as_str(), *checked),
                Entry::Sub(label, _) => (Kind::Sub, label.as_str(), false),
                Entry::Separator => (Kind::Separator, "", false),
            };
            let height = match kind {
                Kind::Separator => SEPARATOR,
                _ => ROW,
            };
            let line = match kind {
                Kind::Separator => None,
                _ => {
                    let text = draw::Item::Text { text: clip(label, LABEL_LIMIT), bold: false, color: ink };
                    let line = if use_gutter {
                        let glyph = match checked {
                            true => draw::Item::Check(ink),
                            false => draw::Item::Slot(ICON),
                        };
                        self.painter.line(&[glyph, text], line_h)?
                    } else {
                        self.painter.line(&[text], line_h)?
                    };
                    widest = widest.max(line.width / s);
                    Some(line)
                }
            };
            rows.push(Row { top: y, height, kind, label: label.to_string() });
            lines.push(line);
            y += height;
        }
        let tail = match rows.iter().any(|row| matches!(row.kind, Kind::Sub)) {
            true => CHEVRON_GAP + chevron.width / s,
            false => 0.0,
        };
        let size = Vector2::new((PAD + inner + widest + tail + inner + PAD).max(MIN_WIDTH).ceil(), y + PAD);
        let (mut panel, sheet) = self.panel(size, path)?;
        let left = ((PAD + inner) * s).round();
        let chevron_x = ((size.X - PAD - inner) * s - chevron.width).round();
        for (row, line) in rows.iter().zip(&lines) {
            let mid = (row.top + row.height / 2.0) * s;
            let Some(line) = line else {
                self.rule(&sheet, mid, size.X)?;
                continue;
            };
            let top = (mid - line.height / 2.0).round();
            put(&self.comp, &sheet, line, left, top)?;
            if matches!(row.kind, Kind::Sub) {
                put(&self.comp, &sheet, &chevron, chevron_x, top)?;
            }
        }
        panel.rows = rows;
        Ok(panel)
    }

    fn note_panel(&self, text: &str) -> Result<Panel> {
        let s = self.scale;
        let (ink, _) = self.ink();
        let room = ((NOTE_WIDTH - NOTE_PAD.X * 2.0) * s).round();
        let block = self.painter.block(text, false, ink, room)?;
        let size = Vector2::new((block.width / s + NOTE_PAD.X * 2.0).ceil(), (block.height / s + NOTE_PAD.Y * 2.0).ceil());
        let (mut panel, sheet) = self.panel(size, Vec::new())?;
        put(&self.comp, &sheet, &block, (NOTE_PAD.X * s).round(), (NOTE_PAD.Y * s).round())?;
        panel.note = Some(text.to_string());
        Ok(panel)
    }

    fn panel(&self, size: Vector2, path: Vec<usize>) -> Result<(Panel, ContainerVisual)> {
        let s = self.scale;
        let layer = self.comp.CreateLayerVisual()?;
        layer.SetSize(Vector2::new((size.X * s).ceil(), (size.Y * s).ceil()))?;
        let span = Vector2::new(((size.X - PAD * 2.0) * s).round(), (ROW * s).round());
        let shape = self.comp.CreateRoundedRectangleGeometry()?;
        let r = ((CORNER - PAD) * s).round();
        shape.SetCornerRadius(Vector2::new(r, r))?;
        shape.SetSize(span)?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&shape)?;
        let glow_tone = if self.theme.light { LIGHT_GLOW } else { GLOW };
        fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(glow_tone)?)?;
        let glow = self.comp.CreateShapeVisual()?;
        glow.SetSize(span)?;
        glow.Shapes()?.Append(&fill)?;
        glow.SetOpacity(0.0)?;
        let sheet = self.comp.CreateContainerVisual()?;
        layer.Children()?.InsertAtTop(&glow)?;
        layer.Children()?.InsertAtTop(&sheet)?;
        let panel = Panel {
            path,
            from: None,
            rows: Vec::new(),
            note: None,
            rect: Rect { x: 0.0, y: 0.0, w: size.X, h: size.Y },
            anchor: Vector2::new(0.0, 0.0),
            rightward: true,
            w: Spring::new(SEED.X, 0.5, 0.76),
            h: Spring::new(SEED.Y, 0.52, 0.78),
            fade: Spring::new(0.0, 0.3, 1.0),
            show_at: None,
            shrink_at: None,
            want: true,
            hot: None,
            layer,
            blur: self.shared.blur.brush(0.0)?,
            glow,
        };
        Ok((panel, sheet))
    }

    fn rule(&self, sheet: &ContainerVisual, mid: f32, width: f32) -> Result<()> {
        let s = self.scale;
        let hair = s.max(1.0).round();
        let rule = self.comp.CreateSpriteVisual()?;
        let hair_tone = if self.theme.light { LIGHT_HAIR } else { HAIR };
        rule.SetBrush(&self.comp.CreateColorBrushWithColor(hair_tone)?)?;
        rule.SetSize(Vector2::new(((width - RULE_INSET * 2.0) * s).round(), hair))?;
        rule.SetOffset(Vector3::new((RULE_INSET * s).round(), (mid - hair / 2.0).round(), 0.0))?;
        sheet.Children()?.InsertAtTop(&rule)
    }
}

fn has_checkable(entries: &[Entry]) -> bool {
    entries.iter().any(|entry| match entry {
        Entry::Command { id, checked, .. } => {
            *checked || id == "pause" || id.starts_with("show:") || id.starts_with("set:") || id.starts_with("pin:")
        }
        _ => false,
    })
}

fn put(comp: &Compositor, sheet: &ContainerVisual, line: &draw::Line, x: f32, y: f32) -> Result<()> {
    let sprite = comp.CreateSpriteVisual()?;
    sprite.SetBrush(&comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
    sprite.SetSize(Vector2::new(line.width, line.height))?;
    sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
    sheet.Children()?.InsertAtTop(&sprite)
}

fn list<'a>(entries: &'a [Entry], path: &[usize]) -> &'a [Entry] {
    let Some((first, rest)) = path.split_first() else {
        return entries;
    };
    match entries.get(*first) {
        Some(Entry::Sub(_, children)) => list(children, rest),
        _ => &[],
    }
}

fn first(at: Vector2, size: Vector2, room: Vector2) -> (Rect, Vector2) {
    let mut x = at.X;
    if x + size.X > room.X - MARGIN {
        x = at.X - size.X;
    }
    let x = x.clamp(MARGIN, (room.X - MARGIN - size.X).max(MARGIN));
    let y = (at.Y - size.Y).clamp(MARGIN, (room.Y - MARGIN - size.Y).max(MARGIN));
    let rect = Rect { x, y, w: size.X, h: size.Y };
    let anchor = Vector2::new(at.X.clamp(x, rect.right()), at.Y.clamp(y, rect.bottom()));
    (rect, anchor)
}

fn beside(parent: Rect, row_top: f32, row_height: f32, size: Vector2, room: Vector2, rightward: bool) -> (Rect, Vector2, bool) {
    let right = parent.right() + SUB_GAP;
    let left = parent.x - SUB_GAP - size.X;
    let fits_right = right + size.X <= room.X - MARGIN;
    let fits_left = left >= MARGIN;
    let go_right = match rightward {
        true => fits_right || !fits_left,
        false => fits_right && !fits_left,
    };
    let x = match go_right {
        true => right,
        false => left,
    };
    let x = x.clamp(MARGIN, (room.X - MARGIN - size.X).max(MARGIN));
    let y = (parent.y + row_top - PAD).clamp(MARGIN, (room.Y - MARGIN - size.Y).max(MARGIN));
    let edge = match go_right {
        true => parent.right(),
        false => parent.x,
    };
    let anchor = Vector2::new(edge, parent.y + row_top + row_height / 2.0);
    (Rect { x, y, w: size.X, h: size.Y }, anchor, go_right)
}

fn step(selectable: &[bool], from: Option<usize>, forward: bool) -> Option<usize> {
    let count = selectable.len();
    let order: Vec<usize> = match forward {
        true => (0..count).collect(),
        false => (0..count).rev().collect(),
    };
    let after = from.and_then(|index| order.iter().position(|&i| i == index)).map_or(0, |at| at + 1);
    (0..count).map(|k| order[(after + k) % count]).find(|&index| selectable[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Vector2 = Vector2 { X: 1920.0, Y: 1032.0 };
    const SIZE: Vector2 = Vector2 { X: 200.0, Y: 300.0 };

    #[test]
    fn the_menu_opens_above_the_bar_from_the_pointer() {
        let (rect, anchor) = first(Vector2::new(900.0, 1050.0), SIZE, ROOM);
        assert_eq!(rect, Rect { x: 900.0, y: ROOM.Y - MARGIN - SIZE.Y, w: SIZE.X, h: SIZE.Y });
        assert_eq!(anchor, Vector2::new(900.0, rect.bottom()));
    }

    #[test]
    fn near_the_right_edge_the_menu_opens_to_the_left_of_the_pointer() {
        let (rect, _) = first(Vector2::new(1850.0, 1050.0), SIZE, ROOM);
        assert_eq!(rect.right(), 1850.0);
    }

    #[test]
    fn a_menu_from_a_top_bar_hangs_below_it() {
        let (rect, anchor) = first(Vector2::new(400.0, -20.0), SIZE, ROOM);
        assert_eq!(rect.y, MARGIN);
        assert_eq!(anchor.Y, MARGIN);
    }

    #[test]
    fn a_submenu_opens_beside_its_row_and_flips_when_the_screen_ends() {
        let parent = Rect { x: 100.0, y: 500.0, w: 200.0, h: 300.0 };
        let (rect, anchor, rightward) = beside(parent, 40.0, ROW, SIZE, ROOM, true);
        assert!(rightward);
        assert_eq!(rect.x, parent.right() + SUB_GAP);
        assert_eq!(rect.y, parent.y + 40.0 - PAD);
        assert_eq!(anchor, Vector2::new(parent.right(), parent.y + 40.0 + ROW / 2.0));

        let parent = Rect { x: 1650.0, ..parent };
        let (rect, anchor, rightward) = beside(parent, 40.0, ROW, SIZE, ROOM, true);
        assert!(!rightward);
        assert_eq!(rect.right(), parent.x - SUB_GAP);
        assert_eq!(anchor.X, parent.x);
    }

    #[test]
    fn a_tall_submenu_is_pulled_up_to_stay_on_screen() {
        let parent = Rect { x: 100.0, y: 700.0, w: 200.0, h: 300.0 };
        let (rect, _, _) = beside(parent, 250.0, ROW, SIZE, ROOM, true);
        assert_eq!(rect.bottom(), ROOM.Y - MARGIN);
    }

    #[test]
    fn arrows_skip_separators_and_wrap() {
        let rows = [true, false, true, true];
        assert_eq!(step(&rows, None, true), Some(0));
        assert_eq!(step(&rows, Some(0), true), Some(2));
        assert_eq!(step(&rows, Some(3), true), Some(0));
        assert_eq!(step(&rows, Some(2), false), Some(0));
        assert_eq!(step(&rows, None, false), Some(3));
        assert_eq!(step(&[false], None, true), None);
        assert_eq!(step(&[], None, true), None);
    }

    #[test]
    fn a_path_walks_into_submenus() {
        let entries = vec![
            Entry::Separator,
            Entry::Sub("Show".into(), vec![Entry::Command { id: "show:a".into(), label: "A".into(), checked: true }]),
        ];
        assert_eq!(list(&entries, &[]).len(), 2);
        assert_eq!(list(&entries, &[1]).len(), 1);
        assert!(list(&entries, &[0]).is_empty());
    }

    #[test]
    fn smart_gutter_only_reserves_space_when_checkable_entries_exist() {
        let plain = vec![
            Entry::Command { id: "gear".into(), label: "Weather Settings".into(), checked: false },
            Entry::Command { id: "app-settings".into(), label: "Marbles Settings".into(), checked: false },
        ];
        assert!(!has_checkable(&plain));
        let with_pause = vec![
            Entry::Command { id: "gear".into(), label: "Weather Settings".into(), checked: false },
            Entry::Command { id: "pause".into(), label: "Pause alerts".into(), checked: false },
        ];
        assert!(has_checkable(&with_pause));
    }
}
