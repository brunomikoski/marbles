use std::ffi::c_void;
use std::time::Instant;

use windows::core::Result;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    GetCurrentProcess, ProcessMemoryPriority, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS,
    MEMORY_PRIORITY_INFORMATION, MEMORY_PRIORITY_LOW, MEMORY_PRIORITY_NORMAL, NORMAL_PRIORITY_CLASS,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, PostMessageW,
    SetTimer, WM_APP,
};

use crate::card::clip;
use crate::presence::{self, Exit};
use crate::refresh::REFRESH_TIMER;
use crate::status::{Note, Section};
use crate::{process, quiet, App, FETCH_TIMER, TOP_RISE_MS, TOP_TIMER, WAKE_TIMER};

pub const SENSE_TIMER: usize = 32;
pub const GAME_MSG: u32 = WM_APP + 8;
const SENSE_AGAIN_MS: u32 = 1000;
const NAME_LIMIT: usize = 32;
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];
const SHELL_HOSTS: [&str; 5] =
    ["explorer.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "searchhost.exe", "shellhost.exe"];

fn shell_window(image: &str) -> bool {
    SHELL_HOSTS.iter().any(|host| image.eq_ignore_ascii_case(host))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rest {
    Fullscreen,
    Locked,
    Economy,
}

impl Rest {
    pub fn word(self) -> &'static str {
        match self {
            Rest::Fullscreen => "fullscreen",
            Rest::Locked => "locked",
            Rest::Economy => "economy",
        }
    }

    fn seen(self) -> bool {
        match self {
            Rest::Economy => true,
            Rest::Fullscreen | Rest::Locked => false,
        }
    }

    fn dims(self) -> bool {
        match self {
            Rest::Fullscreen | Rest::Economy => true,
            Rest::Locked => false,
        }
    }
}

pub fn reason(fullscreen: bool, locked: bool, behind: bool) -> Option<Rest> {
    if fullscreen {
        return Some(Rest::Fullscreen);
    }
    if locked {
        return Some(Rest::Locked);
    }
    if behind {
        return Some(Rest::Economy);
    }
    None
}

fn heavy(rest: Option<Rest>) -> bool {
    rest.is_some_and(|rest| !rest.seen())
}

pub fn lit(rest: Option<Rest>, games: bool) -> bool {
    games && rest.is_some_and(Rest::dims)
}

pub fn sampling(rest: Option<Rest>, shown: bool, games: bool) -> bool {
    match rest {
        None => shown,
        Some(_) => lit(rest, games),
    }
}

pub struct Game {
    hwnd: HWND,
    name: String,
    _exit: Exit,
}

impl Game {
    fn new(owner: HWND, hwnd: HWND) -> Option<Game> {
        if hwnd.is_invalid() {
            return None;
        }
        if desktop(hwnd) {
            return None;
        }
        if !covers(hwnd) {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if process::image(pid).is_some_and(|image| crate::capture_overlay(&image) || shell_window(&image)) {
            return None;
        }
        let exit = presence::on_exit(owner, pid, Some(ended))?;
        Some(Game { hwnd, name: name(hwnd, pid), _exit: exit })
    }

    fn over(&self, screen: &RECT) -> bool {
        let mut window = RECT::default();
        if unsafe { GetWindowRect(self.hwnd, &mut window) }.is_err() {
            return false;
        }
        fills(&window, screen)
    }

    fn behind(&self) -> bool {
        if !unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            return false;
        }
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            return true;
        }
        covers(self.hwnd)
    }
}

fn desktop(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) } as usize;
    let class = String::from_utf16_lossy(&buffer[..length]);
    DESKTOP.contains(&class.as_str())
}

fn covers(hwnd: HWND) -> bool {
    let mut window = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut window) }.is_err() {
        return false;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool() {
        return false;
    }
    fills(&window, &info.rcMonitor)
}

pub fn fills(window: &RECT, screen: &RECT) -> bool {
    if window.left > screen.left {
        return false;
    }
    if window.top > screen.top {
        return false;
    }
    if window.right < screen.right {
        return false;
    }
    window.bottom >= screen.bottom
}

