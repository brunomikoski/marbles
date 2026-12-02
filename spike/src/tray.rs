use std::mem::size_of;

use windows::core::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_DELETE, NOTIFYICONDATAW, NOTIFY_ICON_MESSAGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, HICON, LR_DEFAULTCOLOR, SM_CXSMICON, WM_APP,
};

use crate::taskbar::Taskbar;

pub const TRAY_MSG: u32 = WM_APP + 2;
const TIP: &str = "Marbles";
const ICON_FORMAT: u32 = 0x0003_0000;

type Mark = (i32, &'static [u8]);

const ON_DARK: [Mark; 4] = [
    (16, include_bytes!("../assets/marbles-mark-light-16.png")),
    (20, include_bytes!("../assets/marbles-mark-light-20.png")),
    (24, include_bytes!("../assets/marbles-mark-light-24.png")),
    (32, include_bytes!("../assets/marbles-mark-light-32.png")),
];

const ON_LIGHT: [Mark; 4] = [
    (16, include_bytes!("../assets/marbles-mark-dark-16.png")),
    (20, include_bytes!("../assets/marbles-mark-dark-20.png")),
    (24, include_bytes!("../assets/marbles-mark-dark-24.png")),
    (32, include_bytes!("../assets/marbles-mark-dark-32.png")),
];

pub fn show(hwnd: HWND, message: NOTIFY_ICON_MESSAGE, bar: &Taskbar) {
    let icon = match mark(bar) {
        Ok(icon) => icon,
        Err(e) => {
            note!("tray icon: {e:?}");
            return;
        }
    };
    let mut data = notice(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = TRAY_MSG;
    data.hIcon = icon;
    for (slot, unit) in data.szTip.iter_mut().zip(TIP.encode_utf16()) {
        *slot = unit;
    }
    unsafe {
        let _ = Shell_NotifyIconW(message, &data);
        let _ = DestroyIcon(icon);
    }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &notice(hwnd));
    }
}

fn notice(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

fn mark(bar: &Taskbar) -> Result<HICON> {
    let size = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, (bar.scale * 96.0).round() as u32) };
    let marks = if bar.light { &ON_LIGHT } else { &ON_DARK };
    unsafe { CreateIconFromResourceEx(pick(marks, size), true, ICON_FORMAT, size, size, LR_DEFAULTCOLOR) }
}

fn pick(marks: &[Mark], size: i32) -> &'static [u8] {
    let fit = marks.iter().find(|(px, _)| *px >= size).or(marks.last());
    fit.map(|(_, png)| *png).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_mark_at_least_as_big_as_the_tray_slot_is_picked() {
        assert_eq!(pick(&ON_DARK, 16), ON_DARK[0].1);
        assert_eq!(pick(&ON_DARK, 18), ON_DARK[1].1);
        assert_eq!(pick(&ON_DARK, 24), ON_DARK[2].1);
        assert_eq!(pick(&ON_DARK, 40), ON_DARK[3].1, "past the largest mark, the largest is scaled up");
    }

    #[test]
    fn every_mark_becomes_an_icon() {
        for (px, png) in ON_DARK.iter().chain(ON_LIGHT.iter()) {
            let icon = unsafe { CreateIconFromResourceEx(png, true, ICON_FORMAT, *px, *px, LR_DEFAULTCOLOR) };
            assert!(icon.is_ok(), "the {px} px mark did not load");
            unsafe {
                let _ = DestroyIcon(icon.unwrap());
            }
        }
    }
}
