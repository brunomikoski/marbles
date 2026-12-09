use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use velopack::sources::NoneSource;
use velopack::{UpdateManager, VelopackApp, VelopackAsset};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SetTimer, WM_CLOSE};

use crate::status::Note;
use crate::{inbox, login, setup, App};

pub const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60);
pub const IDLE: Duration = Duration::from_secs(120);
pub const CHECK_TIMER: usize = 27;
pub const APPLY_TIMER: usize = 28;
pub const FADE_TIMER: usize = 29;
const FADE_MS: u32 = 700;
const SLACK: Duration = Duration::from_millis(500);
const VERSION_FILE: &str = "version";
const DATA: &str = "data";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hook() {
    VelopackApp::build()
        .on_after_install_fast_callback(|_| login::installed())
        .on_before_uninstall_fast_callback(|_| {
            login::uninstalled();
            setup::disconnect_all(inbox::port());
        })
        .run();
}

pub fn root() -> Option<PathBuf> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let bin = exe.parent()?;
        if bin.file_name()? != "current" {
            return None;
        }
        let root = bin.parent()?;
        root.join("Update.exe").exists().then(|| root.to_path_buf())
    })
    .clone()
}

// Velopack replaces `current` on every update, so an installed dock keeps its files beside it.
pub fn home() -> Option<PathBuf> {
    if let Some(root) = root() {
        let data = root.join(DATA);
        let _ = std::fs::create_dir_all(&data);
        return Some(data);
    }
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

pub fn updated_from() -> Option<String> {
    let path = crate::data_path(VERSION_FILE)?;
    let before = std::fs::read_to_string(&path).ok();
    if let Err(e) = std::fs::write(&path, VERSION) {
        note!("version not saved: {e}");
    }
    let before = before?;
    let before = before.trim();
    if !newer(VERSION, before) {
        return None;
    }
    Some(before.to_string())
}

pub fn develop() -> bool {
    nightly(VERSION)
}

pub fn channel() -> &'static str {
    match develop() {
        true => "develop",
        false => "stable",
    }
}

fn nightly(version: &str) -> bool {
    version.contains("-dev")
}

pub fn newer(now: &str, before: &str) -> bool {
    let Some(now) = version(now) else {
        return false;
    };
    let Some(before) = version(before) else {
        return false;
    };
    now > before
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Version<'a> {
    core: (u64, u64, u64),
    release: bool,
    pre: Vec<Identifier<'a>>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Identifier<'a> {
    Number(u64),
    Text(&'a str),
}

fn version(text: &str) -> Option<Version<'_>> {
    let text = text.trim().split('+').next()?;
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next()??;
    let patch = parts.next()??;
    if parts.next().is_some() {
        return None;
    }
    let core = (major, minor, patch);
    let Some(pre) = pre else {
        return Some(Version { core, release: true, pre: Vec::new() });
    };
    let pre = pre.split('.').map(identifier).collect::<Option<Vec<Identifier>>>()?;
    Some(Version { core, release: false, pre })
}

fn identifier(text: &str) -> Option<Identifier<'_>> {
    if text.is_empty() {
        return None;
    }
    if !text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
        return None;
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        return text.parse().ok().map(Identifier::Number);
    }
    Some(Identifier::Text(text))
}

pub fn notes(changelog: &str, version: &str) -> Vec<Note> {
    let heading = format!("## [{version}]");
    let mut lines = changelog.lines().skip_while(|line| !line.starts_with(&heading));
    if lines.next().is_none() {
        return Vec::new();
    }
    let mut notes: Vec<Note> = Vec::new();
    for line in lines.take_while(|line| !line.starts_with("## ")) {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if let Some(title) = text.strip_prefix("### ") {
            notes.push(Note { key: String::new(), text: plain(title), heading: true });
            continue;
        }
        if let Some(bullet) = text.strip_prefix("- ") {
            notes.push(Note { key: "notes".into(), text: plain(bullet), heading: false });
            continue;
        }
        let Some(last) = notes.last_mut().filter(|note| !note.heading) else {
            continue;
        };
        last.text.push(' ');
        last.text.push_str(&plain(text));
    }
    notes
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let link = rest
            .find("](")
            .filter(|close| !rest[1..*close].contains('['))
            .and_then(|close| rest[close..].find(')').map(|end| (close, close + end)));
        let Some((close, end)) = link else {
            out.push('[');
            rest = &rest[1..];
            continue;
        };
        out.push_str(&rest[1..close]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub open: bool,
    pub asking: bool,
    pub fullscreen: bool,
    pub idle: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    Apply,
    Wait(Duration),
    Hold,
}

pub fn next(moment: &Moment) -> Next {
    if moment.fullscreen {
        return Next::Hold;
    }
    if moment.open {
        return Next::Wait(IDLE);
    }
    if moment.asking {
        return Next::Wait(IDLE);
    }
    if moment.idle < IDLE {
        return Next::Wait(IDLE - moment.idle);
    }
    Next::Apply
}

fn idle() -> Duration {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return Duration::ZERO;
    }
    let now = unsafe { GetTickCount() };
    Duration::from_millis(now.wrapping_sub(info.dwTime) as u64)
}

