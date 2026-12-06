use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::time::Duration;

use windows::core::{Result, BOOL, BSTR, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, HWND, LPARAM, RECT, STILL_ACTIVE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY, RM_PROCESS_INFO,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::{VARIANT, VT_BSTR, VT_I4};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCondition, IUIAutomationElement, IUIAutomationInvokePattern,
    IUIAutomationLegacyIAccessiblePattern, IUIAutomationScrollItemPattern, IUIAutomationSelectionItemPattern, TreeScope_Descendants,
    UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_HyperlinkControlTypeId, UIA_InvokePatternId, UIA_LegacyIAccessiblePatternId,
    UIA_ListItemControlTypeId, UIA_NamePropertyId, UIA_ScrollItemPatternId, UIA_SelectionItemPatternId, UIA_TabItemControlTypeId,
    UIA_TextControlTypeId, UIA_TreeItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GW_OWNER,
    SW_RESTORE,
};

const ANCESTORS: usize = 8;
const HOSTS: [&str; 2] = ["conhost.exe", "openconsole.exe"];
const SHELL: &str = "explorer.exe";
const SELECT_TRIES: usize = 5;
const SELECT_GAP: Duration = Duration::from_millis(120);
const WALK_UP: usize = 6;
const SIDEBAR_MIN_W: i32 = 450;
const SIDEBAR_RATIO_PCT: i32 = 45;
const SIDEBAR_SLACK: i32 = 120;
const GO_BETWEENS: [&str; 8] =
    ["curl.exe", "marbles-cli.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "conhost.exe"];
const TABLE_TRIES: usize = 3;

struct Entry {
    parent: u32,
    name: String,
}

pub fn caller(from: u16, to: u16) -> Option<u32> {
    let client = connection_owner(from, to)?;
    let table = processes();
    let mut current = client;
    for _ in 0..ANCESTORS {
        let entry = table.get(&current)?;
        if !GO_BETWEENS.contains(&entry.name.as_str()) {
            return Some(current);
        }
        current = entry.parent;
    }
    None
}

fn connection_owner(from: u16, to: u16) -> Option<u32> {
    let mut size = 0u32;
    for _ in 0..TABLE_TRIES {
        let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
        let pointer = (!buffer.is_empty()).then_some(buffer.as_mut_ptr().cast());
        let read = unsafe { GetExtendedTcpTable(pointer, &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
        if read != 0 {
            continue;
        }
        if buffer.is_empty() {
            continue;
        }
        let table = buffer.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
        let rows = unsafe {
            let count = (*table).dwNumEntries as usize;
            std::slice::from_raw_parts(std::ptr::addr_of!((*table).table).cast::<MIB_TCPROW_OWNER_PID>(), count)
        };
        let port = |raw: u32| u16::from_be(raw as u16);
        return rows.iter().find(|row| port(row.dwLocalPort) == from && port(row.dwRemotePort) == to).map(|row| row.dwOwningPid);
    }
    None
}

pub fn holders(path: &Path) -> Vec<u32> {
    let mut session = 0u32;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    if unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let found = registered_holders(session, path);
    unsafe {
        let _ = RmEndSession(session);
    }
    found
}

fn registered_holders(session: u32, path: &Path) -> Vec<u32> {
    let name = HSTRING::from(path.as_os_str());
    if unsafe { RmRegisterResources(session, Some(&[PCWSTR(name.as_ptr())]), None, None) } != ERROR_SUCCESS {
        return Vec::new();
    }
    let mut needed = 0u32;
    for _ in 0..TABLE_TRIES {
        let mut found = vec![RM_PROCESS_INFO::default(); needed as usize];
        let mut count = needed;
        let mut reasons = 0u32;
        let pointer = (!found.is_empty()).then_some(found.as_mut_ptr());
        let read = unsafe { RmGetList(session, &mut needed, &mut count, pointer, &mut reasons) };
        if read == ERROR_MORE_DATA {
            continue;
        }
        if read != ERROR_SUCCESS {
            return Vec::new();
        }
        found.truncate(count as usize);
        return found.iter().map(|info| info.Process.dwProcessId).collect();
    }
    Vec::new()
}

pub fn alive(pid: u32) -> bool {
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let mut code = 0u32;
    let read = unsafe { GetExitCodeProcess(handle, &mut code) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if read.is_err() {
        return false;
    }
    code == STILL_ACTIVE.0 as u32
}

pub fn focus(pid: u32) -> bool {
    focus_window(pid).is_some()
}

pub fn select(pid: u32, title: &str) -> bool {
    let Some(window) = focus_window(pid) else {
        return false;
    };
    let target = flat(title);
    if target.is_empty() {
        return true;
    }
    let raw = window.0 as isize;
    std::thread::spawn(move || {
        let outcome = match select_sidebar(HWND(raw as _), &target) {
            Ok(said) => said,
            Err(e) => format!("failed: {e:?}"),
        };
        note!("select \"{target}\" in pid {pid}: {outcome}");
    });
    true
}

pub fn window_pid(name: &str) -> Option<u32> {
    let want = name.to_lowercase();
    let mut fallback = None;
    for (pid, entry) in processes() {
        if entry.name != want {
            continue;
        }
        if window_of(pid).is_some() {
            return Some(pid);
        }
        fallback.get_or_insert(pid);
    }
    fallback
}

pub fn app_window(name: &str) -> Option<u32> {
    let want = name.to_lowercase();
    processes().into_iter().filter(|(_, entry)| entry.name == want).map(|(pid, _)| pid).find(|pid| window_of(*pid).is_some())
}

fn focus_window(pid: u32) -> Option<HWND> {
    let table = processes();
    let mut current = pid;
    for _ in 0..ANCESTORS {
        // An app hidden in the tray has no window of its own; walking on would raise a File Explorer window instead.
        if table.get(&current).is_some_and(|entry| entry.name == SHELL) {
            return None;
        }
        let mut owners = vec![current];
        owners.extend(table.iter().filter(|(_, e)| e.parent == current && HOSTS.contains(&e.name.as_str())).map(|(p, _)| *p));
        if let Some(window) = owners.into_iter().find_map(window_of) {
            raise(window);
            return Some(window);
        }
        let entry = table.get(&current)?;
        current = entry.parent;
    }
    None
}

fn raise(window: HWND) {
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

pub fn named(names: &[String]) -> Vec<(u32, String)> {
    processes().into_iter().filter(|(_, entry)| names.contains(&entry.name)).map(|(pid, entry)| (pid, entry.name)).collect()
}

pub fn image(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let read = unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    read.ok()?;
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    Some(name.to_lowercase())
}

fn processes() -> HashMap<u32, Entry> {
    let mut table = HashMap::new();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return table;
    };
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
        table.insert(entry.th32ProcessID, Entry { parent: entry.th32ParentProcessID, name });
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    table
}

fn window_of(pid: u32) -> Option<HWND> {
    let mut found = (pid, HWND::default());
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut (u32, HWND) as isize));
    }
    if found.1.is_invalid() {
        return None;
    }
    Some(found.1)
}

unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
    let found = &mut *(data.0 as *mut (u32, HWND));
    let mut owner = 0u32;
    GetWindowThreadProcessId(window, Some(&mut owner));
    if owner != found.0 {
        return BOOL(1);
    }
    if !IsWindowVisible(window).as_bool() {
        return BOOL(1);
    }
    if GetWindow(window, GW_OWNER).is_ok_and(|w| !w.is_invalid()) {
        return BOOL(1);
    }
    found.1 = window;
    BOOL(0)
}

