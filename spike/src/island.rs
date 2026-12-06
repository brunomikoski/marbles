use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::core::{h, IInspectable, Interface, Result};
use windows::Foundation::TypedEventHandler;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionBatchCompletedEventArgs, CompositionBatchTypes, CompositionEffectBrush, CompositionStrokeCap,
    CompositionSurfaceBrush, Compositor, ContainerVisual, LayerVisual, ShapeVisual, SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{Item, Painter, Rgba};
use crate::glass::{argb, color, ms, Blur, Motion, Shared, BLUR_AMOUNT};
use crate::spot;
use crate::status::{Button, Glyph, Part, Status, Tone, TEXT_LIMIT};
use crate::tally::{self, Tally};

const LEAVE_AFTER: Duration = Duration::from_millis(400);
const SWAP_BLUR: f32 = 5.0;
const BLUR_ROOM: f32 = 10.0;
const USAGE_WARN: f32 = 0.8;
const DIVIDER_WEIGHT: f32 = 0.75;
const SEAM: f32 = 14.0;
const OLD_INK: f32 = 0.5;
const DEAD_BUTTON: f32 = 0.32;
const PALE: f32 = 0.9;
const ARC_INSET: f32 = 3.0;
const ARC_WEIGHT: f32 = 1.5;
const ARC_LENGTH: f32 = 0.28;
pub(crate) const ARC_TURN_MS: u32 = 1100;

pub const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
pub const INK2: Rgba = Rgba(0.922, 0.922, 0.961, 0.74);
pub const LIGHT_INK: Rgba = Rgba(0.059, 0.078, 0.110, 0.92);
pub const LIGHT_INK2: Rgba = Rgba(0.059, 0.078, 0.110, 0.62);
pub const LIGHT_TRACK: Rgba = Rgba(0.059, 0.078, 0.110, 0.15);
const RED_INK2: Rgba = Rgba(1.0, 1.0, 1.0, 0.88);
pub const DARK: Rgba = Rgba(0.094, 0.063, 0.016, 0.92);
const DARK2: Rgba = Rgba(0.094, 0.063, 0.016, 0.74);
const FOREST: Rgba = Rgba(0.016, 0.102, 0.047, 0.92);
const FOREST2: Rgba = Rgba(0.016, 0.102, 0.047, 0.74);
pub const TRACK: Rgba = Rgba(1.0, 1.0, 1.0, 0.2);
const DARK_TRACK: Rgba = Rgba(0.0, 0.0, 0.0, 0.18);
const RED_TRACK: Rgba = Rgba(1.0, 1.0, 1.0, 0.3);
pub const LIMIT_RED: Rgba = Rgba(1.0, 0.412, 0.380, 1.0);

struct View {
    holder: LayerVisual,
    sprite: SpriteVisual,
    brush: CompositionSurfaceBrush,
    blur: Arc<Mutex<Option<CompositionEffectBrush>>>,
    dot: Option<ShapeVisual>,
    active: Arc<AtomicBool>,
}

pub struct Island {
    comp: Compositor,
    painter: Rc<Painter>,
    motion: Rc<Motion>,
    blur: Rc<Blur>,
    content: ContainerVisual,
    view: Option<View>,
    leaving: Vec<(LayerVisual, Instant)>,
    status: Status,
    count: usize,
    face: Status,
    painted: Status,
    tally: Option<(Tally, Instant)>,
    sizes: RefCell<Vec<(Status, Vec<f32>)>>,
    arc: Option<ShapeVisual>,
    height: f32,
    pad: f32,
    line_h: f32,
    scale: f32,
    light: bool,
    pub quiet: bool,
}

