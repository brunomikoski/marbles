#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

macro_rules! note {
    ($($arg:tt)*) => { $crate::write_note(format!($($arg)*)) };
}

mod capture;
mod card;
mod clock;
mod control;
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
mod popup;
mod process;
mod quiet;
mod refract;
mod settings;
mod stage;
mod status;
mod taskbar;
mod zone;

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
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
    SHAppBarMessage, ShellExecuteW, Shell_NotifyIconW, ABM_NEW, ABM_REMOVE, ABN_FULLSCREENAPP, ABN_POSCHANGED,
    ABN_STATECHANGE, APPBARDATA, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindow, IsChild, KillTimer, LoadCursorW,
    LoadIconW, PeekMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetLayeredWindowAttributes,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CHILDID_SELF, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_SYSTEM_FOREGROUND, GW_HWNDPREV, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION, LWA_ALPHA, MA_NOACTIVATE, MSG,
    OBJID_WINDOW, PM_REMOVE, WA_INACTIVE, WM_ACTIVATE, WM_KEYDOWN, WM_RBUTTONDOWN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNORMAL,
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
use integrations::calendar::Calendar;
use integrations::claude::Claude;
use integrations::clocks::Clocks;
use integrations::custom::{self, Merge};
use integrations::demo::Demo;
use integrations::markets::Markets;
use integrations::sim::Sim;
use island::{Form, Island};
use menu::Answer;
use popup::{Key, Popup};
use quiet::Quiet;
use stage::{Place, Stage, CAPTURE_MSG};
use status::{Action, Integration, Item, Part, Status, Tone};
use taskbar::Taskbar;

const APPBAR_MSG: u32 = WM_APP + 1;
const TRAY_MSG: u32 = WM_APP + 2;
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
const ROTATE_MS: u32 = 5000;
const OPEN_MS: u32 = 300;
const CLOSE_MS: u32 = 400;
const LINGER_MS: u32 = 6000;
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
    island: Island,
    card: Card,
    popup: Popup,
    sources: Vec<Box<dyn Integration>>,
    active: usize,
    showing: usize,
    merge: Merge,
    groups: Vec<Vec<String>>,
    fetcher: Fetcher,
    current: Option<String>,
    asking: Vec<String>,
    turn: usize,
    cycling: bool,
    rotating: bool,
    over_island: bool,
    over_card: bool,
    inbox: Option<Receiver<Letter>>,
    hook: HWINEVENTHOOK,
    fullscreen: bool,
    shown: bool,
    paused: bool,
    drops: u32,
    nudged: Option<Instant>,
    top_after: u32,
}

impl App {
    fn tick(&mut self) -> Result<()> {
        self.stage.tick(&self.island, &self.card)?;
        self.popup.tick()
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
        let rebuild = bar.scale != self.bar.scale || capsule(&bar, &rect) != self.island.height();
        self.bar = bar;
        self.thickness = self.bar.thickness(&rect);
        let status = self.island.status().clone();
        if rebuild {
            let quiet = self.island.quiet;
            let (island, painter) = build(&self.comp, &self.bar, &rect, status.clone())?;
            self.island = island;
            self.island.quiet = quiet;
            self.popup.rescale(painter.clone(), self.bar.scale)?;
            self.card.rescale(painter, self.bar.scale)?;
            self.stage.rebuild(self.bar.scale, self.island.height())?;
            self.stage.hold(&self.island, &self.card)?;
            self.slot = None;
            self.pending = None;
            note!("rebuilt island: scale={} capsule={} px", self.bar.scale, self.island.height());
        }
        self.gap = scan(&self.bar, &self.scanner, self.island.height())?;
        note!("layout edge={:?} autohide={} bar={rect:?} gap={:?}", self.bar.edge, self.bar.autohide, self.gap);
        self.place(status)
    }