fn name(hwnd: HWND, pid: u32) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) } as usize;
    let title = String::from_utf16_lossy(&buffer[..length]);
    if !title.trim().is_empty() {
        return clip(&title, NAME_LIMIT);
    }
    let image = process::image(pid).unwrap_or_default();
    let image = image.trim_end_matches(".exe");
    if image.is_empty() {
        return "a fullscreen app".into();
    }
    clip(image, NAME_LIMIT)
}

unsafe extern "system" fn ended(context: *mut c_void, _: bool) {
    let _ = PostMessageW(Some(HWND(context)), GAME_MSG, WPARAM(0), LPARAM(0));
}

pub fn economy_note(game: &str) -> Section {
    Section::Notes(vec![
        Note { key: String::new(), text: "Economy mode".into(), heading: true },
        Note {
            key: String::new(),
            text: format!("Updates are paused while {game} runs. Right-click and pick Refresh now to update."),
            heading: false,
        },
    ])
}

pub fn eco(process: HANDLE, on: bool) -> Result<()> {
    let mut mask = 0;
    if on {
        mask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    }
    let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: mask };
    let size = size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32;
    unsafe { SetProcessInformation(process, ProcessPowerThrottling, (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(), size) }
}

fn lighten(on: bool) {
    let process = unsafe { GetCurrentProcess() };
    let mut memory = MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY_NORMAL };
    let mut class = NORMAL_PRIORITY_CLASS;
    if on {
        memory.MemoryPriority = MEMORY_PRIORITY_LOW;
        class = BELOW_NORMAL_PRIORITY_CLASS;
    }
    let size = size_of::<MEMORY_PRIORITY_INFORMATION>() as u32;
    let results = [
        ("efficiency mode", eco(process, on)),
        ("memory priority", unsafe {
            SetProcessInformation(process, ProcessMemoryPriority, (&memory as *const MEMORY_PRIORITY_INFORMATION).cast(), size)
        }),
        ("priority", unsafe { SetPriorityClass(process, class) }),
    ];
    for (what, result) in results {
        if let Err(e) = result {
            note!("rest: {what} not set: {e}");
        }
    }
}

impl App {
    pub(crate) fn sense(&mut self, again: bool) -> Result<()> {
        let busy = quiet::fullscreen() && !crate::front_image().is_some_and(|front| crate::capture_overlay(&front));
        if busy != self.busy_screen {
            note!("the shell says a fullscreen app runs: {busy} ({})", crate::front_image().unwrap_or_default());
            self.busy_screen = busy;
        }
        if again && busy {
            unsafe { SetTimer(Some(self.hwnd), SENSE_TIMER, SENSE_AGAIN_MS, None) };
        }
        self.track();
        self.settle()
    }

    fn track(&mut self) {
        if self.fullscreen() {
            let front = unsafe { GetForegroundWindow() };
            if self.game.as_ref().is_some_and(|game| game.hwnd == front) {
                return;
            }
            let Some(game) = Game::new(self.hwnd, front) else {
                return;
            };
            note!("playing: {}", game.name);
            self.game = Some(game);
            return;
        }
        let Some(game) = &self.game else {
            return;
        };
        if game.behind() {
            return;
        }
        note!("{} no longer runs fullscreen", game.name);
        self.game = None;
    }

    pub(crate) fn covered(&self, rail: usize) -> bool {
        if self.rest != Some(Rest::Fullscreen) {
            return false;
        }
        let Some(game) = &self.game else {
            return false;
        };
        game.over(&self.rails[rail].bar.monitor)
    }

    pub(crate) fn game_name(&self) -> Option<&str> {
        if self.rest != Some(Rest::Economy) {
            return None;
        }
        self.game.as_ref().map(|game| game.name.as_str())
    }

    pub(crate) fn catch_up(&mut self) -> Result<std::result::Result<(), String>> {
        let Some(game) = self.game_name() else {
            return Ok(Err("Marbles is not in economy mode: it updates by itself.".into()));
        };
        note!("refresh now while {game} runs");
        let now = Instant::now();
        self.fetcher.schedule.woke(now);
        if let Some(lane) = self.lanes.get(self.focus) {
            for id in &lane.ids {
                self.refreshers.poke(id, now);
            }
        }
        let shown: Vec<usize> = (0..self.lanes.len()).flat_map(|lane| self.members(lane)).collect();
        self.fetch(&shown, now);
        if crate::group::of(&self.layout, "hardware").is_some() {
            if let Some(remote) = &self.hardware {
                remote.sample_once();
            }
        }
        self.stop(FETCH_TIMER);
        self.catching = true;
        Ok(Ok(()))
    }

