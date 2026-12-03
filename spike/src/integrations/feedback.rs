use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::crash;
use crate::draft::{Draft, Edit};
use crate::draw::Rgba;
use crate::inbox::{Post, Reply};
use crate::integrations::report::{self, snapshot, tail, BUSY, FACE, UNREACHABLE};
use crate::status::{Check, Compose, Delivery, Glyph, Integration, Item, Part, Section, Status, Tone};
use crate::update;

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const FIELD: &str = "note";
const LIMIT: usize = 500;
const THANKS: Duration = Duration::from_secs(6);
const THIS_LOG: u64 = 384 * 1024;
const LAST_LOG: u64 = 112 * 1024;
const HINT: &str = "What happened, or what would you like Marbles to do?";
const ALSO: &str = "Also sends your setup: your marbles, Windows, screens and memory. Never your calendar.";
const EMPTY: &str = "Write a few words first.";

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Writing,
    Sending,
    Sent(Instant),
    Failed(String),
}

pub struct Feedback {
    draft: Draft,
    log: bool,
    dump: bool,
    empty: bool,
    phase: Phase,
    post: Option<Post>,
}

impl Feedback {
    pub const ID: &'static str = "feedback";

    pub fn new(post: Option<Post>) -> Self {
        Self { draft: Draft::default(), log: true, dump: false, empty: false, phase: Phase::Writing, post }
    }

    fn now_phase(&self, now: Instant) -> Phase {
        match self.phase {
            Phase::Sent(at) if now.duration_since(at) >= THANKS => Phase::Writing,
            _ => self.phase.clone(),
        }
    }

    fn editable(&mut self, now: Instant) -> bool {
        if self.now_phase(now) == Phase::Writing {
            self.phase = Phase::Writing;
        }
        matches!(self.phase, Phase::Writing | Phase::Failed(_))
    }

    fn send(&mut self, setup: Value) {
        let Some(post) = self.post.clone() else {
            self.phase = Phase::Failed(BUSY.into());
            return;
        };
        let mut body = json!({ "kind": "feedback", "version": update::VERSION, "message": self.draft.text.trim(), "setup": setup });
        if self.log {
            body["log"] = json!(logs());
        }
        if self.dump {
            if let Some((_, dump)) = crash::files() {
                body["dump"] = json!(snapshot(&dump));
            }
        }
        note!("feedback: sending {} characters, log {}, crash snapshot {}", self.draft.text.chars().count(), self.log, self.dump);
        self.phase = Phase::Sending;
        std::thread::spawn(move || {
            let letter = match report::upload(&body) {
                Ok(()) => ("done", json!({})),
                Err(message) => ("failed", json!({ "message": message })),
            };
            note!("feedback: {}", letter.0);
            post.send(Feedback::ID, letter.0, letter.1.to_string().into_bytes());
        });
    }

    fn compose(&self, now: Instant) -> Compose {
        let phase = self.now_phase(now);
        let mut checks = vec![Check { key: "log".into(), label: "Attach Marbles' log".into(), on: self.log }];
        if crash::pending() {
            checks.push(Check { key: "dump".into(), label: "Attach the crash from last time".into(), on: self.dump });
        }
        let (note, warn) = match (&phase, self.empty) {
            (Phase::Failed(reason), _) => (reason.clone(), true),
            (_, true) => (EMPTY.to_string(), true),
            _ => (ALSO.to_string(), false),
        };
        let (button, delivery) = match phase {
            Phase::Writing => ("Send", Delivery::Writing),
            Phase::Failed(_) => ("Try again", Delivery::Writing),
            Phase::Sending => ("Sending", Delivery::Sending),
            Phase::Sent(_) => ("Sent", Delivery::Sent),
        };
        Compose {
            key: FIELD.into(),
            draft: self.draft.clone(),
            hint: HINT.into(),
            checks,
            note,
            warn,
            button: button.into(),
            delivery,
            thanks: ("Feedback sent".into(), "Thank you. We read every message.".into()),
        }
    }
}

