#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! note {
    ($($arg:tt)*) => { $crate::write_note(format!($($arg)*)) };
}

mod card;
mod catalog;
mod clock;
#[allow(dead_code)]
mod codex_approval;
mod codex_watch;
mod control;
mod crash;
mod desktop;
mod draw;
mod fetch;
mod gap;
mod glass;
mod google;
mod grab;
mod group;
mod hardware;
mod icon;
mod inbox;
mod instance;
mod integrations;
mod island;
mod login;
mod machine;
mod media;
mod menu;
mod morph;
mod paste;
mod popup;
mod presence;
mod process;
mod quiet;
mod rail;
mod refresh;
mod rest;
mod settings;
mod shade;
mod sheet;
mod spot;
mod stage;
mod status;
mod tally;
mod taskbar;
mod toggles;
mod tray;
mod update;
mod weather_art;
mod zone;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use marbles::{secure, setup};

use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, PtInRect, SetWindowRgn, RGN_OR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ShellExecuteW, ABM_REMOVE, ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_STATECHANGE, APPBARDATA, NIM_ADD,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowRect,
    GetWindowThreadProcessId, IsChild, KillTimer, LoadCursorW, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetTimer, TranslateMessage, ASFW_ANY, CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_FOCUS,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, IDC_ARROW, MA_NOACTIVATE, MSG, OBJID_WINDOW, PBT_APMRESUMEAUTOMATIC, PM_REMOVE,
    SIZE_MINIMIZED, SW_SHOWNORMAL, WA_INACTIVE, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE, WM_APP,
    WM_CHAR, WM_CONTEXTMENU, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSEXW, WNDPROC, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{Compositor, ContainerVisual};

use serde_json::{Map, Value};
use windows::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS;
use windows::Win32::UI::WindowsAndMessaging::WM_CAPTURECHANGED;

use card::{Card, Content, Hit};
use fetch::Fetcher;
use gap::{Scanner, SCAN_MSG};
use glass::Shared;
use grab::Grab;
use group::Lane;
use inbox::Letter;
use integrations::antigravity::Antigravity;
use integrations::calendar::Calendar;
use integrations::claude::Claude;
use integrations::clocks::Clocks;
use integrations::codex::Codex;
use integrations::connected;
use integrations::custom::{self, Merge};
use integrations::demo::Demo;
use integrations::hardware::Hardware;
use integrations::markets::Markets;
use integrations::media::Media;
use integrations::news::News;
use integrations::report::Report;
use integrations::sim::Sim;
use integrations::weather::Weather;
use integrations::welcome::Welcome;
use menu::Answer;
use popup::{Key, Popup};
use presence::{Presence, PRESENCE_MSG};
use quiet::Quiet;
use rail::Rail;
use sheet::{SettingsSheet, Tab};
use spot::Spot;
use status::{Action, Button, Integration, Item, Outcome, Part, Status, Tone, ROOMY_LIMIT};
use taskbar::Taskbar;
use tray::TRAY_MSG;

const APPBAR_MSG: u32 = WM_APP + 1;
const INBOX_MSG: u32 = WM_APP + 3;
const FETCH_MSG: u32 = WM_APP + 4;
const UPDATE_MSG: u32 = WM_APP + 6;
const REFRESH_MSG: u32 = WM_APP + 7;
const RESTORE_MSG: u32 = WM_APP + 11;
// windows-rs only exports this from the heavy Win32_UI_Controls feature.
const WM_MOUSELEAVE: u32 = 0x02A3;
const LAYOUT_TIMER: usize = 2;
const WATCH_TIMER: usize = 3;
const TOP_TIMER: usize = 4;
const WAKE_TIMER: usize = 5;
const ROTATE_TIMER: usize = 7;
const OPEN_TIMER: usize = 8;
const CLOSE_TIMER: usize = 9;
const HIDE_TIMER: usize = 10;
const FETCH_TIMER: usize = 11;
const MERGE_TIMER: usize = 20;
const HANDOFF_TIMER: usize = 21;
const CHIP_TIMER: usize = 22;
const CHIP_MS: u32 = 1000;
const SWAP_TIMER: usize = 23;
const RESULT_TIMER: usize = 24;
const SWAP_MS: u32 = 110;
const RESULT_MS: u32 = 1500;
const HANDOFF_MS: u32 = 170;
const ROTATE_MS: u32 = 5000;
const OPEN_MS: u32 = 300;
const CLOSE_MS: u32 = 400;
const LINGER_MS: u32 = 6000;
const HOLD_TIMER: usize = 25;
const HOLD_MS: u32 = 7000;
const WHEEL_NOTCH: i32 = 120;
const SPLIT_TIMER: usize = 26;
const SPLIT_MS: u32 = 450;
const HIDE_MS: u32 = 160;
const LAYOUT_DELAY_MS: u32 = 300;
const WATCH_QUIET_MS: u32 = 200;
const WATCH_MAX: Duration = Duration::from_millis(1000);
const WATCH_SETTLE_MS: u32 = 150;
const WATCH_SETTLE_MAX: Duration = Duration::from_millis(2000);
const WATCH_RETRY_MAX_MS: u32 = 2000;
const ROOM_TIMER: usize = 35;
const ROW_TIMER: usize = 36;
const ROOM_HOLD: Duration = Duration::from_millis(4000);
// The taskbar rises about 2 ms after the foreground event. Pressed to close the hidden-icons flyout, it takes
// focus only once the button is let go, so this check catches what the focus event would leave hidden.
const TOP_RISE_MS: u32 = 10;
const TOP_SOON_MS: u32 = 300;
// Windows raises no event when another window moves above ours, and the taskbar sometimes rises with no click,
// so this slow check backs up the checks that follow every foreground and taskbar event.
const TOP_FALLBACK_MS: u32 = 5000;
const WAKE_SLACK_MS: u32 = 20;
const TIMER_MAX_MS: u128 = 0x7FFF_FFFF;
const FRAME: Duration = Duration::from_millis(16);
pub const SITE: &str = "https://marbles.bar";
pub const REPO: &str = "https://github.com/brunomikoski/marbles";
const LOG_FILE: &str = "log";
const PREVIOUS_LOG_FILE: &str = "previous.log";
const STATE_FILE: &str = "state.json";
const CAPTURE_OVERLAYS: [&str; 2] = ["snippingtool.exe", "screenclippinghost.exe"];

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static LAYOUT_DUE: Cell<bool> = const { Cell::new(false) };
    static SOON: RefCell<VecDeque<Soon>> = const { RefCell::new(VecDeque::new()) };
}

type Soon = Box<dyn FnOnce(&mut App) -> Result<()>>;

fn data_path(kind: &str) -> Option<PathBuf> {
    let name = match std::env::var("SMART_DOCK_PORT") {
        Ok(port) => format!("marbles.{port}.{kind}"),
        Err(_) => format!("marbles.{kind}"),
    };
    update::home().map(|dir| dir.join(name))
}

fn restore(sources: &mut Vec<Box<dyn Integration>>) {
    let Some(path) = data_path(STATE_FILE) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(state) = serde_json::from_str::<Value>(&text) else {
        note!("state file unreadable, starting empty");
        return;
    };
    connected::revive(sources, &state);
    let now = Instant::now();
    for source in sources.iter_mut() {
        let saved = &state[source.id()];
        source.restore(saved, now);
    }
}

fn save(sources: &[Box<dyn Integration>]) {
    let Some(path) = data_path(STATE_FILE) else {
        return;
    };
    let now = Instant::now();
    let state: Map<String, Value> =
        sources.iter().map(|s| (s.id().to_string(), s.save(now))).filter(|(_, saved)| !saved.is_null()).collect();
    if let Err(e) = std::fs::write(path, Value::Object(state).to_string()) {
        note!("state not saved: {e}");
    }
}

static LOG: Mutex<Option<std::fs::File>> = Mutex::new(None);

fn cli_path() -> String {
    let cli = std::env::current_exe().ok().map(|exe| exe.with_file_name("marbles-cli.exe"));
    cli.map(|path| path.display().to_string()).unwrap_or_else(|| "marbles-cli".into())
}

fn news(sources: &[Box<dyn Integration>], detected: &[String]) -> News {
    let custom = sources.iter().filter(|s| s.id().starts_with("island/")).map(|s| (s.id().to_string(), s.title().to_string())).collect();
    News::new(update::VERSION, update::CHANGELOG).with_upgrade(detected, &cli_path(), custom, catalog::packages_dir())
}

fn write_note(text: String) {
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    let line = format!("{ms:>7} {text}\n");
    eprint!("{line}");
    let mut guard = LOG.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        let Some(path) = data_path(LOG_FILE) else {
            return;
        };
        *guard = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
    }
    let Some(file) = guard.as_mut() else {
        return;
    };
    if file.write_all(line.as_bytes()).is_err() {
        *guard = None;
    }
}

pub(crate) struct Watchers {
    post: Option<inbox::Post>,
    media: Option<media::Listener>,
    hardware: Option<hardware::Listener>,
    claude: bool,
    codex: bool,
}

impl Watchers {
    pub(crate) fn ensure(&mut self, plan: &[Vec<String>]) {
        let Some(post) = &self.post else {
            return;
        };
        if !self.claude && group::of(plan, "claude").is_some() {
            self.claude = true;
            desktop::watch(post.clone());
        }
        if !self.codex && group::of(plan, "codex").is_some() {
            self.codex = true;
            codex_watch::watch(post.clone());
        }
        if group::of(plan, "media").is_some() {
            if let Some(listener) = self.media.take() {
                media::watch(listener, post.clone());
            }
        }
        if group::of(plan, "hardware").is_some() {
            if let Some(listener) = self.hardware.take() {
                hardware::watch(listener, post.clone());
            }
        }
    }
}