fn manager() -> Option<UpdateManager> {
    UpdateManager::new(NoneSource {}, None, None).ok()
}

fn check(hwnd: HWND, message: u32) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let child = Command::new(exe.with_file_name("marbles-cli.exe"))
        .arg("update")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    let child = match child {
        Ok(child) => child,
        Err(e) => {
            note!("update check not started: {e}");
            return;
        }
    };
    let window = hwnd.0 as isize;
    std::thread::spawn(move || {
        let (said, failed) = match child.wait_with_output() {
            Ok(out) => (format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)), !out.status.success()),
            Err(e) => (e.to_string(), true),
        };
        note!("update check: {}", said.trim());
        unsafe {
            let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(usize::from(failed)), LPARAM(0));
        }
    });
}

#[derive(Default)]
pub struct Updater {
    checked: Option<Instant>,
    pending: Option<VelopackAsset>,
    leaving: bool,
    retried: bool,
}

impl Updater {
    fn retry_after(&mut self, failed: bool) -> Option<Duration> {
        if !failed {
            self.retried = false;
            return None;
        }
        if self.retried {
            return None;
        }
        self.retried = true;
        Some(RETRY)
    }
}

impl App {
    pub(crate) fn fullscreen(&self) -> bool {
        self.rails.iter().any(|rail| rail.fullscreen) || self.busy_screen
    }

    fn arm(&self, id: usize, after: Duration) {
        let ms = (after + SLACK).as_millis().min(crate::TIMER_MAX_MS) as u32;
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    pub(crate) fn start_updates(&mut self) -> windows::core::Result<()> {
        if root().is_none() {
            note!("updates: not installed, so no update checks");
            return Ok(());
        }
        self.check_updates()
    }

    pub(crate) fn check_updates(&mut self) -> windows::core::Result<()> {
        self.stop(CHECK_TIMER);
        if self.rest.is_some() {
            return Ok(());
        }
        if self.updater.leaving {
            return Ok(());
        }
        self.updater.checked = Some(Instant::now());
        self.arm(CHECK_TIMER, CHECK_EVERY);
        check(self.hwnd, crate::UPDATE_MSG);
        Ok(())
    }

    pub(crate) fn resume_updates(&mut self) -> windows::core::Result<()> {
        if root().is_none() {
            return Ok(());
        }
        if self.updater.pending.is_some() {
            self.try_apply()?;
        }
        let Some(at) = self.updater.checked else {
            return self.check_updates();
        };
        match CHECK_EVERY.checked_sub(at.elapsed()) {
            Some(left) => {
                self.arm(CHECK_TIMER, left);
                Ok(())
            }
            None => self.check_updates(),
        }
    }

    pub(crate) fn update_ready(&mut self, failed: bool) -> windows::core::Result<()> {
        if let Some(after) = self.updater.retry_after(failed) {
            note!("update check failed: trying again in {} s", after.as_secs());
            self.arm(CHECK_TIMER, after);
        }
        let Some(asset) = manager().and_then(|manager| manager.get_update_pending_restart()) else {
            return Ok(());
        };
        note!("update {} downloaded: it applies at the next quiet moment", asset.Version);
        self.updater.pending = Some(asset);
        self.try_apply()
    }

    pub(crate) fn try_apply(&mut self) -> windows::core::Result<()> {
        self.stop(APPLY_TIMER);
        if self.updater.pending.is_none() {
            return Ok(());
        }
        if self.updater.leaving {
            return Ok(());
        }
        let moment = Moment {
            open: self.card.open || self.popup.is_open() || self.sheet.is_open() || self.grab.is_some(),
            asking: !self.asking.is_empty(),
            fullscreen: self.fullscreen() || self.game.is_some(),
            idle: idle(),
        };
        match next(&moment) {
            Next::Hold => Ok(()),
            Next::Wait(after) => {
                self.arm(APPLY_TIMER, after);
                Ok(())
            }
            Next::Apply => self.fade_for_update(),
        }
    }

    fn fade_for_update(&mut self) -> windows::core::Result<()> {
        note!("quiet moment: fading out to apply the update");
        self.updater.leaving = true;
        self.stop(CHECK_TIMER);
        for rail in &mut self.rails {
            rail.stage.leave(true);
        }
        unsafe { SetTimer(Some(self.hwnd), FADE_TIMER, FADE_MS, None) };
        Ok(())
    }

    pub(crate) fn relaunch(&mut self) -> windows::core::Result<()> {
        self.stop(FADE_TIMER);
        let Some(asset) = self.updater.pending.take() else {
            return self.stay();
        };
        let started = manager()
            .ok_or_else(|| "not installed".to_string())
            .and_then(|manager| manager.wait_exit_then_apply_updates(&asset, true, true, Vec::<String>::new()).map_err(|e| e.to_string()));
        if let Err(e) = started {
            note!("update {} not applied: {e}", asset.Version);
            return self.stay();
        }
        note!("closing so Velopack can apply {} and start it", asset.Version);
        unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }
    }