fn select_sidebar(window: HWND, target: &str) -> Result<String> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let mut win_rect = RECT::default();
    unsafe { GetWindowRect(window, &mut win_rect)? };
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)? };
    let root = unsafe { automation.ElementFromHandle(window)? };
    let exact = name_condition(&automation, target)?;
    let broad = interactive_condition(&automation)?;

    for _ in 0..SELECT_TRIES {
        if let Some(el) = find_best(&root, &exact, target, win_rect)? {
            return activate(&automation, el, win_rect);
        }
        if let Some(el) = find_best(&root, &broad, target, win_rect)? {
            return activate(&automation, el, win_rect);
        }
        std::thread::sleep(SELECT_GAP);
    }
    Ok("no matching sidebar item found".into())
}

fn name_condition(automation: &IUIAutomation, name: &str) -> Result<IUIAutomationCondition> {
    let mut value = VARIANT::default();
    unsafe {
        (*value.Anonymous.Anonymous).vt = VT_BSTR;
        (*value.Anonymous.Anonymous).Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(name));
    }
    unsafe { automation.CreatePropertyCondition(UIA_NamePropertyId, &value) }
}

fn kind_condition(automation: &IUIAutomation, id: i32) -> Result<IUIAutomationCondition> {
    let mut kind = VARIANT::default();
    unsafe {
        (*kind.Anonymous.Anonymous).vt = VT_I4;
        (*kind.Anonymous.Anonymous).Anonymous.lVal = id;
    }
    unsafe { automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind) }
}

fn interactive_condition(automation: &IUIAutomation) -> Result<IUIAutomationCondition> {
    let ids = [
        UIA_ButtonControlTypeId.0,
        UIA_ListItemControlTypeId.0,
        UIA_TreeItemControlTypeId.0,
        UIA_TabItemControlTypeId.0,
        UIA_HyperlinkControlTypeId.0,
        UIA_TextControlTypeId.0,
    ];
    let mut cond = kind_condition(automation, ids[0])?;
    for id in &ids[1..] {
        let next = kind_condition(automation, *id)?;
        cond = unsafe { automation.CreateOrCondition(&cond, &next)? };
    }
    Ok(cond)
}

