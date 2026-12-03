use std::ffi::c_void;

use serde_json::{json, Value};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::SystemInformation::{GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

use crate::taskbar::Theme;

const WINDOWS: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
const PROCESSOR: PCWSTR = w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0");
const ELEVEN: u32 = 22000;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

pub fn describe() -> Value {
    let build: u32 = text(WINDOWS, w!("CurrentBuild")).parse().unwrap_or(0);
    let name = match build >= ELEVEN {
        true => text(WINDOWS, w!("ProductName")).replace("Windows 10", "Windows 11"),
        false => text(WINDOWS, w!("ProductName")),
    };
    json!({
        "windows": {
            "name": name,
            "release": text(WINDOWS, w!("DisplayVersion")),
            "build": format!("{build}.{}", number(WINDOWS, w!("UBR"))),
            "locale": locale(),
            "light": Theme::read().light,
        },
        "processor": text(PROCESSOR, w!("ProcessorNameString")).trim(),
        "threads": std::thread::available_parallelism().map_or(0, |count| count.get()),
        "memory_gb": memory(),
        "up_hours": (unsafe { GetTickCount64() } as f64 / 3_600_000.0 * 10.0).round() / 10.0,
        "screens": screens(),
    })
}

fn text(key: PCWSTR, name: PCWSTR) -> String {
    let mut buffer = [0u16; 256];
    if !read(key, name, RRF_RT_REG_SZ, buffer.as_mut_ptr().cast(), std::mem::size_of_val(&buffer)) {
        return String::new();
    }
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

fn number(key: PCWSTR, name: PCWSTR) -> u32 {
    let mut value = 0u32;
    if !read(key, name, RRF_RT_REG_DWORD, (&mut value as *mut u32).cast(), std::mem::size_of::<u32>()) {
        return 0;
    }
    value
}

fn read(key: PCWSTR, name: PCWSTR, kind: REG_ROUTINE_FLAGS, into: *mut c_void, size: usize) -> bool {
    let mut size = size as u32;
    let status = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, kind, None, Some(into), Some(&mut size)) };
    status == ERROR_SUCCESS
}

fn locale() -> String {
    let mut buffer = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(&mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..length.saturating_sub(1)])
}

fn memory() -> f64 {
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_err() {
        return 0.0;
    }
    (status.ullTotalPhys as f64 / GIB * 10.0).round() / 10.0
}

fn screens() -> Vec<Value> {
    let mut found: Vec<Value> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(screen), LPARAM(&mut found as *mut Vec<Value> as isize));
    }
    found
}

unsafe extern "system" fn screen(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
    let found = unsafe { &mut *(found.0 as *mut Vec<Value>) };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return true.into();
    }
    let (mut dpi, mut unused) = (96u32, 96u32);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused) };
    let r = info.rcMonitor;
    found.push(json!({
        "size": [r.right - r.left, r.bottom - r.top],
        "at": [r.left, r.top],
        "scale": dpi as f32 / 96.0,
        "primary": info.dwFlags & MONITORINFOF_PRIMARY != 0,
    }));
    true.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_pc_describes_its_windows_processor_memory_and_screens() {
        let pc = describe();
        assert!(pc["windows"]["name"].as_str().unwrap().starts_with("Windows"), "{pc}");
        assert!(pc["windows"]["build"].as_str().unwrap().contains('.'), "{pc}");
        assert!(!pc["processor"].as_str().unwrap().is_empty(), "{pc}");
        assert!(pc["threads"].as_u64().unwrap() > 0);
        assert!(pc["memory_gb"].as_f64().unwrap() > 0.5);
        assert!(!pc["screens"].as_array().unwrap().is_empty(), "{pc}");
    }
}