impl Island {
    pub fn new(
        comp: &Compositor,
        shared: &Shared,
        painter: Rc<Painter>,
        scale: f32,
        height: f32,
        status: Status,
        light: bool,
    ) -> Result<Self> {
        let pad = pad(height);
        let mut line_h = painter.line_height();
        if (height - line_h) as i32 % 2 != 0 {
            line_h += 1.0;
        }
        let content = comp.CreateContainerVisual()?;
        let count = status.parts.len().max(1);
        let face = visible(&status, count);
        Ok(Self {
            comp: comp.clone(),
            painter,
            motion: shared.motion.clone(),
            blur: shared.blur.clone(),
            content,
            view: None,
            leaving: Vec::new(),
            status,
            count,
            painted: face.clone(),
            face,
            tally: None,
            sizes: RefCell::new(Vec::new()),
            arc: None,
            height,
            pad,
            line_h,
            scale,
            light,
            quiet: false,
        })
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn content(&self) -> &ContainerVisual {
        &self.content
    }

    pub fn painted(&self) -> &Status {
        &self.painted
    }

    pub fn buttons(&self) -> Result<Vec<(Button, f32)>> {
        let list = items(&self.painted, self.painted.parts.len(), self.light);
        let centres = self.painter.button_centres(&list)?;
        let buttons = self.painted.parts.iter().filter_map(|part| match part {
            Part::Buttons(buttons) => Some(buttons),
            _ => None,
        });
        Ok(buttons.flatten().cloned().zip(centres).collect())
    }

    pub fn button(&self, offset: f32) -> Result<Option<Button>> {
        let reach = self.painter.button_reach();
        let found = self.buttons()?.into_iter().find(|(_, centre)| (offset - centre).abs() <= reach);
        Ok(found.map(|(button, _)| button))
    }

    pub fn seams(&self) -> Result<Vec<f32>> {
        self.painter.gap_centres(&items(&self.face, self.face.parts.len(), self.light))
    }

    pub fn owner(&self, offset: f32) -> Result<usize> {
        let passed = self.seams()?.into_iter().filter(|seam| *seam < offset).count();
        let segments = self.face.parts.split(|part| *part == Part::Divider).count();
        let mut owners: Vec<usize> = (0..segments).map(|segment| self.face.owner(segment)).collect();
        owners.dedup();
        Ok(owners.get(passed).or(owners.last()).copied().unwrap_or(0))
    }

    pub fn counting(&self) -> bool {
        self.tally.is_some()
    }

    pub fn tick(&mut self, now: Instant, seen: bool) -> Result<()> {
        let Some((tally, start)) = &self.tally else {
            return Ok(());
        };
        let mut progress = tally::progress(*start, now);
        if !seen {
            progress = 1.0;
        }
        let painted = tally.at(progress);
        if progress >= 1.0 {
            self.tally = None;
        }
        if painted == self.painted {
            return Ok(());
        }
        self.painted = painted;
        let Some(view) = &self.view else {
            return Ok(());
        };
        self.paint(view)
    }

    fn sizes(&self, status: &Status) -> Result<Vec<f32>> {
        if let Some((_, sizes)) = self.sizes.borrow().iter().find(|(known, _)| known == status) {
            return Ok(sizes.clone());
        }
        let all = status.parts.len().max(1);
        let mut sizes = vec![self.height];
        for count in 2..=all {
            sizes.push(self.painter.measure(&items(status, count, self.light))? + self.pad * 2.0);
        }
        if all == 1 {
            sizes[0] = self.painter.measure(&items(status, 1, self.light))? + self.pad * 2.0;
        }
        let mut known = self.sizes.borrow_mut();
        known.insert(0, (status.clone(), sizes.clone()));
        known.truncate(2);
        Ok(sizes)
    }

    pub fn natural(&self, status: &Status) -> Result<f32> {
        Ok(self.sizes(status)?.last().copied().unwrap_or(self.height))
    }

    fn fitting(&self, status: &Status, length: f32) -> Result<usize> {
        let sizes = self.sizes(status)?;
        if sizes.len() == 1 {
            return Ok(1);
        }
        let count = spot::fitting(&sizes, length);
        if count > 1 && status.parts[count - 1] == Part::Divider {
            return Ok(count - 1);
        }
        Ok(count)
    }

    pub fn spinning(&self) -> bool {
        self.arc.is_some()
    }

    fn spin(&mut self, on: bool) -> Result<()> {
        if on == self.arc.is_some() {
            return Ok(());
        }
        let Some(arc) = self.arc.take() else {
            return self.start_arc();
        };
        let exit = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
        self.motion.fade(&arc.cast()?, 0.0, 180, 0)?;
        exit.End()?;
        let content = self.content.clone();
        exit.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
            let _ = content.Children().and_then(|children| children.Remove(&arc));
            Ok(())
        }))?;
        Ok(())
    }

    fn start_arc(&mut self) -> Result<()> {
        let mut ink = INK2;
        if self.light {
            ink = LIGHT_INK2;
        }
        let side = self.height;
        let circle = self.comp.CreateEllipseGeometry()?;
        let radius = side / 2.0 - ARC_INSET * self.scale;
        circle.SetCenter(Vector2::new(side / 2.0, side / 2.0))?;
        circle.SetRadius(Vector2::new(radius, radius))?;
        circle.SetTrimEnd(ARC_LENGTH)?;
        let stroke = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
        stroke.SetStrokeBrush(&self.comp.CreateColorBrushWithColor(color(ink))?)?;
        stroke.SetStrokeThickness(ARC_WEIGHT * self.scale)?;
        stroke.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        stroke.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        let arc = self.comp.CreateShapeVisual()?;
        arc.SetSize(Vector2::new(side, side))?;
        arc.SetOffset(Vector3::new(-side / 2.0, -side / 2.0, 0.0))?;
        arc.SetCenterPoint(Vector3::new(side / 2.0, side / 2.0, 0.0))?;
        arc.Shapes()?.Append(&stroke)?;
        arc.SetOpacity(0.0)?;
        self.content.Children()?.InsertAtTop(&arc)?;
        self.motion.fade(&arc.cast()?, 1.0, 220, 0)?;
        if !self.quiet {
            let turn = self.comp.CreateScalarKeyFrameAnimation()?;
            turn.InsertKeyFrame(0.0, 0.0)?;
            turn.InsertKeyFrameWithEasingFunction(1.0, 360.0, &self.comp.CreateLinearEasingFunction()?)?;
            turn.SetDuration(ms(ARC_TURN_MS))?;
            turn.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            arc.StartAnimation(h!("RotationAngleInDegrees"), &turn)?;
        }
        self.arc = Some(arc);
        Ok(())
    }

    pub fn cut(&self) -> bool {
        self.count < self.status.parts.len()
    }

    pub fn show(&mut self, status: Status, length: f32) -> Result<()> {
        let mut drawn = status.clone();
        if self.natural(&status)? > length + 0.5 {
            drawn = status.clipped(TEXT_LIMIT);
        }
        let count = self.fitting(&drawn, length)?;
        self.spin(status.busy && status.tone == Tone::Calm && count == 1)?;
        let face = visible(&drawn, count);
        let pop = status.tone != self.status.tone || (count == 1) != (self.count == 1);
        self.status = status;
        self.count = count;
        if self.view.is_some() && face == self.face {
            return Ok(());
        }
        self.face = face;
        if self.view.is_some() && self.face == self.painted {
            self.tally = None;
            return Ok(());
        }
        let tally = match (&self.view, pop) {
            (Some(_), false) => Tally::between(&self.painted, &self.face),
            _ => None,
        };
        if let Some(tally) = tally {
            self.tally = Some((tally, Instant::now()));
            return Ok(());
        }
        self.tally = None;
        self.painted = self.face.clone();

        let new = self.render()?;
        match self.view.take() {
            None => {
                new.holder.SetOpacity(1.0)?;
            }
            Some(old) => {
                old.active.store(false, Ordering::Release);
                let old_blur = match old.blur.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    Some(blur) => blur,
                    None => {
                        let blur = self.blur.brush(0.0)?;
                        old.holder.SetEffect(&blur)?;
                        blur
                    }
                };
                let exit = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
                self.motion.fade(&old.holder.cast()?, 0.0, 180, 60)?;
                self.motion.glide(&old_blur.cast()?, BLUR_AMOUNT, SWAP_BLUR * self.scale, 180, 60)?;
                if pop {
                    let shrink = self.comp.CreateVector3KeyFrameAnimation()?;
                    shrink.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(0.9, 0.9, 1.0), &self.motion.ease)?;
                    shrink.SetDuration(ms(150))?;
                    old.holder.StartAnimation(h!("Scale"), &shrink)?;
                }
                exit.End()?;
                let leaving_content = self.content.clone();
                let leaving_holder = old.holder.clone();
                exit.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
                    let _ = leaving_content.Children().and_then(|children| children.Remove(&leaving_holder));
                    Ok(())
                }))?;

                let new_blur = self.blur.brush(SWAP_BLUR * self.scale)?;
                new.holder.SetOpacity(0.0)?;
                new.holder.SetEffect(&new_blur)?;
                *new.blur.lock().unwrap_or_else(|e| e.into_inner()) = Some(new_blur.clone());
                let enter = self.comp.CreateScopedBatch(CompositionBatchTypes::Animation)?;
                self.motion.fade(&new.holder.cast()?, 1.0, 220, 0)?;
                self.motion.glide(&new_blur.cast()?, BLUR_AMOUNT, 0.0, 220, 0)?;
                if pop {
                    new.holder.SetScale(Vector3::new(0.9, 0.9, 1.0))?;
                    self.motion.spring(&new.holder.cast()?, h!("Scale.X"), 1.0, 0.38, 0.62)?;
                    self.motion.spring(&new.holder.cast()?, h!("Scale.Y"), 1.0, 0.38, 0.62)?;
                }
                enter.End()?;
                let sharp_holder = new.holder.clone();
                let sharp_active = new.active.clone();
                let sharp_blur = new.blur.clone();
                enter.Completed(&TypedEventHandler::<IInspectable, CompositionBatchCompletedEventArgs>::new(move |_, _| {
                    if !sharp_active.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let _ = sharp_holder.SetEffect(None);
                    // A spring settles a hair short of 1, which leaves the text soft.
                    let _ = sharp_holder.SetScale(Vector3::new(1.0, 1.0, 1.0));
                    *sharp_blur.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    Ok(())
                }))?;

                self.leaving.push((old.holder, Instant::now()));
            }
        }
        if let Some(dot) = &new.dot {
            self.pulse(dot)?;
        }
        self.view = Some(new);
        self.sweep()
    }

    fn render(&self) -> Result<View> {
        let holder = self.comp.CreateLayerVisual()?;
        let sprite = self.comp.CreateSpriteVisual()?;
        let brush = self.comp.CreateSurfaceBrush()?;
        brush.SetSnapToPixels(true)?;
        sprite.SetBrush(&brush)?;
        holder.Children()?.InsertAtTop(&sprite)?;
        let mut dot = None;
        if self.painted.parts.contains(&Part::Beacon) {
            let r = self.dot_radius();
            let circle = self.comp.CreateEllipseGeometry()?;
            circle.SetCenter(Vector2::new(r, r))?;
            circle.SetRadius(Vector2::new(r, r))?;
            let fill = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
            fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(argb(219, 0, 0, 0))?)?;
            let v = self.comp.CreateShapeVisual()?;
            v.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
            v.SetCenterPoint(Vector3::new(r, r, 0.0))?;
            v.Shapes()?.Append(&fill)?;
            holder.Children()?.InsertAtTop(&v)?;
            dot = Some(v);
        }
        let view = View { holder, sprite, brush, blur: Arc::new(Mutex::new(None)), dot, active: Arc::new(AtomicBool::new(true)) };
        self.paint(&view)?;
        self.content.Children()?.InsertAtTop(&view.holder)?;
        Ok(view)
    }

    fn paint(&self, view: &View) -> Result<()> {
        let list = items(&self.painted, self.painted.parts.len(), self.light);
        let line = self.painter.line(&list, self.line_h)?;
        let room = (BLUR_ROOM * self.scale).ceil();
        let size = Vector2::new(line.width + room * 2.0, line.height + room * 2.0);
        view.holder.SetSize(size)?;
        view.holder.SetOffset(holder_offset(size))?;
        view.holder.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
        view.brush.SetSurface(&line.surface)?;
        view.sprite.SetSize(Vector2::new(line.width, line.height))?;
        view.sprite.SetOffset(Vector3::new(room, room, 0.0))?;
        let Some(dot) = &view.dot else {
            return Ok(());
        };
        let r = self.dot_radius();
        dot.SetOffset(Vector3::new((room + line.slot_x).round(), room + ((line.height - r * 2.0) / 2.0).round(), 0.0))
    }

    fn dot_radius(&self) -> f32 {
        (3.5 * self.scale).round()
    }

    fn sweep(&mut self) -> Result<()> {
        let children = self.content.Children()?;
        let mut kept = Vec::new();
        for (holder, at) in self.leaving.drain(..) {
            if at.elapsed() < LEAVE_AFTER {
                kept.push((holder, at));
                continue;
            }
            let _ = children.Remove(&holder);
        }
        self.leaving = kept;
        Ok(())
    }

    pub fn beckon(&self) -> Result<()> {
        let Some(dot) = self.view.as_ref().and_then(|view| view.dot.as_ref()) else {
            return Ok(());
        };
        self.pulse(dot)
    }

    fn pulse(&self, dot: &ShapeVisual) -> Result<()> {
        if self.quiet {
            dot.StopAnimation(h!("Opacity"))?;
            dot.SetOpacity(1.0)?;
            return Ok(());
        }
        let beat = self.comp.CreateScalarKeyFrameAnimation()?;
        beat.InsertKeyFrame(0.0, 1.0)?;
        beat.InsertKeyFrame(0.5, 0.4)?;
        beat.InsertKeyFrame(1.0, 1.0)?;
        beat.SetDuration(ms(1500))?;
        beat.SetIterationCount(4)?;
        dot.StartAnimation(h!("Opacity"), &beat)?;
        let size = self.comp.CreateVector3KeyFrameAnimation()?;
        size.InsertKeyFrame(0.0, Vector3::new(1.0, 1.0, 1.0))?;
        size.InsertKeyFrame(0.5, Vector3::new(0.72, 0.72, 1.0))?;
        size.InsertKeyFrame(1.0, Vector3::new(1.0, 1.0, 1.0))?;
        size.SetDuration(ms(1500))?;
        size.SetIterationCount(4)?;
        dot.StartAnimation(h!("Scale"), &size)
    }
}