struct App {
    hwnd: HWND,
    comp: Compositor,
    shared: Shared,
    rails: Vec<Rail>,
    scanner: Scanner,
    lanes: Vec<Lane>,
    layout: Vec<Vec<String>>,
    spots: Vec<(String, Spot)>,
    grab: Option<Grab>,
    card_rail: usize,
    dressed: Option<(f32, taskbar::Theme)>,
    pinned: Vec<String>,
    presence: Presence,
    focus: usize,
    arranged: bool,
    card: Card,
    popup: Popup,
    sheet: SettingsSheet,
    sources: Vec<Box<dyn Integration>>,
    detected: Vec<String>,
    packages: Vec<String>,
    auto_detect: bool,
    merge: Merge,
    fetcher: Fetcher,
    asking: Vec<String>,
    heeded: HashSet<String>,
    noticed: Vec<String>,
    wheel: i32,
    session_page: usize,
    list_page: usize,
    since: HashMap<String, Instant>,
    alerted: bool,
    counting: bool,
    outcome: Option<Outcome>,
    turn: usize,
    cycling: bool,
    rotating: bool,
    over_island: bool,
    over_card: bool,
    seen: POINT,
    handing: Option<Handoff>,
    inbox: Option<Receiver<Letter>>,
    hooks: [HWINEVENTHOOK; 3],
    paused: bool,
    drops: u32,
    nudged: Option<Instant>,
    top_after: u32,
    updater: update::Updater,
    post: Option<inbox::Post>,
    busy_screen: bool,
    locked: bool,
    rest: Option<rest::Rest>,
    game: Option<rest::Game>,
    catching: bool,
    refreshers: refresh::Refreshers,
    watchers: Watchers,
    hardware: Option<hardware::Remote>,
    hardware_state: Option<(bool, bool)>,
}

impl App {
    fn tick(&mut self) -> Result<()> {
        let now = Instant::now();
        for lane in &mut self.lanes {
            let seen = self.rails.get(lane.rail).is_some_and(|rail| rail.shown);
            lane.island.tick(now, seen)?;
        }
        self.card.roll(now)?;
        for (at, rail) in self.rails.iter_mut().enumerate() {
            let card = (at == self.card_rail).then_some(&mut self.card);
            rail.stage.tick(card)?;
        }
        // Focus handed back to the taskbar raises it over the dock, and the foreground hook skips our own process.
        let menu = self.popup.take_handed_back();
        let sheet = self.sheet.take_handed_back();
        if menu || sheet {
            self.check_top(TOP_RISE_MS);
        }
        self.popup.tick()?;
        self.sheet.tick()
    }

    fn light(&self, cursor: Option<POINT>) -> Result<()> {
        for rail in &self.rails {
            let on = cursor.filter(|point| unsafe { PtInRect(&rail.bar.monitor, *point) }.as_bool());
            rail.stage.hover(on.map(|point| (point.x, point.y)))?;
        }
        Ok(())
    }

    fn content(&self, now: Instant) -> Content {
        self.lane_content(self.focus, now, self.alerted)
    }

    fn card_view(&mut self, now: Instant) -> Content {
        let mut content = self.content(now);
        self.list_page = self.list_view(&mut content);
        self.session_page = self.session_view(&mut content).unwrap_or(0);
        self.stop(ROW_TIMER);
        if let Some(at) = content.next_change() {
            let delay = at.saturating_duration_since(now).as_millis().min(TIMER_MAX_MS) as u32 + WAKE_SLACK_MS;
            unsafe { SetTimer(Some(self.hwnd), ROW_TIMER, delay, None) };
        }
        content
    }

    fn choice(&self, members: &[usize], now: Instant) -> Choice {
        let mut statuses = Vec::new();
        let mut keys = Vec::new();
        let mut rotating = false;
        for &index in members {
            let source = &self.sources[index];
            if source.widget() {
                let (page, turning) = page(source.as_ref(), now, self.turn);
                rotating |= turning;
                statuses.push(page);
                keys.push(None);
                continue;
            }
            let mut items = source.items(now);
            self.heed(source.id(), &mut items);
            items.sort_by_key(Item::priority);
            let choice = choose(&items, source.idle(now), self.turn);
            rotating |= choice.rotating;
            keys.push(choice.key.map(|key| format!("{}|{key}", source.id())));
            statuses.push(choice.status);
        }
        if statuses.len() == 1 {
            return Choice { status: statuses.remove(0), keys, rotating };
        }
        Choice { status: Status::join(statuses), keys, rotating }
    }

    fn heed(&self, id: &str, items: &mut [Item]) {
        for item in items {
            if item.status.tone != Tone::Attention {
                continue;
            }
            if self.heeded.contains(&format!("{id}|{}", item.key)) {
                item.status.tone = Tone::Calm;
            }
        }
    }

    fn refresh(&mut self) -> Result<()> {
        let now = Instant::now();
        let meeting = self.sources.iter().find_map(|source| source.meeting(now));
        for source in &mut self.sources {
            source.hear_meeting(meeting.as_deref());
        }
        self.leave(now)?;
        self.project()?;
        let mut choices = Vec::with_capacity(self.lanes.len());
        let mut shown = Vec::new();
        let mut asking = Vec::new();
        let mut calling = None;
        let mut noticed = Vec::new();
        let mut noting = None;
        for lane in 0..self.lanes.len() {
            let members = self.members(lane);
            let mut statuses = Vec::with_capacity(members.len());
            let mut keys = Vec::with_capacity(members.len());
            let mut rotating = false;
            for &index in &members {
                shown.push(index);
                let source = &self.sources[index];
                if let Some(notice) = source.notice(now) {
                    let notice_key = format!("{}|{}", source.id(), notice.key);
                    if noting.is_none() && !self.noticed.contains(&notice_key) {
                        noting = Some(lane);
                    }
                    noticed.push(notice_key);
                }
                let mut items = source.items(now);
                for item in &items {
                    if item.status.tone != Tone::Attention {
                        continue;
                    }
                    let ask_key = format!("{}|{}", source.id(), item.key);
                    if calling.is_none() && !self.asking.contains(&ask_key) {
                        calling = Some(lane);
                    }
                    asking.push(ask_key);
                }
                if source.widget() {
                    let (page, turning) = page(source.as_ref(), now, self.turn);
                    rotating |= turning;
                    statuses.push(page);
                    keys.push(None);
                    continue;
                }
                self.heed(source.id(), &mut items);
                items.sort_by_key(Item::priority);
                let picked = choose(&items, source.idle(now), self.turn);
                rotating |= picked.rotating;
                keys.push(picked.key.map(|k| format!("{}|{k}", source.id())));
                statuses.push(picked.status);
            }
            let choice = match statuses.len() {
                1 => Choice { status: statuses.remove(0), keys, rotating },
                _ => Choice { status: Status::join(statuses), keys, rotating },
            };
            choices.push(choice);
        }
        let wake = self
            .sources
            .iter()
            .enumerate()
            .filter(|(index, source)| !source.widget() || shown.contains(index))
            .filter_map(|(_, source)| source.wake(now))
            .min();
        self.asking = group::queue(&self.asking, asking);
        self.noticed = noticed;
        let watched = self.card.open.then_some(self.focus);
        let calling = calling.or(noting.filter(|lane| Some(*lane) != watched));
        let queue = &self.asking;
        self.since.retain(|key, _| queue.contains(key));
        self.heeded.retain(|key| queue.contains(key));
        for key in queue {
            self.since.entry(key.clone()).or_insert(now);
        }
        self.cycling = choices.iter().any(|choice| choice.rotating);
        for (lane, choice) in self.lanes.iter_mut().zip(&choices) {
            lane.current = choice.keys.clone();
        }
        self.sync_rotation();
        self.sync_hardware();
        self.plan_refreshes(now);
        if !self.shown() {
            self.stop(WAKE_TIMER);
            self.stop(FETCH_TIMER);
            if !std::mem::take(&mut self.arranged) {
                return Ok(());
            }
            return self.place(choices.into_iter().map(|choice| choice.status).collect());
        }
        self.schedule(&shown, wake, now);
        let mut quiet: Option<Quiet> = None;
        if self.card.open && self.outcome.is_none() {
            self.card.quiet = self.paused || quiet.get_or_insert_with(Quiet::read).quiet();
            let held = self.card.holds();
            let size = self.card.size();
            let content = self.card_view(now);
            self.card.show(content)?;
            if self.card.size() != size {
                let landing = self.rails[self.card_rail].stage.open(self.card.size());
                self.card.open_at(landing)?;
            }
            if held && !self.card.holds() {
                self.linger(CLOSE_MS);
            }
            self.count();
        }
        let asleep = self.rest == Some(rest::Rest::Economy);
        let updating: Vec<bool> = (0..self.lanes.len()).map(|lane| self.lane_updating(lane)).collect();
        let lit: Vec<bool> = (0..self.lanes.len()).map(|lane| self.lit(lane)).collect();
        let statuses: Vec<Status> = choices.into_iter().map(|choice| choice.status).collect();
        let mut changed = std::mem::take(&mut self.arranged);
        for (((lane, status), is_updating), lit) in self.lanes.iter_mut().zip(&statuses).zip(updating).zip(lit) {
            if *status != *lane.island.status() {
                changed = true;
                if !status.alerts() {
                    if !lane.ids.iter().all(|id| id == "hardware") {
                        note!("{} {}", lane.key(), logged(&lane.ids, status));
                    }
                } else {
                    let read = quiet.get_or_insert_with(Quiet::read);
                    lane.island.set_quiet(self.paused || read.quiet())?;
                    let mode = if lane.island.quiet { "quiet: colour only, no auto-rise, no pulse" } else { "normal: auto-rise and pulse" };
                    note!("{} {} {read:?} paused={} -> {mode}", lane.key(), logged(&lane.ids, status), self.paused);
                }
            }
            if is_updating && !lane.island.spinning() {
                let read = quiet.get_or_insert_with(Quiet::read);
                lane.island.set_quiet(self.paused || read.quiet())?;
            } else if self.paused && !lane.island.quiet {
                lane.island.set_quiet(true)?;
            } else if !self.paused && lane.island.quiet {
                let read = quiet.get_or_insert_with(Quiet::read);
                lane.island.set_quiet(read.quiet())?;
            }
            lane.island.set_updating(is_updating, asleep && !is_updating && !lit)?;
            self.rails[lane.rail].stage.rouse(lane.key(), (asleep && is_updating) || lit);
        }
        if changed {
            self.place(statuses)?;
        }
        let Some(lane) = calling else {
            return Ok(());
        };
        if self.paused || quiet.get_or_insert_with(Quiet::read).quiet() {
            return Ok(());
        }
        self.summon(lane)
    }

