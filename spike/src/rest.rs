use windows::core::Result;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    GetCurrentProcess, ProcessMemoryPriority, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS,
    MEMORY_PRIORITY_INFORMATION, MEMORY_PRIORITY_LOW, MEMORY_PRIORITY_NORMAL, NORMAL_PRIORITY_CLASS,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE,
};
use windows::Win32::UI::WindowsAndMessaging::SetTimer;

use crate::refresh::REFRESH_TIMER;
use crate::{quiet, App, FETCH_TIMER, TOP_FALLBACK_MS, TOP_TIMER, WAKE_TIMER};

pub const SENSE_TIMER: usize = 32;
const SENSE_AGAIN_MS: u32 = 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rest {
    Fullscreen,
    Locked,
}

impl Rest {
    pub fn word(self) -> &'static str {
        match self {
            Rest::Fullscreen => "fullscreen",
            Rest::Locked => "locked",
        }
    }
}

pub fn reason(fullscreen: bool, locked: bool) -> Option<Rest> {
    if fullscreen {
        return Some(Rest::Fullscreen);
    }
    if locked {
        return Some(Rest::Locked);
    }
    None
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
        self.settle()
    }

    pub(crate) fn lock(&mut self, on: bool) -> Result<()> {
        note!("session locked: {on}");
        self.locked = on;
        self.settle()
    }

    pub(crate) fn settle(&mut self) -> Result<()> {
        let rest = reason(self.fullscreen(), self.locked);
        if rest == self.rest {
            return Ok(());
        }
        let was = std::mem::replace(&mut self.rest, rest);
        let Some(why) = rest else {
            note!("awake after resting ({})", was.map_or("", Rest::word));
            lighten(false);
            return self.wake_up();
        };
        note!("resting: {}", why.word());
        if was.is_none() {
            lighten(true);
        }
        for timer in [WAKE_TIMER, FETCH_TIMER, REFRESH_TIMER, TOP_TIMER] {
            self.stop(timer);
        }
        self.sync_rotation();
        Ok(())
    }

    fn wake_up(&mut self) -> Result<()> {
        self.check_top(TOP_FALLBACK_MS);
        if std::mem::take(&mut self.pass_due) {
            self.renew_pass()?;
        }
        self.resume_updates()?;
        self.refresh()
    }
}
