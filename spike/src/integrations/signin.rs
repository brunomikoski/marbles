use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::account;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::{Post, Reply};
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tone};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const PERSON: &str = "M12 11.5a4.25 4.25 0 1 0 0-8.5 4.25 4.25 0 0 0 0 8.5ZM12 13.25c-4.2 0-7.75 2.15-7.75 4.9V20a1 1 0 0 0 1 1h13.5a1 1 0 0 0 1-1v-1.85c0-2.75-3.55-4.9-7.75-4.9Z";
static FACE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(PERSON, Rule::NonZero));

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Out(Option<String>),
    Browser,
    Checking,
    Refused { email: String, message: String },
    Failed(String),
    In(String),
}

pub struct SignIn {
    phase: Phase,
    post: Option<Post>,
    cancel: Option<Arc<AtomicBool>>,
}

impl SignIn {
    pub const ID: &'static str = account::ROUTE;

    pub fn new(post: Option<Post>, said: Option<String>, stale: bool) -> Self {
        let mut signin = Self { phase: Phase::Out(said), post, cancel: None };
        if stale {
            signin.recheck();
        }
        signin
    }

    fn start(&mut self) {
        let Some(post) = self.post.clone() else {
            self.phase = Phase::Failed("Marbles is already running. Quit the other copy, then try again.".into());
            return;
        };
        self.stop();
        self.cancel = Some(account::sign_in(post));
        self.phase = Phase::Browser;
    }

    fn recheck(&mut self) {
        let Some(post) = self.post.clone() else {
            return;
        };
        account::renew(post);
        self.phase = Phase::Checking;
    }

    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn glyph(&self) -> Part {
        match self.phase {
            Phase::In(_) => Part::Glyph(Glyph::Check, GREEN),
            _ => Part::Glyph(Glyph::Icon(FACE.clone()), INK),
        }
    }

    fn row(&self, key: &str, title: &str, detail: &str, how: Option<&str>, busy: bool) -> Item {
        let mut parts = vec![self.glyph(), Part::Title(title.into())];
        if !detail.is_empty() {
            parts.push(Part::Detail(detail.into()));
        }
        Item {
            key: key.into(),
            status: Status::new(Tone::Calm, parts),
            busy,
            source: "",
            name: title.into(),
            activity: how.map(str::to_string),
            ask: None,
        }
    }
}

impl Integration for SignIn {
    fn id(&self) -> &str {
        Self::ID
    }

    fn title(&self) -> &str {
        "Sign in"
    }

    fn summary(&self) -> &str {
        "Sign in with Google to start Marbles"
    }

    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, _: Instant) {
        reply.send("{}".into());
        let said: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let text = |key: &str| said[key].as_str().unwrap_or("").to_string();
        self.cancel = None;
        self.phase = match path {
            "in" => Phase::In(text("email")),
            "renewed" => Phase::In(text("email")),
            "refused" => Phase::Refused { email: text("email"), message: text("message") },
            "failed" => Phase::Failed(text("message")),
            "removed" => Phase::Out(Some(text("message"))),
            "unreachable" => Phase::Failed("Marbles couldn't reach its server to check your sign-in.".into()),
            _ => Phase::Out(None),
        };
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        let why = "Marbles shows your calendar, your music and the AI tools you use. It reads your Google calendars and never changes them.";
        match &self.phase {
            Phase::Out(None) => vec![self.row("google", "Sign in to Marbles", "with Google", Some(why), false)],
            Phase::Out(Some(said)) => vec![self.row("google", "Sign in to Marbles", "with Google", Some(said), false)],
            Phase::Browser => vec![
                self.row("browser", "Finish in browser", "waiting for Google", Some("Pick your account and allow Marbles to read your calendars."), true),
                self.row("cancel", "Cancel", "", None, false),
            ],
            Phase::Checking => vec![self.row("google", "Checking sign-in", "", None, true)],
            Phase::Refused { message, .. } => vec![self.row("google", "Switch account", "not invited yet", Some(message), false)],
            Phase::Failed(message) => vec![self.row("google", "Try again", "", Some(message), false)],
            Phase::In(email) => vec![self.row("in", "Signed in", "", Some(&format!("{email}. Your marbles are on their way.")), false)],
        }
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        vec![Section::Rows(self.items(now))]
    }

    fn idle(&self, _: Instant) -> Status {
        let (tone, title, detail) = match &self.phase {
            Phase::Out(_) => (Tone::Calm, "Sign in to Marbles".to_string(), String::new()),
            Phase::Browser => (Tone::Calm, "Finish in browser".to_string(), String::new()),
            Phase::Checking => (Tone::Calm, "Checking sign-in".to_string(), String::new()),
            Phase::Refused { .. } => (Tone::Attention, "Not invited yet".to_string(), String::new()),
            Phase::Failed(_) => (Tone::Attention, "Sign-in failed".to_string(), "try again".to_string()),
            Phase::In(email) => (Tone::Calm, "Signed in".to_string(), email.clone()),
        };
        let mut parts = vec![self.glyph(), Part::Title(title)];
        if !detail.is_empty() {
            parts.push(Part::Detail(detail));
        }
        Status::new(tone, parts)
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        match key {
            "google" => self.start(),
            "cancel" => {
                self.stop();
                self.phase = Phase::Out(None);
            }
            _ => {}
        }
        Action::None
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(signin: &mut SignIn, path: &str, body: &str) {
        let (reply, _) = crate::inbox::capture();
        signin.receive(path, body.as_bytes(), reply, Instant::now());
    }

    #[test]
    fn signed_out_the_marble_says_what_to_do() {
        let signin = SignIn::new(None, None, false);
        assert_eq!(signin.idle(Instant::now()).conform().summary(), "Calm [Sign in to Marbles]");
        let rows = signin.items(Instant::now());
        assert_eq!(rows[0].key, "google");
        assert_eq!(rows[0].name, "Sign in to Marbles");
        assert_eq!(rows[0].status.clone().conform().summary(), "Calm [Sign in to Marbles \u{b7} with Google]");
    }

    #[test]
    fn an_uninvited_email_is_told_in_plain_words() {
        let mut signin = SignIn::new(None, None, false);
        said(&mut signin, "refused", r#"{"email":"x@gmail.com","message":"Marbles is invite-only for now. x@gmail.com isn't on the list yet."}"#);
        assert_eq!(signin.idle(Instant::now()).conform().summary(), "Attention [Not invited yet]");
        let rows = signin.items(Instant::now());
        assert_eq!(rows[0].activity.as_deref(), Some("Marbles is invite-only for now. x@gmail.com isn't on the list yet."));
    }

    #[test]
    fn without_an_inbox_sign_in_explains_why_it_cannot_start() {
        let mut signin = SignIn::new(None, None, false);
        signin.open("google", Instant::now());
        assert!(matches!(signin.phase, Phase::Failed(_)));
    }

    #[test]
    fn a_removed_pc_says_why_it_was_signed_out() {
        let mut signin = SignIn::new(None, None, false);
        said(&mut signin, "removed", r#"{"message":"This PC is no longer signed in to Marbles. Sign in again."}"#);
        let rows = signin.items(Instant::now());
        assert_eq!(rows[0].activity.as_deref(), Some("This PC is no longer signed in to Marbles. Sign in again."));
    }
}