    pub(crate) fn lock(&mut self, on: bool) -> Result<()> {
        note!("session locked: {on}");
        self.locked = on;
        self.settle()
    }

    pub(crate) fn settle(&mut self) -> Result<()> {
        let rest = reason(self.fullscreen(), self.locked, self.game.is_some());
        if rest == self.rest {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.rest, rest);
        self.catching = false;
        for rail in &mut self.rails {
            rail.stage.sleep(rest.is_some_and(Rest::dims), rest != Some(Rest::Fullscreen));
        }
        let lit: Vec<usize> = (0..self.lanes.len()).filter(|&lane| self.lit(lane)).collect();
        for at in lit {
            let lane = &self.lanes[at];
            self.rails[lane.rail].stage.rouse(lane.key(), true);
        }
        if heavy(rest) != heavy(was) {
            lighten(heavy(rest));
        }
        self.sync_hardware();
        for rail in 0..self.rails.len() {
            if let Err(e) = self.follow(rail) {
                note!("rest: taskbar {rail} not followed: {e}");
            }
        }
        let Some(why) = rest else {
            note!("awake after resting ({})", was.map_or("", Rest::word));
            return self.wake_up();
        };
        note!("resting: {}", why.word());
        for timer in [WAKE_TIMER, FETCH_TIMER, REFRESH_TIMER] {
            self.stop(timer);
        }
        if why.seen() {
            self.check_top(TOP_RISE_MS);
        } else {
            self.stop(TOP_TIMER);
        }
        self.sync_rotation();
        self.sync_hardware();
        Ok(())
    }

    fn wake_up(&mut self) -> Result<()> {
        self.check_top(TOP_RISE_MS);
        if std::mem::take(&mut self.pass_due) {
            self.renew_pass()?;
        }
        self.resume_updates()?;
        self.refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_in_front_outranks_a_lock_and_a_lock_outranks_a_game_behind() {
        assert_eq!(reason(false, false, false), None);
        assert_eq!(reason(true, true, true), Some(Rest::Fullscreen));
        assert_eq!(reason(false, true, true), Some(Rest::Locked));
        assert_eq!(reason(false, false, true), Some(Rest::Economy));
    }

    #[test]
    fn only_economy_runs_at_full_speed_while_resting() {
        assert!(!heavy(None));
        assert!(!heavy(Some(Rest::Economy)));
        assert!(heavy(Some(Rest::Fullscreen)));
        assert!(heavy(Some(Rest::Locked)));
    }

    #[test]
    fn hardware_measures_through_a_game_only_when_asked_and_never_behind_a_lock() {
        assert!(sampling(None, true, false));
        assert!(!sampling(None, false, true), "a hidden dock with no game measures nothing");
        assert!(!sampling(Some(Rest::Fullscreen), true, false));
        assert!(!sampling(Some(Rest::Economy), true, false));
        assert!(sampling(Some(Rest::Fullscreen), false, true), "a game on the only screen still fills the History page");
        assert!(sampling(Some(Rest::Economy), true, true));
        assert!(!sampling(Some(Rest::Locked), true, true));
        assert!(!lit(None, true), "awake, nothing needs rousing");
    }

    #[test]
    fn a_window_fills_its_screen_only_when_it_reaches_every_edge() {
        let screen = RECT { left: 0, top: 0, right: 3840, bottom: 2160 };
        assert!(fills(&screen, &screen));
        assert!(fills(&RECT { left: -1, top: -1, right: 3841, bottom: 2161 }, &screen));
        let maximized = RECT { left: -8, top: -8, right: 3848, bottom: 2108 };
        assert!(!fills(&maximized, &screen), "a maximized window stops at the taskbar");
    }

    #[test]
    fn windows_shell_hosts_never_count_as_a_fullscreen_game() {
        assert!(shell_window("explorer.exe"));
        assert!(shell_window("StartMenuExperienceHost.exe"));
        assert!(shell_window("ShellExperienceHost.exe"));
        assert!(shell_window("SearchHost.exe"));
        assert!(!shell_window("dota2.exe"));
    }
}
