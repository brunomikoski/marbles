use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use crate::crash;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::machine;
use crate::secure;
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tone};
use crate::update;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const BUBBLE: &str = "M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H10l-5 4v-4H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z";
static FACE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(BUBBLE, Rule::NonZero));
const HAPPENED: &str = "Marbles crashed and closed by itself.";
const GITHUB: &str = "github";
const LOG: &str = "log";
const DISMISS: &str = "dismiss";

pub fn bug_url(version: &str, windows: &str) -> String {
    let query = secure::form(&[("template", "bug.yml"), ("version", version), ("windows", windows), ("happened", HAPPENED)]);
    format!("{}/issues/new?{query}", crate::REPO)
}

pub struct Report {
    dismissed: bool,
}

impl Report {
    pub const ID: &'static str = "report";

    pub fn crashed() -> Self {
        Self { dismissed: false }
    }

    fn rows(&self) -> Vec<Item> {
        if self.dismissed {
            return Vec::new();
        }
        vec![
            row(GITHUB, "Report on GitHub", Some("Fills in your Marbles and Windows versions.")),
            row(LOG, "Show the log", Some("The log and crash snapshot, to attach if you like.")),
            row(DISMISS, "Dismiss", None),
        ]
    }
}

fn row(key: &str, title: &str, how: Option<&str>) -> Item {
    Item {
        key: key.into(),
        status: Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Icon(FACE.clone()), INK), Part::Title(title.into())]),
        busy: false,
        source: "",
        name: title.into(),
        activity: how.map(str::to_string),
        row: Default::default(),
        ask: None,
    }
}

fn log_folder() -> Option<String> {
    let (log, _) = crash::files()?;
    Some(log.parent()?.to_string_lossy().into_owned())
}

impl Integration for Report {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Crash"
    }

    fn summary(&self) -> &str {
        "After a crash, report it on GitHub or find the log"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send("{}".into());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        Vec::new()
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        vec![Section::Rows(self.rows())]
    }

    fn idle(&self, _: Instant) -> Status {
        Status::new(
            Tone::Calm,
            vec![Part::Glyph(Glyph::Icon(FACE.clone()), INK), Part::Title("Marbles crashed".into()), Part::Detail("report it?".into())],
        )
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        match key {
            GITHUB => Action::Open(bug_url(update::VERSION, &machine::windows())),
            LOG => log_folder().map_or(Action::None, Action::Open),
            DISMISS => {
                crash::discard();
                self.dismissed = true;
                Action::None
            }
            _ => Action::None,
        }
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn gone(&self, _: Instant) -> bool {
        self.dismissed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_crash_the_marble_offers_github_the_log_and_dismiss() {
        let report = Report::crashed();
        assert_eq!(report.idle(Instant::now()).conform().summary(), "Calm [Marbles crashed \u{b7} report it?]");
        assert!(report.items(Instant::now()).is_empty(), "the marble shows its own words, not a row");
        let rows = report.rows();
        assert_eq!(rows.iter().map(|row| row.key.as_str()).collect::<Vec<_>>(), [GITHUB, LOG, DISMISS]);
    }

    #[test]
    fn the_github_link_fills_the_bug_form_and_never_carries_the_log() {
        let url = bug_url("0.2.0", "Windows 11 Pro 24H2 (build 26100.1)");
        let (page, query) = url.split_once('?').unwrap();
        assert_eq!(page, "https://github.com/brunomikoski/marbles/issues/new");
        let field =
            |key: &str| query.split('&').find_map(|pair| pair.strip_prefix(&format!("{key}="))).map(secure::unescape).unwrap_or_default();
        assert_eq!(field("template"), "bug.yml");
        assert_eq!(field("version"), "0.2.0");
        assert_eq!(field("windows"), "Windows 11 Pro 24H2 (build 26100.1)");
        assert!(field("happened").contains("crashed"));
        assert_eq!(query.split('&').count(), 4, "only the form's fields: {query}");
    }

    #[test]
    fn dismissing_sends_the_marble_away() {
        let mut report = Report::crashed();
        assert!(!report.gone(Instant::now()));
        report.dismissed = true;
        assert!(report.gone(Instant::now()));
        assert!(report.rows().is_empty());
    }
}
