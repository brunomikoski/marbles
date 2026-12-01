use std::time::{Duration, Instant};

use crate::draw::Rgba;
use crate::inbox::Reply;

pub const TEXT_LIMIT: usize = 18;
const MAX_PARTS: usize = 4;
const MAX_TEXTS: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Calm,
    Attention,
    Success,
    Alert,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Spark,
    Check,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Part {
    Glyph(Glyph, Rgba),
    Usage(f32),
    Progress(f32),
    Title(String),
    Detail(String),
    Beacon,
    Count(usize),
}

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    None,
    Open(String),
    Focus(u32),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub text: String,
    pub options: Vec<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub key: String,
    pub status: Status,
    pub busy: bool,
    pub source: &'static str,
    pub name: String,
    pub activity: Option<String>,
    pub ask: Option<Ask>,
}

impl Item {
    pub fn rank(&self) -> u8 {
        match self.status.tone {
            Tone::Attention => 0,
            Tone::Alert => 1,
            Tone::Success => 2,
            Tone::Calm if self.busy => 3,
            Tone::Calm => 4,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub tone: Tone,
    pub parts: Vec<Part>,
}

impl Status {
    pub fn new(tone: Tone, parts: Vec<Part>) -> Self {
        Self { tone, parts }
    }

    pub fn alerts(&self) -> bool {
        self.tone != Tone::Calm
    }

    pub fn conform(mut self) -> Self {
        let tone = self.tone;
        let mut index = 0;
        let mut texts = 0;
        self.parts.retain(|part| {
            let keep = match part {
                Part::Glyph(..) => index == 0,
                Part::Beacon => tone == Tone::Attention,
                Part::Title(_) | Part::Detail(_) => {
                    texts += 1;
                    texts <= MAX_TEXTS
                }
                Part::Usage(_) | Part::Progress(_) | Part::Count(_) => true,
            };
            index += 1;
            keep
        });
        self.parts.truncate(MAX_PARTS);
        for part in &mut self.parts {
            if let Part::Title(text) | Part::Detail(text) = part {
                *text = clip(text);
            }
        }
        self
    }

    pub fn summary(&self) -> String {
        let texts: Vec<&str> = self
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Title(text) | Part::Detail(text) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        format!("{:?} [{}]", self.tone, texts.join(" · "))
    }
}

pub trait Integration {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant);
    fn items(&self, now: Instant) -> Vec<Item>;
    fn idle(&self, now: Instant) -> Status;
    fn header(&self, _: Instant) -> Vec<Part> {
        Vec::new()
    }
    fn open(&mut self, key: &str, now: Instant) -> Action;
    fn answer(&mut self, _: &str, _: usize, _: Instant) {}
    fn wake(&self, now: Instant) -> Option<Duration>;
}

fn clip(text: &str) -> String {
    if text.chars().count() <= TEXT_LIMIT {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(TEXT_LIMIT - 1).collect();
    cut.push('…');
    cut
}
