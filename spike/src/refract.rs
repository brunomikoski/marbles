use windows::core::{Interface, Result};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct3D::{D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE_HARDWARE};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_BUFFER_DESC,
    D3D11_COMPARISON_NEVER, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR,
    D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, CompositionSurfaceBrush, Compositor};
use windows_numerics::Vector2;

use crate::capture::{union_rect, Capture};
use crate::morph::{
    Shape, BAR_GAIN, BAR_SATURATION, DESK_AMPLITUDE, DESK_EXPONENT, DESK_SATURATION, K, LENS_AMPLITUDE, LENS_GAIN,
    LENS_SOFTNESS, LENS_WIDTH, LIGHT_BAR_GAIN, LIGHT_BAR_SATURATION, LIGHT_DESK_AMPLITUDE, LIGHT_DESK_EXPONENT,
    LIGHT_DESK_SATURATION, LIGHT_LENS_AMPLITUDE, LIGHT_LENS_GAIN, SHADOW_ROOM,
};

const VERTEX_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vs.dxbc"));
const PIXEL_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ps.dxbc"));

const BEND: f32 = 14.0;
const DESK_BLUR: f32 = 8.0;
const BAR_BLUR: f32 = 12.0;
const REACH: f32 = BEND * 1.12 + BAR_BLUR * 1.5;
const MIPS: u32 = 6;
const BUCKET: i32 = 64;
const SHAPES: usize = 16;

