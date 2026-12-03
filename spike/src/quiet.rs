use std::ffi::c_void;
use std::ptr::null;

use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUERY_USER_NOTIFICATION_STATE, QUNS_APP, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE,
    QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::UI::Shell::FocusSessionManager;

// Undocumented WNF state the shell publishes for Focus Assist / Do Not Disturb: 0 off, 1 priority only, 2 alarms only.
const QUIET_HOURS_PROFILE: u64 = 0x0D83_063E_A3BF_1C75;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryWnfStateData(
        name: *const u64,
        type_id: *const c_void,
        scope: *const c_void,
        stamp: *mut u32,
        buffer: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

#[derive(Debug)]
pub struct Quiet {
    pub notify: Option<QUERY_USER_NOTIFICATION_STATE>,
    pub focus: Option<bool>,
    pub profile: Option<u32>,
}

impl Quiet {
    pub fn read() -> Quiet {
        Quiet { notify: unsafe { SHQueryUserNotificationState() }.ok(), focus: focus(), profile: profile() }
    }

    pub fn quiet(&self) -> bool {
        if self.focus == Some(true) {
            return true;
        }
        if self.profile.is_some_and(|p| p != 0) {
            return true;
        }
        matches!(
            self.notify,
            Some(QUNS_NOT_PRESENT | QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE | QUNS_QUIET_TIME | QUNS_APP)
        )
    }
}

pub fn fullscreen() -> bool {
    matches!(unsafe { SHQueryUserNotificationState() }, Ok(QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN))
}

fn focus() -> Option<bool> {
    if !FocusSessionManager::IsSupported().ok()? {
        return None;
    }
    FocusSessionManager::GetDefault().ok()?.IsFocusActive().ok()
}

fn profile() -> Option<u32> {
    let mut stamp = 0u32;
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status =
        unsafe { NtQueryWnfStateData(&QUIET_HOURS_PROFILE, null(), null(), &mut stamp, (&mut value as *mut u32).cast(), &mut size) };
    if status != 0 {
        return None;
    }
    Some(value)
}
