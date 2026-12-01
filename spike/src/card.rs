use std::rc::Rc;

use windows::core::{h, Interface, Result};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionColorBrush, CompositionObject, CompositionRoundedRectangleGeometry,
    Compositor, ContainerVisual, ShapeVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{self, Painter, Rgba};
use crate::glass::{argb, color, ms, Glass, Motion};
use crate::island::{draw_part, DARK, INK, INK2, LIMIT_RED, TRACK};
use crate::status::{Ask, Glyph, Item, Part, Tone};
use crate::taskbar::Edge;

const MIN_WIDTH: f32 = 280.0;
const ASK_WIDTH: f32 = 340.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 42.0;
const SPACE: f32 = 4.0;
const ROW: f32 = 34.0;
const FOOT: f32 = 8.0;
const GUTTER: f32 = 20.0;
const RADIUS: f32 = 18.0;
const INSET: f32 = 6.0;
const GAP: f32 = 8.0;
const DOT: f32 = 7.0;
const DOT_SLOT: f32 = 16.0;
const TEXT_GAP: f32 = 7.0;
const ASK_LIFT: f32 = 6.0;
const ASK_GAP: f32 = 8.0;
const ASK_FOOT: f32 = 12.0;
const BUTTON_H: f32 = 28.0;
const BUTTON_PAD: f32 = 12.0;
const BUTTON_GAP: f32 = 6.0;
const LABEL_LIMIT: usize = 24;
const NAME_LIMIT: usize = 32;
const ACTIVITY_LIMIT: usize = 56;
const SUB: f32 = 18.0;
const SUB_GAP: f32 = 1.0;
const ROWS: usize = 6;

const INK3: Rgba = Rgba(0.922, 0.922, 0.961, 0.46);
const AMBER: Rgba = Rgba(1.0, 0.831, 0.361, 1.0);
const GREEN: Rgba = Rgba(0.188, 0.820, 0.345, 1.0);
const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 0.92);
const GREY: Rgba = Rgba(1.0, 1.0, 1.0, 0.34);

#[derive(Clone, PartialEq)]
pub struct Content {
    pub head: Vec<Part>,
    pub tail: Vec<Part>,
    pub items: Vec<Item>,
}

pub enum Hit {
    Open(String),
    Answer(String, usize),
}

struct Row {
    top: f32,
    height: f32,
    key: Option<String>,
}

struct Button {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    key: String,
    index: usize,
    primary: bool,
    brush: CompositionColorBrush,
}

struct Planned {
    left: draw::Line,
    sub: Option<draw::Line>,
    dot: Option<(Rgba, bool)>,
    key: Option<String>,
    ask: Option<Ask>,
}

pub struct Card {
    hwnd: HWND,
    comp: Compositor,
    root: ContainerVisual,
    motion: Motion,
    painter: Rc<Painter>,
    scale: f32,
    glass: Glass,
    glow: ShapeVisual,
    glow_shape: CompositionRoundedRectangleGeometry,
    sheet: Option<ContainerVisual>,
    content: Option<Content>,
    rows: Vec<Row>,
    buttons: Vec<Button>,
    hot: Option<usize>,
    hot_button: Option<usize>,
    size: Vector2,
    anchor: Option<(RECT, Edge, RECT)>,
    pub open: bool,
    _target: DesktopWindowTarget,
}