    fn stay(&mut self) -> windows::core::Result<()> {
        self.updater.leaving = false;
        for rail in &mut self.rails {
            rail.stage.leave(false);
        }
        self.place(self.statuses())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
# Changelog

## [Unreleased]

### Added

- Something not out yet.

## [0.2.0] - 2026-12-10

### Added

- Marbles updates itself. See [the guide](https://example.com/guide) for **how**.
- `dock update` checks now,
  and the next line carries on.

### Fixed

- The card no longer blinks.

## [0.1.0] - 2026-12-01

### Added

- The first island.
";

    fn moment() -> Moment {
        Moment { open: false, asking: false, fullscreen: false, idle: IDLE }
    }

    #[test]
    fn a_nightly_version_is_a_develop_build() {
        assert!(nightly("0.3.0-dev.41"));
        assert!(!nightly("0.2.0"));
        assert!(!nightly("1.0.0-rc.1"));
    }

    #[test]
    fn a_quiet_moment_applies_the_update() {
        assert_eq!(next(&moment()), Next::Apply);
        assert_eq!(next(&Moment { idle: Duration::from_secs(3600), ..moment() }), Next::Apply);
    }

    #[test]
    fn an_open_card_or_a_waiting_prompt_waits_two_minutes() {
        assert_eq!(next(&Moment { open: true, ..moment() }), Next::Wait(IDLE));
        assert_eq!(next(&Moment { asking: true, ..moment() }), Next::Wait(IDLE));
    }

    #[test]
    fn a_busy_user_waits_until_two_idle_minutes() {
        assert_eq!(next(&Moment { idle: Duration::from_secs(30), ..moment() }), Next::Wait(Duration::from_secs(90)));
        assert_eq!(next(&Moment { idle: Duration::ZERO, ..moment() }), Next::Wait(IDLE));
    }

    #[test]
    fn fullscreen_holds_with_no_timer() {
        assert_eq!(next(&Moment { fullscreen: true, ..moment() }), Next::Hold);
        assert_eq!(next(&Moment { fullscreen: true, open: true, asking: true, idle: Duration::ZERO }), Next::Hold);
    }

    #[test]
    fn a_failed_check_is_tried_again_once_a_minute_later() {
        let mut updater = Updater::default();
        assert_eq!(updater.retry_after(false), None);
        assert_eq!(updater.retry_after(true), Some(Duration::from_secs(60)));
        assert_eq!(updater.retry_after(true), None, "a second failure in a row waits for the regular check");
        assert_eq!(updater.retry_after(false), None);
        assert_eq!(updater.retry_after(true), Some(Duration::from_secs(60)), "a check that worked lets the next failure retry");
    }

    #[test]
    fn notes_come_from_the_version_section_only() {
        let notes = notes(LOG, "0.2.0");
        let texts: Vec<(&str, bool)> = notes.iter().map(|note| (note.text.as_str(), note.heading)).collect();
        assert_eq!(
            texts,
            [
                ("Added", true),
                ("Marbles updates itself. See the guide for how.", false),
                ("dock update checks now, and the next line carries on.", false),
                ("Fixed", true),
                ("The card no longer blinks.", false),
            ]
        );
        assert!(notes.iter().filter(|note| !note.heading).all(|note| note.key == "notes"));
    }

    #[test]
    fn the_last_section_runs_to_the_end_of_the_file() {
        let notes = notes(LOG, "0.1.0");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].text, "The first island.");
    }

