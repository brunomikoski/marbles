use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer, WM_CLOSE};

use crate::account;
use crate::clock::epoch;
use crate::integrations::signin::SignIn;
use crate::quiet::Quiet;
use crate::App;

pub const PASS_TIMER: usize = 30;
pub const RESTART_TIMER: usize = 31;
pub const WELCOME_TIMER: usize = 34;
pub const WELCOME_MS: u32 = 1000;
const FADE_MS: u32 = 700;
const PARENT_WAIT_MS: u32 = 8000;
const AFTER: &str = "after";
const SAID: &str = "said";

pub fn wait_for_parent() {
    let args: Vec<String> = std::env::args().collect();
    let Some(at) = args.iter().position(|arg| arg == AFTER) else {
        return;
    };
    let Some(pid) = args.get(at + 1).and_then(|pid| pid.parse::<u32>().ok()) else {
        return;
    };
    let Ok(parent) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return;
    };
    unsafe {
        WaitForSingleObject(parent, PARENT_WAIT_MS);
        let _ = CloseHandle(parent);
    }
}

pub fn relaunched() -> bool {
    std::env::args().any(|arg| arg == AFTER)
}

pub fn said() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let at = args.iter().position(|arg| arg == SAID)?;
    args.get(at + 1).cloned().filter(|text| !text.is_empty())
}

impl App {
    pub(crate) fn start_account(&mut self) -> windows::core::Result<()> {
        if self.gated {
            return Ok(());
        }
        if account::load().is_none() {
            return Ok(());
        }
        self.renew_pass()
    }

    pub(crate) fn renew_pass(&mut self) -> windows::core::Result<()> {
        self.stop(PASS_TIMER);
        if self.rest.is_some() {
            self.pass_due = true;
            return Ok(());
        }
        let Some(post) = self.post.clone() else {
            return Ok(());
        };
        account::renew(post);
        let every = account::RENEW_EVERY.as_millis() as u32;
        unsafe { SetTimer(Some(self.hwnd), PASS_TIMER, every, None) };
        Ok(())
    }

    pub(crate) fn welcome(&mut self) -> windows::core::Result<()> {
        self.stop(WELCOME_TIMER);
        if self.paused {
            return Ok(());
        }
        if Quiet::read().quiet() {
            return Ok(());
        }
        let Some(lane) = self.lane_of(SignIn::ID) else {
            return Ok(());
        };
        note!("never signed in: the sign-in card rises by itself");
        self.summon(lane)
    }

    pub(crate) fn connect_google(&mut self) {
        let Some(post) = self.post.clone() else {
            return;
        };
        note!("asking Google for calendar access");
        account::connect(post);
    }

    pub(crate) fn account_letter(&mut self, path: &str) {
        match (path, self.gated) {
            ("in", _) | ("renewed", true) => self.restart(None),
            ("removed", false) => {
                account::forget();
                self.restart(Some("This PC is no longer signed in to Marbles. Sign in again.".into()));
            }
            ("unreachable", false) => {
                let lapsed = account::load().is_some_and(|account| !account.fresh(epoch()));
                if lapsed {
                    self.restart(Some("Marbles couldn't check your sign-in for a day. Connect to the internet, then sign in.".into()));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn sign_out(&mut self) {
        account::sign_out();
        self.restart(Some("You signed out. Sign in again whenever you like.".into()));
    }

    pub(crate) fn restart(&mut self, said: Option<String>) {
        if self.restarting.is_some() {
            return;
        }
        note!("restarting, signed out before: {}", self.gated);
        self.restarting = Some(said.unwrap_or_default());
        self.stop(PASS_TIMER);
        for rail in &mut self.rails {
            rail.stage.leave(true);
        }
        unsafe { SetTimer(Some(self.hwnd), RESTART_TIMER, FADE_MS, None) };
    }

    pub(crate) fn relaunch_self(&mut self) -> windows::core::Result<()> {
        self.stop(RESTART_TIMER);
        let said = self.restarting.clone().unwrap_or_default();
        let Ok(exe) = std::env::current_exe() else {
            return Ok(());
        };
        let mut command = std::process::Command::new(exe);
        command.arg(AFTER).arg(std::process::id().to_string());
        if !said.is_empty() {
            command.arg(SAID).arg(&said);
        }
        if std::env::args().any(|arg| arg == "owned") {
            command.arg("owned");
        }
        if let Err(e) = command.spawn() {
            note!("restart failed: {e}");
            self.restarting = None;
            for rail in &mut self.rails {
                rail.stage.leave(false);
            }
            return self.place(self.statuses());
        }
        unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }
    }
}
