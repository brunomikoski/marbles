use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::integrations::welcome;
use crate::status::{self, Action, BarList, BarRow, Glyph, Hero, Integration, Item, Note, Part, Section, Status, Tone, LINGER};
use crate::update;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const RELEASES: &str = "https://github.com/brunomikoski/marbles-releases/releases";
const SHOWN: usize = 6;
const SHOWCASE_SHOWN: usize = 4;
const TEXT_LIMIT: usize = 160;
const KEY: &str = "notes";
const UPGRADE: &str = "upgrade";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Showcase {
    RichCards,
}

pub struct News {
    version: String,
    notes: Vec<Note>,
    showcase: Option<Showcase>,
    tools: String,
    cli: String,
    custom: Vec<(String, String)>,
    packages: Option<PathBuf>,
    copied: bool,
    leaves: Option<Instant>,
}

impl News {
    pub const ID: &'static str = "news";

    pub fn new(version: &str, changelog: &str) -> Self {
        let raw = update::notes(changelog, version);
        let showcase = detect_showcase(&raw);
        let limit = if showcase.is_some() { SHOWCASE_SHOWN } else { SHOWN };
        Self {
            version: version.to_string(),
            notes: shown(raw, limit),
            showcase,
            tools: welcome::tools(&[]),
            cli: "marbles-cli".into(),
            custom: Vec::new(),
            packages: None,
            copied: false,
            leaves: None,
        }
    }

    pub fn with_upgrade(mut self, detected: &[String], cli: &str, custom: Vec<(String, String)>, packages: Option<PathBuf>) -> Self {
        self.tools = welcome::tools(detected);
        self.cli = cli.to_string();
        self.custom = custom;
        self.packages = packages;
        self
    }

    fn upgrade_row(&self) -> Item {
        let (glyph, title, detail, activity) = if self.copied {
            (Part::Glyph(Glyph::Check, GREEN), "Copied", "now paste it", format!("Paste it into {}.", self.tools))
        } else if !self.custom.is_empty() {
            let activity = match self.custom.as_slice() {
                [(_, name)] => format!("Refresh {name} for new cards in {}.", self.tools),
                list => format!("Refresh {} custom marbles in {}.", list.len(), self.tools),
            };
            (Part::Glyph(Glyph::Spark, INK), "Upgrade your marbles", "copy prompt", activity)
        } else {
            (Part::Glyph(Glyph::Spark, INK), "Try the new cards", "copy prompt", format!("Ask {} to build one with charts.", self.tools))
        };
        Item {
            key: UPGRADE.into(),
            status: Status::new(Tone::Calm, vec![glyph, Part::Title(title.into()), Part::Detail(detail.into())]),
            busy: false,
            source: "",
            name: title.into(),
            activity: Some(activity),
            ask: None,
        }
    }

    fn upgrade_prompt(&self) -> String {
        let intro = format!(
            "Marbles just added new card visuals for custom marbles: hero (featured KPI, badge, sparkline), bars (ranked breakdown with fill bars), and notes (clickable bullets). Include per-item open links on hero, bars rows, tiles, and notes wherever clicking an item can take me straight to its page. Run \"{}\" guide and read it first.",
            self.cli
        );
        if self.custom.is_empty() {
            return format!("{intro} Then ask what I'd like to track and build a custom marble using the new cards.");
        }
        let list: Vec<String> = self.custom.iter().map(|(id, title)| format!("{title} ({id})")).collect();
        let folder = match &self.packages {
            Some(dir) => format!(" (packages folder: \"{}\")", dir.display()),
            None => String::new(),
        };
        format!(
            "{intro} Then review my existing custom marbles ({}){folder} and suggest which ones would look better with the new cards. Update only the ones I pick.",
            list.join(", ")
        )
    }
}

fn detect_showcase(notes: &[Note]) -> Option<Showcase> {
    notes
        .iter()
        .any(|note| {
            if note.heading {
                return false;
            }
            let lower = note.text.to_ascii_lowercase();
            lower.contains("custom marble") && lower.contains("hero") && lower.contains("bars")
        })
        .then_some(Showcase::RichCards)
}

fn preview_hero() -> Hero {
    Hero {
        key: "preview-hero".into(),
        value: "$4,486".into(),
        note: "New card \u{b7} 68 orders".into(),
        badge: "+21.6%".into(),
        series: vec![36.0, 52.0, 44.0, 68.0, 58.0, 76.0, 70.0, 96.0],
        style: crate::status::SeriesStyle::Bars,
        accent: Some(GREEN),
        clickable: false,
    }
}

fn preview_bars() -> BarList {
    BarList {
        heading: "New card \u{b7} Top sellers".into(),
        rows: vec![
            BarRow {
                key: "preview-mat".into(),
                label: "Studio Desk Mat".into(),
                detail: "27 sold".into(),
                value: "$1,620".into(),
                fill: Some(0.92),
                clickable: false,
            },
            BarRow {
                key: "preview-caps".into(),
                label: "Aluminum Keycap Set".into(),
                detail: "20 sold".into(),
                value: "$1,340".into(),
                fill: Some(0.76),
                clickable: false,
            },
        ],
        accent: Some(GREEN),
    }
}

