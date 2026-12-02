use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::core::{h, Interface, Result};
use windows::UI::Composition::{CompositionEffectBrush, Compositor, ContainerVisual, LayerVisual, ShapeVisual};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{Item, Painter, Rgba};
use crate::glass::{argb, ms, Blur, Motion, BLUR_AMOUNT};
use crate::status::{Glyph, Part, Status, Tone};

const LEAVE_AFTER: Duration = Duration::from_millis(400);
const SWAP_BLUR: f32 = 5.0;
const BLUR_ROOM: f32 = 10.0;
const USAGE_WARN: f32 = 0.8;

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Wide,
    Compact,
}

struct View {
    holder: LayerVisual,
    blur: CompositionEffectBrush,
    width: f32,
    dot: Option<ShapeVisual>,
}

pub struct Island {
    comp: Compositor,
    painter: Rc<Painter>,
    motion: Motion,
    blur: Blur,
    content: ContainerVisual,
    view: Option<View>,
    leaving: Vec<(LayerVisual, Instant)>,
    status: Status,
    form: Form,
    width: f32,
    height: f32,
    pad: f32,
    line_h: f32,
    scale: f32,
    light: bool,
    pub quiet: bool,
}

impl Island {
    pub fn new(comp: &Compositor, painter: Rc<Painter>, scale: f32, height: f32, status: Status, light: bool) -> Result<Self> {
        let pad = (height * 14.0 / 32.0).round();
        let mut line_h = painter.line_height();
        if (height - line_h) as i32 % 2 != 0 {
            line_h += 1.0;
        }
        let content = comp.CreateContainerVisual()?;
        content.SetSize(Vector2::new(height, height))?;
        Ok(Self {
            comp: comp.clone(),
            painter,
            motion: Motion::new(comp)?,
            blur: Blur::new(comp)?,
            content,
            view: None,
            leaving: Vec::new(),
            status,
            form: Form::Wide,
            width: height,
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

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn content(&self) -> &ContainerVisual {
        &self.content
    }

    pub fn wide_width(&self, status: &Status) -> Result<f32> {
        Ok(self.painter.measure(&items(status, Form::Wide, self.light))? + self.pad * 2.0)
    }

    pub fn show(&mut self, status: Status, form: Form) -> Result<()> {
        if self.view.is_some() && status == self.status && form == self.form {
            return Ok(());
        }
        let pop = status.tone != self.status.tone || form != self.form;
        self.status = status;
        self.form = form;

        let new = self.render()?;
        self.width = self.target_width(&new);
        match self.view.take() {
            None => {
                new.holder.SetOpacity(1.0)?;
                new.blur.Properties()?.InsertScalar(BLUR_AMOUNT, 0.0)?;
            }
            Some(old) => {
                self.motion.fade(&old.holder.cast()?, 0.0, 100, 0)?;
                self.motion.glide(&old.blur.cast()?, BLUR_AMOUNT, SWAP_BLUR * self.scale, 100, 0)?;
                if pop {
                    let shrink = self.comp.CreateVector3KeyFrameAnimation()?;
                    shrink.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(0.9, 0.9, 1.0), &self.motion.ease)?;
                    shrink.SetDuration(ms(150))?;
                    old.holder.StartAnimation(h!("Scale"), &shrink)?;
                    new.holder.SetScale(Vector3::new(0.9, 0.9, 1.0))?;
                    self.motion.spring(&new.holder.cast()?, h!("Scale.X"), 1.0, 0.38, 0.62)?;
                    self.motion.spring(&new.holder.cast()?, h!("Scale.Y"), 1.0, 0.38, 0.62)?;
                }
                self.motion.fade(&new.holder.cast()?, 1.0, 220, 60)?;
                self.motion.glide(&new.blur.cast()?, BLUR_AMOUNT, 0.0, 220, 60)?;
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
        let list = items(&self.status, self.form, self.light);
        let line = self.painter.line(&list, self.line_h)?;
        let room = (BLUR_ROOM * self.scale).ceil();
        let size = Vector2::new(line.width + room * 2.0, line.height + room * 2.0);
        let holder = self.comp.CreateLayerVisual()?;
        holder.SetSize(size)?;
        holder.SetAnchorPoint(Vector2::new(0.5, 0.5))?;
        holder.SetRelativeOffsetAdjustment(Vector3::new(0.5, 0.5, 0.0))?;
        holder.SetCenterPoint(Vector3::new(size.X / 2.0, size.Y / 2.0, 0.0))?;
        holder.SetOpacity(0.0)?;
        let blur = self.blur.brush(SWAP_BLUR * self.scale)?;
        holder.SetEffect(&blur)?;
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        sprite.SetSize(Vector2::new(line.width, line.height))?;
        sprite.SetOffset(Vector3::new(room, room, 0.0))?;
        holder.Children()?.InsertAtTop(&sprite)?;
        let mut dot = None;
        if list.iter().any(|item| matches!(item, Item::Slot(_))) {
            let r = (3.5 * self.scale).round();
            let circle = self.comp.CreateEllipseGeometry()?;
            circle.SetCenter(Vector2::new(r, r))?;
            circle.SetRadius(Vector2::new(r, r))?;
            let fill = self.comp.CreateSpriteShapeWithGeometry(&circle)?;
            fill.SetFillBrush(&self.comp.CreateColorBrushWithColor(argb(219, 0, 0, 0))?)?;
            let v = self.comp.CreateShapeVisual()?;
            v.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
            v.SetOffset(Vector3::new(room + line.slot_x, room + ((line.height - r * 2.0) / 2.0).round(), 0.0))?;
            v.SetCenterPoint(Vector3::new(r, r, 0.0))?;
            v.Shapes()?.Append(&fill)?;
            holder.Children()?.InsertAtTop(&v)?;
            dot = Some(v);
        }
        self.content.Children()?.InsertAtTop(&holder)?;
        Ok(View { holder, blur, width: line.width, dot })
    }

    fn sweep(&mut self) -> Result<()> {
        let children = self.content.Children()?;
        let mut kept = Vec::new();
        for (holder, at) in self.leaving.drain(..) {
            if at.elapsed() < LEAVE_AFTER {
                kept.push((holder, at));
                continue;
            }
            children.Remove(&holder)?;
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

    fn target_width(&self, view: &View) -> f32 {
        match self.form {
            Form::Wide => view.width + self.pad * 2.0,
            Form::Compact => self.height,
        }
    }
}

fn items(status: &Status, form: Form, light: bool) -> Vec<Item> {
    let (ink, ink2, track) = match status.tone {
        Tone::Calm if light => (LIGHT_INK, LIGHT_INK2, LIGHT_TRACK),
        Tone::Calm => (INK, INK2, TRACK),
        Tone::Attention => (DARK, DARK2, DARK_TRACK),
        Tone::Success => (FOREST, FOREST2, DARK_TRACK),
        Tone::Alert => (INK, RED_INK2, RED_TRACK),
    };
    let calm = status.tone == Tone::Calm;
    let count = if form == Form::Wide { status.parts.len() } else { 1 };
    status.parts.iter().take(count).map(|part| draw_part(part, calm, ink, ink2, track)).collect()
}

pub fn draw_part(part: &Part, calm: bool, ink: Rgba, ink2: Rgba, track: Rgba) -> Item {
    match part {
        Part::Glyph(glyph, accent) => {
            let color = if calm { *accent } else { ink };
            match glyph {
                Glyph::Spark => Item::Mark(color),
                Glyph::Star => Item::Star(color),
                Glyph::Check => Item::Check(color),
                Glyph::Clock => Item::Clock(color),
                Glyph::Calendar => Item::Calendar(color),
                Glyph::Chart => Item::Chart(color),
            }
        }
        Part::Usage(value) => {
            let fill = if calm && *value >= USAGE_WARN { LIMIT_RED } else { ink };
            Item::Ring { value: *value, track, fill }
        }
        Part::Progress(value) => Item::Ring { value: *value, track, fill: ink },
        Part::Title(text) => Item::Text { text: text.clone(), bold: true, color: ink },
        Part::Detail(text) => Item::Text { text: text.clone(), bold: false, color: ink2 },
        Part::Beacon => Item::Slot(7.0),
        Part::Count(more) => Item::Text { text: format!("+{more}"), bold: false, color: ink2 },
        Part::Divider => Item::Rule(track),
    }
}

pub fn tint(tone: Tone) -> Option<(Rgba, f32)> {
    match tone {
        Tone::Attention => Some((Rgba(0.992, 0.824, 0.341, 1.0), 0.86)),
        Tone::Success => Some((Rgba(0.220, 0.835, 0.380, 1.0), 0.84)),
        Tone::Alert => Some((Rgba(0.820, 0.165, 0.212, 1.0), 0.86)),
        Tone::Calm => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_items_switch_ink_between_dark_and_light_taskbars() {
        let status = Status::new(Tone::Calm, vec![Part::Title("Ready".into())]);
        let dark = items(&status, Form::Wide, false);
        let light = items(&status, Form::Wide, true);
        let Item::Text { color: dark_ink, .. } = &dark[0] else { panic!("expected title text") };
        let Item::Text { color: light_ink, .. } = &light[0] else { panic!("expected title text") };
        assert_eq!(*dark_ink, INK);
        assert_eq!(*light_ink, LIGHT_INK);
    }

    #[test]
    fn semantic_tints_stay_translucent_enamel() {
        assert!(tint(Tone::Calm).is_none());
        for tone in [Tone::Attention, Tone::Success, Tone::Alert] {
            let (_, alpha) = tint(tone).expect("semantic tone needs enamel tint");
            assert!(alpha > 0.80 && alpha < 0.90);
        }
    }
}
