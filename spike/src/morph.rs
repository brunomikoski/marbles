use std::cell::{Cell, RefCell};
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use windows::core::{implement, Interface, Ref, Result};
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FILL_MODE, D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING,
};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Geometry};
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionColorGradientStop, CompositionGradientBrush, CompositionLinearGradientBrush, CompositionMappingMode, CompositionMaskBrush,
    CompositionPath, CompositionPathGeometry, CompositionRadialGradientBrush, CompositionSpriteShape, Compositor, ContainerVisual,
    InsetClip, ShapeVisual, SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::Rgba;
use crate::glass::{argb, color, Blur, Motion, Shared};
use crate::shade;
use crate::taskbar::{Edge, Theme};

pub const TEMPO: f32 = 0.72;
const HEAD_R: f32 = 22.0;
pub const K: f32 = 13.0;
const SEED_W: f32 = 28.0;
const SEED_H: f32 = 20.0;
const RISE_GAP: f32 = 3.0;
const SINK_DEPTH: f32 = 10.0;
const NECK: f32 = 18.0;
const NECK_BLEND: f32 = 18.0;
pub const SPACE: f32 = 12.0;
const LIFT: f32 = 2.0;
const PULL: f32 = 2.5;
const FLOAT_GAP: f32 = 6.0;
const OUT_SIZE: f32 = 0.86;
const OUT_INK: f32 = 0.5;
const ASLEEP_INK: f32 = 0.5;
const PRESS_IN: f32 = 1.0;
const HOLD_PRESS: f32 = 1.35;
const STRETCH_GAIN: f32 = 0.00018;
const STRETCH_MAX: f32 = 0.045;
const STRETCH_RATE: f32 = 18.0;
type Key = (f32, f32, fn(f32) -> f32);
const POP: [Key; 4] = [(0.12, 1.32, ease_out), (0.22, 1.12, ease_both), (0.3, 1.22, ease_both), (0.46, 0.0, ease_back)];
const POP_BACK: f32 = 1.2;
const POP_INK_GONE: f32 = 0.1;
const POP_ROUND: (f32, f32) = (0.08, 0.26);
const BURST: usize = 8;
const BURST_AT: f32 = 0.42;
const BURST_TIME: f32 = 0.32;
const BURST_FROM: f32 = 6.0;
const BURST_REACH: f32 = 30.0;
const BURST_DOT: f32 = 4.5;
const POP_END: f32 = BURST_AT + BURST_TIME;

pub struct Tinted {
    cx: f32,
    low: f32,
    high: f32,
    top: f32,
    bottom: f32,
    ink: (Rgba, f32),
    neck: Option<f32>,
}

impl Tinted {
    fn rows(&self, bar: f32) -> (f32, f32) {
        let top = self.top - K / 2.0;
        let bottom = self.bottom + K / 2.0;
        if self.neck.is_none() {
            return (top, bottom);
        }
        (top.min(bar + TINT_TOP), bottom)
    }
}
const TINT_TOP: f32 = -4.0;
const TINT_FULL: f32 = 7.5;
const TINT_RAMP: [(f32, f32); 7] = [(0.0, 0.0), (0.18, 0.06), (0.36, 0.25), (0.52, 0.52), (0.68, 0.78), (0.85, 0.95), (1.0, 1.0)];
const GLOW_REACH: f32 = 96.0;
const GLOW_RISE: f32 = 46.0;
const GLOW_BASE: f32 = 6.0;
const GLOW_PEAK: f32 = 0.22;
const GLOW_LIGHT_SCALE: f32 = 0.7;
const GLOW: [(f32, f32); 6] = [(0.0, 1.0), (0.22, 0.76), (0.45, 0.44), (0.68, 0.18), (0.86, 0.05), (1.0, 0.0)];
const SHEEN_CUTOUT: [(f32, f32); 4] = [(0.0, 1.0), (0.45, 0.85), (0.75, 0.35), (1.0, 0.0)];
const SEAM_RAMP: [(f32, f32); 5] = [(0.0, 0.0), (0.25, 0.16), (0.5, 0.5), (0.75, 0.84), (1.0, 1.0)];
const CLEAR: Rgba = Rgba(0.0, 0.0, 0.0, 0.0);
const SHEEN: f32 = 0.6;
const SHEEN_LEAD: f32 = 0.2;
const CARD_ALPHA: u8 = 219;
const LIGHT_CARD_ALPHA: u8 = 232;
const CARD_SEAM: f32 = 14.0;
const SHADOW_DROP: f32 = 6.0;
const SHADOW_SOFTNESS: f32 = 12.0;
const SHADOW_ROOM: f32 = 48.0;
const SHADOW_ABOVE_BAR: f32 = 0.30;
const SHADOW_ABOVE_BAR_LIGHT: f32 = 0.16;
const SHADOW_LINE: f32 = 3.0;
const HOVER_RADIUS: f32 = 68.0;

#[derive(Clone, Copy)]
pub struct Spring {
    pub x: f32,
    v: f32,
    t: f32,
    r: f32,
    d: f32,
}

impl Spring {
    pub fn new(x: f32, r: f32, d: f32) -> Self {
        Self { x, v: 0.0, t: x, r, d }
    }

    pub fn to(&mut self, t: f32, r: f32, d: f32) {
        self.t = t;
        self.r = r;
        self.d = d;
    }

    pub fn snap(&mut self, x: f32) {
        self.x = x;
        self.t = x;
        self.v = 0.0;
    }

    pub fn target(&self) -> f32 {
        self.t
    }

    pub fn velocity(&self) -> f32 {
        self.v
    }

    pub fn impulse(&mut self, dv: f32) {
        self.v += dv;
    }

    pub fn moving(&self) -> bool {
        self.v != 0.0 || self.x != self.t
    }

    pub fn step(&mut self, dt: f32) {
        if !self.moving() || dt <= 0.0 {
            return;
        }
        let r = (self.r * TEMPO).max(1e-4);
        let omega = TAU / r;
        let diff = self.x - self.t;
        if self.d >= 0.9995 {
            let b = self.v + omega * diff;
            let e = (-omega * dt).exp();
            self.x = self.t + (diff + b * dt) * e;
            self.v = (self.v - omega * b * dt) * e;
        } else {
            let wd = omega * (1.0 - self.d * self.d).sqrt();
            let b = (self.v + self.d * omega * diff) / wd;
            let e = (-self.d * omega * dt).exp();
            let (sin, cos) = (wd * dt).sin_cos();
            let offset = (diff * cos + b * sin) * e;
            self.x = self.t + offset;
            self.v = e * wd * (b * cos - diff * sin) - self.d * omega * offset;
        }
        let scale = self.t.abs().max(1.0);
        let pos_eps = (5e-4 * scale).min(0.02);
        let vel_eps = (0.01 * scale).min(0.4);
        if self.v.abs() < vel_eps && (self.x - self.t).abs() < pos_eps {
            self.snap(self.t);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub cx: f32,
    pub cy: f32,
    pub hw: f32,
    pub hh: f32,
    pub r: f32,
    pub group: u32,
    pub k: f32,
}

pub struct Head {
    pub on: bool,
    pub want: bool,
    pub size: Vector2,
    pub w: Spring,
    pub h: Spring,
    pub b: Spring,
    pub x: Spring,
    key: String,
}

#[derive(Clone, Copy)]
enum Cue {
    Grow,
    Show,
    Shrink,
    Lower,
    Swell(f32),
}

struct Tint {
    amount: Spring,
    blend: Spring,
    from: Rgba,
    to: Rgba,
}

impl Tint {
    fn new() -> Self {
        Self { amount: Spring::new(0.0, 0.4, 1.0), blend: Spring::new(1.0, 0.4, 1.0), from: CLEAR, to: CLEAR }
    }

    fn set(&mut self, tint: Option<(Rgba, f32)>) {
        let Some((colour, strength)) = tint else {
            self.amount.to(0.0, 0.4, 1.0);
            return;
        };
        if colour != self.to {
            if self.amount.x < 0.01 {
                self.from = colour;
                self.blend.snap(1.0);
            } else {
                self.from = self.colour();
                self.blend.snap(0.0);
                self.blend.to(1.0, 0.4, 1.0);
            }
            self.to = colour;
        }
        self.amount.to(strength, 0.4, 1.0);
    }

    fn colour(&self) -> Rgba {
        let t = self.blend.x.clamp(0.0, 1.0);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Rgba(mix(self.from.0, self.to.0), mix(self.from.1, self.to.1), mix(self.from.2, self.to.2), 1.0)
    }

    fn tinted(&self) -> (Rgba, f32) {
        (self.colour(), self.amount.x.clamp(0.0, 1.0))
    }
}

struct Segment {
    key: String,
    x: Spring,
    width: Spring,
    lift: Spring,
    rise: Spring,
    hang: Spring,
    out: Spring,
    roused: Spring,
    nod_x: Spring,
    nod_y: Spring,
    press: Spring,
    stretch: f32,
    pop: Option<Pop>,
    tint: Tint,
    gone: bool,
    kin: Option<String>,
}

struct Pop {
    t: f32,
    size: f32,
    ink: f32,
}

impl Segment {
    fn new(key: &str, x: f32, width: f32) -> Self {
        Self {
            key: key.to_string(),
            x: Spring::new(x, 0.46, 0.8),
            width: Spring::new(width, 0.46, 0.8),
            lift: Spring::new(0.0, 0.3, 0.6),
            rise: Spring::new(0.0, 0.34, 0.74),
            hang: Spring::new(0.0, 0.12, 1.0),
            out: Spring::new(0.0, 0.3, 1.0),
            roused: Spring::new(0.0, 0.5, 1.0),
            nod_x: Spring::new(0.0, 0.34, 0.46),
            nod_y: Spring::new(0.0, 0.44, 0.40),
            press: Spring::new(0.0, 0.14, 0.72),
            stretch: 0.0,
            pop: None,
            tint: Tint::new(),
            gone: false,
            kin: None,
        }
    }

    fn nod(&mut self, px: f32) {
        self.nod_x.to(0.0, 0.34, 0.46);
        self.nod_y.to(0.0, 0.44, 0.40);
        self.nod_x.impulse(px * 14.0);
        self.nod_y.impulse(-px * 8.0);
    }

    fn moving(&self) -> bool {
        let springs = [
            &self.x,
            &self.width,
            &self.lift,
            &self.rise,
            &self.hang,
            &self.out,
            &self.roused,
            &self.nod_x,
            &self.nod_y,
            &self.press,
            &self.tint.amount,
            &self.tint.blend,
        ];
        springs.iter().any(|spring| spring.moving()) || self.stretch > 0.0 || self.popping()
    }

    fn popping(&self) -> bool {
        self.pop.as_ref().is_some_and(|pop| pop.t < POP_END)
    }

    fn size(&self) -> f32 {
        let Some(pop) = &self.pop else {
            return 1.0 + (OUT_SIZE - 1.0) * self.out.x;
        };
        pop_size(pop.t, pop.size)
    }

    fn ink(&self) -> f32 {
        let Some(pop) = &self.pop else {
            return 1.0 + (OUT_INK - 1.0) * self.out.x;
        };
        pop.ink * (1.0 - pop.t / POP_INK_GONE).max(0.0)
    }

    fn round(&self) -> f32 {
        let Some(pop) = &self.pop else {
            return 0.0;
        };
        ease_both(((pop.t - POP_ROUND.0) / (POP_ROUND.1 - POP_ROUND.0)).clamp(0.0, 1.0))
    }

    fn step(&mut self, dt: f32) {
        if let Some(pop) = &mut self.pop {
            pop.t += dt;
        }
        self.x.step(dt);
        self.width.step(dt);
        self.lift.step(dt);
        self.rise.step(dt);
        self.hang.step(dt);
        self.out.step(dt);
        self.roused.step(dt);
        self.nod_x.step(dt);
        self.nod_y.step(dt);
        self.press.step(dt);
        self.tint.amount.step(dt);
        self.tint.blend.step(dt);
        let target_stretch = (self.x.velocity().abs() * STRETCH_GAIN).min(STRETCH_MAX);
        self.stretch += (target_stretch - self.stretch) * (dt * STRETCH_RATE).min(1.0);
        if !self.x.moving() && self.stretch < 1e-4 {
            self.stretch = 0.0;
        }
    }
}

fn pop_size(t: f32, from: f32) -> f32 {
    let (mut start, mut size) = (0.0, from);
    for (end, to, ease) in POP {
        if t < end {
            return size + (to - size) * ease((t - start) / (end - start));
        }
        (start, size) = (end, to);
    }
    0.0
}

fn ease_out(u: f32) -> f32 {
    1.0 - (1.0 - u).powi(3)
}

fn ease_both(u: f32) -> f32 {
    0.5 - 0.5 * (PI * u).cos()
}

fn ease_back(u: f32) -> f32 {
    u * u * ((POP_BACK + 1.0) * u - POP_BACK)
}

fn burst(out: &mut Vec<Shape>, cx: f32, cy: f32, t: f32, at: usize) {
    let u = (t - BURST_AT) / BURST_TIME;
    if !(0.0..1.0).contains(&u) {
        return;
    }
    let reach = BURST_FROM + BURST_REACH * ease_out(u);
    let r = BURST_DOT * (1.0 - u * u);
    for i in 0..BURST {
        let angle = (i as f32 + 0.5) / BURST as f32 * TAU;
        let group = u32::MAX - 1 - (at * BURST + i) as u32;
        out.push(Shape { cx: cx + reach * angle.cos(), cy: cy + reach * angle.sin(), hw: r, hh: r, r, group, k: K });
    }
}

// Islands may sit at both ends of a taskbar. Tracing each cluster of touching shapes on its own keeps the
// work to the pixels around the glass, not the whole stretch between them.

// The islands of one taskbar in edge space, in logical px: u runs along the taskbar, v grows towards the
// screen edge, so the head always rises towards smaller v whichever edge the taskbar is on. Each segment is
// one capsule at its own place; the head rises from the focused one.
pub struct Morph {
    pub bulge: Spring,
    bulge_y: Spring,
    pub fade: Spring,
    pub head: Head,
    segments: Vec<Segment>,
    focus: String,
    fitted: bool,
    leaving: bool,
    held: String,
    hint: String,
    pull: Spring,
    asleep: Spring,
    lane: (f32, f32),
    stem: f32,
    bar_top: f32,
    bar_mid: f32,
    clock: f32,
    cues: Vec<(f32, Cue)>,
    relax: Option<f32>,
    handing: bool,
}

impl Morph {
    pub fn new(stem: f32) -> Self {
        Self {
            bulge: Spring::new(0.0, 0.3, 0.6),
            bulge_y: Spring::new(0.0, 0.38, 0.46),
            fade: Spring::new(0.0, 0.24, 1.0),
            head: Head {
                on: false,
                want: false,
                size: Vector2::new(SEED_W, SEED_H),
                w: Spring::new(SEED_W, 0.5, 0.76),
                h: Spring::new(SEED_H, 0.52, 0.78),
                b: Spring::new(SINK_DEPTH, 0.34, 0.8),
                x: Spring::new(0.0, 0.36, 0.82),
                key: String::new(),
            },
            segments: Vec::new(),
            focus: String::new(),
            fitted: false,
            leaving: false,
            held: String::new(),
            hint: String::new(),
            pull: Spring::new(0.0, 0.3, 0.6),
            asleep: Spring::new(0.0, 0.5, 1.0),
            lane: (f32::MIN, f32::MAX),
            stem,
            bar_top: 0.0,
            bar_mid: 0.0,
            clock: 0.0,
            cues: Vec::new(),
            relax: None,
            handing: false,
        }
    }

    pub fn bar(&mut self, top: f32, mid: f32) {
        let shift = mid - self.bar_mid;
        self.bar_top = top;
        self.bar_mid = mid;
        self.head.b.x += shift;
        self.head.b.t += shift;
    }

    pub fn bar_top(&self) -> f32 {
        self.bar_top
    }

    pub fn sheen(&self) -> (f32, f32) {
        let top = self.bar_mid - self.stem / 2.0;
        (top, top + self.stem * SHEEN)
    }

    pub fn lane(&mut self, start: f32, end: f32) {
        self.lane = (start, end);
    }

    pub fn spring_in(&mut self) {
        self.fitted = true;
    }

    pub fn leave(&mut self, on: bool) {
        if on {
            self.fit(&[]);
        }
        self.leaving = on;
    }

    pub fn fit(&mut self, list: &[(String, f32, f32)]) {
        if self.leaving {
            return;
        }
        let first = !self.fitted;
        self.fitted = true;
        let mut pool: Vec<Option<Segment>> = std::mem::take(&mut self.segments).into_iter().map(Some).collect();
        let mut next: Vec<Segment> = Vec::new();
        for (key, x, width) in list {
            let found = pool.iter().position(|slot| slot.as_ref().is_some_and(|segment| segment.key == *key));
            let mut segment = match found.and_then(|at| pool[at].take()) {
                Some(segment) if segment.pop.is_none() => segment,
                _ if first => Segment::new(key, *x, *width),
                _ => Segment::new(key, *x, 0.0),
            };
            segment.gone = false;
            segment.width.to(*width, 0.46, 0.78);
            if segment.key == self.held {
                segment.x.to(*x, 0.12, 1.0);
                segment.lift.to(1.0, 0.22, 0.7);
            } else {
                segment.x.to(*x, 0.4, 0.74);
            }
            next.push(segment);
        }
        for mut segment in pool.into_iter().flatten() {
            segment.gone = true;
            if segment.pop.is_none() {
                segment.width.to(0.0, 0.4, 0.9);
            }
            let into = segment.kin.as_ref().and_then(|kin| next.iter().find(|other| other.key == *kin));
            if let Some(into) = into {
                segment.x.to(into.x.target(), 0.4, 0.9);
            }
            next.push(segment);
        }
        self.segments = next;
        let held = list.iter().any(|(key, _, _)| *key == self.focus);
        if held {
            return;
        }
        if let Some((key, _, _)) = list.first() {
            self.focus(key);
        }
    }

    pub fn lift(&mut self, key: Option<&str>) {
        let was_held = std::mem::replace(&mut self.held, key.unwrap_or_default().to_string());
        for segment in &mut self.segments {
            if segment.key == self.held {
                segment.lift.to(1.0, 0.22, 0.7);
                continue;
            }
            segment.lift.to(0.0, 0.42, 0.45);
            segment.rise.to(0.0, 0.42, 0.74);
            if segment.pop.is_some() {
                continue;
            }
            if key.is_none() && segment.key == was_held && !segment.gone {
                segment.nod(1.2);
            }
            segment.hang.to(0.0, 0.42, 0.74);
            segment.out.to(0.0, 0.3, 1.0);
        }
        if key.is_none() {
            self.near(None);
        }
    }

    pub fn press(&mut self, key: Option<&str>, hold: bool) {
        let key = key.unwrap_or_default();
        for segment in &mut self.segments {
            if !key.is_empty() && segment.key == key && !segment.gone {
                if hold {
                    segment.press.to(HOLD_PRESS, 0.42, 0.85);
                } else {
                    segment.press.to(1.0, 0.14, 0.72);
                }
            } else if segment.press.target() > 0.0 {
                segment.press.to(0.0, 0.30, 0.50);
            }
        }
    }

    #[cfg(test)]
    pub fn nod(&mut self, key: &str, strength: f32) {
        let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == key && !segment.gone) else {
            return;
        };
        segment.nod(strength);
    }

    pub fn float(&mut self, key: Option<&str>) {
        let key = key.unwrap_or_default();
        for segment in &mut self.segments {
            if !key.is_empty() && segment.key == key {
                segment.rise.to(1.0, 0.34, 0.74);
                continue;
            }
            segment.rise.to(0.0, 0.42, 0.74);
        }
    }

    pub fn hang(&mut self, off: f32, out: bool) {
        let top = (self.bar_mid - self.stem).max(0.0);
        let held = self.held.clone();
        let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == held && !segment.gone) else {
            return;
        };
        segment.hang.to(off.min(top), 0.12, 1.0);
        let mut to = 0.0;
        if out {
            to = 1.0;
        }
        segment.out.to(to, 0.3, 1.0);
    }