    pub(crate) fn lit(&self, lane: usize) -> bool {
        self.members(lane).into_iter().any(|index| rest::lit(self.rest, self.sources[index].through_games()))
    }

    fn lane_updating(&self, lane: usize) -> bool {
        self.members(lane).into_iter().any(|index| {
            let source = &self.sources[index];
            self.fetcher.schedule.flying(&source.fetches()) || self.refreshers.running(source.id())
        })
    }

    fn summon(&mut self, lane: usize) -> Result<()> {
        self.alerted = true;
        self.session_page = 0;
        self.list_page = 0;
        if self.card.open && lane != self.focus {
            return self.hand_over(Handoff { lane, hovered: false });
        }
        self.point(lane);
        self.open_card()?;
        self.linger_open();
        Ok(())
    }

    fn linger_open(&self) {
        if self.card.noticing() {
            return self.linger(HOLD_MS);
        }
        if !self.card.asks() {
            return self.linger(LINGER_MS);
        }
        if !self.card.open {
            return;
        }
        unsafe { SetTimer(Some(self.hwnd), HOLD_TIMER, HOLD_MS, None) };
    }

    fn let_go(&mut self) -> Result<()> {
        if self.keeps_card() {
            return Ok(());
        }
        self.close_card()?;
        let Some(lane) = self.lanes.get(self.focus) else {
            return Ok(());
        };
        lane.island.beckon()
    }

    fn hand_over(&mut self, handoff: Handoff) -> Result<()> {
        if handoff.hovered {
            self.alerted = false;
        }
        self.handing = Some(handoff);
        self.rest_pages();
        self.card.hover(None)?;
        self.card.close();
        self.card.hide();
        self.forget_seen();
        self.rails[self.card_rail].stage.hand_over();
        self.stop(CLOSE_TIMER);
        unsafe { SetTimer(Some(self.hwnd), HANDOFF_TIMER, HANDOFF_MS, None) };
        note!("card hands over to lane {}", handoff.lane);
        self.count();
        Ok(())
    }

    fn handed(&mut self) -> Result<()> {
        let Some(handoff) = self.handing.take() else {
            return Ok(());
        };
        if handoff.hovered && !self.over_island {
            self.rails[self.card_rail].stage.close();
            self.sync_rotation();
            return Ok(());
        }
        self.point(handoff.lane);
        self.open_card()?;
        if !handoff.hovered {
            self.linger_open();
        }
        Ok(())
    }

    fn drain(&mut self) -> Result<()> {
        let Some(inbox) = &self.inbox else {
            return Ok(());
        };
        let letters: Vec<Letter> = inbox.try_iter().collect();
        let now = Instant::now();
        let mut asked = Vec::new();
        let mut pushed = false;
        let mut other = false;
        let before: Vec<String> = self.sources.iter().map(|source| source.id().to_string()).collect();
        for Letter { route, path, body, reply } in letters {
            if route == "island" {
                custom::deliver(&mut self.sources, &path, &body, reply, now);
                pushed = true;
                continue;
            }
            if route == connected::ROUTE {
                connected::deliver(&mut self.sources, &path, &body, reply, now);
                pushed = true;
                continue;
            }
            if route == catalog::ROUTE {
                let outcome = match catalog::packages_dir() {
                    Some(dir) => catalog::sync_package(&dir, &path, &mut self.sources, &mut self.packages, now),
                    None => Err("this dock has no packages folder".into()),
                };
                if outcome.is_ok() {
                    self.learn_refreshes();
                }
                match outcome {
                    Ok(()) => reply.send("ok".into()),
                    Err(error) => reply.send(serde_json::json!({ "error": error }).to_string()),
                }
                pushed = true;
                continue;
            }
            other = true;
            if route == "settings" {
                reply.send(self.settings_reply(&path, &body));
                continue;
            }
            if route == "dock" {
                let mut answer = self.menu_route(&path)?;
                if answer.is_none() {
                    answer = self.place_route(&path)?;
                }
                match answer {
                    Some(Answer::Now(text)) => reply.send(text),
                    Some(Answer::State) => asked.push(reply),
                    None if self.control(&path, &body)? => asked.push(reply),
                    None => reply.send(serde_json::json!({ "error": format!("unknown command /dock/{path}") }).to_string()),
                }
                continue;
            }
            match self.sources.iter_mut().find(|s| s.id() == route) {
                Some(source) => source.receive(&path, &body, reply, now),
                None => note!("inbox: nothing listens on /{route}"),
            }
        }
        if pushed {
            self.recall(&before);
            self.presence.follow(watched(&self.sources));
            self.adopt(&before)?;
        }
        self.presence.track(pids(&self.sources));
        if self.merging(pushed, other, now) {
            return Ok(());
        }
        self.refresh()?;
        if !asked.is_empty() {
            let state = self.state().to_string();
            for reply in asked {
                reply.send(state.clone());
            }
        }
        Ok(())
    }

    fn merging(&mut self, pushed: bool, other: bool, now: Instant) -> bool {
        if !pushed {
            return false;
        }
        if other {
            self.merge.drew(now);
            return false;
        }
        let Some(wait) = self.merge.wait(now) else {
            self.merge.drew(now);
            return false;
        };
        unsafe { SetTimer(Some(self.hwnd), MERGE_TIMER, wait.as_millis() as u32 + 1, None) };
        true
    }

    fn leave(&mut self, now: Instant) -> Result<()> {
        let mut left = false;
        while let Some(index) = self.sources.iter().position(|source| source.gone(now) && !self.looked_at(source.id())) {
            note!("{} left", self.sources[index].id());
            self.sources.remove(index);
            left = true;
        }
        if !left {
            return Ok(());
        }
        self.arrange(self.plan())
    }

    fn schedule(&mut self, shown: &[usize], wake: Option<Duration>, now: Instant) {
        if self.rest.is_some() {
            self.stop(WAKE_TIMER);
            self.stop(FETCH_TIMER);
            return;
        }
        self.fetch(shown, now);
        let Some(after) = wake else {
            self.stop(WAKE_TIMER);
            return;
        };
        let delay = after.as_millis().min(TIMER_MAX_MS) as u32 + WAKE_SLACK_MS;
        unsafe { SetTimer(Some(self.hwnd), WAKE_TIMER, delay, None) };
    }

    pub(crate) fn sync_hardware(&mut self) {
        let placed = group::of(&self.layout, "hardware").is_some();
        let index = self.index("hardware");
        if let Some(index) = index.filter(|_| !placed) {
            self.sources[index].removed();
        }
        let Some(remote) = &self.hardware else {
            return;
        };
        let games = index.is_some_and(|index| self.sources[index].through_games());
        let active = placed && rest::sampling(self.rest, self.shown(), games);
        let fast = active && self.card.open && self.lanes.get(self.focus).is_some_and(|lane| lane.ids.iter().any(|id| id == "hardware"));
        let next = Some((active, fast));
        if self.hardware_state == next {
            return;
        }
        if let Some(why) = self.rest {
            note!("hardware: measuring {active} while resting ({})", why.word());
        }
        self.hardware_state = next;
        remote.set_state(active, fast);
    }

    fn sync_rotation(&mut self) {
        let held = self.over_island || self.card.open;
        self.rotate(self.cycling && self.shown() && !held && self.rest.is_none());
    }