    fn place(&mut self, status: Status) -> Result<()> {
        let wide = self.island.wide_width(&status)?;
        let target = slot_for(&self.bar, self.gap, wide, self.island.height());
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
        let tint = island::tint(status.tone);
        self.island.show(status, form)?;
        self.stage.fit(self.island.width());
        self.stage.tint(tint);
        self.follow()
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
        let gap = scan(&self.bar, &self.scanner, self.island.height())?;
        if gap == self.gap {
            return Ok(());
        }
        note!("gap changed: {:?} -> {gap:?} (scan {} ms)", self.gap, started.elapsed().as_millis());
        self.gap = gap;
        let status = self.island.status().clone();
        self.place(status)
    }

    fn content(&self, now: Instant) -> Content {
        let members = self.members();
        if members.len() > 1 {
            return self.group_content(&members, now);
        }
        let source = &self.sources[self.showing];
        let mut items = source.items(now);
        items.sort_by_key(Item::rank);
        let mut head: Vec<Part> =
            source.idle(now).parts.into_iter().take(1).filter(|part| matches!(part, Part::Glyph(..))).collect();
        head.push(Part::Title(source.title().to_string()));
        Content { head, tail: source.header(now), items }
    }

    fn refresh(&mut self) -> Result<()> {
        let now = Instant::now();
        self.lead(now);
        let content = self.content(now);
        let source = &self.sources[self.showing];
        let id = source.id().to_string();
        let members = self.members();
        let choice = if source.widget() {
            let status = Status::join(members.iter().map(|&index| self.sources[index].idle(now)));
            Choice { status, key: None, rotating: false }
        } else {
            choose(&content.items, source.idle(now), self.turn)
        };
        let wake = self
            .sources
            .iter()
            .enumerate()
            .filter(|(index, source)| !source.widget() || members.contains(index))
            .filter_map(|(_, source)| source.wake(now))
            .min();
        let asking: Vec<String> =
            content.items.iter().filter(|item| item.status.tone == Tone::Attention).map(|item| item.key.clone()).collect();
        let arrived = asking.iter().any(|key| !self.asking.contains(key));
        self.asking = asking;
        self.cycling = choice.rotating;
        self.current = choice.key;
        self.sync_rotation();
        if !self.shown {
            self.stop(WAKE_TIMER);
            self.stop(FETCH_TIMER);
            return Ok(());
        }
        self.fetch(&members, now);
        match wake {
            Some(after) => {
                let delay = after.as_millis().min(TIMER_MAX_MS) as u32 + WAKE_SLACK_MS;
                unsafe { SetTimer(Some(self.hwnd), WAKE_TIMER, delay, None) };
            }
            None => self.stop(WAKE_TIMER),
        }
        if self.card.open {
            let held = self.card.holds();
            let size = self.card.size();
            self.card.show(content)?;
            if self.card.size() != size {
                let landing = self.stage.open(self.card.size());
                self.card.open_at(landing)?;
            }
            if held && !self.card.holds() {
                self.linger(CLOSE_MS);
            }
        }
        let status = choice.status;
        if status != *self.island.status() {
            if status.alerts() {
                let quiet = Quiet::read();
                self.island.quiet = self.paused || quiet.quiet();
                let mode = if self.island.quiet { "quiet: colour only, no auto-rise, no pulse" } else { "normal: auto-rise and pulse" };
                note!("{id} {} {quiet:?} paused={} -> {mode}", status.summary(), self.paused);
            } else {
                note!("{id} {}", status.summary());
            }
            self.place(status)?;
        }
        if arrived && !self.paused && !Quiet::read().quiet() {
            self.open_card()?;
            self.linger(LINGER_MS);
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

    fn lead(&mut self, now: Instant) {
        let before = self.sources[self.showing].id().to_string();
        self.leave(now);
        let ranks: Vec<Option<u8>> = self
            .sources
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let top = source.items(now).iter().map(Item::rank).min();
                if index != self.active {
                    return top;
                }
                top.or(Some(source.idle(now).tone.rank(false)))
            })
            .collect();
        self.showing = status::lead(&ranks, self.active);
        if self.sources[self.showing].id() == before {
            return;
        }
        self.turn = 0;
        note!("showing {}", self.sources[self.showing].id());
    }

