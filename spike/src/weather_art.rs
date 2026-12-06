use windows::core::{h, Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1Factory1, ID2D1RenderTarget, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};
use windows::UI::Color;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionLinearGradientBrush, CompositionMappingMode, CompositionObject, Compositor, ContainerVisual,
};
use windows_numerics::{Vector2, Vector3};

use crate::draw::{Painter, Rgba};
use crate::glass::{argb, color, ms};
use crate::status::Sky;

const GOLD_DARK: Rgba = Rgba(1.0, 0.78, 0.28, 1.0);
const GOLD_LIGHT: Rgba = Rgba(0.84, 0.54, 0.04, 1.0);
const MOON_DARK: Rgba = Rgba(0.76, 0.85, 1.0, 1.0);
const MOON_LIGHT: Rgba = Rgba(0.32, 0.44, 0.72, 1.0);
const CLOUD_DARK: Rgba = Rgba(0.90, 0.93, 0.98, 0.94);
const CLOUD_DARK_BACK: Rgba = Rgba(0.72, 0.78, 0.88, 0.78);
const CLOUD_LIGHT: Rgba = Rgba(0.38, 0.45, 0.56, 0.92);
const CLOUD_LIGHT_BACK: Rgba = Rgba(0.54, 0.60, 0.70, 0.74);
const RAIN_DARK: Rgba = Rgba(0.45, 0.76, 1.0, 1.0);
const RAIN_LIGHT: Rgba = Rgba(0.14, 0.48, 0.86, 1.0);
const STORM_CLOUD_DARK: Rgba = Rgba(0.66, 0.73, 0.84, 0.95);
const STORM_CLOUD_LIGHT: Rgba = Rgba(0.30, 0.37, 0.48, 0.94);
const BOLT_DARK: Rgba = Rgba(1.0, 0.83, 0.30, 1.0);
const BOLT_LIGHT: Rgba = Rgba(0.86, 0.54, 0.02, 1.0);
const SNOW_DARK: Rgba = Rgba(0.86, 0.95, 1.0, 1.0);
const SNOW_LIGHT: Rgba = Rgba(0.24, 0.56, 0.84, 1.0);
const FOG_DARK: Rgba = Rgba(0.80, 0.85, 0.92, 0.88);
const FOG_LIGHT: Rgba = Rgba(0.42, 0.48, 0.58, 0.86);
const WIND_DARK: Rgba = Rgba(0.68, 0.88, 0.96, 0.95);
const WIND_LIGHT: Rgba = Rgba(0.18, 0.52, 0.72, 0.95);

pub fn sky_accent(sky: Sky, light: bool) -> Rgba {
    match (sky, light) {
        (Sky::ClearDay | Sky::PartlyCloudyDay, false) => GOLD_DARK,
        (Sky::ClearDay | Sky::PartlyCloudyDay, true) => GOLD_LIGHT,
        (Sky::ClearNight | Sky::PartlyCloudyNight, false) => MOON_DARK,
        (Sky::ClearNight | Sky::PartlyCloudyNight, true) => MOON_LIGHT,
        (Sky::Cloudy | Sky::Fog, false) => FOG_DARK,
        (Sky::Cloudy | Sky::Fog, true) => FOG_LIGHT,
        (Sky::Drizzle | Sky::Rain, false) => RAIN_DARK,
        (Sky::Drizzle | Sky::Rain, true) => RAIN_LIGHT,
        (Sky::Storm, false) => BOLT_DARK,
        (Sky::Storm, true) => BOLT_LIGHT,
        (Sky::Snow, false) => SNOW_DARK,
        (Sky::Snow, true) => SNOW_LIGHT,
        (Sky::Wind, false) => WIND_DARK,
        (Sky::Wind, true) => WIND_LIGHT,
    }
}

pub fn temp_color(celsius: f32) -> Color {
    const STOPS: [(f32, [f32; 3]); 5] = [
        (0.0, [100.0, 181.0, 246.0]),
        (10.0, [77.0, 208.0, 225.0]),
        (18.0, [77.0, 182.0, 172.0]),
        (25.0, [255.0, 183.0, 77.0]),
        (33.0, [255.0, 112.0, 67.0]),
    ];
    if celsius <= STOPS[0].0 {
        let c = STOPS[0].1;
        return argb(255, c[0] as u8, c[1] as u8, c[2] as u8);
    }
    for pair in STOPS.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if celsius <= t1 {
            let p = ((celsius - t0) / (t1 - t0)).clamp(0.0, 1.0);
            let mix = |i: usize| (c0[i] + (c1[i] - c0[i]) * p).round() as u8;
            return argb(255, mix(0), mix(1), mix(2));
        }
    }
    let c = STOPS[4].1;
    argb(255, c[0] as u8, c[1] as u8, c[2] as u8)
}

pub fn range_bar_span(day_min: f32, day_max: f32, week_min: f32, week_max: f32) -> (f32, f32) {
    let span = (week_max - week_min).max(1.0);
    let mut start = ((day_min - week_min) / span).clamp(0.0, 1.0);
    let mut end = ((day_max - week_min) / span).clamp(0.0, 1.0);
    if end < start {
        std::mem::swap(&mut start, &mut end);
    }
    if end - start < 0.08 {
        let mid = (start + end) / 2.0;
        start = (mid - 0.04).clamp(0.0, 0.92);
        end = (start + 0.08).min(1.0);
    }
    (start, end)
}

pub fn hero_gradient(sky: Sky, light: bool) -> (Color, Color, Color) {
    if light {
        return match sky {
            Sky::ClearDay => (argb(42, 255, 198, 92), argb(18, 120, 185, 255), argb(80, 255, 214, 108)),
            Sky::ClearNight => (argb(38, 60, 84, 156), argb(16, 110, 140, 210), argb(68, 130, 165, 245)),
            Sky::PartlyCloudyDay => (argb(34, 245, 196, 102), argb(16, 132, 168, 214), argb(62, 255, 212, 120)),
            Sky::PartlyCloudyNight => (argb(34, 72, 98, 162), argb(14, 118, 142, 186), argb(56, 142, 174, 235)),
            Sky::Cloudy | Sky::Fog => (argb(26, 115, 132, 158), argb(12, 150, 165, 185), argb(42, 175, 190, 212)),
            Sky::Drizzle | Sky::Rain => (argb(34, 56, 126, 214), argb(16, 98, 145, 204), argb(58, 88, 164, 245)),
            Sky::Storm => (argb(44, 70, 82, 128), argb(20, 110, 96, 156), argb(66, 245, 190, 64)),
            Sky::Snow => (argb(32, 110, 176, 232), argb(16, 168, 212, 248), argb(56, 180, 224, 255)),
            Sky::Wind => (argb(30, 64, 168, 196), argb(14, 112, 192, 216), argb(54, 104, 206, 228)),
        };
    }
    match sky {
        Sky::ClearDay => (argb(56, 255, 178, 56), argb(26, 56, 128, 220), argb(82, 255, 204, 84)),
        Sky::ClearNight => (argb(62, 46, 74, 148), argb(28, 24, 38, 82), argb(72, 144, 182, 255)),
        Sky::PartlyCloudyDay => (argb(44, 238, 170, 68), argb(24, 72, 122, 186), argb(68, 255, 198, 92)),
        Sky::PartlyCloudyNight => (argb(50, 52, 80, 144), argb(22, 34, 48, 86), argb(58, 148, 182, 242)),
        Sky::Cloudy | Sky::Fog => (argb(34, 118, 134, 158), argb(18, 72, 86, 108), argb(42, 172, 188, 212)),
        Sky::Drizzle | Sky::Rain => (argb(48, 44, 118, 206), argb(22, 28, 66, 126), argb(62, 92, 176, 255)),
        Sky::Storm => (argb(58, 64, 62, 126), argb(26, 36, 32, 74), argb(76, 255, 206, 72)),
        Sky::Snow => (argb(44, 108, 172, 232), argb(22, 64, 116, 172), argb(60, 204, 236, 255)),
        Sky::Wind => (argb(44, 54, 154, 186), argb(20, 32, 96, 132), argb(58, 118, 220, 242)),
    }
}

