use windows::core::{h, Interface, Result, HSTRING};
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionEasingFunction, CompositionObject, Compositor, ContainerVisual,
    ExpressionAnimation, ShapeVisual, SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{Item, Painter, Rgba};

const TEMPO: f32 = 0.72;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const INK2: Rgba = Rgba(0.922, 0.922, 0.961, 0.74);
const RED_INK2: Rgba = Rgba(1.0, 1.0, 1.0, 0.88);
const DARK: Rgba = Rgba(0.0, 0.0, 0.0, 0.86);
const DARK2: Rgba = Rgba(0.0, 0.0, 0.0, 0.74);
const CLAUDE: Rgba = Rgba(0.851, 0.467, 0.341, 1.0);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const TRACK: Rgba = Rgba(1.0, 1.0, 1.0, 0.2);
const RED_TRACK: Rgba = Rgba(1.0, 1.0, 1.0, 0.3);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Idle,
    Waiting,
    DoneLit,
    Done,
    Blocked,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Wide,
    Compact,
}

impl State {
    const ALL: [State; 5] = [State::Idle, State::Waiting, State::DoneLit, State::Done, State::Blocked];

    pub fn next(self) -> State {
        match self {
            State::Idle => State::Waiting,
            State::Waiting => State::DoneLit,
            State::DoneLit | State::Done => State::Blocked,
            State::Blocked => State::Idle,
        }
    }

    pub fn alerts(self) -> bool {
        matches!(self, State::Waiting | State::DoneLit | State::Blocked)
    }

    fn tint(self) -> Option<(Color, f32)> {
        match self {
            State::Waiting => Some((rgb(255, 212, 92), 0.96)),
            State::DoneLit => Some((rgb(48, 209, 88), 0.88)),
            State::Blocked => Some((rgb(200, 32, 42), 0.88)),
            State::Idle | State::Done => None,
        }
    }

    fn items(self) -> Vec<Item> {
        match self {
            State::Idle => vec![
                Item::Mark(CLAUDE),
                Item::Text { text: "5h", bold: false, color: INK2 },
                Item::Text { text: "62%", bold: true, color: INK },
                Item::Ring { value: 0.62, track: TRACK, fill: INK },
            ],
            State::Waiting => vec![
                Item::Mark(DARK),
                Item::Text { text: "Needs you", bold: true, color: DARK },
                Item::Slot(7.0),
            ],
            State::DoneLit => vec![
                Item::Check(DARK),
                Item::Text { text: "superlativos", bold: true, color: DARK },
                Item::Text { text: "done in 4m 12s", bold: false, color: DARK2 },
            ],
            State::Done => vec![
                Item::Check(GREEN),
                Item::Text { text: "superlativos", bold: true, color: INK },
                Item::Text { text: "done in 4m 12s", bold: false, color: INK2 },
            ],
            State::Blocked => vec![
                Item::Ring { value: 1.0, track: RED_TRACK, fill: INK },
                Item::Text { text: "Limit reached", bold: true, color: INK },
                Item::Text { text: "resets 14:15", bold: false, color: RED_INK2 },
            ],
        }
    }
}

struct View {
    state: State,
    form: Form,
    holder: ContainerVisual,
    width: f32,
    dot: Option<ShapeVisual>,
}

pub struct Island {
    comp: Compositor,
    body: ContainerVisual,
    place: ExpressionAnimation,
    tint: SpriteVisual,
    tint_brush: CompositionColorBrush,
    ease: CompositionEasingFunction,
    views: Vec<View>,
    state: State,
    form: Form,
    tinted: bool,
    height: f32,
    pad: f32,
    pub quiet: bool,
}

