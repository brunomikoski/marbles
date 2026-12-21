use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::NetworkManagement::IpHelper::{CancelMibChangeNotify2, NotifyNetworkConnectivityHintChange};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::Networking::WinSock::{
    NetworkConnectivityLevelHintConstrainedInternetAccess, NetworkConnectivityLevelHintInternetAccess, NL_NETWORK_CONNECTIVITY_HINT,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer, WM_APP};

use crate::{App, FETCH_TIMER};

pub const ONLINE_MSG: u32 = WM_APP + 9;
const FLOOR: Duration = Duration::from_secs(60);
const CEILING: Duration = Duration::from_secs(30 * 60);
const MAX_IN_FLIGHT: usize = 8;
const PER_HOST: usize = 2;
const BATCH_GAP: Duration = Duration::from_secs(2);
const BODY_LIMIT: usize = 32 << 20;
const CHUNK: usize = 64 << 10;
const TIMEOUT_MS: i32 = 15_000;
// WinHTTP's deflate decoder aborts with E_ABORT on servers such as Open-Meteo that prefer Content-Encoding: deflate, so ask only for gzip.
const DECOMPRESS_GZIP: u32 = 1;
const TIMER_LIMIT: u128 = 0x7FFF_FFFF;
const TIMER_SLACK: u32 = 20;
const GOOGLE_API: &str = "www.googleapis.com";

#[derive(Clone, PartialEq, Debug)]
pub struct Fetch {
    pub url: String,
    pub every: Duration,
}

pub struct Got {
    pub url: String,
    pub body: Option<String>,
    limited: bool,
}

struct Plan {
    every: Duration,
    next: Instant,
    failures: u32,
    flying: bool,
    wanted: bool,
}

#[derive(Default)]
pub struct Schedule {
    plans: HashMap<String, Plan>,
    resume: HashMap<String, Instant>,
}

impl Schedule {
    pub fn due(&mut self, wanted: &[Fetch], now: Instant) -> Vec<String> {
        for plan in self.plans.values_mut() {
            plan.wanted = false;
        }
        for fetch in wanted {
            let every = fetch.every.max(FLOOR);
            let fresh = Plan { every, next: now, failures: 0, flying: false, wanted: true };
            let plan = self.plans.entry(fetch.url.clone()).or_insert(fresh);
            plan.every = every;
            plan.wanted = true;
        }
        self.plans.retain(|_, plan| plan.wanted || plan.flying || now.saturating_duration_since(plan.next) <= CEILING);
        self.resume.retain(|_, until| *until > now);
        let mut active = self.plans.values().filter(|plan| plan.flying).count();
        let mut due = Vec::new();
        for fetch in wanted {
            if active >= MAX_IN_FLIGHT {
                break;
            }
            let url = &fetch.url;
            let plan = &self.plans[url];
            if plan.flying || plan.next > now {
                continue;
            }
            let server = host(url);
            if self.resume.contains_key(server) {
                continue;
            }
            let busy = self.busy(server);
            if busy >= PER_HOST {
                continue;
            }
            if busy + 1 == PER_HOST {
                self.resume.insert(server.to_owned(), now + BATCH_GAP);
            }
            self.plans.get_mut(url).unwrap().flying = true;
            active += 1;
            due.push(url.clone());
        }
        due
    }

    fn busy(&self, server: &str) -> usize {
        self.plans.iter().filter(|(url, plan)| plan.flying && host(url) == server).count()
    }

    fn rate_limited(&mut self, url: &str, now: Instant) {
        self.resume.insert(host(url).to_string(), now + FLOOR);
    }

