use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;
use crate::status::{Action, Glyph, Integration, Item, Part, Status, Tone};

const ORANGE: Rgba = Rgba(0.851, 0.467, 0.341, 1.0);
const GREEN: Rgba = Rgba(0.196, 0.843, 0.294, 1.0);
const LIT: Duration = Duration::from_secs(8);
const STEPS: usize = 4;

pub struct Demo {
    step: usize,
    finished: Option<Instant>,
}

impl Demo {
    pub fn new() -> Self {
        Self { step: 0, finished: None }
    }
}

impl Integration for Demo {
    fn id(&self) -> &'static str {
        "demo"
    }

    fn title(&self) -> &'static str {
        "Demo states"
    }

    fn summary(&self) -> &str {
        "Cycle through idle, attention, done and alert"
    }

    fn receive(&mut self, _: &str, _: &[u8], _: Reply, _: Instant) {}

    fn items(&self, now: Instant) -> Vec<Item> {
        vec![Item { key: "demo".into(), status: self.status(now), busy: false, source: "", name: String::new(), activity: None, ask: None }]
    }

    fn idle(&self, now: Instant) -> Status {
        self.status(now)
    }

    fn open(&mut self, _: &str, now: Instant) -> Action {
        self.step = (self.step + 1) % STEPS;
        if self.step == 2 {
            self.finished = Some(now);
        }
        Action::None
    }

    fn wake(&self, now: Instant) -> Option<Duration> {
        if self.step != 2 {
            return None;
        }
        self.finished.and_then(|at| (at + LIT).checked_duration_since(now))
    }
}

impl Demo {
    fn status(&self, now: Instant) -> Status {
        match self.step {
            1 => Status::new(
                Tone::Attention,
                vec![Part::Glyph(Glyph::Spark, ORANGE), Part::Title("Needs you".into()), Part::Beacon],
            ),
            2 => {
                let lit = self.finished.is_some_and(|at| now < at + LIT);
                let tone = if lit { Tone::Success } else { Tone::Calm };
                Status::new(
                    tone,
                    vec![
                        Part::Glyph(Glyph::Check, GREEN),
                        Part::Title("superlativos".into()),
                        Part::Detail("done in 4m 12s".into()),
                    ],
                )
            }
            3 => Status::new(
                Tone::Alert,
                vec![Part::Usage(1.0), Part::Title("Limit reached".into()), Part::Detail("resets 14:15".into())],
            ),
            _ => Status::new(
                Tone::Calm,
                vec![
                    Part::Glyph(Glyph::Spark, ORANGE),
                    Part::Detail("5h".into()),
                    Part::Title("62%".into()),
                    Part::Usage(0.62),
                ],
            ),
        }
    }
}
