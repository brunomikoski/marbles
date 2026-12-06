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
pub static FACE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(BUBBLE, Rule::NonZero));
const LOG_LIMIT: u64 = 500 * 1024;
const DUMP_LIMIT: u64 = 1_000_000;
const LINGER: Duration = Duration::from_secs(5);
pub const UNREACHABLE: &str = "Couldn't reach the Marbles server.";
pub const BUSY: &str = "Marbles is already running. Quit the other copy, then try again.";

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Ask,
    Sending,
    Done(Instant),
    Failed(String),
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

    fn send(&mut self) {
        let Some(post) = self.post.clone() else {
            self.phase = Phase::Failed(BUSY.into());
            return;
        };
        self.phase = Phase::Sending;
        std::thread::spawn(move || {
            let body = match crash::files() {
                Some((log, dump)) => {
                    json!({ "kind": "crash", "version": update::VERSION, "log": tail(&log, LOG_LIMIT), "dump": snapshot(&dump) })
                }
                None => Value::Null,
            };
            let letter = match body.is_null() {
                true => Err("The crash files are gone.".to_string()),
                false => upload(&body),
            };
            let letter = match letter {
                Ok(()) => {
                    crash::discard();
                    ("done", json!({}))
                }
                Err(message) => ("failed", json!({ "message": message })),
            };
            note!("crash report: {}", letter.0);
            post.send(Report::ID, letter.0, letter.1.to_string().into_bytes());
        });
    }

    fn glyph(&self) -> Part {
        match self.phase {
            Phase::Done(..) => Part::Glyph(Glyph::Check, GREEN),
            _ => Part::Glyph(Glyph::Icon(FACE.clone()), INK),
        }
    }

    fn rows(&self) -> Vec<Item> {
        match &self.phase {
            Phase::Ask => vec![
                self.row("send", "Send report", Some("Sends the log and a snapshot, never your calendar."), false),
                self.row("skip", "Don't send", None, false),
            ],
            Phase::Sending => vec![self.row("sending", "Sending report", None, true)],
            Phase::Done(_) => vec![self.row("done", "Report sent", Some("Thank you. We read every report."), false)],
            Phase::Failed(message) => {
                vec![self.row("retry", "Try again", Some(message), false), self.row("skip", "Don't send", None, false)]
            }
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

pub fn upload(body: &Value) -> Result<(), String> {
    let Some(auth) = account::device_auth() else {
        return Err("Sign in to Marbles first.".into());
    };
    let headers = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let Ok((code, text)) = fetch::call("POST", &format!("{}/v1/report", account::API), &headers, body.to_string().as_bytes()) else {
        return Err(UNREACHABLE.into());
    };
    if code == 201 {
        return Ok(());
    }
    let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    Err(reply["message"].as_str().map_or_else(|| format!("The server answered {code}."), str::to_string))
}

pub fn tail(path: &Path, limit: u64) -> String {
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

pub fn snapshot(path: &Path) -> String {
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
        "Send a crash report to the Marbles team"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        reply.send("{}".into());
        let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        self.phase = match path {
            "done" => Phase::Done(now),
            "failed" => Phase::Failed(said["message"].as_str().unwrap_or(UNREACHABLE).to_string()),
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
            Phase::Sending => (Tone::Calm, "Sending report", ""),
            Phase::Done(_) => (Tone::Success, "Report sent", "thank you"),
            Phase::Failed(_) => (Tone::Attention, "Report not sent", "try again"),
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
            ("send", Phase::Ask) | ("retry", Phase::Failed(_)) => self.send(),
            ("skip", _) => {
                crash::discard();
                self.phase = Phase::Dismissed;
            }
            _ => {}
        }
        Action::None
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let Phase::Done(at) = self.phase else {
            return None;
        };
        LINGER.checked_sub(now.duration_since(at)).filter(|wait| !wait.is_zero())
    }

    fn gone(&self, now: Instant) -> bool {
        match self.phase {
            Phase::Dismissed => true,
            Phase::Done(at) => now.duration_since(at) >= LINGER,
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
        assert_eq!(report.phase, Phase::Failed(BUSY.into()));
        assert_eq!(summary(&report), "Attention [Report not sent \u{b7} try again]");
        assert_eq!(report.rows()[1].name, "Don't send");
    }

    #[test]
    fn a_sent_report_thanks_and_then_leaves() {
        let now = Instant::now();
        let mut report = Report { phase: Phase::Sending, post: None };
        said(&mut report, "done", "{}", now);
        assert_eq!(summary(&report), "Success [Report sent \u{b7} thank you]");
        assert_eq!(report.wake(now), Some(LINGER));
        assert_eq!(report.wake(now + LINGER), None);
        assert!(!report.gone(now));
        assert!(report.gone(now + LINGER));
    }

    #[test]
    fn a_failed_upload_shows_the_reason_and_can_be_retried() {
        let now = Instant::now();
        let mut report = Report { phase: Phase::Sending, post: None };
        said(&mut report, "failed", r#"{"message":"This PC is no longer signed in to Marbles. Sign in again."}"#, now);
        assert_eq!(summary(&report), "Attention [Report not sent \u{b7} try again]");
        let rows = report.rows();
        assert_eq!(rows[0].activity.as_deref(), Some("This PC is no longer signed in to Marbles. Sign in again."));
        assert_eq!(rows[1].name, "Don't send");
        report.open("retry", now);
        assert_eq!(report.phase, Phase::Failed(BUSY.into()));
    }

    #[test]
    fn skipping_sends_the_marble_away() {
        let mut report = Report { phase: Phase::Failed(String::new()), post: None };
        report.open("skip", Instant::now());
        assert!(report.gone(Instant::now()));
    }

    #[test]
    fn a_long_log_is_cut_at_a_line_start() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("tail.log");
        std::fs::write(&path, "first line\nsecond line\nthird\n").unwrap();
        assert_eq!(tail(&path, 15), "third\n");
        assert_eq!(tail(&path, 1000), "first line\nsecond line\nthird\n");
        assert_eq!(tail(&path.with_extension("missing"), 1000), "");
    }
}
