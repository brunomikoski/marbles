use std::cell::RefCell;
use std::sync::{Arc, Weak};

use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_FILL_MODE_ALTERNATE, D2D1_FILL_MODE_WINDING, D2D1_GRADIENT_STOP, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1PathGeometry1, ID2D1StrokeStyle, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES1, D2D1_STROKE_TRANSFORM_TYPE_NORMAL, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, IDWriteTypography, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGIDevice3};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows_numerics::{Matrix3x2, Vector2};

use crate::icon::{Icon, Point, Rule, Segment};
use crate::status::Sky;

const GAP: f32 = 7.0;
const ICON: f32 = 16.0;
const WEATHER_BADGE: f32 = 18.0;
const ICON_FIT: f32 = 14.0;
const BUTTON_GAP: f32 = 10.0;
const LINE: f32 = 20.0;
const RULE_SPAN: f32 = 7.0;
const RULE_HALF: f32 = 7.0;
const STROKE: f32 = 1.4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Symbol {
    Music,
    Mic,
    Play,
    Pause,
    Previous,
    Next,
    Speaker(u8),
    Muted,
}

pub enum Item {
    Icon(Arc<Icon>, Rgba),
    Music(Rgba),
    Mic(Rgba),
    Mark(Rgba),
    Star(Rgba),
    Check(Rgba),
    Chevron(Rgba),
    Earlier(Rgba),
    Clock(Rgba),
    Calendar(Rgba),
    Chart(Rgba),
    Cpu(Rgba),
    Weather(Sky, Rgba, bool, bool),
    WeatherSlot(Sky),
    Rule(Rgba),
    Gear(Rgba),
    Close(Rgba),
    Back(Rgba),
    Search(Rgba),
    Sliders(Rgba),
    Plus(Rgba),
    Ring { value: f32, track: Rgba, fill: Rgba },
    Text { text: String, bold: bool, color: Rgba },
    Big(String, Rgba),
    Small(String, Rgba),
    SmallBold(String, Rgba),
    Slot(f32),
    Buttons(Vec<(Symbol, Rgba)>),
}

impl Item {
    pub fn faded(self, by: f32) -> Item {
        let fade = |color: Rgba| Rgba(color.0, color.1, color.2, color.3 * by);
        match self {
            Item::Icon(icon, color) => Item::Icon(icon, fade(color)),
            Item::Music(color) => Item::Music(fade(color)),
            Item::Mic(color) => Item::Mic(fade(color)),
            Item::Mark(color) => Item::Mark(fade(color)),
            Item::Star(color) => Item::Star(fade(color)),
            Item::Check(color) => Item::Check(fade(color)),
            Item::Chevron(color) => Item::Chevron(fade(color)),
            Item::Earlier(color) => Item::Earlier(fade(color)),
            Item::Clock(color) => Item::Clock(fade(color)),
            Item::Calendar(color) => Item::Calendar(fade(color)),
            Item::Chart(color) => Item::Chart(fade(color)),
            Item::Cpu(color) => Item::Cpu(fade(color)),
            Item::Weather(sky, color, colored, light) => Item::Weather(sky, fade(color), colored, light),
            Item::WeatherSlot(sky) => Item::WeatherSlot(sky),
            Item::Rule(color) => Item::Rule(fade(color)),
            Item::Gear(color) => Item::Gear(fade(color)),
            Item::Close(color) => Item::Close(fade(color)),
            Item::Back(color) => Item::Back(fade(color)),
            Item::Search(color) => Item::Search(fade(color)),
            Item::Sliders(color) => Item::Sliders(fade(color)),
            Item::Plus(color) => Item::Plus(fade(color)),
            Item::Ring { value, track, fill } => Item::Ring { value, track: fade(track), fill: fade(fill) },
            Item::Text { text, bold, color } => Item::Text { text, bold, color: fade(color) },
            Item::Big(text, color) => Item::Big(text, fade(color)),
            Item::Small(text, color) => Item::Small(text, fade(color)),
            Item::SmallBold(text, color) => Item::SmallBold(text, fade(color)),
            Item::Slot(width) => Item::Slot(width),
            Item::Buttons(buttons) => Item::Buttons(buttons.into_iter().map(|(symbol, color)| (symbol, fade(color))).collect()),
        }
    }
}

type Part = (f32, Option<(IDWriteTextLayout, f32)>);

#[derive(Clone)]
pub struct Line {
    pub surface: CompositionDrawingSurface,
    pub width: f32,
    pub height: f32,
    pub slot_x: f32,
}

fn buttons_width(count: usize) -> f32 {
    count as f32 * ICON + count.saturating_sub(1) as f32 * BUTTON_GAP
}

#[derive(Clone, Copy)]
pub enum Style {
    Bold,
    Big,
    HeroBig,
    Small,
    SmallBold,
    Micro,
}

