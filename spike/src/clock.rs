use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const FILETIME_EPOCH_OFFSET: u64 = 11_644_473_600;
const SAME_DAY_SECS: u64 = 20 * 3600;

pub fn epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn stamp() -> String {
    let now = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    )
}

pub fn local_time(at: u64) -> String {
    let Some(local) = to_local(at) else {
        return String::new();
    };
    let time = format!("{:02}:{:02}", local.wHour, local.wMinute);
    if at.saturating_sub(epoch()) < SAME_DAY_SECS {
        return time;
    }
    format!("{} {time}", DAYS[local.wDayOfWeek as usize % 7])
}

fn to_local(at: u64) -> Option<SYSTEMTIME> {
    let ticks = (at + FILETIME_EPOCH_OFFSET) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(local)
}
