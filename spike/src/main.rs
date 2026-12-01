#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod draw;
mod gap;
mod island;
mod quiet;
mod taskbar;

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use windows::core::{w, Interface, Result, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ShellExecuteW, Shell_NotifyIconW, ABM_NEW, ABM_REMOVE, ABN_FULLSCREENAPP, ABN_POSCHANGED,
    ABN_STATECHANGE, APPBARDATA, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetMessageW, GetWindow, KillTimer, LoadCursorW, LoadIconW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TrackPopupMenu,
    TranslateMessage, CHILDID_SELF, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GW_HWNDPREV, HWND_TOPMOST,
    IDC_ARROW, IDI_APPLICATION, MA_NOACTIVATE, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, OBJID_WINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{Compositor, ContainerVisual};
use windows_numerics::Vector2;

use draw::Painter;
use gap::Scanner;
use island::{Form, Island, State};
use quiet::Quiet;
use taskbar::Taskbar;

const APPBAR_MSG: u32 = WM_APP + 1;
const TRAY_MSG: u32 = WM_APP + 2;
const GLOW_TIMER: usize = 1;
const LAYOUT_TIMER: usize = 2;
const WATCH_TIMER: usize = 3;
const TOP_TIMER: usize = 4;
const GLOW_MS: u32 = 8000;
const LAYOUT_DEBOUNCE_MS: u32 = 300;
const WATCH_MS: u32 = 1500;
const TOP_MS: u32 = 250;
const MENU_NEXT: usize = 1;
const MENU_PAUSE: usize = 2;
const MENU_LOG: usize = 3;
const MENU_QUIT: usize = 4;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

macro_rules! note {
    ($($arg:tt)*) => { write_note(format!($($arg)*)) };
}

fn log_path() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|exe| exe.with_file_name("island-spike.log"))
}