impl Island {
    pub fn new(comp: &Compositor, painter: &Painter, scale: f32, height: f32) -> Result<Self> {
        let pad = (height * 14.0 / 32.0).round();
        let mut line_h = painter.line_height();
        if (height - line_h) as i32 % 2 != 0 {
            line_h += 1.0;
        }
        let body = comp.CreateContainerVisual()?;
        body.SetSize(Vector2::new(height, height))?;
        let place = comp.CreateExpressionAnimationWithExpression(h!(
            "Vector3((winW - this.Target.Size.X) * ax, (winH - this.Target.Size.Y) * 0.5, 0)"
        ))?;

        let shape = comp.CreateRoundedRectangleGeometry()?;
        shape.SetCornerRadius(Vector2::new(height / 2.0, height / 2.0))?;
        bind_size(comp, &shape.cast()?, &body, 0.0)?;
        body.SetClip(&comp.CreateGeometricClipWithGeometry(&shape)?)?;

        let layer = |brush: &windows::UI::Composition::CompositionBrush| -> Result<SpriteVisual> {
            let v = comp.CreateSpriteVisual()?;
            v.SetBrush(brush)?;
            v.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
            body.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        layer(&comp.CreateColorBrushWithColor(argb(56, 0, 0, 0))?.cast()?)?;
        let sheen = comp.CreateLinearGradientBrush()?;
        sheen.SetStartPoint(Vector2::new(0.0, 0.0))?;
        sheen.SetEndPoint(Vector2::new(0.0, 1.0))?;
        sheen.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(30, 255, 255, 255))?)?;
        sheen.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.55, argb(0, 255, 255, 255))?)?;
        layer(&sheen.cast()?)?;
        let tint_brush = comp.CreateColorBrushWithColor(rgb(255, 212, 92))?;
        let tint = layer(&tint_brush.cast()?)?;
        tint.SetOpacity(0.0)?;

        let mut views = Vec::new();
        for state in State::ALL {
            let items = state.items();
            let compact: Vec<Item> = items.iter().take(1).map(copy_item).collect();
            for (form, list) in [(Form::Wide, items), (Form::Compact, compact)] {
                let line = painter.line(&list, line_h)?;
                let holder = comp.CreateContainerVisual()?;
                holder.SetSize(Vector2::new(line.width, line.height))?;
                holder.SetAnchorPoint(Vector2::new(0.5, 0.5))?;
                holder.SetRelativeOffsetAdjustment(Vector3::new(0.5, 0.5, 0.0))?;
                holder.SetCenterPoint(Vector3::new(line.width / 2.0, line.height / 2.0, 0.0))?;
                holder.SetOpacity(0.0)?;
                let sprite = comp.CreateSpriteVisual()?;
                sprite.SetBrush(&comp.CreateSurfaceBrushWithSurface(&line.surface)?)?;
                sprite.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
                holder.Children()?.InsertAtTop(&sprite)?;
                let mut dot = None;
                if form == Form::Wide && state == State::Waiting {
                    let r = (3.5 * scale).round();
                    let circle = comp.CreateEllipseGeometry()?;
                    circle.SetCenter(Vector2::new(r, r))?;
                    circle.SetRadius(Vector2::new(r, r))?;
                    let fill = comp.CreateSpriteShapeWithGeometry(&circle)?;
                    fill.SetFillBrush(&comp.CreateColorBrushWithColor(argb(219, 0, 0, 0))?)?;
                    let v = comp.CreateShapeVisual()?;
                    v.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
                    v.SetOffset(Vector3::new(line.slot_x, ((line.height - r * 2.0) / 2.0).round(), 0.0))?;
                    v.SetCenterPoint(Vector3::new(r, r, 0.0))?;
                    v.Shapes()?.Append(&fill)?;
                    holder.Children()?.InsertAtTop(&v)?;
                    dot = Some(v);
                }
                body.Children()?.InsertAtTop(&holder)?;
                views.push(View { state, form, holder, width: line.width, dot });
            }
        }

        let thickness = scale.max(1.0).round();
        let rim_shape = comp.CreateRoundedRectangleGeometry()?;
        rim_shape.SetCornerRadius(Vector2::new((height - thickness) / 2.0, (height - thickness) / 2.0))?;
        rim_shape.SetOffset(Vector2::new(thickness / 2.0, thickness / 2.0))?;
        bind_size(comp, &rim_shape.cast()?, &body, thickness)?;
        let stroke = comp.CreateLinearGradientBrush()?;
        stroke.SetStartPoint(Vector2::new(0.0, 0.0))?;
        stroke.SetEndPoint(Vector2::new(0.0, 1.0))?;
        for (offset, alpha) in [(0.0, 150u8), (0.5, 26), (1.0, 46)] {
            stroke.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(offset, argb(alpha, 255, 255, 255))?)?;
        }
        let rim_line = comp.CreateSpriteShapeWithGeometry(&rim_shape)?;
        rim_line.SetStrokeBrush(&stroke)?;
        rim_line.SetStrokeThickness(thickness)?;
        let rim = comp.CreateShapeVisual()?;
        rim.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        rim.Shapes()?.Append(&rim_line)?;
        body.Children()?.InsertAtTop(&rim)?;

        let ease = comp
            .CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?
            .cast()?;
        Ok(Self {
            comp: comp.clone(),
            body,
            place,
            tint,
            tint_brush,
            ease,
            views,
            state: State::Idle,
            form: Form::Wide,
            tinted: false,
            height,
            pad,
            quiet: false,
        })
    }

    pub fn wide_width(&self) -> f32 {
        self.views
            .iter()
            .filter(|v| v.form == Form::Wide)
            .map(|v| v.width + self.pad * 2.0)
            .fold(0.0, f32::max)
    }

    pub fn height(&self) -> f32 {
        self.height
    }

    pub fn attach(&mut self, root: &ContainerVisual, form: Form, win: (f32, f32)) -> Result<()> {
        self.body.Children()?.InsertAtBottom(&{
            let v = self.comp.CreateSpriteVisual()?;
            v.SetBrush(&self.comp.CreateHostBackdropBrush()?)?;
            v.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
            v
        })?;
        root.Children()?.InsertAtTop(&self.body)?;
        self.form = form;
        self.set_window(win)?;
        self.body.StartAnimation(h!("Offset"), &self.place)?;
        let view = self.view(self.state, self.form);
        view.holder.SetOpacity(1.0)?;
        self.body.SetSize(Vector2::new(self.target_width(view), self.height))?;
        Ok(())
    }

    pub fn set_window(&self, win: (f32, f32)) -> Result<()> {
        let ax = if self.form == Form::Wide { 1.0 } else { 0.5 };
        self.place.SetScalarParameter(h!("winW"), win.0)?;
        self.place.SetScalarParameter(h!("winH"), win.1)?;
        self.place.SetScalarParameter(h!("ax"), ax)?;
        Ok(())
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn show(&mut self, state: State) -> Result<()> {
        let prev = (self.state, self.form);
        self.state = state;
        self.swap(prev)
    }

    pub fn set_form(&mut self, form: Form, win: (f32, f32)) -> Result<()> {
        let prev = (self.state, self.form);
        self.form = form;
        self.set_window(win)?;
        self.swap(prev)
    }

    fn swap(&mut self, prev: (State, Form)) -> Result<()> {
        if prev == (self.state, self.form) {
            return Ok(());
        }
        let old = self.view(prev.0, prev.1);
        self.fade(&old.holder.cast()?, 0.0, 100, 0)?;
        let shrink = self.comp.CreateVector3KeyFrameAnimation()?;
        shrink.InsertKeyFrameWithEasingFunction(1.0, Vector3::new(0.9, 0.9, 1.0), &self.ease)?;
        shrink.SetDuration(ms(150))?;
        old.holder.StartAnimation(h!("Scale"), &shrink)?;

        let new = self.view(self.state, self.form);
        new.holder.SetScale(Vector3::new(0.9, 0.9, 1.0))?;
        self.fade(&new.holder.cast()?, 1.0, 220, 60)?;
        self.spring(&new.holder.cast()?, h!("Scale.X"), 1.0, 0.38, 0.62)?;
        self.spring(&new.holder.cast()?, h!("Scale.Y"), 1.0, 0.38, 0.62)?;
        self.spring(&self.body.cast()?, h!("Size.X"), self.target_width(new), 0.46, 0.78)?;
        let dot = new.dot.clone();

        match self.state.tint() {
            Some((color, strength)) => {
                if self.tinted {
                    let change = self.comp.CreateColorKeyFrameAnimation()?;
                    change.InsertKeyFrame(1.0, color)?;
                    change.SetDuration(ms(300))?;
                    self.tint_brush.StartAnimation(h!("Color"), &change)?;
                } else {
                    self.tint_brush.SetColor(color)?;
                }
                self.spring(&self.tint.cast()?, h!("Opacity"), strength, 0.4, 1.0)?;
                self.tinted = true;
            }
            None => {
                self.spring(&self.tint.cast()?, h!("Opacity"), 0.0, 0.4, 1.0)?;
                self.tinted = false;
            }
        }

        if let Some(dot) = &dot {
            self.pulse(dot)?;
        }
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

    fn view(&self, state: State, form: Form) -> &View {
        self.views.iter().find(|v| v.state == state && v.form == form).unwrap()
    }

    fn target_width(&self, view: &View) -> f32 {
        match view.form {
            Form::Wide => view.width + self.pad * 2.0,
            Form::Compact => self.height,
        }
    }

    fn fade(&self, target: &CompositionObject, to: f32, duration: u32, delay: u32) -> Result<()> {
        let a = self.comp.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?;
        a.SetDuration(ms(duration))?;
        a.SetDelayTime(ms(delay))?;
        target.StartAnimation(h!("Opacity"), &a)
    }

    fn spring(&self, target: &CompositionObject, property: &HSTRING, to: f32, response: f32, damping: f32) -> Result<()> {
        let a = self.comp.CreateSpringScalarAnimation()?;
        a.SetFinalValue(&PropertyValue::CreateSingle(to)?.cast::<IReference<f32>>()?)?;
        a.SetDampingRatio(damping)?;
        // Composition's Period is 1/omega; the mock's response is 2*pi/omega.
        a.SetPeriod(TimeSpan { Duration: (response * TEMPO / std::f32::consts::TAU * 1e7) as i64 })?;
        target.StartAnimation(property, &a)
    }
}

fn bind_size(comp: &Compositor, target: &CompositionObject, host: &ContainerVisual, inset: f32) -> Result<()> {
    let size = comp.CreateExpressionAnimationWithExpression(h!("host.Size - Vector2(inset, inset)"))?;
    size.SetReferenceParameter(h!("host"), host)?;
    size.SetScalarParameter(h!("inset"), inset)?;
    target.StartAnimation(h!("Size"), &size)
}

fn copy_item(item: &Item) -> Item {
    match item {
        Item::Mark(c) => Item::Mark(*c),
        Item::Check(c) => Item::Check(*c),
        Item::Ring { value, track, fill } => Item::Ring { value: *value, track: *track, fill: *fill },
        Item::Text { text, bold, color } => Item::Text { text, bold: *bold, color: *color },
        Item::Slot(w) => Item::Slot(*w),
    }
}

fn ms(value: u32) -> TimeSpan {
    TimeSpan { Duration: value as i64 * 10_000 }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    argb(255, r, g, b)
}

fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}
