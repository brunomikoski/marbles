use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, RegisterWaitForSingleObject, UnregisterWait, INFINITE, PROCESS_SYNCHRONIZE, WAITORTIMERCALLBACK, WT_EXECUTEONLYONCE,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use crate::process;

pub const PRESENCE_MSG: u32 = WM_APP + 5;

struct Watch {
    pid: u32,
    name: String,
    _exit: Exit,
}

pub struct Exit {
    process: HANDLE,
    wait: HANDLE,
}

impl Drop for Exit {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterWait(self.wait);
            let _ = CloseHandle(self.process);
        }
    }
}

pub fn on_exit(hwnd: HWND, pid: u32, callback: WAITORTIMERCALLBACK) -> Option<Exit> {
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok()?;
    let mut wait = HANDLE::default();
    let context = hwnd.0 as *const c_void;
    let registered = unsafe { RegisterWaitForSingleObject(&mut wait, process, callback, Some(context), INFINITE, WT_EXECUTEONLYONCE) };
    if registered.is_err() {
        unsafe {
            let _ = CloseHandle(process);
        }
        return None;
    }
    Some(Exit { process, wait })
}

pub struct Presence {
    hwnd: HWND,
    names: Vec<String>,
    watches: Vec<Watch>,
    sessions: Vec<(u32, Exit)>,
}

impl Presence {
    pub fn new(hwnd: HWND, names: Vec<String>) -> Self {
        let mut presence = Self { hwnd, names, watches: Vec::new(), sessions: Vec::new() };
        presence.scan();
        presence
    }

    pub fn running(&self, name: &str) -> bool {
        self.watches.iter().any(|watch| watch.name == name)
    }

    pub fn names(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for watch in &self.watches {
            if !out.contains(&watch.name.as_str()) {
                out.push(&watch.name);
            }
        }
        out
    }

    pub fn follow(&mut self, names: Vec<String>) {
        if names == self.names {
            return;
        }
        self.names = names;
        self.scan();
    }

    pub fn scan(&mut self) {
        if self.names.is_empty() {
            self.watches.clear();
            return;
        }
        let found = process::named(&self.names);
        self.watches.retain(|watch| found.iter().any(|(pid, _)| *pid == watch.pid));
        for (pid, name) in found {
            if self.watches.iter().any(|watch| watch.pid == pid) {
                continue;
            }
            self.watch(pid, name);
        }
    }

    pub fn track(&mut self, pids: Vec<u32>) {
        self.sessions.retain(|(pid, _)| pids.contains(pid));
        for pid in pids {
            if self.sessions.iter().any(|(watched, _)| *watched == pid) {
                continue;
            }
            let Some(exit) = on_exit(self.hwnd, pid, Some(exited)) else {
                continue;
            };
            self.sessions.push((pid, exit));
        }
    }

    pub fn seen(&mut self, pid: u32) -> bool {
        if self.watches.iter().any(|watch| watch.pid == pid) {
            return false;
        }
        let Some(name) = process::image(pid) else {
            return false;
        };
        if !self.names.contains(&name) {
            return false;
        }
        let fresh = !self.running(&name);
        self.watch(pid, name);
        fresh
    }

    fn watch(&mut self, pid: u32, name: String) {
        let Some(exit) = on_exit(self.hwnd, pid, Some(exited)) else {
            return;
        };
        self.watches.push(Watch { pid, name, _exit: exit });
    }
}

unsafe extern "system" fn exited(context: *mut c_void, _: bool) {
    let _ = PostMessageW(Some(HWND(context)), PRESENCE_MSG, WPARAM(0), LPARAM(0));
}

pub fn visible(apps: &[&str], running: impl Fn(&str) -> bool, pinned: bool, busy: bool, away: bool) -> bool {
    if pinned {
        return true;
    }
    if busy {
        return true;
    }
    if away {
        return false;
    }
    if apps.is_empty() {
        return true;
    }
    apps.iter().any(|app| running(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_island_shows_while_its_app_runs_or_it_is_pinned_or_busy() {
        let off = |_: &str| false;
        let on = |name: &str| name == "claude.exe";
        assert!(visible(&[], off, false, false, false), "a widget has no app and always shows");
        assert!(!visible(&["claude.exe"], off, false, false, false));
        assert!(visible(&["claude.exe"], on, false, false, false));
        assert!(visible(&["claude.exe"], off, true, false, false));
        assert!(visible(&["claude.exe"], off, false, true, false), "a running session keeps it");
    }

    #[test]
    fn an_island_whose_show_for_has_passed_rests_until_its_next_update() {
        let on = |_: &str| true;
        assert!(!visible(&[], on, false, false, true));
        assert!(!visible(&["blender.exe"], on, false, false, true), "a running app does not hold it past its show_for");
        assert!(visible(&[], on, true, false, true), "the user kept it on the dock");
        assert!(visible(&[], on, false, true, true), "a running or waiting item keeps it");
    }
}