fn find_best(
    root: &IUIAutomationElement,
    condition: &IUIAutomationCondition,
    target: &str,
    win_rect: RECT,
) -> Result<Option<IUIAutomationElement>> {
    let found = unsafe { root.FindAll(TreeScope_Descendants, condition)? };
    let mut scores = Vec::new();
    let mut elements = Vec::new();
    for at in 0..unsafe { found.Length()? } {
        let element = unsafe { found.GetElement(at)? };
        let name = unsafe { element.CurrentName()? }.to_string();
        let Some(rank) = match_rank(&name, target) else {
            continue;
        };
        let rect = unsafe { element.CurrentBoundingRectangle()? };
        if !in_sidebar(rect, win_rect) {
            continue;
        }
        let kind = unsafe { element.CurrentControlType()? }.0;
        let interactive = kind != UIA_TextControlTypeId.0;
        scores.push((rank, interactive, rect.left));
        elements.push(element);
    }
    Ok(pick_best(&scores).map(|at| elements.swap_remove(at)))
}

fn activate(automation: &IUIAutomation, start: IUIAutomationElement, win_rect: RECT) -> Result<String> {
    let walker = unsafe { automation.ControlViewWalker()? };
    let mut chain = vec![start];
    for _ in 0..WALK_UP {
        let last = chain.last().unwrap();
        let Ok(parent) = (unsafe { walker.GetParentElement(last) }) else {
            break;
        };
        let rect = unsafe { parent.CurrentBoundingRectangle() }.unwrap_or_default();
        if !in_sidebar(rect, win_rect) {
            break;
        }
        chain.push(parent);
    }
    for el in &chain {
        if let Ok(invoke) = unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) } {
            scroll_into_view(el);
            unsafe { invoke.Invoke()? };
            return Ok("invoked".into());
        }
        if let Ok(select) = unsafe { el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) } {
            scroll_into_view(el);
            unsafe { select.Select()? };
            return Ok("selected".into());
        }
    }
    for el in &chain {
        if let Ok(legacy) = unsafe { el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId) } {
            scroll_into_view(el);
            if unsafe { legacy.DoDefaultAction() }.is_ok() {
                return Ok("default action".into());
            }
        }
    }
    Ok("matched in sidebar, no invoke pattern".into())
}

fn scroll_into_view(el: &IUIAutomationElement) {
    if let Ok(scroll) = unsafe { el.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId) } {
        let _ = unsafe { scroll.ScrollIntoView() };
    }
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn match_rank(name: &str, target: &str) -> Option<u8> {
    let clean = flat(name);
    let want = flat(target);
    if clean.is_empty() || want.is_empty() {
        return None;
    }
    let lower = clean.to_lowercase();
    let needle = want.to_lowercase();
    if lower == needle {
        return Some(0);
    }
    if lower.starts_with(&needle) {
        return Some(1);
    }
    if lower.contains(&needle) {
        return Some(2);
    }
    None
}

fn in_sidebar(rect: RECT, win: RECT) -> bool {
    let width = win.right - win.left;
    if width <= 0 {
        return false;
    }
    let limit = win.left + (width * SIDEBAR_RATIO_PCT / 100).max(SIDEBAR_MIN_W);
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return false;
    }
    rect.left >= win.left - 8 && rect.left < limit && rect.right <= limit + SIDEBAR_SLACK
}

fn pick_best(candidates: &[(u8, bool, i32)]) -> Option<usize> {
    candidates.iter().enumerate().min_by_key(|(_, (rank, interactive, left))| (*rank, !*interactive, *left)).map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_rank_prefers_exact_then_prefix_then_contains() {
        assert_eq!(match_rank("Smart Dock Status", "Smart Dock Status"), Some(0));
        assert_eq!(match_rank("Smart Dock Status · 2m", "Smart Dock Status"), Some(1));
        assert_eq!(match_rank("Pinned · Smart Dock Status", "Smart Dock Status"), Some(2));
        assert_eq!(match_rank("Other chat", "Smart Dock Status"), None);
    }

    #[test]
    fn in_sidebar_keeps_left_column_and_rejects_chat_canvas() {
        let win = RECT { left: 100, top: 50, right: 1700, bottom: 1050 };
        let sidebar_item = RECT { left: 116, top: 200, right: 360, bottom: 236 };
        let canvas_item = RECT { left: 900, top: 200, right: 1500, bottom: 236 };
        let zero = RECT { left: 120, top: 200, right: 120, bottom: 200 };
        assert!(in_sidebar(sidebar_item, win));
        assert!(!in_sidebar(canvas_item, win));
        assert!(!in_sidebar(zero, win));
    }

    #[test]
    fn pick_best_prefers_interactive_exact_sidebar_match() {
        let candidates = [(1, true, 120), (0, false, 120), (0, true, 120)];
        assert_eq!(pick_best(&candidates), Some(2));
    }
}