pub struct TextLayout {
    layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

pub struct Painter {
    factory: ID2D1Factory1,
    d2d: ID2D1Device,
    dxgi: IDXGIDevice,
    dwrite: IDWriteFactory,
    device: CompositionGraphicsDevice,
    regular: IDWriteTextFormat,
    bold: IDWriteTextFormat,
    big: IDWriteTextFormat,
    hero_big: IDWriteTextFormat,
    heading: IDWriteTextFormat,
    small: IDWriteTextFormat,
    small_bold: IDWriteTextFormat,
    micro: IDWriteTextFormat,
    mono: IDWriteTextFormat,
    typography: IDWriteTypography,
    round: ID2D1StrokeStyle,
    wic: RefCell<Option<IWICImagingFactory>>,
    icons: RefCell<Vec<(Weak<Icon>, ID2D1PathGeometry1, D2D_RECT_F)>>,
    scale: f32,
}

impl Painter {
    pub fn new(compositor: &Compositor, scale: f32) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None,
                if std::env::args().any(|a| a == "gpu") { D3D_DRIVER_TYPE_HARDWARE } else { D3D_DRIVER_TYPE_WARP },
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d_device = factory.CreateDevice(&dxgi)?;
            let device = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d_device)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |family: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32| {
                dwrite.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size * scale,
                    w!("en-us"),
                )
            };
            let regular = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 13.0)?;
            let bold = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0)?;
            let big = format(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 22.0)?;
            let hero_big = format(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 36.0)?;
            let heading = format(w!("Segoe UI Variable Display"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 16.0)?;
            let small = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 12.0)?;
            let small_bold = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.0)?;
            let micro = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 10.5)?;
            let mono = format(w!("Cascadia Mono"), DWRITE_FONT_WEIGHT_NORMAL, 12.5)?;
            let typography = dwrite.CreateTypography()?;
            typography.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                    transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                },
                None,
            )?;
            Ok(Self {
                factory,
                d2d: d2d_device,
                dxgi,
                dwrite,
                device,
                regular,
                bold,
                big,
                hero_big,
                heading,
                small,
                small_bold,
                micro,
                mono,
                typography,
                round: round.into(),
                wic: RefCell::new(None),
                icons: RefCell::new(Vec::new()),
                scale,
            })
        }
    }

    pub fn measure(&self, items: &[Item]) -> Result<f32> {
        Ok(self.parts(items)?.0.ceil())
    }

    pub fn prefix_widths(&self, items: &[Item]) -> Result<Vec<f32>> {
        let s = self.scale;
        let (_, parts) = self.parts(items)?;
        let mut widths = Vec::with_capacity(parts.len());
        let mut sum = 0.0f32;
        for (index, (part_width, _)) in parts.iter().enumerate() {
            sum += *part_width;
            widths.push((sum + GAP * s * index as f32).ceil());
        }
        Ok(widths)
    }

    fn parts(&self, items: &[Item]) -> Result<(f32, Vec<Part>)> {
        let s = self.scale;
        let mut parts = Vec::with_capacity(items.len());
        for item in items {
            let part = match item {
                Item::Text { text, bold, .. } => {
                    let (layout, width, h) = self.layout_text_item(text, *bold)?;
                    (width, Some((layout, h)))
                }
                Item::Big(text, _) => {
                    let (layout, width, h) = self.layout_with_suffix(text, &self.big)?;
                    (width, Some((layout, h)))
                }
                Item::Small(text, _) => {
                    let (layout, width, h) = self.layout(text, &self.small)?;
                    (width, Some((layout, h)))
                }
                Item::SmallBold(text, _) => {
                    let (layout, width, h) = self.layout(text, &self.small_bold)?;
                    (width, Some((layout, h)))
                }
                Item::WeatherSlot(_) => (WEATHER_BADGE * s, None),
                Item::Slot(w) => (w * s, None),
                Item::Buttons(buttons) => (buttons_width(buttons.len()) * s, None),
                Item::Rule(_) => (RULE_SPAN * s, None),
                _ => (ICON * s, None),
            };
            parts.push(part);
        }
        let gaps = items.len().saturating_sub(1) as f32;
        let content = parts.iter().map(|p| p.0).sum::<f32>() + GAP * s * gaps;
        Ok((content, parts))
    }

    pub fn button_centres(&self, items: &[Item]) -> Result<Vec<f32>> {
        let s = self.scale;
        let mut centres = Vec::new();
        for (item, (x, _)) in items.iter().zip(self.spans(items)?) {
            if let Item::Buttons(buttons) = item {
                centres.extend((0..buttons.len()).map(|index| x + (index as f32 * (ICON + BUTTON_GAP) + ICON / 2.0) * s));
            }
        }
        Ok(centres)
    }

    pub fn centres(&self, items: &[Item]) -> Result<Vec<f32>> {
        Ok(self.spans(items)?.into_iter().map(|(x, width)| x + width / 2.0).collect())
    }

    pub fn spans(&self, items: &[Item]) -> Result<Vec<(f32, f32)>> {
        let s = self.scale;
        let (content, parts) = self.parts(items)?;
        let width = content.ceil();
        let mut x = ((width - content) / 2.0).round() - width / 2.0;
        let mut spans = Vec::with_capacity(parts.len());
        for (part_width, _) in &parts {
            spans.push((x, *part_width));
            x += part_width + GAP * s;
        }
        Ok(spans)
    }

    pub fn button_reach(&self) -> f32 {
        (ICON + BUTTON_GAP) * self.scale / 2.0
    }

    pub fn line(&self, items: &[Item], height: f32) -> Result<Line> {
        let s = self.scale;
        let (content, parts) = self.parts(items)?;
        let width = content.ceil();
        let mut slot_x = 0.0;
        // A drawing surface with no width fails to draw, and an empty line (a meter with no note) is still asked for.
        let surface = self.paint(width.max(1.0), height, |dc| unsafe {
            let mid = height / 2.0;
            let mut x = ((width - content) / 2.0).round();
            for (item, (part_width, layout)) in items.iter().zip(&parts) {
                match item {
                    Item::Icon(icon, c) => self.icon(dc, x, mid, icon, *c)?,
                    Item::Mark(c) => self.mark(dc, x, mid, *c)?,
                    Item::Star(c) => self.star(dc, x, mid, *c)?,
                    Item::Check(c) => self.check(dc, x, mid, *c)?,
                    Item::Chevron(c) => self.chevron(dc, x, mid, *c)?,
                    Item::Earlier(c) => self.earlier(dc, x, mid, *c)?,
                    Item::Clock(c) => self.clock(dc, x, mid, *c)?,
                    Item::Calendar(c) => self.calendar(dc, x, mid, *c)?,
                    Item::Chart(c) => self.chart(dc, x, mid, *c)?,
                    Item::Cpu(c) => self.cpu(dc, x, mid, *c)?,
                    Item::Weather(sky, c, colored, light) => {
                        let size = ICON * s;
                        crate::weather_art::draw_glyph(
                            &self.factory,
                            dc,
                            &self.round,
                            *sky,
                            Vector2::new(x, mid - size / 2.0),
                            size,
                            *c,
                            *colored,
                            *light,
                        )?
                    }
                    Item::WeatherSlot(_) => {}
                    Item::Music(c) => {
                        let k = ICON * s / 16.0;
                        self.symbol_at(dc, Symbol::Music, Vector2::new(x, mid - 8.0 * k), k, *c)?
                    }
                    Item::Mic(c) => {
                        let k = ICON * s / 16.0;
                        self.symbol_at(dc, Symbol::Mic, Vector2::new(x, mid - 8.0 * k), k, *c)?
                    }
                    Item::Gear(c) => self.gear(dc, x, mid, *c)?,
                    Item::Close(c) => self.close(dc, x, mid, *c)?,
                    Item::Back(c) => self.back(dc, x, mid, *c)?,
                    Item::Search(c) => self.search(dc, x, mid, *c)?,
                    Item::Sliders(c) => self.sliders(dc, x, mid, *c)?,
                    Item::Plus(c) => self.plus(dc, x, mid, *c)?,
                    Item::Rule(c) => self.rule(dc, x, mid, *c)?,
                    Item::Ring { value, track, fill } => self.ring(dc, x, mid, *value, *track, *fill)?,
                    Item::Text { color, .. } | Item::Big(_, color) | Item::Small(_, color) | Item::SmallBold(_, color) => {
                        let (layout, h) = layout.as_ref().unwrap();
                        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
                        dc.DrawTextLayout(Vector2::new(x, (mid - h / 2.0).round()), layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                    }
                    Item::Slot(_) => slot_x = x,
                    Item::Buttons(buttons) => {
                        let k = ICON * s / 16.0;
                        for (index, (symbol, c)) in buttons.iter().enumerate() {
                            let left = x + index as f32 * (ICON + BUTTON_GAP) * s;
                            self.symbol_at(dc, *symbol, Vector2::new(left, mid - 8.0 * k), k, *c)?;
                        }
                    }
                }
                x += part_width + GAP * s;
            }
            Ok(())
        })?;
        Ok(Line { surface, width, height, slot_x })
    }

    pub fn symbol(&self, symbol: Symbol, size: f32, color: Rgba) -> Result<Line> {
        let side = size.ceil();
        let surface = self.paint(side, side, |dc| unsafe {
            self.symbol_at(dc, symbol, Vector2::new((side - size) / 2.0, (side - size) / 2.0), size / 16.0, color)
        })?;
        Ok(Line { surface, width: side, height: side, slot_x: 0.0 })
    }

    pub fn hero_big(&self, text: &str, color: Rgba) -> Result<Line> {
        let (layout, w, h) = self.layout(text, &self.hero_big)?;
        let width = w.ceil().max(1.0);
        let height = h.ceil().max(1.0);
        let surface = self.paint(width, height, |dc| unsafe {
            let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
            dc.DrawTextLayout(Vector2::new(0.0, 0.0), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            Ok(())
        })?;
        Ok(Line { surface, width, height, slot_x: 0.0 })
    }

    pub fn sparkline(&self, values: &[f32], width: f32, height: f32, accent: Rgba, light: bool) -> Result<Line> {
        let w = width.ceil().max(1.0);
        let h = height.ceil().max(1.0);
        let fractions = sparkline_fractions(values);
        let surface =
            self.paint(w, h, |dc| unsafe { draw_sparkline(&self.factory, dc, &self.round, &fractions, w, h, self.scale, accent, light) })?;
        Ok(Line { surface, width: w, height: h, slot_x: 0.0 })
    }

    pub fn trim(&self) {
        unsafe {
            self.d2d.ClearResources(0);
            if let Ok(dxgi3) = self.dxgi.cast::<IDXGIDevice3>() {
                dxgi3.Trim();
            }
        }
    }

    fn text_format(&self, style: Style) -> &IDWriteTextFormat {
        match style {
            Style::Bold => &self.bold,
            Style::Big => &self.big,
            Style::HeroBig => &self.hero_big,
            Style::Small => &self.small,
            Style::SmallBold => &self.small_bold,
            Style::Micro => &self.micro,
        }
    }

    pub fn layout_text(&self, style: Style, text: &str) -> Result<TextLayout> {
        let (layout, width, height) = self.layout(text, self.text_format(style))?;
        Ok(TextLayout { layout, width, height })
    }

    pub fn line_struck(&self, text: &str, color: Rgba, height: f32) -> Result<Line> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, &self.regular, 4096.0, 4096.0)?;
            let range = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
            layout.SetTypography(&self.typography, range)?;
            layout.SetStrikethrough(true, range)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let w = metrics.widthIncludingTrailingWhitespace.ceil().max(1.0);
            let h = height.ceil().max(metrics.height.ceil()).max(1.0);
            let surface = self.paint(w, h, |dc| {
                let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
                dc.DrawTextLayout(Vector2::new(0.0, ((h - metrics.height) / 2.0).round()), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                Ok(())
            })?;
            Ok(Line { surface, width: w, height: h, slot_x: 0.0 })
        }
    }

    pub fn text_run(&self, style: Style, text: &str, color: Rgba, height: f32) -> Result<Line> {
        let (layout, w, lh) = match style {
            Style::Bold => self.layout_text_item(text, true)?,
            Style::Big => self.layout_with_suffix(text, &self.big)?,
            _ => self.layout(text, self.text_format(style))?,
        };
        let width = w.ceil().max(1.0);
        let h = height.ceil().max(lh.ceil()).max(1.0);
        let surface = self.paint(width, h, |dc| unsafe {
            let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
            dc.DrawTextLayout(Vector2::new(0.0, ((h - lh) / 2.0).round()), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            Ok(())
        })?;
        Ok(Line { surface, width, height: h, slot_x: 0.0 })
    }

    pub fn digit_strip(&self, style: Style, chars: &[char], color: Rgba, row_h: f32) -> Result<Line> {
        let format = self.text_format(style);
        let (_, zero_w, zero_h) = self.layout("0", format)?;
        let stride = row_h.ceil().max(zero_h.ceil()).max(1.0);
        let mut cell_w = zero_w;
        let mut cells = Vec::with_capacity(chars.len());
        for &ch in chars {
            if ch == ' ' {
                cells.push(None);
                continue;
            }
            let mut buf = [0u8; 4];
            let (layout, cw, ch_h) = self.layout(ch.encode_utf8(&mut buf), format)?;
            cell_w = cell_w.max(cw);
            cells.push(Some((layout, cw, ch_h)));
        }
        let width = cell_w.ceil().max(1.0);
        let total_h = stride * chars.len().max(1) as f32;
        let surface = self.paint(width, total_h, |dc| unsafe {
            let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
            for (index, cell) in cells.iter().enumerate() {
                let Some((layout, cw, ch_h)) = cell else {
                    continue;
                };
                let x = ((width - cw) / 2.0).round();
                let y = index as f32 * stride + ((stride - ch_h) / 2.0).round();
                dc.DrawTextLayout(Vector2::new(x, y), layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            Ok(())
        })?;
        Ok(Line { surface, width, height: stride, slot_x: 0.0 })
    }

    pub fn badge_chip(&self, label: &str, fill: Rgba, ring: Rgba, ink: Rgba, diameter: f32) -> Result<Line> {
        let side = diameter.ceil().max(2.0);
        let s = self.scale;
        let (layout, lw, lh) = self.layout(label, &self.small_bold)?;
        let surface = self.paint(side, side, |dc| unsafe {
            let c = Vector2::new(side / 2.0, side / 2.0);
            let ring_w = (1.5 * s).max(1.0);
            let outer_r = side / 2.0 - ring_w / 2.0;
            let inner_r = (side / 2.0 - ring_w).max(1.0);
            let fill_brush = dc.CreateSolidColorBrush(&fill.d2d(), None)?;
            let ring_brush = dc.CreateSolidColorBrush(&ring.d2d(), None)?;
            let ink_brush = dc.CreateSolidColorBrush(&ink.d2d(), None)?;
            dc.FillEllipse(&D2D1_ELLIPSE { point: c, radiusX: inner_r, radiusY: inner_r }, &fill_brush);
            dc.DrawEllipse(&D2D1_ELLIPSE { point: c, radiusX: outer_r, radiusY: outer_r }, &ring_brush, ring_w, None);
            dc.DrawTextLayout(
                Vector2::new(((side - lw) / 2.0).round(), ((side - lh) / 2.0).round()),
                &layout,
                &ink_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            Ok(())
        })?;
        Ok(Line { surface, width: side, height: side, slot_x: 0.0 })
    }

    pub fn check_circle(&self, fill: Rgba, ink: Rgba, diameter: f32, cross: bool) -> Result<Line> {
        let side = diameter.ceil().max(2.0);
        let surface = self.paint(side, side, |dc| unsafe {
            let c = Vector2::new(side / 2.0, side / 2.0);
            let r = side / 2.0;
            let fill_brush = dc.CreateSolidColorBrush(&fill.d2d(), None)?;
            let ink_brush = dc.CreateSolidColorBrush(&ink.d2d(), None)?;
            dc.FillEllipse(&D2D1_ELLIPSE { point: c, radiusX: r, radiusY: r }, &fill_brush);
            let k = side / 12.0;
            let p = |px: f32, py: f32| Vector2::new(px * k, py * k);
            if cross {
                dc.DrawLine(p(4.0, 4.0), p(8.0, 8.0), &ink_brush, 1.45 * k, &self.round);
                dc.DrawLine(p(8.0, 4.0), p(4.0, 8.0), &ink_brush, 1.45 * k, &self.round);
            } else {
                dc.DrawLine(p(3.2, 6.2), p(5.3, 8.4), &ink_brush, 1.5 * k, &self.round);
                dc.DrawLine(p(5.3, 8.4), p(9.0, 4.0), &ink_brush, 1.5 * k, &self.round);
            }
            Ok(())
        })?;
        Ok(Line { surface, width: side, height: side, slot_x: 0.0 })
    }

    pub unsafe fn draw_text_at(&self, dc: &ID2D1DeviceContext, text: &TextLayout, x: f32, y: f32, box_h: f32, color: Rgba) -> Result<()> {
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let top = y.round() + ((box_h - text.height) / 2.0).round();
        dc.DrawTextLayout(Vector2::new(x.round(), top), &text.layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        Ok(())
    }

    pub fn custom_surface(
        &self,
        width: f32,
        height: f32,
        draw: impl FnOnce(&ID2D1Factory1, &ID2D1DeviceContext, &ID2D1StrokeStyle) -> Result<()>,
    ) -> Result<CompositionDrawingSurface> {
        self.paint(width.ceil().max(1.0), height.ceil().max(1.0), |dc| draw(&self.factory, dc, &self.round))
    }

    pub fn art(&self, bytes: &[u8], size: f32, radius: f32) -> Result<Line> {
        let side = size.ceil();
        unsafe {
            let wic = {
                let mut slot = self.wic.borrow_mut();
                match slot.as_ref() {
                    Some(cached) => cached.clone(),
                    None => {
                        let fresh: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                        *slot = Some(fresh.clone());
                        fresh
                    }
                }
            };
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h)?;
            let fit = side / w.min(h).max(1) as f32;
            let sw = ((w as f32 * fit).round() as u32).max(side as u32);
            let sh = ((h as f32 * fit).round() as u32).max(side as u32);
            let scaler = wic.CreateBitmapScaler()?;
            scaler.Initialize(&frame, sw, sh, WICBitmapInterpolationModeHighQualityCubic)?;
            let pixels = wic.CreateFormatConverter()?;
            pixels.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )?;
            let surface = self.paint(side, side, |dc| {
                let bitmap = dc.CreateBitmapFromWicBitmap(&pixels, None)?;
                let brush = dc.CreateBitmapBrush(&bitmap, None, None)?;
                let shift = Matrix3x2::translation(-((sw as f32 - side) / 2.0).round(), -((sh as f32 - side) / 2.0).round());
                brush.SetTransform(&shift);
                let rect = D2D_RECT_F { left: 0.0, top: 0.0, right: side, bottom: side };
                dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: radius, radiusY: radius }, &brush);
                Ok(())
            })?;
            Ok(Line { surface, width: side, height: side, slot_x: 0.0 })
        }
    }

    pub fn block(&self, text: &str, bold: bool, color: Rgba, width: f32) -> Result<Line> {
        let format = if bold { &self.bold } else { &self.regular };
        self.wrap(text, format, color, width)
    }

    pub fn heading(&self, text: &str, color: Rgba, width: f32) -> Result<Line> {
        self.wrap(text, &self.heading, color, width)
    }

    pub fn note(&self, text: &str, color: Rgba, width: f32) -> Result<Line> {
        self.wrap(text, &self.small, color, width)
    }

    pub fn code(&self, text: &str, color: Rgba, width: f32) -> Result<Line> {
        self.wrap(text, &self.mono, color, width)
    }

    pub fn field(&self, text: &str, caret: usize, color: Rgba, width: f32) -> Result<(Line, Vector2, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let at = text.chars().take(caret).map(char::len_utf16).sum::<usize>() as u32;
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, &self.regular, width, 4096.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let (mut x, mut y) = (0.0f32, 0.0f32);
            let mut hit = DWRITE_HIT_TEST_METRICS::default();
            let after_break = at as usize == wide.len() && text.ends_with('\n');
            match after_break {
                true => {
                    layout.HitTestTextPosition(at - 1, false, &mut x, &mut y, &mut hit)?;
                    x = 0.0;
                    y = hit.top + hit.height;
                }
                false => layout.HitTestTextPosition(at, false, &mut x, &mut y, &mut hit)?,
            }
            let w = width.ceil().max(1.0);
            let h = metrics.height.max(y + hit.height).ceil().max(1.0);
            let surface = self.paint(w, h, |dc| {
                let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
                dc.DrawTextLayout(Vector2::new(0.0, 0.0), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                Ok(())
            })?;
            Ok((Line { surface, width: w, height: h, slot_x: 0.0 }, Vector2::new(x, y), hit.height))
        }
    }

    fn wrap(&self, text: &str, format: &IDWriteTextFormat, color: Rgba, width: f32) -> Result<Line> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, width, 4096.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let w = metrics.widthIncludingTrailingWhitespace.min(width).ceil().max(1.0);
            let h = metrics.height.ceil().max(1.0);
            let surface = self.paint(w, h, |dc| {
                let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
                dc.DrawTextLayout(Vector2::new(0.0, 0.0), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                Ok(())
            })?;
            Ok(Line { surface, width: w, height: h, slot_x: 0.0 })
        }
    }

    fn paint(&self, width: f32, height: f32, draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<CompositionDrawingSurface> {
        unsafe {
            let surface = self.device.CreateDrawingSurface(
                Size { Width: width, Height: height },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )?;
            let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
            let mut offset = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut offset)?;
            dc.SetTransform(&Matrix3x2::translation(offset.x as f32, offset.y as f32));
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let drawn = draw(&dc);
            interop.EndDraw()?;
            drawn?;
            Ok(surface)
        }
    }

    pub fn line_height(&self) -> f32 {
        (LINE * self.scale).ceil()
    }

    fn face(&self, bold: bool) -> &IDWriteTextFormat {
        if bold {
            return &self.bold;
        }
        &self.regular
    }

    fn layout(&self, text: &str, format: &IDWriteTextFormat) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, 4096.0, 4096.0)?;
            layout.SetTypography(&self.typography, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 })?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.widthIncludingTrailingWhitespace, metrics.height))
        }
    }

    fn layout_with_suffix(&self, text: &str, format: &IDWriteTextFormat) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, 4096.0, 4096.0)?;
            layout.SetTypography(&self.typography, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 })?;
            if let Some((start, length)) = suffix_range(text) {
                layout.SetFontWeight(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_RANGE { startPosition: start, length })?;
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.widthIncludingTrailingWhitespace, metrics.height))
        }
    }

    fn layout_text_item(&self, text: &str, bold: bool) -> Result<(IDWriteTextLayout, f32, f32)> {
        if bold {
            return self.layout_with_suffix(text, self.face(true));
        }
        self.layout(text, self.face(false))
    }

    unsafe fn icon(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, icon: &Arc<Icon>, color: Rgba) -> Result<()> {
        let hit = self.icons.borrow().iter().find_map(|(key, geometry, bounds)| {
            (key.as_ptr() == Arc::as_ptr(icon) && key.strong_count() > 0).then(|| (geometry.clone(), *bounds))
        });
        let (geometry, bounds) = match hit {
            Some(found) => found,
            None => {
                let v = |point: Point| Vector2::new(point.x, point.y);
                let geometry = self.factory.CreatePathGeometry()?;
                let sink = geometry.Open()?;
                sink.SetFillMode(match icon.rule {
                    Rule::NonZero => D2D1_FILL_MODE_WINDING,
                    Rule::EvenOdd => D2D1_FILL_MODE_ALTERNATE,
                });
                for figure in &icon.figures {
                    sink.BeginFigure(v(figure.start), D2D1_FIGURE_BEGIN_FILLED);
                    for segment in &figure.segments {
                        match *segment {
                            Segment::Line(end) => sink.AddLine(v(end)),
                            Segment::Quad(control, end) => {
                                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(control), point2: v(end) })
                            }
                            Segment::Cubic(first, second, end) => {
                                sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(first), point2: v(second), point3: v(end) })
                            }
                            Segment::Arc { radius, turn, large, sweep, end } => sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: v(end),
                                size: D2D_SIZE_F { width: radius.x, height: radius.y },
                                rotationAngle: turn,
                                sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                                arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                            }),
                        }
                    }
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                }
                sink.Close()?;
                let bounds = geometry.GetBounds(None)?;
                let mut cache = self.icons.borrow_mut();
                cache.retain(|(key, ..)| key.strong_count() > 0);
                if cache.len() >= 32 {
                    cache.remove(0);
                }
                cache.push((Arc::downgrade(icon), geometry.clone(), bounds));
                (geometry, bounds)
            }
        };
        let span = (bounds.right - bounds.left).max(bounds.bottom - bounds.top);
        if span <= 0.0 {
            return Ok(());
        }
        let k = ICON_FIT * self.scale / span;
        let fit = Matrix3x2 {
            M11: k,
            M12: 0.0,
            M21: 0.0,
            M22: k,
            M31: x + ICON * self.scale / 2.0 - k * (bounds.left + bounds.right) / 2.0,
            M32: mid - k * (bounds.top + bounds.bottom) / 2.0,
        };
        let placed = self.factory.CreateTransformedGeometry(&geometry, &fit)?;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.FillGeometry(&placed, &brush, None);
        Ok(())
    }

    unsafe fn symbol_at(&self, dc: &ID2D1DeviceContext, symbol: Symbol, at: Vector2, k: f32, color: Rgba) -> Result<()> {
        let p = |px: f32, py: f32| Vector2::new(at.X + px * k, at.Y + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let polygon = |points: &[(f32, f32)]| -> Result<()> {
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.BeginFigure(p(points[0].0, points[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for &(px, py) in &points[1..] {
                sink.AddLine(p(px, py));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            dc.FillGeometry(&geometry, &brush, None);
            dc.DrawGeometry(&geometry, &brush, 1.1 * k, &self.round);
            Ok(())
        };
        let bar = |left: f32, top: f32, right: f32, bottom: f32, r: f32| {
            let rect = D2D_RECT_F { left: at.X + left * k, top: at.Y + top * k, right: at.X + right * k, bottom: at.Y + bottom * k };
            dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: r * k, radiusY: r * k }, &brush);
        };
        let wave = |radius: f32| -> Result<()> {
            let (from, to) = (-48f32.to_radians(), 48f32.to_radians());
            let point = |angle: f32| p(8.6 + radius * angle.cos(), 8.0 + radius * angle.sin());
            let geometry = self.factory.CreatePathGeometry()?;
            let sink = geometry.Open()?;
            sink.BeginFigure(point(from), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: point(to),
                size: D2D_SIZE_F { width: radius * k, height: radius * k },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            dc.DrawGeometry(&geometry, &brush, 1.4 * k, &self.round);
            Ok(())
        };
        let cone = [(1.8, 6.1), (4.6, 6.1), (8.2, 3.2), (8.2, 12.8), (4.6, 9.9), (1.8, 9.9)];
        match symbol {
            Symbol::Music => {
                dc.FillEllipse(&D2D1_ELLIPSE { point: p(4.7, 12.1), radiusX: 2.4 * k, radiusY: 1.9 * k }, &brush);
                dc.FillEllipse(&D2D1_ELLIPSE { point: p(11.5, 10.7), radiusX: 2.4 * k, radiusY: 1.9 * k }, &brush);
                dc.DrawLine(p(6.45, 12.0), p(6.45, 4.4), &brush, 1.3 * k, None);
                dc.DrawLine(p(13.25, 10.6), p(13.25, 3.0), &brush, 1.3 * k, None);
                polygon(&[(5.8, 5.4), (5.8, 3.3), (13.9, 1.7), (13.9, 3.8)])?;
            }
            Symbol::Mic => {
                bar(5.7, 1.4, 10.3, 9.8, 2.3);
                let geometry = self.factory.CreatePathGeometry()?;
                let sink = geometry.Open()?;
                sink.BeginFigure(p(3.4, 7.4), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(12.6, 7.4),
                    size: D2D_SIZE_F { width: 4.6 * k, height: 4.6 * k },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                dc.DrawGeometry(&geometry, &brush, 1.4 * k, &self.round);
                dc.DrawLine(p(8.0, 12.0), p(8.0, 14.6), &brush, 1.4 * k, &self.round);
            }
            Symbol::Play => polygon(&[(5.2, 3.0), (13.4, 8.0), (5.2, 13.0)])?,
            Symbol::Pause => {
                bar(3.9, 2.8, 6.9, 13.2, 1.1);
                bar(9.1, 2.8, 12.1, 13.2, 1.1);
            }
            Symbol::Next => {
                polygon(&[(3.0, 3.6), (10.2, 8.0), (3.0, 12.4)])?;
                bar(11.0, 3.2, 12.9, 12.8, 0.9);
            }
            Symbol::Previous => {
                polygon(&[(13.0, 3.6), (5.8, 8.0), (13.0, 12.4)])?;
                bar(3.1, 3.2, 5.0, 12.8, 0.9);
            }
            Symbol::Speaker(waves) => {
                polygon(&cone)?;
                if waves > 0 {
                    wave(2.8)?;
                }
                if waves > 1 {
                    wave(5.4)?;
                }
            }
            Symbol::Muted => {
                polygon(&cone)?;
                dc.DrawLine(p(10.6, 6.0), p(14.2, 10.0), &brush, 1.4 * k, &self.round);
                dc.DrawLine(p(14.2, 6.0), p(10.6, 10.0), &brush, 1.4 * k, &self.round);
            }
        }
        Ok(())
    }

    unsafe fn mark(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        for (a, b) in [((8.0, 2.2), (8.0, 13.8)), ((2.98, 5.1), (13.02, 10.9)), ((2.98, 10.9), (13.02, 5.1))] {
            dc.DrawLine(p(a.0, a.1), p(b.0, b.1), &brush, 2.3 * k, &self.round);
        }
        Ok(())
    }

    unsafe fn star(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let geometry = self.factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(p(8.0, 1.5), D2D1_FIGURE_BEGIN_FILLED);
        for (control, end) in [((9.1, 6.9), (14.5, 8.0)), ((9.1, 9.1), (8.0, 14.5)), ((6.9, 9.1), (1.5, 8.0)), ((6.9, 6.9), (8.0, 1.5))] {
            sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(control.0, control.1), point2: p(end.0, end.1) });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.FillGeometry(&geometry, &brush, None);
        Ok(())
    }

    unsafe fn check(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(3.4, 8.6), p(6.4, 11.6), &brush, 2.2 * k, &self.round);
        dc.DrawLine(p(6.4, 11.6), p(12.6, 4.4), &brush, 2.2 * k, &self.round);
        Ok(())
    }

    unsafe fn chevron(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(6.5, 4.5), p(10.0, 8.0), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(10.0, 8.0), p(6.5, 11.5), &brush, STROKE * k, &self.round);
        Ok(())
    }

    unsafe fn earlier(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(9.5, 4.5), p(6.0, 8.0), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(6.0, 8.0), p(9.5, 11.5), &brush, STROKE * k, &self.round);
        Ok(())
    }

    unsafe fn clock(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let fill = dc.CreateSolidColorBrush(&Rgba(color.0, color.1, color.2, color.3 * 0.14).d2d(), None)?;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let face = D2D1_ELLIPSE { point: p(8.0, 8.0), radiusX: 5.9 * k, radiusY: 5.9 * k };
        dc.FillEllipse(&face, &fill);
        dc.DrawEllipse(&face, &brush, STROKE * k, None);
        dc.DrawLine(p(8.0, 4.9), p(8.0, 8.0), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(8.0, 8.0), p(10.3, 9.5), &brush, STROKE * k, &self.round);
        Ok(())
    }

    unsafe fn calendar(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let fill = dc.CreateSolidColorBrush(&Rgba(color.0, color.1, color.2, color.3 * 0.14).d2d(), None)?;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let page = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x + 2.5 * k, top: top + 3.5 * k, right: x + 13.5 * k, bottom: top + 13.5 * k },
            radiusX: 2.6 * k,
            radiusY: 2.6 * k,
        };
        dc.FillRoundedRectangle(&page, &fill);
        dc.DrawRoundedRectangle(&page, &brush, STROKE * k, None);
        dc.DrawLine(p(2.5, 6.9), p(13.5, 6.9), &brush, STROKE * k, None);
        dc.DrawLine(p(5.6, 2.0), p(5.6, 5.0), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(10.4, 2.0), p(10.4, 5.0), &brush, STROKE * k, &self.round);
        Ok(())
    }

    unsafe fn chart(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let path = [(2.5, 11.5), (6.0, 8.0), (8.6, 10.6), (13.5, 5.7)];
        for pair in path.windows(2) {
            dc.DrawLine(p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1), &brush, STROKE * k, &self.round);
        }
        dc.DrawLine(p(10.4, 5.5), p(13.5, 5.5), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(13.5, 5.5), p(13.5, 8.6), &brush, STROKE * k, &self.round);
        Ok(())
    }

    unsafe fn cpu(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let fill = dc.CreateSolidColorBrush(&Rgba(color.0, color.1, color.2, color.3 * 0.14).d2d(), None)?;
        let die_fill = dc.CreateSolidColorBrush(&Rgba(color.0, color.1, color.2, color.3 * 0.35).d2d(), None)?;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let body = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x + 4.2 * k, top: top + 4.2 * k, right: x + 11.8 * k, bottom: top + 11.8 * k },
            radiusX: 1.6 * k,
            radiusY: 1.6 * k,
        };
        dc.FillRoundedRectangle(&body, &fill);
        dc.DrawRoundedRectangle(&body, &brush, STROKE * k, None);
        let die = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: x + 6.4 * k, top: top + 6.4 * k, right: x + 9.6 * k, bottom: top + 9.6 * k },
            radiusX: 0.6 * k,
            radiusY: 0.6 * k,
        };
        dc.FillRoundedRectangle(&die, &die_fill);
        for offset in [6.2, 9.8] {
            dc.DrawLine(p(offset, 2.2), p(offset, 4.2), &brush, STROKE * k, &self.round);
            dc.DrawLine(p(offset, 11.8), p(offset, 13.8), &brush, STROKE * k, &self.round);
            dc.DrawLine(p(2.2, offset), p(4.2, offset), &brush, STROKE * k, &self.round);
            dc.DrawLine(p(11.8, offset), p(13.8, offset), &brush, STROKE * k, &self.round);
        }
        Ok(())
    }

    unsafe fn gear(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let c = Vector2::new(x + 8.0 * k, mid);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let body = D2D1_ELLIPSE { point: c, radiusX: 4.6 * k, radiusY: 4.6 * k };
        dc.DrawEllipse(&body, &brush, STROKE * k, None);
        let hub = D2D1_ELLIPSE { point: c, radiusX: 1.9 * k, radiusY: 1.9 * k };
        dc.DrawEllipse(&hub, &brush, STROKE * k, None);
        for tooth in 0..8 {
            let angle = (tooth as f32 * 45.0 + 22.5).to_radians();
            let at = |r: f32| Vector2::new(c.X + r * k * angle.cos(), c.Y + r * k * angle.sin());
            dc.DrawLine(at(5.2), at(6.9), &brush, 2.0 * k, &self.round);
        }
        Ok(())
    }

    unsafe fn close(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(4.4, 4.4), p(11.6, 11.6), &brush, 1.6 * k, &self.round);
        dc.DrawLine(p(11.6, 4.4), p(4.4, 11.6), &brush, 1.6 * k, &self.round);
        Ok(())
    }

    unsafe fn back(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(9.6, 3.8), p(5.4, 8.0), &brush, 1.6 * k, &self.round);
        dc.DrawLine(p(5.4, 8.0), p(9.6, 12.2), &brush, 1.6 * k, &self.round);
        Ok(())
    }

    unsafe fn search(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        let lens = D2D1_ELLIPSE { point: p(6.9, 6.9), radiusX: 4.1 * k, radiusY: 4.1 * k };
        dc.DrawEllipse(&lens, &brush, STROKE * k, None);
        dc.DrawLine(p(10.0, 10.0), p(13.2, 13.2), &brush, 1.6 * k, &self.round);
        Ok(())
    }

    unsafe fn sliders(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(2.5, 5.2), p(7.6, 5.2), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(12.2, 5.2), p(13.5, 5.2), &brush, STROKE * k, &self.round);
        dc.DrawEllipse(&D2D1_ELLIPSE { point: p(9.9, 5.2), radiusX: 2.0 * k, radiusY: 2.0 * k }, &brush, STROKE * k, None);
        dc.DrawLine(p(2.5, 10.8), p(3.8, 10.8), &brush, STROKE * k, &self.round);
        dc.DrawLine(p(8.4, 10.8), p(13.5, 10.8), &brush, STROKE * k, &self.round);
        dc.DrawEllipse(&D2D1_ELLIPSE { point: p(6.1, 10.8), radiusX: 2.0 * k, radiusY: 2.0 * k }, &brush, STROKE * k, None);
        Ok(())
    }

    unsafe fn plus(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let k = ICON * self.scale / 16.0;
        let top = mid - 8.0 * k;
        let p = |px: f32, py: f32| Vector2::new(x + px * k, top + py * k);
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(p(8.0, 3.6), p(8.0, 12.4), &brush, 1.6 * k, &self.round);
        dc.DrawLine(p(3.6, 8.0), p(12.4, 8.0), &brush, 1.6 * k, &self.round);
        Ok(())
    }

    unsafe fn rule(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, color: Rgba) -> Result<()> {
        let s = self.scale;
        let width = s.max(1.0).round();
        let at = (x + (RULE_SPAN * s - width) / 2.0).round() + width / 2.0;
        let brush = dc.CreateSolidColorBrush(&color.d2d(), None)?;
        dc.DrawLine(Vector2::new(at, mid - RULE_HALF * s), Vector2::new(at, mid + RULE_HALF * s), &brush, width, None);
        Ok(())
    }

    unsafe fn ring(&self, dc: &ID2D1DeviceContext, x: f32, mid: f32, value: f32, track: Rgba, fill: Rgba) -> Result<()> {
        let k = ICON * self.scale / 18.0;
        let c = Vector2::new(x + 9.0 * k, mid);
        let r = 6.8 * k;
        let width = 2.4 * k;
        let ellipse = D2D1_ELLIPSE { point: c, radiusX: r, radiusY: r };
        dc.DrawEllipse(&ellipse, &dc.CreateSolidColorBrush(&track.d2d(), None)?, width, None);
        let brush = dc.CreateSolidColorBrush(&fill.d2d(), None)?;
        if value >= 0.999 {
            dc.DrawEllipse(&ellipse, &brush, width, None);
            return Ok(());
        }
        let angle = (-90.0 + 360.0 * value).to_radians();
        let geometry = self.factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(Vector2::new(c.X, c.Y - r), D2D1_FIGURE_BEGIN_HOLLOW);
        let arc_size = if value > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL };
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: Vector2::new(c.X + r * angle.cos(), c.Y + r * angle.sin()),
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: arc_size,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        dc.DrawGeometry(&geometry, &brush, width, &self.round);
        Ok(())
    }
}