    pub fn poof(&mut self, key: &str) {
        let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == key && !segment.gone) else {
            return;
        };
        segment.kin = None;
        segment.hang.snap(segment.hang.x);
        segment.out.snap(segment.out.x);
        segment.pop = Some(Pop { t: 0.0, size: segment.size(), ink: segment.ink() });
    }

    fn float_height(&self) -> f32 {
        self.bar_mid - self.bar_top + self.stem / 2.0 + FLOAT_GAP
    }

    fn height(&self, segment: &Segment) -> f32 {
        (segment.rise.x * self.float_height()).max(segment.hang.x)
    }

    pub fn cy(&self, key: &str) -> f32 {
        let Some(at) = self.showing(key) else {
            return self.bar_mid;
        };
        self.bar_mid - self.height(&self.segments[at])
    }

    pub fn size(&self, key: &str) -> f32 {
        self.showing(key).map_or(1.0, |at| self.segments[at].size())
    }

    pub fn near(&mut self, key: Option<&str>) {
        let key = key.unwrap_or_default();
        if key == self.hint {
            return;
        }
        let old = std::mem::replace(&mut self.hint, key.to_string());
        let held = self.held.clone();
        if let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == held) {
            if segment.kin.as_deref() == Some(old.as_str()) {
                segment.kin = None;
            }
            if !key.is_empty() {
                segment.kin = Some(key.to_string());
            }
        }
        if key.is_empty() {
            self.pull.to(0.0, 0.4, 0.5);
            return;
        }
        self.pull.snap(0.0);
        self.pull.to(1.0, 0.26, 0.55);
    }

    pub fn bud(&mut self, key: &str, from: &str, at: f32) {
        if self.segments.iter().any(|segment| segment.key == key && !segment.gone) {
            return;
        }
        let mut segment = Segment::new(key, at, 0.0);
        segment.kin = Some(from.to_string());
        self.segments.push(segment);
    }

    pub fn rekey(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        for segment in &mut self.segments {
            if segment.key == from {
                segment.key = to.to_string();
            }
            if segment.kin.as_deref() == Some(from) {
                segment.kin = Some(to.to_string());
            }
        }
        for name in [&mut self.focus, &mut self.held, &mut self.hint, &mut self.head.key] {
            if name == from {
                *name = to.to_string();
            }
        }
    }

    pub fn melt(&mut self, key: &str, into: &str) {
        let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == key && !segment.gone) else {
            return;
        };
        segment.kin = Some(into.to_string());
        if let Some(target) = self.segments.iter_mut().find(|segment| segment.key == into && !segment.gone) {
            target.nod(1.8);
        }
    }

    pub fn tint(&mut self, key: &str, tint: Option<(Rgba, f32)>) {
        let Some(segment) = self.segments.iter_mut().find(|segment| segment.key == key && !segment.gone) else {
            return;
        };
        if let Some((colour, strength)) = tint {
            if strength > 0.2 && (segment.tint.amount.target() < 0.05 || segment.tint.to != colour) {
                segment.nod(1.1);
            }
        }
        segment.tint.set(tint);
    }

    pub fn focus(&mut self, key: &str) {
        if self.focus == key {
            return;
        }
        self.focus = key.to_string();
        if !self.head.want {
            return;
        }
        self.head.key = key.to_string();
        let to = self.head_cx(false);
        self.head.x.to(to, 0.36, 0.82);
    }

    #[cfg(test)]
    pub fn tints(&self) -> Vec<Tinted> {
        let mut out = Vec::with_capacity(self.segments.len());
        self.tints_into(&mut out);
        out
    }

    pub fn tints_into(&self, out: &mut Vec<Tinted>) {
        out.clear();
        for (at, segment) in self.segments.iter().enumerate() {
            let width = segment.width.x.max(0.0);
            if width <= 0.5 {
                continue;
            }
            let cx = segment.x.x;
            let (ink, amount) = segment.tint.tinted();
            let on = (1.0 - segment.hang.x / self.float_height()).clamp(0.0, 1.0) * segment.ink();
            let neck = (self.head.on && segment.key == self.head.key).then(|| self.neck(cx, width).0);
            let (cy, _, half) = self.capsule(segment);
            let reach = width / 2.0 + K / 2.0;
            let (low, high) = self.wash_span(at, cx - reach, cx + reach);
            out.push(Tinted { cx, low, high, top: cy - half, bottom: cy + half, ink: (ink, amount * on), neck });
        }
    }

    fn wash_span(&self, at: usize, mut low: f32, mut high: f32) -> (f32, f32) {
        let group = self.group(at);
        let (cy, _, half) = self.capsule(&self.segments[at]);
        let cx = self.segments[at].x.x;
        for (other, segment) in self.segments.iter().enumerate() {
            if segment.width.x < 0.5 {
                continue;
            }
            if self.group(other) == group {
                continue;
            }
            let (y, hw, h) = self.capsule(segment);
            if (y - cy).abs() >= half + h {
                continue;
            }
            if segment.x.x < cx {
                low = low.max(segment.x.x + hw);
                continue;
            }
            high = high.min(segment.x.x - hw);
        }
        (low, high.max(low))
    }

    fn group(&self, at: usize) -> usize {
        let kin = self.segments[at].kin.as_ref();
        kin.and_then(|kin| self.segments.iter().position(|other| other.key == *kin)).unwrap_or(at)
    }

    pub fn veil(&self, key: &str) -> f32 {
        let at = self.showing(key);
        let roused = at.map_or(0.0, |at| self.segments[at].roused.x.clamp(0.0, 1.0));
        let awake = 1.0 + (ASLEEP_INK - 1.0) * self.asleep.x.clamp(0.0, 1.0) * (1.0 - roused);
        let ink = awake * at.map_or(1.0, |at| self.segments[at].ink());
        if key != self.held {
            return ink;
        }
        ink * (1.0 - self.pull.x.clamp(0.0, 1.0))
    }

    pub fn segment(&self, key: &str) -> Option<(f32, f32)> {
        let at = self.showing(key)?;
        let segment = &self.segments[at];
        Some((segment.x.x, segment.width.x.max(0.0)))
    }

    pub fn room(&self, key: &str) -> Option<(f32, f32)> {
        let at = self.showing(key)?;
        let segment = &self.segments[at];
        let (cx, width) = (segment.x.x, segment.width.x.max(0.0));
        let (mut low, mut high) = (cx - width / 2.0, cx + width / 2.0);
        if !segment.width.moving() {
            return Some((low, high));
        }
        for other_seg in &self.segments {
            if other_seg.width.moving() {
                continue;
            }
            let x = other_seg.x.x;
            let other = other_seg.width.x.max(0.0);
            if x < cx {
                low = low.max(x + other / 2.0);
                continue;
            }
            high = high.min(x - other / 2.0);
        }
        Some((low, high.max(low)))
    }

    fn showing(&self, key: &str) -> Option<usize> {
        let staying = self.segments.iter().position(|segment| segment.key == key && !segment.gone);
        staying.or_else(|| self.segments.iter().position(|segment| segment.key == key && segment.kin.is_none()))
    }

    pub fn cx(&self) -> f32 {
        if self.segments.is_empty() {
            return 0.0;
        }
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for segment in &self.segments {
            let x = segment.x.x;
            let width = segment.width.x.max(0.0);
            low = low.min(x - width / 2.0);
            high = high.max(x + width / 2.0);
        }
        (low + high) / 2.0
    }

    fn part(&mut self) {
        if !self.segments.iter().any(|segment| !segment.gone && segment.kin.is_some()) {
            return;
        }
        for at in 0..self.segments.len() {
            if self.segments[at].gone {
                continue;
            }
            let Some(kin) = self.segments[at].kin.as_deref() else {
                continue;
            };
            if kin == self.hint {
                continue;
            }
            let Some(other) = self.segments.iter().position(|segment| segment.key == kin) else {
                self.segments[at].kin = None;
                continue;
            };
            let gap = (self.segments[at].x.x - self.segments[other].x.x).abs()
                - (self.segments[at].width.x.max(0.0) + self.segments[other].width.x.max(0.0)) / 2.0;
            if gap >= SPACE - 0.5 {
                self.segments[at].kin = None;
            }
        }
    }

    fn head_cx(&self, target: bool) -> f32 {
        match self.segments.iter().find(|segment| segment.key == self.head.key) {
            Some(segment) => {
                if target {
                    segment.x.target()
                } else {
                    segment.x.x
                }
            }
            None => self.cx(),
        }
    }

    fn sunk(&self) -> f32 {
        self.bar_mid + SINK_DEPTH
    }

    fn risen(&self) -> f32 {
        self.bar_top - RISE_GAP
    }

    fn in_lane(&self, cx: f32, along: f32) -> f32 {
        let (start, end) = self.lane;
        let low = start + along / 2.0;
        let high = end - along / 2.0;
        if low > high {
            return (start + end) / 2.0;
        }
        cx.clamp(low, high)
    }

    pub fn head_centre(&self) -> Vector2 {
        let cx = self.head.x.x;
        let target = self.in_lane(cx, self.head.size.X);
        let grown = ((self.head.w.x - SEED_W) / (self.head.size.X - SEED_W).max(1.0)).clamp(0.0, 1.0);
        Vector2::new(cx + (target - cx) * grown, self.head.b.x - self.head.h.x / 2.0)
    }

    pub fn rest_centre(&self) -> Vector2 {
        let cx = self.head_cx(true);
        Vector2::new(self.in_lane(cx, self.head.size.X), self.risen() - self.head.size.Y / 2.0)
    }

    pub fn rise(&mut self, size: Vector2) {
        self.cues.clear();
        let fresh = !self.head.on || self.handing || self.head.key != self.focus;
        self.handing = false;
        self.head.key = self.focus.clone();
        self.head.want = true;
        self.head.size = size;
        let risen = self.risen();
        if !fresh {
            self.head.b.to(risen, 0.36, 0.8);
            self.head.h.to(size.Y, 0.44, 0.76);
            self.head.w.to(size.X, 0.48, 0.70);
            self.fade.to(1.0, 0.28, 1.0);
            return;
        }
        let sunk = self.sunk();
        self.head.on = true;
        self.head.w.snap(SEED_W);
        self.head.h.snap(SEED_H);
        self.head.b.snap(sunk);
        self.head.x.snap(self.head_cx(false));
        self.fade.snap(0.0);
        self.swell(4.0);
        self.head.b.to(risen, 0.34, 0.8);
        self.later(55.0, Cue::Grow);
        self.later(210.0, Cue::Show);
    }

    pub fn sink(&mut self) {
        if !self.head.want {
            return;
        }
        self.cues.clear();
        self.head.want = false;
        self.fade.to(0.0, 0.13, 1.0);
        self.later(55.0, Cue::Shrink);
        self.later(160.0, Cue::Lower);
        self.later(310.0, Cue::Swell(2.6));
    }

    pub fn sleep(&mut self, on: bool, animate: bool) -> bool {
        let mut to = 0.0;
        if on {
            to = 1.0;
        }
        if self.asleep.target() == to {
            return false;
        }
        if !animate {
            self.asleep.snap(to);
            return false;
        }
        self.asleep.to(to, 0.5, 1.0);
        true
    }

    pub fn rouse(&mut self, key: &str, on: bool) -> bool {
        let Some(at) = self.showing(key) else {
            return false;
        };
        let roused = &mut self.segments[at].roused;
        if on {
            if roused.target() == 1.0 {
                return false;
            }
            roused.snap(1.0);
            return true;
        }
        if roused.target() == 0.0 {
            return false;
        }
        roused.to(0.0, 0.5, 1.0);
        true
    }

    pub fn dim(&mut self) {
        if !self.head.want {
            return;
        }
        self.cues.clear();
        self.fade.to(0.0, 0.12, 1.0);
    }

    pub fn hand_over(&mut self) {
        if !self.head.on {
            return;
        }
        self.cues.clear();
        self.handing = true;
        self.head.want = false;
        self.fade.to(0.0, 0.1, 1.0);
        self.head.w.to(SEED_W, 0.18, 1.0);
        self.head.h.to(SEED_H, 0.18, 1.0);
        let sunk = self.sunk();
        self.head.b.to(sunk, 0.18, 1.0);
    }

    pub fn moving(&self) -> bool {
        let springs =
            [&self.bulge, &self.bulge_y, &self.fade, &self.pull, &self.asleep, &self.head.w, &self.head.h, &self.head.b, &self.head.x];
        if !self.cues.is_empty() {
            return true;
        }
        if self.relax.is_some() {
            return true;
        }
        if springs.iter().any(|s| s.moving()) {
            return true;
        }
        self.segments.iter().any(Segment::moving)
    }

    pub fn step(&mut self, dt: f32) {
        self.clock += dt;
        let now = self.clock;
        if !self.cues.is_empty() {
            let mut i = 0;
            while i < self.cues.len() {
                if self.cues[i].0 <= now {
                    let (_, cue) = self.cues.remove(i);
                    self.cue(cue);
                } else {
                    i += 1;
                }
            }
        }
        if self.relax.is_some_and(|at| at <= now) {
            self.relax = None;
            self.bulge.to(0.0, 0.44, 0.44);
            self.bulge_y.to(0.0, 0.54, 0.40);
        }
        for spring in [
            &mut self.bulge,
            &mut self.bulge_y,
            &mut self.fade,
            &mut self.pull,
            &mut self.asleep,
            &mut self.head.w,
            &mut self.head.h,
            &mut self.head.b,
        ] {
            spring.step(dt);
        }
        if self.head.want && self.fade.target() < 0.5 && self.cues.iter().any(|(_, cue)| matches!(cue, Cue::Show)) {
            let grown = (self.head.h.x - SEED_H) / (self.head.size.Y - SEED_H).max(1.0);
            if grown >= 0.55 {
                self.cues.retain(|(_, cue)| !matches!(cue, Cue::Show));
                self.fade.to(1.0, 0.28, 1.0);
            }
        }
        for segment in &mut self.segments {
            segment.step(dt);
        }
        self.segments.retain(|segment| !segment.gone || segment.width.moving() || segment.out.moving() || segment.popping());
        self.part();
        let to = self.head_cx(false);
        if self.head.on {
            self.head.x.to(to, 0.36, 0.82);
            self.head.x.step(dt);
        } else {
            self.head.x.snap(to);
        }
        let head = &self.head;
        let settled = !head.w.moving() && !head.h.moving() && !head.b.moving();
        if head.on && !head.want && settled && head.b.x == self.sunk() {
            self.head.on = false;
        }
    }

    #[cfg(test)]
    pub fn shapes(&self) -> Vec<Shape> {
        let mut out = Vec::with_capacity(self.segments.len() + 2);
        self.shapes_into(&mut out);
        out
    }

    fn capsule(&self, segment: &Segment) -> (f32, f32, f32) {
        let width = segment.width.x.max(0.0);
        let mut swell_x = segment.lift.x * LIFT + segment.nod_x.x - segment.press.x * PRESS_IN;
        let mut swell_y = segment.lift.x * LIFT + segment.nod_y.x - segment.press.x * PRESS_IN;
        if segment.key == self.head.key {
            swell_x += self.bulge.x;
            swell_y += self.bulge_y.x;
        }
        if segment.key == self.hint {
            swell_x += self.pull.x * PULL;
            swell_y += self.pull.x * PULL;
        }
        let size = segment.size();
        let sx = if segment.pop.is_none() { 1.0 + segment.stretch } else { 1.0 };
        let sy = 1.0 / sx.sqrt();
        let half = (((self.stem / 2.0).min(width / 2.0) + swell_y * 0.75) * size * sy).max(0.5);
        let long = ((width / 2.0 + swell_x * 1.5) * size * sx).max(half);
        let hw = long + (half - long) * segment.round();
        (self.bar_mid - self.height(segment), hw, half)
    }

    pub fn shapes_into(&self, out: &mut Vec<Shape>) {
        out.clear();
        let mut focus = None;
        for (at, segment) in self.segments.iter().enumerate() {
            let width = segment.width.x.max(0.0);
            if width < 0.5 {
                continue;
            }
            let cx = segment.x.x;
            let group = self.group(at) as u32;
            let (cy, hw, half) = self.capsule(segment);
            out.push(Shape { cx, cy, hw, hh: half, r: half, group, k: K });
            if let Some(pop) = &segment.pop {
                burst(out, cx, cy, pop.t, at);
            }
            if segment.key == self.head.key {
                focus = Some((cx, width, half, group));
            }
        }
        if !self.head.on {
            return;
        }
        let (hw, hh) = (self.head.w.x, self.head.h.x);
        let centre = self.head_centre();
        let r = HEAD_R.min(hh / 2.0).min(hw / 2.0);
        let head_group = focus.map_or(u32::MAX, |f| f.3);
        out.push(Shape { cx: centre.X, cy: centre.Y, hw: hw / 2.0, hh: hh / 2.0, r, group: head_group, k: K });
        let Some((cx, width, half, group)) = focus else {
            return;
        };
        let top = self.bar_mid - half;
        let gap = top - self.head.b.x;
        let (nx, nw) = self.neck(cx, width);
        if gap > 1.0 && nw > 4.0 {
            let cy = (top + self.head.b.x) / 2.0;
            out.push(Shape { cx: nx, cy, hw: nw / 2.0, hh: gap / 2.0 + 4.0, r: (nw / 2.0).min(8.0), group, k: NECK_BLEND });
        }
    }

    fn neck(&self, cx: f32, width: f32) -> (f32, f32) {
        let room = (width - 32.0).max(width * 0.30);
        let nw = NECK.min(self.head.w.x - 8.0).min(room);
        let slack = ((width - (nw + NECK_BLEND)) / 2.0).max(0.0);
        (self.head.x.x.clamp(cx - slack, cx + slack), nw)
    }

    fn later(&mut self, ms: f32, cue: Cue) {
        self.cues.push((self.clock + ms * TEMPO / 1000.0, cue));
    }

    fn swell(&mut self, px: f32) {
        self.bulge.to(px, 0.16, 0.8);
        self.bulge_y.to(px * 0.9, 0.22, 0.72);
        self.relax = Some(self.clock + 0.11 * TEMPO);
    }

    fn cue(&mut self, cue: Cue) {
        match cue {
            Cue::Grow => {
                self.head.h.to(self.head.size.Y, 0.44, 0.76);
                self.head.w.to(self.head.size.X, 0.54, 0.68);
            }
            Cue::Show => self.fade.to(1.0, 0.28, 1.0),
            Cue::Shrink => {
                self.head.w.to(SEED_W, 0.32, 0.96);
                self.head.h.to(SEED_H, 0.30, 0.96);
            }
            Cue::Lower => {
                let sunk = self.sunk();
                self.head.b.to(sunk, 0.28, 0.98);
            }
            Cue::Swell(px) => self.swell(px),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Frame {
    pub edge: Edge,
    pub depth: f32,
}

impl Frame {
    pub fn point(&self, p: Vector2) -> Vector2 {
        match self.edge {
            Edge::Bottom => p,
            Edge::Top => Vector2::new(p.X, self.depth - p.Y),
            Edge::Left => Vector2::new(self.depth - p.Y, p.X),
            Edge::Right => Vector2::new(p.Y, p.X),
        }
    }

    pub fn size(&self, s: Vector2) -> Vector2 {
        match self.edge {
            Edge::Top | Edge::Bottom => s,
            Edge::Left | Edge::Right => Vector2::new(s.Y, s.X),
        }
    }
}

fn rbox(x: f32, y: f32, s: &Shape) -> f32 {
    let qx = (x - s.cx).abs() - s.hw + s.r;
    let qy = (y - s.cy).abs() - s.hh + s.r;
    let inside = qx.max(qy).min(0.0);
    let outside = match (qx > 0.0, qy > 0.0) {
        (true, true) => (qx * qx + qy * qy).sqrt(),
        (true, false) => qx,
        (false, true) => qy,
        (false, false) => 0.0,
    };
    inside + outside - s.r
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn field_grouped(grouped: &[Shape], spans: &[(usize, usize)], x: f32, y: f32) -> f32 {
    let mut best = 1e4f32;
    for &(start, end) in spans {
        let first = &grouped[start];
        let mut d = rbox(x, y, first);
        for other in &grouped[start + 1..end] {
            d = smin(d, rbox(x, y, other), first.k.max(other.k));
        }
        best = best.min(d);
    }
    best
}

#[cfg(test)]
fn field(shapes: &[Shape], x: f32, y: f32) -> f32 {
    let mut best = 1e4f32;
    for (i, shape) in shapes.iter().enumerate() {
        if shapes[..i].iter().any(|prev| prev.group == shape.group) {
            continue;
        }
        let mut d = rbox(x, y, shape);
        for other in &shapes[i + 1..] {
            if other.group == shape.group {
                d = smin(d, rbox(x, y, other), shape.k.max(other.k));
            }
        }
        best = best.min(d);
    }
    best
}

const KAPPA: f32 = 0.552_284_8;
const BLOCK: usize = 8;

#[derive(Clone, Copy)]
struct Capsule {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    r: f32,
}

impl Capsule {
    fn from_shape(s: &Shape, frame: Frame, scale: f32) -> Option<Self> {
        if s.hw <= 0.0 || s.hh <= 0.0 {
            return None;
        }
        let p0 = frame.point(Vector2::new((s.cx - s.hw) * scale, (s.cy - s.hh) * scale));
        let p1 = frame.point(Vector2::new((s.cx + s.hw) * scale, (s.cy + s.hh) * scale));
        let (left, right) = (p0.X.min(p1.X), p0.X.max(p1.X));
        let (top, bottom) = (p0.Y.min(p1.Y), p0.Y.max(p1.Y));
        let r = (s.r.max(0.0).min(s.hw).min(s.hh) * scale).min((right - left) * 0.5).min((bottom - top) * 0.5);
        Some(Self { left, top, right, bottom, r })
    }

    #[cfg(test)]
    fn sample(self) -> Vec<Vector2> {
        const STEPS: usize = 16;
        let mut out = Vec::with_capacity(STEPS * 4 + 4);
        if self.r <= 1e-4 {
            out.push(Vector2::new(self.left, self.top));
            out.push(Vector2::new(self.right, self.top));
            out.push(Vector2::new(self.right, self.bottom));
            out.push(Vector2::new(self.left, self.bottom));
            return out;
        }
        let r = self.r;
        let corners = [
            (self.right - r, self.top + r, -PI * 0.5, 0.0),
            (self.right - r, self.bottom - r, 0.0, PI * 0.5),
            (self.left + r, self.bottom - r, PI * 0.5, PI),
            (self.left + r, self.top + r, PI, PI * 1.5),
        ];
        for (cx, cy, a0, a1) in corners {
            for step in 0..=STEPS {
                let a = a0 + (a1 - a0) * (step as f32 / STEPS as f32);
                out.push(Vector2::new(cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        out
    }
}

#[derive(Clone)]
pub(crate) enum Piece {
    Capsule(Shape),
    Loops(Vec<Vec<Vector2>>),
}

#[derive(Clone, Copy)]
struct EdgeNode {
    id: u32,
    pos: Vector2,
    links: [u32; 2],
}

#[derive(Default)]
struct Scratch {
    grouped: Vec<Shape>,
    spans: Vec<(usize, usize)>,
    nodes: Vec<EdgeNode>,
    buckets: Vec<u32>,
    order: Vec<u32>,
    seen: Vec<bool>,
}

impl Scratch {
    fn shrink(&mut self) {
        self.nodes = Vec::new();
        self.buckets = Vec::new();
        self.order = Vec::new();
        self.seen = Vec::new();
    }
}

fn edge_slot(buckets: &[u32], nodes: &[EdgeNode], id: u32) -> (usize, bool) {
    let mask = buckets.len() - 1;
    let mut slot = (id.wrapping_mul(0x9E37_79B1) as usize) & mask;
    loop {
        let entry = buckets[slot];
        if entry == u32::MAX {
            return (slot, false);
        }
        if nodes[entry as usize].id == id {
            return (slot, true);
        }
        slot = (slot + 1) & mask;
    }
}

fn intern_edge(nodes: &mut Vec<EdgeNode>, buckets: &mut Vec<u32>, id: u32, pos: Vector2) -> u32 {
    if (nodes.len() + 1) * 2 >= buckets.len() {
        let next = (buckets.len() * 2).max(1024);
        buckets.clear();
        buckets.resize(next, u32::MAX);
        for (idx, node) in nodes.iter().enumerate() {
            let (slot, _) = edge_slot(buckets, nodes, node.id);
            buckets[slot] = idx as u32;
        }
    }
    let (slot, hit) = edge_slot(buckets, nodes, id);
    if hit {
        return buckets[slot];
    }
    let idx = nodes.len() as u32;
    nodes.push(EdgeNode { id, pos, links: [u32::MAX; 2] });
    buckets[slot] = idx;
    idx
}

// Marching squares over the same smooth-union field the mock's shader draws, so the outline
// keeps the mock's blob-like rise; returns closed loops or analytic capsules in physical pixels.
#[derive(Default)]
pub struct Tracer {
    scale: f32,
    traced: Vec<(Vec<Shape>, Piece)>,
    scratch: Scratch,
}

impl Tracer {
    #[cfg(test)]
    pub fn trace(&mut self, shapes: &[Shape], scale: f32) -> Vec<Vec<Vector2>> {
        self.trace_pieces(shapes, scale);
        let flat = Frame { edge: Edge::Bottom, depth: 0.0 };
        let mut out = Vec::new();
        for piece in self.pieces() {
            match piece {
                Piece::Capsule(s) => {
                    if let Some(c) = Capsule::from_shape(s, flat, scale) {
                        out.push(c.sample());
                    }
                }
                Piece::Loops(loops) => out.extend(loops.iter().cloned()),
            }
        }
        out
    }

    pub(crate) fn trace_pieces(&mut self, shapes: &[Shape], scale: f32) -> bool {
        if scale != self.scale {
            self.traced.clear();
            self.scale = scale;
        }
        let grouped = clusters(shapes);
        let unchanged =
            grouped.len() == self.traced.len() && grouped.iter().zip(&self.traced).all(|(cluster, (known, _))| cluster == known);
        if unchanged {
            return false;
        }
        let mut next: Vec<(Vec<Shape>, Piece)> = Vec::with_capacity(grouped.len());
        let mut multi = false;
        for cluster in grouped {
            let piece = if cluster.len() == 1 {
                Piece::Capsule(cluster[0])
            } else {
                multi = true;
                match self.traced.iter().find(|(known, _)| *known == cluster) {
                    Some((_, piece)) => piece.clone(),
                    None => Piece::Loops(outline_fast(&cluster, scale, &mut self.scratch).into_iter().map(straighten).collect()),
                }
            };
            next.push((cluster, piece));
        }
        if !multi && self.scratch.buckets.capacity() > 16_384 {
            self.scratch.shrink();
        }
        self.traced = next;
        true
    }

    fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.traced.iter().map(|(_, piece)| piece)
    }
}

fn touching(a: &Shape, b: &Shape) -> bool {
    let reach = if a.group == b.group { a.k.max(b.k) + 4.0 } else { 2.0 };
    (a.cx - b.cx).abs() <= a.hw + b.hw + reach && (a.cy - b.cy).abs() <= a.hh + b.hh + reach
}

fn clusters(shapes: &[Shape]) -> Vec<Vec<Shape>> {
    let mut of: Vec<usize> = (0..shapes.len()).collect();
    for a in 0..shapes.len() {
        for b in 0..a {
            if !touching(&shapes[a], &shapes[b]) {
                continue;
            }
            let (from, to) = (of[a], of[b]);
            for slot in of.iter_mut().filter(|slot| **slot == from) {
                *slot = to;
            }
        }
    }
    let mut names: Vec<usize> = of.clone();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .map(|name| shapes.iter().zip(&of).filter(|(_, cluster)| **cluster == name).map(|(shape, _)| *shape).collect())
        .collect()
}

fn group_shapes(shapes: &[Shape], grouped: &mut Vec<Shape>, spans: &mut Vec<(usize, usize)>) {
    grouped.clear();
    spans.clear();
    grouped.extend_from_slice(shapes);
    grouped.sort_unstable_by_key(|s| s.group);
    let mut start = 0;
    while start < grouped.len() {
        let g = grouped[start].group;
        let mut end = start + 1;
        while end < grouped.len() && grouped[end].group == g {
            end += 1;
        }
        spans.push((start, end));
        start = end;
    }
}

fn outline_fast(shapes: &[Shape], scale: f32, scratch: &mut Scratch) -> Vec<Vec<Vector2>> {
    let pad = shapes.iter().map(|s| s.k).fold(K, f32::max) / 2.0 + 2.0;
    let left = shapes.iter().map(|s| s.cx - s.hw).fold(f32::MAX, f32::min) - pad;
    let right = shapes.iter().map(|s| s.cx + s.hw).fold(f32::MIN, f32::max) + pad;
    let top = shapes.iter().map(|s| s.cy - s.hh).fold(f32::MAX, f32::min) - pad;
    let bottom = shapes.iter().map(|s| s.cy + s.hh).fold(f32::MIN, f32::max) + pad;
    let cell = scale.max(1.0);
    let (x0, y0) = ((left * scale).floor(), (top * scale).floor());
    let w = ((right * scale - x0) / cell).ceil() as usize + 1;
    let h = ((bottom * scale - y0) / cell).ceil() as usize + 1;
    if w < 2 || h < 2 {
        return Vec::new();
    }

    group_shapes(shapes, &mut scratch.grouped, &mut scratch.spans);
    let none = u32::MAX;
    let init_buckets = ((w + h) * 4).next_power_of_two().clamp(256, 8192);
    let size = scratch.buckets.len().max(init_buckets);
    scratch.buckets.clear();
    scratch.buckets.resize(size, none);
    scratch.nodes.clear();

    let h_step = cell / scale;
    let grouped = &scratch.grouped;
    let spans = &scratch.spans;
    let nodes = &mut scratch.nodes;
    let buckets = &mut scratch.buckets;

    let cross = |ci: usize, cj: usize, dx: f32, dy: f32, v0: f32, v1: f32| -> Vector2 {
        let t = v0 / (v0 - v1);
        Vector2::new(x0 + (ci as f32 + t * dx) * cell, y0 + (cj as f32 + t * dy) * cell)
    };
    let mut link = |id_a: u32, pos_a: Vector2, id_b: u32, pos_b: Vector2| {
        let a = intern_edge(nodes, buckets, id_a, pos_a);
        let b = intern_edge(nodes, buckets, id_b, pos_b);
        for (from, to) in [(a, b), (b, a)] {
            let slot = &mut nodes[from as usize].links;
            if slot[0] == none {
                slot[0] = to;
            } else {
                slot[1] = to;
            }
        }
    };

    for j0 in (0..h - 1).step_by(BLOCK) {
        let j1 = (j0 + BLOCK).min(h - 1);
        let cy = (y0 + (j0 + j1) as f32 * 0.5 * cell) / scale;
        let dy_span = (j1 - j0) as f32 * h_step;
        for i0 in (0..w - 1).step_by(BLOCK) {
            let i1 = (i0 + BLOCK).min(w - 1);
            let cx = (x0 + (i0 + i1) as f32 * 0.5 * cell) / scale;
            let dx_span = (i1 - i0) as f32 * h_step;
            let bound = 0.5 * (dx_span * dx_span + dy_span * dy_span).sqrt() + 0.25 * h_step;
            if field_grouped(grouped, spans, cx, cy).abs() > bound {
                continue;
            }
            let bw = i1 - i0 + 1;
            let bh = j1 - j0 + 1;
            let mut vals = [0.0f32; (BLOCK + 1) * (BLOCK + 1)];
            for lj in 0..bh {
                let y = (y0 + (j0 + lj) as f32 * cell) / scale;
                for li in 0..bw {
                    vals[lj * 9 + li] = field_grouped(grouped, spans, (x0 + (i0 + li) as f32 * cell) / scale, y);
                }
            }
            for lj in 0..(bh - 1) {
                let j = j0 + lj;
                for li in 0..(bw - 1) {
                    let i = i0 + li;
                    let k = lj * 9 + li;
                    let (a, b, c, d) = (vals[k], vals[k + 1], vals[k + 10], vals[k + 9]);
                    let case = (((a < 0.0) as u8) << 3) | (((b < 0.0) as u8) << 2) | (((c < 0.0) as u8) << 1) | (d < 0.0) as u8;
                    if case == 0 || case == 15 {
                        continue;
                    }
                    let at = j * w + i;
                    let t_id = (at * 2) as u32;
                    let r_id = ((at + 1) * 2 + 1) as u32;
                    let bo_id = ((at + w) * 2) as u32;
                    let l_id = (at * 2 + 1) as u32;
                    let t_pos = || cross(i, j, 1.0, 0.0, a, b);
                    let r_pos = || cross(i + 1, j, 0.0, 1.0, b, c);
                    let bo_pos = || cross(i, j + 1, 1.0, 0.0, d, c);
                    let l_pos = || cross(i, j, 0.0, 1.0, a, d);
                    let centre = (a + b + c + d) < 0.0;
                    match case {
                        1 | 14 => link(l_id, l_pos(), bo_id, bo_pos()),
                        2 | 13 => link(bo_id, bo_pos(), r_id, r_pos()),
                        3 | 12 => link(l_id, l_pos(), r_id, r_pos()),
                        4 | 11 => link(t_id, t_pos(), r_id, r_pos()),
                        6 | 9 => link(t_id, t_pos(), bo_id, bo_pos()),
                        7 | 8 => link(t_id, t_pos(), l_id, l_pos()),
                        5 if centre => {
                            link(t_id, t_pos(), l_id, l_pos());
                            link(r_id, r_pos(), bo_id, bo_pos());
                        }
                        5 => {
                            link(t_id, t_pos(), r_id, r_pos());
                            link(l_id, l_pos(), bo_id, bo_pos());
                        }
                        10 if centre => {
                            link(t_id, t_pos(), r_id, r_pos());
                            link(l_id, l_pos(), bo_id, bo_pos());
                        }
                        10 => {
                            link(t_id, t_pos(), l_id, l_pos());
                            link(r_id, r_pos(), bo_id, bo_pos());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let mut loops = Vec::new();
    if !nodes.is_empty() {
        let order = &mut scratch.order;
        order.clear();
        order.extend(0..nodes.len() as u32);
        order.sort_unstable_by_key(|&idx| nodes[idx as usize].id);
        let seen = &mut scratch.seen;
        seen.clear();
        seen.resize(nodes.len(), false);
        for &start in order.iter() {
            let s_idx = start as usize;
            if seen[s_idx] || nodes[s_idx].links[0] == none {
                continue;
            }
            let mut points = Vec::new();
            let (mut previous, mut at) = (none, start);
            loop {
                let node = &nodes[at as usize];
                seen[at as usize] = true;
                points.push(node.pos);
                let [p, q] = node.links;
                let next = if p != previous { p } else { q };
                if next == none || seen[next as usize] {
                    break;
                }
                previous = at;
                at = next;
            }
            if points.len() > 2 {
                loops.push(points);
            }
        }
    }
    loops
}

#[cfg(test)]
fn outline(shapes: &[Shape], scale: f32) -> Vec<Vec<Vector2>> {
    let mut scratch = Scratch::default();
    outline_fast(shapes, scale, &mut scratch)
}

const STRAIGHT: f32 = 0.02;

fn straighten(points: Vec<Vector2>) -> Vec<Vector2> {
    let n = points.len();
    let mut kept = vec![points[0]];
    let mut cone: Option<(Vector2, f32, f32)> = None;
    let mut i = 1;
    while i <= n {
        let from = kept[kept.len() - 1];
        let p = points[i % n];
        let (dx, dy) = (p.X - from.X, p.Y - from.Y);
        let reach = (dx * dx + dy * dy).sqrt();
        if reach < STRAIGHT {
            i += 1;
            continue;
        }
        let (aim, low, high) = *cone.get_or_insert((Vector2::new(dx / reach, dy / reach), f32::MIN, f32::MAX));
        let angle = (aim.X * dy - aim.Y * dx).atan2(aim.X * dx + aim.Y * dy);
        if angle < low || angle > high {
            kept.push(points[i - 1]);
            cone = None;
            continue;
        }
        let slack = (STRAIGHT / reach).asin();
        cone = Some((aim, low.max(angle - slack), high.min(angle + slack)));
        i += 1;
    }
    kept
}

#[derive(Clone)]
enum Contour {
    Capsule(Capsule),
    RimBand(Capsule, f32),
    Polygon(Vec<Vector2>),
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Outline {
    contours: Vec<Contour>,
    fill: D2D1_FILL_MODE,
    geometry: ID2D1Geometry,
}

impl Outline {
    fn new(factory: &ID2D1Factory, contours: Vec<Contour>, fill: D2D1_FILL_MODE) -> Result<Self> {
        let geometry = build(factory, &contours, fill)?;
        Ok(Self { contours, fill, geometry })
    }
}

impl IGeometrySource2D_Impl for Outline_Impl {}

impl IGeometrySource2DInterop_Impl for Outline_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.geometry.clone())
    }

    fn TryGetGeometryUsingFactory(&self, factory: Ref<'_, ID2D1Factory>) -> Result<ID2D1Geometry> {
        build(factory.ok()?, &self.contours, self.fill)
    }
}

fn bezier(c1: Vector2, c2: Vector2, end: Vector2) -> D2D1_BEZIER_SEGMENT {
    D2D1_BEZIER_SEGMENT { point1: c1, point2: c2, point3: end }
}

fn build(factory: &ID2D1Factory, contours: &[Contour], fill: D2D1_FILL_MODE) -> Result<ID2D1Geometry> {
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.SetFillMode(fill);
        for contour in contours {
            match contour {
                Contour::Capsule(c) => {
                    if c.right <= c.left || c.bottom <= c.top {
                        continue;
                    }
                    let r = c.r;
                    if r <= 1e-4 {
                        sink.BeginFigure(Vector2::new(c.left, c.top), D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLines(&[Vector2::new(c.right, c.top), Vector2::new(c.right, c.bottom), Vector2::new(c.left, c.bottom)]);
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        continue;
                    }
                    let k = r * KAPPA;
                    let flat_x = c.right - r > c.left + r + 1e-4;
                    let flat_y = c.bottom - r > c.top + r + 1e-4;
                    sink.BeginFigure(Vector2::new(c.left + r, c.top), D2D1_FIGURE_BEGIN_FILLED);
                    if flat_x {
                        sink.AddLine(Vector2::new(c.right - r, c.top));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.right - r + k, c.top),
                        Vector2::new(c.right, c.top + r - k),
                        Vector2::new(c.right, c.top + r),
                    ));
                    if flat_y {
                        sink.AddLine(Vector2::new(c.right, c.bottom - r));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.right, c.bottom - r + k),
                        Vector2::new(c.right - r + k, c.bottom),
                        Vector2::new(c.right - r, c.bottom),
                    ));
                    if flat_x {
                        sink.AddLine(Vector2::new(c.left + r, c.bottom));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.left + r - k, c.bottom),
                        Vector2::new(c.left, c.bottom - r + k),
                        Vector2::new(c.left, c.bottom - r),
                    ));
                    if flat_y {
                        sink.AddLine(Vector2::new(c.left, c.top + r));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.left, c.top + r - k),
                        Vector2::new(c.left + r - k, c.top),
                        Vector2::new(c.left + r, c.top),
                    ));
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                Contour::RimBand(c, lip) => {
                    if c.right <= c.left || c.bottom <= c.top || *lip <= 0.0 {
                        continue;
                    }
                    let r = c.r;
                    if r <= 1e-4 {
                        sink.BeginFigure(Vector2::new(c.left, c.top), D2D1_FIGURE_BEGIN_FILLED);
                        sink.AddLines(&[
                            Vector2::new(c.right, c.top),
                            Vector2::new(c.right, c.top + lip),
                            Vector2::new(c.left, c.top + lip),
                        ]);
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        continue;
                    }
                    let k = r * KAPPA;
                    let flat_x = c.right - r > c.left + r + 1e-4;
                    sink.BeginFigure(Vector2::new(c.left, c.top + r), D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddBezier(&bezier(
                        Vector2::new(c.left, c.top + r - k),
                        Vector2::new(c.left + r - k, c.top),
                        Vector2::new(c.left + r, c.top),
                    ));
                    if flat_x {
                        sink.AddLine(Vector2::new(c.right - r, c.top));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.right - r + k, c.top),
                        Vector2::new(c.right, c.top + r - k),
                        Vector2::new(c.right, c.top + r),
                    ));
                    sink.AddLine(Vector2::new(c.right, c.top + r + lip));
                    sink.AddBezier(&bezier(
                        Vector2::new(c.right, c.top + r - k + lip),
                        Vector2::new(c.right - r + k, c.top + lip),
                        Vector2::new(c.right - r, c.top + lip),
                    ));
                    if flat_x {
                        sink.AddLine(Vector2::new(c.left + r, c.top + lip));
                    }
                    sink.AddBezier(&bezier(
                        Vector2::new(c.left + r - k, c.top + lip),
                        Vector2::new(c.left, c.top + r - k + lip),
                        Vector2::new(c.left, c.top + r + lip),
                    ));
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                Contour::Polygon(points) => {
                    if points.len() < 3 {
                        continue;
                    }
                    sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
                    sink.AddLines(&points[1..]);
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
            }
        }
        sink.Close()?;
        path.cast()
    }
}

fn top_edge(loops: &[Vec<Vector2>], lip: f32) -> Vec<Contour> {
    let mut bands = Vec::new();
    for (at, points) in loops.iter().enumerate() {
        let depth = if loops.len() <= 1 {
            0
        } else {
            loops.iter().enumerate().filter(|&(other, around)| other != at && contains(around, points[0])).count()
        };
        let mut outward = area(points).signum();
        if depth % 2 == 1 {
            outward = -outward;
        }
        let n = points.len();
        let up = |i: usize| (points[(i + 1) % n].X - points[i].X) * outward > 0.0;
        let Some(start) = (0..n).find(|&i| !up(i)) else {
            continue;
        };
        let mut run: Vec<Vector2> = Vec::new();
        for step in 1..=n {
            let i = (start + step) % n;
            if up(i) {
                if run.is_empty() {
                    run.push(points[i]);
                }
                run.push(points[(i + 1) % n]);
                continue;
            }
            if !run.is_empty() {
                bands.push(Contour::Polygon(band(std::mem::take(&mut run), lip)));
            }
        }
    }
    bands
}

fn band(mut run: Vec<Vector2>, lip: f32) -> Vec<Vector2> {
    if run[0].X > run[run.len() - 1].X {
        run.reverse();
    }
    let below: Vec<Vector2> = run.iter().rev().map(|p| Vector2::new(p.X, p.Y + lip)).collect();
    run.extend(below);
    run
}

fn area(points: &[Vector2]) -> f32 {
    let o = points[0];
    points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| (a.X - o.X) * (b.Y - o.Y) - (b.X - o.X) * (a.Y - o.Y)).sum()
}

fn contains(points: &[Vector2], p: Vector2) -> bool {
    let mut inside = false;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        if (a.Y > p.Y) != (b.Y > p.Y) && p.X < a.X + (p.Y - a.Y) / (b.Y - a.Y) * (b.X - a.X) {
            inside = !inside;
        }
    }
    inside
}

struct Shadow {
    host: ContainerVisual,
    fill: CompositionSpriteShape,
    clip: InsetClip,
}

impl Shadow {
    fn new(comp: &Compositor, blur: &Blur, path: &CompositionPathGeometry, strength: f32, scale: f32) -> Result<Self> {
        let fill = comp.CreateSpriteShapeWithGeometry(path)?;
        fill.SetFillBrush(&comp.CreateColorBrushWithColor(argb(255, 0, 0, 0))?)?;
        let shape = comp.CreateShapeVisual()?;
        shape.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        shape.Shapes()?.Append(&fill)?;
        let layer = comp.CreateLayerVisual()?;
        layer.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        layer.SetEffect(&blur.brush(SHADOW_SOFTNESS * scale)?)?;
        layer.SetOpacity(strength)?;
        layer.Children()?.InsertAtTop(&shape)?;
        let host = comp.CreateContainerVisual()?;
        let clip = comp.CreateInsetClip()?;
        host.SetClip(&clip)?;
        host.Children()?.InsertAtTop(&layer)?;
        Ok(Self { host, fill, clip })
    }

    fn place(&self, origin: Vector2, size: Vector2, drop: Vector2) -> Result<()> {
        self.host.SetOffset(Vector3::new(origin.X, origin.Y, 0.0))?;
        self.host.SetSize(size)?;
        self.fill.SetOffset(Vector2::new(drop.X - origin.X, drop.Y - origin.Y))
    }

    fn above(&self, edge: Edge, line: Vector2, origin: Vector2, size: Vector2) -> Result<()> {
        let (mut left, mut top, mut right, mut bottom) = (0.0, 0.0, 0.0, 0.0);
        match edge {
            Edge::Bottom => bottom = origin.Y + size.Y - line.Y,
            Edge::Top => top = line.Y - origin.Y,
            Edge::Left => left = line.X - origin.X,
            Edge::Right => right = origin.X + size.X - line.X,
        }
        self.clip.SetLeftInset(f32::max(left, 0.0))?;
        self.clip.SetTopInset(f32::max(top, 0.0))?;
        self.clip.SetRightInset(f32::max(right, 0.0))?;
        self.clip.SetBottomInset(f32::max(bottom, 0.0))
    }
}

struct Ring {
    shape: CompositionSpriteShape,
}

impl Ring {
    fn new(comp: &Compositor, path: &CompositionPathGeometry, tone: Color, width: f32, scale: f32) -> Result<Self> {
        let shape = comp.CreateSpriteShapeWithGeometry(path)?;
        shape.SetStrokeBrush(&comp.CreateColorBrushWithColor(tone)?)?;
        shape.SetStrokeThickness(2.0 * width * scale)?;
        Ok(Self { shape })
    }

    fn place(&self, origin: Vector2) -> Result<()> {
        self.shape.SetOffset(Vector2::new(-origin.X, -origin.Y))
    }
}

struct Material {
    fill: Color,
    lifted: Color,
    glaze: Color,
    rim: Color,
    ring: Color,
    hover: Color,
    shadow: f32,
}

impl Material {
    fn new(theme: Theme) -> Self {
        let fill = color(shade::marble(theme.bar));
        let white = |alpha: u8| argb(alpha, 255, 255, 255);
        if theme.light {
            return Self {
                fill,
                lifted: argb(LIGHT_CARD_ALPHA, fill.R, fill.G, fill.B),
                glaze: white(128),
                rim: white(230),
                ring: argb(18, 0, 0, 0),
                hover: argb(12, 0, 0, 0),
                shadow: SHADOW_ABOVE_BAR_LIGHT,
            };
        }
        Self {
            fill,
            lifted: argb(CARD_ALPHA, fill.R, fill.G, fill.B),
            glaze: white(33),
            rim: white(51),
            ring: white(13),
            hover: white(30),
            shadow: SHADOW_ABOVE_BAR,
        }
    }
}

type SheenKey = (Option<(f32, f32)>, Option<(f32, f32, f32)>, Vector2);

pub struct Shell {
    pub root: ContainerVisual,
    pub content: ContainerVisual,
    shadow: Shadow,
    path: CompositionPathGeometry,
    rim: CompositionPathGeometry,
    rim_shape: CompositionSpriteShape,
    backdrop: SpriteVisual,
    fill: CompositionLinearGradientBrush,
    base: SpriteVisual,
    glaze: SpriteVisual,
    hover: SpriteVisual,
    hover_brush: CompositionRadialGradientBrush,
    hover_on: Cell<bool>,
    hover_point: Cell<Option<Vector2>>,
    origin: Cell<Vector2>,
    has_geometry: Cell<bool>,
    root_visible: Cell<Option<bool>>,
    last_frame: Cell<Option<(Frame, f32)>>,
    last_bar: Cell<Option<(f32, Vector2)>>,
    last_sheen: Cell<Option<SheenKey>>,
    glaze_visible: Cell<bool>,
    glaze_masked: Cell<bool>,
    edge: ShapeVisual,
    ring: Ring,
    sheen: CompositionLinearGradientBrush,
    sheen_masked: CompositionMaskBrush,
    sheen_cutout: CompositionRadialGradientBrush,
    sheen_cutout_stops: Vec<(CompositionColorGradientStop, f32)>,
    light: bool,
    wash: ContainerVisual,
    washes: RefCell<Vec<Wash>>,
    tracer: RefCell<Tracer>,
    motion: Rc<Motion>,
    comp: Compositor,
    factory: ID2D1Factory,
}

struct Wash {
    tint: SpriteVisual,
    brush: CompositionLinearGradientBrush,
    stops: Vec<(CompositionColorGradientStop, f32)>,
    visible: bool,
    corner: Vector2,
    extent: Vector2,
    aim_from: Vector2,
    aim_to: Vector2,
    stop_colors: Vec<Color>,
    glow: SpriteVisual,
    glow_brush: CompositionRadialGradientBrush,
    glow_stops: Vec<(CompositionColorGradientStop, f32)>,
    glow_visible: bool,
    glow_corner: Vector2,
    glow_extent: Vector2,
    glow_center: Vector2,
    glow_radius: Vector2,
    glow_colors: Vec<Color>,
}

impl Wash {
    fn new(comp: &Compositor, wash: &ContainerVisual) -> Result<Self> {
        let clear = argb(0, 0, 0, 0);
        let glow_brush = comp.CreateRadialGradientBrush()?;
        glow_brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        for (offset, _) in GLOW {
            glow_brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(offset, clear)?)?;
        }
        let glow = comp.CreateSpriteVisual()?;
        glow.SetBrush(&glow_brush)?;
        glow.SetIsVisible(false)?;
        wash.Children()?.InsertAtTop(&glow)?;
        let glow_stops: Vec<_> = gradient_stops(&glow_brush.cast()?)?.into_iter().zip(GLOW.map(|(_, weight)| weight)).collect();
        let brush = linear(comp, &TINT_RAMP.map(|(offset, _)| (offset, clear)))?;
        let tint = comp.CreateSpriteVisual()?;
        tint.SetBrush(&brush)?;
        tint.SetIsVisible(false)?;
        wash.Children()?.InsertAtTop(&tint)?;
        let stops: Vec<_> = gradient_stops(&brush.cast()?)?.into_iter().zip(TINT_RAMP.map(|(_, weight)| weight)).collect();
        Ok(Self {
            tint,
            brush,
            stop_colors: vec![clear; stops.len()],
            stops,
            visible: false,
            corner: Vector2::new(0.0, 0.0),
            extent: Vector2::new(0.0, 0.0),
            aim_from: Vector2::new(0.0, 0.0),
            aim_to: Vector2::new(0.0, 0.0),
            glow,
            glow_brush,
            glow_colors: vec![clear; glow_stops.len()],
            glow_stops,
            glow_visible: false,
            glow_corner: Vector2::new(0.0, 0.0),
            glow_extent: Vector2::new(0.0, 0.0),
            glow_center: Vector2::new(0.0, 0.0),
            glow_radius: Vector2::new(0.0, 0.0),
        })
    }

    fn hide(&mut self) -> Result<()> {
        if self.visible {
            self.tint.SetIsVisible(false)?;
            self.visible = false;
        }
        if self.glow_visible {
            self.glow.SetIsVisible(false)?;
            self.glow_visible = false;
        }
        Ok(())
    }
}

impl Shell {
    pub fn new(comp: &Compositor, shared: &Shared, scale: f32, theme: Theme) -> Result<Self> {
        let look = Material::new(theme);
        let root = comp.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        let body = comp.CreateContainerVisual()?;
        body.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        let path = comp.CreatePathGeometry()?;
        body.SetClip(&comp.CreateGeometricClipWithGeometry(&path)?)?;
        let shadow = Shadow::new(comp, &shared.blur, &path, look.shadow, scale)?;
        root.Children()?.InsertAtTop(&shadow.host)?;
        root.Children()?.InsertAtTop(&body)?;

        let clear = |tone: Color| argb(0, tone.R, tone.G, tone.B);
        let backdrop = comp.CreateSpriteVisual()?;
        backdrop.SetBrush(&comp.CreateHostBackdropBrush()?)?;
        body.Children()?.InsertAtTop(&backdrop)?;
        let fill_stops = SEAM_RAMP.map(|(offset, weight)| {
            let a = (look.lifted.A as f32 + (look.fill.A as f32 - look.lifted.A as f32) * weight).round() as u8;
            (offset, argb(a, look.fill.R, look.fill.G, look.fill.B))
        });
        let fill = linear(comp, &fill_stops)?;
        let base = comp.CreateSpriteVisual()?;
        base.SetBrush(&fill)?;
        body.Children()?.InsertAtTop(&base)?;
        let wash = comp.CreateContainerVisual()?;
        wash.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        body.Children()?.InsertAtTop(&wash)?;
        let sheen = linear(comp, &[(0.0, clear(look.glaze)), (SHEEN_LEAD / (1.0 + SHEEN_LEAD), look.glaze), (1.0, clear(look.glaze))])?;
        let sheen_cutout = comp.CreateRadialGradientBrush()?;
        sheen_cutout.SetMappingMode(CompositionMappingMode::Absolute)?;
        let solid = argb(255, 255, 255, 255);
        for (offset, _) in SHEEN_CUTOUT {
            sheen_cutout.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(offset, solid)?)?;
        }
        let sheen_cutout_stops = gradient_stops(&sheen_cutout.cast()?)?.into_iter().zip(SHEEN_CUTOUT.map(|(_, cut)| cut)).collect();
        let sheen_masked = comp.CreateMaskBrush()?;
        sheen_masked.SetSource(&sheen)?;
        sheen_masked.SetMask(&sheen_cutout)?;
        let glaze = comp.CreateSpriteVisual()?;
        glaze.SetBrush(&sheen)?;
        body.Children()?.InsertAtTop(&glaze)?;

        let hover_brush = comp.CreateRadialGradientBrush()?;
        hover_brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        hover_brush.SetEllipseRadius(Vector2::new(HOVER_RADIUS * scale, HOVER_RADIUS * scale))?;
        hover_brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, look.hover)?)?;
        hover_brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, clear(look.hover))?)?;
        let hover = comp.CreateSpriteVisual()?;
        hover.SetBrush(&hover_brush)?;
        hover.SetOpacity(0.0)?;
        body.Children()?.InsertAtTop(&hover)?;

        let rim = comp.CreatePathGeometry()?;
        let rim_shape = comp.CreateSpriteShapeWithGeometry(&rim)?;
        rim_shape.SetFillBrush(&comp.CreateColorBrushWithColor(look.rim)?)?;
        let ring = Ring::new(comp, &path, look.ring, 1.0, scale)?;
        let edge = comp.CreateShapeVisual()?;
        edge.Shapes()?.Append(&ring.shape)?;
        edge.Shapes()?.Append(&rim_shape)?;
        body.Children()?.InsertAtTop(&edge)?;

        let content = comp.CreateContainerVisual()?;
        content.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        body.Children()?.InsertAtTop(&content)?;

        let factory = shared.d2d.clone();
        let washes = RefCell::new(Vec::new());
        let motion = shared.motion.clone();
        let comp = comp.clone();
        Ok(Self {
            root,
            content,
            shadow,
            path,
            rim,
            rim_shape,
            backdrop,
            fill,
            base,
            glaze,
            hover,
            hover_brush,
            hover_on: Cell::new(false),
            hover_point: Cell::new(None),
            origin: Cell::new(Vector2::new(0.0, 0.0)),
            has_geometry: Cell::new(false),
            root_visible: Cell::new(None),
            last_frame: Cell::new(None),
            last_bar: Cell::new(None),
            last_sheen: Cell::new(None),
            glaze_visible: Cell::new(true),
            glaze_masked: Cell::new(false),
            edge,
            ring,
            sheen,
            sheen_masked,
            sheen_cutout,
            sheen_cutout_stops,
            light: theme.light,
            wash,
            washes,
            tracer: RefCell::new(Tracer::default()),
            motion,
            comp,
            factory,
        })
    }

    pub fn hover(&self, point: Option<Vector2>) -> Result<()> {
        let Some(point) = point else {
            if self.hover_on.replace(false) {
                self.motion.fade(&self.hover.cast()?, 0.0, 160, 0)?;
            }
            return Ok(());
        };
        self.hover_point.set(Some(point));
        self.hover_brush.SetEllipseCenter(hover_center(point, self.origin.get()))?;
        if !self.hover_on.replace(true) {
            self.motion.fade(&self.hover.cast()?, 1.0, 120, 0)?;
        }
        Ok(())
    }

    pub fn conceal(&self) -> Result<()> {
        self.root_visible.set(Some(false));
        self.has_geometry.set(false);
        self.root.SetIsVisible(false)
    }

    pub fn paint(&self, shapes: &[Shape], bar: f32, sheen: Option<(f32, f32)>, tints: &[Tinted], frame: Frame, scale: f32) -> Result<()> {
        let mut tracer = self.tracer.borrow_mut();
        let traced_changed = tracer.trace_pieces(shapes, scale);
        let geometry_changed = traced_changed || self.last_frame.get() != Some((frame, scale)) || !self.has_geometry.get();

        if geometry_changed {
            let mut body_contours = Vec::new();
            let mut rim_contours = Vec::new();
            let mut poly_loops = Vec::new();
            let mut low = Vector2::new(f32::MAX, f32::MAX);
            let mut high = Vector2::new(f32::MIN, f32::MIN);
            let mut has_any = false;
            for piece in tracer.pieces() {
                match piece {
                    Piece::Capsule(s) => {
                        let Some(c) = Capsule::from_shape(s, frame, scale) else {
                            continue;
                        };
                        has_any = true;
                        low = Vector2::new(low.X.min(c.left), low.Y.min(c.top));
                        high = Vector2::new(high.X.max(c.right), high.Y.max(c.bottom));
                        body_contours.push(Contour::Capsule(c));
                        rim_contours.push(Contour::RimBand(c, scale));
                    }
                    Piece::Loops(loops) => {
                        poly_loops.clear();
                        for pts in loops {
                            let mapped: Vec<Vector2> = pts.iter().map(|p| frame.point(*p)).collect();
                            for &p in &mapped {
                                has_any = true;
                                low = Vector2::new(low.X.min(p.X), low.Y.min(p.Y));
                                high = Vector2::new(high.X.max(p.X), high.Y.max(p.Y));
                            }
                            poly_loops.push(mapped);
                        }
                        rim_contours.extend(top_edge(&poly_loops, scale));
                        for mapped in poly_loops.drain(..) {
                            body_contours.push(Contour::Polygon(mapped));
                        }
                    }
                }
            }
            if !has_any {
                self.has_geometry.set(false);
                if self.root_visible.replace(Some(false)) != Some(false) {
                    self.root.SetIsVisible(false)?;
                }
                return Ok(());
            }
            if self.root_visible.replace(Some(true)) != Some(true) {
                self.root.SetIsVisible(true)?;
            }
            let low = Vector2::new(low.X.floor() - 2.0, low.Y.floor() - 2.0);
            let size = Vector2::new(high.X.ceil() + 2.0 - low.X, high.Y.ceil() + 2.0 - low.Y);
            let rim: IGeometrySource2D = Outline::new(&self.factory, rim_contours, D2D1_FILL_MODE_WINDING)?.into();
            self.rim.SetPath(&CompositionPath::Create(&rim)?)?;
            let source: IGeometrySource2D = Outline::new(&self.factory, body_contours, D2D1_FILL_MODE_ALTERNATE)?.into();
            self.path.SetPath(&CompositionPath::Create(&source)?)?;
            self.origin.set(low);
            self.last_frame.set(Some((frame, scale)));
            self.has_geometry.set(true);
            for layer in [&self.backdrop, &self.base, &self.glaze, &self.hover] {
                layer.SetOffset(Vector3::new(low.X, low.Y, 0.0))?;
                layer.SetSize(size)?;
            }
            if let Some(point) = self.hover_point.get() {
                self.hover_brush.SetEllipseCenter(hover_center(point, low))?;
            }
            let room = (SHADOW_ROOM * scale).ceil();
            let origin = Vector2::new(low.X - room, low.Y - room);
            let reach = Vector2::new(size.X + room * 2.0, size.Y + room * 2.0);
            let base = frame.point(Vector2::new(0.0, 0.0));
            let fall = frame.point(Vector2::new(0.0, SHADOW_DROP * scale));
            let drop = Vector2::new(fall.X - base.X, fall.Y - base.Y);
            self.shadow.place(origin, reach, drop)?;
            let line = frame.point(Vector2::new(0.0, (bar - SHADOW_LINE) * scale));
            self.shadow.above(frame.edge, line, origin, reach)?;
            self.edge.SetOffset(Vector3::new(low.X, low.Y, 0.0))?;
            self.edge.SetSize(size)?;
            self.ring.place(low)?;
            self.rim_shape.SetOffset(Vector2::new(-low.X, -low.Y))?;
        }
        drop(tracer);

        let low = self.origin.get();
        let window = |u: f32, v: f32| frame.point(Vector2::new(u * scale, v * scale));
        let from = |at: Vector2, u: f32, v: f32| {
            let p = window(u, v);
            Vector2::new(p.X - at.X, p.Y - at.Y)
        };
        if self.last_bar.get() != Some((bar, low)) {
            aim(&self.fill, from(low, 0.0, bar - CARD_SEAM), from(low, 0.0, bar))?;
            self.last_bar.set(Some((bar, low)));
        }
        let neck_shape = shapes.iter().find(|s| s.k == NECK_BLEND);
        let neck_open = neck_shape.map_or(0.0, |n| (((n.hh - 4.0) * 2.0).max(0.0) / 10.0).clamp(0.0, 1.0));
        let neck_key = neck_shape.filter(|_| neck_open > 0.01).map(|n| (n.cx, n.hw, neck_open));
        if self.glaze_visible.replace(sheen.is_some()) != sheen.is_some() {
            self.glaze.SetIsVisible(sheen.is_some())?;
        }
        let sheen_key = (sheen, neck_key, low);
        if self.last_sheen.get() != Some(sheen_key) {
            self.last_sheen.set(Some(sheen_key));
            if let Some((start, end)) = sheen {
                aim(&self.sheen, from(low, 0.0, start - (end - start) * SHEEN_LEAD), from(low, 0.0, end))?;
                if let Some((ncx, nhw, open)) = neck_key {
                    let centre = window(ncx, start);
                    let rx = nhw + NECK_BLEND * 0.9;
                    let ry = (end - start) * 1.25;
                    let rim = window(ncx + rx, start + ry);
                    let radius = Vector2::new((rim.X - centre.X).abs(), (rim.Y - centre.Y).abs());
                    self.sheen_cutout.SetEllipseCenter(Vector2::new(centre.X - low.X, centre.Y - low.Y))?;
                    self.sheen_cutout.SetEllipseRadius(radius)?;
                    for (stop, cut) in &self.sheen_cutout_stops {
                        let a = ((1.0 - open * cut).clamp(0.0, 1.0) * 255.0).round() as u8;
                        stop.SetColor(argb(a, 255, 255, 255))?;
                    }
                    if !self.glaze_masked.replace(true) {
                        self.glaze.SetBrush(&self.sheen_masked)?;
                    }
                } else if self.glaze_masked.replace(false) {
                    self.glaze.SetBrush(&self.sheen)?;
                }
            }
        }
        let mut washes = self.washes.borrow_mut();
        while washes.len() < tints.len() {
            washes.push(Wash::new(&self.comp, &self.wash)?);
        }
        for (at, wash) in washes.iter_mut().enumerate() {
            let Some(tint) = tints.get(at) else {
                wash.hide()?;
                continue;
            };
            let Tinted { cx: tx, low, high, ink: (ink, amount), neck, .. } = *tint;
            if amount <= 0.0 {
                wash.hide()?;
                continue;
            }
            if high <= low {
                wash.hide()?;
                continue;
            }
            let (top, bottom) = tint.rows(bar);
            let a = window(low, top);
            let b = window(high, bottom);
            let corner = Vector2::new(a.X.min(b.X).floor(), a.Y.min(b.Y).floor());
            let extent = Vector2::new(a.X.max(b.X).ceil() - corner.X, a.Y.max(b.Y).ceil() - corner.Y);
            if !wash.visible {
                wash.tint.SetIsVisible(true)?;
                wash.visible = true;
            }
            if wash.corner != corner {
                wash.tint.SetOffset(Vector3::new(corner.X, corner.Y, 0.0))?;
                wash.corner = corner;
            }
            if wash.extent != extent {
                wash.tint.SetSize(extent)?;
                wash.extent = extent;
            }
            let aim_from = from(corner, tx, bar + TINT_TOP);
            let aim_to = from(corner, tx, bar + TINT_FULL);
            if wash.aim_from != aim_from {
                wash.brush.SetStartPoint(aim_from)?;
                wash.aim_from = aim_from;
            }
            if wash.aim_to != aim_to {
                wash.brush.SetEndPoint(aim_to)?;
                wash.aim_to = aim_to;
            }
            let Some(nx) = neck else {
                let c = color(Rgba(ink.0, ink.1, ink.2, amount));
                for (i, (stop, _)) in wash.stops.iter().enumerate() {
                    if wash.stop_colors[i] != c {
                        stop.SetColor(c)?;
                        wash.stop_colors[i] = c;
                    }
                }
                if wash.glow_visible {
                    wash.glow.SetIsVisible(false)?;
                    wash.glow_visible = false;
                }
                continue;
            };
            for (i, (stop, weight)) in wash.stops.iter().enumerate() {
                let tone = neck_ink(ink, (1.0 - weight) * 0.85, self.light);
                let c = color(Rgba(tone.0, tone.1, tone.2, amount * weight));
                if wash.stop_colors[i] != c {
                    stop.SetColor(c)?;
                    wash.stop_colors[i] = c;
                }
            }
            if neck_open <= 0.01 {
                if wash.glow_visible {
                    wash.glow.SetIsVisible(false)?;
                    wash.glow_visible = false;
                }
                continue;
            }
            let a = window(nx - GLOW_REACH, bar - GLOW_RISE);
            let b = window(nx + GLOW_REACH, bar + GLOW_BASE);
            let corner = Vector2::new(a.X.min(b.X).floor(), a.Y.min(b.Y).floor());
            let extent = Vector2::new(a.X.max(b.X).ceil() - corner.X, a.Y.max(b.Y).ceil() - corner.Y);
            let centre = window(nx, bar);
            let rim = window(nx + GLOW_REACH, bar + GLOW_RISE);
            let radius = Vector2::new((rim.X - centre.X).abs(), (rim.Y - centre.Y).abs());
            let center = Vector2::new(centre.X - corner.X, centre.Y - corner.Y);
            if !wash.glow_visible {
                wash.glow.SetIsVisible(true)?;
                wash.glow_visible = true;
            }
            if wash.glow_corner != corner {
                wash.glow.SetOffset(Vector3::new(corner.X, corner.Y, 0.0))?;
                wash.glow_corner = corner;
            }
            if wash.glow_extent != extent {
                wash.glow.SetSize(extent)?;
                wash.glow_extent = extent;
            }
            if wash.glow_center != center {
                wash.glow_brush.SetEllipseCenter(center)?;
                wash.glow_center = center;
            }
            if wash.glow_radius != radius {
                wash.glow_brush.SetEllipseRadius(radius)?;
                wash.glow_radius = radius;
            }
            let peak = if self.light { GLOW_PEAK * GLOW_LIGHT_SCALE } else { GLOW_PEAK };
            let glow_tone = neck_ink(ink, 0.9, self.light);
            for (i, (stop, weight)) in wash.glow_stops.iter().enumerate() {
                let c = color(Rgba(glow_tone.0, glow_tone.1, glow_tone.2, amount * neck_open * peak * weight));
                if wash.glow_colors[i] != c {
                    stop.SetColor(c)?;
                    wash.glow_colors[i] = c;
                }
            }
        }
        Ok(())
    }
}