impl Card {
    pub fn new(
        comp: &Compositor,
        hwnd: HWND,
        target: DesktopWindowTarget,
        root: ContainerVisual,
        painter: Rc<Painter>,
        scale: f32,
    ) -> Result<Self> {
        let (glass, glow, glow_shape) = dress(comp, &root, scale)?;
        Ok(Self {
            hwnd,
            comp: comp.clone(),
            root,
            motion: Motion::new(comp)?,
            painter,
            scale,
            glass,
            glow,
            glow_shape,
            sheet: None,
            content: None,
            rows: Vec::new(),
            buttons: Vec::new(),
            hot: None,
            hot_button: None,
            size: Vector2::new(0.0, 0.0),
            anchor: None,
            open: false,
            _target: target,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn rescale(&mut self, painter: Rc<Painter>, scale: f32) -> Result<()> {
        self.open = false;
        self.hide();
        let (glass, glow, glow_shape) = dress(&self.comp, &self.root, scale)?;
        self.painter = painter;
        self.scale = scale;
        self.glass = glass;
        self.glow = glow;
        self.glow_shape = glow_shape;
        self.sheet = None;
        self.content = None;
        self.rows.clear();
        self.buttons.clear();
        self.hot = None;
        self.hot_button = None;
        Ok(())
    }

    pub fn show(&mut self, content: Content) -> Result<()> {
        if self.content.as_ref() == Some(&content) {
            return Ok(());
        }
        let s = self.scale;
        let line_h = self.painter.line_height();
        let head = self.header(&content.head)?;
        let tail = self.header(&content.tail)?;
        let planned = self.plan(&content.items, line_h)?;

        let pad = (PAD * s).round();
        let gutter = (GUTTER * s).round();
        let hair = s.max(1.0).round();
        let text_left = pad + ((DOT_SLOT + TEXT_GAP) * s).round();
        let width_of = |line: &Option<draw::Line>| line.as_ref().map_or(0.0, |l| l.width);
        let mut width = (MIN_WIDTH * s).round().max(pad * 2.0 + width_of(&head) + gutter + width_of(&tail));
        for row in &planned {
            width = width.max(pad * 2.0 + row.left.width).max(text_left + width_of(&row.sub) + pad);
        }
        if planned.iter().any(|row| row.ask.is_some()) {
            width = width.max((ASK_WIDTH * s).round());
        }
        let width = width.ceil();
        let head_h = (HEAD * s).round();
        let row_h = (ROW * s).round();
        let centre = |top: f32, span: f32| (top + (span - line_h) / 2.0).round();

        let sheet = self.comp.CreateContainerVisual()?;
        if let Some(line) = &head {
            self.put(&sheet, line, pad, centre(0.0, head_h))?;
        }
        if let Some(line) = &tail {
            self.put(&sheet, line, width - pad - line.width, centre(0.0, head_h))?;
        }
        let rule = self.comp.CreateSpriteVisual()?;
        rule.SetBrush(&self.comp.CreateColorBrushWithColor(argb(28, 255, 255, 255))?)?;
        rule.SetSize(Vector2::new(width - pad * 2.0, hair))?;
        rule.SetOffset(Vector3::new(pad, head_h - hair, 0.0))?;
        sheet.Children()?.InsertAtTop(&rule)?;

        let mut rows = Vec::with_capacity(planned.len());
        let mut buttons = Vec::new();
        let mut y = head_h + (SPACE * s).round();
        for row in planned {
            let top = y;
            let line_y = centre(top, row_h);
            self.put(&sheet, &row.left, pad, line_y)?;
            if let Some((tone, breathe)) = row.dot {
                self.dot(&sheet, pad + row.left.slot_x, line_y + line_h / 2.0, tone, breathe)?;
            }
            let mut height = row_h;
            if let Some(sub) = &row.sub {
                self.put(&sheet, sub, text_left, line_y + line_h + (SUB_GAP * s).round())?;
                height += (SUB * s).round();
            }
            y += height;
            if let (Some(ask), Some(key)) = (&row.ask, &row.key) {
                y = self.ask(&sheet, ask, key, y, width, &mut buttons)?;
            }
            rows.push(Row { top, height, key: row.key });
        }
        let height = (y + (FOOT * s).round()).ceil();

        let children = self.glass.body.Children()?;
        if let Some(old) = self.sheet.take() {
            children.Remove(&old)?;
        }
        children.InsertBelow(&sheet, &self.glass.rim)?;
        self.sheet = Some(sheet);
        self.rows = rows;
        self.buttons = buttons;
        self.hot = None;
        self.hot_button = None;
        self.glow.StopAnimation(h!("Opacity"))?;
        self.glow.SetOpacity(0.0)?;
        let inset = (INSET * s).round();
        let glow = Vector2::new(width - inset * 2.0, row_h - hair * 2.0);
        self.glow.SetSize(glow)?;
        self.glow_shape.SetSize(glow)?;
        self.size = Vector2::new(width, height);
        self.root.SetSize(self.size)?;
        self.glass.body.SetSize(self.size)?;
        self.content = Some(content);
        if self.open {
            self.position()?;
        }
        Ok(())
    }

    fn ask(&self, sheet: &ContainerVisual, ask: &Ask, key: &str, top: f32, width: f32, buttons: &mut Vec<Button>) -> Result<f32> {
        let s = self.scale;
        let pad = (PAD * s).round();
        let left = pad + ((DOT_SLOT + TEXT_GAP) * s).round();
        let room = width - left - pad;
        let mut y = top - (ASK_LIFT * s).round();
        if !ask.text.is_empty() {
            let block = self.painter.block(&ask.text, false, INK, room)?;
            self.put(sheet, &block, left, y)?;
            y += block.height + (ASK_GAP * s).round();
        }
        if ask.options.is_empty() {
            return Ok(y + (ASK_FOOT * s).round() - (ASK_GAP * s).round());
        }
        let line_h = self.painter.line_height();
        let height = (BUTTON_H * s).round();
        let gap = (BUTTON_GAP * s).round();
        let mut x = left;
        for (index, label) in ask.options.iter().enumerate() {
            let primary = index == 0;
            let ink = if primary { DARK } else { INK };
            let text = draw::Item::Text { text: clip(label, LABEL_LIMIT), bold: primary, color: ink };
            let line = self.painter.line(&[text], line_h)?;
            let w = (line.width + (BUTTON_PAD * s).round() * 2.0).min(room).ceil();
            if x > left && x + w > width - pad {
                x = left;
                y += height + gap;
            }
            let brush = self.pill(sheet, x, y, w, height, fill(primary, false))?;
            self.put(sheet, &line, x + ((w - line.width) / 2.0).round(), y + ((height - line.height) / 2.0).round())?;
            buttons.push(Button { left: x, top: y, width: w, height, key: key.to_string(), index, primary, brush });
            x += w + gap;
        }
        Ok(y + height + (ASK_FOOT * s).round())
    }

    pub fn open_at(&mut self, island: RECT, edge: Edge, monitor: RECT) -> Result<()> {
        self.anchor = Some((island, edge, monitor));
        if self.open {
            return self.position();
        }
        self.open = true;
        let body = &self.glass.body;
        for property in [h!("Opacity"), h!("Scale.X"), h!("Scale.Y")] {
            body.StopAnimation(property)?;
        }
        body.SetOpacity(0.0)?;
        body.SetScale(Vector3::new(0.94, 0.94, 1.0))?;
        self.position()?;
        let target: CompositionObject = body.cast()?;
        self.motion.fade(&target, 1.0, 160, 0)?;
        self.motion.spring(&target, h!("Scale.X"), 1.0, 0.42, 0.8)?;
        self.motion.spring(&target, h!("Scale.Y"), 1.0, 0.42, 0.8)
    }

    pub fn close(&mut self) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        self.open = false;
        self.hot = None;
        let target: CompositionObject = self.glass.body.cast()?;
        self.motion.fade(&target, 0.0, 120, 0)?;
        self.motion.spring(&target, h!("Scale.X"), 0.97, 0.3, 1.0)?;
        self.motion.spring(&target, h!("Scale.Y"), 0.97, 0.3, 1.0)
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
                self.tint(&old.brush, fill(old.primary, false))?;
            }
            if let Some(new) = button.and_then(|i| self.buttons.get(i)) {
                self.tint(&new.brush, fill(new.primary, true))?;
            }
            self.hot_button = button;
        }
        let row = match button {
            Some(_) => None,
            None => point.and_then(|(_, y)| self.index(y)),
        };
        let hot = row.filter(|&i| self.rows[i].key.is_some());
        if hot == self.hot {
            return Ok(());
        }
        let was = self.hot;
        self.hot = hot;
        let glow: CompositionObject = self.glow.cast()?;
        let Some(index) = hot else {
            return self.motion.fade(&glow, 0.0, 140, 0);
        };
        let hair = self.scale.max(1.0).round();
        let top = self.rows[index].top + hair;
        let size = Vector2::new(self.glow.Size()?.X, self.rows[index].height - hair * 2.0);
        self.glow.SetSize(size)?;
        self.glow_shape.SetSize(size)?;
        if was.is_some() {
            return self.motion.spring(&glow, h!("Offset.Y"), top, 0.32, 0.86);
        }
        self.glow.StopAnimation(h!("Offset.Y"))?;
        self.glow.SetOffset(Vector3::new((INSET * self.scale).round(), top, 0.0))?;
        self.motion.fade(&glow, 1.0, 120, 0)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(button) = self.button_at(x, y).and_then(|i| self.buttons.get(i)) {
            return Some(Hit::Answer(button.key.clone(), button.index));
        }
        self.index(y).and_then(|i| self.rows[i].key.clone()).map(Hit::Open)
    }

