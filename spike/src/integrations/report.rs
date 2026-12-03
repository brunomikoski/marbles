use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::account;
use crate::crash;
use crate::draw::Rgba;
use crate::fetch;
use crate::icon::{Icon, Rule};
use crate::inbox::{Post, Reply};
use crate::secure;
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tone};
use crate::update;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const BUBBLE: &str = "M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H10l-5 4v-4H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z";
static FACE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(BUBBLE, Rule::NonZero));
const LOG_LIMIT: u64 = 500 * 1024;
const DUMP_LIMIT: u64 = 1_000_000;
const LINGER: Duration = Duration::from_secs(5);
const UNREACHABLE: &str = "Couldn't reach the Marbles server.";
const BUSY: &str = "Marbles is already running. Quit the other copy, then try again.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Crash,
    Feedback,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Ask,
    Sending(Kind),
    Done(Kind, Instant),
    Failed(Kind, String),
    Dismissed,
}

pub struct Report {
    phase: Phase,
    post: Option<Post>,
}

impl Report {
    pub const ID: &'static str = "report";

    pub fn crashed(post: Option<Post>) -> Self {
        Self { phase: Phase::Ask, post }
    }

    pub fn feedback(post: Option<Post>) -> Self {
        let mut report = Self { phase: Phase::Dismissed, post };
        report.send(Kind::Feedback);
        report
    }

    fn send(&mut self, kind: Kind) {
        let Some(post) = self.post.clone() else {
            self.phase = Phase::Failed(kind, BUSY.into());
            return;
        };
        self.phase = Phase::Sending(kind);
        std::thread::spawn(move || {
            let letter = match upload(kind) {
                Ok(()) => ("done", json!({})),
                Err(message) => ("failed", json!({ "message": message })),
            };
            note!("report {kind:?}: {}", letter.0);
            post.send(Report::ID, letter.0, letter.1.to_string().into_bytes());
        });
    }

    fn kind(&self) -> Kind {
        match &self.phase {
            Phase::Sending(kind) | Phase::Done(kind, _) | Phase::Failed(kind, _) => *kind,
            Phase::Ask | Phase::Dismissed => Kind::Crash,
        }
    }

    fn glyph(&self) -> Part {
        match self.phase {
            Phase::Done(..) => Part::Glyph(Glyph::Check, GREEN),
            _ => Part::Glyph(Glyph::Icon(FACE.clone()), INK),
        }
    }

    fn rows(&self) -> Vec<Item> {
        let skip = match self.kind() {
            Kind::Crash => "Don't send",
            Kind::Feedback => "Close",
        };
        match &self.phase {
            Phase::Ask => vec![
                self.row("send", "Send report", Some("Sends the log and a snapshot, never your calendar."), false),
                self.row("skip", "Don't send", None, false),
            ],
            Phase::Sending(Kind::Crash) => vec![self.row("sending", "Sending report", None, true)],
            Phase::Sending(Kind::Feedback) => vec![self.row("sending", "Opening feedback", None, true)],
            Phase::Done(Kind::Crash, _) => vec![self.row("done", "Report sent", Some("Thank you. We read every report."), false)],
            Phase::Done(Kind::Feedback, _) => {
                vec![self.row("done", "Feedback opened", Some("Write what happened on the page in your browser."), false)]
            }
            Phase::Failed(_, message) => vec![self.row("retry", "Try again", Some(message), false), self.row("skip", skip, None, false)],
            Phase::Dismissed => Vec::new(),
        }
    }

    fn row(&self, key: &str, title: &str, how: Option<&str>, busy: bool) -> Item {
        Item {
            key: key.into(),
            status: Status::new(Tone::Calm, vec![self.glyph(), Part::Title(title.into())]),
            busy,
            source: "",
            name: title.into(),
            activity: how.map(str::to_string),
            ask: None,
        }
    }
}

fn upload(kind: Kind) -> Result<(), String> {
    let Some(auth) = account::device_auth() else {
        return Err("Sign in to Marbles first.".into());
    };
    let body = match kind {
        Kind::Crash => {
            let Some((log, dump)) = crash::files() else {
                return Err("The crash files are gone.".into());
            };
            json!({ "kind": "crash", "version": update::VERSION, "log": tail(&log, LOG_LIMIT), "dump": snapshot(&dump) })
        }
        Kind::Feedback => {
            let log = crate::data_path(crate::LOG_FILE).map(|log| tail(&log, LOG_LIMIT)).unwrap_or_default();
            json!({ "kind": "feedback", "version": update::VERSION, "log": log })
        }
    };
    let headers = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let Ok((code, text)) = fetch::call("POST", &format!("{}/v1/report", account::API), &headers, body.to_string().as_bytes()) else {
        return Err(UNREACHABLE.into());
    };
    let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code != 201 {
        return Err(reply["message"].as_str().map_or_else(|| format!("The server answered {code}."), str::to_string));
    }
    match kind {
        Kind::Crash => crash::discard(),
        Kind::Feedback => {
            let Some(url) = reply["url"].as_str() else {
                return Err("The server sent no feedback page.".into());
            };
            account::open_browser(url);
        }
    }
    Ok(())
}

