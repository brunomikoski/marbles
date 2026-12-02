use windows::core::{s, Interface, Result, PCSTR};
use windows::Foundation::Size;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE_HARDWARE};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER,
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_USAGE_STAGING, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_RESOURCE_MISC_GENERATE_MIPS,
    D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT,
    D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::UI::Composition::{CompositionDrawingSurface, CompositionStretch, CompositionSurfaceBrush, Compositor};
use windows_numerics::Vector2;

use crate::capture::Capture;
use crate::morph::{
    Shape, BAR_GAIN, BAR_SATURATION, DESK_AMPLITUDE, DESK_EXPONENT, DESK_SATURATION, K, LENS_AMPLITUDE, LENS_GAIN,
    LENS_SOFTNESS, LENS_WIDTH, LIGHT_BAR_GAIN, LIGHT_BAR_SATURATION, LIGHT_DESK_AMPLITUDE, LIGHT_DESK_EXPONENT,
    LIGHT_DESK_SATURATION, LIGHT_LENS_AMPLITUDE, LIGHT_LENS_GAIN, SHADOW_ROOM,
};

const BEND: f32 = 14.0;
const DESK_BLUR: f32 = 8.0;
const BAR_BLUR: f32 = 12.0;
const REACH: f32 = BEND * 1.12 + BAR_BLUR * 1.5;
const MIPS: u32 = 6;
const SAMPLE_MIP: u32 = 3;
const BUCKET: i32 = 64;
const SHAPES: usize = 16;

const SHADER: &str = r#"
cbuffer Glass : register(b0) {
    float4 boxes[16];
    float4 meta[16];
    float4 place;
    float4 extent;
    float4 desk;
    float4 shape;
    float4 deskTone;
    float4 barTone;
    float4 lens;
};
Texture2D back : register(t0);
SamplerState smooth : register(s0);
static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);

float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 t = float2((id << 1) & 2, id & 2);
    return float4(t * float2(2, -2) + float2(-1, 1), 0, 1);
}

float rbox(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0) + length(max(q, 0)) - r;
}