    pub fn holds(&self) -> bool {
        !self.buttons.is_empty()
    }

    fn button_at(&self, x: f32, y: f32) -> Option<usize> {
        self.buttons
            .iter()
            .position(|b| x >= b.left && x < b.left + b.width && y >= b.top && y < b.top + b.height)
    }

    fn index(&self, y: f32) -> Option<usize> {
        self.rows.iter().position(|row| y >= row.top && y < row.top + row.height)
    }

    fn position(&self) -> Result<()> {
        let Some((island, edge, monitor)) = self.anchor else {
            return Ok(());
        };
        let w = self.size.X as i32;
        let h = self.size.Y as i32;
        let gap = (GAP * self.scale).round() as i32;
        let cx = (island.left + island.right) / 2;
        let cy = (island.top + island.bottom) / 2;
        let (x, y) = match edge {
            Edge::Bottom => (cx - w / 2, island.top - gap - h),
            Edge::Top => (cx - w / 2, island.bottom + gap),
            Edge::Left => (island.right + gap, cy - h / 2),
            Edge::Right => (island.left - gap - w, cy - h / 2),
        };
        let x = x.clamp(monitor.left + gap, (monitor.right - gap - w).max(monitor.left + gap));
        let y = y.clamp(monitor.top + gap, (monitor.bottom - gap - h).max(monitor.top + gap));
        let pivot = match edge {
            Edge::Bottom => (cx - x, h),
            Edge::Top => (cx - x, 0),
            Edge::Left => (0, cy - y),
            Edge::Right => (w, cy - y),
        };
        self.glass.body.SetCenterPoint(Vector3::new(pivot.0 as f32, pivot.1 as f32, 0.0))?;
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW) }
    }

    fn header(&self, parts: &[Part]) -> Result<Option<draw::Line>> {
        if parts.is_empty() {
            return Ok(None);
        }
        let list: Vec<draw::Item> = parts.iter().map(|part| draw_part(part, true, INK, INK2, TRACK)).collect();
        Ok(Some(self.painter.line(&list, self.painter.line_height())?))
    }

    fn plan(&self, items: &[Item], line_h: f32) -> Result<Vec<Planned>> {
        let quiet = |text: String| draw::Item::Text { text, bold: false, color: INK3 };
        if items.is_empty() {
            let left = self.painter.line(&[draw::Item::Slot(DOT_SLOT), quiet("Nothing running".into())], line_h)?;
            return Ok(vec![Planned { left, sub: None, dot: None, key: None, ask: None }]);
        }
        let mut planned = Vec::new();
        for item in items.iter().take(ROWS) {
            let status = item.status.clone().conform();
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
                        list.push(draw::Item::Text { text: name, bold: true, color: INK });
                    }
                    Part::Detail(text) => list.push(draw::Item::Text { text: text.clone(), bold: false, color: INK2 }),
                    _ => {}
                }
            }
            let sub = match &item.activity {
                Some(text) => Some(self.painter.line(&[quiet(clip(text, ACTIVITY_LIMIT))], line_h)?),
                None => None,
            };
            planned.push(Planned {
                left: self.painter.line(&list, line_h)?,
                sub,
                dot: Some(state(item)),
                key: Some(item.key.clone()),
                ask: item.ask.clone(),
            });
        }
        if items.len() > ROWS {
            let more = format!("+{} more", items.len() - ROWS);
            let left = self.painter.line(&[draw::Item::Slot(DOT_SLOT), quiet(more)], line_h)?;
            planned.push(Planned { left, sub: None, dot: None, key: None, ask: None });
        }
        Ok(planned)
    }

    fn put(&self, sheet: &ContainerVisual, line: &draw::Line, x: f32, y: f32) -> Result<()> {
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        sprite.SetSize(Vector2::new(line.width, line.height))?;
        sprite.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
        sheet.Children()?.InsertAtTop(&sprite)
    }

    fn pill(&self, sheet: &ContainerVisual, x: f32, y: f32, w: f32, h: f32, tone: Color) -> Result<CompositionColorBrush> {
        let shape = self.comp.CreateRoundedRectangleGeometry()?;
        shape.SetSize(Vector2::new(w, h))?;
        shape.SetCornerRadius(Vector2::new(h / 2.0, h / 2.0))?;
        let brush = self.comp.CreateColorBrushWithColor(tone)?;
        let fill = self.comp.CreateSpriteShapeWithGeometry(&shape)?;
        fill.SetFillBrush(&brush)?;
        let v = self.comp.CreateShapeVisual()?;
        v.SetSize(Vector2::new(w, h))?;
        v.SetOffset(Vector3::new(x.round(), y.round(), 0.0))?;
        v.Shapes()?.Append(&fill)?;
        sheet.Children()?.InsertAtTop(&v)?;
        Ok(brush)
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
        let beat = self.comp.CreateScalarKeyFrameAnimation()?;
        beat.InsertKeyFrame(0.0, 1.0)?;
        beat.InsertKeyFrame(0.5, 0.35)?;
        beat.InsertKeyFrame(1.0, 1.0)?;
        beat.SetDuration(ms(1600))?;
        beat.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(h!("Opacity"), &beat)
    }
}

