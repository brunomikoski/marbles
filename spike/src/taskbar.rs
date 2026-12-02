use std::ffi::c_void;
use std::mem::size_of;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect, GetWindowThreadProcessId};

use crate::gap::{Gap, Scanner};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

pub struct Taskbar {
    pub hwnd: HWND,
    pub edge: Edge,
    pub autohide: bool,
    pub light: bool,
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
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut info).ok()?;
            Ok(Taskbar {
                hwnd,
                edge,
                autohide: state & ABS_AUTOHIDE != 0,
                light: system_light_theme(),
                scale: GetDpiForWindow(hwnd) as f32 / 96.0,
                monitor: info.rcMonitor,
            })
        }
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

    pub fn gap(&self, scanner: &Scanner, min_len: i32) -> Result<Option<Gap>> {
        let r = self.rect()?;
        let (span, origin) = if self.horizontal() { ((r.left, r.right), r.left) } else { ((r.top, r.bottom), r.top) };
        let found = scanner.last_gap(self.hwnd, span, self.horizontal(), min_len)?;
        Ok(found.map(|g| Gap { start: g.start - origin, end: g.end - origin }))
    }

    pub fn place(&self, rect: &RECT, along: i32, length: i32) -> RECT {
        if self.horizontal() {
            RECT { left: rect.left + along, top: rect.top, right: rect.left + along + length, bottom: rect.bottom }
        } else {
            RECT { left: rect.left, top: rect.top + along, right: rect.right, bottom: rect.top + along + length }
        }
    }
}

fn system_light_theme() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast::<c_void>()),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && value != 0
}
