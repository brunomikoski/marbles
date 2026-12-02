use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{Interface, Result};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_MOVE_RECT,
};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const WAIT_MS: u32 = 16;
const RECOVER_MS: u64 = 100;
const FRAME_PACE: Duration = Duration::from_millis(33);
const BUCKET: i32 = 64;

// Direct3D 11 devices, multithread-protected contexts, textures, and DXGI outputs are free-threaded.
struct SendCom<T>(T);
unsafe impl<T> Send for SendCom<T> {}

struct Crop {
    texture: SendCom<ID3D11Texture2D>,
    capacity: (i32, i32),
    area: RECT,
}

struct Shared {
    area: RECT,
    own: RECT,
    held: bool,
    need_refresh: bool,
    crop: Option<Crop>,
}

struct Acquired<'a>(&'a IDXGIOutputDuplication);

impl Drop for Acquired<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.ReleaseFrame();
        }
    }
}

struct Worker {
    device: SendCom<ID3D11Device>,
    context: SendCom<ID3D11DeviceContext>,
    output: SendCom<IDXGIOutput1>,
    dupl: SendCom<IDXGIOutputDuplication>,
    desktop: RECT,
    notify: isize,
    message: u32,
    shared: Arc<Mutex<Shared>>,
    dirty: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

pub struct Capture {
    pub monitor: HMONITOR,
    pub desktop: RECT,
    shared: Arc<Mutex<Shared>>,
    dirty: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Capture {
    pub fn start(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        monitor: HMONITOR,
        area: RECT,
        own: RECT,
        notify: HWND,
        message: u32,
    ) -> Result<Self> {
        let (output, desktop) = output_for(device, monitor)?;
        let dupl = unsafe { output.DuplicateOutput(device)? };
        let shared = Arc::new(Mutex::new(Shared {
            area: clamp_rect(area, desktop),
            own,
            held: false,
            need_refresh: true,
            crop: None,
        }));
        let dirty = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            device: SendCom(device.clone()),
            context: SendCom(context.clone()),
            output: SendCom(output),
            dupl: SendCom(dupl),
            desktop,
            notify: notify.0 as isize,
            message,
            shared: shared.clone(),
            dirty: dirty.clone(),
            stop: stop.clone(),
        };
        let _ = thread::Builder::new().name("dxgi-capture".into()).spawn(move || run(worker));
        Ok(Self { monitor, desktop, shared, dirty, stop })
    }

    pub fn bounds(&self, area: RECT, own: RECT) {
        let clamped = clamp_rect(area, self.desktop);
        let Ok(mut state) = self.shared.lock() else {
            return;
        };
        state.area = clamped;
        state.own = own;
        if let Some(crop) = &state.crop {
            if !contains(crop.area, clamped) {
                state.need_refresh = true;
            }
        }
    }

    pub fn hold(&self, on: bool) {
        if let Ok(mut state) = self.shared.lock() {
            state.held = on;
        }
    }