pub(crate) fn sparkline_fractions(values: &[f32]) -> Vec<f32> {
    if values.len() < 2 {
        return Vec::new();
    }
    let min = values.iter().copied().filter(|v| v.is_finite()).fold(f32::INFINITY, f32::min);
    let max = values.iter().copied().filter(|v| v.is_finite()).fold(f32::NEG_INFINITY, f32::max);
    if !min.is_finite() || !max.is_finite() {
        return Vec::new();
    }
    let span = max - min;
    if span <= 1e-6 {
        return vec![0.5; values.len()];
    }
    values.iter().map(|&v| ((v - min) / span).clamp(0.0, 1.0)).collect()
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_sparkline(
    factory: &ID2D1Factory1,
    dc: &ID2D1DeviceContext,
    round: &ID2D1StrokeStyle,
    fractions: &[f32],
    width: f32,
    height: f32,
    scale: f32,
    accent: Rgba,
    light: bool,
) -> Result<()> {
    if fractions.len() < 2 {
        return Ok(());
    }
    let pad_x = 4.0 * scale;
    let top_pad = 4.0 * scale;
    let bot_pad = 4.0 * scale;
    let usable_w = (width - pad_x * 2.0).max(2.0);
    let usable_h = (height - top_pad - bot_pad).max(4.0);
    let step = usable_w / (fractions.len() - 1) as f32;
    let points: Vec<Vector2> = fractions
        .iter()
        .enumerate()
        .map(|(i, &frac)| {
            let x = pad_x + i as f32 * step;
            let y = top_pad + (1.0 - frac) * usable_h;
            Vector2::new(x, y)
        })
        .collect();

    let stroke_geo = factory.CreatePathGeometry()?;
    let sink = stroke_geo.Open()?;
    sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_HOLLOW);
    for w in points.windows(2) {
        let mid_x = (w[0].X + w[1].X) / 2.0;
        sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: Vector2::new(mid_x, w[0].Y), point2: Vector2::new(mid_x, w[1].Y), point3: w[1] });
    }
    sink.EndFigure(D2D1_FIGURE_END_OPEN);
    sink.Close()?;

    let fill_geo = factory.CreatePathGeometry()?;
    let fill_sink = fill_geo.Open()?;
    fill_sink.BeginFigure(Vector2::new(points[0].X, height), D2D1_FIGURE_BEGIN_FILLED);
    fill_sink.AddLine(points[0]);
    for w in points.windows(2) {
        let mid_x = (w[0].X + w[1].X) / 2.0;
        fill_sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: Vector2::new(mid_x, w[0].Y),
            point2: Vector2::new(mid_x, w[1].Y),
            point3: w[1],
        });
    }
    fill_sink.AddLine(Vector2::new(points[points.len() - 1].X, height));
    fill_sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    fill_sink.Close()?;

    let top_alpha = if light { 0.22 } else { 0.26 };
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: Rgba(accent.0, accent.1, accent.2, top_alpha).d2d() },
        D2D1_GRADIENT_STOP { position: 1.0, color: Rgba(accent.0, accent.1, accent.2, 0.0).d2d() },
    ];
    let collection = windows::Win32::Graphics::Direct2D::ID2D1RenderTarget::CreateGradientStopCollection(
        dc,
        &stops,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    )?;
    let grad = dc.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(0.0, 0.0), endPoint: Vector2::new(0.0, height) },
        None,
        &collection,
    )?;
    dc.FillGeometry(&fill_geo, &grad, None);

    let line_brush = dc.CreateSolidColorBrush(&accent.d2d(), None)?;
    dc.DrawGeometry(&stroke_geo, &line_brush, 1.75 * scale, round);

    let last = points[points.len() - 1];
    let ring = if light { Rgba(1.0, 1.0, 1.0, 0.96) } else { Rgba(0.14, 0.16, 0.22, 0.96) };
    let ring_brush = dc.CreateSolidColorBrush(&ring.d2d(), None)?;
    dc.FillEllipse(&D2D1_ELLIPSE { point: last, radiusX: 3.4 * scale, radiusY: 3.4 * scale }, &ring_brush);
    dc.FillEllipse(&D2D1_ELLIPSE { point: last, radiusX: 2.2 * scale, radiusY: 2.2 * scale }, &line_brush);
    Ok(())
}