fn write_note(text: String) {
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    let line = format!("{ms:>7} {text}\n");
    eprint!("{line}");
    let Some(path) = log_path() else {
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
    root: ContainerVisual,
    scanner: Scanner,
    bar: Taskbar,
    thickness: i32,
    slot: Option<Slot>,
    island: Island,
    hook: HWINEVENTHOOK,
    fullscreen: bool,
    shown: bool,
    paused: bool,
    drops: u32,
    _painter: Painter,
    _target: DesktopWindowTarget,
}

impl App {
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
        if !self.shown {
            self.shown = true;
            note!("shown at {r:?}");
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
        if !rebuild {
            let slot = fit(&self.bar, &self.island, &self.scanner)?;
            note!("layout edge={:?} autohide={} bar={rect:?} slot={slot:?}", self.bar.edge, self.bar.autohide);
            return self.apply(slot);
        }
        let state = self.island.state();
        let quiet = self.island.quiet;
        let (painter, island, slot) = build(&self.comp, &self.root, &self.scanner, &self.bar, &rect)?;
        self._painter = painter;
        self.island = island;
        self.island.quiet = quiet;
        self.slot = slot;
        if state != State::Idle {
            self.island.show(state)?;
        }
        note!(
            "rebuilt island: edge={:?} scale={} capsule={} px bar={rect:?} slot={slot:?}",
            self.bar.edge,
            self.bar.scale,
            self.island.height()
        );
        self.follow()
    }

    fn apply(&mut self, slot: Option<Slot>) -> Result<()> {
        self.slot = slot;
        if slot.is_some() {
            let rect = self.bar.rect()?;
            let (form, win) = frame(&self.bar, &rect, slot, &self.island);
            self.root.SetSize(win)?;
            self.island.set_form(form, (win.X, win.Y))?;
        }
        self.follow()
    }

    fn watch(&mut self) -> Result<()> {
        if self.fullscreen {
            return Ok(());
        }
        let started = Instant::now();
        let slot = fit(&self.bar, &self.island, &self.scanner)?;
        if slot != self.slot {
            note!("gap changed: {:?} -> {slot:?} (scan {} ms)", self.slot, started.elapsed().as_millis());
            return self.apply(slot);
        }
        Ok(())
    }

    fn keep_on_top(&mut self) -> Result<()> {
        if !self.shown || !self.below_taskbar() {
            return Ok(());
        }
        self.drops += 1;
        note!("island was below the taskbar: re-raised (drop {})", self.drops);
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
        unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
    }

    fn click(&mut self) -> Result<()> {
        let next = self.island.state().next();
        self.show(next)
    }

    fn show(&mut self, state: State) -> Result<()> {
        if state.alerts() {
            let quiet = Quiet::read();
            self.island.quiet = self.paused || quiet.quiet();
            let mode = if self.island.quiet { "quiet: colour only, no auto-rise, no pulse" } else { "normal: auto-rise and pulse" };
            note!("{state:?} {quiet:?} paused={} -> {mode}", self.paused);
        } else {
            note!("{state:?}");
        }
        self.island.show(state)?;
        if state == State::DoneLit {
            unsafe { SetTimer(Some(self.hwnd), GLOW_TIMER, GLOW_MS, None) };
        }
        Ok(())
    }

    fn timer(&mut self, id: usize) -> Result<()> {
        match id {
            GLOW_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), id);
                }
                if self.island.state() == State::DoneLit {
                    return self.show(State::Done);
                }
                Ok(())
            }
            LAYOUT_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), id);
                }
                self.relayout()
            }
            WATCH_TIMER => self.watch(),
            TOP_TIMER => self.keep_on_top(),
            _ => Ok(()),
        }
    }

    fn appbar_notice(&mut self, notice: u32, on: bool) -> Result<()> {
        match notice {
            ABN_FULLSCREENAPP => {
                note!("fullscreen app: {on}");
                self.fullscreen = on;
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

fn capsule(bar: &Taskbar, rect: &RECT) -> f32 {
    let full = (32.0 * bar.scale).round();
    let room = bar.thickness(rect) as f32 - (8.0 * bar.scale).round();
    full.min(room)
}

fn fit(bar: &Taskbar, island: &Island, scanner: &Scanner) -> Result<Option<Slot>> {
    let margin = (12.0 * bar.scale).round() as i32;
    let wide = island.wide_width().ceil() as i32;
    let compact = island.height() as i32;
    let Some(gap) = bar.gap(scanner, compact + margin * 2)? else {
        return Ok(None);
    };
    let room = gap.end - gap.start - margin * 2;
    let form = if bar.horizontal() && room >= wide { Form::Wide } else { Form::Compact };
    let length = match form {
        Form::Wide => wide,
        Form::Compact => compact,
    };
    Ok(Some(Slot { form, along: gap.end - margin - length, length }))
}

fn frame(bar: &Taskbar, rect: &RECT, slot: Option<Slot>, island: &Island) -> (Form, Vector2) {
    let (form, length) = match slot {
        Some(s) => (s.form, s.length),
        None => (Form::Compact, island.height() as i32),
    };
    let (w, h) = bar.window_size(rect, length);
    (form, Vector2::new(w as f32, h as f32))
}

fn build(
    comp: &Compositor,
    root: &ContainerVisual,
    scanner: &Scanner,
    bar: &Taskbar,
    rect: &RECT,
) -> Result<(Painter, Island, Option<Slot>)> {
    let painter = Painter::new(comp, bar.scale)?;
    let mut island = Island::new(comp, &painter, bar.scale, capsule(bar, rect))?;
    let slot = fit(bar, &island, scanner)?;
    let (form, win) = frame(bar, rect, slot, &island);
    root.SetSize(win)?;
    root.Children()?.RemoveAll()?;
    island.attach(root, form, (win.X, win.Y))?;
    Ok((painter, island, slot))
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

fn open_menu(hwnd: HWND) {
    let paused = APP.with(|cell| cell.try_borrow().ok().and_then(|app| app.as_ref().map(|a| a.paused)));
    let command = unsafe { track_menu(hwnd, paused.unwrap_or(false)) }.unwrap_or(0);
    match command {
        MENU_NEXT => with_app(App::click),
        MENU_PAUSE => with_app(|app| {
            app.paused = !app.paused;
            note!("pause alerts: {}", app.paused);
            Ok(())
        }),
        MENU_LOG => open_log(),
        MENU_QUIT => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        _ => {}
    }
}

unsafe fn track_menu(hwnd: HWND, paused: bool) -> Result<usize> {
    let menu = CreatePopupMenu()?;
    AppendMenuW(menu, MF_STRING, MENU_NEXT, w!("Next state"))?;
    let pause = if paused { MF_STRING | MF_CHECKED } else { MF_STRING };
    AppendMenuW(menu, pause, MENU_PAUSE, w!("Pause alerts"))?;
    AppendMenuW(menu, MF_STRING, MENU_LOG, w!("Open log"))?;
    AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
    AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit"))?;
    let mut point = POINT::default();
    GetCursorPos(&mut point)?;
    let _ = SetForegroundWindow(hwnd);
    let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, point.x, point.y, None, hwnd, None);
    DestroyMenu(menu)?;
    Ok(command.0 as usize)
}

fn open_log() {
    let Some(path) = log_path() else {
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
        with_app(|app| app.raise());
        return;
    }
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    with_app(|app| if hwnd == app.bar.hwnd { app.follow() } else { Ok(()) });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => {
            with_app(App::click);
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            open_menu(hwnd);
            return LRESULT(0);
        }
        TRAY_MSG => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP || event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                open_menu(hwnd);
            }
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

fn create_window(owner: Option<HWND>) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null())?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("IslandSpike"),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_win32());
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP,
            w!("IslandSpike"),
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
    let hwnd = create_window(owned.then_some(bar.hwnd))?;
    unsafe {
        let on = BOOL(1);
        DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&on as *const BOOL).cast(), size_of::<BOOL>() as u32)?;
    }
    let interop: ICompositorDesktopInterop = comp.cast()?;
    let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, true)? };
    let root = comp.CreateContainerVisual()?;
    target.SetRoot(&root)?;

    let started = Instant::now();
    let (painter, island, slot) = build(&comp, &root, &scanner, &bar, &rect)?;
    note!(
        "window owned={owned} capsule={} px slot={slot:?} build {} ms",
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
            root,
            scanner,
            bar,
            thickness,
            slot,
            island,
            hook,
            fullscreen: false,
            shown: false,
            paused: false,
            drops: 0,
            _painter: painter,
            _target: target,
        })
    });
    with_app(App::follow);
    unsafe {
        SetTimer(Some(hwnd), WATCH_TIMER, WATCH_MS, None);
        SetTimer(Some(hwnd), TOP_TIMER, TOP_MS, None);
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|cell| cell.borrow_mut().take());
    note!("exit");
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        note!("fatal: {e:?}");
    }
}
