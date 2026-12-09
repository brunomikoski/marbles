use std::mem::size_of;

use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eCapture, eConsole, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{
    PowerEnumerate, PowerGetActiveScheme, PowerReadACValue, PowerSetActiveScheme, SetThreadExecutionState, ACCESS_SCHEME, ES_CONTINUOUS,
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, EXECUTION_STATE,
};

pub const HIGH: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;
pub const BALANCED: u128 = 0x381b4222_f694_41f0_9685_ff5bb260df2e;
const NO_SUBGROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
const PERSONALITY: GUID = GUID::from_u128(0x245d8541_3943_4422_b025_13a784f679b7);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Plan {
    pub id: u128,
    pub fast: bool,
}

// Windows ties this request to the calling thread, so it must come from the dock's main thread, which lives as long as the dock.
pub fn hold(awake: bool, screen: bool) {
    unsafe { SetThreadExecutionState(flags(awake, screen)) };
}

fn flags(awake: bool, screen: bool) -> EXECUTION_STATE {
    let mut flags = ES_CONTINUOUS;
    if awake || screen {
        flags |= ES_SYSTEM_REQUIRED;
    }
    if screen {
        flags |= ES_DISPLAY_REQUIRED;
    }
    flags
}

pub fn plans() -> Vec<Plan> {
    let mut plans = Vec::new();
    for index in 0.. {
        let mut id = GUID::zeroed();
        let mut size = size_of::<GUID>() as u32;
        let status = unsafe { PowerEnumerate(None, None, None, ACCESS_SCHEME, index, Some(&mut id as *mut GUID as *mut u8), &mut size) };
        if status != ERROR_SUCCESS {
            break;
        }
        plans.push(Plan { id: id.to_u128(), fast: personality(&id) == Some(HIGH) });
    }
    plans
}

fn personality(scheme: &GUID) -> Option<u128> {
    let mut value = GUID::zeroed();
    let mut size = size_of::<GUID>() as u32;
    let status = unsafe {
        PowerReadACValue(
            None,
            Some(scheme),
            Some(&NO_SUBGROUP),
            Some(&PERSONALITY),
            None,
            Some(&mut value as *mut GUID as *mut u8),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then(|| value.to_u128())
}

pub fn active() -> Option<u128> {
    let mut out: *mut GUID = std::ptr::null_mut();
    if unsafe { PowerGetActiveScheme(None, &mut out) } != ERROR_SUCCESS {
        return None;
    }
    if out.is_null() {
        return None;
    }
    let id = unsafe { *out }.to_u128();
    unsafe { LocalFree(Some(HLOCAL(out.cast()))) };
    Some(id)
}

pub fn switch(id: u128) -> bool {
    let guid = GUID::from_u128(id);
    unsafe { PowerSetActiveScheme(None, Some(&guid)) == ERROR_SUCCESS }
}

pub fn fast(plans: &[Plan], active: Option<u128>) -> Option<bool> {
    if !plans.iter().any(|plan| plan.fast) {
        return None;
    }
    Some(plans.iter().any(|plan| plan.fast && Some(plan.id) == active))
}

pub fn pick(on: bool, plans: &[Plan], back: Option<u128>) -> Option<u128> {
    let fits: Vec<u128> = plans.iter().filter(|plan| plan.fast == on).map(|plan| plan.id).collect();
    let preferred = match on {
        true => HIGH,
        false => BALANCED,
    };
    [back, Some(preferred)].into_iter().flatten().find(|id| fits.contains(id)).or_else(|| fits.first().copied())
}

pub fn microphone() -> Option<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

pub fn muted(mic: &IAudioEndpointVolume) -> Option<bool> {
    unsafe { mic.GetMute() }.ok().map(|on| on.as_bool())
}

pub fn mute(mic: &IAudioEndpointVolume, on: bool) -> bool {
    unsafe { mic.SetMute(on, std::ptr::null()) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ULTIMATE_COPY: u128 = 0x473b847f_5d7b_40ab_bcde_a693426366ae;
    const SAVER: u128 = 0xa1841308_3541_4fab_bc81_f71556f20b4a;

    fn installed() -> Vec<Plan> {
        vec![
            Plan { id: BALANCED, fast: false },
            Plan { id: ULTIMATE_COPY, fast: true },
            Plan { id: HIGH, fast: true },
            Plan { id: SAVER, fast: false },
        ]
    }

    #[test]
    fn keeping_the_screen_on_also_keeps_the_pc_awake() {
        assert_eq!(flags(false, false), ES_CONTINUOUS);
        assert_eq!(flags(true, false), ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        assert_eq!(flags(false, true), ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
        assert_eq!(flags(true, true), flags(false, true));
    }

    #[test]
    fn a_copied_performance_plan_counts_as_high_performance() {
        assert_eq!(fast(&installed(), Some(ULTIMATE_COPY)), Some(true));
        assert_eq!(fast(&installed(), Some(BALANCED)), Some(false));
        assert_eq!(fast(&installed(), None), Some(false));
        let laptop = [Plan { id: BALANCED, fast: false }];
        assert_eq!(fast(&laptop, Some(BALANCED)), None, "no performance plan: nothing to switch to");
    }

    #[test]
    fn switching_returns_to_the_plan_it_left() {
        let plans = installed();
        assert_eq!(pick(true, &plans, None), Some(HIGH));
        assert_eq!(pick(true, &plans, Some(ULTIMATE_COPY)), Some(ULTIMATE_COPY));
        assert_eq!(pick(false, &plans, None), Some(BALANCED));
        assert_eq!(pick(false, &plans, Some(SAVER)), Some(SAVER));
        assert_eq!(pick(false, &plans, Some(HIGH)), Some(BALANCED), "a remembered plan of the wrong kind is ignored");
        assert_eq!(pick(true, &plans, Some(0xdead)), Some(HIGH), "a deleted plan falls back to the standard one");
        let copies = [Plan { id: SAVER, fast: false }, Plan { id: ULTIMATE_COPY, fast: true }];
        assert_eq!(pick(true, &copies, None), Some(ULTIMATE_COPY));
        assert_eq!(pick(false, &copies, None), Some(SAVER));
        assert_eq!(pick(true, &[Plan { id: BALANCED, fast: false }], None), None);
    }
}
