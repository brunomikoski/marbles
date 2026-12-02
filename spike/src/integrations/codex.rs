use crate::clock;
use crate::draw::Rgba;
use crate::icon::{Icon, Rule};
use crate::inbox::Reply;
use crate::process;
use crate::status::{Action, Glyph, Integration, Item, Meter, Part, Section, Status, Tone};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

static LOGO: LazyLock<Arc<Icon>> = LazyLock::new(|| Icon::built(include_str!("../../assets/icons/codex.path"), Rule::EvenOdd));
const LIT: Duration = Duration::from_secs(8);
const KEPT: Duration = Duration::from_secs(1800);
const COLOR: Rgba = Rgba(0.75, 0.75, 0.75, 1.0);

#[derive(Default)]
struct Session {
    name: String,
    desktop: bool,
    active: bool,
    finished: Option<Instant>,
}

#[derive(Default)]
pub struct Codex {
    sessions: BTreeMap<String, Session>,
    primary: Option<Window>,
    secondary: Option<Window>,
    limits_at: String,
}

#[derive(Clone, Copy)]
struct Window {
    used: f32,
    resets: u64,
    minutes: u64,
}

fn window(v: &Value) -> Option<Window> {
    let used = v["used_percent"].as_f64()?;
    if !used.is_finite() {
        return None;
    }
    Some(Window {
        used: used.clamp(0.0, 100.0) as f32,
        resets: v["resets_at"].as_u64()?,
        minutes: v["window_minutes"].as_u64()?,
    })
}

fn pack(w: Option<Window>) -> Value {
    w.map(|w| json!({"used_percent": w.used, "resets_at": w.resets, "window_minutes": w.minutes}))
        .unwrap_or(Value::Null)
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

impl Integration for Codex {
    fn id(&self) -> &str {
        "codex"
    }
    fn title(&self) -> &str {
        "Codex"
    }
    fn summary(&self) -> &str {
        "Local Codex chat activity"
    }
    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant) {
        if path == "event" {
            if let Ok(event) = serde_json::from_slice::<Value>(body) {
                if event["event"] == "limits" {
                    let stamp = event["timestamp"].as_str().unwrap_or("");
                    if !stamp.is_empty()
                        && stamp >= self.limits_at.as_str()
                        && event["limits"]["limit_id"] == "codex"
                    {
                        self.primary = window(&event["limits"]["primary"]);
                        self.secondary = window(&event["limits"]["secondary"]);
                        self.limits_at = stamp.to_string();
                    }
                }
                if let Some(id) = event["id"].as_str().filter(|s| !s.is_empty()) {
                    let kind = event["event"].as_str().unwrap_or("");
                    if matches!(kind, "task_started" | "task_complete" | "turn_aborted") {
                        let session = self.sessions.entry(id.to_string()).or_default();
                        if let Some(cwd) = event["cwd"].as_str() {
                            let name = cwd
                                .trim_end_matches(['/', '\\'])
                                .rsplit(['/', '\\'])
                                .next()
                                .unwrap_or("");
                            if !name.is_empty() {
                                session.name = name.to_string();
                            }
                        }
                        session.desktop = event["desktop"].as_bool() == Some(true);
                        session.active = kind == "task_started";
                        session.finished = (kind == "task_complete").then_some(now);
                    }
                }
            }
        }
        reply.send("ok".into());
    }
    fn items(&self, now: Instant) -> Vec<Item> {
        self.sessions
            .iter()
            .filter_map(|(id, session)| {
                let (tone, detail, glyph) = if session.active {
                    (Tone::Calm, "working", Glyph::Icon(LOGO.clone()))
                } else {
                    let at = session
                        .finished
                        .filter(|at| now.saturating_duration_since(*at) < KEPT)?;
                    (
                        if now.saturating_duration_since(at) < LIT {
                            Tone::Success
                        } else {
                            Tone::Calm
                        },
                        "done",
                        Glyph::Check,
                    )
                };
                let name = if session.name.is_empty() {
                    "Codex"
                } else {
                    &session.name
                };
                Some(Item {
                    key: id.clone(),
                    status: Status::new(
                        tone,
                        vec![
                            Part::Glyph(glyph, COLOR),
                            Part::Title(name.into()),
                            Part::Detail(detail.into()),
                        ],
                    ),
                    busy: session.active,
                    source: if session.desktop { "App" } else { "CLI" },
                    name: name.into(),
                    activity: None,
                    ask: None,
                })
            })
            .collect()
    }
    fn idle(&self, _: Instant) -> Status {
        if let Some(w) = self.primary.filter(|w| w.resets > clock::epoch()) {
            return Status::new(
                Tone::Calm,
                vec![
                    Part::Glyph(Glyph::Icon(LOGO.clone()), COLOR),
                    Part::Detail(window_label(w.minutes)),
                    Part::Title(format!("{:.0}%", w.used)),
                    Part::Usage(w.used / 100.0),
                ],
            );
        }
        Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Icon(LOGO.clone()), COLOR)])
    }
    fn sections(&self, now: Instant) -> Vec<Section> {
        let mut sections = vec![Section::Rows(self.items(now))];
        let meters: Vec<Meter> = [self.primary, self.secondary]
            .into_iter()
            .flatten()
            .filter(|w| w.resets > clock::epoch())
            .map(|w| Meter {
                label: window_label(w.minutes),
                used: w.used / 100.0,
                value: format!("{:.0}%", w.used),
                note: format!("resets {}", clock::local_time(w.resets)),
            })
            .collect();
        if !meters.is_empty() {
            sections.push(Section::Meters(meters));
        }
        sections
    }
    fn apps(&self) -> Vec<&str> {
        vec!["codex.exe"]
    }
    fn open(&mut self, key: &str, _: Instant) -> Action {
        if let Some(session) = self.sessions.get_mut(key) {
            session.finished = None;
            if session.desktop && valid_id(key) {
                return Action::Open(format!("codex://threads/{key}"));
            }
        }
        process::window_pid("codex.exe")
            .map(Action::Focus)
            .unwrap_or(Action::None)
    }
    fn seen(&mut self, key: &str, _: Instant) {
        let Some(session) = self.sessions.get_mut(key) else {
            return;
        };
        session.finished = None;
    }
    fn wake(&self, now: Instant) -> Option<Duration> {
        let session = self
            .sessions
            .values()
            .filter_map(|s| s.finished)
            .flat_map(|at| [at + LIT, at + KEPT])
            .filter_map(|at| at.checked_duration_since(now))
            .min();
        let limits = [self.primary, self.secondary]
            .into_iter()
            .flatten()
            .filter_map(|w| w.resets.checked_sub(clock::epoch()))
            .filter(|s| *s > 0)
            .map(Duration::from_secs)
            .min();
        session.into_iter().chain(limits).min()
    }
    fn save(&self, _: Instant) -> Value {
        json!({"primary":pack(self.primary), "secondary":pack(self.secondary), "limits_at":self.limits_at})
    }
    fn restore(&mut self, state: &Value, _: Instant) {
        self.primary = window(&state["primary"]).filter(|w| w.resets > clock::epoch());
        self.secondary = window(&state["secondary"]).filter(|w| w.resets > clock::epoch());
        self.limits_at = state["limits_at"].as_str().unwrap_or("").to_string();
    }
}