    fn rotate(&mut self, on: bool) {
        if on == self.rotating {
            return;
        }
        self.rotating = on;
        unsafe {
            if on {
                SetTimer(Some(self.hwnd), ROTATE_TIMER, ROTATE_MS, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), ROTATE_TIMER);
            }
        }
    }

    fn open_card(&mut self) -> Result<()> {
        let Some(lane) = self.lanes.get(self.focus) else {
            return Ok(());
        };
        if lane.seat.is_none() {
            return Ok(());
        }
        let rail = lane.rail;
        if !self.rails[rail].shown {
            return Ok(());
        }
        if self.grab.as_ref().is_some_and(|grab| grab.moved) {
            return Ok(());
        }
        self.handing = None;
        self.stop(HANDOFF_TIMER);
        self.settle_outcome();
        self.host(rail)?;
        self.card.quiet = self.paused || Quiet::read().quiet();
        if !self.card.open {
            self.hold_tabs()?;
        }
        let content = self.card_view(Instant::now());
        let rows = content.items().len();
        let question = content.asked.is_some();
        self.card.show(content)?;
        let was = self.card.open;
        self.point(self.focus);
        let landing = self.rails[rail].stage.open(self.card.size());
        self.card.open_at(landing)?;
        if !was {
            note!("card open: {rows} items, question {question}");
        }
        self.sync_rotation();
        self.sync_hardware();
        self.count();
        Ok(())
    }

    fn close_card(&mut self) -> Result<()> {
        self.over_card = false;
        self.alerted = false;
        self.settle_outcome();
        self.stop(HOLD_TIMER);
        if self.handing.take().is_some() {
            self.stop(HANDOFF_TIMER);
            self.rails[self.card_rail].stage.close();
        }
        if !self.card.open {
            return Ok(());
        }
        self.rest_pages();
        self.card.close();
        self.rails[self.card_rail].stage.close();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOSE_TIMER);
            SetTimer(Some(self.hwnd), HIDE_TIMER, HIDE_MS, None);
        }
        note!("card closed");
        self.forget_seen();
        self.sync_rotation();
        self.sync_hardware();
        self.count();
        Ok(())
    }

    fn forget_seen(&mut self) {
        unsafe { SetTimer(Some(self.hwnd), WAKE_TIMER, HIDE_MS, None) };
        let seen = self.card.take_seen();
        if seen.is_empty() {
            return;
        }
        let now = Instant::now();
        for key in &seen {
            let (source, inner) = self.route(key);
            self.sources[source].seen(inner, now);
        }
        save(&self.sources);
    }

    fn rest_pages(&mut self) {
        self.stop(ROW_TIMER);
        self.session_page = 0;
        self.list_page = 0;
        let now = Instant::now();
        for index in self.members(self.focus) {
            self.sources[index].turn(0, now);
        }
    }

    fn hold_tabs(&mut self) -> Result<()> {
        let members = self.members(self.focus);
        let &[index] = members.as_slice() else {
            return Ok(());
        };
        let now = Instant::now();
        let Some(pager) = self.sources[index].pager(now) else {
            return Ok(());
        };
        if !pager.tabs {
            return Ok(());
        }
        self.sources[index].turn(0, now);
        loop {
            let mut content = self.content(now);
            self.list_view(&mut content);
            if content.asked.is_some() || content.noted.is_some() {
                break;
            }
            let size = self.card.measure(&content)?;
            self.card.hold(size);
            if !self.sources[index].pager(now).is_some_and(|pager| pager.forward) {
                break;
            }
            self.sources[index].turn(1, now);
        }
        self.sources[index].turn(0, now);
        Ok(())
    }

    pub(crate) fn turn_list(&mut self, step: i32) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        if !self.card.has_list() && !self.card.noticing() {
            return Ok(());
        }
        let mut content = self.lane_content(self.focus, Instant::now(), false);
        let page = self.list_view(&mut content);
        let Some(list) = content.list else {
            return Ok(());
        };
        self.list_page = match step {
            0 if page != 0 => 0,
            n if n < 0 && list.back => page - 1,
            n if n > 0 && list.forward => page + 1,
            _ => return Ok(()),
        };
        self.session_page = 0;
        if self.list_page == 0 && content.overview_end.is_some() {
            self.rest_pages();
        }
        self.alerted = false;
        self.stop(CLOSE_TIMER);
        self.card.slide(step.signum());
        self.refresh()
    }

    pub(crate) fn turn_card(&mut self, step: i32) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        let now = Instant::now();
        let mut content = self.content(now);
        self.list_view(&mut content);
        if let Some(page) = self.session_view(&mut content) {
            let forward = content.pager.is_some_and(|pager| pager.forward);
            self.session_page = match step {
                0 => 0,
                n if n < 0 => page.saturating_sub(1),
                _ if forward => page + 1,
                _ => return Ok(()),
            };
        } else {
            if content.pager.is_none() {
                return self.turn_list(step);
            }
            let index = match content.page_owner {
                Some(index) => index,
                None => {
                    let members = self.members(self.focus);
                    let &[index] = members.as_slice() else {
                        return Ok(());
                    };
                    index
                }
            };
            self.sources[index].turn(step, now);
            if self.sources[index].id() != "markets" {
                self.list_page = match content.page_owner {
                    Some(_) => group::member_start(&self.content(now), index),
                    None => 0,
                };
            }
        }
        self.alerted = false;
        self.stop(CLOSE_TIMER);
        self.card.slide(step);
        self.refresh()
    }

    fn wheel_card(&mut self, delta: i16) -> Result<()> {
        self.wheel += delta as i32;
        let steps = self.wheel / WHEEL_NOTCH;
        if steps == 0 {
            return Ok(());
        }
        self.wheel -= steps * WHEEL_NOTCH;
        if self.card.has_list() {
            return self.turn_list(-steps);
        }
        if let Some(key) = self.card.wheel_key() {
            return self.control_card(&key, Some(steps as f32));
        }
        self.turn_card(-steps)
    }

    fn settle_outcome(&mut self) {
        self.outcome = None;
        self.stop(SWAP_TIMER);
        self.stop(RESULT_TIMER);
    }

    fn waits(&self) -> bool {
        let items = self.content(Instant::now()).items();
        items
            .iter()
            .filter(|item| !self.heeded.contains(&item.key))
            .any(|item| item.ask.as_ref().is_some_and(|ask| item.row.dismissible || !ask.options.is_empty()))
    }

    fn resolve(&mut self, outcome: Outcome) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        note!("card shows the answer (good: {})", outcome.good);
        self.outcome = Some(outcome);
        self.card.hover(None)?;
        self.stop(CLOSE_TIMER);
        self.rails[self.card_rail].stage.dim();
        unsafe { SetTimer(Some(self.hwnd), SWAP_TIMER, SWAP_MS, None) };
        Ok(())
    }

    fn show_outcome(&mut self) -> Result<()> {
        let Some(outcome) = self.outcome.clone() else {
            return Ok(());
        };
        if !self.card.open {
            return Ok(());
        }
        self.card.resolve(&outcome)?;
        let landing = self.rails[self.card_rail].stage.open(self.card.size());
        self.card.open_at(landing)?;
        self.count();
        unsafe { SetTimer(Some(self.hwnd), RESULT_TIMER, RESULT_MS, None) };
        Ok(())
    }

    fn count(&mut self) {
        let on = self.card.open && (self.card.waiting() || self.card.ticking());
        if on == self.counting {
            return;
        }
        self.counting = on;
        match on {
            true => unsafe {
                SetTimer(Some(self.hwnd), CHIP_TIMER, CHIP_MS, None);
            },
            false => self.stop(CHIP_TIMER),
        }
    }

    fn keeps_card(&mut self) -> bool {
        if self.hovered() {
            return true;
        }
        if self.outcome.is_some() {
            return true;
        }
        if self.popup.is_open() {
            return true;
        }
        self.sheet.is_open()
    }

    fn hovered(&mut self) -> bool {
        if !self.over_island && !self.over_card {
            return false;
        }
        if self.pointer_on() {
            return true;
        }
        note!("pointer left without a leave message (island {}, card {})", self.over_island, self.over_card);
        self.over_island = false;
        self.over_card = false;
        let _ = self.light(None);
        false
    }

    fn pointer_on(&self) -> bool {
        let cursor = menu::cursor();
        if self.on_island(cursor) {
            return true;
        }
        if !self.card.open {
            return false;
        }
        covers(self.card.hwnd(), cursor)
    }

    fn linger(&self, after: u32) {
        if !self.card.open {
            return;
        }
        unsafe { SetTimer(Some(self.hwnd), CLOSE_TIMER, after, None) };
    }

    fn hover_island(&mut self, rail: usize, x: f32, y: f32) -> Result<()> {
        self.stop(CLOSE_TIMER);
        self.light(Some(menu::cursor()))?;
        track(self.rails[rail].hwnd);
        if !self.over_island {
            self.over_island = true;
            self.sync_rotation();
        }
        if self.sheet.is_open() {
            return Ok(());
        }
        let mut along = x;
        if !self.rails[rail].bar.horizontal() {
            along = y;
        }
        let under = self.lane_at(rail, along).unwrap_or(self.focus);
        if let Some(handoff) = self.handing.as_mut() {
            handoff.lane = under;
            handoff.hovered = true;
            return Ok(());
        }
        if under != self.focus {
            if self.card.open {
                return self.hand_over(Handoff { lane: under, hovered: true });
            }
            self.point(under);
        }
        if self.card.open {
            return Ok(());
        }
        if self.popup.is_open() || self.sheet.is_open() {
            return Ok(());
        }
        unsafe { SetTimer(Some(self.hwnd), OPEN_TIMER, OPEN_MS, None) };
        Ok(())
    }

    fn leave_island(&mut self) -> Result<()> {
        self.over_island = false;
        if !self.over_card {
            self.light(None)?;
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), OPEN_TIMER);
        }
        self.sync_rotation();
        self.linger(CLOSE_MS);
        Ok(())
    }

    fn hover_card(&mut self, x: f32, y: f32) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOSE_TIMER);
        }
        self.light(Some(menu::cursor()))?;
        track(self.card.hwnd());
        self.over_card = true;
        if let Some(hit) = self.card.drag(x) {
            return self.choose(hit);
        }
        self.card.hover(Some((x, y)))
    }

    fn press_card(&mut self, x: f32, y: f32) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        if let Some(hit) = self.card.grab(x, y) {
            unsafe { SetCapture(self.card.hwnd()) };
            return self.choose(hit);
        }
        self.card.press(Some((x, y)))
    }

    fn drop_slider(&mut self) -> Result<()> {
        if !self.card.release() {
            return Ok(());
        }
        unsafe {
            let _ = ReleaseCapture();
        }
        let mut rect = RECT::default();
        let inside = unsafe { GetWindowRect(self.card.hwnd(), &mut rect).is_ok() && PtInRect(&rect, menu::cursor()).as_bool() };
        if inside {
            return Ok(());
        }
        self.leave_card()
    }

    fn leave_card(&mut self) -> Result<()> {
        if self.card.holding() {
            return Ok(());
        }
        self.over_card = false;
        if !self.over_island {
            self.light(None)?;
        }
        self.card.press(None)?;
        self.card.hover(None)?;
        self.linger(CLOSE_MS);
        Ok(())
    }

    fn click_island(&mut self, side: usize) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), OPEN_TIMER);
        }
        if self.popup.is_open() || self.sheet.is_open() {
            self.popup.close(true);
            self.sheet.close(true);
            return Ok(());
        }
        let Some(key) = self.lanes.get(self.focus).and_then(|lane| lane.current.get(side).cloned().flatten()) else {
            return self.click_resting(side);
        };
        self.close_card()?;
        self.open(&key)
    }

    fn click_resting(&mut self, side: usize) -> Result<()> {
        let front = self.members(self.focus).get(side).and_then(|&index| self.sources[index].front());
        let was_open = self.card.open;
        if let Some(pid) = front {
            self.close_card()?;
            let raised = process::focus(pid);
            note!("resting click: pid {pid} raised={raised}");
            if raised || was_open {
                return Ok(());
            }
            return self.open_card();
        }
        if was_open {
            return self.close_card();
        }
        self.open_card()
    }

    fn click_card(&mut self, x: f32, y: f32) -> Result<()> {
        if self.card.holding() {
            return self.drop_slider();
        }
        if !self.card.open {
            note!("card click {x},{y} while closed");
            return Ok(());
        }
        match self.card.clicked(x, y)? {
            Some(hit) => self.choose(hit),
            None => {
                note!("card click {x},{y} missed");
                Ok(())
            }
        }
    }

    fn choose(&mut self, hit: Hit) -> Result<()> {
        match hit {
            Hit::Open(key) => {
                note!("card row {key}");
                self.open(&key)
            }
            Hit::Dismiss(key) => {
                let (source, inner) = self.route(&key);
                if !self.sources[source].dismiss(inner, Instant::now()) {
                    return Ok(());
                }
                save(&self.sources);
                self.refresh()?;
                if self.card.open && self.content(Instant::now()).items().is_empty() {
                    return self.close_card();
                }
                Ok(())
            }
            Hit::Answer(key, index) => {
                note!("card answer {key} #{index}");
                let (source, inner) = self.route(&key);
                let (action, outcome) = self.sources[source].answer(inner, index, Instant::now());
                perform(self.hwnd, &action);
                let last = outcome.filter(|_| self.card.open && !self.waits());
                if let Some(outcome) = last {
                    self.resolve(outcome)?;
                    return self.refresh();
                }
                self.refresh()?;
                if self.card.asks() {
                    note!("card stays on the next decision");
                    return Ok(());
                }
                self.close_card()
            }
            Hit::Press(key) => {
                note!("card press {key}");
                self.control_card(&key, None)
            }
            Hit::Slide(key, value) => self.control_card(&key, Some(value)),
            Hit::Gear => self.open_gear(),
            Hit::Turn(step) => self.turn_card(step),
            Hit::List(step) => self.turn_list(step),
        }
    }

    fn press_marble(&mut self, lane: usize, button: &Button) -> Result<()> {
        if !button.live {
            note!("marble button {} is off", button.key);
            return Ok(());
        }
        let now = Instant::now();
        let shows = |status: &Status| status.parts.iter().any(|part| matches!(part, Part::Buttons(buttons) if buttons.contains(button)));
        let Some(source) = self.members(lane).into_iter().find(|&index| self.sources[index].pages(now).iter().any(shows)) else {
            return Ok(());
        };
        note!("marble press {}|{}", self.sources[source].id(), button.key);
        self.sources[source].press(&button.key, None, now);
        self.refresh()
    }

    fn control_card(&mut self, key: &str, value: Option<f32>) -> Result<()> {
        let (source, key) = self.route(key);
        self.sources[source].press(key, value, Instant::now());
        self.refresh()
    }

    fn open(&mut self, key: &str) -> Result<()> {
        let was_waiting = self.asking.iter().any(|asking| asking == key);
        if was_waiting {
            self.heeded.insert(key.to_string());
        }
        let (source, key) = self.route(key);
        let action = self.sources[source].open(key, Instant::now());
        if was_waiting {
            save(&self.sources);
        }
        if let Action::Picker(field) = action {
            let id = self.sources[source].id().to_string();
            return self.open_island_settings_at(&id, Some(field));
        }
        if let Action::Copy(text, then) = &action {
            if matches!(**then, Action::None) {
                let copied = menu::copy(self.hwnd, text);
                self.sources[source].copy_result(copied);
                let outcome = if copied {
                    Outcome::new(true, "Prompt copied", "Paste it into your AI app.")
                } else {
                    Outcome::new(false, "Couldn’t copy", "The clipboard is busy. Try again.")
                };
                self.resolve(outcome)?;
                return self.refresh();
            }
        }
        self.close_card()?;
        self.take_action(&action);
        self.refresh()
    }

    fn take_action(&mut self, action: &Action) {
        match action {
            Action::Connect => {
                let Some(post) = self.post.clone() else {
                    return;
                };
                note!("asking Google for calendar access");
                google::connect(post, Calendar::ID);
            }
            Action::Disconnect(id) => {
                google::disconnect(id);
                self.keep();
            }
            _ => perform(self.hwnd, action),
        }
    }

    fn timer(&mut self, id: usize) -> Result<()> {
        match id {
            LAYOUT_TIMER => {
                self.stop(id);
                LAYOUT_DUE.with(|due| due.set(false));
                self.relayout()
            }
            WAKE_TIMER | FETCH_TIMER | ROW_TIMER => {
                self.stop(id);
                self.refresh()
            }
            SPLIT_TIMER => self.hold(),
            HANDOFF_TIMER => {
                self.stop(id);
                self.handed()
            }
            OPEN_TIMER => {
                self.stop(id);
                if !self.over_island {
                    return Ok(());
                }
                if self.popup.is_open() {
                    return Ok(());
                }
                if self.sheet.is_open() {
                    return Ok(());
                }
                self.open_card()
            }
            CLOSE_TIMER => {
                self.stop(id);
                if self.keeps_card() {
                    return Ok(());
                }
                self.close_card()
            }
            HOLD_TIMER => {
                self.stop(id);
                self.let_go()
            }
            HIDE_TIMER => {
                self.stop(id);
                self.card.hide();
                Ok(())
            }
            CHIP_TIMER => {
                let now = Instant::now();
                self.card.wait(now)?;
                self.card.tick(now)
            }
            SWAP_TIMER => {
                self.stop(id);
                self.show_outcome()
            }
            RESULT_TIMER => {
                self.stop(id);
                self.close_card()
            }
            MERGE_TIMER => {
                self.stop(id);
                self.merge.drew(Instant::now());
                self.refresh()
            }
            ROTATE_TIMER => {
                self.turn = self.turn.wrapping_add(1);
                self.refresh()
            }
            WATCH_TIMER => {
                self.stop(id);
                self.watch();
                Ok(())
            }
            ROOM_TIMER => self.grow_back(),
            TOP_TIMER => self.keep_on_top(),
            rest::SENSE_TIMER => {
                self.stop(id);
                self.sense(false)
            }
            refresh::REFRESH_TIMER => {
                self.stop(id);
                self.refresh()
            }
            update::CHECK_TIMER => self.check_updates(),
            update::APPLY_TIMER => self.try_apply(),
            update::FADE_TIMER => self.relaunch(),
            _ => Ok(()),
        }
    }

    fn stop(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    fn appbar_notice(&mut self, rail: usize, notice: u32, on: bool) -> Result<()> {
        match notice {
            ABN_FULLSCREENAPP => {
                let front = front_image().unwrap_or_default();
                note!("fullscreen app on {}: {on} ({front})", self.rails[rail].bar.id);
                if overlay_rising(on, &front) {
                    return Ok(());
                }
                self.rails[rail].fullscreen = on;
                if !on {
                    self.watch();
                }
                self.follow(rail)?;
                self.sense(true)
            }
            ABN_POSCHANGED | ABN_STATECHANGE => {
                schedule_layout(self.hwnd);
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy)]
struct Handoff {
    lane: usize,
    hovered: bool,
}

struct Choice {
    status: Status,
    keys: Vec<Option<String>>,
    rotating: bool,
}

struct Pick {
    status: Status,
    key: Option<String>,
    rotating: bool,
}

fn page(source: &dyn Integration, now: Instant, turn: usize) -> (Status, bool) {
    let pages = source.pages(now);
    let page = pages.get(turn % pages.len().max(1)).cloned().unwrap_or_else(|| source.idle(now));
    (page.clipped(ROOMY_LIMIT), pages.len() > 1)
}

fn choose(items: &[Item], idle: Status, turn: usize) -> Pick {
    let Some(first) = items.first() else {
        return Pick { status: idle.conform(), key: None, rotating: false };
    };
    let top: Vec<&Item> = items.iter().take_while(|item| item.priority() == first.priority()).collect();
    let pick = top[turn % top.len()];
    let mut status = pick.status.clone().conform();
    if pick.busy || pick.status.alerts() {
        status = pick.status.clone().roomy();
    }
    status.busy = pick.busy;
    if items.len() > 1 {
        status.parts.push(Part::Count(items.len() - 1));
    }
    Pick { status, key: Some(pick.key.clone()), rotating: top.len() > 1 }
}

fn watched(sources: &[Box<dyn Integration>]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for source in sources {
        for app in source.apps() {
            let name = app.to_lowercase();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

fn pids(sources: &[Box<dyn Integration>]) -> Vec<u32> {
    sources.iter().flat_map(|source| source.pids()).collect()
}

fn pick_start() -> Option<String> {
    std::env::args().skip(1).find_map(|arg| match arg.as_str() {
        "demo" => Some("demo".to_string()),
        _ => arg.strip_prefix("show=").map(str::to_string),
    })
}

// People attach the log to public GitHub issues, and the privacy page promises calendar text never goes in it.
fn logged(ids: &[String], status: &Status) -> String {
    if ids.iter().any(|id| id == "calendar") {
        return format!("{:?} [calendar text not logged]", status.tone);
    }
    status.summary()
}

fn perform(hwnd: HWND, action: &Action) {
    match action {
        Action::None | Action::Picker(_) | Action::Connect | Action::Disconnect(_) => {}
        Action::Open(url) => {
            note!("open {}", fetch::host(url));
            unsafe {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                ShellExecuteW(None, w!("open"), &HSTRING::from(url.as_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            }
        }
        Action::Focus(pid) => {
            let raised = process::focus(*pid);
            note!("focus pid {pid}: raised={raised}");
        }
        Action::Select(pid, label) => {
            let raised = process::select(*pid, label);
            note!("focus pid {pid} ({label}): raised={raised}");
        }
        Action::Copy(text, then) => {
            let copied = menu::copy(hwnd, text);
            note!("copied the answer: {copied}");
            perform(hwnd, then);
            if copied && paste::follows(then) {
                paste::arm(text);
            }
        }
    }
}

fn claude_folder() -> Option<PathBuf> {
    if std::env::var("SMART_DOCK_PORT").is_err() {
        return setup::folder();
    }
    // A test dock never offers to write hooks for its throwaway port into the real Claude settings.
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from)
}

fn antigravity_folder() -> Option<PathBuf> {
    // A test dock never offers to write hooks for its throwaway port into the real Antigravity settings.
    if std::env::var("SMART_DOCK_PORT").is_ok() {
        return None;
    }
    setup::antigravity_folder()
}

fn capsule(bar: &Taskbar, rect: &RECT) -> f32 {
    let full = (32.0 * bar.scale).round();
    let room = bar.thickness(rect) as f32 - (8.0 * bar.scale).round();
    full.min(room)
}

fn margin(bar: &Taskbar) -> i32 {
    (12.0 * bar.scale).round() as i32
}

// HTTRANSPARENT in WM_NCHITTEST only passes through to windows on the same thread; SetWindowRgn
// lets clicks on empty taskbar space between or beside capsules reach explorer.exe underneath.
fn apply_hit_region(hwnd: HWND, rects: &[RECT]) {
    unsafe {
        let combined = CreateRectRgn(0, 0, 0, 0);
        for rect in rects {
            let part = CreateRectRgn(rect.left, rect.top, rect.right, rect.bottom);
            CombineRgn(Some(combined), Some(combined), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        if SetWindowRgn(hwnd, Some(combined), false) == 0 {
            let _ = DeleteObject(combined.into());
        }
    }
}

fn busy() -> bool {
    APP.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|app| {
                app.as_ref().map(|app| {
                    app.rails.iter().any(|rail| rail.stage.busy())
                        || app.lanes.iter().any(|lane| lane.island.counting())
                        || app.card.rolling()
                        || app.popup.busy()
                        || app.sheet.busy()
                })
            })
            .unwrap_or(false)
    })
}

fn with_app(f: impl FnOnce(&mut App) -> Result<()>) {
    APP.with(|cell| {
        let Ok(mut app) = cell.try_borrow_mut() else {
            return;
        };
        let Some(app) = app.as_mut() else {
            return;
        };
        if let Err(e) = f(app) {
            note!("error: {e:?}");
        }
        while let Some(soon) = SOON.with_borrow_mut(VecDeque::pop_front) {
            if let Err(e) = soon(app) {
                note!("error: {e:?}");
            }
        }
    });
}

// Windows delivers a WinEvent whenever this thread waits on another process, also inside a handler that holds the
// app. The event then runs once that handler returns instead of being lost.
fn with_app_soon(f: impl FnOnce(&mut App) -> Result<()> + 'static) {
    SOON.with_borrow_mut(|soon| soon.push_back(Box::new(f)));
    with_app(|_| Ok(()));
}

// A layout already due is never pushed back. Hiding and showing the dock asks for one, so after a screen left
// Windows the dock flipped in and out of fullscreen dozens of times a second and the layout that ends it never came.
fn schedule_layout(hwnd: HWND) {
    if LAYOUT_DUE.with(|due| due.replace(true)) {
        return;
    }
    unsafe { SetTimer(Some(hwnd), LAYOUT_TIMER, LAYOUT_DELAY_MS, None) };
}

fn track(hwnd: HWND) {
    let mut event = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe {
        let _ = TrackMouseEvent(&mut event);
    }
}

// Windows also sends WM_MOUSEMOVE when a marble slides under a cursor that never moved.
fn moved(seen: &mut POINT, cursor: POINT) -> bool {
    if cursor == *seen {
        return false;
    }
    *seen = cursor;
    true
}

fn point_of(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
    (x as f32, y as f32)
}

fn appbar(hwnd: HWND, message: u32) {
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: APPBAR_MSG, ..Default::default() };
    unsafe { SHAppBarMessage(message, &mut data) };
}

fn covers(hwnd: HWND, point: POINT) -> bool {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
        return false;
    }
    unsafe { PtInRect(&rect, point) }.as_bool()
}

fn open_log() {
    let Some(path) = data_path(LOG_FILE) else {
        return;
    };
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(path.as_path()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn hook_bar(bar: &Taskbar) -> [HWINEVENTHOOK; 3] {
    [EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_FOCUS, EVENT_OBJECT_DESTROY]
        .map(|event| unsafe { SetWinEventHook(event, event, None, Some(on_event), bar.pid(), 0, WINEVENT_OUTOFCONTEXT) })
}

fn front_image() -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    process::image(pid)
}

fn capture_overlay(image: &str) -> bool {
    CAPTURE_OVERLAYS.contains(&image)
}

fn overlay_rising(on: bool, front: &str) -> bool {
    if !on {
        return false;
    }
    capture_overlay(front)
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        paste::front(pid);
        with_app_soon(move |app| {
            app.check_top(TOP_RISE_MS);
            app.lift("foreground")?;
            app.sense(true)?;
            if app.card.open {
                note!("{} came to the front: the card closes unless the pointer is on it", process::image(pid).unwrap_or_default());
            }
            app.linger(CLOSE_MS);
            if !app.presence.seen(pid) {
                return Ok(());
            }
            note!("an app with an island came to the front: pid {pid}");
            app.refresh()
        });
        return;
    }
    // The taskbar rises a moment after the foreground event, too late for the raise above; it takes focus
    // only once it has risen.
    if event == EVENT_OBJECT_FOCUS {
        with_app_soon(|app| app.lift("taskbar took focus"));
        return;
    }
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    if event == EVENT_OBJECT_DESTROY {
        with_app_soon(move |app| app.bar_closed(hwnd));
        return;
    }
    with_app_soon(move |app| {
        if let Some(rail) = app.rails.iter().position(|rail| rail.bar.hwnd == hwnd) {
            return app.follow(rail);
        }
        if !app.rails.iter().any(|rail| unsafe { IsChild(rail.bar.hwnd, hwnd) }.as_bool()) {
            return Ok(());
        }
        app.nudge()
    });
}

fn island_input(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)),
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            with_app(|app| {
                if app.grab.as_ref().is_some_and(|grab| grab.scripted) {
                    return Ok(());
                }
                if app.grab.is_some() {
                    return app.drag(menu::cursor());
                }
                let Some(rail) = app.rail_of(hwnd) else {
                    return Ok(());
                };
                if !moved(&mut app.seen, menu::cursor()) {
                    return Ok(());
                }
                app.hover_island(rail, x, y)
            });
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            with_app(App::leave_island);
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN => {
            with_app(|app| {
                let Some(rail) = app.rail_of(hwnd) else {
                    return Ok(());
                };
                app.press(rail, menu::cursor(), false)
            });
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            with_app(|app| app.release(true));
            Some(LRESULT(0))
        }
        WM_CAPTURECHANGED => {
            with_app(|app| app.release(false));
            Some(LRESULT(0))
        }
        WM_RBUTTONDOWN => {
            with_app(|app| {
                app.stop(OPEN_TIMER);
                Ok(())
            });
            Some(LRESULT(0))
        }
        WM_RBUTTONUP => {
            with_app(|app| app.open_menu(menu::cursor(), Some(app.focus)));
            Some(LRESULT(0))
        }
        APPBAR_MSG => {
            with_app(|app| {
                let Some(rail) = app.rail_of(hwnd) else {
                    return Ok(());
                };
                app.appbar_notice(rail, wparam.0 as u32, lparam.0 != 0)
            });
            Some(LRESULT(0))
        }
        _ => None,
    }
}