fn tail(path: &Path, limit: u64) -> String {
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let Ok(length) = file.metadata().map(|meta| meta.len()) else {
        return String::new();
    };
    let start = length.saturating_sub(limit);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return String::new();
    }
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    if start > 0 {
        let cut = bytes.iter().position(|byte| *byte == b'\n').map_or(0, |at| at + 1);
        bytes.drain(..cut);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn snapshot(path: &Path) -> String {
    let Ok(meta) = std::fs::metadata(path) else {
        return String::new();
    };
    if meta.len() > DUMP_LIMIT {
        note!("crash dump is {} bytes: sent without it", meta.len());
        return String::new();
    }
    std::fs::read(path).map(|bytes| secure::base64url(&bytes)).unwrap_or_default()
}

impl Integration for Report {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Report"
    }

    fn summary(&self) -> &str {
        "Send a crash report or feedback to the Marbles team"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        reply.send("{}".into());
        let kind = self.kind();
        let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        self.phase = match path {
            "done" => Phase::Done(kind, now),
            "failed" => Phase::Failed(kind, said["message"].as_str().unwrap_or(UNREACHABLE).to_string()),
            _ => return,
        };
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        Vec::new()
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        vec![Section::Rows(self.rows())]
    }

    fn idle(&self, _: Instant) -> Status {
        let (tone, title, detail) = match &self.phase {
            Phase::Ask => (Tone::Calm, "Marbles crashed", "send report?"),
            Phase::Sending(Kind::Crash) => (Tone::Calm, "Sending report", ""),
            Phase::Sending(Kind::Feedback) => (Tone::Calm, "Opening feedback", ""),
            Phase::Done(Kind::Crash, _) => (Tone::Success, "Report sent", "thank you"),
            Phase::Done(Kind::Feedback, _) => (Tone::Success, "Feedback opened", "in your browser"),
            Phase::Failed(Kind::Crash, _) => (Tone::Attention, "Report not sent", "try again"),
            Phase::Failed(Kind::Feedback, _) => (Tone::Attention, "Feedback not sent", "try again"),
            Phase::Dismissed => (Tone::Calm, "Report", ""),
        };
        let mut parts = vec![self.glyph(), Part::Title(title.into())];
        if !detail.is_empty() {
            parts.push(Part::Detail(detail.into()));
        }
        Status::new(tone, parts)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        match (key, &self.phase) {
            ("send", Phase::Ask) => self.send(Kind::Crash),
            ("retry", Phase::Failed(kind, _)) => self.send(*kind),
            ("feedback", Phase::Sending(_)) => {}
            ("feedback", _) => self.send(Kind::Feedback),
            ("skip", _) => {
                if self.kind() == Kind::Crash {
                    crash::discard();
                }
                self.phase = Phase::Dismissed;
            }
            _ => {}
        }
        Action::None
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let Phase::Done(_, at) = self.phase else {
            return None;
        };
        Some(LINGER.saturating_sub(now.duration_since(at)))
    }

    fn gone(&self, now: Instant) -> bool {
        match self.phase {
            Phase::Dismissed => true,
            Phase::Done(_, at) => now.duration_since(at) >= LINGER,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(report: &mut Report, path: &str, body: &str, now: Instant) {
        let (reply, _) = crate::inbox::capture();
        report.receive(path, body.as_bytes(), reply, now);
    }

    fn summary(report: &Report) -> String {
        report.idle(Instant::now()).conform().summary()
    }

    #[test]
    fn after_a_crash_the_marble_asks_before_sending_anything() {
        let report = Report::crashed(None);
        assert_eq!(summary(&report), "Calm [Marbles crashed \u{b7} send report?]");
        assert!(report.items(Instant::now()).is_empty(), "the marble shows its own words, not a row");
        let rows = report.rows();
        assert_eq!(rows.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(), ["send", "skip"]);
        assert!(rows[0].activity.as_deref().unwrap().contains("never your calendar"));
    }

    #[test]
    fn without_an_inbox_the_report_says_why_it_cannot_send() {
        let mut report = Report::crashed(None);
        report.open("send", Instant::now());
        assert_eq!(report.phase, Phase::Failed(Kind::Crash, BUSY.into()));
        assert_eq!(summary(&report), "Attention [Report not sent \u{b7} try again]");
        assert_eq!(report.rows()[1].name, "Don't send");
    }

    #[test]
    fn a_sent_report_thanks_and_then_leaves() {
        let now = Instant::now();
        let mut report = Report { phase: Phase::Sending(Kind::Crash), post: None };
        said(&mut report, "done", "{}", now);
        assert_eq!(summary(&report), "Success [Report sent \u{b7} thank you]");
        assert_eq!(report.wake(now), Some(LINGER));
        assert!(!report.gone(now));
        assert!(report.gone(now + LINGER));
    }

    #[test]
    fn a_failed_upload_shows_the_reason_and_can_be_retried() {
        let now = Instant::now();
        let mut report = Report { phase: Phase::Sending(Kind::Feedback), post: None };
        said(&mut report, "failed", r#"{"message":"This PC is no longer signed in to Marbles. Sign in again."}"#, now);
        assert_eq!(summary(&report), "Attention [Feedback not sent \u{b7} try again]");
        let rows = report.rows();
        assert_eq!(rows[0].activity.as_deref(), Some("This PC is no longer signed in to Marbles. Sign in again."));
        assert_eq!(rows[1].name, "Close");
        report.open("retry", now);
        assert_eq!(report.phase, Phase::Failed(Kind::Feedback, BUSY.into()));
    }

    #[test]
    fn skipping_sends_the_marble_away() {
        let mut report = Report { phase: Phase::Failed(Kind::Feedback, String::new()), post: None };
        report.open("skip", Instant::now());
        assert!(report.gone(Instant::now()));
    }

    #[test]
    fn a_long_log_is_cut_at_a_line_start() {
        let path = std::env::temp_dir().join(format!("marbles-report-tail-{}.log", std::process::id()));
        std::fs::write(&path, "first line\nsecond line\nthird\n").unwrap();
        assert_eq!(tail(&path, 15), "third\n");
        assert_eq!(tail(&path, 1000), "first line\nsecond line\nthird\n");
        assert_eq!(tail(&path.with_extension("missing"), 1000), "");
        let _ = std::fs::remove_file(path);
    }
}
