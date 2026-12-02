use std::time::{Duration, Instant};

use serde_json::Value;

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

impl Tone {
    pub fn rank(self, busy: bool) -> u8 {
        match self {
            Tone::Attention => 0,
            Tone::Alert => 1,
            Tone::Success => 2,
            Tone::Calm if busy => 3,
            Tone::Calm => 4,
        }
    }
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
    #[allow(dead_code)]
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
    pub code: Option<String>,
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
        self.status.tone.rank(self.busy)
    }
}

pub fn lead(ranks: &[Option<u8>], picked: usize) -> usize {
    let mut best = picked;
    let mut top = ranks.get(picked).copied().flatten().unwrap_or(u8::MAX);
    for (index, rank) in ranks.iter().enumerate() {
        let Some(rank) = *rank else {
            continue;
        };
        if rank < top {
            best = index;
            top = rank;
        }
    }
    best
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
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn receive(&mut self, path: &str, body: &[u8], reply: Reply, now: Instant);
    fn items(&self, now: Instant) -> Vec<Item>;
    fn idle(&self, now: Instant) -> Status;
    fn header(&self, _: Instant) -> Vec<Part> {
        Vec::new()
    }
    fn open(&mut self, key: &str, now: Instant) -> Action;
    fn answer(&mut self, _: &str, _: usize, _: Instant) {}
    fn wake(&self, now: Instant) -> Option<Duration>;
    fn gone(&self, _: Instant) -> bool {
        false
    }
    fn save(&self, _: Instant) -> Value {
        Value::Null
    }
    fn restore(&mut self, _: &Value, _: Instant) {}
}

fn clip(text: &str) -> String {
    if text.chars().count() <= TEXT_LIMIT {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(TEXT_LIMIT - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conform_clips_texts() {
        let status = Status::new(Tone::Calm, vec![Part::Title("Magic Taskbar widget system".into())]).conform();
        assert_eq!(status.parts, [Part::Title("Magic Taskbar wid\u{2026}".into())]);
    }

    #[test]
    fn conform_keeps_the_beacon_for_attention_only() {
        let calm = Status::new(Tone::Calm, vec![Part::Title("a".into()), Part::Beacon]).conform();
        assert_eq!(calm.parts, [Part::Title("a".into())]);
        let attention = Status::new(Tone::Attention, vec![Part::Title("a".into()), Part::Beacon]).conform();
        assert_eq!(attention.parts.len(), 2);
    }

    #[test]
    fn conform_keeps_two_texts_and_four_parts() {
        let parts = vec![
            Part::Usage(0.5),
            Part::Title("a".into()),
            Part::Detail("b".into()),
            Part::Detail("c".into()),
            Part::Count(2),
            Part::Count(3),
        ];
        let status = Status::new(Tone::Calm, parts).conform();
        assert_eq!(status.parts, [Part::Usage(0.5), Part::Title("a".into()), Part::Detail("b".into()), Part::Count(2)]);
    }

    #[test]
    fn lead_keeps_the_picked_source_on_a_tie() {
        assert_eq!(lead(&[Some(4), Some(4)], 0), 0);
        assert_eq!(lead(&[Some(3), Some(3)], 1), 1);
    }

    #[test]
    fn lead_moves_to_a_more_urgent_source() {
        assert_eq!(lead(&[Some(4), Some(3), Some(3)], 0), 1);
        assert_eq!(lead(&[Some(3), Some(4), Some(0)], 1), 2);
    }

    #[test]
    fn lead_skips_sources_with_nothing_live() {
        assert_eq!(lead(&[Some(4), None, None], 0), 0);
    }
}
