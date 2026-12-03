use std::time::Instant;

use windows::core::Result;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionEffectBrush, Compositor, ContainerVisual, InsetClip, LayerVisual};
use windows_numerics::{Vector2, Vector3};

use crate::card::Card;
use crate::draw::Rgba;
use crate::glass::{Blur, BLUR_AMOUNT};
use crate::island::Island;
use crate::morph::{Frame, Morph, Shell};
use crate::taskbar::{Edge, Taskbar};

const REACH: f32 = 0.7;
const LANE_MARGIN: f32 = 12.0;
const LONGEST_FRAME: f32 = 0.034;
const RISE_BLUR: f32 = 7.0;
const SHARP: f32 = 0.985;

pub struct Look {
    pub scale: f32,
    pub stem: f32,
    pub light: bool,
}

// A click-through window over the taskbar and the space above it. It draws the island and its
// card as one glass shape; the island and card windows above it only take the pointer.
pub struct Stage {
    hwnd: HWND,
    comp: Compositor,
    root: ContainerVisual,
    shell: Shell,
    morph: Morph,
    frame: Frame,
    card: LayerVisual,
    blur: CompositionEffectBrush,
    clip: InsetClip,
    rect: RECT,
    scale: f32,
    shown: bool,
    dirty: bool,
    last: Instant,
    _target: DesktopWindowTarget,
}

impl Stage {
    pub fn new(comp: &Compositor, hwnd: HWND, target: DesktopWindowTarget, root: ContainerVisual, look: Look) -> Result<Self> {
        let shell = Shell::new(comp, look.scale, look.light)?;
        root.Children()?.InsertAtTop(&shell.root)?;
        Ok(Self {
            hwnd,
            comp: comp.clone(),
            root,
            shell,
            morph: Morph::new(look.stem / look.scale),
            frame: Frame { edge: Edge::Bottom, depth: 0.0 },
            card: comp.CreateLayerVisual()?,
            blur: Blur::new(comp)?.brush(0.0)?,
            clip: comp.CreateInsetClip()?,
            rect: RECT::default(),
            scale: look.scale,
            shown: false,
            dirty: true,
            last: Instant::now(),
            _target: target,
        })
    }

    pub fn rebuild(&mut self, scale: f32, stem: f32, light: bool) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.shell = Shell::new(&self.comp, scale, light)?;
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

    pub fn hold(&mut self, islands: &[&Island], card: Option<&Card>) -> Result<()> {
        self.wake();
        let children = self.shell.content.Children()?;
        for island in islands {
            children.InsertAtTop(island.content())?;
        }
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
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
    }

    pub fn hide(&mut self) {
        if !self.shown {
            return;
        }
        self.shown = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn raise(&self) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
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

    pub fn near(&mut self, key: Option<&str>) {
        self.wake();
        self.morph.near(key);
    }

    pub fn float(&mut self, key: Option<&str>) {
        self.wake();
        self.morph.float(key);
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

    pub fn busy(&self) -> bool {
        self.dirty || self.morph.moving()
    }

    pub fn tick(&mut self, islands: &[(&str, &Island)], card: &Card) -> Result<()> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(LONGEST_FRAME);
        self.last = now;
        let full = self.dirty || self.morph.moving();
        if self.morph.moving() {
            self.morph.step(dt);
        }
        self.dirty = false;
        if !self.shown {
            return Ok(());
        }
        if !full {
            return Ok(());
        }
        self.draw(islands, card)
    }

    fn wake(&mut self) {
        if !self.busy() {
            self.last = Instant::now();
        }
        self.dirty = true;
    }

    fn draw(&mut self, islands: &[(&str, &Island)], card: &Card) -> Result<()> {
        let s = self.scale;
        self.shell.draw(&self.morph, self.frame, s)?;

        for (key, island) in islands {
            let content = island.content();
            let Some((cx, _)) = self.morph.segment(key) else {
                content.SetIsVisible(false)?;
                continue;
            };
            content.SetIsVisible(true)?;
            content.SetOpacity(self.morph.veil(key))?;
            let centre = self.frame.point(Vector2::new(cx * s, self.morph.cy(key) * s));
            content.SetOffset(Vector3::new(centre.X.round(), centre.Y.round(), 0.0))?;
        }

        let layer = &self.card;
        let head = &self.morph.head;
        layer.SetIsVisible(head.on)?;
        if !head.on {
            return Ok(());
        }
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
        if f > SHARP {
            layer.SetEffect(None)?;
        } else {
            self.blur.Properties()?.InsertScalar(BLUR_AMOUNT, (1.0 - f) * RISE_BLUR * s)?;
            layer.SetEffect(&self.blur)?;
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