    pub fn landed(&mut self, url: &str, ok: bool, now: Instant) {
        let Some(plan) = self.plans.get_mut(url) else {
            return;
        };
        plan.flying = false;
        if ok {
            plan.failures = 0;
            plan.next = now + plan.every;
            return;
        }
        plan.failures += 1;
        let backoff = plan.every.saturating_mul(1 << plan.failures.min(5)).min(CEILING);
        plan.next = now + backoff;
    }

    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let active: Vec<_> = self.plans.iter().filter(|(_, plan)| plan.flying).map(|(url, _)| host(url)).collect();
        if active.len() >= MAX_IN_FLIGHT {
            return None;
        }
        self.plans
            .iter()
            .filter(|(_, plan)| plan.wanted && !plan.flying)
            .filter_map(|(url, plan)| {
                let server = host(url);
                if active.iter().filter(|&&other| other == server).count() >= PER_HOST {
                    return None;
                }
                let next = self.resume.get(server).copied().unwrap_or(now).max(plan.next);
                Some(next.saturating_duration_since(now))
            })
            .min()
    }

    pub fn flying(&self, fetches: &[Fetch]) -> bool {
        fetches.iter().any(|fetch| self.plans.get(&fetch.url).is_some_and(|plan| plan.flying))
    }

    pub fn woke(&mut self, now: Instant) {
        for plan in self.plans.values_mut() {
            plan.failures = 0;
            plan.next = now;
        }
    }

    pub fn back_online(&mut self, now: Instant) -> bool {
        let mut retried = false;
        for plan in self.plans.values_mut().filter(|plan| plan.failures > 0) {
            plan.failures = 0;
            plan.next = now;
            retried = true;
        }
        retried
    }

    pub fn retry(&mut self, fetches: &[Fetch], now: Instant) {
        for fetch in fetches {
            let Some(plan) = self.plans.get_mut(&fetch.url) else {
                continue;
            };
            if !plan.flying {
                plan.failures = 0;
                plan.next = now;
            }
        }
    }

    pub fn retry_added(&mut self, before: &[Fetch], after: &[Fetch], now: Instant) {
        let added: Vec<Fetch> = after.iter().filter(|f| !before.iter().any(|b| b.url == f.url)).cloned().collect();
        self.retry(&added, now);
    }
}

struct Online(HANDLE);

impl Online {
    fn watch(hwnd: HWND) -> Option<Online> {
        let mut handle = HANDLE::default();
        let context = hwnd.0 as *const c_void;
        if let Err(e) = unsafe { NotifyNetworkConnectivityHintChange(Some(connectivity), Some(context), false, &mut handle) }.ok() {
            note!("fetch: network changes not followed: {e}");
            return None;
        }
        Some(Online(handle))
    }
}

impl Drop for Online {
    fn drop(&mut self) {
        unsafe {
            let _ = CancelMibChangeNotify2(self.0);
        }
    }
}

unsafe extern "system" fn connectivity(context: *const c_void, hint: NL_NETWORK_CONNECTIVITY_HINT) {
    let level = hint.ConnectivityLevel;
    let online = level == NetworkConnectivityLevelHintInternetAccess || level == NetworkConnectivityLevelHintConstrainedInternetAccess;
    let _ = PostMessageW(Some(HWND(context as _)), ONLINE_MSG, WPARAM(online as usize), LPARAM(0));
}

pub struct Fetcher {
    pub schedule: Schedule,
    sender: Sender<Got>,
    receiver: Receiver<Got>,
    window: isize,
    message: u32,
    _online: Option<Online>,
}

impl Fetcher {
    pub fn new(hwnd: HWND, message: u32) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { schedule: Schedule::default(), sender, receiver, window: hwnd.0 as isize, message, _online: Online::watch(hwnd) }
    }

    pub fn start(&self, url: String) {
        let sender = self.sender.clone();
        let window = self.window;
        let message = self.message;
        std::thread::spawn(move || {
            let got = get(url);
            if sender.send(got).is_ok() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
                }
            }
        });
    }

    pub fn arrived(&self) -> Vec<Got> {
        self.receiver.try_iter().collect()
    }
}

impl App {
    pub(crate) fn fetch(&mut self, members: &[usize], now: Instant) {
        let wanted: Vec<Fetch> = members.iter().flat_map(|&index| self.sources[index].fetches()).collect();
        for url in self.fetcher.schedule.due(&wanted, now) {
            self.fetcher.start(url);
        }
        let Some(after) = self.fetcher.schedule.wait(now) else {
            self.stop(FETCH_TIMER);
            return;
        };
        let delay = after.as_millis().min(TIMER_LIMIT) as u32 + TIMER_SLACK;
        unsafe { SetTimer(Some(self.hwnd), FETCH_TIMER, delay, None) };
    }

