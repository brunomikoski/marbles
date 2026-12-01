use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::core::{h, Interface, Result};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionPropertySet, Compositor, ContainerVisual, ExpressionAnimation, ShapeVisual,
    SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{Item, Painter, Rgba};
use crate::glass::{argb, ms, rgb, Glass, Motion};
use crate::status::{Glyph, Part, Status, Tone};

const LEAVE_AFTER: Duration = Duration::from_millis(400);
const USAGE_WARN: f32 = 0.8;

pub const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
pub const INK2: Rgba = Rgba(0.922, 0.922, 0.961, 0.74);
const RED_INK2: Rgba = Rgba(1.0, 1.0, 1.0, 0.88);
pub const DARK: Rgba = Rgba(0.0, 0.0, 0.0, 0.86);
const DARK2: Rgba = Rgba(0.0, 0.0, 0.0, 0.74);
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
    holder: ContainerVisual,
    width: f32,
    dot: Option<ShapeVisual>,
}

pub struct Island {
    comp: Compositor,
    painter: Rc<Painter>,
    motion: Motion,
    body: ContainerVisual,
    rim: ShapeVisual,
    place: ExpressionAnimation,
    anchor: CompositionPropertySet,
    tint: SpriteVisual,
    tint_brush: CompositionColorBrush,
    view: Option<View>,
    leaving: Vec<(ContainerVisual, Instant)>,
    status: Status,
    form: Form,
    tinted: bool,
    height: f32,
    pad: f32,
    line_h: f32,
    scale: f32,
    pub quiet: bool,
}

impl Island {
    pub fn new(comp: &Compositor, painter: Rc<Painter>, scale: f32, height: f32, status: Status) -> Result<Self> {
        let pad = (height * 14.0 / 32.0).round();
        let mut line_h = painter.line_height();
        if (height - line_h) as i32 % 2 != 0 {
            line_h += 1.0;
        }
        let glass = Glass::new(comp, height / 2.0, scale, argb(56, 0, 0, 0))?;
        glass.body.SetSize(Vector2::new(height, height))?;
        let anchor = comp.CreatePropertySet()?;
        anchor.InsertScalar(h!("x"), 1.0)?;
        let place = comp.CreateExpressionAnimationWithExpression(h!(
            "Vector3((host.Size.X - this.Target.Size.X) * anchor.x, (host.Size.Y - this.Target.Size.Y) * 0.5, 0)"
        ))?;
        place.SetReferenceParameter(h!("anchor"), &anchor)?;
        let tint_brush = comp.CreateColorBrushWithColor(rgb(255, 212, 92))?;
        let tint = glass.layer(&tint_brush.cast()?)?;
        tint.SetOpacity(0.0)?;
        Ok(Self {
            comp: comp.clone(),
            painter,
            motion: Motion::new(comp)?,
            body: glass.body,
            rim: glass.rim,
            place,
            anchor,
            tint,
            tint_brush,
            view: None,
            leaving: Vec::new(),
            status,
            form: Form::Wide,
            tinted: false,
            height,
            pad,
            line_h,
            scale,
            quiet: false,
        })
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn wide_width(&self, status: &Status) -> Result<f32> {
        Ok(self.painter.measure(&items(status, Form::Wide))? + self.pad * 2.0)
    }

    pub fn attach(&mut self, root: &ContainerVisual) -> Result<()> {
        root.Children()?.InsertAtTop(&self.body)?;
        self.place.SetReferenceParameter(h!("host"), root)?;
        self.body.StartAnimation(h!("Offset"), &self.place)
    }

    pub fn show(&mut self, status: Status, form: Form) -> Result<()> {
        if self.view.is_some() && status == self.status && form == self.form {
            return Ok(());
        }
        let first = self.view.is_none();
        let pop = status.tone != self.status.tone || form != self.form;
        let retint = first || status.tone != self.status.tone;
        self.status = status;
        self.form = form;
        let x = if form == Form::Wide { 1.0 } else { 0.5 };
        self.anchor.InsertScalar(h!("x"), x)?;

        let new = self.render()?;
        let target = self.target_width(&new);
        match self.view.take() {
            None => {
                new.holder.SetOpacity(1.0)?;
                self.body.SetSize(Vector2::new(target, self.height))?;
            }
            Some(old) => {
                self.motion.fade(&old.holder.cast()?, 0.0, 100, 0)?;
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
                self.motion.spring(&self.body.cast()?, h!("Size.X"), target, 0.46, 0.78)?;
                self.leaving.push((old.holder, Instant::now()));
            }
        }
        if retint {
            self.retint()?;
        }
        if let Some(dot) = &new.dot {
            self.pulse(dot)?;
        }
        self.view = Some(new);
        self.sweep()
    }

    fn render(&self) -> Result<View> {
        let list = items(&self.status, self.form);
        let line = self.painter.line(&list, self.line_h)?;
        let holder = self.comp.CreateContainerVisual()?;
        holder.SetSize(Vector2::new(line.width, line.height))?;
        holder.SetAnchorPoint(Vector2::new(0.5, 0.5))?;
        holder.SetRelativeOffsetAdjustment(Vector3::new(0.5, 0.5, 0.0))?;
        holder.SetCenterPoint(Vector3::new(line.width / 2.0, line.height / 2.0, 0.0))?;
        holder.SetOpacity(0.0)?;
        let sprite = self.comp.CreateSpriteVisual()?;
        sprite.SetBrush(&self.comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
        sprite.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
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
            v.SetOffset(Vector3::new(line.slot_x, ((line.height - r * 2.0) / 2.0).round(), 0.0))?;
            v.SetCenterPoint(Vector3::new(r, r, 0.0))?;
            v.Shapes()?.Append(&fill)?;
            holder.Children()?.InsertAtTop(&v)?;
            dot = Some(v);
        }
        self.body.Children()?.InsertBelow(&holder, &self.rim)?;
        Ok(View { holder, width: line.width, dot })
    }

    fn retint(&mut self) -> Result<()> {
        match tint(self.status.tone) {
            Some((color, strength)) => {
                if self.tinted {
                    let change = self.comp.CreateColorKeyFrameAnimation()?;
                    change.InsertKeyFrame(1.0, color)?;
                    change.SetDuration(ms(300))?;
                    self.tint_brush.StartAnimation(h!("Color"), &change)?;
                } else {
                    self.tint_brush.SetColor(color)?;
                }
                self.motion.spring(&self.tint.cast()?, h!("Opacity"), strength, 0.4, 1.0)?;
                self.tinted = true;
            }
            None => {
                self.motion.spring(&self.tint.cast()?, h!("Opacity"), 0.0, 0.4, 1.0)?;
                self.tinted = false;
            }
        }
        Ok(())
    }

    fn sweep(&mut self) -> Result<()> {
        let children = self.body.Children()?;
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

fn items(status: &Status, form: Form) -> Vec<Item> {
    let (ink, ink2, track) = match status.tone {
        Tone::Calm => (INK, INK2, TRACK),
        Tone::Attention | Tone::Success => (DARK, DARK2, DARK_TRACK),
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
                Glyph::Check => Item::Check(color),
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
    }
}

fn tint(tone: Tone) -> Option<(Color, f32)> {
    match tone {
        Tone::Attention => Some((rgb(255, 212, 92), 0.96)),
        Tone::Success => Some((rgb(48, 209, 88), 0.88)),
        Tone::Alert => Some((rgb(200, 32, 42), 0.88)),
        Tone::Calm => None,
    }
}
