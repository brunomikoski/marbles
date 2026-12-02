use std::cell::Cell;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, KillTimer, SetTimer};

use crate::process;
use crate::status::Action;

const APP: &str = "claude.exe";
const LINK: &str = "claude://code/continue";
const SETTLE_MS: u32 = 700;
const WAIT: Duration = Duration::from_secs(6);

thread_local! {
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
}

pub fn follows(then: &Action) -> bool {
    let Action::Open(url) = then else {
        return false;
    };
    url.starts_with(LINK)
}

pub fn arm() {
    UNTIL.set(Some(Instant::now() + WAIT));
    front(front_pid());
}

pub fn front(pid: u32) {
    if !waiting(UNTIL.get(), Instant::now()) {
        return;
    }
    let image = process::image(pid).unwrap_or_default();
    note!("paste waits: {image} is in front");
    if !due(UNTIL.get(), Instant::now(), &image) {
        return;
    }
    let old = TIMER.get();
    if old != 0 {
        unsafe {
            let _ = KillTimer(None, old);
        }
    }
    TIMER.set(unsafe { SetTimer(None, 0, SETTLE_MS, Some(fire)) });
}

// Claude Desktop switches to the session a moment after it comes to the front; pasting at once lands in the old view.
unsafe extern "system" fn fire(_: HWND, _: u32, id: usize, _: u32) {
    unsafe {
        let _ = KillTimer(None, id);
    }
    TIMER.set(0);
    let image = process::image(front_pid()).unwrap_or_default();
    if !due(UNTIL.get(), Instant::now(), &image) {
        note!("paste skipped: {image} is in front");
        return;
    }
    UNTIL.set(None);
    note!("pasted the answer into Claude: {}", press_paste());
}

fn waiting(until: Option<Instant>, now: Instant) -> bool {
    until.is_some_and(|until| now <= until)
}

fn due(until: Option<Instant>, now: Instant, image: &str) -> bool {
    if !waiting(until, now) {
        return false;
    }
    image == APP
}

fn front_pid() -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid
}

fn press_paste() -> bool {
    let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let down = KEYBD_EVENT_FLAGS(0);
    let inputs = [key(VK_CONTROL, down), key(VK_V, down), key(VK_V, KEYEVENTF_KEYUP), key(VK_CONTROL, KEYEVENTF_KEYUP)];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    sent == inputs.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_claude_desktop_session_link_gets_a_paste() {
        assert!(follows(&Action::Open("claude://code/continue?session=local_1".into())));
        assert!(!follows(&Action::Open("https://calendar.google.com".into())));
        assert!(!follows(&Action::Focus(42)));
    }

    #[test]
    fn the_paste_waits_for_claude_in_front_and_gives_up_in_time() {
        let now = Instant::now();
        let armed = Some(now + WAIT);
        assert!(due(armed, now, "claude.exe"));
        assert!(!due(armed, now, "chrome.exe"), "never paste into another app");
        assert!(!due(armed, now + WAIT + Duration::from_millis(1), "claude.exe"), "a late arrival gets nothing");
        assert!(!due(None, now, "claude.exe"));
    }
}
