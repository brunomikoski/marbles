use std::collections::HashMap;
use std::mem::size_of;

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, STILL_ACTIVE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    GW_OWNER, SW_RESTORE,
};

const ANCESTORS: usize = 8;
const HOSTS: [&str; 2] = ["conhost.exe", "openconsole.exe"];

struct Entry {
    parent: u32,
    name: String,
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
    let table = processes();
    let mut current = pid;
    for _ in 0..ANCESTORS {
        let mut owners = vec![current];
        owners.extend(table.iter().filter(|(_, e)| e.parent == current && HOSTS.contains(&e.name.as_str())).map(|(p, _)| *p));
        if let Some(window) = owners.into_iter().find_map(window_of) {
            raise(window);
            return true;
        }
        let Some(entry) = table.get(&current) else {
            return false;
        };
        current = entry.parent;
    }
    false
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
