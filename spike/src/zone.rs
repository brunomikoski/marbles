use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::PCSTR;
use windows::Win32::Globalization::{
    ucal_clear, ucal_close, ucal_get, ucal_getCanonicalTimeZoneID, ucal_getMillis, ucal_getTimeZoneIDForWindowsID, ucal_open,
    ucal_setDateTime, ucal_setMillis, GetLocaleInfoEx, UCalendarDateFields, UErrorCode, LOCALE_IMEASURE, LOCALE_SSHORTTIME, UCAL_DATE,
    UCAL_DAY_OF_WEEK, UCAL_DST_OFFSET, UCAL_GREGORIAN, UCAL_HOUR_OF_DAY, UCAL_MINUTE, UCAL_MONTH, UCAL_SECOND, UCAL_YEAR, UCAL_ZONE_OFFSET,
    U_ZERO_ERROR,
};

const ID_CAPACITY: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wall {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub weekday: u32,
    pub offset: i64,
}

impl Wall {
    pub fn days(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }
}

struct Calendar(*mut *mut c_void);

impl Drop for Calendar {
    fn drop(&mut self) {
        unsafe { ucal_close(self.0) };
    }
}

impl Calendar {
    fn open(zone: Option<&str>) -> Option<Self> {
        let wide: Vec<u16> = zone.unwrap_or("").encode_utf16().collect();
        let (pointer, length) = match zone {
            Some(_) => (wide.as_ptr(), wide.len() as i32),
            None => (std::ptr::null(), 0),
        };
        let mut status = U_ZERO_ERROR;
        let calendar = unsafe { ucal_open(pointer, length, PCSTR(c"en_US".as_ptr().cast()), UCAL_GREGORIAN, &mut status) };
        if failed(status) || calendar.is_null() {
            return None;
        }
        Some(Self(calendar))
    }

    fn field(&self, field: UCalendarDateFields) -> Option<i32> {
        let mut status = U_ZERO_ERROR;
        let value = unsafe { ucal_get(self.0 as *const *const c_void, field, &mut status) };
        if failed(status) {
            return None;
        }
        Some(value)
    }

    fn wall(&self, utc: i64) -> Option<Wall> {
        let mut status = U_ZERO_ERROR;
        unsafe { ucal_setMillis(self.0, utc as f64 * 1000.0, &mut status) };
        if failed(status) {
            return None;
        }
        let offset = self.field(UCAL_ZONE_OFFSET)? as i64 + self.field(UCAL_DST_OFFSET)? as i64;
        Some(Wall {
            year: self.field(UCAL_YEAR)?,
            month: self.field(UCAL_MONTH)? as u32 + 1,
            day: self.field(UCAL_DATE)? as u32,
            hour: self.field(UCAL_HOUR_OF_DAY)? as u32,
            minute: self.field(UCAL_MINUTE)? as u32,
            second: self.field(UCAL_SECOND)? as u32,
            weekday: self.field(UCAL_DAY_OF_WEEK)? as u32 - 1,
            offset: offset / 1000,
        })
    }