unsafe extern "system" fn rail_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(done) = island_input(hwnd, msg, wparam, lparam) {
        return done;
    }
    unminimize(hwnd, msg, wparam);
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// Another app can minimize the dock's windows: Claude's full control minimizes every window and never gives ours back.
fn unminimize(hwnd: HWND, msg: u32, wparam: WPARAM) {
    if msg == WM_SIZE && wparam.0 as u32 == SIZE_MINIMIZED {
        unsafe {
            let _ = PostMessageW(Some(hwnd), RESTORE_MSG, WPARAM(0), LPARAM(0));
        }
    }
    if msg == RESTORE_MSG {
        with_app_soon(move |app| app.restore(hwnd));
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        TRAY_MSG => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP {
                with_app(|app| app.open_app_settings(Tab::Integrations, menu::cursor()));
            } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                with_app(|app| app.open_menu(menu::cursor(), None));
            }
            return LRESULT(0);
        }
        INBOX_MSG => {
            with_app(App::drain);
            return LRESULT(0);
        }
        FETCH_MSG => {
            with_app(App::landed);
            return LRESULT(0);
        }
        UPDATE_MSG => {
            with_app(|app| app.update_ready(wparam.0 != 0));
            return LRESULT(0);
        }
        REFRESH_MSG => {
            with_app(App::refreshed);
            return LRESULT(0);
        }
        SCAN_MSG => {
            with_app(App::scanned);
            return LRESULT(0);
        }
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => with_app(|app| app.lock(true)),
                WTS_SESSION_UNLOCK => with_app(|app| app.lock(false)),
                _ => {}
            }
            return LRESULT(0);
        }
        rest::GAME_MSG => {
            with_app(|app| app.sense(false));
            return LRESULT(0);
        }
        WM_POWERBROADCAST => {
            if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                with_app(App::woke);
            }
            return LRESULT(1);
        }
        fetch::ONLINE_MSG => {
            if wparam.0 != 0 {
                with_app(App::back_online);
            }
            return LRESULT(0);
        }
        PRESENCE_MSG => {
            with_app(|app| {
                app.presence.scan();
                app.presence.track(pids(&app.sources));
                note!("an app or session with an island closed; apps running now: {:?}", app.presence.names());
                app.refresh()
            });
            return LRESULT(0);
        }
        WM_TIMER => {
            with_app(|app| app.timer(wparam.0));
            return LRESULT(0);
        }
        WM_SETTINGCHANGE => {
            let area = if lparam.0 == 0 { String::new() } else { PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default() };
            note!("setting change '{area}'");
            schedule_layout(hwnd);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            note!("display change {msg:#x}");
            schedule_layout(hwnd);
        }
        WM_DESTROY => {
            tray::hide(hwnd);
            with_app(|app| {
                for rail in &app.rails {
                    appbar(rail.hwnd, ABM_REMOVE);
                }
                Ok(())
            });
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    if msg == TASKBAR_CREATED.with(Cell::get) {
        note!("explorer restarted: tray icon back and relayout");
        with_app(|app| {
            tray::show(hwnd, NIM_ADD, &app.rails[0].bar);
            Ok(())
        });
        schedule_layout(hwnd);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn stage_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unminimize(hwnd, msg, wparam);
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn card_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.hover_card(x, y));
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_app(App::leave_card);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.press_card(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.click_card(x, y));
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            with_app(|app| app.wheel_card(delta));
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_app(App::drop_slider);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn menu_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.popup.hover(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let (x, y) = point_of(lparam);
            with_app(|app| {
                app.popup.press(x, y);
                Ok(())
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP | WM_RBUTTONUP => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.menu_click(x, y));
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if let Some(key) = Key::from_code(wparam.0) {
                with_app(|app| app.menu_key(key));
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            with_app(|app| app.popup.timer());
            return LRESULT(0);
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            with_app(|app| {
                app.menu_closed();
                Ok(())
            });
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn sheet_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.sheet.hover(x, y));
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let (x, y) = point_of(lparam);
            with_app(|app| {
                if app.sheet.press(x, y, msg == WM_LBUTTONDOWN)? {
                    app.linger(CLOSE_MS);
                }
                Ok(())
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.sheet_click(x, y));
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                app.sheet.let_go();
                Ok(())
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            with_app(|app| app.sheet.wheel(delta));
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            with_app(|app| app.sheet_key(wparam.0, shift));
            return LRESULT(0);
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                with_app(|app| app.sheet_char(ch));
            }
            return LRESULT(0);
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            with_app(|app| {
                app.sheet_closed();
                Ok(())
            });
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn create_window(class: PCWSTR, proc: WNDPROC, owner: Option<HWND>, extra: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null())?;
        let info = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: proc,
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassExW(&info) == 0 {
            let error = windows::core::Error::from_win32();
            if error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                return Err(error);
            }
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP | extra,
            class,
            w!("Island"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            None,
            Some(instance.into()),
            None,
        )
    }
}

fn menu_host(comp: &Compositor) -> Result<(HWND, DesktopWindowTarget, ContainerVisual)> {
    let hwnd = create_window(w!("IslandSpikeMenu"), Some(menu_proc), None, WINDOW_EX_STYLE(0))?;
    let (target, root) = host(comp, hwnd)?;
    Ok((hwnd, target, root))
}

fn sheet_host(comp: &Compositor) -> Result<(HWND, DesktopWindowTarget, ContainerVisual)> {
    let hwnd = create_window(w!("IslandSpikeSettings"), Some(sheet_proc), None, WINDOW_EX_STYLE(0))?;
    let (target, root) = host(comp, hwnd)?;
    Ok((hwnd, target, root))
}

fn host(comp: &Compositor, hwnd: HWND) -> Result<(DesktopWindowTarget, ContainerVisual)> {
    unsafe {
        let on = BOOL(1);
        DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32)?;
    }
    let interop: ICompositorDesktopInterop = comp.cast()?;
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
    let root = comp.CreateContainerVisual()?;
    target.SetRoot(&root)?;
    Ok((target, root))
}

