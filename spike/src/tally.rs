use std::time::{Duration, Instant};

use crate::status::{Part, Status};

pub const COUNT: Duration = Duration::from_millis(700);
const STEPS: f64 = 20.0;
const LONGEST: usize = 15;

#[derive(Clone, PartialEq, Debug)]
enum Piece {
    Words(String),
    Number(String),
}

pub struct Tally {
    from: Status,
    to: Status,
}

impl Tally {
    pub fn between(from: &Status, to: &Status) -> Option<Tally> {
        if from == to {
            return None;
        }
        if from.tone != to.tone {
            return None;
        }
        if from.old != to.old {
            return None;
        }
        if from.owners != to.owners {
            return None;
        }
        if from.parts.len() != to.parts.len() {
            return None;
        }
        if !from.parts.iter().zip(&to.parts).all(|(a, b)| alike(a, b)) {
            return None;
        }
        Some(Tally { from: from.clone(), to: to.clone() })
    }

    pub fn at(&self, progress: f32) -> Status {
        let level = level(progress);
        if level >= 1.0 {
            return self.to.clone();
        }
        let mut status = self.to.clone();
        for (part, from) in status.parts.iter_mut().zip(&self.from.parts) {
            *part = step(from, part, level);
        }
        status
    }
}

pub struct Digits {
    from: String,
    to: String,
}

impl Digits {
    pub fn between(from: &str, to: &str) -> Option<Digits> {
        if from == to {
            return None;
        }
        if !same_shape(from, to) {
            return None;
        }
        Some(Digits { from: from.to_string(), to: to.to_string() })
    }

    pub fn at(&self, progress: f32) -> String {
        let level = level(progress);
        if level >= 1.0 {
            return self.to.clone();
        }
        blend(&self.from, &self.to, level)
    }
}

pub fn progress(start: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(start).as_secs_f32() / COUNT.as_secs_f32()
}

fn level(progress: f32) -> f64 {
    let eased = 1.0 - (1.0 - f64::from(progress.clamp(0.0, 1.0))).powi(3);
    (eased * STEPS).round() / STEPS
}

fn alike(a: &Part, b: &Part) -> bool {
    match (a, b) {
        (Part::Title(a), Part::Title(b)) | (Part::Detail(a), Part::Detail(b)) => same_shape(a, b),
        (Part::Usage(_), Part::Usage(_)) | (Part::Progress(_), Part::Progress(_)) => true,
        _ => a == b,
    }
}

fn same_shape(a: &str, b: &str) -> bool {
    let (a, b) = (pieces(a), pieces(b));
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(&b).all(|pair| match pair {
        (Piece::Number(a), Piece::Number(b)) => shape(a) == shape(b),
        (a, b) => a == b,
    })
}

fn step(from: &Part, to: &Part, level: f64) -> Part {
    match (from, to) {
        (Part::Title(a), Part::Title(b)) => Part::Title(blend(a, b, level)),
        (Part::Detail(a), Part::Detail(b)) => Part::Detail(blend(a, b, level)),
        (Part::Usage(a), Part::Usage(b)) => Part::Usage(mix(*a, *b, level)),
        (Part::Progress(a), Part::Progress(b)) => Part::Progress(mix(*a, *b, level)),
        _ => to.clone(),
    }
}

fn mix(a: f32, b: f32, level: f64) -> f32 {
    a + (b - a) * level as f32
}

fn blend(from: &str, to: &str, level: f64) -> String {
    pieces(from)
        .iter()
        .zip(pieces(to))
        .map(|pair| match pair {
            (Piece::Number(a), Piece::Number(b)) => counted(a, &b, level),
            (_, Piece::Number(text) | Piece::Words(text)) => text,
        })
        .collect()
}

fn counted(from: &str, to: &str, level: f64) -> String {
    let (a, b) = (value(from), value(to));
    let now = (a + (b - a) * level).round();
    let width = to.chars().filter(char::is_ascii_digit).count();
    let digits = format!("{:0width$}", now as u64);
    let mut fill = digits.chars();
    to.chars().map(|c| if c.is_ascii_digit() { fill.next().unwrap_or(c) } else { c }).collect()
}

fn value(number: &str) -> f64 {
    number.chars().filter(char::is_ascii_digit).fold(0.0, |total, digit| total * 10.0 + f64::from(digit as u8 - b'0'))
}

fn shape(number: &str) -> String {
    number.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()
}

fn pieces(text: &str) -> Vec<Piece> {
    let chars: Vec<char> = text.chars().collect();
    let mut pieces = Vec::new();
    let mut words = String::new();
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            words.push(chars[at]);
            at += 1;
            continue;
        }
        let end = number_end(&chars, at);
        let run: String = chars[at..end].iter().collect();
        if !counts(&chars, at, end) {
            words.push_str(&run);
            at = end;
            continue;
        }
        if !words.is_empty() {
            pieces.push(Piece::Words(std::mem::take(&mut words)));
        }
        pieces.push(Piece::Number(run));
        at = end;
    }
    if !words.is_empty() {
        pieces.push(Piece::Words(words));
    }
    pieces
}

fn number_end(chars: &[char], start: usize) -> usize {
    let mut end = start;
    loop {
        if chars.get(end).is_some_and(char::is_ascii_digit) {
            end += 1;
            continue;
        }
        let joined = matches!(chars.get(end), Some('.' | ','));
        if joined && chars.get(end + 1).is_some_and(char::is_ascii_digit) {
            end += 2;
            continue;
        }
        return end;
    }
}

