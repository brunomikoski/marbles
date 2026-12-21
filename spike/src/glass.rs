use std::rc::Rc;

use windows::core::{h, implement, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Foundation::{IPropertyValue, IReference, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl};
use windows::Win32::Foundation::{E_INVALIDARG, HWND};
use windows::Win32::Graphics::Direct2D::Common::D2D1_BORDER_MODE_SOFT;
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, D2D1CreateFactory, ID2D1Factory, D2D1_FACTORY_TYPE_MULTI_THREADED, D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT,
};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionEasingFunction, CompositionEffectBrush, CompositionEffectFactory, CompositionEffectSourceParameter, CompositionObject,
    Compositor, ContainerVisual,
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
        let ease = comp.CreateCubicBezierEasingFunction(Vector2::new(0.16, 1.0), Vector2::new(0.3, 1.0))?.cast()?;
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

    pub fn spring_kicked(
        &self,
        target: &CompositionObject,
        property: &HSTRING,
        to: f32,
        response: f32,
        damping: f32,
        velocity: f32,
    ) -> Result<()> {
        let a = self.comp.CreateSpringScalarAnimation()?;
        a.SetFinalValue(&PropertyValue::CreateSingle(to)?.cast::<IReference<f32>>()?)?;
        a.SetDampingRatio(damping)?;
        a.SetInitialVelocity(velocity)?;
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

pub type Host = fn(&Compositor) -> Result<(HWND, DesktopWindowTarget, ContainerVisual)>;

#[derive(Clone)]
pub struct Shared {
    pub blur: Rc<Blur>,
    pub motion: Rc<Motion>,
    pub d2d: ID2D1Factory,
}

impl Shared {
    pub fn new(comp: &Compositor) -> Result<Self> {
        let d2d = unsafe { D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_MULTI_THREADED, None)? };
        Ok(Self { blur: Rc::new(Blur::new(comp)?), motion: Rc::new(Motion::new(comp)?), d2d })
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

enum Value {
    Float(f32),
    Uint(u32),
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

#[derive(Clone, Copy)]
pub struct SwitchColors {
    pub off: Color,
    pub on: Color,
    pub thumb_off: Color,
    pub thumb_on: Color,
}

impl SwitchColors {
    pub fn new(light: bool) -> Self {
        if light {
            return Self {
                off: argb(30, 15, 23, 42),
                on: argb(225, 17, 24, 39),
                thumb_off: argb(165, 17, 24, 39),
                thumb_on: argb(252, 255, 255, 255),
            };
        }
        Self {
            off: argb(30, 255, 255, 255),
            on: argb(236, 255, 255, 255),
            thumb_off: argb(175, 255, 255, 255),
            thumb_on: argb(245, 24, 35, 53),
        }
    }
}

pub fn argb(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

pub fn color(c: Rgba) -> Color {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    argb(byte(c.3), byte(c.0), byte(c.1), byte(c.2))
}