    pub(crate) fn woke(&mut self) -> windows::core::Result<()> {
        note!("woke from sleep: fetching and running scripts now");
        let now = Instant::now();
        self.fetcher.schedule.woke(now);
        self.refreshers.woke(now);
        self.refresh()
    }

    pub(crate) fn back_online(&mut self) -> windows::core::Result<()> {
        let now = Instant::now();
        let fetches = self.fetcher.schedule.back_online(now);
        let scripts = self.refreshers.back_online(now);
        if !fetches && !scripts {
            return Ok(());
        }
        note!("back online: trying again what failed");
        self.refresh()
    }

    pub(crate) fn landed(&mut self) -> windows::core::Result<()> {
        let now = Instant::now();
        for got in self.fetcher.arrived() {
            self.fetcher.schedule.landed(&got.url, got.body.is_some(), now);
            if got.limited {
                self.fetcher.schedule.rate_limited(&got.url, now);
            }
            for source in &mut self.sources {
                let before = source.fetches();
                if before.iter().any(|fetch| fetch.url == got.url) {
                    source.fetched(&got.url, got.body.as_deref(), now);
                    let after = source.fetches();
                    self.fetcher.schedule.retry_added(&before, &after, now);
                }
            }
        }
        self.refresh()
    }
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#']).next().unwrap_or("")
}

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if self.0.is_null() {
            return;
        }
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

struct Session(*mut c_void);