fn window_label(minutes: u64) -> String {
    match minutes {
        300 => "5-hour".into(),
        10080 => "Weekly".into(),
        n if n > 0 && n % 1440 == 0 => format!("{}-day", n / 1440),
        n if n > 0 && n % 60 == 0 => format!("{}-hour", n / 60),
        n => format!("{n}-minute"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn event(c: &mut Codex, kind: &str, now: Instant) {
        let (reply, _) = crate::inbox::reply();
        c.receive(
            "event",
            json!({"id":"one", "cwd":"D:/work/project", "desktop":true, "event":kind})
                .to_string()
                .as_bytes(),
            reply,
            now,
        );
    }
    #[test]
    fn tracks_turns_and_expires_finished_sessions() {
        let now = Instant::now();
        let mut c = Codex::default();
        event(&mut c, "task_started", now);
        assert!(c.items(now)[0].busy);
        assert_eq!(c.items(now)[0].name, "project");
        event(&mut c, "task_complete", now);
        assert_eq!(c.items(now)[0].status.tone, Tone::Success);
        assert_eq!(c.items(now + LIT)[0].status.tone, Tone::Calm);
        assert!(c.items(now + KEPT).is_empty());
        event(&mut c, "task_started", now + KEPT);
        event(&mut c, "turn_aborted", now + KEPT);
        assert!(c.items(now + KEPT).is_empty());
    }

    #[test]
    fn a_finished_turn_leaves_once_the_card_has_shown_it() {
        let now = Instant::now();
        let mut c = Codex::default();
        event(&mut c, "task_started", now);
        c.seen("one", now);
        assert!(c.items(now)[0].busy, "seeing a working turn leaves it working");
        event(&mut c, "task_complete", now);
        c.seen("one", now);
        assert!(c.items(now).is_empty());
    }

    #[test]
    fn limits_are_ordered_saved_and_expire() {
        let now = Instant::now();
        let mut codex = Codex::default();
        let resets = clock::epoch() + 3600;
        let send = |codex: &mut Codex, timestamp, used| {
            let (reply, _) = crate::inbox::reply();
            let data = json!({"event":"limits", "timestamp":timestamp, "limits":{"limit_id":"codex", "primary":{"used_percent":used, "window_minutes":300, "resets_at":resets}}});
            codex.receive("event", data.to_string().as_bytes(), reply, now);
        };
        send(&mut codex, "2026-12-02T12:00:00Z", 42);
        send(&mut codex, "2026-12-02T11:00:00Z", 9);
        assert_eq!(codex.primary.unwrap().used, 42.0);
        let mut restored = Codex::default();
        restored.restore(&codex.save(now), now);
        assert_eq!(restored.primary.unwrap().used, 42.0);
        assert!(matches!(&restored.sections(now)[1], Section::Meters(m) if m[0].value == "42%"));
        let expired = json!({"primary":{"used_percent":30,"window_minutes":300,"resets_at":1}});
        restored.restore(&expired, now);
        assert!(restored.primary.is_none());
    }

    #[test]
    fn opens_desktop_chat_only_for_valid_identifiers() {
        let now = Instant::now();
        let mut c = Codex::default();
        let id = "01a2371f-79a6-7f50-9a95-525f10d5df6a";
        let (reply, _) = crate::inbox::reply();
        c.receive(
            "event",
            json!({"id":id,"desktop":true,"event":"task_started"})
                .to_string()
                .as_bytes(),
            reply,
            now,
        );
        assert_eq!(
            c.open(id, now),
            Action::Open(format!("codex://threads/{id}"))
        );
        assert!(!valid_id("../bad?x"));
    }
}
