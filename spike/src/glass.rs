use std::sync::atomic::{AtomicU32, Ordering};

use windows::core::{h, implement, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Foundation::{IPropertyValue, IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BORDER_MODE_SOFT, D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED, D2D1_COMPOSITE_MODE_SOURCE_OVER,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1AlphaMask, CLSID_D2D1ColorMatrix, CLSID_D2D1Composite, CLSID_D2D1GammaTransfer, CLSID_D2D1GaussianBlur,
    D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
    GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
};
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionEasingFunction, CompositionEffectBrush, CompositionEffectFactory, CompositionEffectSourceParameter,
    CompositionObject, Compositor,
};
use windows_collections::IIterable;
use windows_numerics::Vector2;

use crate::draw::Rgba;

const TEMPO: f32 = 0.72;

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
        self.glide(target, h!("Opacity"), to, duration, delay)
    }

    pub fn glide(&self, target: &CompositionObject, property: &HSTRING, to: f32, duration: u32, delay: u32) -> Result<()> {
        let a = self.comp.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &self.ease)?;
        a.SetDuration(ms(duration))?;
        a.SetDelayTime(ms(delay))?;
        target.StartAnimation(property, &a)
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

pub const BLUR_AMOUNT: &HSTRING = h!("Blur.BlurAmount");

pub struct Blur {
    factory: CompositionEffectFactory,
}

impl Blur {
    pub fn new(comp: &Compositor) -> Result<Self> {
        let effect: IGraphicsEffect = blur(input("source")?, 0.0).cast()?;
        let animated = IIterable::<HSTRING>::from(vec![BLUR_AMOUNT.clone()]);
        Ok(Self { factory: comp.CreateEffectFactoryWithProperties(&effect, &animated)? })
    }

    pub fn brush(&self, amount: f32) -> Result<CompositionEffectBrush> {
        let brush = self.factory.CreateBrush()?;
        brush.Properties()?.InsertScalar(BLUR_AMOUNT, amount)?;
        Ok(brush)
    }
}

pub type Node = IGraphicsEffectSource;

pub fn input(name: &str) -> Result<Node> {
    CompositionEffectSourceParameter::Create(&HSTRING::from(name))?.cast()
}

pub fn blur(source: Node, deviation: f32) -> Node {
    let values = vec![
        Value::Float(deviation),
        Value::Uint(D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED.0 as u32),
        Value::Uint(D2D1_BORDER_MODE_SOFT.0 as u32),
    ];
    let named = &[("BlurAmount", D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32)];
    Effect { id: CLSID_D2D1GaussianBlur, name: HSTRING::from("Blur"), values, named, sources: vec![source] }.into()
}

pub fn gamma(source: Node, amplitude: f32, exponent: f32) -> Node {
    let mut values = Vec::new();
    for _ in 0..3 {
        values.extend([Value::Float(amplitude), Value::Float(exponent), Value::Float(0.0), Value::Bool(false)]);
    }
    values.extend([Value::Float(1.0), Value::Float(1.0), Value::Float(0.0), Value::Bool(true), Value::Bool(true)]);
    Effect { id: CLSID_D2D1GammaTransfer, name: unique("Gamma"), values, named: &[], sources: vec![source] }.into()
}

pub fn color_matrix(source: Node, matrix: [f32; 20]) -> Node {
    let values = vec![
        Value::Floats(matrix.to_vec()),
        Value::Uint(D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0 as u32),
        Value::Bool(true),
    ];
    Effect { id: CLSID_D2D1ColorMatrix, name: unique("Matrix"), values, named: &[], sources: vec![source] }.into()
}

pub fn alpha_mask(source: Node, mask: Node) -> Node {
    Effect { id: CLSID_D2D1AlphaMask, name: unique("Mask"), values: Vec::new(), named: &[], sources: vec![source, mask] }.into()
}

pub fn over(below: Node, above: Node) -> Node {
    let values = vec![Value::Uint(D2D1_COMPOSITE_MODE_SOURCE_OVER.0 as u32)];
    Effect { id: CLSID_D2D1Composite, name: unique("Over"), values, named: &[], sources: vec![below, above] }.into()
}

pub fn saturate(amount: f32, gain: f32) -> [f32; 20] {
    const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
    let mut m = [0.0; 20];
    for (from, luma) in LUMA.iter().enumerate() {
        for to in 0..3 {
            let own = if from == to { amount } else { 0.0 };
            m[from * 4 + to] = gain * (luma * (1.0 - amount) + own);
        }
    }
    m[15] = 1.0;
    m
}

fn unique(kind: &str) -> HSTRING {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    HSTRING::from(format!("{kind}{}", COUNT.fetch_add(1, Ordering::Relaxed)))
}

enum Value {
    Float(f32),
    Uint(u32),
    Bool(bool),
    Floats(Vec<f32>),
}

// Composition reads effects through Win2D's interop interface; this is Win2D's effect plumbing without Win2D.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    name: HSTRING,
    values: Vec<Value>,
    named: &'static [(&'static str, u32)],
    sources: Vec<Node>,
}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.clone())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(&self, name: &PCWSTR, index: *mut u32, mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        let name = unsafe { name.to_string() }.map_err(|_| windows::core::Error::from(E_INVALIDARG))?;
        let Some((_, at)) = self.named.iter().find(|(known, _)| *known == name) else {
            return Err(E_INVALIDARG.into());
        };
        unsafe {
            *index = *at;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        let Some(value) = self.values.get(index as usize) else {
            return Err(E_INVALIDARG.into());
        };
        let value = match value {
            Value::Float(v) => PropertyValue::CreateSingle(*v)?,
            Value::Uint(v) => PropertyValue::CreateUInt32(*v)?,
            Value::Bool(v) => PropertyValue::CreateBoolean(*v)?,
            Value::Floats(v) => PropertyValue::CreateSingleArray(v)?,
        };
        value.cast()
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        let Some(source) = self.sources.get(index as usize) else {
            return Err(E_INVALIDARG.into());
        };
        Ok(source.clone())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.len() as u32)
    }
}

pub fn ms(value: u32) -> TimeSpan {
    TimeSpan { Duration: value as i64 * 10_000 }
}

pub fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

pub fn color(c: Rgba) -> Color {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    argb(byte(c.3), byte(c.0), byte(c.1), byte(c.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(matrix: &[f32; 20], rgba: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0; 4];
        for (from, value) in rgba.iter().enumerate() {
            for (to, slot) in out.iter_mut().enumerate() {
                *slot += matrix[from * 4 + to] * value;
            }
        }
        out
    }

    fn near(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn saturating_by_one_leaves_a_colour_alone() {
        let colour = [0.2, 0.5, 0.9, 1.0];
        assert!(near(apply(&saturate(1.0, 1.0), colour), colour));
    }

    #[test]
    fn saturation_keeps_greys_grey() {
        for amount in [0.0, 1.35, 1.9] {
            let grey = [0.4, 0.4, 0.4, 1.0];
            assert!(near(apply(&saturate(amount, 1.0), grey), grey), "amount {amount}");
        }
    }

    #[test]
    fn saturation_pushes_a_hue_away_from_grey() {
        let out = apply(&saturate(1.9, 1.0), [0.6, 0.4, 0.4, 1.0]);
        assert!(out[0] > 0.6, "{out:?}");
        assert!(out[1] < 0.4, "{out:?}");
    }

    #[test]
    fn gain_darkens_without_touching_alpha() {
        let out = apply(&saturate(1.35, 0.78), [0.5, 0.5, 0.5, 0.8]);
        assert!(near(out, [0.39, 0.39, 0.39, 0.8]), "{out:?}");
    }
}