float smin(float a, float b, float k) {
    float h = max(k - abs(a - b), 0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float field(float2 p) {
    int count = (int)shape.z;
    float best = 1e4;
    for (int i = 0; i < 16; i++) {
        if (i >= count) break;
        float g = meta[i].y;
        bool seen = false;
        for (int k = 0; k < i; k++) {
            if (meta[k].y == g) {
                seen = true;
                break;
            }
        }
        if (seen) continue;
        float d = rbox(p - boxes[i].xy, boxes[i].zw, meta[i].x);
        for (int j = i + 1; j < 16; j++) {
            if (j >= count) break;
            if (meta[j].y == g) {
                d = smin(d, rbox(p - boxes[j].xy, boxes[j].zw, meta[j].x), shape.x);
            }
        }
        best = min(best, d);
    }
    return best;
}

float3 tap(float2 p, float lod) {
    float2 t = clamp(p + place.zw, 0.5, extent.xy - 0.5);
    return back.SampleLevel(smooth, t * extent.zw, lod).rgb;
}

float3 blurred(float2 p, float blur) {
    float lod = log2(max(blur, 1));
    float r = blur * 0.5;
    return (2 * tap(p, lod) + tap(p + float2(r, r), lod) + tap(p + float2(-r, r), lod) + tap(p + float2(r, -r), lod) + tap(p + float2(-r, -r), lod)) / 6;
}

float3 vivid(float3 c, float amount) {
    return max(lerp(dot(c, LUMA).xxx, c, amount), 0);
}

float3 tone(float3 c, float amplitude, float gain, float m) {
    float3 lifted = vivid(amplitude * pow(max(c, 0), deskTone.y), deskTone.z);
    float3 bar = vivid(c, barTone.y) * gain;
    return lerp(bar, lifted, m);
}

float4 ps(float4 pos : SV_Position) : SV_Target {
    float2 p = pos.xy - place.xy;
    float s = shape.y;
    float e = 0.75 * s;
    float2 n = normalize(float2(field(p + float2(e, 0)) - field(p - float2(e, 0)), field(p + float2(0, e)) - field(p - float2(0, e))) + 1e-6);
    float depth = max(-field(p), 0) / s;
    float rim = 1 - saturate(depth / 9);
    float2 off = n * rim * rim * shape.w * s;
    float2 ab = desk.zw - desk.xy;
    float m = 1 - saturate(dot(p - desk.xy, ab) / max(dot(ab, ab), 1e-4));
    float blur = lerp(lens.w, lens.z, m) * s;
    float3 c = float3(blurred(p + off * 1.12, blur).r, blurred(p + off, blur).g, blurred(p + off * 0.88, blur).b);
    float band = 1 - smoothstep(lens.x * 0.5, lens.x + lens.y * 2, depth);
    return float4(lerp(tone(c, deskTone.x, barTone.x, m), tone(c, deskTone.w, barTone.z, m), band), 1);
}
"#;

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

struct Plan {
    constants: Constants,
    area: RECT,
    own: RECT,
    frame: ID3D11Texture2D,
    monitor: (i32, i32),
    width: i32,
    height: i32,
}

struct Region {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    sample: ID3D11Texture2D,
    size: (i32, i32),
}

pub struct Refract {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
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
    area: RECT,
    own: RECT,
    seen: Vec<u8>,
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
            let winrt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let mut vertex = None;
            device.CreateVertexShader(bytes(&compile(s!("vs"), s!("vs_5_0"))?), None, Some(&mut vertex))?;
            let mut pixel = None;
            device.CreatePixelShader(bytes(&compile(s!("ps"), s!("ps_5_0"))?), None, Some(&mut pixel))?;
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
                winrt,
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
                area: RECT::default(),
                own: RECT::default(),
                seen: Vec::new(),
            })
        }
    }

    pub fn brush(&self) -> &CompositionSurfaceBrush {
        &self.brush
    }

    pub fn watch(&mut self, monitor: HMONITOR, notify: HWND, message: u32) -> Result<()> {
        if self.capture.as_ref().is_some_and(|c| c.monitor == monitor) {
            return Ok(());
        }
        self.capture = None;
        self.capture = Some(Capture::start(&self.winrt, monitor, notify, message)?);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.capture = None;
    }

    pub fn hold(&mut self, on: bool) {
        if let Some(capture) = &mut self.capture {
            capture.hold(on);
        }
    }

    pub fn take(&mut self) -> bool {
        let (area, own) = (self.area, self.own);
        self.capture.as_mut().is_some_and(|c| c.take(area, own))
    }

    pub fn draw(&mut self, glass: Glass, stage: (i32, i32)) -> Result<()> {
        self.glass = Some((glass, stage));
        self.render(true)
    }

    pub fn redraw(&mut self) -> Result<()> {
        self.render(false)
    }

    fn render(&mut self, always: bool) -> Result<()> {
        let Some(plan) = self.plan() else {
            return Ok(());
        };
        self.area = plan.area;
        self.own = plan.own;
        self.fill(&plan.frame, plan.area, plan.monitor)?;
        let seen = self.sample()?;
        let changed = seen != self.seen;
        self.seen = seen;
        if !always && !changed {
            return Ok(());
        }
        let Some(region) = &self.region else {
            return Ok(());
        };
        let mut constants = plan.constants;
        constants.extent[2] = 1.0 / region.size.0 as f32;
        constants.extent[3] = 1.0 / region.size.1 as f32;
        self.paint(&constants, plan.width, plan.height)
    }

    fn plan(&self) -> Option<Plan> {
        let (glass, stage) = self.glass.as_ref()?;
        let capture = self.capture.as_ref()?;
        let frame = capture.texture()?;
        let width = glass.size.X.ceil() as i32;
        let height = glass.size.Y.ceil() as i32;
        if width <= 0 {
            return None;
        }
        if height <= 0 {
            return None;
        }
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { frame.GetDesc(&mut desc) };
        let (mx, my) = capture.origin;
        let x = stage.0 + glass.low.X as i32;
        let y = stage.1 + glass.low.Y as i32;
        let pad = (REACH * glass.scale).ceil() as i32 + 2;
        let area = RECT {
            left: (x - pad).max(mx),
            top: (y - pad).max(my),
            right: (x + width + pad).min(mx + desc.Width as i32),
            bottom: (y + height + pad).min(my + desc.Height as i32),
        };
        if area.right <= area.left {
            return None;
        }
        if area.bottom <= area.top {
            return None;
        }
        let room = (SHADOW_ROOM * glass.scale).ceil() as i32 + 2;
        let own = RECT { left: x - room, top: y - room, right: x + width + room, bottom: y + height + room };
        let span = (area.right - area.left, area.bottom - area.top);
        let constants = constants(glass, (x - area.left, y - area.top), span);
        Some(Plan { constants, area, own, frame, monitor: (mx, my), width, height })
    }

    fn fill(&mut self, frame: &ID3D11Texture2D, area: RECT, monitor: (i32, i32)) -> Result<()> {
        let span = (area.right - area.left, area.bottom - area.top);
        let fits = self.region.as_ref().is_some_and(|r| r.size.0 >= span.0 && r.size.1 >= span.1);
        if !fits {
            self.region = Some(self.region(bucket(span.0), bucket(span.1))?);
        }
        let Some(region) = &self.region else {
            return Ok(());
        };
        let from = D3D11_BOX {
            left: (area.left - monitor.0) as u32,
            top: (area.top - monitor.1) as u32,
            front: 0,
            right: (area.right - monitor.0) as u32,
            bottom: (area.bottom - monitor.1) as u32,
            back: 1,
        };
        unsafe {
            self.context.CopySubresourceRegion(&region.texture, 0, 0, 0, 0, frame, 0, Some(&from));
            self.context.GenerateMips(&region.view);
        }
        Ok(())
    }

    fn sample(&self) -> Result<Vec<u8>> {
        let Some(region) = &self.region else {
            return Ok(Vec::new());
        };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe {
            region.sample.GetDesc(&mut desc);
            self.context.CopySubresourceRegion(&region.sample, 0, 0, 0, 0, &region.texture, SAMPLE_MIP, None);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&region.sample, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let row = desc.Width as usize * 4;
            let mut out = Vec::with_capacity(row * desc.Height as usize);
            for y in 0..desc.Height as usize {
                let start = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            self.context.Unmap(&region.sample, 0);
            Ok(out)
        }
    }

    fn region(&self, width: i32, height: i32) -> Result<Region> {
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
            self.device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture: ID3D11Texture2D = texture.ok_or_else(windows::core::Error::empty)?;
            let mut view = None;
            self.device.CreateShaderResourceView(&texture, None, Some(&mut view))?;
            let small = D3D11_TEXTURE2D_DESC {
                Width: (desc.Width >> SAMPLE_MIP).max(1),
                Height: (desc.Height >> SAMPLE_MIP).max(1),
                MipLevels: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..desc
            };
            let mut sample = None;
            self.device.CreateTexture2D(&small, None, Some(&mut sample))?;
            Ok(Region {
                texture,
                view: view.ok_or_else(windows::core::Error::empty)?,
                sample: sample.ok_or_else(windows::core::Error::empty)?,
                size: (width, height),
            })
        }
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
            [LIGHT_BAR_GAIN, LIGHT_BAR_SATURATION, LIGHT_LENS_GAIN, 0.0],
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

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let mut errors = None;
    let made = unsafe {
        D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = made {
        let detail = errors.map(|blob| String::from_utf8_lossy(bytes(&blob)).into_owned()).unwrap_or_default();
        return Err(windows::core::Error::new(e.code(), detail));
    }
    code.ok_or_else(windows::core::Error::empty)
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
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
    fn the_shader_compiles() {
        compile(s!("vs"), s!("vs_5_0")).unwrap();
        compile(s!("ps"), s!("ps_5_0")).unwrap();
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
        assert!(light.desk_tone[0] > dark.desk_tone[0]);
    }
}