fn visible(status: &Status, count: usize) -> Status {
    let mut face = status.clone();
    face.parts.truncate(count);
    face
}

fn holder_offset(size: Vector2) -> Vector3 {
    Vector3::new(-(size.X / 2.0).round(), -(size.Y / 2.0).round(), 0.0)
}

fn pad(height: f32) -> f32 {
    (height * 14.0 / 32.0).round()
}

pub fn width(painter: &Painter, height: f32, status: &Status) -> Result<f32> {
    Ok(painter.measure(&items(status, status.parts.len().max(1), false))? + pad(height) * 2.0)
}

fn items(status: &Status, count: usize, light: bool) -> Vec<Item> {
    let (ink, ink2, track) = match status.tone {
        Tone::Calm if light => (LIGHT_INK, LIGHT_INK2, LIGHT_TRACK),
        Tone::Calm => (INK, INK2, TRACK),
        Tone::Attention => (DARK, DARK2, DARK_TRACK),
        Tone::Success => (FOREST, FOREST2, DARK_TRACK),
        Tone::Alert => (INK, RED_INK2, RED_TRACK),
    };
    let calm = status.tone == Tone::Calm;
    let mut segment = 0;
    let mut drawn = Vec::new();
    for part in status.parts.iter().take(count) {
        let item = draw_part(part, calm, ink, ink2, track);
        if *part == Part::Divider {
            segment += 1;
            if status.owner(segment) != status.owner(segment - 1) {
                drawn.push(Item::Gap(SEAM));
                continue;
            }
            drawn.push(item);
            continue;
        }
        if !status.is_old(segment) {
            drawn.push(item);
            continue;
        }
        drawn.push(item.faded(OLD_INK));
    }
    drawn
}