    #[test]
    fn a_version_with_no_section_has_no_notes() {
        assert!(notes(LOG, "0.3.0").is_empty());
        assert!(notes(LOG, "0.2").is_empty());
        assert!(notes("", "0.1.0").is_empty());
    }

    #[test]
    fn plain_text_keeps_brackets_that_are_not_links() {
        assert_eq!(plain("a [b] c [d](https://e) f"), "a [b] c d f");
        assert_eq!(plain("press [Allow"), "press [Allow");
        assert_eq!(plain("`dock state` and **bold**"), "dock state and bold");
    }

    #[test]
    fn only_a_higher_version_counts_as_an_update() {
        assert!(newer("0.1.1", "0.1.0"));
        assert!(newer("0.2.0", "0.1.9"));
        assert!(newer("1.0.0", "0.10.0"));
        assert!(newer("0.10.0", "0.9.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.1.1"));
        assert!(!newer("0.1.1", ""));
        assert!(!newer("0.1.1", "garbage"));
        assert!(!newer("0.1.1", "0.1"));
        assert!(newer("0.1.1", "0.1.0\r\n"));
    }

    #[test]
    fn the_next_develop_build_counts_as_an_update() {
        assert!(newer("0.1.0-dev.2", "0.1.0-dev.1"));
        assert!(!newer("0.1.0-dev.1", "0.1.0-dev.2"));
        assert!(newer("0.1.0-dev.10", "0.1.0-dev.9"));
        assert!(!newer("0.1.0-dev.9", "0.1.0-dev.10"));
        assert!(!newer("0.1.0-dev.2", "0.1.0-dev.2"));
    }

    #[test]
    fn a_release_outranks_its_own_develop_builds() {
        assert!(newer("0.1.0", "0.1.0-dev.2"));
        assert!(!newer("0.1.0-dev.2", "0.1.0"));
        assert!(newer("0.1.1-dev.1", "0.1.0"));
        assert!(!newer("0.1.0", "0.1.1-dev.1"));
    }

    #[test]
    fn prerelease_identifiers_follow_semver_precedence() {
        let chain =
            ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2", "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0"];
        for pair in chain.windows(2) {
            assert!(newer(pair[1], pair[0]), "{} after {}", pair[1], pair[0]);
            assert!(!newer(pair[0], pair[1]), "{} before {}", pair[0], pair[1]);
        }
    }

    #[test]
    fn build_metadata_does_not_count() {
        assert!(!newer("0.1.0+b2", "0.1.0+b1"));
        assert!(!newer("0.1.0-dev.1+b2", "0.1.0-dev.1+b1"));
        assert!(newer("0.1.0-dev.2+b1", "0.1.0-dev.1+b2"));
    }

    #[test]
    fn garbage_is_never_newer() {
        assert!(!newer("garbage", "0.1.0"));
        assert!(!newer("0.1.0-dev.2", "0.1.0-"));
        assert!(!newer("0.1.0-dev.2", "0.1.0-dev..1"));
        assert!(!newer("0.1.0-dev.2", "0.1.0-dev.1!"));
        assert!(!newer("0.1.0-dev!.2", "0.1.0-dev.1"));
        assert!(!newer("0.1.0-dev.99999999999999999999", "0.1.0-dev.1"));
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn text() -> impl Strategy<Value = String> {
            let identifier = prop_oneof![Just("dev"), Just("rc"), Just("alpha"), Just("a-b"), Just("0"), Just("1"), Just("2"), Just("10")];
            let made = (0u64..3, 0u64..3, 0u64..3, prop::collection::vec(identifier, 0..=3), prop::option::of(Just("+b1"))).prop_map(
                |(major, minor, patch, pre, build)| {
                    let mut text = format!("{major}.{minor}.{patch}");
                    if !pre.is_empty() {
                        text.push('-');
                        text.push_str(&pre.join("."));
                    }
                    if let Some(build) = build {
                        text.push_str(build);
                    }
                    text
                },
            );
            prop_oneof![made, "[0-9a-z.+-]{0,12}"]
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]

            #[test]
            fn newer_is_a_strict_order(a in text(), b in text(), c in text()) {
                prop_assert!(!newer(&a, &a));
                prop_assert!(!(newer(&a, &b) && newer(&b, &a)));
                if newer(&a, &b) && newer(&b, &c) {
                    prop_assert!(newer(&a, &c));
                }
            }
        }
    }
}