pub(crate) fn suffix_range(text: &str) -> Option<(u32, u32)> {
    let bytes = text.as_bytes();
    if bytes.ends_with(b"%") && bytes.len() >= 2 && bytes[bytes.len() - 2].is_ascii_digit() {
        let split = text.len() - 1;
        let start = text[..split].encode_utf16().count() as u32;
        return Some((start, 1));
    }
    if (bytes.ends_with(b" AM") || bytes.ends_with(b" PM")) && bytes.len() >= 4 && bytes[bytes.len() - 4].is_ascii_digit() {
        let split = text.len() - 3;
        let start = text[..split].encode_utf16().count() as u32;
        return Some((start, 3));
    }
    let slash = text.rfind('/')?;
    let tail = &bytes[slash + 1..];
    if tail.is_empty() || !tail.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if slash == 0 || !bytes[slash - 1].is_ascii_digit() {
        return None;
    }
    let start = text[..slash].encode_utf16().count() as u32;
    let length = text[slash..].encode_utf16().count() as u32;
    Some((start, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparkline_fractions_scale_ranges_and_handle_flat_series() {
        assert!(sparkline_fractions(&[]).is_empty());
        assert!(sparkline_fractions(&[42.0]).is_empty());
        assert_eq!(sparkline_fractions(&[5.0, 5.0, 5.0]), vec![0.5, 0.5, 0.5]);
        assert_eq!(sparkline_fractions(&[10.0, 15.0, 20.0]), vec![0.0, 0.5, 1.0]);
        let small = sparkline_fractions(&[0.001, 0.0015, 0.002]);
        assert!((small[0] - 0.0).abs() < 1e-4 && (small[1] - 0.5).abs() < 1e-4 && (small[2] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn suffix_range_dims_units_and_denominators_only_after_digits() {
        assert_eq!(suffix_range("83%"), Some((2, 1)));
        assert_eq!(suffix_range("7/9"), Some((1, 2)));
        assert_eq!(suffix_range("14/14"), Some((2, 3)));
        assert_eq!(suffix_range("100%"), Some((3, 1)));
        assert_eq!(suffix_range("2:30 PM"), Some((4, 3)));
        assert_eq!(suffix_range("10:00 AM"), Some((5, 3)));
        assert_eq!(suffix_range("AM"), None);
        assert_eq!(suffix_range("SPAM"), None);
        assert_eq!(suffix_range("a/b"), None);
        assert_eq!(suffix_range("%"), None);
        assert_eq!(suffix_range("Ready"), None);
    }
}
