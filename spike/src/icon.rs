use std::sync::Arc;

pub const PATH_LIMIT: usize = 8192;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Segment {
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Arc { radius: Point, turn: f32, large: bool, sweep: bool, end: Point },
}

#[derive(Clone, PartialEq, Debug)]
pub struct Figure {
    pub start: Point,
    pub segments: Vec<Segment>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Icon {
    pub rule: Rule,
    pub figures: Vec<Figure>,
}

impl Icon {
    pub fn parse(path: &str, rule: Rule) -> Result<Icon, String> {
        if path.len() > PATH_LIMIT {
            return Err(format!("the path is {} characters; an icon takes at most {PATH_LIMIT}", path.len()));
        }
        let mut reader = Reader { bytes: path.as_bytes(), at: 0 };
        let mut pen = Pen::default();
        while let Some(mut letter) = reader.command()? {
            if pen.figures.is_empty() && !letter.eq_ignore_ascii_case(&b'M') {
                return Err("the path must start with M, such as \"M12 2L22 22H2Z\"".into());
            }
            loop {
                pen.step(letter, &mut reader)?;
                if letter.eq_ignore_ascii_case(&b'Z') {
                    break;
                }
                if !reader.more() {
                    break;
                }
                letter = match letter {
                    b'M' => b'L',
                    b'm' => b'l',
                    other => other,
                };
            }
        }
        let figures: Vec<Figure> = pen.figures.into_iter().filter(|figure| !figure.segments.is_empty()).collect();
        if figures.is_empty() {
            return Err("the path draws nothing; an icon is a filled shape, such as \"M12 2L22 22H2Z\"".into());
        }
        Ok(Icon { rule, figures })
    }

    pub fn built(path: &str, rule: Rule) -> Arc<Icon> {
        Arc::new(Icon::parse(path, rule).expect("a built-in icon path"))
    }
}

#[derive(Default)]
struct Pen {
    figures: Vec<Figure>,
    at: Point,
    start: Point,
    closed: bool,
    cubic: Option<Point>,
    quad: Option<Point>,
}

fn mirror(control: Option<Point>, at: Point) -> Point {
    match control {
        Some(control) => Point { x: 2.0 * at.x - control.x, y: 2.0 * at.y - control.y },
        None => at,
    }
}

impl Pen {
    fn step(&mut self, letter: u8, reader: &mut Reader) -> Result<(), String> {
        let base = if letter.is_ascii_lowercase() { self.at } else { Point::default() };
        let mut cubic = None;
        let mut quad = None;
        match letter.to_ascii_uppercase() {
            b'M' => {
                let to = reader.point(base)?;
                self.figures.push(Figure { start: to, segments: Vec::new() });
                self.at = to;
                self.start = to;
                self.closed = false;
            }
            b'L' => {
                let to = reader.point(base)?;
                self.add(Segment::Line(to), to);
            }
            b'H' => {
                let to = Point { x: base.x + reader.number()?, y: self.at.y };
                self.add(Segment::Line(to), to);
            }
            b'V' => {
                let to = Point { x: self.at.x, y: base.y + reader.number()? };
                self.add(Segment::Line(to), to);
            }
            b'C' => {
                let first = reader.point(base)?;
                let second = reader.point(base)?;
                let to = reader.point(base)?;
                self.add(Segment::Cubic(first, second, to), to);
                cubic = Some(second);
            }
            b'S' => {
                let first = mirror(self.cubic, self.at);
                let second = reader.point(base)?;
                let to = reader.point(base)?;
                self.add(Segment::Cubic(first, second, to), to);
                cubic = Some(second);
            }
            b'Q' => {
                let control = reader.point(base)?;
                let to = reader.point(base)?;
                self.add(Segment::Quad(control, to), to);
                quad = Some(control);
            }
            b'T' => {
                let control = mirror(self.quad, self.at);
                let to = reader.point(base)?;
                self.add(Segment::Quad(control, to), to);
                quad = Some(control);
            }
            b'A' => {
                let radius = Point { x: reader.number()?.abs(), y: reader.number()?.abs() };
                let turn = reader.number()?;
                let large = reader.flag()?;
                let sweep = reader.flag()?;
                let to = reader.point(base)?;
                let flat = radius.x == 0.0 || radius.y == 0.0;
                let segment = if flat { Segment::Line(to) } else { Segment::Arc { radius, turn, large, sweep, end: to } };
                self.add(segment, to);
            }
            b'Z' => {
                self.at = self.start;
                self.closed = true;
            }
            _ => return Err(format!("\"{}\" is not a path command; commands are M L H V C S Q T A Z", letter as char)),
        }
        self.cubic = cubic;
        self.quad = quad;
        Ok(())
    }

    fn add(&mut self, segment: Segment, to: Point) {
        if self.closed {
            self.figures.push(Figure { start: self.start, segments: Vec::new() });
            self.closed = false;
        }
        if let Some(figure) = self.figures.last_mut() {
            figure.segments.push(segment);
        }
        self.at = to;
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self) {
        while self.bytes.get(self.at).is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b',') {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Result<Option<u8>, String> {
        self.skip();
        let Some(&byte) = self.bytes.get(self.at) else {
            return Ok(None);
        };
        if !byte.is_ascii_alphabetic() {
            return Err(format!("a number at character {} has no command before it", self.at + 1));
        }
        self.at += 1;
        Ok(Some(byte))
    }

    fn more(&mut self) -> bool {
        self.skip();
        self.bytes.get(self.at).is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.'))
    }

    fn point(&mut self, base: Point) -> Result<Point, String> {
        let x = self.number()?;
        let y = self.number()?;
        Ok(Point { x: base.x + x, y: base.y + y })
    }

    fn flag(&mut self) -> Result<bool, String> {
        self.skip();
        let flag = match self.bytes.get(self.at) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(format!("an arc flag at character {} must be 0 or 1", self.at + 1)),
        };
        self.at += 1;
        Ok(flag)
    }