fn fill(primary: bool, hot: bool) -> Color {
    match (primary, hot) {
        (true, false) => argb(232, 255, 255, 255),
        (true, true) => argb(255, 255, 255, 255),
        (false, false) => argb(34, 255, 255, 255),
        (false, true) => argb(62, 255, 255, 255),
    }
}

fn clip(text: &str, limit: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= limit {
        return flat;
    }
    let mut cut: String = flat.chars().take(limit - 1).collect();
    cut.push('\u{2026}');
    cut
}

fn state(item: &Item) -> (Rgba, bool) {
    match item.status.tone {
        Tone::Attention => (AMBER, true),
        Tone::Alert => (LIMIT_RED, false),
        Tone::Success => (GREEN, false),
        Tone::Calm if item.busy => (WHITE, true),
        Tone::Calm => {
            let done = item.status.parts.iter().any(|part| matches!(part, Part::Glyph(Glyph::Check, _)));
            if done {
                (GREEN, false)
            } else {
                (GREY, false)
            }
        }
    }
}

fn dress(comp: &Compositor, root: &ContainerVisual, scale: f32) -> Result<(Glass, ShapeVisual, CompositionRoundedRectangleGeometry)> {
    root.Children()?.RemoveAll()?;
    let glass = Glass::new(comp, (RADIUS * scale).round(), scale, argb(170, 22, 22, 26))?;
    let shape = comp.CreateRoundedRectangleGeometry()?;
    let r = ((RADIUS - INSET) * scale).round();
    shape.SetCornerRadius(Vector2::new(r, r))?;
    let fill = comp.CreateSpriteShapeWithGeometry(&shape)?;
    fill.SetFillBrush(&comp.CreateColorBrushWithColor(argb(26, 255, 255, 255))?)?;
    let glow = comp.CreateShapeVisual()?;
    glow.Shapes()?.Append(&fill)?;
    glow.SetOpacity(0.0)?;
    glass.body.Children()?.InsertBelow(&glow, &glass.rim)?;
    root.Children()?.InsertAtTop(&glass.body)?;
    Ok((glass, glow, shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_flattens_and_cuts() {
        assert_eq!(clip("cargo  build\n --release", 40), "cargo build --release");
        let cut = clip("Run the stand-in inbox to preview the panel", 12);
        assert_eq!(cut.chars().count(), 12);
        assert!(cut.ends_with('\u{2026}'));
    }
}
