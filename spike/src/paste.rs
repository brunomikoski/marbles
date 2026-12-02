use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::core::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern, TreeScope_Descendants,
    UIA_ControlTypePropertyId, UIA_EditControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_RETURN,
    VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, KillTimer, SetTimer};

use crate::process;
use crate::status::Action;

const APP: &str = "claude.exe";
const LINK: &str = "claude://code/continue";
const COMPOSER: &str = "ProseMirror";
const SETTLE_MS: u32 = 700;
const WAIT: Duration = Duration::from_secs(6);
const FIND_TRIES: usize = 5;
const FIND_GAP: Duration = Duration::from_millis(200);
const FOCUS_GAP: Duration = Duration::from_millis(80);
const CHECK_TRIES: usize = 20;
const CHECK_GAP: Duration = Duration::from_millis(50);

thread_local! {
    static UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static TIMER: Cell<usize> = const { Cell::new(0) };
    static ANSWER: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn follows(then: &Action) -> bool {
    let Action::Open(url) = then else {
        return false;
    };
    url.starts_with(LINK)
}

pub fn arm(answer: &str) {
    ANSWER.replace(answer.to_string());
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
    let answer = ANSWER.take();
    let window = unsafe { GetForegroundWindow() }.0 as isize;
    std::thread::spawn(move || {
        let said = match send(HWND(window as _), &answer) {
            Ok(said) => said,
            Err(e) => format!("failed: {e:?}"),
        };
        note!("answer to Claude: {said}");
    });
}

fn send(window: HWND, answer: &str) -> Result<String> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let Some(prompt) = find(&automation, window)? else {
        return Ok("no single message box to type in, left on the clipboard".into());
    };
    let value: IUIAutomationValuePattern = unsafe { prompt.GetCurrentPatternAs(UIA_ValuePatternId)? };
    let draft = unsafe { value.CurrentValue()? }.to_string();
    if !flat(&draft).is_empty() {
        return Ok("the message box holds a draft, left on the clipboard".into());
    }
    unsafe { prompt.SetFocus()? };
    std::thread::sleep(FOCUS_GAP);
    if unsafe { GetForegroundWindow() } != window {
        return Ok("Claude left the front, left on the clipboard".into());
    }
    if !press(&[VK_CONTROL, VK_V]) {
        return Ok("the paste key was blocked".into());
    }
    for _ in 0..CHECK_TRIES {
        std::thread::sleep(CHECK_GAP);
        let now = unsafe { value.CurrentValue()? }.to_string();
        if !same(&now, answer) {
            continue;
        }
        if unsafe { GetForegroundWindow() } != window {
            return Ok("pasted, but Claude left the front before Enter".into());
        }
        return Ok(format!("sent: {}", press(&[VK_RETURN])));
    }
    Ok("pasted, but the message box never showed the answer, not sent".into())
}

fn find(automation: &IUIAutomation, window: HWND) -> Result<Option<IUIAutomationElement>> {
    let root = unsafe { automation.ElementFromHandle(window)? };
    let mut kind = VARIANT::default();
    unsafe {
        (*kind.Anonymous.Anonymous).vt = VT_I4;
        (*kind.Anonymous.Anonymous).Anonymous.lVal = UIA_EditControlTypeId.0;
    }
    let edits = unsafe { automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)? };
    for _ in 0..FIND_TRIES {
        let found = unsafe { root.FindAll(TreeScope_Descendants, &edits)? };
        let mut boxes = Vec::new();
        let mut elements = Vec::new();
        for at in 0..unsafe { found.Length()? } {
            let element = unsafe { found.GetElement(at)? };
            let class = unsafe { element.CurrentClassName()? }.to_string();
            let focused = unsafe { element.CurrentHasKeyboardFocus()? }.as_bool();
            boxes.push((class, focused));
            elements.push(element);
        }
        if let Some(at) = pick(&boxes) {
            return Ok(Some(elements.swap_remove(at)));
        }
        std::thread::sleep(FIND_GAP);
    }
    Ok(None)
}

fn pick(boxes: &[(String, bool)]) -> Option<usize> {
    let composers: Vec<usize> = (0..boxes.len()).filter(|&at| boxes[at].0.contains(COMPOSER)).collect();
    if composers.len() == 1 {
        return Some(composers[0]);
    }
    composers.into_iter().find(|&at| boxes[at].1)
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same(value: &str, answer: &str) -> bool {
    flat(value) == flat(answer)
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

fn press(chord: &[VIRTUAL_KEY]) -> bool {
    let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    let mut inputs: Vec<INPUT> = chord.iter().map(|&vk| key(vk, KEYBD_EVENT_FLAGS(0))).collect();
    inputs.extend(chord.iter().rev().map(|&vk| key(vk, KEYEVENTF_KEYUP)));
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

    #[test]
    fn the_answer_goes_in_the_message_box_never_the_terminal() {
        let message = ("tiptap ProseMirror".to_string(), false);
        let terminal = ("xterm-helper-textarea".to_string(), true);
        assert_eq!(pick(&[terminal.clone(), message.clone()]), Some(1));
        let focused = ("tiptap ProseMirror ProseMirror-focused".to_string(), true);
        assert_eq!(pick(&[message.clone(), focused]), Some(1), "of two sessions side by side, the focused one");
        assert_eq!(pick(&[message.clone(), message]), None, "two and neither focused: type nowhere");
        assert_eq!(pick(&[terminal]), None);
    }

    #[test]
    fn enter_waits_until_the_box_holds_exactly_the_answer() {
        assert!(same("Commit the changes.\n", "Commit the changes."));
        assert!(!same("\n", "Commit the changes."));
        assert!(!same("my draft Commit the changes.", "Commit the changes."));
    }
}
