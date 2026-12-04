use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::status::{self, Action, Glyph, Integration, Item, Note, Part, Section, Status, Tone, LINGER};
use crate::update;

const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const RELEASES: &str = "https://github.com/brunomikoski/marbles-releases/releases";
const SHOWN: usize = 6;
const TEXT_LIMIT: usize = 160;
const KEY: &str = "notes";

pub struct News {
    version: String,
    notes: Vec<Note>,
    leaves: Option<Instant>,
}

impl News {
    pub const ID: &'static str = "news";

    pub fn new(version: &str, changelog: &str) -> Self {
        Self { version: version.to_string(), notes: shown(update::notes(changelog, version)), leaves: None }
    }
}

fn shown(notes: Vec<Note>) -> Vec<Note> {
    let total = notes.iter().filter(|note| !note.heading).count();
    if total == 0 {
        return vec![Note { key: KEY.into(), text: "Fixes and polish.".into(), heading: false }];
    }
    let mut kept = Vec::new();
    let mut bullets = 0;
    for mut note in notes {
        if note.heading {
            kept.push(note);
            continue;
        }
        if bullets == SHOWN {
            continue;
        }
        bullets += 1;
        note.text = clip(&note.text);
        kept.push(note);
    }
    while kept.last().is_some_and(|note| note.heading) {
        kept.pop();
    }
    if total > SHOWN {
        let text = format!("{} more changes. Click to read them all.", total - SHOWN);
        kept.push(Note { key: KEY.into(), text, heading: false });
    }
    kept
}

fn clip(text: &str) -> String {
    if text.chars().count() <= TEXT_LIMIT {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(TEXT_LIMIT - 1).collect();
    cut.push('\u{2026}');
    cut
}

impl Integration for News {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "What's new"
    }

    fn summary(&self) -> &str {
        "What changed in the update Marbles just installed"
    }

    fn receive(&mut self, _: &str, _: &[u8], _: Reply, _: Instant) {}

    fn items(&self, _: Instant) -> Vec<Item> {
        Vec::new()
    }

    fn sections(&self, _: Instant) -> Vec<Section> {
        vec![Section::Notes(self.notes.clone())]
    }

    fn idle(&self, _: Instant) -> Status {
        let mut title = format!("Updated to {}", self.version);
        if title.chars().count() > status::TEXT_LIMIT {
            title = "Updated".into();
        }
        Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Check, GREEN), Part::Title(title), Part::Detail("What's new".into())])
    }

    fn header(&self, _: Instant) -> Vec<Part> {
        vec![Part::Detail(self.version.clone())]
    }

    fn open(&mut self, _: &str, _: Instant) -> Action {
        Action::Open(format!("{RELEASES}/tag/v{}", self.version))
    }

    fn seen(&mut self, _: &str, now: Instant) {
        self.leaves = Some(now + LINGER);
    }

    fn gone(&self, now: Instant) -> bool {
        self.leaves.is_some_and(|at| now >= at)
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        self.leaves?.checked_duration_since(now).filter(|wait| !wait.is_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
## [0.2.0] - 2026-12-10

### Added

- One.
- Two.
- Three.
- Four.
- Five.
- Six.

### Fixed

- Seven.
- Eight.
";

    fn texts(news: &News) -> Vec<String> {
        let Section::Notes(notes) = &news.sections(Instant::now())[0] else {
            panic!("no notes");
        };
        notes.iter().map(|note| note.text.clone()).collect()
    }

    #[test]
    fn the_marble_says_which_version_arrived() {
        let news = News::new("0.2.0", LOG);
        let status = news.idle(Instant::now()).conform();
        assert_eq!(status.summary(), "Calm [Updated to 0.2.0 \u{b7} What's new]");
    }

    #[test]
    fn a_version_too_long_for_the_marble_stays_whole_on_the_card() {
        let news = News::new("0.1.0-dev.12", LOG);
        let status = news.idle(Instant::now()).conform();
        assert_eq!(status.summary(), "Calm [Updated \u{b7} What's new]");
        assert_eq!(news.header(Instant::now()), [Part::Detail("0.1.0-dev.12".into())]);
    }

    #[test]
    fn a_long_release_shows_six_changes_and_points_to_the_rest() {
        let news = News::new("0.2.0", LOG);
        assert_eq!(texts(&news), ["Added", "One.", "Two.", "Three.", "Four.", "Five.", "Six.", "2 more changes. Click to read them all."]);
    }

    #[test]
    fn a_version_without_notes_still_says_something() {
        let news = News::new("0.3.0", LOG);
        assert_eq!(texts(&news), ["Fixes and polish."]);
    }

    #[test]
    fn the_marble_leaves_a_while_after_its_card_was_last_seen() {
        let mut news = News::new("0.2.0", LOG);
        let now = Instant::now();
        assert!(!news.gone(now));
        assert_eq!(news.wake(now), None);
        news.seen(KEY, now);
        assert!(!news.gone(now), "it stays in case the user looks again");
        assert_eq!(news.wake(now), Some(LINGER));
        let again = now + LINGER / 2;
        news.seen(KEY, again);
        assert!(!news.gone(now + LINGER), "another look starts the wait over");
        assert!(news.gone(again + LINGER));
        assert_eq!(news.open(KEY, now), Action::Open(format!("{RELEASES}/tag/v0.2.0")));
    }

    #[test]
    fn long_changes_are_clipped() {
        let long = "word ".repeat(100);
        assert_eq!(clip(&long).chars().count(), TEXT_LIMIT);
        assert!(clip(&long).ends_with('\u{2026}'));
    }
}