fn run() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?
    };
    TASKBAR_CREATED.with(|c| c.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }));

    let bars = Taskbar::all()?;
    for bar in &bars {
        note!(
            "start {} ({}) edge={:?} autohide={} scale={} monitor={:?}",
            bar.screen,
            bar.id,
            bar.edge,
            bar.autohide,
            bar.scale,
            bar.monitor
        );
    }
    note!("{:?}", Quiet::read());
    let comp = Compositor::new()?;
    let shared = Shared::new(&comp)?;

    let hwnd = create_window(w!("IslandSpike"), Some(wndproc), None, WS_EX_NOACTIVATE)?;
    let scanner = Scanner::start(hwnd, SCAN_MSG);
    let card_hwnd = create_window(w!("IslandSpikeCard"), Some(card_proc), None, WS_EX_NOACTIVATE)?;

    let (inbox, post) = match inbox::start(hwnd, INBOX_MSG) {
        Ok((receiver, post)) => {
            note!("inbox listening on 127.0.0.1:{}", inbox::port());
            (Some(receiver), Some(post))
        }
        Err(e) => {
            note!("inbox off: {e}");
            (None, None)
        }
    };
    let saved = settings::load();
    let (remote, media_listener) = media::channel();
    let (hw_remote, hw_listener) = hardware::channel();
    let mut claude = Claude::default();
    if let Some(dir) = claude_folder() {
        if let Some(said) = setup::refresh_skill(&dir, inbox::port()) {
            note!("{said}");
        }
        claude.reach(dir, inbox::port());
    }
    if let Some(dir) = setup::desktop_folder() {
        claude.reach_chat(dir, inbox::port());
    }
    let mut antigravity = Antigravity::default();
    if let Some(dir) = antigravity_folder() {
        antigravity.reach(dir, inbox::port());
    }
    let mut sources: Vec<Box<dyn Integration>> = vec![
        Box::new(claude),
        Box::new(antigravity),
        Box::new(Codex::default()),
        Box::new(Clocks::new()),
        Box::new(Calendar::new().google(google::accounts(), google::available())),
        Box::new(Weather::new()),
        Box::new(Markets::new()),
        Box::new(Media::new(Some(remote))),
        Box::new(Hardware::new(Some(hw_remote.clone()))),
        Box::new(Demo::new()),
        Box::new(Sim::default()),
    ];
    if let Some(post) = &post {
        catalog::watch(post.clone());
    }
    let updated = update::updated_from();
    if let Some(from) = &updated {
        note!("updated from {from} to {}", update::VERSION);
    }
    let crashed = crash::pending();
    if crashed {
        note!("the last session crashed: offering to report it");
        sources.push(Box::new(Report::crashed()));
    }
    let packages = catalog::load_packages(&mut sources, Instant::now());
    restore(&mut sources);
    settings::apply(sources.iter_mut(), &saved);
    let mut plan = group::load(&saved);
    if updated.is_some() && group::of(&plan, News::ID).is_none() {
        plan.push(vec![News::ID.to_string()]);
    }
    if crashed && group::of(&plan, Report::ID).is_none() {
        plan.push(vec![Report::ID.to_string()]);
    }
    let watchers = Watchers { post: post.clone(), media: Some(media_listener), hardware: Some(hw_listener), claude: false, codex: false };
    let watched = watched(&sources);
    let auto_detect = saved[settings::DOCK]["auto_detect"].as_bool().unwrap_or(true);
    if let Some(id) = pick_start() {
        if group::of(&plan, &id).is_none() {
            plan.push(vec![id]);
        }
    }

    let started = Instant::now();
    let mut rails: Vec<Rail> = Vec::new();
    for bar in bars {
        let id = bar.id.clone();
        if rails.is_empty() {
            rails.push(Rail::open(&comp, &shared, bar)?);
            continue;
        }
        match Rail::open(&comp, &shared, bar) {
            Ok(rail) => rails.push(rail),
            Err(e) => note!("the taskbar on {id} gets no dock: {e:?}"),
        }
    }
    for rail in &mut rails {
        if updated.is_some() {
            rail.stage.spring_in();
        }
        note!("taskbar {} capsule={} px", rail.bar.id, rail.capsule);
    }
    let (scale, theme) = (rails[0].bar.scale, rails[0].bar.theme);
    let painter = rails[0].painter.clone();
    let popup = Popup::new(&comp, &shared, menu_host, painter.clone(), scale, theme)?;
    let sheet = SettingsSheet::new(&comp, &shared, sheet_host, painter.clone(), scale, theme)?;
    let card = Card::new(&comp, &shared, card_hwnd, painter, scale, theme.light)?;
    note!("taskbars={} build {} ms", rails.len(), started.elapsed().as_millis());

    tray::show(hwnd, NIM_ADD, &rails[0].bar);
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
    let hooks = hook_bar(&rails[0].bar);
    let mut presence = Presence::new(hwnd, watched);
    presence.track(pids(&sources));
    let detected = catalog::detect_installed(|exe| presence.running(exe));
    let first_run = saved[settings::DOCK]["lanes"].is_null() && saved[settings::DOCK]["groups"].is_null();
    if auto_detect && first_run && std::env::var("SMART_DOCK_PORT").is_err() {
        let added = catalog::auto_setup(&catalog::starter(&detected), &mut plan);
        if !added.is_empty() {
            note!("first-run auto-setup enabled: {added:?}");
        }
    }
    let need_welcome = group::of(&plan, Welcome::ID).is_some();
    let need_news = updated.is_some();
    if need_welcome {
        sources.push(Box::new(Welcome::new(&detected, &cli_path())));
    }
    if need_news {
        let news = news(&sources, &detected);
        sources.push(Box::new(news));
    }
    let mut spots = spot::load(&saved);
    let mut renamed = false;
    for rail in &rails {
        renamed |= spot::rename(&mut spots, &rail.bar.screen, &rail.bar.id);
    }

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            hwnd,
            comp,
            shared,
            rails,
            scanner,
            lanes: Vec::new(),
            layout: Vec::new(),
            spots,
            grab: None,
            card_rail: 0,
            dressed: Some((scale, theme)),
            pinned: group::pinned(&saved),
            presence,
            focus: 0,
            arranged: false,
            card,
            popup,
            sheet,
            sources,
            detected,
            packages,
            auto_detect,
            merge: Merge::default(),
            fetcher: Fetcher::new(hwnd, FETCH_MSG),
            asking: Vec::new(),
            heeded: HashSet::new(),
            noticed: Vec::new(),
            wheel: 0,
            session_page: 0,
            list_page: 0,
            since: HashMap::new(),
            alerted: false,
            counting: false,
            outcome: None,
            turn: 0,
            cycling: false,
            rotating: false,
            over_island: false,
            over_card: false,
            seen: menu::cursor(),
            handing: None,
            inbox,
            hooks,
            paused: false,
            drops: 0,
            nudged: None,
            top_after: TOP_FALLBACK_MS,
            updater: update::Updater::default(),
            post,
            busy_screen: false,
            locked: false,
            rest: None,
            game: None,
            catching: false,
            refreshers: refresh::Refreshers::new(hwnd, REFRESH_MSG, &saved[settings::DOCK]["refresh"]),
            watchers,
            hardware: Some(hw_remote),
            hardware_state: None,
        })
    });
    if let Err(e) = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } {
        note!("lock notices off: {e}");
    }
    with_app(|app| {
        for r in 0..app.rails.len() {
            app.look(r);
        }
        app.learn_refreshes();
        app.arrange(plan)?;
        if renamed {
            app.keep();
        }
        app.place(app.statuses())?;
        app.sense(false)?;
        app.refresh()
    });
    with_app(App::start_updates);

    let mut msg = MSG::default();
    loop {
        if !busy() {
            if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
                break;
            }
            dispatch(&msg);
            continue;
        }
        if !pump(&mut msg) {
            break;
        }
        with_app(App::tick);
        if unsafe { DwmFlush() }.is_err() {
            std::thread::sleep(FRAME);
        }
    }
    if let Some(app) = APP.with(|cell| cell.borrow_mut().take()) {
        save(&app.sources);
    }
    note!("exit");
    Ok(())
}

