use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, GetMonitorInfoW, MonitorFromWindow, DISPLAY_DEVICEW, DISPLAY_DEVICE_ACTIVE, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowRect, GetWindowThreadProcessId, EDD_GET_DEVICE_INTERFACE_NAME,
};

use crate::draw::Rgba;
use crate::gap::Ask;

const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const ACCENT: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
const TASKBAR_SHADE: usize = 5;
const LIGHT_BAR: Rgba = Rgba(0.933, 0.933, 0.933, 1.0);
const DARK_BAR: Rgba = Rgba(0.125, 0.125, 0.125, 1.0);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub light: bool,
    pub bar: Rgba,
}

impl Theme {
    pub fn read() -> Self {
        let light = flag(w!("SystemUsesLightTheme"));
        Self { light, bar: bar_colour(light) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

pub struct Taskbar {
    pub hwnd: HWND,
    pub id: String,
    pub screen: String,
    pub edge: Edge,
    pub autohide: bool,
    pub theme: Theme,
    pub scale: f32,
    pub monitor: RECT,
}

impl Taskbar {
    pub fn find() -> Result<Taskbar> {
        unsafe {
            let hwnd = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null())?;
            let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() };
            SHAppBarMessage(ABM_GETTASKBARPOS, &mut data);
            let edge = match data.uEdge {
                ABE_LEFT => Edge::Left,
                ABE_TOP => Edge::Top,
                ABE_RIGHT => Edge::Right,
                _ => Edge::Bottom,
            };
            let state = SHAppBarMessage(ABM_GETSTATE, &mut data) as u32;
            Taskbar::on(hwnd, Some(edge), state & ABS_AUTOHIDE != 0)
        }
    }

    pub fn all() -> Result<Vec<Taskbar>> {
        let first = Taskbar::find()?;
        let mut bars: Vec<Taskbar> = Vec::new();
        let mut after = None;
        while let Ok(hwnd) = unsafe { FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), PCWSTR::null()) } {
            after = Some(hwnd);
            let Ok(bar) = Taskbar::on(hwnd, None, first.autohide) else {
                continue;
            };
            if bar.id == first.id {
                continue;
            }
            if bars.iter().any(|other| other.id == bar.id) {
                continue;
            }
            bars.push(bar);
        }
        bars.insert(0, first);
        Ok(bars)
    }

    fn on(hwnd: HWND, edge: Option<Edge>, autohide: bool) -> Result<Taskbar> {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let plain = (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>();
            GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), plain).ok()?;
            let monitor = info.monitorInfo.rcMonitor;
            let screen = text(&info.szDevice);
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect)?;
            Ok(Taskbar {
                hwnd,
                id: monitor_id(&info.szDevice).unwrap_or_else(|| screen.clone()),
                screen,
                edge: edge.unwrap_or_else(|| edge_of(&rect, &monitor)),
                autohide,
                theme: Theme::read(),
                scale: GetDpiForWindow(hwnd) as f32 / 96.0,
                monitor,
            })
        }
    }

    pub fn length(&self, rect: &RECT) -> i32 {
        if self.horizontal() {
            return rect.right - rect.left;
        }
        rect.bottom - rect.top
    }

    pub fn along(&self, rect: &RECT, x: i32, y: i32) -> i32 {
        if self.horizontal() {
            return x - rect.left;
        }
        y - rect.top
    }

    pub fn off(&self, rect: &RECT, x: i32, y: i32) -> i32 {
        away(self.edge, rect, x, y)
    }

    pub fn horizontal(&self) -> bool {
        matches!(self.edge, Edge::Top | Edge::Bottom)
    }

    pub fn rect(&self) -> Result<RECT> {
        let mut rect = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut rect)? };
        Ok(rect)
    }

    pub fn pid(&self) -> u32 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(self.hwnd, Some(&mut pid)) };
        pid
    }

    pub fn visible(&self, rect: &RECT) -> bool {
        let m = &self.monitor;
        let (shown, thickness) = if self.horizontal() {
            (rect.bottom.min(m.bottom) - rect.top.max(m.top), rect.bottom - rect.top)
        } else {
            (rect.right.min(m.right) - rect.left.max(m.left), rect.right - rect.left)
        };
        shown * 2 >= thickness
    }

    pub fn thickness(&self, rect: &RECT) -> i32 {
        if self.horizontal() {
            rect.bottom - rect.top
        } else {
            rect.right - rect.left
        }
    }

    pub fn ask(&self, min_len: i32) -> Result<Ask> {
        let r = self.rect()?;
        let span = if self.horizontal() { (r.left, r.right) } else { (r.top, r.bottom) };
        Ok(Ask { taskbar: self.hwnd.0 as isize, span, horizontal: self.horizontal(), min_len })
    }

    pub fn place(&self, rect: &RECT, along: i32, length: i32) -> RECT {
        if self.horizontal() {
            RECT { left: rect.left + along, top: rect.top, right: rect.left + along + length, bottom: rect.bottom }
        } else {
            RECT { left: rect.left, top: rect.top + along, right: rect.right, bottom: rect.top + along + length }
        }
    }
}