    fn leave(&mut self, now: Instant) {
        while let Some(index) = self.sources.iter().position(|source| source.gone(now)) {
            note!("{} left", self.sources[index].id());
            self.sources.remove(index);
            self.active = shift(self.active, index);
        }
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
        let content = self.content(Instant::now());
        let rows = content.items.len();
        self.card.show(content)?;
        let was = self.card.open;
        let landing = self.stage.open(self.card.size());
        self.card.open_at(landing)?;
        if !was {
            note!("card open: {rows} items");
        }
        self.sync_rotation();
        Ok(())
    }

    fn close_card(&mut self) -> Result<()> {
        self.over_card = false;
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
        Ok(())
    }

    fn linger(&self, after: u32) {
        if !self.card.open {
            return;
        }
        unsafe { SetTimer(Some(self.hwnd), CLOSE_TIMER, after, None) };
    }

    fn hover_island(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), CLOSE_TIMER);
        }
        if !self.over_island {
            self.over_island = true;
            track(self.hwnd);
            self.sync_rotation();
        }
        if self.card.open {
            return Ok(());
        }
        if self.popup.is_open() {
            return Ok(());
        }
        unsafe { SetTimer(Some(self.hwnd), OPEN_TIMER, OPEN_MS, None) };
        Ok(())
    }

    fn leave_island(&mut self) -> Result<()> {
        self.over_island = false;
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
        if !self.over_card {
            self.over_card = true;
            track(self.card.hwnd());
        }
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
        self.card.press(None)?;
        self.card.hover(None)?;
        self.linger(CLOSE_MS);
        Ok(())
    }

    fn click_island(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), OPEN_TIMER);
        }
        if self.popup.is_open() {
            self.popup.close(true);
            return Ok(());
        }
        let Some(key) = self.current.clone() else {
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
                let (source, key) = self.route(&key);
                self.sources[source].answer(key, index, Instant::now());
                self.close_card()?;
                self.refresh()
            }
        }
    }

    fn open(&mut self, key: &str) -> Result<()> {
        let (source, key) = self.route(key);
        let action = self.sources[source].open(key, Instant::now());
        perform(&action);
        self.refresh()
    }

    fn select(&mut self, index: usize) -> Result<()> {
        if index >= self.sources.len() {
            return Ok(());
        }
        self.active = index;
        self.turn = 0;
        note!("picked {}", self.sources[index].id());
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
            OPEN_TIMER => {
                self.stop(id);
                if !self.over_island {
                    return Ok(());
                }
                self.open_card()
            }
            CLOSE_TIMER => {
                self.stop(id);
                if self.over_island || self.over_card {
                    return Ok(());
                }
                if self.card.holds() {
                    return Ok(());
                }
                self.close_card()
            }
            HIDE_TIMER => {
                self.stop(id);
                self.card.hide();
                Ok(())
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
                note!("fullscreen app: {on}");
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

fn pick_start(sources: &[Box<dyn Integration>]) -> usize {
    let wanted = std::env::args().skip(1).find_map(|arg| match arg.as_str() {
        "demo" => Some("demo".to_string()),
        _ => arg.strip_prefix("show=").map(str::to_string),
    });
    let Some(wanted) = wanted else {
        return 0;
    };
    sources.iter().position(|source| source.id() == wanted).unwrap_or(0)
}

fn shift(slot: usize, removed: usize) -> usize {
    match slot.cmp(&removed) {
        Ordering::Greater => slot - 1,
        Ordering::Equal => 0,
        Ordering::Less => slot,
    }
}

fn perform(action: &Action) {
    match action {
        Action::None => {}
        Action::Open(url) => {
            note!("open {url}");
            unsafe {
                ShellExecuteW(None, w!("open"), &HSTRING::from(url.as_str()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            }
        }
        Action::Focus(pid) => {
            let raised = process::focus(*pid);
            note!("focus pid {pid}: raised={raised}");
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

fn slot_for(bar: &Taskbar, gap: Option<Gap>, wide: f32, height: f32) -> Option<Slot> {
    let gap = gap?;
    let margin = margin(bar);
    let wide = wide.ceil() as i32;
    let compact = height as i32;
    let room = gap.end - gap.start - margin * 2;
    let form = if bar.horizontal() && room >= wide { Form::Wide } else { Form::Compact };
    let length = match form {
        Form::Wide => wide,
        Form::Compact => compact,
    };
    Some(Slot { form, along: gap.end - margin - length, length })
}

fn build(comp: &Compositor, bar: &Taskbar, rect: &RECT, status: Status) -> Result<(Island, Rc<Painter>)> {
    let painter = Rc::new(Painter::new(comp, bar.scale)?);
    let island = Island::new(comp, painter.clone(), bar.scale, capsule(bar, rect), status)?;
    Ok((island, painter))
}

fn busy() -> bool {
    APP.with(|cell| cell.try_borrow().ok().and_then(|app| app.as_ref().map(|app| app.stage.busy() || app.popup.busy())).unwrap_or(false))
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

fn tray(hwnd: HWND, add: bool) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY_MSG,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default(),
        ..Default::default()
    };
    for (slot, unit) in data.szTip.iter_mut().zip("Island spike".encode_utf16()) {
        *slot = unit;
    }
    let message = if add { NIM_ADD } else { NIM_DELETE };
    unsafe {
        let _ = Shell_NotifyIconW(message, &data);
    }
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

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if event == EVENT_SYSTEM_FOREGROUND {
        with_app(|app| {
            app.check_top(TOP_SOON_MS);
            app.raise()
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
            with_app(App::hover_island);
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
            if event == WM_LBUTTONUP || event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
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
            tray(hwnd, false);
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
        tray(hwnd, true);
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
                app.popup.close(false);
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

    let mut sources: Vec<Box<dyn Integration>> = vec![
        Box::new(Claude::default()),
        Box::new(Clocks::new()),
        Box::new(Calendar::new()),
        Box::new(Markets::new()),
        Box::new(Demo::new()),
        Box::new(Sim::default()),
    ];
    restore(&mut sources);
    let saved = settings::load();
    settings::apply(&mut sources, &saved);
    let groups = group::load(&saved);
    let active = pick_start(&sources);
    let inbox = match inbox::start(hwnd, INBOX_MSG) {
        Ok(receiver) => {
            note!("inbox listening on 127.0.0.1:{}", inbox::port());
            Some(receiver)
        }
        Err(e) => {
            note!("inbox off: {e}");
            None
        }
    };

    let started = Instant::now();
    let status = choose(&[], sources[active].idle(started), 0).status;
    let (island, painter) = build(&comp, &bar, &rect, status)?;
    let popup = Popup::new(&comp, menu_hwnd, menu_target, menu_root, painter.clone(), bar.scale)?;
    let card = Card::new(&comp, card_hwnd, painter, bar.scale)?;
    let stage = Stage::new(&comp, stage_hwnd, target, root, bar.scale, island.height(), refraction_wanted(&saved))?;
    stage.hold(&island, &card)?;
    let gap = scan(&bar, &scanner, island.height())?;
    note!(
        "window owned={owned} capsule={} px gap={gap:?} build {} ms",
        island.height(),
        started.elapsed().as_millis()
    );

    appbar(hwnd, ABM_NEW);
    tray(hwnd, true);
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
            island,
            card,
            popup,
            sources,
            active,
            showing: active,
            merge: Merge::default(),
            groups,
            fetcher: Fetcher::new(hwnd, FETCH_MSG),
            current: None,
            asking: Vec::new(),
            turn: 0,
            cycling: false,
            rotating: false,
            over_island: false,
            over_card: false,
            inbox,
            hook,
            fullscreen: false,
            shown: false,
            paused: false,
            drops: 0,
            nudged: None,
            top_after: TOP_FALLBACK_MS,
        })
    });
    with_app(|app| {
        let status = app.island.status().clone();
        app.place(status)?;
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
}