fn pump(msg: &mut MSG) -> bool {
    while unsafe { PeekMessageW(msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        if msg.message == WM_QUIT {
            return false;
        }
        dispatch(msg);
    }
    true
}

fn dispatch(msg: &MSG) {
    unsafe {
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

fn start_log() {
    let Some(log) = data_path(LOG_FILE) else {
        return;
    };
    let Some(previous) = data_path(PREVIOUS_LOG_FILE) else {
        return;
    };
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = std::fs::rename(log, previous);
    note!("session {} (version {}, pid {})", clock::stamp(), update::VERSION, std::process::id());
}

fn main() {
    update::hook();
    if !instance::first_dock() {
        instance::show_running_dock();
        return;
    }
    start_log();
    crash::watch();
    if let Err(e) = run() {
        note!("fatal: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_widget_puts_no_more_text_on_the_taskbar_than_a_busy_marble() {
        let mut media = Media::new(None);
        let now = Instant::now();
        let title = "Single Women Are ERUPTING In RECORD NUMBERS As Men REFUSE To Date Or Marry Them!";
        let song = serde_json::json!({ "app": "chrome.exe", "title": title, "artist": "Darius M", "playing": true, "position": 27_000, "length": 1_623_000, "age": 0 });
        let (reply, _answer) = inbox::reply();
        media.receive("now", song.to_string().as_bytes(), reply, now);
        let (status, _) = page(&media, now, 0);
        let texts: Vec<&String> = status
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Title(text) | Part::Detail(text) => Some(text),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|text| text.starts_with("Single Women")), "the song still shows: {texts:?}");
        assert!(texts.iter().all(|text| text.chars().count() <= ROOMY_LIMIT), "a long title is cut: {texts:?}");
    }

    #[test]
    fn the_docs_state_the_dock_timings() {
        let guide = include_str!("../../GUIDELINES.md");
        let dock = include_str!("../../DOCK.md");
        for (name, doc) in [("GUIDELINES.md", guide), ("DOCK.md", dock)] {
            let turns: Vec<&str> = doc.split("crossfade every ").skip(1).collect();
            assert!(!turns.is_empty(), "{name} no longer gives the rotation time");
            for turn in turns {
                assert!(turn.starts_with(&format!("{} s", ROTATE_MS / 1000)), "{name} gives another rotation time: {turn:.40}");
            }
        }
        for phrase in [
            format!("rests on the island for {OPEN_MS} ms"),
            format!("Closes {CLOSE_MS} ms after the pointer leaves"),
            format!("for {} s when the item carries a prompt, {} s otherwise", HOLD_MS / 1000, LINGER_MS / 1000),
            format!("It holds for {} s, or for as long as the pointer is on it", HOLD_MS / 1000),
            format!("holding a merged island for {SPLIT_MS} ms"),
            format!("one turn every {} s", island::ARC_TURN_MS as f32 / 1000.0),
        ] {
            assert!(dock.contains(&phrase), "DOCK.md no longer says \"{phrase}\": make it match the code");
        }
    }

    #[test]
    fn screenshot_overlays_are_not_fullscreen_apps() {
        assert!(capture_overlay("snippingtool.exe"));
        assert!(capture_overlay("screenclippinghost.exe"));
        assert!(!capture_overlay("chrome.exe"));
        assert!(!capture_overlay("vlc.exe"));
        assert!(!capture_overlay("dota2.exe"));
        assert!(!capture_overlay(""));
    }

    #[test]
    fn a_screen_leaving_fullscreen_is_heard_while_a_screenshot_overlay_is_in_front() {
        assert!(overlay_rising(true, "snippingtool.exe"));
        assert!(!overlay_rising(false, "snippingtool.exe"), "the dock stayed hidden after the app left fullscreen");
        assert!(!overlay_rising(true, "dota2.exe"));
    }

    #[test]
    fn only_a_cursor_that_moved_hovers_a_marble() {
        let mut seen = POINT { x: 3000, y: 2130 };
        assert!(!moved(&mut seen, POINT { x: 3000, y: 2130 }), "a marble slid under a parked cursor");
        assert!(moved(&mut seen, POINT { x: 3001, y: 2130 }));
        assert!(!moved(&mut seen, POINT { x: 3001, y: 2130 }), "the same spot twice is still parked");
        assert!(moved(&mut seen, POINT { x: 3000, y: 2130 }), "coming back to an old spot is a move");
    }

    #[test]
    fn calendar_text_stays_out_of_the_log() {
        let status = Status::new(Tone::Attention, vec![Part::Title("Salary review".into())]);
        let merged = vec!["claude".to_string(), "calendar".to_string()];
        assert_eq!(logged(&merged, &status), "Attention [calendar text not logged]");
        assert!(logged(&["claude".to_string()], &status).contains("Salary review"));
    }
}
