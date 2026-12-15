use std::time::Instant;

use windows::core::Result;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionEffectBrush, CompositionRectangleGeometry, Compositor, ContainerVisual, InsetClip, LayerVisual};
use windows_numerics::{Vector2, Vector3};

use crate::card::Card;
use crate::draw::Rgba;
use crate::glass::{Shared, BLUR_AMOUNT};
use crate::island::Island;
use crate::morph::{Frame, Morph, Shape, Shell, Tinted};
use crate::taskbar::{Edge, Taskbar, Theme};

const REACH: f32 = 0.7;
const LANE_MARGIN: f32 = 12.0;
const LONGEST_FRAME: f32 = 0.034;
const RISE_BLUR: f32 = 7.0;
const SHARP: f32 = 0.985;

pub struct Look {
    pub scale: f32,
    pub stem: f32,
    pub theme: Theme,
}

struct Held {
    key: String,
    content: ContainerVisual,
    edge: CompositionRectangleGeometry,
}

impl Held {
    fn new(comp: &Compositor, key: &str, content: &ContainerVisual) -> Result<Self> {
        let edge = comp.CreateRectangleGeometry()?;
        content.SetClip(&comp.CreateGeometricClipWithGeometry(&edge)?)?;
        Ok(Self { key: key.to_string(), content: content.clone(), edge })
    }
}

// A click-through window over the taskbar and the space above it. It draws the island and its
// card as one glass shape; the island and card windows above it only take the pointer.
pub struct Stage {
    hwnd: HWND,
    comp: Compositor,
    shared: Shared,
    root: ContainerVisual,
    shell: Shell,
    morph: Morph,
    frame: Frame,
    card: LayerVisual,
    card_blurred: bool,
    blur: CompositionEffectBrush,
    clip: InsetClip,
    rect: RECT,
    scale: f32,
    shown: bool,
    retiring: bool,
    dirty: bool,
    last: Instant,
    held: Vec<Held>,
    ghosts: Vec<Held>,
    shapes: Vec<Shape>,
    tints: Vec<Tinted>,
    _target: DesktopWindowTarget,
}

impl Stage {
    pub fn new(
        comp: &Compositor,
        shared: &Shared,
        hwnd: HWND,
        target: DesktopWindowTarget,
        root: ContainerVisual,
        look: Look,
    ) -> Result<Self> {
        let shell = Shell::new(comp, shared, look.scale, look.theme)?;
        root.Children()?.InsertAtTop(&shell.root)?;
        Ok(Self {
            hwnd,
            comp: comp.clone(),
            shared: shared.clone(),
            root,
            shell,
            morph: Morph::new(look.stem / look.scale),
            frame: Frame { edge: Edge::Bottom, depth: 0.0 },
            card: comp.CreateLayerVisual()?,
            card_blurred: false,
            blur: shared.blur.brush(0.0)?,
            clip: comp.CreateInsetClip()?,
            rect: RECT::default(),
            scale: look.scale,
            shown: false,
            retiring: false,
            dirty: true,
            last: Instant::now(),
            held: Vec::new(),
            ghosts: Vec::new(),
            shapes: Vec::new(),
            tints: Vec::new(),
            _target: target,
        })
    }

    pub fn rebuild(&mut self, scale: f32, stem: f32, theme: Theme) -> Result<()> {
        // Composition closes the card layer if the old shell still holds it when the shell goes.
        self.shell.content.Children()?.RemoveAll()?;
        self.root.Children()?.RemoveAll()?;
        self.shell = Shell::new(&self.comp, &self.shared, scale, theme)?;
        self.root.Children()?.InsertAtTop(&self.shell.root)?;
        self.morph = Morph::new(stem / scale);
        self.scale = scale;
        self.rect = RECT::default();
        self.dirty = true;
        Ok(())
    }

    pub fn hover(&self, screen: Option<(i32, i32)>) -> Result<()> {
        let point = screen.map(|(x, y)| Vector2::new((x - self.rect.left) as f32, (y - self.rect.top) as f32));
        self.shell.hover(point)
    }

    pub fn clear(&mut self) -> Result<()> {
        self.shell.content.Children()?.RemoveAll()?;
        self.card.Children()?.RemoveAll()
    }

    pub fn hold(&mut self, islands: &[(&str, &Island)], card: Option<&Card>) -> Result<()> {
        self.wake();
        let children = self.shell.content.Children()?;
        let mut ghosts = std::mem::take(&mut self.ghosts);
        ghosts.append(&mut self.held);
        for (key, island) in islands {
            let content = island.content();
            let kept = ghosts.iter().position(|old| old.key == *key && old.content == *content);
            let held = match kept {
                Some(at) => ghosts.remove(at),
                None => Held::new(&self.comp, key, content)?,
            };
            self.held.push(held);
        }
        ghosts.retain(|old| !islands.iter().any(|(key, _)| old.key == *key) && self.morph.segment(&old.key).is_some());
        for held in ghosts.iter().chain(&self.held) {
            children.InsertAtTop(&held.content)?;
        }
        self.ghosts = ghosts;
        if let Some(card) = card {
            self.card.Children()?.InsertAtTop(card.holder())?;
        }
        children.InsertAtTop(&self.card)?;
        self.card.SetClip(&self.clip)?;
        self.card.SetIsVisible(false)
    }