pub fn draw_glyph(glyph: &Glyph, color: Rgba) -> Item {
    match glyph {
        Glyph::Icon(icon) => Item::Icon(icon.clone(), color),
        Glyph::Spark => Item::Mark(color),
        Glyph::Star => Item::Star(color),
        Glyph::Check => Item::Check(color),
        Glyph::Clock => Item::Clock(color),
        Glyph::Calendar => Item::Calendar(color),
        Glyph::Chart => Item::Chart(color),
        Glyph::Music => Item::Music(color),
        Glyph::Mic => Item::Mic(color),
    }
}

pub fn glyph_ink(accent: Rgba, ink: Rgba) -> Rgba {
    if accent.0.min(accent.1).min(accent.2) < PALE {
        return accent;
    }
    ink
}

pub fn draw_part(part: &Part, calm: bool, ink: Rgba, ink2: Rgba, track: Rgba) -> Item {
    match part {
        Part::Glyph(glyph, accent) => draw_glyph(glyph, if calm { glyph_ink(*accent, ink) } else { ink }),
        Part::Usage(value) => {
            let fill = if calm && *value >= USAGE_WARN { LIMIT_RED } else { ink };
            Item::Ring { value: *value, track, fill }
        }
        Part::Progress(value) => Item::Ring { value: *value, track, fill: ink },
        Part::Title(text) => Item::Text { text: text.clone(), bold: true, color: ink },
        Part::Detail(text) => Item::Text { text: text.clone(), bold: false, color: ink2 },
        Part::Beacon => Item::Slot(7.0),
        Part::Count(more) => Item::Text { text: format!("+{more}"), bold: false, color: ink2 },
        Part::Buttons(buttons) => Item::Buttons(buttons.iter().map(|button| (button.symbol, button_ink(button, ink))).collect()),
        Part::Divider => Item::Rule(divider(track)),
    }
}