    fn number(&mut self) -> Result<f32, String> {
        self.skip();
        let from = self.at;
        if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
            self.at += 1;
        }
        self.digits();
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            self.digits();
        }
        if matches!(self.bytes.get(self.at), Some(b'e' | b'E')) && self.exponent() {
            self.at += 1;
            if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
                self.at += 1;
            }
            self.digits();
        }
        let text = std::str::from_utf8(&self.bytes[from..self.at]).unwrap_or_default();
        match text.parse::<f32>() {
            Ok(value) if value.is_finite() => Ok(value),
            _ => Err(format!("a number is missing at character {}", from + 1)),
        }
    }

    fn digits(&mut self) {
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
    }

    fn exponent(&self) -> bool {
        let next = match self.bytes.get(self.at + 1) {
            Some(b'-' | b'+') => self.bytes.get(self.at + 2),
            other => other,
        };
        next.is_some_and(u8::is_ascii_digit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    fn figures(path: &str) -> Vec<Figure> {
        Icon::parse(path, Rule::NonZero).unwrap().figures
    }

    #[test]
    fn a_triangle_is_one_figure_of_lines() {
        let all = figures("M12 2L22 22H2Z");
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].start, at(12.0, 2.0));
        assert_eq!(all[0].segments, [Segment::Line(at(22.0, 22.0)), Segment::Line(at(2.0, 22.0))]);
    }

    #[test]
    fn relative_commands_move_from_the_last_point() {
        let all = figures("m2 2l4 0v4h-4z");
        assert_eq!(all[0].segments, [Segment::Line(at(6.0, 2.0)), Segment::Line(at(6.0, 6.0)), Segment::Line(at(2.0, 6.0))]);
    }

    #[test]
    fn extra_pairs_after_a_move_are_lines() {
        let all = figures("M0 0 4 0 4 4z m1 1 1 0 0 1z");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].segments, [Segment::Line(at(4.0, 0.0)), Segment::Line(at(4.0, 4.0))]);
        assert_eq!(all[1].start, at(1.0, 1.0));
        assert_eq!(all[1].segments, [Segment::Line(at(2.0, 1.0)), Segment::Line(at(2.0, 2.0))]);
    }

    #[test]
    fn packed_numbers_split_at_signs_and_dots() {
        let all = figures("M1.5.5-2-3 1e1.5z");
        assert_eq!(all[0].start, at(1.5, 0.5));
        assert_eq!(all[0].segments, [Segment::Line(at(-2.0, -3.0)), Segment::Line(at(10.0, 0.5))]);
    }

    #[test]
    fn arc_flags_need_no_space() {
        let all = figures("M2 12a10 10 0 1020 0z");
        let arc = Segment::Arc { radius: at(10.0, 10.0), turn: 0.0, large: true, sweep: false, end: at(22.0, 12.0) };
        assert_eq!(all[0].segments, [arc]);
    }

    #[test]
    fn a_smooth_curve_mirrors_the_last_control_point() {
        let all = figures("M0 0C0 4 4 4 4 0S8 -4 8 0T12 0z");
        assert_eq!(all[0].segments[1], Segment::Cubic(at(4.0, -4.0), at(8.0, -4.0), at(8.0, 0.0)));
        assert_eq!(all[0].segments[2], Segment::Quad(at(8.0, 0.0), at(12.0, 0.0)));
    }

    #[test]
    fn a_shape_after_z_starts_where_the_last_one_did() {
        let all = figures("M2 2h4v4zl-2 2h2z");
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].start, at(2.0, 2.0));
        assert_eq!(all[1].segments[0], Segment::Line(at(0.0, 4.0)));
    }

    #[test]
    fn the_built_in_logos_are_whole() {
        let logos = [
            (include_str!("../assets/icons/claude.path"), 1),
            (include_str!("../assets/icons/antigravity.path"), 1),
            (include_str!("../assets/icons/codex.path"), 4),
        ];
        for (path, shapes) in logos {
            assert_eq!(figures(path).len(), shapes);
        }
    }

    #[test]
    fn broken_paths_are_refused_in_plain_words() {
        let long = format!("M0 0{}z", "l1 1".repeat(PATH_LIMIT / 4));
        let cases = [
            ("L2 2z", "must start with M"),
            ("", "draws nothing"),
            ("M2 2z", "draws nothing"),
            ("M2 2 L", "number is missing"),
            ("M2 2 X4 4", "not a path command"),
            ("2 2", "no command before it"),
            ("M2 2a4 4 0 2 0 4 4z", "must be 0 or 1"),
            ("M2 2z4 4", "no command before it"),
            (long.as_str(), "at most 8192"),
        ];
        for (path, words) in cases {
            let error = Icon::parse(path, Rule::NonZero).unwrap_err();
            assert!(error.contains(words), "expected \"{words}\" for \"{}\": {error}", &path[..path.len().min(24)]);
        }
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn arbitrary_paths_never_panic(
                svg_like in "[MmLlHhVvCcSsQqTtAaZz0-9.,+\\-eE \t\n]{0,200}",
                general in "\\PC{0,150}",
                even_odd in any::<bool>(),
            ) {
                let rule = if even_odd { Rule::EvenOdd } else { Rule::NonZero };
                for input in [&svg_like, &general] {
                    if let Ok(icon) = Icon::parse(input, rule) {
                        prop_assert!(!icon.figures.is_empty());
                        prop_assert!(icon.figures.iter().all(|f| !f.segments.is_empty()));
                    }
                }
            }
        }
    }
}
