use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tone, LINGER};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const COPY: &str = "copy";
const GUIDE: &str = "guide";

pub struct Welcome {
    tools: String,
    prompt: String,
    copied: bool,
    leaves: Option<Instant>,
}

impl Welcome {
    pub const ID: &'static str = "welcome";

    pub fn new(detected: &[String], cli: &str) -> Self {
        Self { tools: tools(detected), prompt: prompt(cli), copied: false, leaves: None }
    }
}

fn row(key: &str, glyph: Part, title: &str, detail: &str, how: String) -> Item {
    Item {
        key: key.into(),
        status: Status::new(Tone::Calm, vec![glyph, Part::Title(title.into()), Part::Detail(detail.into())]),
        busy: false,
        source: "",
        name: title.into(),
        activity: Some(how),
        row: crate::status::Row { kind: crate::status::RowKind::Action, ..Default::default() },
        ask: None,
    }
}

pub(crate) fn tools(detected: &[String]) -> String {
    let names: Vec<&str> = detected
        .iter()
        .filter_map(|id| match id.as_str() {
            "claude" => Some("Claude Code"),
            "codex" => Some("Codex"),
            "antigravity" => Some("Antigravity"),
            _ => None,
        })
        .collect();
    match names.as_slice() {
        [] => "Claude Code or Codex".into(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

fn prompt(cli: &str) -> String {
    format!(
        "Marbles is the widget bar in my Windows taskbar. Run \"{cli}\" guide and read it first. Then suggest a few marbles I'd use every day: ask me what I check often, and build only the ones I pick."
    )
}

impl Integration for Welcome {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Make it yours"
    }

    fn summary(&self) -> &str {
        "Ask your own AI to build marbles for what you check every day"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send("{}".into());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let copy = match self.copied {
            true => {
                row(COPY, Part::Glyph(Glyph::Check, GREEN), "Copied", "now paste it", "Your AI asks what you check, then builds it.".into())
            }
            false => row(COPY, Part::Glyph(Glyph::Spark, INK), "Copy a prompt", "for your AI", format!("Paste it into {}.", self.tools)),
        };
        let guide = row(
            GUIDE,
            Part::Glyph(Glyph::Star, INK),
            "Open the guide",
            "Examples",
            "Track a price, a countdown or your shop’s sales.".into(),
        );
        vec![copy, guide]
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        vec![Section::Rows(self.items(now))]
    }

    fn idle(&self, _: Instant) -> Status {
        Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Spark, INK), Part::Title("Make it yours".into())])
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        match key {
            COPY => Action::Copy(self.prompt.clone(), Box::new(Action::None)),
            GUIDE => Action::Open(format!("{}/guide#claude", crate::SITE)),
            _ => Action::None,
        }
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

    fn widget(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLI: &str = r"C:\Users\x\AppData\Local\Marbles\current\marbles-cli.exe";

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_copied_prompt_tells_any_agent_where_the_rules_are() {
        let mut welcome = Welcome::new(&ids(&["codex"]), CLI);
        let Action::Copy(text, then) = welcome.open(COPY, Instant::now()) else {
            panic!("copy puts the prompt on the clipboard");
        };
        assert!(text.contains(&format!("\"{CLI}\" guide")), "{text}");
        assert!(text.contains("build only the ones I pick"), "{text}");
        assert_eq!(*then, Action::None);
        welcome.copy_result(false);
        assert!(!welcome.copied);
        welcome.copy_result(true);
        let rows = welcome.items(Instant::now());
        assert_eq!(rows[0].status.clone().conform().summary(), "Calm [Copied \u{b7} now paste it]");
    }

    #[test]
    fn the_card_names_the_ai_tools_on_this_pc() {
        let how = |detected: &[&str]| Welcome::new(&ids(detected), CLI).items(Instant::now())[0].activity.clone().unwrap_or_default();
        assert_eq!(how(&[]), "Paste it into Claude Code or Codex.", "a chat on claude.ai can't reach the PC");
        assert_eq!(how(&["claude"]), "Paste it into Claude Code.");
        assert_eq!(how(&["claude", "antigravity", "codex"]), "Paste it into Claude Code, Antigravity or Codex.");
    }

    #[test]
    fn more_ideas_opens_the_guide_s_ask_your_ai_section() {
        let mut welcome = Welcome::new(&[], CLI);
        assert_eq!(welcome.open(GUIDE, Instant::now()), Action::Open(format!("{}/guide#claude", crate::SITE)));
    }

    #[test]
    fn the_marble_leaves_a_while_after_its_card_was_seen() {
        let mut welcome = Welcome::new(&[], CLI);
        let now = Instant::now();
        assert!(!welcome.gone(now));
        assert_eq!(welcome.wake(now), None);
        welcome.seen(COPY, now);
        assert!(!welcome.gone(now), "it stays in case the user looks again");
        assert!(welcome.gone(now + LINGER));
    }
}