unsafe impl Send for Session {}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> Result<*mut c_void, String> {
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(session) = guard.as_ref() {
        return Ok(session.0);
    }
    let handle = unsafe { WinHttpOpen(w!("SmartDock/0.1"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
    if handle.is_null() {
        return Err("no session".into());
    }
    unsafe {
        let _ = WinHttpSetTimeouts(handle, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let _ = WinHttpSetOption(Some(handle), WINHTTP_OPTION_DECOMPRESSION, Some(&DECOMPRESS_GZIP.to_ne_bytes()));
    }
    *guard = Some(Session(handle));
    Ok(handle)
}

pub fn google(url: &str) -> bool {
    host(url) == GOOGLE_API
}

fn test_feed(url: &str) -> Option<Result<(u32, String), String>> {
    std::env::var_os("SMART_DOCK_PORT")?;
    if url.starts_with("http://127.0.0.1:") {
        return None;
    }
    let data = std::env::var("SMART_DOCK_TEST_FEEDS").ok()?;
    let feeds = serde_json::from_str::<serde_json::Value>(&data).unwrap_or_default();
    let matched = feeds.as_object().and_then(|map| map.iter().find(|(prefix, _)| url.starts_with(prefix.as_str())));
    Some(matched.map(|(_, body)| (200, body.to_string())).ok_or_else(|| "no local test data".into()))
}

fn get(url: String) -> Got {
    let started = Instant::now();
    let response = test_feed(&url).unwrap_or_else(|| authorized(&url));
    let limited = matches!(response, Ok((429, _)));
    let result = response.and_then(ok);
    match &result {
        Ok(body) => note!("fetched {} ({} KB, {} ms)", host(&url), body.len() / 1024, started.elapsed().as_millis()),
        Err(reason) => note!("fetch {} failed: {reason}", host(&url)),
    }
    Got { url, body: result.ok(), limited }
}

fn authorized(url: &str) -> Result<(u32, String), String> {
    if !google(url) {
        return call("GET", url, &[], b"");
    }
    let (url, account) = url.split_once('#').ok_or("no Google account named")?;
    let token = crate::google::bearer(account).ok_or("this Google account is not connected")?;
    let bearer = format!("Bearer {token}");
    let reply = call("GET", url, &[("Authorization", &bearer)], b"")?;
    if reply.0 == 401 {
        crate::google::expire(account);
    }
    Ok(reply)
}

fn ok((code, body): (u32, String)) -> Result<String, String> {
    if code != 200 {
        return Err(format!("HTTP {code}"));
    }
    Ok(body)
}

pub fn call(method: &str, url: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<(u32, String), String> {
    let wide: Vec<u16> = url.encode_utf16().collect();
    let mut parts = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        ..Default::default()
    };
    unsafe { WinHttpCrackUrl(&wide, 0, &mut parts) }.map_err(|e| format!("bad link: {e}"))?;
    let host: Vec<u16> =
        unsafe { std::slice::from_raw_parts(parts.lpszHostName.0, parts.dwHostNameLength as usize) }.iter().copied().chain([0]).collect();
    let path_length = (parts.dwUrlPathLength + parts.dwExtraInfoLength) as usize;
    let mut path: Vec<u16> = Vec::new();
    if !parts.lpszUrlPath.is_null() {
        path = unsafe { std::slice::from_raw_parts(parts.lpszUrlPath.0, path_length) }.to_vec();
    }
    if path.is_empty() {
        path.push(b'/' as u16);
    }
    path.push(0);
    let secure = url.starts_with("https://");
    let session = session()?;
    unsafe {
        let connect = Handle(WinHttpConnect(session, PCWSTR(host.as_ptr()), parts.nPort, 0));
        if connect.0.is_null() {
            return Err("no connection".into());
        }
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let verb: Vec<u16> = method.encode_utf16().chain([0]).collect();
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        ));
        if request.0.is_null() {
            return Err("no request".into());
        }
        let lines: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let lines: Vec<u16> = lines.encode_utf16().collect();
        let extra = (!lines.is_empty()).then_some(lines.as_slice());
        let optional = (!body.is_empty()).then_some(body.as_ptr().cast());
        let size = body.len() as u32;
        WinHttpSendRequest(request.0, extra, optional, size, size, 0).map_err(|e| format!("send: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("receive: {e}"))?;
        let mut code = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut code as *mut u32).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("status: {e}"))?;
        let mut body = Vec::new();
        let mut chunk = vec![0u8; CHUNK];
        loop {
            let mut read = 0u32;
            WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read).map_err(|e| format!("read: {e}"))?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > BODY_LIMIT {
                return Err("too large".into());
            }
        }
        let text = String::from_utf8(body).map_err(|_| "not text".to_string())?;
        Ok((code, text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fetch(url: &str, secs: u64) -> Fetch {
        Fetch { url: url.into(), every: Duration::from_secs(secs) }
    }

    #[test]
    fn a_new_fetch_is_due_at_once_and_only_once() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        assert_eq!(schedule.due(&[fetch("https://a", 60)], now), ["https://a"]);
        assert!(schedule.due(&[fetch("https://a", 60)], now).is_empty());
        schedule.landed("https://a", true, now);
        assert!(schedule.due(&[fetch("https://a", 60)], now + Duration::from_secs(59)).is_empty());
        assert_eq!(schedule.due(&[fetch("https://a", 60)], now + Duration::from_secs(60)), ["https://a"]);
    }

    #[test]
    fn fetches_are_never_faster_than_a_minute() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.due(&[fetch("https://a", 5)], now);
        schedule.landed("https://a", true, now);
        assert_eq!(schedule.wait(now), Some(Duration::from_secs(60)));
    }

    #[test]
    fn prices_go_first_and_busy_providers_never_block_other_hosts_or_spin_the_timer() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        let wanted =
            [fetch("https://a/prices", 60), fetch("https://a/1", 3600), fetch("https://a/2", 3600), fetch("https://b/events", 300)];
        assert_eq!(schedule.due(&wanted, now), ["https://a/prices", "https://a/1", "https://b/events"]);
        assert_eq!(schedule.wait(now), None);
        schedule.landed("https://a/1", true, now);
        assert_eq!(schedule.wait(now), Some(BATCH_GAP));
        assert!(schedule.due(&wanted, now).is_empty());
        schedule.landed("https://a/prices", false, now);
        schedule.rate_limited("https://a/prices", now);
        assert!(schedule.due(&wanted, now + BATCH_GAP).is_empty());
        assert_eq!(schedule.wait(now), Some(FLOOR));
        assert_eq!(schedule.due(&wanted, now + FLOOR), ["https://a/2"]);

        let many: Vec<_> = (0..=MAX_IN_FLIGHT).map(|n| fetch(&format!("https://{n}/"), 60)).collect();
        let mut schedule = Schedule::default();
        let first = schedule.due(&many, now);
        assert_eq!(first.len(), MAX_IN_FLIGHT);
        assert_eq!(schedule.wait(now), None);
        schedule.landed(&first[0], true, now);
        assert_eq!(schedule.due(&many, now), [many.last().unwrap().url.clone()]);
    }

    #[test]
    fn failures_back_off() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.due(&[fetch("https://a", 60)], now);
        schedule.landed("https://a", false, now);
        assert_eq!(schedule.wait(now), Some(Duration::from_secs(120)));
        schedule.due(&[fetch("https://a", 60)], now + Duration::from_secs(120));
        schedule.landed("https://a", false, now);
        assert_eq!(schedule.wait(now), Some(Duration::from_secs(240)));
    }