fn counts(chars: &[char], start: usize, end: usize) -> bool {
    if start > 0 && chars[start - 1] == ':' {
        return false;
    }
    if chars.get(end) == Some(&':') {
        return false;
    }
    chars[start..end].iter().filter(|c| c.is_ascii_digit()).count() <= LONGEST
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::{Glyph, Tone};
    use proptest::prelude::*;

    fn price(text: &str) -> Status {
        Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Chart, crate::draw::Rgba(1.0, 1.0, 1.0, 0.95)), Part::Title(text.into())])
    }

    fn title(status: &Status) -> String {
        match &status.parts[1] {
            Part::Title(text) => text.clone(),
            other => panic!("expected a title, got {other:?}"),
        }
    }

    #[test]
    fn a_price_counts_through_values_between_and_lands_on_the_new_one() {
        let tally = Tally::between(&price("$96,120 \u{25b2}"), &price("$96,450 \u{25b2}")).expect("only the number changed");
        assert_eq!(title(&tally.at(0.0)), "$96,120 \u{25b2}");
        let middle = title(&tally.at(0.2));
        let digits: u32 = middle.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap();
        assert!(digits > 96120 && digits < 96450, "{middle}");
        assert!(middle.starts_with("$96,") && middle.ends_with(" \u{25b2}"), "{middle}");
        assert_eq!(tally.at(1.0), price("$96,450 \u{25b2}"));
    }

    #[test]
    fn a_falling_brazilian_rate_counts_down_in_its_own_style() {
        let tally = Tally::between(&price("R$ 6,15"), &price("R$ 6,12")).expect("only the number changed");
        let seen: Vec<String> = (0..=20).map(|i| title(&tally.at(i as f32 / 20.0))).collect();
        assert!(seen.contains(&"R$ 6,14".to_string()) && seen.contains(&"R$ 6,13".to_string()), "{seen:?}");
        assert_eq!(seen.last().map(String::as_str), Some("R$ 6,12"));
    }

    #[test]
    fn changed_words_do_not_count() {
        assert!(Tally::between(&price("$96,120 \u{25b2}"), &price("$96,450 \u{25bc}")).is_none());
        assert!(Tally::between(&price("Reading 3 files"), &price("Editing 3 files")).is_none());
    }

    #[test]
    fn a_number_that_gains_a_digit_does_not_count() {
        assert!(Tally::between(&price("$9,999"), &price("$10,001")).is_none());
    }

    #[test]
    fn a_clock_does_not_count() {
        assert!(Tally::between(&price("12:59"), &price("13:00")).is_none());
        assert!(Tally::between(&price("Lisbon 9:05"), &price("Lisbon 9:06")).is_none());
    }

    #[test]
    fn the_same_status_has_nothing_to_count() {
        assert!(Tally::between(&price("$96,120"), &price("$96,120")).is_none());
    }

    #[test]
    fn a_new_tone_or_part_does_not_count() {
        let alert = Status::new(Tone::Alert, price("$5").parts);
        assert!(Tally::between(&price("$4"), &alert).is_none());
        let mut longer = price("$5");
        longer.parts.push(Part::Detail("BTC".into()));
        assert!(Tally::between(&price("$4"), &longer).is_none());
    }

    #[test]
    fn a_tile_value_counts_on_its_own_and_words_do_not() {
        let digits = Digits::between("1,284", "1,302").expect("only the number changed");
        assert_eq!(digits.at(0.0), "1,284");
        assert_eq!(digits.at(1.0), "1,302");
        assert!(Digits::between("Up", "Down").is_none());
        assert!(Digits::between("since 10:42", "since 10:43").is_none());
        assert!(Digits::between("1,284", "1,284").is_none());
    }

    #[test]
    fn a_usage_ring_fills_to_its_new_value() {
        let at = |value| Status::new(Tone::Calm, vec![Part::Usage(value), Part::Title("Usage".into())]);
        let tally = Tally::between(&at(0.2), &at(0.6)).expect("only the ring changed");
        let Part::Usage(middle) = tally.at(0.2).parts[0] else { panic!("expected the ring") };
        assert!(middle > 0.2 && middle < 0.6, "{middle}");
        assert_eq!(tally.at(1.0), at(0.6));
    }

    proptest! {
        #[test]
        fn a_count_starts_on_the_old_value_ends_on_the_new_and_never_turns_back(
            a in 0u64..1_000_000,
            b in 0u64..1_000_000,
            times in proptest::collection::vec(0.0f32..1.0, 1..12),
        ) {
            let text = |v: u64| format!("R$ {:04},{:02}", v / 100, v % 100);
            let (from, to) = (price(&text(a)), price(&text(b)));
            let Some(tally) = Tally::between(&from, &to) else {
                prop_assert_eq!(a, b);
                return Ok(());
            };
            prop_assert_eq!(tally.at(0.0), from);
            prop_assert_eq!(tally.at(1.0), to);
            let mut times = times;
            times.sort_by(f32::total_cmp);
            let mut last = a;
            for t in times {
                let digits: String = title(&tally.at(t)).chars().filter(char::is_ascii_digit).collect();
                let now: u64 = digits.parse().unwrap();
                prop_assert!(now >= a.min(b) && now <= a.max(b), "{now} outside {a}..{b}");
                prop_assert!((b >= a && now >= last) || (b < a && now <= last), "{last} then {now} from {a} to {b}");
                last = now;
            }
        }
    }
}