fn logs() -> String {
    let this = crate::data_path(crate::LOG_FILE).map(|path| tail(&path, THIS_LOG)).unwrap_or_default();
    let last = crate::data_path(crate::PREVIOUS_LOG_FILE).map(|path| tail(&path, LAST_LOG)).unwrap_or_default();
    if last.is_empty() {
        return this;
    }
    format!("{last}\n----- this session -----\n{this}")
}

impl Integration for Feedback {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Feedback"
    }

    fn summary(&self) -> &str {
        "Write to the Marbles team from the taskbar"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        reply.send("{}".into());
        let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        match path {
            "done" => {
                self.phase = Phase::Sent(now);
                self.draft = Draft::default();
                self.log = true;
                self.dump = false;
            }
            "failed" => self.phase = Phase::Failed(said["message"].as_str().unwrap_or(UNREACHABLE).to_string()),
            _ => {}
        }
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        Vec::new()
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        vec![Section::Compose(Box::new(self.compose(now)))]
    }

    fn idle(&self, now: Instant) -> Status {
        let face = Part::Glyph(Glyph::Icon(FACE.clone()), INK);
        let (tone, parts) = match self.now_phase(now) {
            Phase::Writing if self.draft.is_empty() => (Tone::Calm, vec![face, Part::Title("Feedback".into())]),
            Phase::Writing => (Tone::Calm, vec![face, Part::Title("Feedback".into()), Part::Detail("draft".into())]),
            Phase::Sending => (Tone::Calm, vec![face, Part::Title("Sending".into())]),
            Phase::Sent(_) => {
                (Tone::Success, vec![Part::Glyph(Glyph::Check, GREEN), Part::Title("Sent".into()), Part::Detail("thank you".into())])
            }
            Phase::Failed(_) => (Tone::Attention, vec![face, Part::Title("Not sent".into()), Part::Detail("try again".into())]),
        };
        Status::new(tone, parts)
    }

    fn open(&mut self, _: &str, _: Instant) -> crate::status::Action {
        crate::status::Action::None
    }

    fn press(&mut self, key: &str, _: Option<f32>, now: Instant) {
        if !self.editable(now) {
            return;
        }
        match key {
            "log" => self.log = !self.log,
            "dump" => self.dump = !self.dump,
            _ => {}
        }
    }

    fn typed(&mut self, key: &str, edit: Edit, now: Instant) {
        if key != FIELD {
            return;
        }
        if !self.editable(now) {
            return;
        }
        let before = self.draft.text.clone();
        self.draft.apply(edit, LIMIT);
        if self.draft.text != before {
            self.empty = false;
        }
    }

    fn submit(&mut self, key: &str, setup: Value, now: Instant) {
        if key != FIELD {
            return;
        }
        if !self.editable(now) {
            return;
        }
        if self.draft.is_empty() {
            self.empty = true;
            return;
        }
        self.empty = false;
        self.send(setup);
    }

    fn widget(&self) -> bool {
        true
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        let Phase::Sent(at) = self.phase else {
            return None;
        };
        Some(THANKS.saturating_sub(now.duration_since(at)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(feedback: &Feedback, now: Instant) -> String {
        feedback.idle(now).conform().summary()
    }

    fn compose(feedback: &Feedback, now: Instant) -> Compose {
        let Section::Compose(compose) = feedback.sections(now).remove(0) else {
            panic!("the feedback card is a text box");
        };
        *compose
    }

    fn written(text: &str) -> Feedback {
        let mut feedback = Feedback::new(None);
        feedback.typed(FIELD, Edit::Type(text.into()), Instant::now());
        feedback
    }

    #[test]
    fn the_card_is_an_empty_text_box_that_says_what_else_goes_with_it() {
        let now = Instant::now();
        let feedback = Feedback::new(None);
        assert_eq!(summary(&feedback, now), "Calm [Feedback]");
        let compose = compose(&feedback, now);
        assert_eq!(compose.draft, Draft::default());
        assert_eq!(compose.hint, HINT);
        assert_eq!(compose.checks[0], Check { key: "log".into(), label: "Attach Marbles' log".into(), on: true });
        assert!(compose.note.contains("setup"), "{}", compose.note);
        assert!(!compose.warn);
        assert_eq!((compose.button.as_str(), compose.delivery), ("Send", Delivery::Writing));
    }

    #[test]
    fn typing_fills_the_box_and_the_marble_says_there_is_a_draft() {
        let now = Instant::now();
        let feedback = written("The clock marble flickers");
        assert_eq!(compose(&feedback, now).draft.text, "The clock marble flickers");
        assert_eq!(summary(&feedback, now), "Calm [Feedback \u{b7} draft]");
    }

    #[test]
    fn the_box_holds_a_short_message_only() {
        let feedback = written(&"x".repeat(LIMIT + 40));
        assert_eq!(feedback.draft.text.chars().count(), LIMIT);
    }

    #[test]
    fn sending_nothing_asks_for_words_and_typing_clears_the_warning() {
        let now = Instant::now();
        let mut feedback = written("   ");
        feedback.submit(FIELD, json!({}), now);
        assert_eq!(feedback.phase, Phase::Writing);
        let warned = compose(&feedback, now);
        assert_eq!((warned.note.as_str(), warned.warn), (EMPTY, true));
        feedback.typed(FIELD, Edit::Type("ok".into()), now);
        assert!(!compose(&feedback, now).warn);
    }

    #[test]
    fn the_log_box_turns_off_and_on() {
        let now = Instant::now();
        let mut feedback = Feedback::new(None);
        feedback.press("log", None, now);
        assert!(!compose(&feedback, now).checks[0].on);
        feedback.press("log", None, now);
        assert!(compose(&feedback, now).checks[0].on);
    }

    #[test]
    fn without_an_inbox_it_says_why_it_cannot_send_and_keeps_the_words() {
        let now = Instant::now();
        let mut feedback = written("It froze");
        feedback.submit(FIELD, json!({}), now);
        assert_eq!(feedback.phase, Phase::Failed(BUSY.into()));
        let failed = compose(&feedback, now);
        assert_eq!((failed.note.as_str(), failed.warn, failed.button.as_str()), (BUSY, true, "Try again"));
        assert_eq!(failed.draft.text, "It froze");
        assert_eq!(summary(&feedback, now), "Attention [Not sent \u{b7} try again]");
    }

    #[test]
    fn while_sending_the_box_is_locked_and_the_marble_says_so() {
        let now = Instant::now();
        let mut feedback = written("It froze");
        feedback.phase = Phase::Sending;
        feedback.typed(FIELD, Edit::Back, now);
        feedback.press("log", None, now);
        assert_eq!(feedback.draft.text, "It froze");
        assert!(feedback.log);
        let sending = compose(&feedback, now);
        assert_eq!((sending.button.as_str(), sending.delivery), ("Sending", Delivery::Sending));
        assert_eq!(summary(&feedback, now), "Calm [Sending]");
    }

    #[test]
    fn a_sent_message_thanks_then_leaves_an_empty_box() {
        let now = Instant::now();
        let mut feedback = written("It froze");
        feedback.phase = Phase::Sending;
        feedback.press("log", None, now);
        let (reply, _) = crate::inbox::capture();
        feedback.receive("done", b"{}", reply, now);
        assert_eq!(summary(&feedback, now), "Success [Sent \u{b7} thank you]");
        assert_eq!(compose(&feedback, now).delivery, Delivery::Sent);
        assert_eq!(feedback.wake(now), Some(THANKS));
        let later = now + THANKS;
        assert_eq!(summary(&feedback, later), "Calm [Feedback]");
        let fresh = compose(&feedback, later);
        assert_eq!((fresh.draft.text.as_str(), fresh.delivery, fresh.checks[0].on), ("", Delivery::Writing, true));
    }

    #[test]
    fn a_failed_upload_shows_the_server_s_reason() {
        let now = Instant::now();
        let mut feedback = written("It froze");
        feedback.phase = Phase::Sending;
        let (reply, _) = crate::inbox::capture();
        feedback.receive("failed", br#"{"message":"This PC is no longer signed in to Marbles. Sign in again."}"#, reply, now);
        assert_eq!(compose(&feedback, now).note, "This PC is no longer signed in to Marbles. Sign in again.");
        assert_eq!(feedback.draft.text, "It froze");
    }
}