pub struct Glass {
    pub low: Vector2,
    pub size: Vector2,
    pub shapes: Vec<Shape>,
    pub desk: (Vector2, Vector2),
    pub scale: f32,
    pub light: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Constants {
    boxes: [[f32; 4]; SHAPES],
    meta: [[f32; 4]; SHAPES],
    place: [f32; 4],
    extent: [f32; 4],
    desk: [f32; 4],
    shape: [f32; 4],
    desk_tone: [f32; 4],
    bar_tone: [f32; 4],
    lens: [f32; 4],
}

impl Default for Constants {
    fn default() -> Self {
        Self {
            boxes: [[0.0; 4]; SHAPES],
            meta: [[0.0; 4]; SHAPES],
            place: [0.0; 4],
            extent: [0.0; 4],
            desk: [0.0; 4],
            shape: [0.0; 4],
            desk_tone: [0.0; 4],
            bar_tone: [0.0; 4],
            lens: [0.0; 4],
        }
    }
}

struct Region {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: (i32, i32),
}

pub struct Refract {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    constants: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
    room: (i32, i32),
    region: Option<Region>,
    capture: Option<Capture>,
    glass: Option<(Glass, (i32, i32))>,
}

impl Refract {
    pub fn new(comp: &Compositor) -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
            let context = context.ok_or_else(windows::core::Error::empty)?;
            let multithread: ID3D11Multithread = context.cast()?;
            let _ = multithread.SetMultithreadProtected(true);
            let mut vertex = None;
            device.CreateVertexShader(VERTEX_SHADER, None, Some(&mut vertex))?;
            let mut pixel = None;
            device.CreatePixelShader(PIXEL_SHADER, None, Some(&mut pixel))?;
            let mut constants = None;
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Constants>() as u32,
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            device.CreateBuffer(&desc, None, Some(&mut constants))?;
            let mut sampler = None;
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let graphics = comp.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)?;
            let room = (BUCKET, BUCKET);
            let surface = graphics.CreateDrawingSurface(
                Size { Width: room.0 as f32, Height: room.1 as f32 },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )?;
            let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(0.0)?;
            brush.SetVerticalAlignmentRatio(0.0)?;
            Ok(Self {
                device,
                context,
                vertex: vertex.ok_or_else(windows::core::Error::empty)?,
                pixel: pixel.ok_or_else(windows::core::Error::empty)?,
                constants: constants.ok_or_else(windows::core::Error::empty)?,
                sampler: sampler.ok_or_else(windows::core::Error::empty)?,
                surface,
                brush,
                room,
                region: None,
                capture: None,
                glass: None,
            })
        }
    }

    pub fn brush(&self) -> &CompositionSurfaceBrush {
        &self.brush
    }

    pub fn idle(&mut self) {
        self.capture = None;
        self.region = None;
        self.glass = None;
    }

    pub fn hold(&mut self, on: bool) {
        if let Some(capture) = &self.capture {
            capture.hold(on);
        }
    }

    pub fn take(&mut self) -> bool {
        self.capture.as_ref().is_some_and(Capture::take)
    }

    pub fn draw(
        &mut self,
        glass: Glass,
        stage: (i32, i32),
        monitor: HMONITOR,
        notify: HWND,
        message: u32,
        landing: Option<RECT>,
    ) -> Result<bool> {
        let width = glass.size.X.ceil() as i32;
        let height = glass.size.Y.ceil() as i32;
        if width <= 0 || height <= 0 {
            return Ok(false);
        }
        let x = stage.0 + glass.low.X as i32;
        let y = stage.1 + glass.low.Y as i32;
        let current = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let envelope = match landing {
            Some(target) => union_rect(current, target),
            None => current,
        };
        let pad = (REACH * glass.scale).ceil() as i32 + 2;
        let area = RECT {
            left: envelope.left - pad,
            top: envelope.top - pad,
            right: envelope.right + pad,
            bottom: envelope.bottom + pad,
        };
        let room = (SHADOW_ROOM * glass.scale).ceil() as i32 + 2;
        let own = RECT {
            left: envelope.left - room,
            top: envelope.top - room,
            right: envelope.right + room,
            bottom: envelope.bottom + room,
        };
        let same = self.capture.as_ref().is_some_and(|c| c.monitor == monitor);
        if !same {
            self.capture = None;
            self.capture = Some(Capture::start(&self.device, &self.context, monitor, area, own, notify, message)?);
        } else if let Some(capture) = &self.capture {
            capture.bounds(area, own);
        }
        self.glass = Some((glass, stage));
        self.render()
    }

    pub fn redraw(&mut self) -> Result<bool> {
        self.render()
    }

    fn render(&mut self) -> Result<bool> {
        let Some((glass, stage)) = self.glass.as_ref() else {
            return Ok(false);
        };
        let width = glass.size.X.ceil() as i32;
        let height = glass.size.Y.ceil() as i32;
        if width <= 0 || height <= 0 {
            return Ok(false);
        }
        let x = stage.0 + glass.low.X as i32;
        let y = stage.1 + glass.low.Y as i32;

        let device = self.device.clone();
        let context = self.context.clone();
        let mut region = self.region.take();
        let copied = match &self.capture {
            Some(capture) => capture.copy(|crop_tex, crop_area| {
                let span = (crop_area.right - crop_area.left, crop_area.bottom - crop_area.top);
                let fits = region.as_ref().is_some_and(|r| r.size.0 >= span.0 && r.size.1 >= span.1);
                if !fits {
                    region = Some(make_region(&device, bucket(span.0), bucket(span.1))?);
                }
                let Some(active) = region.as_ref() else {
                    return Ok(());
                };
                let src = D3D11_BOX { left: 0, top: 0, front: 0, right: span.0 as u32, bottom: span.1 as u32, back: 1 };
                unsafe {
                    context.CopySubresourceRegion(&active.texture, 0, 0, 0, 0, crop_tex, 0, Some(&src));
                }
                Ok(())
            })?,
            None => None,
        };
        self.region = region;
        let Some(crop_area) = copied else {
            return Ok(false);
        };
        let Some(active) = &self.region else {
            return Ok(false);
        };
        unsafe {
            self.context.GenerateMips(&active.view);
        }
        let span = (crop_area.right - crop_area.left, crop_area.bottom - crop_area.top);
        let mut c = constants(glass, (x - crop_area.left, y - crop_area.top), span);
        c.extent[2] = 1.0 / active.size.0 as f32;
        c.extent[3] = 1.0 / active.size.1 as f32;
        self.paint(&c, width, height)?;
        Ok(true)
    }

    fn paint(&mut self, constants: &Constants, width: i32, height: i32) -> Result<()> {
        let Some(region) = &self.region else {
            return Ok(());
        };
        let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
        if width > self.room.0 || height > self.room.1 {
            self.room = (bucket(width.max(self.room.0)), bucket(height.max(self.room.1)));
            unsafe { interop.Resize(SIZE { cx: self.room.0, cy: self.room.1 })? };
        }
        let mut c = *constants;
        unsafe {
            let mut offset = POINT::default();
            let target: ID3D11Texture2D = interop.BeginDraw::<IDXGISurface>(None, &mut offset)?.cast()?;
            c.place[0] = offset.x as f32;
            c.place[1] = offset.y as f32;
            let mut view: Option<ID3D11RenderTargetView> = None;
            let made = self.device.CreateRenderTargetView(&target, None, Some(&mut view));
            if let Err(e) = made {
                let _ = interop.EndDraw();
                return Err(e);
            }
            let ctx = &self.context;
            ctx.UpdateSubresource(&self.constants, 0, None, (&c as *const Constants).cast(), 0, 0);
            ctx.OMSetRenderTargets(Some(&[view]), None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: offset.x as f32,
                TopLeftY: offset.y as f32,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(&self.vertex, None);
            ctx.PSSetShader(&self.pixel, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(region.view.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.Draw(3, 0);
            ctx.OMSetRenderTargets(None, None);
            ctx.PSSetShaderResources(0, Some(&[None]));
            interop.EndDraw()
        }
    }
}

fn make_region(device: &ID3D11Device, width: i32, height: i32) -> Result<Region> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width as u32,
        Height: height as u32,
        MipLevels: MIPS,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
    };
    unsafe {
        let mut texture = None;
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
        let texture: ID3D11Texture2D = texture.ok_or_else(windows::core::Error::empty)?;
        let mut view = None;
        device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
        Ok(Region { texture, view: view.ok_or_else(windows::core::Error::empty)?, size: (width, height) })
    }
}

