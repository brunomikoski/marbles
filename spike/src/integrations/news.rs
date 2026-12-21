use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::integrations::welcome;
use crate::status::{
    self, Action, BarList, BarRow, Cell, Glyph, Hero, Integration, Item, Meter, Note, Part, Sample, Section, SeriesStyle, Status, Strip,
    Tone, LINGER,
};
use crate::update;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const HIGHLIGHTS: &str = "Highlights";
const EVERYTHING: &str = "See everything that changed";
const SHOWN: usize = 6;
const SHOWCASE_SHOWN: usize = 4;
const TEXT_LIMIT: usize = 160;
const KEY: &str = "notes";
const UPGRADE: &str = "upgrade";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Showcase {
    RichCards,
    NewControls,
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
        let notes = match highlights(&raw) {
            Some(notes) => notes,
            None => {
                let limit = if showcase.is_some() { SHOWCASE_SHOWN } else { SHOWN };
                shown(raw.into_iter().filter(|note| !(note.heading && note.text == HIGHLIGHTS)).collect(), limit)
            }
        };
        Self {
            version: version.to_string(),
            notes,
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
            row: crate::status::Row { kind: crate::status::RowKind::Action, ..Default::default() },
            ask: None,
        }
    }

    fn upgrade_prompt(&self) -> String {
        let visuals = match self.showcase {
            Some(Showcase::NewControls) => {
                "meters (quota and budget bars), strip (pill-bar history), pages (switchable card views), smooth \"line\" sparklines on hero, and balanced 2x2 layouts for 4 tiles"
            }
            Some(Showcase::RichCards) | None => {
                "hero (featured KPI, badge, sparkline), bars (ranked breakdown with fill bars), and notes (clickable bullets)"
            }
        };
        let intro = format!(
            "Marbles just added new card visuals for custom marbles: {visuals}. Include per-item open links on hero, bars rows, tiles, and notes wherever clicking an item can take me straight to its page. Run \"{}\" guide and read it first.",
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
    let matches = |predicate: fn(&str) -> bool| notes.iter().any(|note| !note.heading && predicate(&note.text.to_ascii_lowercase()));
    if matches(|lower| lower.contains("custom marble") && lower.contains("meters") && lower.contains("strip")) {
        return Some(Showcase::NewControls);
    }
    matches(|lower| lower.contains("custom marble") && lower.contains("hero") && lower.contains("bars")).then_some(Showcase::RichCards)
}

fn preview_sample(showcase: Showcase) -> Sample {
    let (title, detail, sections) = match showcase {
        Showcase::RichCards => {
            ("Acme Store", "Hero \u{b7} Bars", vec![Section::Hero(Box::new(preview_hero())), Section::Bars(preview_bars())])
        }
        Showcase::NewControls => (
            "Acme API",
            "Line \u{b7} Strip \u{b7} Meters",
            vec![
                Section::Hero(Box::new(preview_api_hero())),
                Section::Strip(Box::new(preview_uptime_strip())),
                Section::Meters(preview_meters()),
            ],
        ),
    };
    Sample {
        heading: "Example custom marble".into(),
        badge: "Sample".into(),
        title: title.into(),
        detail: detail.into(),
        caption: "Sample data showing how custom marbles can look.".into(),
        sections,
    }
}

fn preview_hero() -> Hero {
    Hero {
        key: "preview-hero".into(),
        value: "$4,486".into(),
        note: "68 orders".into(),
        badge: "+21.6%".into(),
        series: vec![36.0, 52.0, 44.0, 68.0, 58.0, 76.0, 70.0, 96.0],
        style: SeriesStyle::Bars,
        accent: Some(GREEN),
        clickable: false,
    }
}

fn preview_bars() -> BarList {
    BarList {
        heading: "Top sellers".into(),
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

fn preview_api_hero() -> Hero {
    Hero {
        key: "preview-api-hero".into(),
        value: "99.9%".into(),
        note: "Avg 42 ms".into(),
        badge: "Healthy".into(),
        series: vec![48.0, 44.0, 46.0, 41.0, 39.0, 42.0],
        style: SeriesStyle::Line,
        accent: Some(GREEN),
        clickable: false,
    }
}

fn preview_uptime_strip() -> Strip {
    let mut cells = vec![Cell::Tone(Tone::Success); 14];
    cells[9] = Cell::Tone(Tone::Attention);
    Strip {
        key: "preview-uptime".into(),
        label: "Uptime".into(),
        value: "14d".into(),
        cells,
        start: "14d ago".into(),
        end: "Today".into(),
        accent: Some(GREEN),
        clickable: false,
    }
}

fn preview_meters() -> Vec<Meter> {
    vec![
        Meter {
            key: "preview-quota".into(),
            label: "API quota".into(),
            used: 0.42,
            pending: None,
            value: "42%".into(),
            note: "resets 6h".into(),
        },
        Meter {
            key: "preview-budget".into(),
            label: "Storage".into(),
            used: 0.68,
            pending: None,
            value: "68%".into(),
            note: "6.8 GB".into(),
        },
    ]
}

fn highlights(notes: &[Note]) -> Option<Vec<Note>> {
    let start = notes.iter().position(|note| note.heading && note.text == HIGHLIGHTS)?;
    let mut kept: Vec<Note> = notes[start + 1..]
        .iter()
        .take_while(|note| !note.heading)
        .map(|note| Note { key: note.key.clone(), text: clip(&note.text), heading: false })
        .collect();
    if kept.is_empty() {
        return None;
    }
    kept.push(Note { key: KEY.into(), text: EVERYTHING.into(), heading: false });
    Some(kept)
}

fn changelog(version: &str) -> String {
    format!("{}/changelog#{version}", crate::SITE)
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
        if let Some(showcase) = self.showcase {
            out.push(Section::Sample(Box::new(preview_sample(showcase))));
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
            self.leaves = Some(now + LINGER);
            return Action::Copy(self.upgrade_prompt(), Box::new(Action::None));
        }
        Action::Open(changelog(&self.version))
    }

    fn copy_result(&mut self, copied: bool) {
        self.copied = copied;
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
        assert_eq!(news.open(KEY, now), Action::Open("https://marbles.bar/changelog#0.2.0".into()));
    }

    #[test]
    fn a_release_with_highlights_shows_only_them_and_links_the_rest() {
        let log = "## [0.2.0] - 2026-12-10

### Highlights

- A new weather marble.
- More ways to style your custom marbles.

### Added

- One.
- Two.
";
        let news = News::new("0.2.0", log);
        assert_eq!(texts(&news), ["A new weather marble.", "More ways to style your custom marbles.", "See everything that changed"]);
    }

    #[test]
    fn an_empty_highlights_section_falls_back_to_the_changes() {
        let log = "## [0.2.0] - 2026-12-10

### Highlights

### Added

- One.
";
        let news = News::new("0.2.0", log);
        assert_eq!(texts(&news), ["Added", "One."]);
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
        assert_eq!(sections.len(), 3);
        assert!(matches!(sections[0], Section::Notes(_)));
        let Section::Sample(sample) = &sections[1] else {
            panic!("expected Sample showcase frame");
        };
        assert_eq!(sample.heading, "Example custom marble");
        assert_eq!(sample.badge, "Sample");
        assert_eq!(sample.title, "Acme Store");
        assert_eq!(sample.detail, "Hero \u{b7} Bars");
        assert_eq!(sample.caption, "Sample data showing how custom marbles can look.");
        assert_eq!(sample.sections.len(), 2);
        let Section::Hero(hero) = &sample.sections[0] else {
            panic!("expected Hero preview inside Sample");
        };
        assert_eq!(hero.value, "$4,486");
        assert_eq!(hero.note, "68 orders");
        assert_eq!(hero.accent, Some(GREEN));
        assert!(!hero.clickable);
        let Section::Bars(bars) = &sample.sections[1] else {
            panic!("expected Bars preview inside Sample");
        };
        assert_eq!(bars.heading, "Top sellers");
        assert_eq!(bars.rows.len(), 2);
        assert_eq!(bars.accent, Some(GREEN));
        assert!(bars.rows.iter().all(|r| !r.clickable));
        let Section::Rows(rows) = &sections[2] else {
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

        news.copy_result(false);
        assert!(!news.copied);
        news.copy_result(true);
        let Section::Rows(after) = &news.sections(now)[2] else {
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
        let Section::Rows(rows) = &news.sections(Instant::now())[2] else {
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
    fn clicking_a_release_note_opens_the_full_changelog_at_that_version() {
        let log = "\
## [0.2.0] - 2026-12-10

### Added

- Custom marbles now support `hero`, `bars`, and `notes`.
";
        let mut news = News::new("0.2.0", log);
        assert_eq!(news.open(KEY, Instant::now()), Action::Open("https://marbles.bar/changelog#0.2.0".into()));
    }

    #[test]
    fn the_release_that_ships_rich_cards_triggers_their_showcase() {
        let news = News::new("0.1.0-dev.5", update::CHANGELOG);
        let sections = news.sections(Instant::now());
        assert_eq!(sections.len(), 3);
        assert!(matches!(sections[1], Section::Sample(_)));
    }

    #[test]
    fn the_release_that_ships_new_controls_previews_them_in_a_sample_frame() {
        let mut news = News::new("0.1.0-dev.6", update::CHANGELOG).with_upgrade(&["codex".into()], "marbles-cli", Vec::new(), None);
        let sections = news.sections(Instant::now());
        assert_eq!(sections.len(), 3);
        let Section::Sample(sample) = &sections[1] else {
            panic!("expected Sample showcase frame");
        };
        assert_eq!(sample.heading, "Example custom marble");
        assert_eq!(sample.badge, "Sample");
        assert_eq!(sample.title, "Acme API");
        assert_eq!(sample.detail, "Line \u{b7} Strip \u{b7} Meters");
        assert_eq!(sample.sections.len(), 3);
        assert!(matches!(&sample.sections[0], Section::Hero(h) if h.style == SeriesStyle::Line && h.value == "99.9%" && !h.clickable));
        assert!(matches!(&sample.sections[1], Section::Strip(s) if s.cells.len() == 14 && !s.clickable));
        assert!(matches!(&sample.sections[2], Section::Meters(m) if m.len() == 2));

        let Action::Copy(prompt, _) = news.open(UPGRADE, Instant::now()) else {
            panic!("expected copied prompt");
        };
        assert!(prompt.contains("meters"), "{prompt}");
        assert!(prompt.contains("strip"), "{prompt}");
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
