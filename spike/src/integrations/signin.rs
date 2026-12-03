use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::account::{self, Way};
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::{Post, Reply};
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tone};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const PERSON: &str = "M12 11.5a4.25 4.25 0 1 0 0-8.5 4.25 4.25 0 0 0 0 8.5ZM12 13.25c-4.2 0-7.75 2.15-7.75 4.9V20a1 1 0 0 0 1 1h13.5a1 1 0 0 0 1-1v-1.85c0-2.75-3.55-4.9-7.75-4.9Z";
static FACE: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(PERSON, Rule::NonZero));
const EMAIL: &str = "email";
const GOOGLE: &str = "google";
const EMAIL_HOW: &str = "Use the password you set from your invite.";
const GOOGLE_HOW: &str = "Also shows your Google calendars, read-only.";

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Out(Option<String>),
    Browser(Way),
    Checking,
    Refused { email: String, message: String },
    Failed(String),
    In(String),
}

pub struct SignIn {
    phase: Phase,
    way: Way,
    post: Option<Post>,
    cancel: Option<Arc<AtomicBool>>,
}

impl SignIn {
    pub const ID: &'static str = account::ROUTE;

    pub fn new(post: Option<Post>, said: Option<String>, stale: bool) -> Self {
        let mut signin = Self { phase: Phase::Out(said), way: Way::Email, post, cancel: None };
        if stale {
            signin.recheck();
        }
        signin
    }

    fn start(&mut self, way: Way) {
        self.way = way;
        let Some(post) = self.post.clone() else {
            self.phase = Phase::Failed("Marbles is already running. Quit the other copy, then try again.".into());
            return;
        };
        self.stop();
        self.cancel = Some(account::sign_in(post, way));
        self.phase = Phase::Browser(way);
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

    fn ways(&self, note: Option<&str>) -> Vec<Item> {
        let mut email = self.row(EMAIL, "Sign in", "with email", Some(EMAIL_HOW), false);
        let mut google = self.row(GOOGLE, "Sign in", "with Google", Some(GOOGLE_HOW), false);
        let Some(note) = note else {
            return vec![email, google];
        };
        match self.way {
            Way::Email => email.activity = Some(note.into()),
            Way::Google => google.activity = Some(note.into()),
        }
        vec![email, google]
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
        "Sign in with your email or with Google to start Marbles"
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
        match &self.phase {
            Phase::Out(said) => self.ways(said.as_deref()),
            Phase::Browser(Way::Email) => vec![
                self.row(
                    "browser",
                    "Finish in browser",
                    "waiting for you",
                    Some("Type your email and password on the page that opened."),
                    true,
                ),
                self.row("cancel", "Cancel", "", None, false),
            ],
            Phase::Browser(Way::Google) => vec![
                self.row(
                    "browser",
                    "Finish in browser",
                    "waiting for Google",
                    Some("Pick your account and allow Marbles to read your calendars."),
                    true,
                ),
                self.row("cancel", "Cancel", "", None, false),
            ],
            Phase::Checking => vec![self.row(GOOGLE, "Checking sign-in", "", None, true)],
            Phase::Refused { message, .. } => vec![
                self.row(EMAIL, "Sign in", "with email", Some(EMAIL_HOW), false),
                self.row(GOOGLE, "Switch account", "not invited yet", Some(message), false),
            ],
            Phase::Failed(message) => self.ways(Some(message)),
            Phase::In(email) => vec![self.row("in", "Signed in", "", Some(&format!("{email}. Your marbles are on their way.")), false)],
        }
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        vec![Section::Rows(self.items(now))]
    }

    fn idle(&self, _: Instant) -> Status {
        let (tone, title, detail) = match &self.phase {
            Phase::Out(_) => (Tone::Calm, "Sign in to Marbles".to_string(), String::new()),
            Phase::Browser(_) => (Tone::Calm, "Finish in browser".to_string(), String::new()),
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
            EMAIL => self.start(Way::Email),
            GOOGLE => self.start(Way::Google),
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

    fn widget(&self) -> bool {
        true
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
    fn signed_out_the_marble_offers_email_and_google() {
        let signin = SignIn::new(None, None, false);
        assert_eq!(signin.idle(Instant::now()).conform().summary(), "Calm [Sign in to Marbles]");
        let rows = signin.items(Instant::now());
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["email", "google"]);
        assert_eq!(rows[0].status.clone().conform().summary(), "Calm [Sign in \u{b7} with email]");
        assert_eq!(rows[1].status.clone().conform().summary(), "Calm [Sign in \u{b7} with Google]");
        assert_eq!(rows[0].activity.as_deref(), Some(EMAIL_HOW));
    }

    #[test]
    fn a_failure_shows_on_the_way_that_failed() {
        let mut signin = SignIn::new(None, None, false);
        signin.way = Way::Google;
        said(&mut signin, "failed", r#"{"message":"Google did not accept the sign-in. Try again."}"#);
        let rows = signin.items(Instant::now());
        assert_eq!(rows[0].activity.as_deref(), Some(EMAIL_HOW));
        assert_eq!(rows[1].activity.as_deref(), Some("Google did not accept the sign-in. Try again."));
        assert_eq!(signin.idle(Instant::now()).conform().summary(), "Attention [Sign-in failed \u{b7} try again]");
    }

    #[test]
    fn an_uninvited_email_is_told_in_plain_words() {
        let mut signin = SignIn::new(None, None, false);
        said(
            &mut signin,
            "refused",
            r#"{"email":"x@gmail.com","message":"Marbles is invite-only for now. x@gmail.com isn't on the list yet."}"#,
        );
        assert_eq!(signin.idle(Instant::now()).conform().summary(), "Attention [Not invited yet]");
        let rows = signin.items(Instant::now());
        assert_eq!(rows[1].activity.as_deref(), Some("Marbles is invite-only for now. x@gmail.com isn't on the list yet."));
        assert_eq!(rows[0].key, "email", "email sign-in stays one click away");
    }

    #[test]
    fn without_an_inbox_sign_in_explains_why_it_cannot_start() {
        let mut signin = SignIn::new(None, None, false);
        signin.open("email", Instant::now());
        assert!(matches!(signin.phase, Phase::Failed(_)));
        assert_eq!(signin.way, Way::Email);
        signin.open("google", Instant::now());
        assert_eq!(signin.way, Way::Google);
    }

    #[test]
    fn a_removed_pc_says_why_it_was_signed_out() {
        let mut signin = SignIn::new(None, None, false);
        said(&mut signin, "removed", r#"{"message":"This PC is no longer signed in to Marbles. Sign in again."}"#);
        let rows = signin.items(Instant::now());
        assert_eq!(rows[0].activity.as_deref(), Some("This PC is no longer signed in to Marbles. Sign in again."));
    }
}