    fn utc(&self, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Option<i64> {
        let mut status = U_ZERO_ERROR;
        unsafe {
            ucal_clear(self.0);
            ucal_setDateTime(self.0, year, month as i32 - 1, day as i32, hour as i32, minute as i32, second as i32, &mut status);
        }
        if failed(status) {
            return None;
        }
        let millis = unsafe { ucal_getMillis(self.0 as *const *const c_void, &mut status) };
        if failed(status) {
            return None;
        }
        Some((millis / 1000.0).floor() as i64)
    }
}

fn failed(status: UErrorCode) -> bool {
    status.0 > 0
}

#[derive(Default)]
struct Cache {
    local: Option<Calendar>,
    named: HashMap<String, Calendar>,
}

thread_local! {
    static CALENDARS: RefCell<Cache> = RefCell::new(Cache::default());
}

fn with_calendar<T>(zone: Option<&str>, f: impl FnOnce(&Calendar) -> Option<T>) -> Option<T> {
    CALENDARS.with(|cell| {
        let mut cache = cell.borrow_mut();
        match zone {
            None => {
                if cache.local.is_none() {
                    cache.local = Calendar::open(None);
                }
                f(cache.local.as_ref()?)
            }
            Some(name) => {
                if !cache.named.contains_key(name) {
                    let cal = Calendar::open(Some(name))?;
                    if cache.named.len() >= 64 {
                        cache.named.clear();
                    }
                    cache.named.insert(name.to_string(), cal);
                }
                f(cache.named.get(name)?)
            }
        }
    })
}

pub fn wall(zone: Option<&str>, utc: i64) -> Option<Wall> {
    with_calendar(zone, |cal| cal.wall(utc))
}

pub fn utc(zone: Option<&str>, year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Option<i64> {
    with_calendar(zone, |cal| cal.utc(year, month, day, hour, minute, second))
}

pub fn known(zone: &str) -> Option<String> {
    let wide: Vec<u16> = zone.encode_utf16().collect();
    let mut out = [0u16; ID_CAPACITY];
    let mut system = 0i8;
    let mut status = U_ZERO_ERROR;
    let length = unsafe {
        ucal_getCanonicalTimeZoneID(wide.as_ptr(), wide.len() as i32, out.as_mut_ptr(), out.len() as i32, &mut system, &mut status)
    };
    if failed(status) || system == 0 || length <= 0 {
        return None;
    }
    Some(zone.to_string())
}

pub fn from_windows(id: &str) -> Option<String> {
    let wide: Vec<u16> = id.encode_utf16().collect();
    let mut out = [0u16; ID_CAPACITY];
    let mut status = U_ZERO_ERROR;
    let length = unsafe {
        ucal_getTimeZoneIDForWindowsID(wide.as_ptr(), wide.len() as i32, PCSTR::null(), out.as_mut_ptr(), out.len() as i32, &mut status)
    };
    if failed(status) || length <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&out[..length as usize]))
}

pub fn hour24() -> bool {
    let mut buffer = [0u16; 80];
    let length = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_SSHORTTIME, Some(&mut buffer)) };
    if length <= 0 {
        return true;
    }
    String::from_utf16_lossy(&buffer[..length as usize - 1]).contains('H')
}

pub fn metric() -> bool {
    let mut buffer = [0u16; 8];
    let length = unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), LOCALE_IMEASURE, Some(&mut buffer)) };
    if length <= 1 {
        return true;
    }
    String::from_utf16_lossy(&buffer[..length as usize - 1]).trim() != "1"
}

pub fn instant(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut parts = date.splitn(3, '-').map(str::parse::<u32>);
    let (year, month, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let clock = time.get(..8)?;
    let mut fields = clock.splitn(3, ':').map(str::parse::<i64>);
    let (hour, minute, second) = (fields.next()?.ok()?, fields.next()?.ok()?, fields.next()?.ok()?);
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..61).contains(&second) {
        return None;
    }
    let rest = time[8..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match rest {
        "" | "Z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (hours, minutes) = rest[1..].split_once(':')?;
            sign * (hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60)
        }
    };
    Some(days_from_civil(year as i32, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as i32;
    (year, month, day)
}

pub fn weekday(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_days_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 12, 1), 20_788);
        assert_eq!(civil_from_days(20_788), (2026, 12, 1));
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(weekday(days_from_civil(2026, 12, 1)), 2);
    }

    #[test]
    fn zones_follow_summer_time() {
        let winter = utc(Some("Europe/London"), 2026, 1, 15, 9, 0, 0).unwrap();
        let summer = utc(Some("Europe/London"), 2026, 7, 15, 9, 0, 0).unwrap();
        assert_eq!(winter % 86_400, 9 * 3600);
        assert_eq!(summer % 86_400, 8 * 3600);
        let wall = wall(Some("Asia/Tokyo"), winter).unwrap();
        assert_eq!((wall.hour, wall.minute, wall.offset), (18, 0, 9 * 3600));
    }

    #[test]
    fn unknown_zones_are_refused() {
        assert!(known("Europe/Lisbon").is_some());
        assert!(known("Mars/Olympus").is_none());
        assert_eq!(from_windows("W. Europe Standard Time").as_deref(), Some("Europe/Berlin"));
        let _ = metric();
    }
}