    pub fn place(&mut self, bar: &Taskbar, rect: &RECT) -> Result<()> {
        let s = self.scale;
        let m = bar.monitor;
        let across = if bar.horizontal() { m.bottom - m.top } else { m.right - m.left };
        let depth = (across as f32 * REACH).round() as i32;
        let stage = match bar.edge {
            Edge::Bottom => RECT { left: rect.left, top: rect.bottom - depth, right: rect.right, bottom: rect.bottom },
            Edge::Top => RECT { left: rect.left, top: rect.top, right: rect.right, bottom: rect.top + depth },
            Edge::Left => RECT { left: rect.left, top: rect.top, right: rect.left + depth, bottom: rect.bottom },
            Edge::Right => RECT { left: rect.right - depth, top: rect.top, right: rect.right, bottom: rect.bottom },
        };
        let thickness = bar.thickness(rect) as f32;
        let depth = depth as f32;
        self.morph.bar((depth - thickness) / s, (depth - thickness / 2.0) / s);
        let (start, end) =
            if bar.horizontal() { (m.left - rect.left, m.right - rect.left) } else { (m.top - rect.top, m.bottom - rect.top) };
        self.morph.lane(start as f32 / s + LANE_MARGIN, end as f32 / s - LANE_MARGIN);
        self.frame = Frame { edge: bar.edge, depth };
        self.dirty = true;
        self.retiring = false;
        if self.shown && stage == self.rect {
            return Ok(());
        }
        self.rect = stage;
        self.shown = true;
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                stage.left,
                stage.top,
                stage.right - stage.left,
                stage.bottom - stage.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )
        }
    }

    pub fn hide(&mut self) -> Result<()> {
        self.retiring = false;
        if !self.shown {
            return Ok(());
        }
        self.shown = false;
        self.shell.conceal()?;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        Ok(())
    }

    pub fn retire(&mut self) -> Result<()> {
        if !self.morph.moving() {
            return self.hide();
        }
        self.retiring = true;
        Ok(())
    }

    pub fn raise(&self) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) }
    }

    pub fn fit(&mut self, seats: &[(String, f32, f32)]) {
        self.wake();
        let s = self.scale;
        let logical: Vec<(String, f32, f32)> =
            seats.iter().map(|(key, along, length)| (key.clone(), (along + length / 2.0) / s, length / s)).collect();
        self.morph.fit(&logical);
    }

    pub fn spring_in(&mut self) {
        self.morph.spring_in();
    }

    pub fn leave(&mut self, on: bool) {
        self.wake();
        self.morph.leave(on);
    }

    pub fn lift(&mut self, key: Option<&str>) {
        self.wake();
        self.morph.lift(key);
    }

    pub fn press(&mut self, key: Option<&str>, hold: bool) {
        self.wake();
        self.morph.press(key, hold);
    }

    pub fn near(&mut self, key: Option<&str>) {
        self.wake();
        self.morph.near(key);
    }

    pub fn float(&mut self, key: Option<&str>) {
        self.wake();
        self.morph.float(key);
    }

    pub fn hang(&mut self, off: f32, out: bool) {
        self.wake();
        self.morph.hang(off, out);
    }

    pub fn poof(&mut self, key: &str) {
        self.wake();
        self.morph.poof(key);
    }

    pub fn bud(&mut self, key: &str, from: &str, along: f32) {
        self.wake();
        self.morph.bud(key, from, along / self.scale);
    }

    pub fn rekey(&mut self, from: &str, to: &str) {
        self.morph.rekey(from, to);
    }

    pub fn melt(&mut self, key: &str, into: &str) {
        self.wake();
        self.morph.melt(key, into);
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn tint(&mut self, key: &str, tint: Option<(Rgba, f32)>) {
        self.wake();
        self.morph.tint(key, tint);
    }

    pub fn focus(&mut self, key: &str) {
        self.wake();
        self.morph.focus(key);
    }

    pub fn open(&mut self, size: Vector2) -> RECT {
        self.wake();
        let s = self.scale;
        let along = self.frame.size(size);
        self.morph.rise(Vector2::new(along.X / s, along.Y / s));
        self.landing(size)
    }

    pub fn landing(&self, size: Vector2) -> RECT {
        let s = self.scale;
        let rest = self.morph.rest_centre();
        let centre = self.frame.point(Vector2::new(rest.X * s, rest.Y * s));
        let left = self.rect.left + (centre.X - size.X / 2.0).round() as i32;
        let top = self.rect.top + (centre.Y - size.Y / 2.0).round() as i32;
        RECT { left, top, right: left + size.X as i32, bottom: top + size.Y as i32 }
    }

    pub fn close(&mut self) {
        self.wake();
        self.morph.sink();
    }

    pub fn hand_over(&mut self) {
        self.wake();
        self.morph.hand_over();
    }

    pub fn dim(&mut self) {
        self.wake();
        self.morph.dim();
    }

    pub fn sleep(&mut self, on: bool, animate: bool) {
        if self.morph.sleep(on, animate && self.shown) {
            self.wake();
        }
    }

    pub fn rouse(&mut self, key: &str, on: bool) {
        if self.morph.rouse(key, on) {
            self.wake();
        }
    }

    pub fn busy(&self) -> bool {
        self.shown && (self.dirty || self.morph.moving())
    }

    pub fn tick(&mut self, card: Option<&mut Card>) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(LONGEST_FRAME);
        self.last = now;
        let full = self.dirty || self.morph.moving();
        if self.morph.moving() {
            self.morph.step(dt);
        }
        self.dirty = false;
        if !full {
            return Ok(());
        }
        self.draw(card.as_deref())?;
        if !self.morph.head.on {
            if let Some(card) = card {
                if !card.open {
                    card.clear()?;
                }
            }
        }
        if !self.retiring {
            return Ok(());
        }
        if self.morph.moving() {
            return Ok(());
        }
        self.hide()
    }

    fn wake(&mut self) {
        if !self.busy() {
            self.last = Instant::now();
        }
        self.dirty = true;
    }

    fn draw(&mut self, card: Option<&Card>) -> Result<()> {
        let s = self.scale;
        self.morph.shapes_into(&mut self.shapes);
        self.morph.tints_into(&mut self.tints);
        self.shell.paint(&self.shapes, self.morph.bar_top(), Some(self.morph.sheen()), &self.tints, self.frame, s)?;

        let (ghosts, faded): (Vec<Held>, Vec<Held>) =
            std::mem::take(&mut self.ghosts).into_iter().partition(|held| self.morph.segment(&held.key).is_some());
        self.ghosts = ghosts;
        for held in faded {
            self.shell.content.Children()?.Remove(&held.content)?;
        }
        for held in self.held.iter().chain(&self.ghosts) {
            let content = &held.content;
            let (Some((cx, _)), Some((low, high))) = (self.morph.segment(&held.key), self.morph.room(&held.key)) else {
                content.SetIsVisible(false)?;
                continue;
            };
            content.SetIsVisible(true)?;
            content.SetOpacity(self.morph.veil(&held.key))?;
            let size = self.morph.size(&held.key);
            content.SetScale(Vector3::new(size, size, 1.0))?;
            let centre = self.frame.point(Vector2::new(cx * s, self.morph.cy(&held.key) * s));
            content.SetOffset(Vector3::new(centre.X.round(), centre.Y.round(), 0.0))?;
            let depth = self.frame.depth;
            held.edge.SetOffset(self.frame.size(Vector2::new((low - cx) * s, -depth)))?;
            held.edge.SetSize(self.frame.size(Vector2::new((high - low) * s, depth * 2.0)))?;
        }

        let layer = &self.card;
        let head = &self.morph.head;
        layer.SetIsVisible(head.on)?;
        if !head.on {
            if self.card_blurred {
                layer.SetEffect(None)?;
                self.card_blurred = false;
            }
            layer.SetSize(Vector2::new(0.0, 0.0))?;
            return Ok(());
        }
        let Some(card) = card else {
            return Ok(());
        };
        let size = card.size();
        let f = self.morph.fade.x.clamp(0.0, 1.0);
        let grow = 0.94 + 0.06 * f;
        let at = self.morph.head_centre();
        let centre = self.frame.point(Vector2::new(at.X * s, at.Y * s));
        layer.SetSize(size)?;
        layer.SetOffset(Vector3::new((centre.X - size.X / 2.0).round(), (centre.Y - size.Y / 2.0).round(), 0.0))?;
        layer.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
        layer.SetScale(Vector3::new(grow, grow, 1.0))?;
        layer.SetOpacity(f)?;
        if f > SHARP || f <= 0.001 {
            if self.card_blurred {
                layer.SetEffect(None)?;
                self.card_blurred = false;
            }
        } else {
            self.blur.Properties()?.InsertScalar(BLUR_AMOUNT, (1.0 - f) * RISE_BLUR * s)?;
            if !self.card_blurred {
                layer.SetEffect(&self.blur)?;
                self.card_blurred = true;
            }
        }
        let now = self.frame.size(Vector2::new(head.w.x * s, head.h.x * s));
        let ix = ((size.X - now.X / grow) / 2.0).max(0.0);
        let iy = ((size.Y - now.Y / grow) / 2.0).max(0.0);
        self.clip.SetLeftInset(ix)?;
        self.clip.SetRightInset(ix)?;
        self.clip.SetTopInset(iy)?;
        self.clip.SetBottomInset(iy)
    }
}