    #[test]
    fn a_hidden_island_s_fetch_waits_and_keeps_its_place() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.due(&[fetch("https://a", 60)], now);
        schedule.landed("https://a", true, now);
        schedule.due(&[fetch("https://b", 300)], now);
        schedule.landed("https://b", true, now);
        assert_eq!(schedule.wait(now), Some(Duration::from_secs(300)));
        let later = now + Duration::from_secs(30);
        assert!(schedule.due(&[fetch("https://a", 60)], later).is_empty());
    }

    #[test]
    fn waking_from_sleep_makes_every_fetch_due_at_once() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.due(&[fetch("https://a", 600), fetch("https://b", 600)], now);
        schedule.landed("https://a", true, now);
        schedule.landed("https://b", false, now);
        let woke = now + Duration::from_secs(5);
        schedule.woke(woke);
        let mut due = schedule.due(&[fetch("https://a", 600), fetch("https://b", 600)], woke);
        due.sort();
        assert_eq!(due, ["https://a", "https://b"]);
        schedule.landed("https://b", false, woke);
        assert_eq!(schedule.wait(woke), Some(Duration::from_secs(1200)), "what failed before the sleep starts its backoff over");
    }

    #[test]
    fn getting_back_online_retries_only_what_failed() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        schedule.due(&[fetch("https://a", 600), fetch("https://b", 600)], now);
        schedule.landed("https://a", true, now);
        schedule.landed("https://b", false, now);
        let online = now + Duration::from_secs(5);
        assert!(schedule.back_online(online));
        assert_eq!(schedule.due(&[fetch("https://a", 600), fetch("https://b", 600)], online), ["https://b"]);
        schedule.landed("https://b", true, online);
        assert!(!schedule.back_online(online), "nothing failed, so nothing is fetched again");
    }

    #[test]
    fn host_is_shown_without_the_secret_path() {
        assert_eq!(host("https://calendar.google.com/calendar/ical/x/private-abc/basic.ics"), "calendar.google.com");
    }

    #[test]
    fn flying_reports_while_a_fetch_is_in_flight() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        let wanted = [fetch("https://a", 60)];
        assert!(!schedule.flying(&wanted));
        schedule.due(&wanted, now);
        assert!(schedule.flying(&wanted));
        schedule.landed("https://a", true, now);
        assert!(!schedule.flying(&wanted));
    }

    #[test]
    fn retry_makes_waiting_fetches_due_at_once() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        let wanted = [fetch("https://a", 600)];
        assert_eq!(schedule.due(&wanted, now), ["https://a"]);
        schedule.landed("https://a", false, now);
        let later = now + Duration::from_secs(5);
        assert!(schedule.due(&wanted, later).is_empty());
        schedule.retry(&wanted, later);
        assert_eq!(schedule.due(&wanted, later), ["https://a"]);
    }

    #[test]
    fn retry_added_rearms_previously_failed_url_when_switched_back() {
        let mut schedule = Schedule::default();
        let now = Instant::now();
        let a = [fetch("https://a", 600)];
        let b = [fetch("https://b", 600)];
        assert_eq!(schedule.due(&a, now), ["https://a"]);
        schedule.landed("https://a", false, now);
        assert_eq!(schedule.due(&b, now), ["https://b"]);
        schedule.landed("https://b", true, now);
        let later = now + Duration::from_secs(5);
        assert!(schedule.due(&a, later).is_empty());
        schedule.retry_added(&b, &a, later);
        assert_eq!(schedule.due(&a, later), ["https://a"]);
        assert!(schedule.due(&b, later).is_empty());
    }
}
