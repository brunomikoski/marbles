use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_BACK, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_V,
};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Draft {
    pub text: String,
    pub caret: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Edit {
    Type(String),
    Back,
    BackWord,
    Delete,
    Left,
    Right,
    Home,
    End,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Stroke {
    Edit(Edit),
    Paste,
    Send,
    Close,
}

impl Stroke {
    pub fn of_key(code: usize, ctrl: bool, shift: bool) -> Option<Stroke> {
        let stroke = match (VIRTUAL_KEY(code as u16), ctrl, shift) {
            (VK_RETURN, _, true) => Stroke::Edit(Edit::Type("\n".into())),
            (VK_RETURN, _, false) => Stroke::Send,
            (VK_ESCAPE, _, _) => Stroke::Close,
            (VK_BACK, true, _) => Stroke::Edit(Edit::BackWord),
            (VK_BACK, false, _) => Stroke::Edit(Edit::Back),
            (VK_DELETE, _, _) => Stroke::Edit(Edit::Delete),
            (VK_LEFT, _, _) => Stroke::Edit(Edit::Left),
            (VK_RIGHT, _, _) => Stroke::Edit(Edit::Right),
            (VK_HOME, _, _) => Stroke::Edit(Edit::Home),
            (VK_END, _, _) => Stroke::Edit(Edit::End),
            (VK_V, true, _) => Stroke::Paste,
            _ => return None,
        };
        Some(stroke)
    }

    pub fn named(name: &str) -> Option<Stroke> {
        let stroke = match name {
            "enter" => Stroke::Send,
            "escape" => Stroke::Close,
            "back" => Stroke::Edit(Edit::Back),
            "newline" => Stroke::Edit(Edit::Type("\n".into())),
            _ => return None,
        };
        Some(stroke)
    }
}

impl Draft {
    pub fn apply(&mut self, edit: Edit, limit: usize) {
        let mut chars: Vec<char> = self.text.chars().collect();
        let caret = self.caret.min(chars.len());
        self.caret = match edit {
            Edit::Type(text) => {
                let room = limit.saturating_sub(chars.len());
                let typed: Vec<char> = clean(&text).chars().take(room).collect();
                let count = typed.len();
                chars.splice(caret..caret, typed);
                caret + count
            }
            Edit::Back if caret > 0 => {
                chars.remove(caret - 1);
                caret - 1
            }
            Edit::BackWord => {
                let start = word_start(&chars, caret);
                chars.drain(start..caret);
                start
            }
            Edit::Delete if caret < chars.len() => {
                chars.remove(caret);
                caret
            }
            Edit::Left => caret.saturating_sub(1),
            Edit::Right => (caret + 1).min(chars.len()),
            Edit::Home => 0,
            Edit::End => chars.len(),
            Edit::Back | Edit::Delete => caret,
        };
        self.text = chars.into_iter().collect();
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

fn clean(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|ch| *ch == '\n' || !ch.is_control()).collect()
}

fn word_start(chars: &[char], caret: usize) -> usize {
    let mut at = caret;
    while at > 0 && chars[at - 1].is_whitespace() {
        at -= 1;
    }
    while at > 0 && !chars[at - 1].is_whitespace() {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Draft {
        let mut draft = Draft::default();
        draft.apply(Edit::Type(text.into()), 100);
        draft
    }

    #[test]
    fn typing_lands_at_the_caret() {
        let mut draft = typed("helo");
        draft.apply(Edit::Left, 100);
        draft.apply(Edit::Type("l".into()), 100);
        assert_eq!(draft, Draft { text: "hello".into(), caret: 4 });
        draft.apply(Edit::End, 100);
        draft.apply(Edit::Type("!".into()), 100);
        assert_eq!(draft.text, "hello!");
    }

    #[test]
    fn backspace_and_delete_take_the_character_beside_the_caret() {
        let mut draft = typed("abc");
        draft.apply(Edit::Back, 100);
        assert_eq!(draft, Draft { text: "ab".into(), caret: 2 });
        draft.apply(Edit::Home, 100);
        draft.apply(Edit::Back, 100);
        draft.apply(Edit::Delete, 100);
        assert_eq!(draft, Draft { text: "b".into(), caret: 0 });
        draft.apply(Edit::End, 100);
        draft.apply(Edit::Delete, 100);
        assert_eq!(draft.text, "b");
    }

    #[test]
    fn ctrl_backspace_takes_the_word_before_the_caret() {
        let mut draft = typed("the marble  vanished  ");
        draft.apply(Edit::BackWord, 100);
        assert_eq!(draft.text, "the marble  ");
        draft.apply(Edit::BackWord, 100);
        assert_eq!(draft.text, "the ");
    }

    #[test]
    fn a_paste_keeps_line_breaks_drops_other_control_characters_and_stops_at_the_limit() {
        let mut draft = Draft::default();
        draft.apply(Edit::Type("one\r\ntwo\tthree\u{7f}".into()), 100);
        assert_eq!(draft.text, "one\ntwothree");
        draft.apply(Edit::Type("0123456789".into()), 15);
        assert_eq!(draft.text, "one\ntwothree012");
        assert_eq!(draft.caret, 15);
    }

    #[test]
    fn letters_beyond_the_alphabet_count_as_one_each() {
        let mut draft = typed("ação 👍");
        draft.apply(Edit::Back, 100);
        assert_eq!(draft.text, "ação ");
        draft.apply(Edit::Left, 100);
        draft.apply(Edit::Left, 100);
        draft.apply(Edit::Back, 100);
        assert_eq!(draft.text, "aço ");
    }

    #[test]
    fn enter_sends_and_shift_enter_breaks_the_line() {
        assert_eq!(Stroke::of_key(VK_RETURN.0 as usize, false, false), Some(Stroke::Send));
        assert_eq!(Stroke::of_key(VK_RETURN.0 as usize, false, true), Some(Stroke::Edit(Edit::Type("\n".into()))));
        assert_eq!(Stroke::of_key(VK_V.0 as usize, true, false), Some(Stroke::Paste));
        assert_eq!(Stroke::of_key(VK_V.0 as usize, false, false), None, "a plain v arrives as a character");
        assert_eq!(Stroke::named("enter"), Some(Stroke::Send));
    }

    #[test]
    fn spaces_alone_are_an_empty_draft() {
        assert!(typed("  \n ").is_empty());
        assert!(!typed(" ok ").is_empty());
    }

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn edit() -> impl Strategy<Value = Edit> {
            prop_oneof![
                "\\PC{0,16}".prop_map(Edit::Type),
                Just(Edit::Back),
                Just(Edit::BackWord),
                Just(Edit::Delete),
                Just(Edit::Left),
                Just(Edit::Right),
                Just(Edit::Home),
                Just(Edit::End),
            ]
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(128))]

            #[test]
            fn arbitrary_edits_keep_caret_in_bounds_and_within_limit(
                limit in 0usize..=64,
                edits in prop::collection::vec(edit(), 1..=40),
            ) {
                let mut draft = Draft::default();
                for edit in edits {
                    draft.apply(edit, limit);
                    prop_assert!(draft.text.chars().count() <= limit);
                    prop_assert!(draft.caret <= draft.text.chars().count());
                    prop_assert!(draft.text.chars().all(|ch| ch == '\n' || !ch.is_control()));
                }
            }
        }
    }
}