fn text(units: &[u16]) -> String {
    let length = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..length])
}

// Windows renumbers \\.\DISPLAYn after a boot or a screen's sleep, so a taskbar is known by its monitor's device path.
fn monitor_id(screen: &[u16]) -> Option<String> {
    let mut at = 0;
    loop {
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        if !unsafe { EnumDisplayDevicesW(PCWSTR(screen.as_ptr()), at, &mut device, EDD_GET_DEVICE_INTERFACE_NAME) }.as_bool() {
            return None;
        }
        at += 1;
        let id = text(&device.DeviceID);
        if !device.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
            continue;
        }
        if !id.is_empty() {
            return Some(id);
        }
    }
}

fn away(edge: Edge, rect: &RECT, x: i32, y: i32) -> i32 {
    match edge {
        Edge::Bottom => rect.top - y,
        Edge::Top => y - rect.bottom,
        Edge::Left => x - rect.right,
        Edge::Right => rect.left - x,
    }
}

fn edge_of(rect: &RECT, monitor: &RECT) -> Edge {
    let wide = rect.right - rect.left >= rect.bottom - rect.top;
    if wide && (rect.top + rect.bottom) / 2 < (monitor.top + monitor.bottom) / 2 {
        return Edge::Top;
    }
    if wide {
        return Edge::Bottom;
    }
    if (rect.left + rect.right) / 2 < (monitor.left + monitor.right) / 2 {
        return Edge::Left;
    }
    Edge::Right
}

fn bar_colour(light: bool) -> Rgba {
    if light {
        return LIGHT_BAR;
    }
    if !flag(w!("ColorPrevalence")) {
        return DARK_BAR;
    }
    accent_shade().unwrap_or(DARK_BAR)
}

fn accent_shade() -> Option<Rgba> {
    let mut palette = [0u8; 32];
    if !registry(ACCENT, w!("AccentPalette"), RRF_RT_REG_BINARY, &mut palette) {
        return None;
    }
    let channel = |at: usize| palette[TASKBAR_SHADE * 4 + at] as f32 / 255.0;
    Some(Rgba(channel(0), channel(1), channel(2), 1.0))
}

fn flag(name: PCWSTR) -> bool {
    let mut value = [0u8; 4];
    if !registry(PERSONALIZE, name, RRF_RT_REG_DWORD, &mut value) {
        return false;
    }
    u32::from_le_bytes(value) != 0
}

fn registry(key: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS, into: &mut [u8]) -> bool {
    let mut size = into.len() as u32;
    let status =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, kind, None, Some(into.as_mut_ptr().cast::<c_void>()), Some(&mut size)) };
    status == ERROR_SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_taskbar_s_edge_is_read_from_where_it_sits_on_its_monitor() {
        let monitor = RECT { left: -3200, top: 405, right: 0, bottom: 2205 };
        assert_eq!(edge_of(&RECT { left: -3200, top: 2145, right: 0, bottom: 2205 }, &monitor), Edge::Bottom);
        assert_eq!(edge_of(&RECT { left: -3200, top: 405, right: 0, bottom: 465 }, &monitor), Edge::Top);
        assert_eq!(edge_of(&RECT { left: -3200, top: 405, right: -3140, bottom: 2205 }, &monitor), Edge::Left);
        assert_eq!(edge_of(&RECT { left: -60, top: 405, right: 0, bottom: 2205 }, &monitor), Edge::Right);
    }

    #[test]
    fn a_point_s_distance_off_the_taskbar_grows_towards_the_middle_of_the_screen() {
        let bar = RECT { left: 0, top: 1392, right: 2560, bottom: 1440 };
        assert_eq!(away(Edge::Bottom, &bar, 900, 1300), 92);
        assert_eq!(away(Edge::Bottom, &bar, 900, 1410), -18, "on the taskbar itself it is below its edge");
        let bar = RECT { left: 0, top: 0, right: 2560, bottom: 48 };
        assert_eq!(away(Edge::Top, &bar, 900, 148), 100);
        let bar = RECT { left: 0, top: 0, right: 48, bottom: 1440 };
        assert_eq!(away(Edge::Left, &bar, 120, 700), 72);
        let bar = RECT { left: 2512, top: 0, right: 2560, bottom: 1440 };
        assert_eq!(away(Edge::Right, &bar, 2400, 700), 112);
    }
}