fn shown(notes: Vec<Note>, limit: usize) -> Vec<Note> {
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
        if bullets == limit {
            continue;
        }
        bullets += 1;
        note.text = clip(&note.text);
        kept.push(note);
    }
    while kept.last().is_some_and(|note| note.heading) {
        kept.pop();
    }
    if total > limit {
        let text = format!("{} more changes. Click to read them all.", total - limit);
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
        let mut out = vec![Section::Notes(self.notes.clone())];
        if self.showcase == Some(Showcase::RichCards) {
            out.push(Section::Hero(Box::new(preview_hero())));
            out.push(Section::Bars(preview_bars()));
            out.push(Section::Rows(vec![self.upgrade_row()]));
        }
        out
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

    fn open(&mut self, key: &str, now: Instant) -> Action {
        if key == UPGRADE {
            self.copied = true;
            self.leaves = Some(now + LINGER);
            return Action::Copy(self.upgrade_prompt(), Box::new(Action::None));
        }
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

    #[test]
    fn a_release_with_rich_cards_previews_them_and_offers_an_upgrade_prompt() {
        let log = "\
## [0.2.0] - 2026-12-10

### Added

- Custom marbles now support `hero`, `bars`, and `notes` card sections.
- Another change.
";
        let cli = r"C:\Users\x\AppData\Local\Marbles\current\marbles-cli.exe";
        let pkg = PathBuf::from(r"C:\Users\x\AppData\Local\Marbles\data\packages");
        let mut news = News::new("0.2.0", log).with_upgrade(
            &["claude".into()],
            cli,
            vec![("island/sales".into(), "Website sales".into()), ("island/visitors".into(), "Visitors".into())],
            Some(pkg.clone()),
        );
        let now = Instant::now();
        let sections = news.sections(now);
        assert_eq!(sections.len(), 4);
        assert!(matches!(sections[0], Section::Notes(_)));
        let Section::Hero(hero) = &sections[1] else {
            panic!("expected Hero preview");
        };
        assert_eq!(hero.value, "$4,486");
        assert_eq!(hero.accent, Some(GREEN));
        assert!(!hero.clickable);
        let Section::Bars(bars) = &sections[2] else {
            panic!("expected Bars preview");
        };
        assert_eq!(bars.rows.len(), 2);
        assert_eq!(bars.accent, Some(GREEN));
        assert!(bars.rows.iter().all(|r| !r.clickable));
        let Section::Rows(rows) = &sections[3] else {
            panic!("expected upgrade row");
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, UPGRADE);
        assert_eq!(rows[0].name, "Upgrade your marbles");
        assert_eq!(rows[0].activity.as_deref(), Some("Refresh 2 custom marbles in Claude Code."));

        let Action::Copy(prompt, then) = news.open(UPGRADE, now) else {
            panic!("upgrade row should copy prompt");
        };
        assert_eq!(*then, Action::None);
        assert!(prompt.contains(&format!("\"{cli}\" guide")), "{prompt}");
        assert!(prompt.contains("per-item open links"), "{prompt}");
        assert!(prompt.contains("Website sales (island/sales)"), "{prompt}");
        assert!(prompt.contains("Visitors (island/visitors)"), "{prompt}");
        assert!(prompt.contains(&pkg.display().to_string()), "{prompt}");

        let Section::Rows(after) = &news.sections(now)[3] else {
            panic!("expected copied row");
        };
        assert_eq!(after[0].status.clone().conform().summary(), "Calm [Copied \u{b7} now paste it]");
        assert_eq!(after[0].activity.as_deref(), Some("Paste it into Claude Code."));
    }

    #[test]
    fn without_existing_custom_marbles_the_upgrade_row_offers_building_one() {
        let log = "\
## [0.2.0] - 2026-12-10

### Added

- Custom marbles now support `hero`, `bars`, and `notes`.
";
        let mut news = News::new("0.2.0", log).with_upgrade(&["codex".into()], "marbles-cli", Vec::new(), None);
        let Section::Rows(rows) = &news.sections(Instant::now())[3] else {
            panic!("expected try row");
        };
        assert_eq!(rows[0].name, "Try the new cards");
        assert_eq!(rows[0].activity.as_deref(), Some("Ask Codex to build one with charts."));
        let Action::Copy(prompt, _) = news.open(UPGRADE, Instant::now()) else {
            panic!("expected copied prompt");
        };
        assert!(prompt.contains("build a custom marble using the new cards"), "{prompt}");
    }

    #[test]
    fn clicking_a_release_note_still_opens_the_release_page() {
        let log = "\
## [0.2.0] - 2026-12-10

### Added

- Custom marbles now support `hero`, `bars`, and `notes`.
";
        let mut news = News::new("0.2.0", log);
        assert_eq!(news.open(KEY, Instant::now()), Action::Open(format!("{RELEASES}/tag/v0.2.0")));
    }

    #[test]
    fn the_release_that_ships_rich_cards_triggers_their_showcase() {
        let news = News::new("0.1.0-dev.5", update::CHANGELOG);
        assert_eq!(news.sections(Instant::now()).len(), 4);
    }

    #[test]
    fn a_release_with_a_showcase_clips_long_release_notes_tighter() {
        let log = "\
## [0.2.0] - 2026-12-10

### Added

- Custom marbles now support `hero`, `bars`, and `notes`.
- Two.
- Three.
- Four.
- Five.
- Six.
";
        let news = News::new("0.2.0", log);
        assert_eq!(
            texts(&news),
            [
                "Added",
                "Custom marbles now support hero, bars, and notes.",
                "Two.",
                "Three.",
                "Four.",
                "2 more changes. Click to read them all."
            ]
        );
    }
}