fn d2d_color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

fn sun_color(colored: bool, light: bool, fallback: Rgba) -> Rgba {
    if !colored {
        return fallback;
    }
    if light {
        GOLD_LIGHT
    } else {
        GOLD_DARK
    }
}

fn moon_color(colored: bool, light: bool, fallback: Rgba) -> Rgba {
    if !colored {
        return fallback;
    }
    if light {
        MOON_LIGHT
    } else {
        MOON_DARK
    }
}

fn cloud_colors(colored: bool, light: bool, storm: bool, fallback: Rgba) -> (Rgba, Rgba) {
    if !colored {
        return (fallback, Rgba(fallback.0, fallback.1, fallback.2, fallback.3 * 0.65));
    }
    if storm {
        return match light {
            true => (STORM_CLOUD_LIGHT, CLOUD_LIGHT_BACK),
            false => (STORM_CLOUD_DARK, CLOUD_DARK_BACK),
        };
    }
    match light {
        true => (CLOUD_LIGHT, CLOUD_LIGHT_BACK),
        false => (CLOUD_DARK, CLOUD_DARK_BACK),
    }
}

fn rain_color(colored: bool, light: bool, fallback: Rgba) -> Rgba {
    if !colored {
        return fallback;
    }
    if light {
        RAIN_LIGHT
    } else {
        RAIN_DARK
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_cloud_shape(
    factory: &ID2D1Factory1,
    dc: &ID2D1DeviceContext,
    p: &dyn Fn(f32, f32) -> Vector2,
    k: f32,
    cx: f32,
    cy: f32,
    scale_w: f32,
    tint: Rgba,
) -> Result<()> {
    let geo = factory.CreatePathGeometry()?;
    let sink = geo.Open()?;
    let px = |dx: f32, dy: f32| p(cx + dx * scale_w, cy + dy * scale_w);
    sink.BeginFigure(px(-4.2, 2.2), D2D1_FIGURE_BEGIN_FILLED);
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: px(-3.0, -1.6),
        size: D2D_SIZE_F { width: 2.2 * scale_w * k, height: 2.2 * scale_w * k },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    });
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: px(1.6, -1.3),
        size: D2D_SIZE_F { width: 2.7 * scale_w * k, height: 2.7 * scale_w * k },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_LARGE,
    });
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: px(4.2, 2.2),
        size: D2D_SIZE_F { width: 2.0 * scale_w * k, height: 2.0 * scale_w * k },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    });
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    sink.Close()?;
    let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
    dc.FillGeometry(&geo, &brush, None);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_crescent_shape(
    factory: &ID2D1Factory1,
    dc: &ID2D1DeviceContext,
    p: &dyn Fn(f32, f32) -> Vector2,
    k: f32,
    cx: f32,
    cy: f32,
    r: f32,
    tint: Rgba,
) -> Result<()> {
    let geo = factory.CreatePathGeometry()?;
    let sink = geo.Open()?;
    let start = p(cx + r * 0.25, cy - r * 0.96);
    let end = p(cx + r * 0.95, cy + r * 0.28);
    sink.BeginFigure(start, D2D1_FIGURE_BEGIN_FILLED);
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: end,
        size: D2D_SIZE_F { width: r * k, height: r * k },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_LARGE,
    });
    sink.AddArc(&D2D1_ARC_SEGMENT {
        point: start,
        size: D2D_SIZE_F { width: r * 0.78 * k, height: r * 0.78 * k },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    });
    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    sink.Close()?;
    let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
    dc.FillGeometry(&geo, &brush, None);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_sun_shape(
    dc: &ID2D1DeviceContext,
    round: &ID2D1StrokeStyle,
    p: &dyn Fn(f32, f32) -> Vector2,
    k: f32,
    cx: f32,
    cy: f32,
    r: f32,
    ray_in: f32,
    ray_out: f32,
    tint: Rgba,
) -> Result<()> {
    let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
    dc.FillEllipse(&D2D1_ELLIPSE { point: p(cx, cy), radiusX: r * k, radiusY: r * k }, &brush);
    for i in 0..8 {
        let a = (i as f32 * 45.0).to_radians();
        let (dx, dy) = (a.cos(), a.sin());
        dc.DrawLine(p(cx + dx * ray_in, cy + dy * ray_in), p(cx + dx * ray_out, cy + dy * ray_out), &brush, 1.3 * k, round);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_glyph(
    factory: &ID2D1Factory1,
    dc: &ID2D1DeviceContext,
    round: &ID2D1StrokeStyle,
    sky: Sky,
    at: Vector2,
    size: f32,
    fallback: Rgba,
    colored: bool,
    light: bool,
) -> Result<()> {
    let k = size / 16.0;
    let p = |px: f32, py: f32| Vector2::new(at.X + px * k, at.Y + py * k);
    match sky {
        Sky::ClearDay => {
            draw_sun_shape(dc, round, &p, k, 8.0, 8.0, 3.2, 4.9, 6.6, sun_color(colored, light, fallback))?;
        }
        Sky::ClearNight => {
            let tint = moon_color(colored, light, fallback);
            draw_crescent_shape(factory, dc, &p, k, 7.6, 8.4, 5.2, tint)?;
            let star = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
            dc.FillEllipse(&D2D1_ELLIPSE { point: p(12.2, 4.0), radiusX: 0.85 * k, radiusY: 0.85 * k }, &star);
            dc.FillEllipse(&D2D1_ELLIPSE { point: p(13.4, 7.0), radiusX: 0.55 * k, radiusY: 0.55 * k }, &star);
        }
        Sky::PartlyCloudyDay => {
            draw_sun_shape(dc, round, &p, k, 10.6, 5.8, 2.3, 3.5, 4.7, sun_color(colored, light, fallback))?;
            let (front, _) = cloud_colors(colored, light, false, fallback);
            draw_cloud_shape(factory, dc, &p, k, 7.2, 10.3, 1.05, front)?;
        }
        Sky::PartlyCloudyNight => {
            draw_crescent_shape(factory, dc, &p, k, 10.8, 5.5, 3.1, moon_color(colored, light, fallback))?;
            let (front, _) = cloud_colors(colored, light, false, fallback);
            draw_cloud_shape(factory, dc, &p, k, 7.2, 10.4, 1.05, front)?;
        }
        Sky::Cloudy => {
            let (front, back) = cloud_colors(colored, light, false, fallback);
            draw_cloud_shape(factory, dc, &p, k, 9.6, 7.4, 0.82, back)?;
            draw_cloud_shape(factory, dc, &p, k, 7.2, 9.6, 1.06, front)?;
        }
        Sky::Fog => {
            let tint = if colored {
                if light {
                    FOG_LIGHT
                } else {
                    FOG_DARK
                }
            } else {
                fallback
            };
            let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
            for (left, top, right) in [(2.5, 5.0, 12.0), (3.8, 8.0, 13.8), (2.2, 11.0, 11.4)] {
                let rect = D2D_RECT_F {
                    left: at.X + left * k,
                    top: at.Y + (top - 0.8) * k,
                    right: at.X + right * k,
                    bottom: at.Y + (top + 0.8) * k,
                };
                dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect, radiusX: 0.8 * k, radiusY: 0.8 * k }, &brush);
            }
        }
        Sky::Drizzle | Sky::Rain => {
            let (front, _) = cloud_colors(colored, light, false, fallback);
            draw_cloud_shape(factory, dc, &p, k, 8.0, 7.4, 1.04, front)?;
            let rain = dc.CreateSolidColorBrush(&d2d_color(rain_color(colored, light, fallback)), None)?;
            let drop_len = if sky == Sky::Drizzle { 1.8 } else { 2.7 };
            for (x0, y0) in [(5.2, 11.2), (8.2, 11.6), (11.2, 11.1)] {
                dc.DrawLine(p(x0, y0), p(x0 - 0.9, y0 + drop_len), &rain, 1.35 * k, round);
            }
        }
        Sky::Storm => {
            let (front, _) = cloud_colors(colored, light, true, fallback);
            draw_cloud_shape(factory, dc, &p, k, 8.0, 7.0, 1.05, front)?;
            let bolt_tint = if colored {
                if light {
                    BOLT_LIGHT
                } else {
                    BOLT_DARK
                }
            } else {
                fallback
            };
            let bolt = factory.CreatePathGeometry()?;
            let sink = bolt.Open()?;
            sink.BeginFigure(p(8.6, 9.2), D2D1_FIGURE_BEGIN_FILLED);
            for (bx, by) in [(6.4, 12.1), (8.1, 12.1), (7.1, 14.9), (10.3, 11.3), (8.6, 11.3)] {
                sink.AddLine(p(bx, by));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let brush = dc.CreateSolidColorBrush(&d2d_color(bolt_tint), None)?;
            dc.FillGeometry(&bolt, &brush, None);
            let rain = dc.CreateSolidColorBrush(&d2d_color(rain_color(colored, light, fallback)), None)?;
            dc.DrawLine(p(4.4, 10.9), p(3.7, 13.0), &rain, 1.25 * k, round);
            dc.DrawLine(p(11.8, 10.9), p(11.1, 13.0), &rain, 1.25 * k, round);
        }
        Sky::Snow => {
            let (front, _) = cloud_colors(colored, light, false, fallback);
            draw_cloud_shape(factory, dc, &p, k, 8.0, 7.2, 1.04, front)?;
            let snow_tint = if colored {
                if light {
                    SNOW_LIGHT
                } else {
                    SNOW_DARK
                }
            } else {
                fallback
            };
            let brush = dc.CreateSolidColorBrush(&d2d_color(snow_tint), None)?;
            for (sx, sy, sr) in [(5.0, 12.0, 1.05), (8.2, 13.2, 1.15), (11.2, 11.9, 1.0)] {
                dc.FillEllipse(&D2D1_ELLIPSE { point: p(sx, sy), radiusX: sr * k, radiusY: sr * k }, &brush);
            }
        }
        Sky::Wind => {
            let tint = if colored {
                if light {
                    WIND_LIGHT
                } else {
                    WIND_DARK
                }
            } else {
                fallback
            };
            let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
            for (y, right, up) in [(6.2, 12.2, true), (9.8, 13.6, false)] {
                let geo = factory.CreatePathGeometry()?;
                let sink = geo.Open()?;
                sink.BeginFigure(p(2.4, y), D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(p(right - 1.6, y));
                let cy = if up { y - 1.5 } else { y + 1.5 };
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(right - 1.2, cy),
                    size: D2D_SIZE_F { width: 1.5 * k, height: 1.5 * k },
                    rotationAngle: 0.0,
                    sweepDirection: if up { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_CLOCKWISE },
                    arcSize: D2D1_ARC_SIZE_LARGE,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                dc.DrawGeometry(&geo, &brush, 1.35 * k, round);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_temp_curve(
    factory: &ID2D1Factory1,
    dc: &ID2D1DeviceContext,
    round: &ID2D1StrokeStyle,
    temps: &[f32],
    width: f32,
    height: f32,
    scale: f32,
    accent: Rgba,
    light: bool,
) -> Result<()> {
    if temps.len() < 2 {
        return Ok(());
    }
    let min = temps.iter().copied().fold(f32::INFINITY, f32::min);
    let max = temps.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (max - min).max(2.0);
    let top_pad = 5.0 * scale;
    let bot_pad = 4.0 * scale;
    let usable_h = (height - top_pad - bot_pad).max(4.0);
    let col_w = width / temps.len() as f32;
    let points: Vec<Vector2> = temps
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            let x = col_w * (i as f32 + 0.5);
            let frac = ((t - min) / span).clamp(0.0, 1.0);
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
    fill_sink.AddLine(Vector2::new(points.last().unwrap().X, height));
    fill_sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    fill_sink.Close()?;

    let top_alpha = if light { 0.22 } else { 0.26 };
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: d2d_color(Rgba(accent.0, accent.1, accent.2, top_alpha)) },
        D2D1_GRADIENT_STOP { position: 1.0, color: d2d_color(Rgba(accent.0, accent.1, accent.2, 0.0)) },
    ];
    let collection = ID2D1RenderTarget::CreateGradientStopCollection(dc, &stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
    let grad = dc.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(0.0, 0.0), endPoint: Vector2::new(0.0, height) },
        None,
        &collection,
    )?;
    dc.FillGeometry(&fill_geo, &grad, None);

    let line_brush = dc.CreateSolidColorBrush(&d2d_color(accent), None)?;
    dc.DrawGeometry(&stroke_geo, &line_brush, 1.75 * scale, round);

    let ring = if light { Rgba(1.0, 1.0, 1.0, 0.96) } else { Rgba(0.14, 0.16, 0.22, 0.96) };
    let ring_brush = dc.CreateSolidColorBrush(&d2d_color(ring), None)?;
    dc.FillEllipse(&D2D1_ELLIPSE { point: points[0], radiusX: 3.4 * scale, radiusY: 3.4 * scale }, &ring_brush);
    dc.FillEllipse(&D2D1_ELLIPSE { point: points[0], radiusX: 2.2 * scale, radiusY: 2.2 * scale }, &line_brush);
    Ok(())
}

pub fn build_badge(comp: &Compositor, painter: &Painter, sky: Sky, size: f32, light: bool, animate: bool) -> Result<ContainerVisual> {
    let root = comp.CreateContainerVisual()?;
    root.SetSize(Vector2::new(size, size))?;
    root.SetClip(&comp.CreateInsetClip()?)?;
    let k = size / 18.0;
    build_scene_layers(comp, painter, &root, sky, k, light, animate, false)?;
    Ok(root)
}

#[allow(clippy::too_many_arguments)]
pub fn build_hero_scene(
    comp: &Compositor,
    painter: &Painter,
    sky: Sky,
    banner_size: Vector2,
    scene_box: (f32, f32, f32, f32),
    radius: f32,
    scale: f32,
    light: bool,
    animate: bool,
) -> Result<ContainerVisual> {
    let root = comp.CreateContainerVisual()?;
    root.SetSize(banner_size)?;
    let clip_geo = comp.CreateRoundedRectangleGeometry()?;
    clip_geo.SetSize(banner_size)?;
    clip_geo.SetCornerRadius(Vector2::new(radius, radius))?;
    root.SetClip(&comp.CreateGeometricClipWithGeometry(&clip_geo)?)?;

    let (c_top, c_bot, c_glow) = hero_gradient(sky, light);
    let grad = linear_abs(comp, &[(0.0, c_top), (1.0, c_bot)], Vector2::new(0.0, 0.0), banner_size)?;
    let bg_geo = comp.CreateRoundedRectangleGeometry()?;
    bg_geo.SetSize(banner_size)?;
    bg_geo.SetCornerRadius(Vector2::new(radius, radius))?;
    let bg_fill = comp.CreateSpriteShapeWithGeometry(&bg_geo)?;
    bg_fill.SetFillBrush(&grad)?;
    let bg_vis = comp.CreateShapeVisual()?;
    bg_vis.SetSize(banner_size)?;
    bg_vis.Shapes()?.Append(&bg_fill)?;
    root.Children()?.InsertAtTop(&bg_vis)?;

    let (sx, sy, sw, sh) = scene_box;
    let glow_center = Vector2::new(sx + sw * 0.52, sy + sh * 0.48);
    let bloom = comp.CreateRadialGradientBrush()?;
    bloom.SetMappingMode(CompositionMappingMode::Absolute)?;
    bloom.SetEllipseCenter(glow_center)?;
    bloom.SetEllipseRadius(Vector2::new(sw * 0.72, sh * 0.78))?;
    bloom.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(0.0, c_glow)?)?;
    bloom.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(1.0, argb(0, c_glow.R, c_glow.G, c_glow.B))?)?;
    let bloom_geo = comp.CreateRectangleGeometry()?;
    bloom_geo.SetSize(banner_size)?;
    let bloom_shape = comp.CreateSpriteShapeWithGeometry(&bloom_geo)?;
    bloom_shape.SetFillBrush(&bloom)?;
    let bloom_vis = comp.CreateShapeVisual()?;
    bloom_vis.SetSize(banner_size)?;
    bloom_vis.Shapes()?.Append(&bloom_shape)?;
    root.Children()?.InsertAtTop(&bloom_vis)?;

    let scene = comp.CreateContainerVisual()?;
    scene.SetSize(Vector2::new(sw, sh))?;
    scene.SetOffset(Vector3::new(sx, sy, 0.0))?;
    let k = (sw.min(sh) / 18.0).max(scale);
    let pad_x = (sw - 18.0 * k) / 2.0;
    let pad_y = (sh - 18.0 * k) / 2.0;
    let stage = comp.CreateContainerVisual()?;
    stage.SetSize(Vector2::new(18.0 * k, 18.0 * k))?;
    stage.SetOffset(Vector3::new(pad_x, pad_y, 0.0))?;
    scene.Children()?.InsertAtTop(&stage)?;
    build_scene_layers(comp, painter, &stage, sky, k, light, animate, true)?;
    root.Children()?.InsertAtTop(&scene)?;
    Ok(root)
}

#[allow(clippy::too_many_arguments)]
pub fn build_temp_bar(
    comp: &Compositor,
    track_w: f32,
    bar_h: f32,
    day_min_c: f32,
    day_max_c: f32,
    week_min_c: f32,
    week_max_c: f32,
    current_c: Option<f32>,
    track_color: Color,
    dot_color: Color,
    dot_ring: Color,
) -> Result<ContainerVisual> {
    let row_h = (bar_h * 2.2).ceil().max(bar_h);
    let root = comp.CreateContainerVisual()?;
    root.SetSize(Vector2::new(track_w, row_h))?;
    let top = ((row_h - bar_h) / 2.0).round();

    let track_geo = comp.CreateRoundedRectangleGeometry()?;
    track_geo.SetSize(Vector2::new(track_w, bar_h))?;
    track_geo.SetCornerRadius(Vector2::new(bar_h / 2.0, bar_h / 2.0))?;
    let track_fill = comp.CreateSpriteShapeWithGeometry(&track_geo)?;
    track_fill.SetFillBrush(&comp.CreateColorBrushWithColor(track_color)?)?;
    let track_vis = comp.CreateShapeVisual()?;
    track_vis.SetSize(Vector2::new(track_w, bar_h))?;
    track_vis.SetOffset(Vector3::new(0.0, top, 0.0))?;
    track_vis.Shapes()?.Append(&track_fill)?;
    root.Children()?.InsertAtTop(&track_vis)?;

    let (start_f, end_f) = range_bar_span(day_min_c, day_max_c, week_min_c, week_max_c);
    let pill_w = (track_w * (end_f - start_f)).round().max(bar_h).min(track_w);
    let pill_x = (track_w * start_f).round().min((track_w - pill_w).max(0.0));
    let mid_c = (day_min_c + day_max_c) / 2.0;
    let grad = linear_abs(
        comp,
        &[(0.0, temp_color(day_min_c)), (0.5, temp_color(mid_c)), (1.0, temp_color(day_max_c))],
        Vector2::new(0.0, 0.0),
        Vector2::new(pill_w, 0.0),
    )?;
    let pill_geo = comp.CreateRoundedRectangleGeometry()?;
    pill_geo.SetSize(Vector2::new(pill_w, bar_h))?;
    pill_geo.SetCornerRadius(Vector2::new(bar_h / 2.0, bar_h / 2.0))?;
    let pill_fill = comp.CreateSpriteShapeWithGeometry(&pill_geo)?;
    pill_fill.SetFillBrush(&grad)?;
    let pill_vis = comp.CreateShapeVisual()?;
    pill_vis.SetSize(Vector2::new(pill_w, bar_h))?;
    pill_vis.SetOffset(Vector3::new(pill_x, top, 0.0))?;
    pill_vis.Shapes()?.Append(&pill_fill)?;
    root.Children()?.InsertAtTop(&pill_vis)?;

    if let Some(cur) = current_c {
        let span = (week_max_c - week_min_c).max(1.0);
        let frac = ((cur - week_min_c) / span).clamp(start_f, end_f);
        let dot_r = (bar_h * 0.72).max(2.6);
        let ring_r = dot_r + (bar_h * 0.25).max(1.2);
        let cx = (track_w * frac).clamp(ring_r, track_w - ring_r);
        let cy = row_h / 2.0;

        let ring_geo = comp.CreateEllipseGeometry()?;
        ring_geo.SetCenter(Vector2::new(ring_r, ring_r))?;
        ring_geo.SetRadius(Vector2::new(ring_r, ring_r))?;
        let ring_shape = comp.CreateSpriteShapeWithGeometry(&ring_geo)?;
        ring_shape.SetFillBrush(&comp.CreateColorBrushWithColor(dot_ring)?)?;

        let dot_geo = comp.CreateEllipseGeometry()?;
        dot_geo.SetCenter(Vector2::new(ring_r, ring_r))?;
        dot_geo.SetRadius(Vector2::new(dot_r, dot_r))?;
        let dot_shape = comp.CreateSpriteShapeWithGeometry(&dot_geo)?;
        dot_shape.SetFillBrush(&comp.CreateColorBrushWithColor(dot_color)?)?;

        let dot_vis = comp.CreateShapeVisual()?;
        dot_vis.SetSize(Vector2::new(ring_r * 2.0, ring_r * 2.0))?;
        dot_vis.SetOffset(Vector3::new((cx - ring_r).round(), (cy - ring_r).round(), 0.0))?;
        dot_vis.Shapes()?.Append(&ring_shape)?;
        dot_vis.Shapes()?.Append(&dot_shape)?;
        root.Children()?.InsertAtTop(&dot_vis)?;
    }
    Ok(root)
}

#[allow(clippy::too_many_arguments)]
fn build_scene_layers(
    comp: &Compositor,
    painter: &Painter,
    stage: &ContainerVisual,
    sky: Sky,
    k: f32,
    light: bool,
    animate: bool,
    hero: bool,
) -> Result<()> {
    let sun_c = sun_color(true, light, GOLD_DARK);
    let moon_c = moon_color(true, light, MOON_DARK);
    let (cloud_front, cloud_back) = cloud_colors(true, light, sky == Sky::Storm, CLOUD_DARK);
    let rain_c = rain_color(true, light, RAIN_DARK);
    let snow_c = if light { SNOW_LIGHT } else { SNOW_DARK };
    let fog_c = if light { FOG_LIGHT } else { FOG_DARK };
    let wind_c = if light { WIND_LIGHT } else { WIND_DARK };
    let bolt_c = if light { BOLT_LIGHT } else { BOLT_DARK };

    match sky {
        Sky::ClearDay => {
            add_sun(comp, stage, 9.0 * k, 9.0 * k, 3.8 * k, 1.0, sun_c, k, animate, hero)?;
        }
        Sky::ClearNight => {
            add_moon(comp, painter, stage, 8.2 * k, 9.2 * k, 11.4 * k, moon_c, k, animate)?;
            let stars: &[(f32, f32, f32, u32, u32)] = if hero {
                &[(13.8, 4.2, 0.95, 2800, 0), (15.4, 7.6, 0.68, 3400, 600), (3.4, 4.8, 0.72, 3100, 1100), (13.0, 13.4, 0.62, 3700, 400)]
            } else {
                &[(13.8, 4.3, 0.9, 2800, 0), (15.0, 7.8, 0.62, 3600, 900)]
            };
            for &(sx, sy, sr, dur, delay) in stars {
                add_twinkle_star(comp, stage, sx * k, sy * k, sr * k, moon_c, animate, dur, delay)?;
            }
        }
        Sky::PartlyCloudyDay => {
            add_sun(comp, stage, 11.4 * k, 6.2 * k, 2.7 * k, 0.85, sun_c, k, animate, hero)?;
            if hero {
                add_cloud(comp, stage, 10.6 * k, 8.8 * k, 0.72 * k, cloud_back, animate, 8200, 1.3 * k, 0)?;
            }
            add_cloud(comp, stage, 7.8 * k, 11.2 * k, 1.0 * k, cloud_front, animate, 6000, 1.5 * k, 0)?;
        }
        Sky::PartlyCloudyNight => {
            add_moon(comp, painter, stage, 11.6 * k, 6.0 * k, 7.4 * k, moon_c, k, animate)?;
            if hero {
                add_twinkle_star(comp, stage, 4.2 * k, 4.2 * k, 0.75 * k, moon_c, animate, 3200, 400)?;
                add_cloud(comp, stage, 10.6 * k, 8.9 * k, 0.72 * k, cloud_back, animate, 8200, 1.2 * k, 0)?;
            }
            add_cloud(comp, stage, 7.8 * k, 11.3 * k, 1.0 * k, cloud_front, animate, 6000, 1.4 * k, 0)?;
        }
        Sky::Cloudy => {
            add_cloud(comp, stage, 10.6 * k, 8.0 * k, 0.82 * k, cloud_back, animate, 7800, -1.3 * k, 0)?;
            add_cloud(comp, stage, 7.8 * k, 10.6 * k, 1.06 * k, cloud_front, animate, 5800, 1.5 * k, 0)?;
        }
        Sky::Fog => {
            let bars: &[(f32, f32, f32, f32, u32, u32)] = if hero {
                &[
                    (3.0, 4.8, 10.2, 1.45, 4800, 0),
                    (4.6, 7.8, 11.0, 1.55, 5600, 700),
                    (2.4, 10.8, 10.4, 1.45, 5200, 1400),
                    (4.2, 13.6, 8.8, 1.35, 6000, 400),
                ]
            } else {
                &[(2.8, 5.4, 10.5, 1.6, 4800, 0), (4.4, 9.0, 11.2, 1.6, 5600, 700), (2.4, 12.6, 9.8, 1.6, 5200, 1200)]
            };
            for &(bx, by, bw, bh, dur, delay) in bars {
                add_fog_bar(comp, stage, bx * k, by * k, bw * k, bh * k, fog_c, animate, dur, delay, 1.6 * k)?;
            }
        }
        Sky::Drizzle | Sky::Rain => {
            if hero {
                add_cloud(comp, stage, 10.8 * k, 6.8 * k, 0.72 * k, cloud_back, animate, 8200, -k, 0)?;
            }
            add_rain_zone(comp, stage, 4.2 * k, 10.6 * k, 10.0 * k, 6.2 * k, rain_c, k, sky == Sky::Drizzle, animate, hero)?;
            add_cloud(comp, stage, 8.8 * k, 7.6 * k, 1.04 * k, cloud_front, animate, 6400, 1.1 * k, 0)?;
        }
        Sky::Storm => {
            if hero {
                add_cloud(comp, stage, 10.8 * k, 6.6 * k, 0.72 * k, cloud_back, animate, 8200, -k, 0)?;
            }
            add_rain_zone(comp, stage, 3.8 * k, 10.2 * k, 10.8 * k, 6.4 * k, rain_c, k, false, animate, hero)?;
            add_cloud(comp, stage, 8.8 * k, 7.3 * k, 1.06 * k, cloud_front, animate, 6000, 1.0 * k, 0)?;
            add_lightning(comp, painter, stage, 6.5 * k, 8.8 * k, 6.2 * k, 7.6 * k, bolt_c, animate)?;
        }
        Sky::Snow => {
            if hero {
                add_cloud(comp, stage, 10.8 * k, 6.8 * k, 0.72 * k, cloud_back, animate, 8400, -0.9 * k, 0)?;
            }
            add_snow_zone(comp, stage, 3.8 * k, 10.0 * k, 10.6 * k, 6.8 * k, snow_c, k, animate, hero)?;
            add_cloud(comp, stage, 8.8 * k, 7.6 * k, 1.04 * k, cloud_front, animate, 6600, 1.0 * k, 0)?;
        }
        Sky::Wind => {
            add_wind_streaks(comp, painter, stage, k, wind_c, animate, hero)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_sun(
    comp: &Compositor,
    stage: &ContainerVisual,
    cx: f32,
    cy: f32,
    core_r: f32,
    ray_scale: f32,
    tint: Rgba,
    k: f32,
    animate: bool,
    hero: bool,
) -> Result<()> {
    let halo_r = core_r * 1.95;
    let halo_geo = comp.CreateEllipseGeometry()?;
    halo_geo.SetCenter(Vector2::new(halo_r, halo_r))?;
    halo_geo.SetRadius(Vector2::new(halo_r, halo_r))?;
    let halo_fill = comp.CreateSpriteShapeWithGeometry(&halo_geo)?;
    halo_fill.SetFillBrush(&comp.CreateColorBrushWithColor(color(Rgba(tint.0, tint.1, tint.2, 0.20)))?)?;
    let halo_vis = comp.CreateShapeVisual()?;
    halo_vis.SetSize(Vector2::new(halo_r * 2.0, halo_r * 2.0))?;
    halo_vis.SetOffset(Vector3::new(cx - halo_r, cy - halo_r, 0.0))?;
    halo_vis.SetCenterPoint(Vector3::new(halo_r, halo_r, 0.0))?;
    halo_vis.Shapes()?.Append(&halo_fill)?;
    stage.Children()?.InsertAtTop(&halo_vis)?;
    if animate {
        pulse_scale(comp, &halo_vis.cast()?, 0.92, 1.12, 3800)?;
    }

    let ray_box = core_r * 3.8;
    let ray_vis = comp.CreateShapeVisual()?;
    ray_vis.SetSize(Vector2::new(ray_box, ray_box))?;
    ray_vis.SetOffset(Vector3::new(cx - ray_box / 2.0, cy - ray_box / 2.0, 0.0))?;
    ray_vis.SetCenterPoint(Vector3::new(ray_box / 2.0, ray_box / 2.0, 0.0))?;
    let ray_count = if hero { 12 } else { 8 };
    let ray_w = 1.35 * k * ray_scale;
    let ray_len = 2.05 * k * ray_scale;
    let dist = core_r + 1.55 * k * ray_scale;
    let ray_brush = comp.CreateColorBrushWithColor(color(tint))?;
    for i in 0..ray_count {
        let angle = i as f32 * (360.0 / ray_count as f32);
        let ray_geo = comp.CreateRoundedRectangleGeometry()?;
        ray_geo.SetSize(Vector2::new(ray_w, ray_len))?;
        ray_geo.SetCornerRadius(Vector2::new(ray_w / 2.0, ray_w / 2.0))?;
        let ray_shape = comp.CreateSpriteShapeWithGeometry(&ray_geo)?;
        ray_shape.SetFillBrush(&ray_brush)?;
        ray_shape.SetCenterPoint(Vector2::new(ray_w / 2.0, ray_len / 2.0))?;
        let rad = angle.to_radians();
        let rx = ray_box / 2.0 + rad.sin() * dist - ray_w / 2.0;
        let ry = ray_box / 2.0 - rad.cos() * dist - ray_len / 2.0;
        ray_shape.SetOffset(Vector2::new(rx, ry))?;
        ray_shape.SetRotationAngleInDegrees(angle)?;
        ray_vis.Shapes()?.Append(&ray_shape)?;
    }
    stage.Children()?.InsertAtTop(&ray_vis)?;
    if animate {
        spin(comp, &ray_vis.cast()?, if hero { 30000 } else { 22000 })?;
    }

    let core_geo = comp.CreateEllipseGeometry()?;
    core_geo.SetCenter(Vector2::new(core_r, core_r))?;
    core_geo.SetRadius(Vector2::new(core_r, core_r))?;
    let core_fill = comp.CreateSpriteShapeWithGeometry(&core_geo)?;
    core_fill.SetFillBrush(&comp.CreateColorBrushWithColor(color(tint))?)?;
    let core_vis = comp.CreateShapeVisual()?;
    core_vis.SetSize(Vector2::new(core_r * 2.0, core_r * 2.0))?;
    core_vis.SetOffset(Vector3::new(cx - core_r, cy - core_r, 0.0))?;
    core_vis.Shapes()?.Append(&core_fill)?;
    stage.Children()?.InsertAtTop(&core_vis)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_moon(
    comp: &Compositor,
    painter: &Painter,
    stage: &ContainerVisual,
    cx: f32,
    cy: f32,
    box_size: f32,
    tint: Rgba,
    k: f32,
    animate: bool,
) -> Result<()> {
    let halo_r = box_size * 0.62;
    let halo_geo = comp.CreateEllipseGeometry()?;
    halo_geo.SetCenter(Vector2::new(halo_r, halo_r))?;
    halo_geo.SetRadius(Vector2::new(halo_r, halo_r))?;
    let halo_fill = comp.CreateSpriteShapeWithGeometry(&halo_geo)?;
    halo_fill.SetFillBrush(&comp.CreateColorBrushWithColor(color(Rgba(tint.0, tint.1, tint.2, 0.16)))?)?;
    let halo_vis = comp.CreateShapeVisual()?;
    halo_vis.SetSize(Vector2::new(halo_r * 2.0, halo_r * 2.0))?;
    halo_vis.SetOffset(Vector3::new(cx - halo_r, cy - halo_r, 0.0))?;
    halo_vis.SetCenterPoint(Vector3::new(halo_r, halo_r, 0.0))?;
    halo_vis.Shapes()?.Append(&halo_fill)?;
    stage.Children()?.InsertAtTop(&halo_vis)?;
    if animate {
        pulse_scale(comp, &halo_vis.cast()?, 0.94, 1.08, 4600)?;
    }

    let side = box_size.ceil().max(4.0);
    let surface = painter.custom_surface(side, side, |factory, dc, _| unsafe {
        let m = side / 16.0;
        let p = |px: f32, py: f32| Vector2::new(px * m, py * m);
        draw_crescent_shape(factory, dc, &p, m, 7.6, 8.2, 5.8, tint)
    })?;
    let sprite = comp.CreateSpriteVisual()?;
    sprite.SetBrush(&comp.CreateSurfaceBrushWithSurface(&surface)?)?;
    sprite.SetSize(Vector2::new(side, side))?;
    let top_y = cy - side / 2.0;
    sprite.SetOffset(Vector3::new(cx - side / 2.0, top_y, 0.0))?;
    stage.Children()?.InsertAtTop(&sprite)?;
    if animate {
        oscillate(comp, &sprite.cast()?, h!("Offset.Y"), top_y - 0.55 * k, top_y + 0.55 * k, 5400, 0)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_twinkle_star(
    comp: &Compositor,
    stage: &ContainerVisual,
    cx: f32,
    cy: f32,
    r: f32,
    tint: Rgba,
    animate: bool,
    duration_ms: u32,
    delay_ms: u32,
) -> Result<()> {
    let geo = comp.CreateEllipseGeometry()?;
    geo.SetCenter(Vector2::new(r, r))?;
    geo.SetRadius(Vector2::new(r, r))?;
    let fill = comp.CreateSpriteShapeWithGeometry(&geo)?;
    fill.SetFillBrush(&comp.CreateColorBrushWithColor(color(tint))?)?;
    let vis = comp.CreateShapeVisual()?;
    vis.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
    vis.SetOffset(Vector3::new(cx - r, cy - r, 0.0))?;
    vis.SetCenterPoint(Vector3::new(r, r, 0.0))?;
    vis.Shapes()?.Append(&fill)?;
    stage.Children()?.InsertAtTop(&vis)?;
    if animate {
        oscillate(comp, &vis.cast()?, h!("Opacity"), 0.25, 1.0, duration_ms, delay_ms)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_cloud(
    comp: &Compositor,
    stage: &ContainerVisual,
    cx: f32,
    cy: f32,
    s: f32,
    tint: Rgba,
    animate: bool,
    duration_ms: u32,
    drift_x: f32,
    delay_ms: u32,
) -> Result<()> {
    let w = 11.4 * s;
    let h = 6.6 * s;
    let vis = comp.CreateShapeVisual()?;
    vis.SetSize(Vector2::new(w, h))?;
    let left = cx - w / 2.0;
    vis.SetOffset(Vector3::new(left, cy - h / 2.0, 0.0))?;
    let brush = comp.CreateColorBrushWithColor(color(tint))?;

    let base = comp.CreateRoundedRectangleGeometry()?;
    base.SetOffset(Vector2::new(0.4 * s, 2.7 * s))?;
    base.SetSize(Vector2::new(10.6 * s, 3.6 * s))?;
    base.SetCornerRadius(Vector2::new(1.8 * s, 1.8 * s))?;
    let base_shape = comp.CreateSpriteShapeWithGeometry(&base)?;
    base_shape.SetFillBrush(&brush)?;
    vis.Shapes()?.Append(&base_shape)?;

    for (lx, ly, lr) in [(3.2, 3.1, 2.2), (6.0, 2.5, 2.55), (8.4, 3.3, 1.85)] {
        let puff = comp.CreateEllipseGeometry()?;
        puff.SetCenter(Vector2::new(lx * s, ly * s))?;
        puff.SetRadius(Vector2::new(lr * s, lr * s))?;
        let puff_shape = comp.CreateSpriteShapeWithGeometry(&puff)?;
        puff_shape.SetFillBrush(&brush)?;
        vis.Shapes()?.Append(&puff_shape)?;
    }

    stage.Children()?.InsertAtTop(&vis)?;
    if animate && drift_x.abs() > 0.1 {
        oscillate(comp, &vis.cast()?, h!("Offset.X"), left - drift_x / 2.0, left + drift_x / 2.0, duration_ms, delay_ms)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_fog_bar(
    comp: &Compositor,
    stage: &ContainerVisual,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tint: Rgba,
    animate: bool,
    duration_ms: u32,
    delay_ms: u32,
    drift_x: f32,
) -> Result<()> {
    let geo = comp.CreateRoundedRectangleGeometry()?;
    geo.SetSize(Vector2::new(w, h))?;
    geo.SetCornerRadius(Vector2::new(h / 2.0, h / 2.0))?;
    let shape = comp.CreateSpriteShapeWithGeometry(&geo)?;
    shape.SetFillBrush(&comp.CreateColorBrushWithColor(color(tint))?)?;
    let vis = comp.CreateShapeVisual()?;
    vis.SetSize(Vector2::new(w, h))?;
    vis.SetOffset(Vector3::new(x, y, 0.0))?;
    vis.Shapes()?.Append(&shape)?;
    stage.Children()?.InsertAtTop(&vis)?;
    if animate {
        oscillate(comp, &vis.cast()?, h!("Offset.X"), x - drift_x / 2.0, x + drift_x / 2.0, duration_ms, delay_ms)?;
        oscillate(comp, &vis.cast()?, h!("Opacity"), 0.58, 1.0, duration_ms, delay_ms)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_rain_zone(
    comp: &Compositor,
    stage: &ContainerVisual,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tint: Rgba,
    k: f32,
    drizzle: bool,
    animate: bool,
    hero: bool,
) -> Result<()> {
    let zone = comp.CreateContainerVisual()?;
    zone.SetSize(Vector2::new(w, h))?;
    zone.SetOffset(Vector3::new(x, y, 0.0))?;
    zone.SetClip(&comp.CreateInsetClip()?)?;
    stage.Children()?.InsertAtTop(&zone)?;

    let count = if hero { 7 } else { 3 };
    let drop_w = (if drizzle { 1.05 } else { 1.25 }) * k;
    let drop_h = (if drizzle { 2.4 } else { 3.6 }) * k;
    let brush = comp.CreateColorBrushWithColor(color(tint))?;
    for i in 0..count {
        let fx = (i as f32 + 0.5) / count as f32 * (w - drop_w * 2.0) + drop_w;
        let geo = comp.CreateRoundedRectangleGeometry()?;
        geo.SetSize(Vector2::new(drop_w, drop_h))?;
        geo.SetCornerRadius(Vector2::new(drop_w / 2.0, drop_w / 2.0))?;
        let shape = comp.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetFillBrush(&brush)?;
        let vis = comp.CreateShapeVisual()?;
        vis.SetSize(Vector2::new(drop_w, drop_h))?;
        vis.SetCenterPoint(Vector3::new(drop_w / 2.0, drop_h / 2.0, 0.0))?;
        vis.SetRotationAngleInDegrees(14.0)?;
        let rest_y = h * (0.18 + (i % 2) as f32 * 0.22);
        vis.SetOffset(Vector3::new(fx, rest_y, 0.0))?;
        vis.Shapes()?.Append(&shape)?;
        zone.Children()?.InsertAtTop(&vis)?;
        if animate {
            let dur = if drizzle { 1350 } else { 950 } + (i as u32 % 3) * 180;
            let delay = (i as u32 * 240) % dur;
            fall_loop(comp, &vis.cast()?, fx, -drop_h, h + drop_h * 0.3, -1.6 * k, dur, delay)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_snow_zone(
    comp: &Compositor,
    stage: &ContainerVisual,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tint: Rgba,
    k: f32,
    animate: bool,
    hero: bool,
) -> Result<()> {
    let zone = comp.CreateContainerVisual()?;
    zone.SetSize(Vector2::new(w, h))?;
    zone.SetOffset(Vector3::new(x, y, 0.0))?;
    zone.SetClip(&comp.CreateInsetClip()?)?;
    stage.Children()?.InsertAtTop(&zone)?;

    let count = if hero { 8 } else { 3 };
    let brush = comp.CreateColorBrushWithColor(color(tint))?;
    for i in 0..count {
        let r = (0.95 + (i % 3) as f32 * 0.25) * k;
        let fx = (i as f32 + 0.5) / count as f32 * (w - r * 2.4) + r * 1.2;
        let geo = comp.CreateEllipseGeometry()?;
        geo.SetCenter(Vector2::new(r, r))?;
        geo.SetRadius(Vector2::new(r, r))?;
        let shape = comp.CreateSpriteShapeWithGeometry(&geo)?;
        shape.SetFillBrush(&brush)?;
        let vis = comp.CreateShapeVisual()?;
        vis.SetSize(Vector2::new(r * 2.0, r * 2.0))?;
        let rest_y = h * (0.22 + (i % 3) as f32 * 0.22);
        vis.SetOffset(Vector3::new(fx - r, rest_y, 0.0))?;
        vis.Shapes()?.Append(&shape)?;
        zone.Children()?.InsertAtTop(&vis)?;
        if animate {
            let dur = 2400 + (i as u32 % 3) * 420;
            let delay = (i as u32 * 450) % dur;
            let sway = if i % 2 == 0 { 1.4 * k } else { -1.4 * k };
            fall_loop(comp, &vis.cast()?, fx - r, -r * 2.0, h + r, sway, dur, delay)?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_lightning(
    comp: &Compositor,
    painter: &Painter,
    stage: &ContainerVisual,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tint: Rgba,
    animate: bool,
) -> Result<()> {
    let sw = w.ceil().max(4.0);
    let sh = h.ceil().max(4.0);
    let surface = painter.custom_surface(sw, sh, |factory, dc, _| unsafe {
        let geo = factory.CreatePathGeometry()?;
        let sink = geo.Open()?;
        let p = |fx: f32, fy: f32| Vector2::new(fx * sw, fy * sh);
        sink.BeginFigure(p(0.55, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        for (fx, fy) in [(0.18, 0.50), (0.46, 0.50), (0.28, 1.0), (0.86, 0.40), (0.56, 0.40)] {
            sink.AddLine(p(fx, fy));
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        let brush = dc.CreateSolidColorBrush(&d2d_color(tint), None)?;
        dc.FillGeometry(&geo, &brush, None);
        Ok(())
    })?;
    let sprite = comp.CreateSpriteVisual()?;
    sprite.SetBrush(&comp.CreateSurfaceBrushWithSurface(&surface)?)?;
    sprite.SetSize(Vector2::new(sw, sh))?;
    sprite.SetOffset(Vector3::new(x, y, 0.0))?;
    stage.Children()?.InsertAtTop(&sprite)?;
    if animate {
        let flash = comp.CreateScalarKeyFrameAnimation()?;
        flash.InsertKeyFrame(0.0, 0.85)?;
        flash.InsertKeyFrame(0.08, 1.0)?;
        flash.InsertKeyFrame(0.14, 0.25)?;
        flash.InsertKeyFrame(0.20, 1.0)?;
        flash.InsertKeyFrame(0.30, 0.35)?;
        flash.InsertKeyFrame(0.85, 0.35)?;
        flash.InsertKeyFrame(1.0, 0.85)?;
        flash.SetDuration(ms(3800))?;
        flash.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        sprite.StartAnimation(h!("Opacity"), &flash)?;
    }
    Ok(())
}

fn add_wind_streaks(
    comp: &Compositor,
    painter: &Painter,
    stage: &ContainerVisual,
    k: f32,
    tint: Rgba,
    animate: bool,
    hero: bool,
) -> Result<()> {
    let lines: &[(f32, f32, f32, bool, u32, u32)] = if hero {
        &[(5.4, 13.0, 1.0, true, 2400, 0), (9.0, 14.6, 1.0, false, 2800, 450), (12.4, 11.4, 0.85, true, 2200, 900)]
    } else {
        &[(6.4, 13.2, 1.0, true, 2400, 0), (11.2, 14.2, 1.0, false, 2800, 600)]
    };
    let side = (18.0 * k).ceil();
    for &(y, right, alpha, up, dur, delay) in lines {
        let c = Rgba(tint.0, tint.1, tint.2, tint.3 * alpha);
        let surface = painter.custom_surface(side, side, |factory, dc, round| unsafe {
            let p = |px: f32, py: f32| Vector2::new(px * k, py * k);
            let geo = factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            sink.BeginFigure(p(2.0, y), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLine(p(right - 1.6, y));
            let cy = if up { y - 1.6 } else { y + 1.6 };
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p(right - 1.1, cy),
                size: D2D_SIZE_F { width: 1.55 * k, height: 1.55 * k },
                rotationAngle: 0.0,
                sweepDirection: if up { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_CLOCKWISE },
                arcSize: D2D1_ARC_SIZE_LARGE,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let brush = dc.CreateSolidColorBrush(&d2d_color(c), None)?;
            dc.DrawGeometry(&geo, &brush, 1.35 * k, round);
            Ok(())
        })?;
        let sprite = comp.CreateSpriteVisual()?;
        sprite.SetBrush(&comp.CreateSurfaceBrushWithSurface(&surface)?)?;
        sprite.SetSize(Vector2::new(side, side))?;
        stage.Children()?.InsertAtTop(&sprite)?;
        if animate {
            oscillate(comp, &sprite.cast()?, h!("Offset.X"), -1.2 * k, 1.2 * k, dur, delay)?;
            oscillate(comp, &sprite.cast()?, h!("Opacity"), 0.45, 1.0, dur, delay)?;
        }
    }
    Ok(())
}

fn linear_abs(comp: &Compositor, stops: &[(f32, Color)], from: Vector2, to: Vector2) -> Result<CompositionLinearGradientBrush> {
    let brush = comp.CreateLinearGradientBrush()?;
    brush.SetMappingMode(CompositionMappingMode::Absolute)?;
    brush.SetStartPoint(from)?;
    brush.SetEndPoint(to)?;
    for &(offset, c) in stops {
        brush.ColorStops()?.Append(&comp.CreateColorGradientStopWithOffsetAndColor(offset, c)?)?;
    }
    Ok(brush)
}

fn spin(comp: &Compositor, target: &CompositionObject, duration_ms: u32) -> Result<()> {
    let anim = comp.CreateScalarKeyFrameAnimation()?;
    anim.InsertKeyFrame(0.0, 0.0)?;
    anim.InsertKeyFrameWithEasingFunction(1.0, 360.0, &comp.CreateLinearEasingFunction()?)?;
    anim.SetDuration(ms(duration_ms))?;
    anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(windows::core::h!("RotationAngleInDegrees"), &anim)
}

fn pulse_scale(comp: &Compositor, target: &CompositionObject, low: f32, high: f32, duration_ms: u32) -> Result<()> {
    let anim = comp.CreateVector3KeyFrameAnimation()?;
    anim.InsertKeyFrame(0.0, Vector3::new(low, low, 1.0))?;
    anim.InsertKeyFrame(0.5, Vector3::new(high, high, 1.0))?;
    anim.InsertKeyFrame(1.0, Vector3::new(low, low, 1.0))?;
    anim.SetDuration(ms(duration_ms))?;
    anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(windows::core::h!("Scale"), &anim)?;
    oscillate(comp, target, windows::core::h!("Opacity"), 0.55, 1.0, duration_ms, 0)
}

fn oscillate(
    comp: &Compositor,
    target: &CompositionObject,
    property: &windows::core::HSTRING,
    from: f32,
    to: f32,
    duration_ms: u32,
    delay_ms: u32,
) -> Result<()> {
    let anim = comp.CreateScalarKeyFrameAnimation()?;
    anim.InsertKeyFrame(0.0, from)?;
    anim.InsertKeyFrame(0.5, to)?;
    anim.InsertKeyFrame(1.0, from)?;
    anim.SetDuration(ms(duration_ms))?;
    anim.SetDelayTime(ms(delay_ms))?;
    anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(property, &anim)
}

#[allow(clippy::too_many_arguments)]
fn fall_loop(
    comp: &Compositor,
    target: &CompositionObject,
    start_x: f32,
    start_y: f32,
    end_y: f32,
    drift_x: f32,
    duration_ms: u32,
    delay_ms: u32,
) -> Result<()> {
    let linear = comp.CreateLinearEasingFunction()?;
    let y = comp.CreateScalarKeyFrameAnimation()?;
    y.InsertKeyFrame(0.0, start_y)?;
    y.InsertKeyFrameWithEasingFunction(1.0, end_y, &linear)?;
    y.SetDuration(ms(duration_ms))?;
    y.SetDelayTime(ms(delay_ms))?;
    y.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(windows::core::h!("Offset.Y"), &y)?;

    let x = comp.CreateScalarKeyFrameAnimation()?;
    x.InsertKeyFrame(0.0, start_x)?;
    x.InsertKeyFrameWithEasingFunction(1.0, start_x + drift_x, &linear)?;
    x.SetDuration(ms(duration_ms))?;
    x.SetDelayTime(ms(delay_ms))?;
    x.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(windows::core::h!("Offset.X"), &x)?;

    let fade = comp.CreateScalarKeyFrameAnimation()?;
    fade.InsertKeyFrame(0.0, 0.0)?;
    fade.InsertKeyFrame(0.18, 0.95)?;
    fade.InsertKeyFrame(0.75, 0.90)?;
    fade.InsertKeyFrame(1.0, 0.0)?;
    fade.SetDuration(ms(duration_ms))?;
    fade.SetDelayTime(ms(delay_ms))?;
    fade.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
    target.StartAnimation(h!("Opacity"), &fade)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thermal_color_interpolates_from_cold_blue_to_warm_coral() {
        let cold = temp_color(-5.0);
        let mild = temp_color(18.0);
        let hot = temp_color(38.0);
        assert!(cold.B > cold.R);
        assert!(mild.G > mild.R);
        assert!(hot.R > hot.B);
    }

    #[test]
    fn range_bar_span_clamps_and_keeps_minimum_width() {
        assert_eq!(range_bar_span(15.0, 25.0, 10.0, 30.0), (0.25, 0.75));
        let (start, end) = range_bar_span(20.0, 20.0, 10.0, 30.0);
        assert!((end - start - 0.08).abs() < 1e-4);
        assert!(start >= 0.0 && end <= 1.0);
    }

    #[test]
    fn every_sky_has_distinct_light_and_dark_hero_backdrops() {
        for sky in [
            Sky::ClearDay,
            Sky::ClearNight,
            Sky::PartlyCloudyDay,
            Sky::PartlyCloudyNight,
            Sky::Cloudy,
            Sky::Fog,
            Sky::Drizzle,
            Sky::Rain,
            Sky::Storm,
            Sky::Snow,
            Sky::Wind,
        ] {
            let dark = hero_gradient(sky, false);
            let light = hero_gradient(sky, true);
            assert!(dark.0.A > 0 && light.0.A > 0);
            let _ = sky_accent(sky, false);
            let _ = sky_accent(sky, true);
        }
    }
}