fn constants(glass: &Glass, shift: (i32, i32), span: (i32, i32)) -> Constants {
    let s = glass.scale;
    let mut c = Constants::default();
    for (i, shape) in glass.shapes.iter().take(SHAPES).enumerate() {
        c.boxes[i] = [shape.cx, shape.cy, shape.hw, shape.hh];
        c.meta[i] = [shape.r, shape.group as f32, 0.0, 0.0];
    }
    c.place = [0.0, 0.0, shift.0 as f32, shift.1 as f32];
    c.extent = [span.0 as f32, span.1 as f32, 0.0, 0.0];
    c.desk = [glass.desk.0.X, glass.desk.0.Y, glass.desk.1.X, glass.desk.1.Y];
    c.shape = [K * s, s, glass.shapes.len().min(SHAPES) as f32, BEND];
    let (desk_tone, bar_tone) = match glass.light {
        true => (
            [LIGHT_DESK_AMPLITUDE, LIGHT_DESK_EXPONENT, LIGHT_DESK_SATURATION, LIGHT_LENS_AMPLITUDE],
            [LIGHT_BAR_GAIN, LIGHT_BAR_SATURATION, LIGHT_LENS_GAIN, 1.0],
        ),
        false => (
            [DESK_AMPLITUDE, DESK_EXPONENT, DESK_SATURATION, LENS_AMPLITUDE],
            [BAR_GAIN, BAR_SATURATION, LENS_GAIN, 0.0],
        ),
    };
    c.desk_tone = desk_tone;
    c.bar_tone = bar_tone;
    c.lens = [LENS_WIDTH, LENS_SOFTNESS, DESK_BLUR, BAR_BLUR];
    c
}

fn bucket(n: i32) -> i32 {
    (n.max(1) + BUCKET - 1) / BUCKET * BUCKET
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_always_holds_the_size() {
        assert_eq!(bucket(1), 64);
        assert_eq!(bucket(64), 64);
        assert_eq!(bucket(65), 128);
        assert_eq!(bucket(0), 64);
    }

    #[test]
    fn the_constants_match_the_shader_layout() {
        assert_eq!(size_of::<Constants>(), 624);
    }

    #[test]
    fn the_shader_bytecode_is_precompiled() {
        assert!(VERTEX_SHADER.starts_with(b"DXBC"));
        assert!(PIXEL_SHADER.starts_with(b"DXBC"));
    }

    #[test]
    fn the_texture_shift_lands_the_glass_inside_the_copied_area() {
        let glass = Glass {
            low: Vector2::new(0.0, 0.0),
            size: Vector2::new(100.0, 40.0),
            shapes: vec![Shape { cx: 50.0, cy: 20.0, hw: 50.0, hh: 20.0, r: 20.0, group: 0 }],
            desk: (Vector2::new(0.0, 0.0), Vector2::new(0.0, 10.0)),
            scale: 1.5,
            light: false,
        };
        let c = constants(&glass, (30, 30), (160, 100));
        assert_eq!(c.place[2..], [30.0, 30.0]);
        assert_eq!(c.extent[..2], [160.0, 100.0]);
        assert_eq!(c.shape[2], 1.0);
        assert_eq!(c.meta[0][..2], [20.0, 0.0]);
    }

    #[test]
    fn more_than_four_shapes_keep_their_groups_in_constants() {
        let shapes: Vec<Shape> = (0..6)
            .map(|i| Shape { cx: i as f32 * 80.0, cy: 20.0, hw: 30.0, hh: 16.0, r: 16.0, group: (i / 2) as u32 })
            .collect();
        let glass = Glass {
            low: Vector2::new(0.0, 0.0),
            size: Vector2::new(500.0, 40.0),
            shapes,
            desk: (Vector2::new(0.0, 0.0), Vector2::new(0.0, 10.0)),
            scale: 1.0,
            light: false,
        };
        let c = constants(&glass, (0, 0), (500, 40));
        assert_eq!(c.shape[2], 6.0);
        assert_eq!(c.meta[5][1], 2.0);
    }

    #[test]
    fn light_and_dark_themes_use_distinct_glass_tones() {
        let mut glass = Glass {
            low: Vector2::new(0.0, 0.0),
            size: Vector2::new(100.0, 40.0),
            shapes: vec![Shape { cx: 50.0, cy: 20.0, hw: 50.0, hh: 20.0, r: 20.0, group: 0 }],
            desk: (Vector2::new(0.0, 0.0), Vector2::new(0.0, 10.0)),
            scale: 1.0,
            light: false,
        };
        let dark = constants(&glass, (0, 0), (100, 40));
        glass.light = true;
        let light = constants(&glass, (0, 0), (100, 40));
        assert_eq!(dark.desk_tone[0], DESK_AMPLITUDE);
        assert_eq!(light.desk_tone[0], LIGHT_DESK_AMPLITUDE);
        assert_eq!(dark.bar_tone[3], 0.0);
        assert_eq!(light.bar_tone[3], 1.0);
    }
}
