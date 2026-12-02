use windows::core::{Interface, Result};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureDirtyRegionMode, GraphicsCaptureItem,
    GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::RectInt32;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const FRAME_INTERVAL: i64 = 166_667;

pub struct Capture {
    pub monitor: HMONITOR,
    pub origin: (i32, i32),
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame: Option<Direct3D11CaptureFrame>,
    held: bool,
}

impl Capture {
    pub fn start(device: &IDirect3DDevice, monitor: HMONITOR, notify: HWND, message: u32) -> Result<Self> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(monitor, &mut info).ok()? };
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        let pool = Direct3D11CaptureFramePool::Create(device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, item.Size()?)?;
        let target = notify.0 as isize;
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            unsafe { PostMessageW(Some(HWND(target as *mut _)), message, WPARAM(0), LPARAM(0))? };
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        session.SetIsCursorCaptureEnabled(false)?;
        let _ = session.SetIsBorderRequired(false);
        let _ = session.SetDirtyRegionMode(GraphicsCaptureDirtyRegionMode::ReportOnly);
        let _ = session.SetMinUpdateInterval(TimeSpan { Duration: FRAME_INTERVAL });
        session.StartCapture()?;
        Ok(Self { monitor, origin: (info.rcMonitor.left, info.rcMonitor.top), pool, session, frame: None, held: false })
    }

    pub fn take(&mut self, area: RECT, own: RECT) -> bool {
        let mut touched = false;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if self.held {
                let _ = frame.Close();
                continue;
            }
            touched |= self.frame.is_none() || self.dirty(&frame, area, own);
            if let Some(old) = self.frame.replace(frame) {
                let _ = old.Close();
            }
        }
        touched
    }

    pub fn texture(&self) -> Option<ID3D11Texture2D> {
        let surface = self.frame.as_ref()?.Surface().ok()?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().ok()?;
        unsafe { access.GetInterface().ok() }
    }

    pub fn hold(&mut self, on: bool) {
        self.held = on;
    }

    fn dirty(&self, frame: &Direct3D11CaptureFrame, area: RECT, own: RECT) -> bool {
        let Ok(regions) = frame.DirtyRegions() else {
            return true;
        };
        let area = self.local(area);
        let own = self.local(own);
        regions.into_iter().any(|r| overlaps(r, area) && !inside(r, own))
    }

    fn local(&self, r: RECT) -> RECT {
        RECT {
            left: r.left - self.origin.0,
            top: r.top - self.origin.1,
            right: r.right - self.origin.0,
            bottom: r.bottom - self.origin.1,
        }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            let _ = frame.Close();
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn overlaps(r: RectInt32, area: RECT) -> bool {
    if r.X >= area.right || r.Y >= area.bottom {
        return false;
    }
    r.X + r.Width > area.left && r.Y + r.Height > area.top
}

// A rect that never leaves the dock's own glass and shadow is the dock redrawing itself, since the
// capture reports dirty rects for excluded windows too. Treating it as a backdrop change loops forever.
fn inside(r: RectInt32, own: RECT) -> bool {
    if r.X < own.left || r.Y < own.top {
        return false;
    }
    r.X + r.Width <= own.right && r.Y + r.Height <= own.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RECT = RECT { left: 100, top: 100, right: 200, bottom: 200 };

    #[test]
    fn a_change_inside_the_glass_counts() {
        assert!(overlaps(RectInt32 { X: 150, Y: 150, Width: 10, Height: 10 }, AREA));
    }

    #[test]
    fn a_change_touching_one_corner_counts() {
        assert!(overlaps(RectInt32 { X: 90, Y: 90, Width: 11, Height: 11 }, AREA));
    }

    #[test]
    fn the_dock_redrawing_itself_is_its_own_change() {
        assert!(inside(RectInt32 { X: 110, Y: 120, Width: 50, Height: 40 }, AREA));
        assert!(!inside(RectInt32 { X: 90, Y: 120, Width: 50, Height: 40 }, AREA));
        assert!(!inside(RectInt32 { X: 110, Y: 120, Width: 50, Height: 90 }, AREA));
    }

    #[test]
    fn a_change_beside_the_glass_is_ignored() {
        assert!(!overlaps(RectInt32 { X: 200, Y: 100, Width: 50, Height: 50 }, AREA));
        assert!(!overlaps(RectInt32 { X: 0, Y: 0, Width: 100, Height: 300 }, AREA));
    }
}
