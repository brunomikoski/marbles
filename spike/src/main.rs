#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! note {
    ($($arg:tt)*) => { $crate::write_note(format!($($arg)*)) };
}

mod capture;
mod card;
mod catalog;
mod clock;
mod control;
mod desktop;
mod draw;
mod fetch;
mod gap;
mod glass;
mod group;
mod inbox;
mod integrations;
mod island;
mod menu;
mod morph;
mod paste;
mod popup;
mod presence;
mod process;
mod quiet;
mod refract;
mod settings;
mod sheet;
mod stage;
mod status;
mod taskbar;
mod tray;
mod zone;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, PtInRect, SetWindowRgn, RGN_OR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ShellExecuteW, ABM_NEW, ABM_REMOVE, ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_STATECHANGE,
    APPBARDATA, NIM_ADD, NIM_MODIFY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ASFW_ANY,
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindow, GetWindowRect, GetWindowThreadProcessId, IsChild, KillTimer, LoadCursorW,
    PeekMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetLayeredWindowAttributes,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CHILDID_SELF, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND, GW_HWNDPREV, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA, MA_NOACTIVATE, MSG,
    OBJID_WINDOW, PM_REMOVE, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_KEYDOWN, WM_MOUSEWHEEL, WM_RBUTTONDOWN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNORMAL,
    WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_QUIT,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WNDPROC, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{Compositor, ContainerVisual};

use serde_json::{Map, Value};

use card::{Card, Content, Hit};
use draw::Painter;
use gap::{Gap, Scanner};
use inbox::Letter;
use fetch::Fetcher;
use integrations::antigravity::Antigravity;
use integrations::calendar::Calendar;
use integrations::claude::Claude;
use integrations::clocks::Clocks;
use integrations::custom::{self, Merge};
use integrations::demo::Demo;
use integrations::markets::Markets;
use integrations::sim::Sim;
use group::Lane;
use island::{Form, Island};
use menu::Answer;
use popup::{Key, Popup};
use presence::{Presence, PRESENCE_MSG};
use quiet::Quiet;
use sheet::{SettingsSheet, Tab};
use stage::{Place, Stage, CAPTURE_MSG};
use status::{Action, Integration, Item, Outcome, Part, Status, Tone};
use taskbar::Taskbar;
use tray::TRAY_MSG;

const APPBAR_MSG: u32 = WM_APP + 1;
const INBOX_MSG: u32 = WM_APP + 3;
const FETCH_MSG: u32 = WM_APP + 4;
// windows-rs only exports this from the heavy Win32_UI_Controls feature.
const WM_MOUSELEAVE: u32 = 0x02A3;
const LAYOUT_TIMER: usize = 2;
const WATCH_TIMER: usize = 3;
const TOP_TIMER: usize = 4;
const WAKE_TIMER: usize = 5;
const SETTLE_TIMER: usize = 6;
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
const HIDE_MS: u32 = 160;
const LAYOUT_DEBOUNCE_MS: u32 = 300;
const WATCH_QUIET_MS: u32 = 200;
const WATCH_MAX: Duration = Duration::from_millis(1000);
const TOP_SOON_MS: u32 = 300;
// Windows raises no event when another window moves above ours, and the taskbar sometimes rises with no click,
// so this slow check backs up the checks that follow every foreground and taskbar event.
const TOP_FALLBACK_MS: u32 = 5000;
const SETTLE_MS: u32 = 700;
const WAKE_SLACK_MS: u32 = 20;
const TIMER_MAX_MS: u128 = 0x7FFF_FFFF;
const FRAME: Duration = Duration::from_millis(16);
const LOG_FILE: &str = "log";
const STATE_FILE: &str = "state.json";
const CAPTURE_OVERLAYS: [&str; 2] = ["snippingtool.exe", "screenclippinghost.exe"];

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn data_path(kind: &str) -> Option<PathBuf> {
    let name = match std::env::var("SMART_DOCK_PORT") {
        Ok(port) => format!("island-spike.{port}.{kind}"),
        Err(_) => format!("island-spike.{kind}"),
    };
    std::env::current_exe().ok().map(|exe| exe.with_file_name(name))
}

