use windows::core::{h, Interface, Result, HSTRING};
use windows::Foundation::{IReference, PropertyValue, TimeSpan};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionBrush, CompositionEasingFunction, CompositionObject, Compositor, ContainerVisual, ShapeVisual,
    SpriteVisual,
};
use windows_numerics::Vector2;

use crate::draw::Rgba;

const TEMPO: f32 = 0.72;

pub struct Glass {
    pub body: ContainerVisual,
    pub rim: ShapeVisual,
    comp: Compositor,
}

impl Glass {
    pub fn new(comp: &Compositor, radius: f32, scale: f32, shade: Color) -> Result<Self> {
        let body = comp.CreateContainerVisual()?;
        let shape = comp.CreateRoundedRectangleGeometry()?;
        shape.SetCornerRadius(Vector2::new(radius, radius))?;
        bind_size(comp, &shape.cast()?, &body, 0.0)?;
        body.SetClip(&comp.CreateGeometricClipWithGeometry(&shape)?)?;

        let thickness = scale.max(1.0).round();
        let rim_shape = comp.CreateRoundedRectangleGeometry()?;
        let inner = radius - thickness / 2.0;
        rim_shape.SetCornerRadius(Vector2::new(inner, inner))?;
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

        let glass = Self { body, rim, comp: comp.clone() };
        glass.layer(&comp.CreateHostBackdropBrush()?.cast()?)?;
        glass.layer(&comp.CreateColorBrushWithColor(shade)?.cast()?)?;
        let sheen = comp.CreateLinearGradientBrush()?;
        sheen.SetStartPoint(Vector2::new(0.0, 0.0))?;
        sheen.SetEndPoint(Vector2::new(0.0, 1.0))?;
        sheen.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, argb(30, 255, 255, 255))?)?;
        sheen.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.55, argb(0, 255, 255, 255))?)?;
        glass.layer(&sheen.cast()?)?;
        Ok(glass)
    }

    pub fn layer(&self, brush: &CompositionBrush) -> Result<SpriteVisual> {
        let v = self.comp.CreateSpriteVisual()?;
        v.SetBrush(brush)?;
        v.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
        self.body.Children()?.InsertBelow(&v, &self.rim)?;
        Ok(v)
    }
}

pub struct Motion {
    comp: Compositor,
    pub ease: CompositionEasingFunction,
}

impl Motion {
    pub fn new(comp: &Compositor) -> Result<Self> {
        let ease = comp
            .CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?
            .cast()?;
        Ok(Self { comp: comp.clone(), ease })
    }

    pub fn fade(&self, target: &CompositionObject, to: f32, duration: u32, delay: u32) -> Result<()> {
        let a = self.comp.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?;
        a.SetDuration(ms(duration))?;
        a.SetDelayTime(ms(delay))?;
        target.StartAnimation(h!("Opacity"), &a)
    }

    pub fn spring(&self, target: &CompositionObject, property: &HSTRING, to: f32, response: f32, damping: f32) -> Result<()> {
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

pub fn ms(value: u32) -> TimeSpan {
    TimeSpan { Duration: value as i64 * 10_000 }
}

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    argb(255, r, g, b)
}

pub fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

pub fn color(c: Rgba) -> Color {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    argb(byte(c.3), byte(c.0), byte(c.1), byte(c.2))
}