    pub fn take(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    pub fn copy<F>(&self, mut into: F) -> Result<Option<RECT>>
    where
        F: FnMut(&ID3D11Texture2D, RECT) -> Result<()>,
    {
        let Ok(state) = self.shared.lock() else {
            return Ok(None);
        };
        let Some(crop) = &state.crop else {
            return Ok(None);
        };
        if crop.area.right <= crop.area.left || crop.area.bottom <= crop.area.top {
            return Ok(None);
        }
        into(&crop.texture.0, crop.area)?;
        Ok(Some(crop.area))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn output_for(device: &ID3D11Device, monitor: HMONITOR) -> Result<(IDXGIOutput1, RECT)> {
    let dxgi: IDXGIDevice = device.cast()?;
    let adapter = unsafe { dxgi.GetAdapter()? };
    let mut index = 0;
    loop {
        let output = unsafe { adapter.EnumOutputs(index)? };
        let desc = unsafe { output.GetDesc()? };
        if desc.Monitor == monitor {
            return Ok((output.cast()?, desc.DesktopCoordinates));
        }
        index += 1;
    }
}

fn run(worker: Worker) {
    let mut dupl = Some(worker.dupl.0);
    let mut moves = Vec::new();
    let mut rects = Vec::new();
    let mut last_post: Option<Instant> = None;
    let origin = (worker.desktop.left, worker.desktop.top);

    while !worker.stop.load(Ordering::Acquire) {
        let Some(active) = dupl.as_ref() else {
            thread::sleep(Duration::from_millis(RECOVER_MS));
            if worker.stop.load(Ordering::Acquire) {
                break;
            }
            if let Ok(rebuilt) = unsafe { worker.output.0.DuplicateOutput(&worker.device.0) } {
                dupl = Some(rebuilt);
                if let Ok(mut state) = worker.shared.lock() {
                    state.need_refresh = true;
                }
            }
            continue;
        };

        let (area, own, held, need_refresh) = match worker.shared.lock() {
            Ok(state) => (state.area, state.own, state.held, state.need_refresh),
            Err(_) => break,
        };

        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut resource = None;
        let acquired = unsafe { active.AcquireNextFrame(WAIT_MS, &mut info, &mut resource) };
        match acquired {
            Ok(()) => {
                let _guard = Acquired(active);
                if worker.stop.load(Ordering::Acquire) || held {
                    continue;
                }
                if area.right <= area.left || area.bottom <= area.top {
                    continue;
                }
                let desktop_changed = info.LastPresentTime != 0 && dirty(active, &info, area, own, origin, &mut moves, &mut rects);
                if !need_refresh && !desktop_changed {
                    continue;
                }
                if !need_refresh {
                    if let Some(prev) = last_post {
                        if prev.elapsed() < FRAME_PACE {
                            continue;
                        }
                    }
                }
                let Some(frame) = resource.and_then(|r| r.cast::<ID3D11Texture2D>().ok()) else {
                    continue;
                };
                if copy_crop(&worker.device.0, &worker.context.0, &worker.shared, &frame, area, origin) {
                    last_post = Some(Instant::now());
                    worker.dirty.store(true, Ordering::Release);
                    unsafe {
                        let _ = PostMessageW(Some(HWND(worker.notify as *mut _)), worker.message, WPARAM(0), LPARAM(0));
                    }
                }
            }
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                if need_refresh && !held && area.right > area.left && area.bottom > area.top {
                    drop(dupl.take());
                    dupl = unsafe { worker.output.0.DuplicateOutput(&worker.device.0).ok() };
                }
            }
            Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                drop(dupl.take());
            }
            Err(_) => {
                drop(dupl.take());
            }
        }
    }
}

fn copy_crop(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    shared: &Mutex<Shared>,
    frame: &ID3D11Texture2D,
    area: RECT,
    origin: (i32, i32),
) -> bool {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { frame.GetDesc(&mut desc) };
    let bounds = RECT {
        left: origin.0,
        top: origin.1,
        right: origin.0 + desc.Width as i32,
        bottom: origin.1 + desc.Height as i32,
    };
    let area = clamp_rect(area, bounds);
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    if width <= 0 || height <= 0 {
        return false;
    }
    let Ok(mut state) = shared.lock() else {
        return false;
    };
    let fits = state.crop.as_ref().is_some_and(|c| c.capacity.0 >= width && c.capacity.1 >= height);
    if !fits {
        let cap = (bucket(width), bucket(height));
        let Ok(texture) = make_crop(device, cap.0, cap.1) else {
            return false;
        };
        state.crop = Some(Crop { texture: SendCom(texture), capacity: cap, area });
    }
    let Some(crop) = state.crop.as_mut() else {
        return false;
    };
    let src = D3D11_BOX {
        left: (area.left - origin.0) as u32,
        top: (area.top - origin.1) as u32,
        front: 0,
        right: (area.right - origin.0) as u32,
        bottom: (area.bottom - origin.1) as u32,
        back: 1,
    };
    unsafe {
        context.CopySubresourceRegion(&crop.texture.0, 0, 0, 0, 0, frame, 0, Some(&src));
    }
    crop.area = area;
    state.need_refresh = false;
    true
}

fn make_crop(device: &ID3D11Device, width: i32, height: i32) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width as u32,
        Height: height as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
    texture.ok_or_else(windows::core::Error::empty)
}

fn dirty(
    dupl: &IDXGIOutputDuplication,
    info: &DXGI_OUTDUPL_FRAME_INFO,
    area: RECT,
    own: RECT,
    origin: (i32, i32),
    moves: &mut Vec<DXGI_OUTDUPL_MOVE_RECT>,
    rects: &mut Vec<RECT>,
) -> bool {
    if info.TotalMetadataBufferSize == 0 {
        return false;
    }
    let local_area = shift(area, origin);
    let local_own = shift(own, origin);

    let max_moves = info.TotalMetadataBufferSize as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>().max(1);
    if moves.len() < max_moves {
        moves.resize(max_moves, DXGI_OUTDUPL_MOVE_RECT::default());
    }
    let mut bytes = 0u32;
    let move_ok = unsafe {
        dupl.GetFrameMoveRects((moves.len() * size_of::<DXGI_OUTDUPL_MOVE_RECT>()) as u32, moves.as_mut_ptr(), &mut bytes)
    };
    if move_ok.is_ok() {
        let count = bytes as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>();
        if moves[..count].iter().any(|m| overlaps(m.DestinationRect, local_area) && !inside(m.DestinationRect, local_own)) {
            return true;
        }
    }

    let max_rects = info.TotalMetadataBufferSize as usize / size_of::<RECT>().max(1);
    if rects.len() < max_rects {
        rects.resize(max_rects, RECT::default());
    }
    bytes = 0;
    let dirty_ok = unsafe { dupl.GetFrameDirtyRects((rects.len() * size_of::<RECT>()) as u32, rects.as_mut_ptr(), &mut bytes) };
    if dirty_ok.is_err() {
        return true;
    }
    let count = bytes as usize / size_of::<RECT>();
    rects[..count].iter().any(|&r| overlaps(r, local_area) && !inside(r, local_own))
}

fn bucket(n: i32) -> i32 {
    (n.max(1) + BUCKET - 1) / BUCKET * BUCKET
}

fn shift(r: RECT, origin: (i32, i32)) -> RECT {
    RECT { left: r.left - origin.0, top: r.top - origin.1, right: r.right - origin.0, bottom: r.bottom - origin.1 }
}

pub fn clamp_rect(r: RECT, bounds: RECT) -> RECT {
    let left = r.left.max(bounds.left).min(bounds.right);
    let top = r.top.max(bounds.top).min(bounds.bottom);
    let right = r.right.max(left).min(bounds.right);
    let bottom = r.bottom.max(top).min(bounds.bottom);
    RECT { left, top, right, bottom }
}

pub fn union_rect(a: RECT, b: RECT) -> RECT {
    RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

fn contains(outer: RECT, inner: RECT) -> bool {
    inner.left >= outer.left && inner.top >= outer.top && inner.right <= outer.right && inner.bottom <= outer.bottom
}

fn overlaps(r: RECT, area: RECT) -> bool {
    if r.left >= area.right || r.top >= area.bottom {
        return false;
    }
    r.right > area.left && r.bottom > area.top
}

// A rect that never leaves the dock's own glass and shadow is the dock redrawing itself, since
// desktop duplication reports dirty rects for excluded windows too. Treating it as a backdrop change loops forever.
fn inside(r: RECT, own: RECT) -> bool {
    if r.left < own.left || r.top < own.top {
        return false;
    }
    r.right <= own.right && r.bottom <= own.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RECT = RECT { left: 100, top: 100, right: 200, bottom: 200 };

    #[test]
    fn a_change_inside_the_glass_counts() {
        assert!(overlaps(RECT { left: 150, top: 150, right: 160, bottom: 160 }, AREA));
    }

    #[test]
    fn a_change_touching_one_corner_counts() {
        assert!(overlaps(RECT { left: 90, top: 90, right: 101, bottom: 101 }, AREA));
    }

    #[test]
    fn the_dock_redrawing_itself_is_its_own_change() {
        assert!(inside(RECT { left: 110, top: 120, right: 160, bottom: 160 }, AREA));
        assert!(!inside(RECT { left: 90, top: 120, right: 140, bottom: 160 }, AREA));
        assert!(!inside(RECT { left: 110, top: 120, right: 160, bottom: 210 }, AREA));
    }

    #[test]
    fn a_change_beside_the_glass_is_ignored() {
        assert!(!overlaps(RECT { left: 200, top: 100, right: 250, bottom: 150 }, AREA));
        assert!(!overlaps(RECT { left: 0, top: 0, right: 100, bottom: 300 }, AREA));
    }

    #[test]
    fn clamp_and_union_keep_crop_inside_monitor_bounds() {
        let monitor = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let combined = union_rect(
            RECT { left: 1200, top: 1020, right: 1400, bottom: 1070 },
            RECT { left: 1100, top: 760, right: 1480, bottom: 1030 },
        );
        assert_eq!(combined, RECT { left: 1100, top: 760, right: 1480, bottom: 1070 });
        let clamped = clamp_rect(RECT { left: -20, top: 900, right: 2000, bottom: 1120 }, monitor);
        assert_eq!(clamped, RECT { left: 0, top: 900, right: 1920, bottom: 1080 });
        assert!(contains(clamped, RECT { left: 100, top: 950, right: 500, bottom: 1050 }));
        assert!(!contains(clamped, RECT { left: 100, top: 850, right: 500, bottom: 1050 }));
    }
}