fn restore(sources: &mut [Box<dyn Integration>]) {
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

fn refraction_wanted(saved: &Value) -> bool {
    saved[settings::DOCK]["refraction"].as_bool().unwrap_or(true)
}

fn write_note(text: String) {
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    let line = format!("{ms:>7} {text}\n");
    eprint!("{line}");
    let Some(path) = data_path(LOG_FILE) else {
        return;
    };
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Slot {
    form: Form,
    along: i32,
    length: i32,
}

struct App {
    hwnd: HWND,
    comp: Compositor,
    stage: Stage,
    scanner: Scanner,
    bar: Taskbar,
    thickness: i32,
    gap: Option<Gap>,
    slot: Option<Slot>,
    pending: Option<Slot>,
    lanes: Vec<Lane>,
    layout: Vec<Vec<String>>,
    pinned: Vec<String>,
    presence: Presence,
    focus: usize,
    arranged: bool,
    painter: Rc<Painter>,
    capsule: f32,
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
    since: HashMap<String, Instant>,
    alerted: bool,
    counting: bool,
    outcome: Option<Outcome>,
    turn: usize,
    cycling: bool,
    rotating: bool,
    over_island: bool,
    over_card: bool,
    handing: Option<Handoff>,
    inbox: Option<Receiver<Letter>>,
    hook: HWINEVENTHOOK,
    fullscreen: bool,
    shown: bool,
    paused: bool,
    drops: u32,
    nudged: Option<Instant>,
    top_after: u32,
    hit_rects: Vec<RECT>,
}

impl App {
    fn tick(&mut self) -> Result<()> {
        let islands: Vec<(&str, &Island)> = self.lanes.iter().map(|lane| (lane.key(), &lane.island)).collect();
        self.stage.tick(&islands, &self.card)?;
        self.popup.tick()?;
        self.sheet.tick()
    }

    fn follow(&mut self) -> Result<()> {
        let rect = self.bar.rect()?;
        if self.bar.thickness(&rect) != self.thickness {
            schedule_layout(self.hwnd);
        }
        let slot = match self.slot {
            Some(slot) if !self.fullscreen && self.bar.visible(&rect) => slot,
            _ => {
                if self.shown {
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                    }
                    self.shown = false;
                    self.over_island = false;
                    let _ = self.stage.hover(None);
                    self.close_card()?;
                    self.stage.hide();
                    self.stop(WAKE_TIMER);
                    self.stop(TOP_TIMER);
                    note!("hidden: fullscreen={} slot={:?} bar={rect:?}", self.fullscreen, self.slot);
                }
                return Ok(());
            }
        };
        let r = self.bar.place(&rect, slot.along, slot.length);
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        let widths: Vec<f32> = self.lanes.iter().map(|lane| lane.island.width()).collect();
        let rects = pill_rects(
            slot.length,
            self.bar.thickness(&rect),
            self.bar.horizontal(),
            slot.form == Form::Compact,
            &widths,
            morph::SPACE * self.bar.scale,
        );
        if rects != self.hit_rects {
            apply_hit_region(self.hwnd, &rects);
            self.hit_rects = rects;
        }
        let centred = slot.form == Form::Compact;
        self.stage.place(&self.bar, &rect, Place { along: slot.along, length: slot.length, centred })?;
        if self.card.open {
            let landing = self.stage.landing(self.card.size());
            self.card.open_at(landing)?;
        }
        if !self.shown {
            self.shown = true;
            note!("shown at {r:?}");
            self.check_top(TOP_FALLBACK_MS);
            return self.refresh();
        }
        Ok(())
    }

    fn relayout(&mut self) -> Result<()> {
        let bar = Taskbar::find()?;
        if bar.hwnd != self.bar.hwnd {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
            self.hook = hook_bar(&bar);
        }
        let rect = bar.rect()?;
        let rebuild = bar.scale != self.bar.scale || bar.light != self.bar.light || capsule(&bar, &rect) != self.capsule;
        self.bar = bar;
        self.thickness = self.bar.thickness(&rect);
        if rebuild {
            self.capsule = capsule(&self.bar, &rect);
            self.painter = Rc::new(Painter::new(&self.comp, self.bar.scale)?);
            for lane in &mut self.lanes {
                let quiet = lane.island.quiet;
                let status = lane.island.status().clone();
                lane.island = Island::new(&self.comp, self.painter.clone(), self.bar.scale, self.capsule, status, self.bar.light)?;
                lane.island.quiet = quiet;
            }
            self.popup.rescale(self.painter.clone(), self.bar.scale, self.bar.light)?;
            self.sheet.rescale(self.painter.clone(), self.bar.scale, self.bar.light)?;
            self.card.rescale(self.painter.clone(), self.bar.scale, self.bar.light)?;
            self.stage.rebuild(self.bar.scale, self.capsule, self.bar.light)?;
            self.seat()?;
            tray::show(self.hwnd, NIM_MODIFY, &self.bar);
            self.slot = None;
            self.pending = None;
            note!("rebuilt island: scale={} light={} capsule={} px", self.bar.scale, self.bar.light, self.capsule);
        }
        self.gap = scan(&self.bar, &self.scanner, self.capsule)?;
        note!("layout edge={:?} autohide={} bar={rect:?} gap={:?}", self.bar.edge, self.bar.autohide, self.gap);
        self.place(self.statuses())
    }

    fn statuses(&self) -> Vec<Status> {
        self.lanes.iter().map(|lane| lane.island.status().clone()).collect()
    }

    fn place(&mut self, statuses: Vec<Status>) -> Result<()> {
        if self.lanes.is_empty() {
            self.slot = None;
            self.pending = None;
            self.stage.fit(&[]);
            return self.follow();
        }
        let mut wide = 0.0;
        for (lane, status) in self.lanes.iter().zip(&statuses) {
            wide += lane.island.wide_width(status)?;
        }
        let count = self.lanes.len() as f32;
        let space = morph::SPACE * self.bar.scale * (count - 1.0).max(0.0);
        let target = slot_for(&self.bar, self.gap, wide + space, self.capsule * count + space);
        self.pending = None;
        let window = match (self.slot, target) {
            (Some(now), Some(next))
                if next.form == now.form && next.length < now.length && next.along + next.length == now.along + now.length =>
            {
                self.pending = Some(next);
                unsafe { SetTimer(Some(self.hwnd), SETTLE_TIMER, SETTLE_MS, None) };
                Some(Slot { form: next.form, ..now })
            }
            _ => target,
        };
        self.slot = window;
        let form = window.map_or(Form::Compact, |slot| slot.form);
        let mut row = Vec::new();
        let mut tints = Vec::new();
        for (lane, status) in self.lanes.iter_mut().zip(statuses) {
            tints.push((lane.key().to_string(), island::tint(status.tone)));
            lane.island.show(status, form)?;
            row.push((lane.key().to_string(), lane.island.width()));
        }
        self.stage.fit(&row);
        for (key, tint) in tints {
            self.stage.tint(&key, tint);
        }
        self.follow()
    }

    fn lane_at(&self, x: f32, y: f32) -> Option<usize> {
        let slot = self.slot?;
        let mut along = x;
        if !self.bar.horizontal() {
            along = y;
        }
        let space = morph::SPACE * self.bar.scale;
        let widths: Vec<f32> = self.lanes.iter().map(|lane| lane.island.width()).collect();
        let total = widths.iter().sum::<f32>() + space * (widths.len() as f32 - 1.0).max(0.0);
        let mut edge = slot.length as f32 - total;
        if slot.form == Form::Compact {
            edge = (slot.length as f32 - total) / 2.0;
        }
        for (at, width) in widths.iter().enumerate() {
            edge += width + space / 2.0;
            if along < edge {
                return Some(at);
            }
            edge += space / 2.0;
        }
        self.lanes.len().checked_sub(1)
    }

    fn settle(&mut self) -> Result<()> {
        let Some(next) = self.pending.take() else {
            return Ok(());
        };
        self.slot = Some(next);
        self.follow()
    }

    fn nudge(&mut self) -> Result<()> {
        self.check_top(TOP_SOON_MS);
        if self.fullscreen {
            return Ok(());
        }
        let now = Instant::now();
        let first = *self.nudged.get_or_insert(now);
        if now - first >= WATCH_MAX {
            return Ok(());
        }
        unsafe { SetTimer(Some(self.hwnd), WATCH_TIMER, WATCH_QUIET_MS, None) };
        Ok(())
    }

    fn watch(&mut self) -> Result<()> {
        self.nudged = None;
        if self.fullscreen {
            return Ok(());
        }
        let started = Instant::now();
        let gap = scan(&self.bar, &self.scanner, self.capsule)?;
        if gap == self.gap {
            return Ok(());
        }
        note!("gap changed: {:?} -> {gap:?} (scan {} ms)", self.gap, started.elapsed().as_millis());
        self.gap = gap;
        self.place(self.statuses())
    }

    fn content(&self, now: Instant) -> Content {
        self.lane_content(self.focus, now, self.alerted)
    }

    fn choice(&self, members: &[usize], now: Instant) -> Choice {
        let mut statuses = Vec::new();
        let mut key = None;
        let mut rotating = false;
        for &index in members {
            let source = &self.sources[index];
            if source.widget() {
                let pages = source.pages(now);
                if pages.len() > 1 {
                    rotating = true;
                }
                let page = pages.get(self.turn % pages.len().max(1)).cloned().unwrap_or_else(|| source.idle(now));
                statuses.push(page);
                continue;
            }
            let mut items = source.items(now);
            items.sort_by_key(Item::rank);
            let choice = choose(&items, source.idle(now), self.turn);
            rotating |= choice.rotating;
            if key.is_none() {
                key = choice.key.map(|key| format!("{}|{key}", source.id()));
            }
            statuses.push(choice.status);
        }
        if statuses.len() == 1 {
            return Choice { status: statuses.remove(0), key, rotating };
        }
        Choice { status: Status::join(statuses), key, rotating }
    }

    fn refresh(&mut self) -> Result<()> {
        let now = Instant::now();
        self.leave(now)?;
        self.project()?;
        let choices: Vec<Choice> = (0..self.lanes.len()).map(|lane| self.choice(&self.members(lane), now)).collect();
        let shown: Vec<usize> = (0..self.lanes.len()).flat_map(|lane| self.members(lane)).collect();
        let wake = self
            .sources
            .iter()
            .enumerate()
            .filter(|(index, source)| !source.widget() || shown.contains(index))
            .filter_map(|(_, source)| source.wake(now))
            .min();
        let mut asking = Vec::new();
        let mut calling = None;
        for lane in 0..self.lanes.len() {
            for index in self.members(lane) {
                let source = &self.sources[index];
                for item in source.items(now) {
                    if item.status.tone != Tone::Attention {
                        continue;
                    }
                    let key = format!("{}|{}", source.id(), item.key);
                    if calling.is_none() && !self.asking.contains(&key) {
                        calling = Some(lane);
                    }
                    asking.push(key);
                }
            }
        }
        self.asking = group::queue(&self.asking, asking);
        let queue = &self.asking;
        self.since.retain(|key, _| queue.contains(key));
        for key in queue {
            self.since.entry(key.clone()).or_insert(now);
        }
        self.cycling = choices.iter().any(|choice| choice.rotating);
        for (lane, choice) in self.lanes.iter_mut().zip(&choices) {
            lane.current = choice.key.clone();
        }
        self.sync_rotation();
        if !self.shown {
            self.stop(WAKE_TIMER);
            self.stop(FETCH_TIMER);
            return Ok(());
        }
        self.fetch(&shown, now);
        match wake {
            Some(after) => {
                let delay = after.as_millis().min(TIMER_MAX_MS) as u32 + WAKE_SLACK_MS;
                unsafe { SetTimer(Some(self.hwnd), WAKE_TIMER, delay, None) };
            }
            None => self.stop(WAKE_TIMER),
        }
        if self.card.open && self.outcome.is_none() {
            let held = self.card.holds();
            let size = self.card.size();
            self.card.show(self.content(now))?;
            if self.card.size() != size {
                let landing = self.stage.open(self.card.size());
                self.card.open_at(landing)?;
            }
            if held && !self.card.holds() {
                self.linger(CLOSE_MS);
            }
            self.count();
        }
        let statuses: Vec<Status> = choices.into_iter().map(|choice| choice.status).collect();
        let mut changed = std::mem::take(&mut self.arranged);
        for (lane, status) in self.lanes.iter_mut().zip(&statuses) {
            if *status == *lane.island.status() {
                continue;
            }
            changed = true;
            if !status.alerts() {
                note!("{} {}", lane.key(), status.summary());
                continue;
            }
            let quiet = Quiet::read();
            lane.island.quiet = self.paused || quiet.quiet();
            let mode = if lane.island.quiet { "quiet: colour only, no auto-rise, no pulse" } else { "normal: auto-rise and pulse" };
            note!("{} {} {quiet:?} paused={} -> {mode}", lane.key(), status.summary(), self.paused);
        }
        if changed {
            self.place(statuses)?;
        }
        let Some(lane) = calling else {
            return Ok(());
        };
        if self.paused || Quiet::read().quiet() {
            return Ok(());
        }
        self.summon(lane)
    }

    fn summon(&mut self, lane: usize) -> Result<()> {
        self.alerted = true;
        if self.card.open && lane != self.focus {
            return self.hand_over(Handoff { lane, hovered: false });
        }
        self.point(lane);
        self.open_card()?;
        self.linger_open();
        Ok(())
    }

    fn linger_open(&self) {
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
        self.card.hover(None)?;
        self.card.close();
        self.card.hide();
        self.stage.hand_over();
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
            self.stage.close();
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
            other = true;
            if route == "settings" {
                reply.send(self.settings_reply(&path, &body));
                continue;
            }
            if route == "dock" {
                match self.menu_route(&path)? {
                    Some(Answer::Now(text)) => reply.send(text),
                    Some(Answer::State) => asked.push(reply),
                    None if self.control(&path)? => asked.push(reply),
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
        while let Some(index) = self.sources.iter().position(|source| source.gone(now)) {
            note!("{} left", self.sources[index].id());
            self.sources.remove(index);
            left = true;
        }
        if !left {
            return Ok(());
        }
        self.arrange(self.plan())
    }

    fn sync_rotation(&mut self) {
        let held = self.over_island || self.card.open;
        self.rotate(self.cycling && self.shown && !held);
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
        if self.slot.is_none() {
            return Ok(());
        }
        if !self.shown {
            return Ok(());
        }
        if self.lanes.is_empty() {
            return Ok(());
        }
        self.handing = None;
        self.stop(HANDOFF_TIMER);
        self.settle_outcome();
        let content = self.content(Instant::now());
        let rows = content.items().len();
        self.card.show(content)?;
        let was = self.card.open;
        self.point(self.focus);
        let landing = self.stage.open(self.card.size());
        self.card.open_at(landing)?;
        if !was {
            note!("card open: {rows} items, question {}", self.card.waiting());
        }
        self.sync_rotation();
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
            self.stage.close();
        }
        if !self.card.open {
            return Ok(());
        }
        self.card.close();
        self.stage.close();
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOSE_TIMER);
            SetTimer(Some(self.hwnd), HIDE_TIMER, HIDE_MS, None);
        }
        note!("card closed");
        self.sync_rotation();
        self.count();
        Ok(())
    }

    fn settle_outcome(&mut self) {
        self.outcome = None;
        self.stop(SWAP_TIMER);
        self.stop(RESULT_TIMER);
    }

    fn waits(&self) -> bool {
        let items = self.content(Instant::now()).items();
        items.iter().any(|item| item.ask.as_ref().is_some_and(|ask| !ask.options.is_empty()))
    }

    fn resolve(&mut self, outcome: Outcome) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        note!("card shows the answer: {}", outcome.title);
        self.outcome = Some(outcome);
        self.card.hover(None)?;
        self.stop(CLOSE_TIMER);
        self.stage.dim();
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
        let landing = self.stage.open(self.card.size());
        self.card.open_at(landing)?;
        self.count();
        unsafe { SetTimer(Some(self.hwnd), RESULT_TIMER, RESULT_MS, None) };
        Ok(())
    }

    fn count(&mut self) {
        let on = self.card.open && self.card.waiting();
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
        let _ = self.stage.hover(None);
        false
    }

    fn pointer_on(&self) -> bool {
        let cursor = menu::cursor();
        if covers(self.hwnd, cursor) {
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

    fn hover_island(&mut self, x: f32, y: f32) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOSE_TIMER);
        }
        let cursor = menu::cursor();
        self.stage.hover(Some((cursor.x, cursor.y)))?;
        track(self.hwnd);
        if !self.over_island {
            self.over_island = true;
            self.sync_rotation();
        }
        let under = self.lane_at(x, y).unwrap_or(self.focus);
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
            self.stage.hover(None)?;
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
        let cursor = menu::cursor();
        self.stage.hover(Some((cursor.x, cursor.y)))?;
        track(self.card.hwnd());
        self.over_card = true;
        self.card.hover(Some((x, y)))
    }

    fn press_card(&mut self, x: f32, y: f32) -> Result<()> {
        if !self.card.open {
            return Ok(());
        }
        self.card.press(Some((x, y)))
    }

    fn leave_card(&mut self) -> Result<()> {
        self.over_card = false;
        if !self.over_island {
            self.stage.hover(None)?;
        }
        self.card.press(None)?;
        self.card.hover(None)?;
        self.linger(CLOSE_MS);
        Ok(())
    }

    fn click_island(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), OPEN_TIMER);
        }
        if self.popup.is_open() || self.sheet.is_open() {
            self.popup.close(true);
            self.sheet.close(true);
            return Ok(());
        }
        let Some(key) = self.lanes.get(self.focus).and_then(|lane| lane.current.clone()) else {
            if self.card.open {
                return self.close_card();
            }
            return self.open_card();
        };
        self.close_card()?;
        self.open(&key)
    }

    fn click_card(&mut self, x: f32, y: f32) -> Result<()> {
        if !self.card.open {
            note!("card click {x},{y} while closed");
            return Ok(());
        }
        self.card.press(None)?;
        match self.card.hit(x, y) {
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
                self.close_card()?;
                self.open(&key)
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
            Hit::Gear => self.open_gear(),
        }
    }

    fn open(&mut self, key: &str) -> Result<()> {
        let (source, key) = self.route(key);
        let action = self.sources[source].open(key, Instant::now());
        perform(self.hwnd, &action);
        self.refresh()
    }

    pub(crate) fn refract(&mut self, on: bool) -> Result<()> {
        self.stage.refraction(on)?;
        note!("glass refraction: wanted {on}, running {}", self.stage.refracting());
        self.keep();
        Ok(())
    }

    fn check_top(&mut self, after: u32) {
        if !self.shown {
            return;
        }
        self.top_after = after;
        unsafe { SetTimer(Some(self.hwnd), TOP_TIMER, after, None) };
    }

    fn keep_on_top(&mut self) -> Result<()> {
        let after = self.top_after;
        self.stop(TOP_TIMER);
        self.check_top(TOP_FALLBACK_MS);
        if !self.shown || !self.below_taskbar() {
            return Ok(());
        }
        self.drops += 1;
        note!("island was below the taskbar: re-raised (drop {}, {after} ms check)", self.drops);
        self.raise()
    }

    fn below_taskbar(&self) -> bool {
        let mut current = self.hwnd;
        for _ in 0..1024 {
            let Ok(above) = (unsafe { GetWindow(current, GW_HWNDPREV) }) else {
                return false;
            };
            if above == self.bar.hwnd {
                return true;
            }
            current = above;
        }
        false
    }

    fn raise(&self) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        self.stage.raise()?;
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
    }

    fn timer(&mut self, id: usize) -> Result<()> {
        match id {
            LAYOUT_TIMER => {
                self.stop(id);
                self.relayout()
            }
            WAKE_TIMER | FETCH_TIMER => {
                self.stop(id);
                self.refresh()
            }
            SETTLE_TIMER => {
                self.stop(id);
                self.settle()
            }
            HANDOFF_TIMER => {
                self.stop(id);
                self.handed()
            }
            OPEN_TIMER => {
                self.stop(id);
                if !self.over_island {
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
            CHIP_TIMER => self.card.wait(Instant::now()),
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
                self.watch()
            }
            TOP_TIMER => self.keep_on_top(),
            _ => Ok(()),
        }
    }

    fn stop(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    fn appbar_notice(&mut self, notice: u32, on: bool) -> Result<()> {
        match notice {
            ABN_FULLSCREENAPP => {
                let front = front_image().unwrap_or_default();
                note!("fullscreen app: {on} ({front})");
                if capture_overlay(&front) {
                    return Ok(());
                }
                self.fullscreen = on;
                if !on {
                    self.watch()?;
                }
                self.follow()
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
    key: Option<String>,
    rotating: bool,
}

fn choose(items: &[Item], idle: Status, turn: usize) -> Choice {
    let Some(first) = items.first() else {
        return Choice { status: idle.conform(), key: None, rotating: false };
    };
    let top: Vec<&Item> = items.iter().take_while(|item| item.rank() == first.rank()).collect();
    let pick = top[turn % top.len()];
    let mut status = pick.status.clone().conform();
    if items.len() > 1 {
        status.parts.push(Part::Count(items.len() - 1));
    }
    Choice { status, key: Some(pick.key.clone()), rotating: top.len() > 1 }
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

fn pick_start() -> Option<String> {
    std::env::args().skip(1).find_map(|arg| match arg.as_str() {
        "demo" => Some("demo".to_string()),
        _ => arg.strip_prefix("show=").map(str::to_string),
    })
}

fn perform(hwnd: HWND, action: &Action) {
    match action {
        Action::None => {}
        Action::Open(url) => {
            note!("open {url}");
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

fn capsule(bar: &Taskbar, rect: &RECT) -> f32 {
    let full = (32.0 * bar.scale).round();
    let room = bar.thickness(rect) as f32 - (8.0 * bar.scale).round();
    full.min(room)
}

fn margin(bar: &Taskbar) -> i32 {
    (12.0 * bar.scale).round() as i32
}

fn scan(bar: &Taskbar, scanner: &Scanner, height: f32) -> Result<Option<Gap>> {
    bar.gap(scanner, height as i32 + margin(bar) * 2)
}

fn slot_for(bar: &Taskbar, gap: Option<Gap>, wide: f32, compact: f32) -> Option<Slot> {
    let gap = gap?;
    let margin = margin(bar);
    let wide = wide.ceil() as i32;
    let compact = compact.ceil() as i32;
    let room = gap.end - gap.start - margin * 2;
    let form = if bar.horizontal() && room >= wide { Form::Wide } else { Form::Compact };
    let length = match form {
        Form::Wide => wide,
        Form::Compact => compact,
    };
    Some(Slot { form, along: gap.end - margin - length, length })
}

fn pill_rects(length: i32, thickness: i32, horizontal: bool, compact: bool, widths: &[f32], space: f32) -> Vec<RECT> {
    if widths.is_empty() || length <= 0 || thickness <= 0 {
        return Vec::new();
    }
    let total = widths.iter().sum::<f32>() + space * (widths.len() as f32 - 1.0).max(0.0);
    let mut cursor = if compact { (length as f32 - total) / 2.0 } else { length as f32 - total };
    let mut rects = Vec::with_capacity(widths.len());
    for &width in widths {
        let start = cursor.floor().max(0.0) as i32;
        let end = (cursor + width).ceil().min(length as f32) as i32;
        if end > start {
            let rect = if horizontal {
                RECT { left: start, top: 0, right: end, bottom: thickness }
            } else {
                RECT { left: 0, top: start, right: thickness, bottom: end }
            };
            rects.push(rect);
        }
        cursor += width + space;
    }
    rects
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
            .and_then(|app| app.as_ref().map(|app| app.stage.busy() || app.popup.busy() || app.sheet.busy()))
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
    });
}

fn schedule_layout(hwnd: HWND) {
    unsafe { SetTimer(Some(hwnd), LAYOUT_TIMER, LAYOUT_DEBOUNCE_MS, None) };
}

fn track(hwnd: HWND) {
    let mut event = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut event);
    }
}

fn point_of(lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
    (x as f32, y as f32)
}

fn appbar(hwnd: HWND, message: u32) {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uCallbackMessage: APPBAR_MSG,
        ..Default::default()
    };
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

fn hook_bar(bar: &Taskbar) -> HWINEVENTHOOK {
    unsafe {
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_event),
            bar.pid(),
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    }
}

fn front_image() -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    process::image(pid)
}

fn capture_overlay(image: &str) -> bool {
    CAPTURE_OVERLAYS.contains(&image)
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        paste::front(pid);
        with_app(|app| {
            app.check_top(TOP_SOON_MS);
            app.raise()?;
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
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    with_app(|app| {
        if hwnd == app.bar.hwnd {
            return app.follow();
        }
        if !unsafe { IsChild(app.bar.hwnd, hwnd) }.as_bool() {
            return Ok(());
        }
        app.nudge()
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            let (x, y) = point_of(lparam);
            with_app(|app| app.hover_island(x, y));
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_app(App::leave_island);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            with_app(App::click_island);
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            with_app(|app| app.open_menu(menu::cursor()));
            return LRESULT(0);
        }
        TRAY_MSG => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP {
                with_app(|app| app.open_app_settings(Tab::Integrations));
            } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                with_app(|app| app.open_menu(menu::cursor()));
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
        PRESENCE_MSG => {
            with_app(|app| {
                app.presence.scan();
                note!("an app with an island closed; running now: {:?}", app.presence.names());
                app.refresh()
            });
            return LRESULT(0);
        }
        WM_TIMER => {
            with_app(|app| app.timer(wparam.0));
            return LRESULT(0);
        }
        APPBAR_MSG => {
            with_app(|app| app.appbar_notice(wparam.0 as u32, lparam.0 != 0));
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
            appbar(hwnd, ABM_REMOVE);
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    if msg == TASKBAR_CREATED.with(Cell::get) {
        note!("explorer restarted: re-register and relayout");
        appbar(hwnd, ABM_REMOVE);
        appbar(hwnd, ABM_NEW);
        with_app(|app| {
            tray::show(hwnd, NIM_ADD, &app.bar);
            Ok(())
        });
        schedule_layout(hwnd);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn stage_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == CAPTURE_MSG {
        with_app(|app| {
            app.stage.captured();
            Ok(())
        });
        return LRESULT(0);
    }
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
                if app.sheet.press(x, y) {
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
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            with_app(|app| app.sheet.wheel(delta));
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            with_app(|app| app.sheet_key(wparam.0));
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
            return Err(windows::core::Error::from_win32());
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

    let bar = Taskbar::find()?;
    let rect = bar.rect()?;
    note!(
        "start edge={:?} autohide={} scale={} bar={rect:?} monitor={:?} {:?}",
        bar.edge,
        bar.autohide,
        bar.scale,
        bar.monitor,
        Quiet::read()
    );
    let comp = Compositor::new()?;
    let scanner = Scanner::new()?;

    let owned = std::env::args().any(|a| a == "owned");
    let stage_hwnd =
        create_window(w!("IslandSpikeStage"), Some(stage_proc), None, WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT)?;
    unsafe { SetLayeredWindowAttributes(stage_hwnd, COLORREF(0), 255, LWA_ALPHA)? };
    let (target, root) = host(&comp, stage_hwnd)?;
    let hwnd = create_window(w!("IslandSpike"), Some(wndproc), owned.then_some(bar.hwnd), WS_EX_NOACTIVATE)?;
    let card_hwnd = create_window(w!("IslandSpikeCard"), Some(card_proc), None, WS_EX_NOACTIVATE)?;
    let menu_hwnd = create_window(w!("IslandSpikeMenu"), Some(menu_proc), None, WINDOW_EX_STYLE(0))?;
    let (menu_target, menu_root) = host(&comp, menu_hwnd)?;
    let sheet_hwnd = create_window(w!("IslandSpikeSettings"), Some(sheet_proc), None, WINDOW_EX_STYLE(0))?;
    let (sheet_target, sheet_root) = host(&comp, sheet_hwnd)?;

    let mut sources: Vec<Box<dyn Integration>> = vec![
        Box::new(Claude::default()),
        Box::new(Antigravity::default()),
        Box::new(Clocks::new()),
        Box::new(Calendar::new()),
        Box::new(Markets::new()),
        Box::new(Demo::new()),
        Box::new(Sim::default()),
    ];
    let packages = catalog::load_packages(&mut sources, Instant::now());
    restore(&mut sources);
    let saved = settings::load();
    settings::apply(sources.iter_mut(), &saved);
    let watched = watched(&sources);
    let mut plan = group::load(&saved);
    let auto_detect = saved[settings::DOCK]["auto_detect"].as_bool().unwrap_or(true);
    if let Some(id) = pick_start() {
        if group::of(&plan, &id).is_none() {
            plan.push(vec![id]);
        }
    }
    let inbox = match inbox::start(hwnd, INBOX_MSG) {
        Ok((receiver, post)) => {
            note!("inbox listening on 127.0.0.1:{}", inbox::port());
            desktop::watch(post);
            Some(receiver)
        }
        Err(e) => {
            note!("inbox off: {e}");
            None
        }
    };

    let started = Instant::now();
    let height = capsule(&bar, &rect);
    let painter = Rc::new(Painter::new(&comp, bar.scale)?);
    let popup = Popup::new(&comp, menu_hwnd, menu_target, menu_root, painter.clone(), bar.scale, bar.light)?;
    let sheet = SettingsSheet::new(&comp, sheet_hwnd, sheet_target, sheet_root, painter.clone(), bar.scale, bar.light)?;
    let card = Card::new(&comp, card_hwnd, painter.clone(), bar.scale, bar.light)?;
    let stage = Stage::new(
        &comp,
        stage_hwnd,
        target,
        root,
        stage::Look { scale: bar.scale, stem: height, refract: refraction_wanted(&saved), light: bar.light },
    )?;
    let gap = scan(&bar, &scanner, height)?;
    note!("window owned={owned} capsule={height} px gap={gap:?} build {} ms", started.elapsed().as_millis());

    appbar(hwnd, ABM_NEW);
    tray::show(hwnd, NIM_ADD, &bar);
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
    let hook = hook_bar(&bar);
    let presence = Presence::new(hwnd, watched);
    let detected = catalog::detect_installed(|exe| presence.running(exe));
    let first_run = saved[settings::DOCK]["lanes"].is_null() && saved[settings::DOCK]["groups"].is_null();
    if auto_detect && first_run && std::env::var("SMART_DOCK_PORT").is_err() {
        let added = catalog::auto_setup(&detected, &mut plan);
        if !added.is_empty() {
            note!("first-run auto-setup enabled: {added:?}");
        }
    }
    let thickness = bar.thickness(&rect);

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            hwnd,
            comp,
            stage,
            scanner,
            bar,
            thickness,
            gap,
            slot: None,
            pending: None,
            lanes: Vec::new(),
            layout: Vec::new(),
            pinned: group::pinned(&saved),
            presence,
            focus: 0,
            arranged: false,
            painter,
            capsule: height,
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
            since: HashMap::new(),
            alerted: false,
            counting: false,
            outcome: None,
            turn: 0,
            cycling: false,
            rotating: false,
            over_island: false,
            over_card: false,
            handing: None,
            inbox,
            hook,
            fullscreen: false,
            shown: false,
            paused: false,
            drops: 0,
            nudged: None,
            top_after: TOP_FALLBACK_MS,
            hit_rects: Vec::new(),
        })
    });
    with_app(|app| {
        app.arrange(plan)?;
        app.place(app.statuses())?;
        app.refresh()
    });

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

fn main() {
    if let Err(e) = run() {
        note!("fatal: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn refraction_is_on_unless_turned_off() {
        assert!(refraction_wanted(&Value::Null));
        assert!(refraction_wanted(&json!({ "dock": { "groups": [] } })));
        assert!(!refraction_wanted(&json!({ "dock": { "refraction": false } })));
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
    fn hit_rects_exclude_empty_margin_and_gaps_between_islands() {
        let rects = pill_rects(300, 48, true, false, &[100.0, 80.0], 12.0);
        assert_eq!(
            rects,
            [
                RECT { left: 108, top: 0, right: 208, bottom: 48 },
                RECT { left: 220, top: 0, right: 300, bottom: 48 },
            ]
        );
        let vertical = pill_rects(120, 48, false, true, &[32.0, 32.0], 12.0);
        assert_eq!(
            vertical,
            [
                RECT { left: 0, top: 22, right: 48, bottom: 54 },
                RECT { left: 0, top: 66, right: 48, bottom: 98 },
            ]
        );
    }
}