fn button_ink(button: &Button, ink: Rgba) -> Rgba {
    if button.live {
        return ink;
    }
    Rgba(ink.0, ink.1, ink.2, ink.3 * DEAD_BUTTON)
}

fn divider(track: Rgba) -> Rgba {
    Rgba(track.0, track.1, track.2, track.3 * DIVIDER_WEIGHT)
}

pub fn tint(tone: Tone) -> Option<(Rgba, f32)> {
    match tone {
        Tone::Attention => Some((Rgba(1.0, 0.831, 0.361, 1.0), 1.0)),
        Tone::Success => Some((Rgba(0.188, 0.820, 0.345, 1.0), 1.0)),
        Tone::Alert => Some((Rgba(0.820, 0.165, 0.212, 1.0), 1.0)),
        Tone::Calm => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_items_switch_ink_between_dark_and_light_taskbars() {
        let status = Status::new(Tone::Calm, vec![Part::Title("Ready".into())]);
        let dark = items(&status, 1, false);
        let light = items(&status, 1, true);
        let Item::Text { color: dark_ink, .. } = &dark[0] else { panic!("expected title text") };
        let Item::Text { color: light_ink, .. } = &light[0] else { panic!("expected title text") };
        assert_eq!(*dark_ink, INK);
        assert_eq!(*light_ink, LIGHT_INK);
    }

    #[test]
    fn a_white_glyph_takes_the_ink_of_a_light_marble_and_a_logo_keeps_its_colour() {
        let orange = Rgba(0.851, 0.467, 0.341, 1.0);
        let status = Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Clock, INK), Part::Glyph(Glyph::Spark, orange)]);
        let light = items(&status, 2, true);
        let dark = items(&status, 2, false);
        assert!(matches!(light[0], Item::Clock(color) if color == LIGHT_INK));
        assert!(matches!(dark[0], Item::Clock(color) if color == INK));
        assert!(matches!(light[1], Item::Mark(color) if color == orange));
    }

    #[test]
    fn dividers_are_raised_fill_on_neutral_glass_and_lighter_than_the_ring_on_state_glass() {
        let parts = vec![Part::Title("a".into()), Part::Divider, Part::Title("b".into())];
        let calm = items(&Status::new(Tone::Calm, parts.clone()), 3, false);
        let Item::Rule(rule) = &calm[1] else { panic!("expected a divider") };
        assert_eq!((rule.0, rule.1, rule.2), (1.0, 1.0, 1.0));
        assert!((rule.3 - 0.15).abs() < 1e-6, "neutral divider alpha {}", rule.3);
        for (tone, track) in [(Tone::Attention, DARK_TRACK), (Tone::Success, DARK_TRACK), (Tone::Alert, RED_TRACK)] {
            let tinted = items(&Status::new(tone, parts.clone()), 3, false);
            let Item::Rule(rule) = &tinted[1] else { panic!("expected a divider") };
            assert_eq!((rule.0, rule.1, rule.2), (track.0, track.1, track.2));
            assert!(rule.3 < track.3, "{tone:?} divider alpha {} not under its ring track {}", rule.3, track.3);
        }
    }

    #[test]
    fn an_old_segment_draws_at_half_ink_and_its_neighbours_stay_full() {
        let fresh = Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Chart, LIMIT_RED), Part::Title("a".into())]);
        let old = Status::new(Tone::Calm, vec![Part::Title("b".into()), Part::Divider, Part::Title("c".into())]).aged();
        let drawn = items(&Status::join([fresh, old]), 6, false);
        let Item::Chart(glyph) = &drawn[0] else { panic!("expected the chart glyph") };
        let Item::Text { color: a, .. } = &drawn[1] else { panic!("expected the first title") };
        let Item::Text { color: b, .. } = &drawn[3] else { panic!("expected the old title") };
        let Item::Rule(rule) = &drawn[4] else { panic!("expected the old member's own divider") };
        assert_eq!((*glyph, *a), (LIMIT_RED, INK));
        assert!((rule.3 - 0.15).abs() < 1e-6, "the divider stays as it was: {}", rule.3);
        assert_eq!(*b, Rgba(INK.0, INK.1, INK.2, INK.3 * OLD_INK));
    }

    #[test]
    fn merged_members_part_at_a_seam_and_one_member_s_segments_keep_their_divider() {
        let clocks = Status::new(Tone::Calm, vec![Part::Title("Lisbon".into()), Part::Divider, Part::Title("Tokyo".into())]);
        let claude = Status::new(Tone::Calm, vec![Part::Title("5h".into())]);
        let drawn = items(&Status::join([clocks, claude]), 5, false);
        assert!(matches!(drawn[1], Item::Rule(_)), "one member's cities keep their divider");
        assert!(matches!(drawn[3], Item::Gap(width) if width == SEAM), "two members part at a seam");
    }

    #[test]
    fn semantic_tints_are_solid_like_the_homepage_marbles() {
        assert!(tint(Tone::Calm).is_none());
        for tone in [Tone::Attention, Tone::Success, Tone::Alert] {
            let (_, alpha) = tint(tone).expect("semantic tone needs a tint");
            assert_eq!(alpha, 1.0, "{tone:?}");
        }
    }

    #[test]
    fn holder_offset_lands_on_whole_pixels_for_odd_and_even_lines() {
        for (width, height) in [(194.0, 20.0), (195.0, 21.0), (16.0, 26.0), (213.0, 25.0)] {
            let offset = holder_offset(Vector2::new(width + 20.0, height + 20.0));
            assert_eq!(offset.X.fract(), 0.0, "fractional x for {width}: {offset:?}");
            assert_eq!(offset.Y.fract(), 0.0, "fractional y for {height}: {offset:?}");
            assert_eq!(offset.Z, 0.0);
        }
    }
}