fn linear(comp: &Compositor, stops: &[(f32, Color)]) -> Result<CompositionLinearGradientBrush> {
    let brush = comp.CreateLinearGradientBrush()?;
    brush.SetMappingMode(CompositionMappingMode::Absolute)?;
    for (offset, c) in stops {
        brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(*offset, *c)?)?;
    }
    Ok(brush)
}

fn aim(brush: &CompositionLinearGradientBrush, from: Vector2, to: Vector2) -> Result<()> {
    brush.SetStartPoint(from)?;
    brush.SetEndPoint(to)
}

fn gradient_stops(brush: &CompositionGradientBrush) -> Result<Vec<CompositionColorGradientStop>> {
    let list = brush.ColorStops()?;
    (0..list.Size()?).map(|i| list.GetAt(i)).collect()
}

fn hover_center(point: Vector2, low: Vector2) -> Vector2 {
    Vector2::new(point.X - low.X, point.Y - low.Y)
}

fn neck_ink(ink: Rgba, shift: f32, light: bool) -> Rgba {
    if light || shift <= 0.0 {
        return ink;
    }
    let floor = ink.0.min(ink.1).min(ink.2) * 0.85;
    let span = (1.0 - floor).max(1e-4);
    let mut pure = Rgba((ink.0 - floor) / span, (ink.1 - floor) / span, (ink.2 - floor) / span, ink.3);
    // Warm light yellow toward amber-gold as it fades into dark/accent glass, avoiding olive-gray mud.
    if ink.0 > 0.8 && ink.1 > 0.7 && ink.2 < 0.5 {
        pure = Rgba(pure.0, pure.1 * 0.78, pure.2 * 0.35, ink.3);
    }
    let mix = |a: f32, b: f32| a + (b - a) * shift;
    Rgba(mix(ink.0, pure.0), mix(ink.1, pure.1), mix(ink.2, pure.2), ink.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(shapes: &[Shape], scale: f32) -> Vec<Vec<Vector2>> {
        Tracer::default().trace(shapes, scale)
    }

    const STEP: f32 = 1.0 / 120.0;
    const CARD: Vector2 = Vector2 { X: 376.0, Y: 156.0 };
    const BAR_TOP: f32 = 184.0;

    fn morph() -> Morph {
        let mut morph = Morph::new(32.0);
        morph.bar(BAR_TOP, BAR_TOP + 24.0);
        morph.fit(&row(&[("a", 200.0, 120.0)]));
        morph
    }

    #[test]
    fn after_an_update_the_marbles_spring_in_from_nothing() {
        let mut morph = Morph::new(32.0);
        morph.bar(BAR_TOP, BAR_TOP + 24.0);
        morph.spring_in();
        morph.fit(&row(&[("a", 200.0, 120.0)]));
        assert_eq!(morph.segments[0].width.x, 0.0);
        assert_eq!(morph.segments[0].width.target(), 120.0);
        for _ in 0..240 {
            morph.step(STEP);
        }
        assert!((morph.segments[0].width.x - 120.0).abs() < 0.5);
    }

    #[test]
    fn leaving_shrinks_every_marble_and_ignores_new_seats() {
        let mut morph = morph();
        morph.leave(true);
        assert!(morph.segments.iter().all(|segment| segment.gone && segment.width.target() == 0.0));
        morph.fit(&row(&[("a", 200.0, 120.0)]));
        assert!(morph.segments.iter().all(|segment| segment.gone));
        morph.leave(false);
        morph.fit(&row(&[("a", 200.0, 120.0)]));
        assert!(morph.segments.iter().any(|segment| !segment.gone && segment.width.target() == 120.0));
    }

    #[test]
    fn in_economy_mode_an_updating_marble_shows_whole_at_once_and_eases_back_to_half_after() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 400.0, 120.0)]));
        morph.sleep(true, false);
        assert!((morph.veil("a") - ASLEEP_INK).abs() < 0.01);
        assert!(morph.rouse("a", true));
        assert_eq!(morph.veil("a"), 1.0, "no fade: the updating marble is whole on the next frame");
        assert!((morph.veil("b") - ASLEEP_INK).abs() < 0.01, "the others stay at half");
        assert!(!morph.rouse("a", true), "asking again changes nothing");
        assert!(morph.rouse("a", false));
        morph.step(STEP);
        assert!(morph.veil("a") > ASLEEP_INK + 0.1, "it eases back rather than snapping");
        settle(&mut morph);
        assert!((morph.veil("a") - ASLEEP_INK).abs() < 0.01, "back at half once the update ends");
        morph.sleep(false, false);
        assert_eq!(morph.veil("a"), 1.0);
    }

    #[test]
    fn a_marble_pulled_off_the_dock_hangs_from_the_pointer_and_shrinks_until_brought_back() {
        let mut morph = morph();
        let mid = BAR_TOP + 24.0;
        morph.lift(Some("a"));
        morph.hang(120.0, true);
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert_eq!(shape.cy, mid - 120.0, "it hangs where the pointer holds it");
        assert!(shape.hw < 60.0, "it shrinks while it is off: {}", shape.hw);
        assert!((morph.veil("a") - OUT_INK).abs() < 0.01, "its text dims");
        morph.hang(5000.0, true);
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert!(shape.cy - shape.hh >= 0.0, "it never leaves the stage: {}", shape.cy);
        morph.hang(10.0, false);
        settle(&mut morph);
        assert_eq!(morph.shapes()[0].cy, mid - 10.0);
        assert_eq!(morph.veil("a"), 1.0, "back over the dock it is whole again");
        morph.lift(None);
        settle(&mut morph);
        assert_eq!(morph.shapes()[0].cy, mid, "let go, it drops back onto the taskbar");
    }

    #[test]
    fn a_marble_let_go_off_the_dock_pops_where_it_hangs_and_is_gone() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 400.0, 100.0)]));
        settle(&mut morph);
        morph.lift(Some("a"));
        morph.hang(120.0, true);
        settle(&mut morph);
        morph.lift(None);
        morph.poof("a");
        morph.fit(&row(&[("b", 300.0, 100.0)]));
        let mut peak: f32 = 0.0;
        let mut ink: f32 = 1.0;
        let popping = |morph: &Morph| morph.shapes().into_iter().find(|shape| shape.cy < BAR_TOP);
        let mut last = popping(&morph).expect("the marble that was let go");
        while morph.segment("a").is_some() {
            assert_eq!(morph.cy("a"), BAR_TOP + 24.0 - 120.0, "it pops where it was let go");
            peak = peak.max(morph.size("a"));
            ink = ink.min(morph.veil("a"));
            last = popping(&morph).unwrap_or(last);
            morph.step(STEP);
        }
        assert!(peak > OUT_SIZE + 0.1, "it swells before it pops: {peak}");
        assert!(ink < 0.05, "its text fades out: {ink}");
        assert!(last.hw - last.hh < 1.0, "it rounds into a dot as it goes: {last:?}");
        settle(&mut morph);
        assert_eq!(morph.segments.len(), 1);
        morph.fit(&row(&[("b", 300.0, 100.0), ("a", 450.0, 120.0)]));
        assert_eq!(morph.size("a"), 1.0, "shown again it comes back whole");
    }

    #[test]
    fn a_popped_marble_bursts_into_dots_that_fly_out_and_are_gone() {
        let mut morph = morph();
        morph.lift(Some("a"));
        morph.hang(120.0, true);
        settle(&mut morph);
        morph.lift(None);
        morph.poof("a");
        morph.fit(&[]);
        let ball = morph.shapes()[0];
        let (mut most, mut widest): (usize, f32) = (0, 0.0);
        while morph.segment("a").is_some() {
            let dots: Vec<Shape> = morph.shapes().into_iter().skip(1).collect();
            most = most.max(dots.len());
            for dot in dots {
                assert_ne!(dot.group, ball.group, "a dot never melts into the marble");
                widest = widest.max((dot.cx - ball.cx).hypot(dot.cy - ball.cy));
            }
            morph.step(STEP);
        }
        assert_eq!(most, BURST, "every dot flies");
        assert!(widest > BURST_FROM + BURST_REACH * 0.8, "the dots fly well clear of the marble: {widest}");
        assert!(morph.shapes().is_empty(), "nothing is left once the burst is over");
    }

    fn row(list: &[(&str, f32, f32)]) -> Vec<(String, f32, f32)> {
        list.iter().map(|(key, x, width)| (key.to_string(), *x, *width)).collect()
    }

    fn settle(morph: &mut Morph) {
        let mut elapsed = 0.0;
        while morph.moving() {
            morph.step(STEP);
            elapsed += STEP;
            assert!(elapsed < 5.0, "the island never came to rest");
        }
    }

    fn edge_distance(shape: &Shape, x: f32, y: f32) -> f32 {
        let qx = (x - shape.cx).abs() - shape.hw + shape.r;
        let qy = (y - shape.cy).abs() - shape.hh + shape.r;
        qx.max(qy).min(0.0) + qx.max(0.0).hypot(qy.max(0.0)) - shape.r
    }

    #[test]
    fn a_spring_lands_exactly_on_its_target() {
        let mut spring = Spring::new(0.0, 0.46, 0.8);
        spring.to(100.0, 0.46, 0.8);
        let mut elapsed = 0.0;
        while spring.moving() {
            spring.step(STEP);
            elapsed += STEP;
            assert!(elapsed < 3.0, "the spring never settled");
        }
        assert_eq!(spring.x, 100.0);
    }

    #[test]
    fn the_card_overshoots_its_width_like_the_mock() {
        let mut spring = Spring::new(SEED_W, 0.52, 0.74);
        spring.to(CARD.X, 0.52, 0.74);
        let mut peak: f32 = 0.0;
        while spring.moving() {
            spring.step(STEP);
            peak = peak.max(spring.x);
        }
        assert!(peak > CARD.X + 1.0, "peak {peak}");
    }

    #[test]
    fn the_card_rises_out_of_the_island_and_sinks_back() {
        let mut morph = morph();
        morph.rise(CARD);
        assert!(morph.head.on);
        settle(&mut morph);
        assert_eq!(morph.head.w.x, CARD.X);
        assert_eq!(morph.head.h.x, CARD.Y);
        assert_eq!(morph.head.b.x, BAR_TOP - RISE_GAP);
        assert_eq!(morph.fade.x, 1.0);
        assert_eq!(morph.shapes().len(), 3);

        morph.sink();
        settle(&mut morph);
        assert!(!morph.head.on);
        assert_eq!(morph.fade.x, 0.0);
        assert_eq!(morph.bulge.x, 0.0);
        assert_eq!(morph.shapes().len(), 1);
    }

    #[test]
    fn an_answered_card_dims_in_place_then_rises_into_its_result() {
        let mut morph = morph();
        morph.rise(CARD);
        settle(&mut morph);
        morph.dim();
        settle(&mut morph);
        assert_eq!(morph.fade.x, 0.0);
        assert!(morph.head.on, "the glass stays up while the text swaps");
        assert_eq!(morph.head.w.x, CARD.X);
        let result = Vector2::new(220.0, 64.0);
        morph.rise(result);
        settle(&mut morph);
        assert_eq!((morph.head.w.x, morph.head.h.x, morph.fade.x), (result.X, result.Y, 1.0));
    }

    #[test]
    fn rising_again_during_a_sink_reuses_the_head() {
        let mut morph = morph();
        morph.rise(CARD);
        settle(&mut morph);
        morph.sink();
        for _ in 0..12 {
            morph.step(STEP);
        }
        morph.rise(CARD);
        assert!(morph.head.on);
        settle(&mut morph);
        assert_eq!(morph.head.w.x, CARD.X);
        assert_eq!(morph.fade.x, 1.0);
    }

    #[test]
    fn the_head_stays_inside_the_lane_but_the_neck_stays_on_the_island() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 330.0, 120.0)]));
        settle(&mut morph);
        morph.lane(0.0, 450.0);
        morph.rise(CARD);
        settle(&mut morph);
        let rest = morph.rest_centre();
        assert_eq!(rest.X, 450.0 - CARD.X / 2.0);
        assert_eq!(morph.head_centre().X, rest.X);
        let shapes = morph.shapes();
        assert_eq!(shapes[2].cx, morph.cx());
    }

    #[test]
    fn a_round_island_still_grows_a_neck() {
        let mut morph = Morph::new(32.0);
        morph.bar(BAR_TOP, BAR_TOP + 24.0);
        morph.fit(&row(&[("a", 100.0, 32.0)]));
        morph.rise(CARD);
        settle(&mut morph);
        assert_eq!(morph.shapes().len(), 3);
        assert_eq!(trace(&morph.shapes(), 1.0).len(), 1);
    }

    #[test]
    fn a_new_tint_colour_crossfades_from_the_old_one() {
        let mut morph = morph();
        let amber = Rgba(1.0, 0.75, 0.5, 1.0);
        let green = Rgba(0.25, 0.75, 0.5, 1.0);
        let tinted = |morph: &Morph| morph.tints()[0].ink;
        morph.tint("a", Some((amber, 0.9)));
        assert_eq!(tinted(&morph).0, amber);
        settle(&mut morph);
        morph.tint("a", Some((green, 0.9)));
        assert_eq!(tinted(&morph).0, amber);
        settle(&mut morph);
        assert_eq!(tinted(&morph), (green, 0.9));
        morph.tint("a", None);
        settle(&mut morph);
        assert_eq!(tinted(&morph).1, 0.0);
    }

    #[test]
    fn islands_sit_side_by_side_as_separate_capsules() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 220.0, 80.0)]));
        settle(&mut morph);
        let (a, a_width) = morph.segment("a").unwrap();
        let (b, b_width) = morph.segment("b").unwrap();
        assert_eq!((a, a_width, b, b_width), (108.0, 120.0, 220.0, 80.0));
        assert_eq!(b - 40.0 - SPACE, a + 60.0);
        assert_eq!(trace(&morph.shapes(), 1.25).len(), 2);
        assert_eq!(morph.tints().len(), 2);
    }

    #[test]
    fn a_new_island_grows_from_nothing_and_a_hidden_one_shrinks_away() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 220.0, 80.0)]));
        assert_eq!(morph.segment("b").unwrap(), (220.0, 0.0));
        settle(&mut morph);
        morph.fit(&row(&[("b", 220.0, 80.0)]));
        assert_eq!(morph.segment("a").unwrap(), (108.0, 120.0), "its text stays in its glass while the glass shrinks");
        assert_eq!(morph.shapes().len(), 2);
        settle(&mut morph);
        assert!(morph.segment("a").is_none());
        assert_eq!(morph.shapes().len(), 1);
        assert_eq!(morph.segment("b").unwrap().0, 220.0);
    }

    #[test]
    fn a_marble_coming_or_going_keeps_its_text_out_of_a_neighbour_sliding_past() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 330.0, 80.0)]));
        settle(&mut morph);
        assert_eq!(morph.room("a"), Some((140.0, 260.0)));
        morph.fit(&row(&[("b", 200.0, 80.0)]));
        let mut steps = 0;
        let mut met = false;
        while morph.segment("a").is_some() {
            let (low, high) = morph.room("a").unwrap();
            let (x, width) = morph.segment("b").unwrap();
            let (left, right) = (x - width / 2.0, x + width / 2.0);
            assert_eq!(morph.room("b"), Some((left, right)), "the marble sliding past keeps all its text");
            assert!(high <= left || low >= right || high <= low, "a's text {low}..{high} shows inside b at {left}..{right}");
            met |= morph.segment("a").unwrap().0 + morph.segment("a").unwrap().1 / 2.0 > left;
            morph.step(STEP);
            steps += 1;
            assert!(steps < 600, "a never left");
        }
        assert!(met, "b reached a's glass while a was still there");
        settle(&mut morph);
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 330.0, 80.0)]));
        while morph.moving() {
            let (low, high) = morph.room("a").unwrap();
            let (x, width) = morph.segment("b").unwrap();
            assert!(high <= x - width / 2.0 || low >= x + width / 2.0 || high <= low, "a coming back keeps its text out of b too");
            morph.step(STEP);
        }
        assert_eq!(morph.room("a"), Some((140.0, 260.0)));
    }

    #[test]
    fn the_card_rises_from_the_focused_island_and_glides_to_another() {
        let mut morph = morph();
        morph.lane(-1000.0, 2000.0);
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 220.0, 80.0)]));
        settle(&mut morph);
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let a = morph.segment("a").unwrap().0;
        assert_eq!(morph.head_centre().X, a);
        morph.focus("b");
        settle(&mut morph);
        let b = morph.segment("b").unwrap().0;
        assert_eq!(morph.head_centre().X, b);
        assert_eq!(morph.shapes()[3].cx, b);
        assert_eq!(trace(&morph.shapes(), 1.5).len(), 2);
    }

    #[test]
    fn a_hand_over_sinks_into_the_old_island_fast_and_rises_fresh_from_the_new_one() {
        let mut morph = morph();
        morph.lane(-1000.0, 2000.0);
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 220.0, 80.0)]));
        settle(&mut morph);
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let a = morph.segment("a").unwrap().0;
        morph.hand_over();
        for _ in 0..20 {
            morph.step(STEP);
            assert_eq!(morph.head.x.x, a, "the old card sinks where it stood");
        }
        assert!(morph.head.w.x < SEED_W + 3.0, "gone small within the hand over: {}", morph.head.w.x);
        assert!(morph.fade.x < 0.02, "faded within the hand over: {}", morph.fade.x);
        morph.focus("b");
        morph.rise(CARD);
        let b = morph.segment("b").unwrap().0;
        assert_eq!(morph.head.x.x, b, "the new card starts on the new island");
        assert_eq!(morph.head.w.x, SEED_W);
        settle(&mut morph);
        assert_eq!(morph.head_centre().X, b);
        assert_eq!(morph.fade.x, 1.0);
    }

    #[test]
    fn a_closing_card_sinks_into_its_own_island_while_the_pointer_moves_to_another() {
        let mut morph = morph();
        morph.lane(-1000.0, 2000.0);
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 320.0, 80.0)]));
        settle(&mut morph);
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let a = morph.segment("a").unwrap().0;
        morph.sink();
        morph.step(STEP);
        morph.focus("b");
        for _ in 0..600 {
            if !morph.head.on {
                break;
            }
            morph.step(STEP);
            assert_eq!(morph.head.x.x, a, "the card goes back into a");
            for tint in morph.tints().iter().filter(|tint| tint.neck.is_some()) {
                assert_eq!(tint.cx, a, "the neck stays on a");
            }
        }
        assert!(!morph.head.on, "the card has sunk");
    }

    #[test]
    fn a_card_opened_on_another_island_while_one_sinks_rises_fresh_from_it() {
        let mut morph = morph();
        morph.lane(-1000.0, 2000.0);
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 320.0, 80.0)]));
        settle(&mut morph);
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        morph.sink();
        for _ in 0..12 {
            morph.step(STEP);
        }
        morph.focus("b");
        morph.rise(CARD);
        let b = morph.segment("b").unwrap().0;
        assert_eq!(morph.head.x.x, b, "the new card starts on b");
        assert_eq!(morph.head.w.x, SEED_W);
        settle(&mut morph);
        assert_eq!(morph.head_centre().X, b);
    }

    #[test]
    fn a_hand_over_cut_short_still_rises_fresh() {
        let mut morph = morph();
        morph.rise(CARD);
        settle(&mut morph);
        morph.hand_over();
        for _ in 0..6 {
            morph.step(STEP);
        }
        morph.rise(CARD);
        assert_eq!(morph.head.w.x, SEED_W);
        assert_eq!(morph.fade.x, 0.0);
    }

    #[test]
    fn a_held_island_swells_follows_fast_and_settles_where_it_is_dropped() {
        let mut morph = morph();
        morph.lift(Some("a"));
        morph.fit(&row(&[("a", 500.0, 120.0)]));
        for _ in 0..18 {
            morph.step(STEP);
        }
        let (x, _) = morph.segment("a").unwrap();
        assert!(x > 470.0, "0.15 s after the pointer jumped 300 px the island is at {x}");
        assert!(morph.shapes()[0].hh > 16.5, "a held island is a little larger");
        morph.lift(None);
        morph.fit(&row(&[("a", 480.0, 120.0)]));
        settle(&mut morph);
        assert_eq!(morph.segment("a").unwrap(), (480.0, 120.0));
        assert_eq!(morph.shapes()[0].hh, 16.0);
    }

    #[test]
    fn a_held_island_floats_above_the_taskbar_and_comes_back_down() {
        let mut morph = morph();
        let bar_mid = BAR_TOP + 24.0;
        morph.lift(Some("a"));
        morph.float(Some("a"));
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert!(shape.cy + shape.hh <= BAR_TOP, "it clears the taskbar: its bottom is at {}", shape.cy + shape.hh);
        assert_eq!(morph.cy("a"), shape.cy, "its text rises with it");
        morph.float(None);
        settle(&mut morph);
        assert_eq!(morph.cy("a"), bar_mid, "back over free space it sits on the bar again");
        morph.float(Some("a"));
        morph.lift(None);
        settle(&mut morph);
        assert_eq!(morph.shapes()[0].cy, bar_mid, "let go, it lands");
        assert_eq!(morph.cy("gone"), bar_mid);
    }

    #[test]
    fn an_island_dropped_on_another_melts_into_it() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 400.0, 80.0)]));
        settle(&mut morph);
        morph.lift(Some("b"));
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 250.0, 80.0)]));
        morph.near(Some("a"));
        for _ in 0..30 {
            morph.step(STEP);
        }
        let shapes = morph.shapes();
        assert_eq!(shapes[0].group, shapes[1].group, "over another island the two flow together");
        assert!(shapes[0].hh > 16.5, "the island under the pointer swells to take it");
        assert_eq!(trace(&shapes, 1.0).len(), 1);
        assert!(morph.veil("b") < 0.2, "the dragged island's text clears so the two do not print over each other");
        assert_eq!(morph.veil("a"), 1.0);
        morph.melt("b", "a");
        morph.lift(None);
        morph.fit(&row(&[("a", 180.0, 200.0)]));
        assert!(morph.segment("b").is_none(), "its text does not ride into the other island's glass");
        let mut steps = 0;
        while morph.shapes().len() > 1 {
            morph.step(STEP);
            steps += 1;
            assert_eq!(trace(&morph.shapes(), 1.0).len(), 1, "it never comes apart on the way in");
            assert!(steps < 600, "the island never melted away");
        }
        settle(&mut morph);
        assert_eq!(morph.segment("a").unwrap(), (180.0, 200.0));
        assert_eq!(morph.shapes()[0].hh, 16.0);
    }

    #[test]
    fn a_marble_dragged_against_a_tinted_one_keeps_its_own_colour_until_it_merges() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 400.0, 40.0)]));
        morph.tint("a", Some((Rgba(1.0, 0.75, 0.5, 1.0), 0.9)));
        settle(&mut morph);
        let reach = 200.0 + 60.0 + K / 2.0;
        assert_eq!(morph.tints()[0].high, reach, "alone, the colour reaches past its own edge");
        morph.lift(Some("b"));
        morph.fit(&row(&[("a", 200.0, 120.0), ("b", 270.0, 40.0)]));
        settle(&mut morph);
        let (b, width) = morph.segment("b").unwrap();
        assert!(morph.tints()[0].high <= b - width / 2.0, "the colour stops where the dragged marble starts");
        morph.near(Some("a"));
        settle(&mut morph);
        assert_eq!(morph.tints()[0].high, reach, "taken in, the two share the colour");
    }

    #[test]
    fn a_split_island_buds_out_of_its_parent_and_lets_go() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 200.0, 200.0)]));
        settle(&mut morph);
        morph.bud("b", "a", 240.0);
        morph.lift(Some("b"));
        morph.fit(&row(&[("a", 180.0, 120.0), ("b", 240.0, 80.0)]));
        for _ in 0..10 {
            morph.step(STEP);
        }
        let shapes = morph.shapes();
        assert_eq!(shapes.len(), 2);
        assert_eq!(shapes[0].group, shapes[1].group);
        assert_eq!(trace(&shapes, 1.0).len(), 1, "it starts inside its parent");
        morph.fit(&row(&[("a", 180.0, 120.0), ("b", 420.0, 80.0)]));
        morph.lift(None);
        settle(&mut morph);
        let shapes = morph.shapes();
        assert_ne!(shapes[0].group, shapes[1].group, "once apart they no longer pull on each other");
        assert_eq!(trace(&shapes, 1.0).len(), 2);
    }

    #[test]
    fn islands_far_apart_are_traced_one_by_one() {
        let a = Shape { cx: 60.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 0, k: K };
        let b = Shape { cx: 3000.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 1, k: K };
        let near = Shape { cx: 172.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 2, k: K };
        let found = clusters(&[a, b, near]);
        assert_eq!(found.len(), 3, "adjacent islands with different groups stay in separate clusters");
        assert_eq!(trace(&[a, b, near], 1.25).len(), 3);

        let same_group = Shape { group: 0, ..near };
        let merged = clusters(&[a, b, same_group]);
        assert_eq!(merged.len(), 2, "same-group shapes within K+4 merge into one cluster");
        assert_eq!(merged[0].len(), 2);

        let overlap = Shape { cx: 161.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 2, k: K };
        assert_eq!(clusters(&[a, b, overlap]).len(), 2, "overlapping different-group shapes within 2 px still cluster");
    }

    #[test]
    fn a_tracer_keeps_still_islands_and_traces_the_same_outline_as_a_fresh_one() {
        let still = Shape { cx: 60.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 0, k: K };
        let mut tracer = Tracer::default();
        for (cx, hw, scale) in [(800.0, 60.0, 1.25), (802.5, 64.0, 1.25), (802.5, 64.0, 1.25), (802.5, 64.0, 1.5), (140.0, 64.0, 1.5)] {
            let moving = Shape { cx, cy: 40.0, hw, hh: 16.0, r: 16.0, group: 1, k: K };
            assert_eq!(tracer.trace(&[still, moving], scale), trace(&[still, moving], scale), "at {cx} {hw} {scale}");
        }
    }

    #[test]
    fn a_tracer_that_traced_a_small_island_traces_a_bigger_card_like_a_fresh_one() {
        let mut tracer = Tracer::default();
        let island = [
            Shape { cx: 100.0, cy: 40.0, hw: 40.0, hh: 16.0, r: 16.0, group: 0, k: K },
            Shape { cx: 150.0, cy: 40.0, hw: 30.0, hh: 16.0, r: 16.0, group: 0, k: K },
        ];
        tracer.trace(&island, 1.0);
        let card = [
            Shape { cx: 200.0, cy: 100.0, hw: 188.0, hh: 78.0, r: 24.0, group: 0, k: K },
            Shape { cx: 200.0, cy: 190.0, hw: 60.0, hh: 16.0, r: 16.0, group: 0, k: K },
        ];
        assert_eq!(tracer.trace(&card, 1.5), trace(&card, 1.5));
    }

    #[test]
    fn the_outline_follows_the_capsule_edge() {
        let capsule = Shape { cx: 100.0, cy: 40.0, hw: 60.0, hh: 16.0, r: 16.0, group: 0, k: K };
        let scale = 1.25;
        let loops = trace(&[capsule], scale);
        assert_eq!(loops.len(), 1);
        for point in &loops[0] {
            let d = edge_distance(&capsule, point.X / scale, point.Y / scale);
            assert!(d.abs() < 0.1, "point {point:?} is {d} px off the edge");
        }
    }

    #[test]
    fn neighbouring_islands_do_not_pull_each_other_in_the_field() {
        let a = Shape { cx: 60.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 0, k: K };
        let b = Shape { cx: 172.0, cy: 40.0, hw: 50.0, hh: 16.0, r: 16.0, group: 1, k: K };
        let mid_x = 116.0;
        let d = field(&[a, b], mid_x, 40.0);
        assert!((d - 6.0).abs() < 1e-4, "expected exact midpoint distance 6.0, got {d}");
        assert_eq!(trace(&[a, b], 1.25).len(), 2);
    }

    #[test]
    fn only_the_island_whose_card_is_open_lets_its_tint_climb_the_neck() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 260.0, 80.0)]));
        settle(&mut morph);
        assert!(morph.tints().iter().all(|tint| tint.neck.is_none()), "no card, no climb");
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let neck = morph.shapes().iter().find(|shape| shape.k == NECK_BLEND).map(|shape| shape.cx);
        assert!(neck.is_some(), "the open card grows a neck");
        let climbs: Vec<Option<f32>> = morph.tints().iter().map(|tint| tint.neck).collect();
        assert_eq!(climbs, vec![neck, None]);
    }

    #[test]
    fn an_island_beside_the_open_card_keeps_its_tint_off_the_card() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 220.0, 80.0)]));
        morph.tint("b", Some((Rgba(1.0, 0.82, 0.35, 1.0), 1.0)));
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let card = morph.head_centre();
        assert!(card.X - morph.head.w.x / 2.0 < 180.0, "the card reaches over b's left end");
        assert!(card.X + morph.head.w.x / 2.0 > 260.0, "the card reaches over b's right end");
        let (top, _) = morph.tints()[1].rows(morph.bar_top());
        assert!(top > morph.head.b.x, "b's tint climbs to {top}, into the card that ends at {}", morph.head.b.x);
    }

    fn crossings(points: &[Vector2], x: f32) -> Vec<f32> {
        points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .filter(|(a, b)| (a.X > x) != (b.X > x))
            .map(|(a, b)| a.Y + (x - a.X) / (b.X - a.X) * (b.Y - a.Y))
            .collect()
    }

    fn assert_glass_minus_itself_moved_down(loops: &[Vec<Vector2>], lip: f32) {
        let bands: Vec<Vec<Vector2>> = top_edge(loops, lip)
            .into_iter()
            .filter_map(|c| match c {
                Contour::Polygon(pts) => Some(pts),
                _ => None,
            })
            .collect();
        let all = || loops.iter().flatten();
        let (left, right) = (all().map(|p| p.X).fold(f32::MAX, f32::min), all().map(|p| p.X).fold(f32::MIN, f32::max));
        let (top, bottom) = (all().map(|p| p.Y).fold(f32::MAX, f32::min), all().map(|p| p.Y).fold(f32::MIN, f32::max));
        let odd = |ys: &[f32], y: f32| ys.iter().filter(|&&c| c < y).count() % 2 == 1;
        let mut rim = 0;
        let mut x = left + 0.37;
        while x < right {
            let glass: Vec<f32> = loops.iter().flat_map(|points| crossings(points, x)).collect();
            let edges: Vec<Vec<f32>> = bands.iter().map(|band| crossings(band, x)).collect();
            let mut y = top + 0.13;
            while y < bottom {
                let thin_gap = glass.iter().filter(|&&c| c > y - lip && c < y).count() > 1;
                let on_edge = glass.iter().any(|&c| (y - c).abs() < 0.01 || (y - lip - c).abs() < 0.01);
                if odd(&glass, y) && !thin_gap && !on_edge {
                    let found = edges.iter().any(|ys| odd(ys, y));
                    assert_eq!(found, !odd(&glass, y - lip), "at {x} {y}");
                    rim += found as usize;
                }
                y += 0.25;
            }
            x += 3.1;
        }
        assert!(rim > 0, "some glass faces up");
    }

    #[test]
    fn the_top_edge_is_the_glass_minus_itself_moved_down_by_the_lip() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 108.0, 120.0), ("b", 260.0, 80.0)]));
        morph.focus("a");
        morph.rise(CARD);
        settle(&mut morph);
        let traced = trace(&morph.shapes(), 1.5);
        let reversed: Vec<Vec<Vector2>> = traced.iter().map(|points| points.iter().rev().copied().collect()).collect();
        let mirrored: Vec<Vec<Vector2>> =
            traced.iter().map(|points| points.iter().map(|p| Vector2::new(p.X, 600.0 - p.Y)).collect()).collect();
        let square = |a: f32, b: f32| vec![Vector2::new(a, a), Vector2::new(b, a), Vector2::new(b, b), Vector2::new(a, b)];
        let holed = vec![square(0.0, 20.0), square(5.0, 15.0)];
        for loops in [traced, reversed, mirrored, holed] {
            assert_glass_minus_itself_moved_down(&loops, 1.5);
        }
    }

    fn segment_distance(p: Vector2, a: Vector2, b: Vector2) -> f32 {
        let (dx, dy) = (b.X - a.X, b.Y - a.Y);
        let t = (((p.X - a.X) * dx + (p.Y - a.Y) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        ((p.X - a.X - t * dx).powi(2) + (p.Y - a.Y - t * dy).powi(2)).sqrt()
    }

    #[test]
    fn straightening_keeps_the_outline_and_drops_the_points_on_straight_runs() {
        let mut morph = morph();
        morph.rise(CARD);
        settle(&mut morph);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let traced = outline(&morph.shapes(), scale);
            let straight: Vec<Vec<Vector2>> = traced.iter().cloned().map(straighten).collect();
            let (all, kept) = (traced.iter().map(Vec::len).sum::<usize>(), straight.iter().map(Vec::len).sum::<usize>());
            assert!(kept * 3 < all, "{kept} of {all} points kept at {scale}");
            for (points, line) in traced.iter().zip(&straight) {
                for &p in points {
                    let off =
                        line.iter().zip(line.iter().cycle().skip(1)).map(|(&a, &b)| segment_distance(p, a, b)).fold(f32::MAX, f32::min);
                    assert!(off < 0.05, "{p:?} is {off} px off at {scale}");
                }
            }
        }
    }

    #[test]
    fn the_neck_joins_card_and_island_into_one_outline() {
        let mut morph = morph();
        morph.rise(CARD);
        settle(&mut morph);
        assert_eq!(trace(&morph.shapes(), 1.5).len(), 1);
    }

    fn span_at(loops: &[Vec<Vector2>], y: f32) -> f32 {
        let mut xs = Vec::new();
        for points in loops {
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                if (a.Y > y) != (b.Y > y) {
                    xs.push(a.X + (y - a.Y) / (b.Y - a.Y) * (b.X - a.X));
                }
            }
        }
        let low = xs.iter().copied().fold(f32::MAX, f32::min);
        let high = xs.iter().copied().fold(f32::MIN, f32::max);
        high - low
    }

    #[test]
    fn a_round_marble_grows_a_slim_neck_and_keeps_its_circular_belly() {
        let mut morph = Morph::new(32.0);
        morph.bar(BAR_TOP, BAR_TOP + 24.0);
        morph.fit(&row(&[("a", 200.0, 32.0)]));
        morph.rise(CARD);
        settle(&mut morph);
        let loops = trace(&morph.shapes(), 1.0);
        assert_eq!(loops.len(), 1);
        let waist = (-2..=8).map(|dy| span_at(&loops, BAR_TOP + dy as f32)).fold(f32::MAX, f32::min);
        let belly = span_at(&loops, BAR_TOP + 24.0);
        assert!(waist < 24.0, "expected round waist < 24 px, got {waist}");
        assert!((belly - 32.0).abs() < 0.5, "expected circular mid-width ~32 px, got {belly}");
    }

    #[test]
    fn a_wide_pill_grows_a_trim_neck() {
        let mut morph = Morph::new(32.0);
        morph.bar(BAR_TOP, BAR_TOP + 24.0);
        morph.fit(&row(&[("a", 200.0, 200.0)]));
        morph.rise(CARD);
        settle(&mut morph);
        let loops = trace(&morph.shapes(), 1.0);
        assert_eq!(loops.len(), 1);
        let waist = (-2..=8).map(|dy| span_at(&loops, BAR_TOP + dy as f32)).fold(f32::MAX, f32::min);
        assert!(waist < 38.0, "expected pill waist < 38 px, got {waist}");
    }

    #[test]
    fn neck_ink_warms_yellow_on_dark_themes_and_keeps_light_themes_unchanged() {
        let yellow = Rgba(1.0, 0.831, 0.361, 1.0);
        let warmed = neck_ink(yellow, 0.85, false);
        assert!(warmed.0 >= yellow.0 - 0.01);
        assert!(warmed.1 < yellow.1, "green drops toward amber: {warmed:?}");
        assert!(warmed.2 < yellow.2, "blue drops toward amber: {warmed:?}");
        assert_eq!(neck_ink(yellow, 0.85, true), yellow);
    }

    #[test]
    fn touching_respects_per_shape_blend_radius() {
        let a = Shape { cx: 0.0, cy: 0.0, hw: 10.0, hh: 10.0, r: 10.0, group: 0, k: K };
        let b = Shape { cx: 38.0, cy: 0.0, hw: 10.0, hh: 10.0, r: 10.0, group: 0, k: K };
        assert!(!touching(&a, &b));
        let b_wide = Shape { k: NECK_BLEND, ..b };
        assert!(touching(&a, &b_wide));
    }

    #[test]
    fn frames_map_the_rise_towards_the_screen_centre() {
        let p = Vector2::new(10.0, 20.0);
        let depth = 100.0;
        let at = |edge| Frame { edge, depth }.point(p);
        assert_eq!(at(Edge::Bottom), Vector2::new(10.0, 20.0));
        assert_eq!(at(Edge::Top), Vector2::new(10.0, 80.0));
        assert_eq!(at(Edge::Left), Vector2::new(80.0, 10.0));
        assert_eq!(at(Edge::Right), Vector2::new(20.0, 10.0));
        assert_eq!(Frame { edge: Edge::Left, depth }.size(Vector2::new(3.0, 4.0)), Vector2::new(4.0, 3.0));
    }

    fn reference_outline(shapes: &[Shape], scale: f32) -> Vec<Vec<Vector2>> {
        let pad = shapes.iter().map(|s| s.k).fold(K, f32::max) / 2.0 + 2.0;
        let left = shapes.iter().map(|s| s.cx - s.hw).fold(f32::MAX, f32::min) - pad;
        let right = shapes.iter().map(|s| s.cx + s.hw).fold(f32::MIN, f32::max) + pad;
        let top = shapes.iter().map(|s| s.cy - s.hh).fold(f32::MAX, f32::min) - pad;
        let bottom = shapes.iter().map(|s| s.cy + s.hh).fold(f32::MIN, f32::max) + pad;
        let cell = scale.max(1.0);
        let (x0, y0) = ((left * scale).floor(), (top * scale).floor());
        let w = ((right * scale - x0) / cell).ceil() as usize + 1;
        let h = ((bottom * scale - y0) / cell).ceil() as usize + 1;
        let mut values = vec![0f32; w * h];
        for j in 0..h {
            for i in 0..w {
                values[j * w + i] = field(shapes, (x0 + i as f32 * cell) / scale, (y0 + j as f32 * cell) / scale);
            }
        }
        let none = u32::MAX;
        let mut links = vec![[none; 2]; w * h * 2];
        let mut link = |a: usize, b: usize| {
            for (from, to) in [(a, b), (b, a)] {
                let slot = &mut links[from];
                if slot[0] == none {
                    slot[0] = to as u32;
                } else {
                    slot[1] = to as u32;
                }
            }
        };
        for j in 0..h - 1 {
            for i in 0..w - 1 {
                let at = j * w + i;
                let (a, b, c, d) = (values[at], values[at + 1], values[at + w + 1], values[at + w]);
                let case = (((a < 0.0) as u8) << 3) | (((b < 0.0) as u8) << 2) | (((c < 0.0) as u8) << 1) | (d < 0.0) as u8;
                let (t, r, bo, l) = (at * 2, (at + 1) * 2 + 1, (at + w) * 2, at * 2 + 1);
                let centre = (a + b + c + d) < 0.0;
                match case {
                    1 | 14 => link(l, bo),
                    2 | 13 => link(bo, r),
                    3 | 12 => link(l, r),
                    4 | 11 => link(t, r),
                    6 | 9 => link(t, bo),
                    7 | 8 => link(t, l),
                    5 if centre => {
                        link(t, l);
                        link(r, bo);
                    }
                    5 => {
                        link(t, r);
                        link(l, bo);
                    }
                    10 if centre => {
                        link(t, r);
                        link(l, bo);
                    }
                    10 => {
                        link(t, l);
                        link(r, bo);
                    }
                    _ => {}
                }
            }
        }
        let mut seen = vec![false; links.len()];
        let mut loops = Vec::new();
        for start in 0..links.len() {
            if seen[start] || links[start][0] == none {
                continue;
            }
            let mut points = Vec::new();
            let (mut previous, mut at) = (none, start);
            loop {
                seen[at] = true;
                let vertex = at / 2;
                let (i, j) = ((vertex % w) as f32, (vertex / w) as f32);
                let v0 = values[vertex];
                let (v1, dx, dy) = if at.is_multiple_of(2) { (values[vertex + 1], 1.0, 0.0) } else { (values[vertex + w], 0.0, 1.0) };
                let t = v0 / (v0 - v1);
                points.push(Vector2::new(x0 + (i + t * dx) * cell, y0 + (j + t * dy) * cell));
                let [p, q] = links[at];
                let next = if p != previous { p } else { q };
                if next == none || seen[next as usize] {
                    break;
                }
                previous = at as u32;
                at = next as usize;
            }
            if points.len() > 2 {
                loops.push(points);
            }
        }
        loops
    }

    #[test]
    fn fast_block_skip_outline_matches_reference_marching_squares() {
        let mut m = morph();
        m.rise(CARD);
        for _ in 0..25 {
            m.step(STEP);
        }
        let rising = m.shapes();
        settle(&mut m);
        let settled = m.shapes();

        let mut merge = morph();
        merge.fit(&row(&[("a", 200.0, 120.0), ("b", 260.0, 80.0)]));
        merge.near(Some("a"));
        merge.lift(Some("b"));
        for _ in 0..20 {
            merge.step(STEP);
        }
        let merging = merge.shapes();

        for shapes in [&rising, &settled, &merging] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let fast = outline(shapes, scale);
                let ref_loops = reference_outline(shapes, scale);
                assert_eq!(fast.len(), ref_loops.len(), "loop count at {scale}");
                for (a, b) in fast.iter().zip(&ref_loops) {
                    assert_eq!(a.len(), b.len(), "point count at {scale}");
                    for (pa, pb) in a.iter().zip(b) {
                        assert!((pa.X - pb.X).abs() < 1e-4 && (pa.Y - pb.Y).abs() < 1e-4, "{pa:?} vs {pb:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn analytic_capsule_and_rim_match_rbox_across_all_edges() {
        let shape = Shape { cx: 140.0, cy: 50.0, hw: 65.0, hh: 16.0, r: 16.0, group: 0, k: K };
        let scale = 1.25;
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            let frame = Frame { edge, depth: 300.0 };
            let c = Capsule::from_shape(&shape, frame, scale).unwrap();
            let k = c.r * KAPPA;
            let eval = |p0: Vector2, p1: Vector2, p2: Vector2, p3: Vector2, t: f32| {
                let u = 1.0 - t;
                Vector2::new(
                    u * u * u * p0.X + 3.0 * u * u * t * p1.X + 3.0 * u * t * t * p2.X + t * t * t * p3.X,
                    u * u * u * p0.Y + 3.0 * u * u * t * p1.Y + 3.0 * u * t * t * p2.Y + t * t * t * p3.Y,
                )
            };
            let inv = |p: Vector2| -> Vector2 {
                match edge {
                    Edge::Bottom => p,
                    Edge::Top => Vector2::new(p.X, frame.depth - p.Y),
                    Edge::Left => Vector2::new(p.Y, frame.depth - p.X),
                    Edge::Right => Vector2::new(p.Y, p.X),
                }
            };
            let corners = [
                (
                    Vector2::new(c.right - c.r, c.top),
                    Vector2::new(c.right - c.r + k, c.top),
                    Vector2::new(c.right, c.top + c.r - k),
                    Vector2::new(c.right, c.top + c.r),
                ),
                (
                    Vector2::new(c.left, c.top + c.r),
                    Vector2::new(c.left, c.top + c.r - k),
                    Vector2::new(c.left + c.r - k, c.top),
                    Vector2::new(c.left + c.r, c.top),
                ),
            ];
            for (p0, p1, p2, p3) in corners {
                for step in 0..=8 {
                    let pt = inv(eval(p0, p1, p2, p3, step as f32 / 8.0));
                    let d = edge_distance(&shape, pt.X / scale, pt.Y / scale);
                    assert!(d.abs() < 0.01, "edge {edge:?} bezier error {d} px");
                }
            }
            let sampled = c.sample();
            assert_glass_minus_itself_moved_down(&[sampled], scale);
        }
    }

    #[test]
    fn a_normalised_spring_keeps_its_overshoot_before_settling() {
        let mut spring = Spring::new(0.0, 0.36, 0.45);
        spring.to(1.0, 0.36, 0.45);
        let mut elapsed = 0.0;
        let mut peak: f32 = 0.0;
        while spring.moving() {
            spring.step(STEP);
            elapsed += STEP;
            peak = peak.max(spring.x);
            assert!(elapsed < 2.0, "the normalised spring never settled");
        }
        assert!(peak > 1.15, "peak {peak}");
        assert_eq!(spring.x, 1.0);
    }

    #[test]
    fn a_velocity_impulse_kicks_a_resting_spring_and_returns_to_zero() {
        let mut spring = Spring::new(0.0, 0.34, 0.46);
        spring.impulse(12.0);
        assert!(spring.moving());
        let mut peak: f32 = 0.0;
        let mut elapsed = 0.0;
        while spring.moving() {
            spring.step(STEP);
            elapsed += STEP;
            peak = peak.max(spring.x);
            assert!(elapsed < 2.0, "the kicked spring never settled");
        }
        assert!(peak > 0.2, "peak {peak}");
        assert_eq!(spring.x, 0.0);
    }

    #[test]
    fn an_out_of_phase_nod_moves_width_and_height_apart_then_settles() {
        let mut morph = morph();
        morph.nod("a", 1.5);
        let mut wide = false;
        let mut tall = false;
        for _ in 0..80 {
            morph.step(STEP);
            let shape = morph.shapes()[0];
            if shape.hw > 60.5 && shape.hh < 15.95 {
                wide = true;
            }
            if shape.hh > 16.05 && shape.hw < 60.0 {
                tall = true;
            }
        }
        assert!(wide && tall, "expected out-of-phase squash and rebound (wide={wide}, tall={tall})");
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert_eq!((shape.hw, shape.hh), (60.0, 16.0));
    }

    #[test]
    fn sliding_fast_stretches_a_marble_along_its_travel_and_restores_at_rest() {
        let mut morph = morph();
        morph.fit(&row(&[("a", 500.0, 120.0)]));
        let mut stretched = false;
        for _ in 0..30 {
            morph.step(STEP);
            let shape = morph.shapes()[0];
            if shape.hw > 60.5 && shape.hh < 15.95 {
                stretched = true;
            }
        }
        assert!(stretched, "a marble sliding 300 px should stretch subtly along its travel");
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert_eq!((shape.hw, shape.hh), (60.0, 16.0));
    }

    #[test]
    fn pressing_and_holding_a_marble_compresses_it_and_rebounds_on_release() {
        let mut morph = morph();
        morph.press(Some("a"), false);
        for _ in 0..16 {
            morph.step(STEP);
        }
        let pressed = morph.shapes()[0];
        assert!(pressed.hw < 59.0 && pressed.hh < 15.5, "pressed shape did not compress: {pressed:?}");
        morph.press(Some("a"), true);
        for _ in 0..36 {
            morph.step(STEP);
        }
        let held = morph.shapes()[0];
        assert!(held.hh < pressed.hh + 0.05, "hold press should stay compressed: {held:?}");
        morph.press(None, false);
        let mut rebounded = false;
        for _ in 0..60 {
            morph.step(STEP);
            if morph.shapes()[0].hh > 16.05 {
                rebounded = true;
            }
        }
        assert!(rebounded, "releasing a press should give a gentle micro-rebound");
        settle(&mut morph);
        let shape = morph.shapes()[0];
        assert_eq!((shape.hw, shape.hh), (60.0, 16.0));
    }

    #[test]
    fn the_card_leads_vertically_on_rise_and_reveals_content_as_it_grows() {
        let mut morph = morph();
        morph.rise(CARD);
        let mut led = false;
        let mut early_fade = false;
        for _ in 0..35 {
            morph.step(STEP);
            let h_frac = (morph.head.h.x - SEED_H) / (CARD.Y - SEED_H);
            let w_frac = (morph.head.w.x - SEED_W) / (CARD.X - SEED_W);
            if h_frac > 0.2 && h_frac > w_frac + 0.03 {
                led = true;
            }
            if morph.clock < 210.0 * TEMPO / 1000.0 && morph.fade.target() == 1.0 {
                early_fade = true;
            }
        }
        assert!(led, "card height should lead width while pouring open");
        assert!(early_fade, "content fade should trigger from growth progress before fallback timer");
        settle(&mut morph);
        assert_eq!((morph.head.w.x, morph.head.h.x, morph.fade.x), (CARD.X, CARD.Y, 1.0));
    }
}
