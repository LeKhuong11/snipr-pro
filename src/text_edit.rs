//! Typing into a text annotation. Pure logic: layout lives elsewhere.

use std::ops::Range;

use crate::config::behavior::TYPING_UNDO_LIMIT;

const BACKSPACE: u16 = 8;
const ENTER: u16 = 13;
const FIRST_PRINTABLE: u16 = 32;
/// Sent by Ctrl+Backspace.
const DELETE_CHARACTER: u16 = 127;

/// The text and the selection at one moment.
struct Step {
    chars: Vec<char>,
    cursor: usize,
    anchor: usize,
}

pub struct TextEdit {
    chars: Vec<char>,
    cursor: usize,
    /// The other end of the selection; equal to `cursor` when nothing is selected.
    anchor: usize,
    /// First half of a character that arrives as two UTF-16 units, such as emoji.
    high_surrogate: Option<u16>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// More typing belongs to the last step. UniKey erases and types letters again
    /// within a word, which must not become steps of their own.
    is_in_word: bool,
}

impl TextEdit {
    pub fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        Self {
            cursor: chars.len(),
            anchor: chars.len(),
            chars,
            high_surrogate: None,
            undo: Vec::new(),
            redo: Vec::new(),
            is_in_word: false,
        }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Handles one unit from `WM_CHAR`. Vietnamese keyboards such as UniKey fix a
    /// word by sending backspaces and then the new letters, so the order matters.
    pub fn typed(&mut self, unit: u16) {
        let first_half = self.high_surrogate.take();
        match unit {
            BACKSPACE => self.backspace(),
            ENTER => self.type_text("\n"),
            0..FIRST_PRINTABLE | DELETE_CHARACTER => {}
            0xD800..0xDC00 => self.high_surrogate = Some(unit),
            _ => {
                let units = first_half.into_iter().chain([unit]);
                let text: String = char::decode_utf16(units).flatten().collect();
                self.type_text(&text);
            }
        }
    }

    fn type_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.remember_typing();
        self.replace(text);
        self.is_in_word = !text.ends_with(char::is_whitespace);
    }

    /// Replaces the selection, as one step.
    pub fn insert(&mut self, text: &str) {
        if text.is_empty() && self.selected().is_empty() {
            return;
        }
        self.remember();
        self.replace(text);
    }

    fn replace(&mut self, text: &str) {
        let new: Vec<char> = text.chars().filter(|c| *c != '\r').collect();
        let selected = self.selected();
        self.cursor = selected.start + new.len();
        self.anchor = self.cursor;
        self.chars.splice(selected, new);
    }

    fn backspace(&mut self) {
        if self.selected().is_empty() && self.cursor == 0 {
            return;
        }
        self.remember_typing();
        if self.selected().is_empty() {
            self.anchor = self.cursor - 1;
        }
        self.replace("");
        self.is_in_word = true;
    }

    pub fn delete(&mut self) {
        if self.selected().is_empty() && self.cursor == self.chars.len() {
            return;
        }
        self.remember();
        if self.selected().is_empty() {
            self.anchor = self.cursor + 1;
        }
        self.replace("");
    }

    fn step(&self) -> Step {
        Step {
            chars: self.chars.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    /// Call before every change that can be undone on its own.
    fn remember(&mut self) {
        if self.undo.len() == TYPING_UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(self.step());
        self.redo.clear();
        self.is_in_word = false;
    }

    fn remember_typing(&mut self) {
        if !self.is_in_word {
            self.remember();
        }
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            self.redo.push(self.step());
            self.go_back_to(step);
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.redo.pop() {
            self.undo.push(self.step());
            self.go_back_to(step);
        }
    }

    fn go_back_to(&mut self, step: Step) {
        self.chars = step.chars;
        self.cursor = step.cursor;
        self.anchor = step.anchor;
        self.is_in_word = false;
    }

    pub fn left(&mut self, select: bool) {
        let to = if select || self.selected().is_empty() {
            self.cursor.saturating_sub(1)
        } else {
            self.selected().start
        };
        self.go_to(to, select);
    }

    pub fn right(&mut self, select: bool) {
        let to = if select || self.selected().is_empty() {
            self.cursor + 1
        } else {
            self.selected().end
        };
        self.go_to(to, select);
    }

    pub fn line_start(&mut self, select: bool) {
        let before = &self.chars[..self.cursor];
        let to = before.iter().rposition(|c| *c == '\n').map_or(0, |i| i + 1);
        self.go_to(to, select);
    }

    pub fn line_end(&mut self, select: bool) {
        let after = &self.chars[self.cursor..];
        let length = after.iter().position(|c| *c == '\n');
        self.go_to(self.cursor + length.unwrap_or(after.len()), select);
    }

    pub fn select_all(&mut self) {
        self.is_in_word = false;
        self.anchor = 0;
        self.cursor = self.chars.len();
    }

    pub fn selected_text(&self) -> String {
        self.chars[self.selected()].iter().collect()
    }

    fn selected(&self) -> Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    fn go_to(&mut self, index: usize, select: bool) {
        self.is_in_word = false;
        self.cursor = index.min(self.chars.len());
        if !select {
            self.anchor = self.cursor;
        }
    }

    /// Moves the cursor to a UTF-16 offset, which is what text layout counts in.
    pub fn go_to_utf16(&mut self, offset: usize, select: bool) {
        let mut seen = 0;
        let index = self.chars.iter().position(|c| {
            seen += c.len_utf16();
            seen > offset
        });
        self.go_to(index.unwrap_or(self.chars.len()), select);
    }

    fn utf16_offset(&self, index: usize) -> usize {
        self.chars[..index].iter().map(|c| c.len_utf16()).sum()
    }

    pub fn cursor_utf16(&self) -> usize {
        self.utf16_offset(self.cursor)
    }

    pub fn selected_utf16(&self) -> Range<usize> {
        let selected = self.selected();
        self.utf16_offset(selected.start)..self.utf16_offset(selected.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_all(edit: &mut TextEdit, text: &str) {
        text.encode_utf16().for_each(|unit| edit.typed(unit));
    }

    #[test]
    fn unikey_replaces_letters_with_backspaces() {
        let mut edit = TextEdit::new("");
        // Telex "tieengs" as UniKey sends it.
        type_all(&mut edit, "tie\u{8}ê");
        type_all(&mut edit, "ng\u{8}\u{8}\u{8}ếng");
        assert_eq!(edit.text(), "tiếng");
    }

    #[test]
    fn characters_outside_the_bmp_arrive_in_two_halves() {
        let mut edit = TextEdit::new("");
        type_all(&mut edit, "a😀b");
        assert_eq!(edit.text(), "a😀b");
        assert_eq!(edit.cursor_utf16(), 4);
        edit.left(false);
        type_all(&mut edit, "\u{8}");
        assert_eq!(edit.text(), "ab");
        // Half a character on its own is dropped.
        edit.typed(0xD83D);
        edit.typed(u16::from(b'x'));
        assert_eq!(edit.text(), "axb");
    }

    #[test]
    fn control_characters_do_nothing_but_enter_breaks_the_line() {
        let mut edit = TextEdit::new("a");
        for unit in [3, 22, 27, 127] {
            edit.typed(unit);
        }
        edit.typed(13);
        assert_eq!(edit.text(), "a\n");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut edit = TextEdit::new("abcd");
        edit.left(false);
        edit.left(true);
        edit.left(true);
        assert_eq!(edit.selected_text(), "bc");
        type_all(&mut edit, "X");
        assert_eq!(edit.text(), "aXd");
        edit.select_all();
        edit.delete();
        assert_eq!(edit.text(), "");
        edit.delete();
        type_all(&mut edit, "\u{8}");
        assert_eq!(edit.text(), "");
    }

    #[test]
    fn undo_takes_back_one_word_and_redo_brings_it_again() {
        let mut edit = TextEdit::new("");
        // Telex "tieengs vieetj" as UniKey sends it.
        type_all(
            &mut edit,
            "tie\u{8}êng\u{8}\u{8}\u{8}ếng vie\u{8}êt\u{8}\u{8}ệt",
        );
        assert_eq!(edit.text(), "tiếng việt");
        edit.undo();
        assert_eq!(edit.text(), "tiếng ");
        edit.undo();
        assert_eq!(edit.text(), "");
        edit.undo();
        assert_eq!(edit.text(), "");
        edit.redo();
        edit.redo();
        edit.redo();
        assert_eq!(edit.text(), "tiếng việt");
        edit.undo();
        type_all(&mut edit, "x");
        edit.redo();
        assert_eq!(edit.text(), "tiếng x");
    }

    #[test]
    fn undo_restores_what_was_replaced_with_its_selection() {
        let mut edit = TextEdit::new("abcd");
        edit.select_all();
        type_all(&mut edit, "x");
        edit.undo();
        assert_eq!(edit.selected_text(), "abcd");
        edit.insert("pasted");
        edit.undo();
        assert_eq!(edit.text(), "abcd");
        edit.go_to_utf16(0, false);
        edit.delete();
        edit.delete();
        edit.undo();
        assert_eq!(edit.text(), "bcd");
    }

    #[test]
    fn typing_elsewhere_is_a_step_of_its_own() {
        let mut edit = TextEdit::new("ab");
        type_all(&mut edit, "c");
        edit.go_to_utf16(0, false);
        type_all(&mut edit, "x");
        edit.undo();
        assert_eq!(edit.text(), "abc");
    }

    #[test]
    fn keys_that_change_nothing_are_not_steps() {
        let mut edit = TextEdit::new("ab");
        type_all(&mut edit, "c");
        edit.delete();
        edit.insert("");
        edit.typed(26);
        edit.undo();
        assert_eq!(edit.text(), "ab");
        edit.go_to_utf16(0, false);
        type_all(&mut edit, "\u{8}");
        edit.redo();
        assert_eq!(edit.text(), "abc");
    }

    #[test]
    fn only_the_last_steps_are_kept() {
        let mut edit = TextEdit::new("");
        for _ in 0..TYPING_UNDO_LIMIT + 5 {
            edit.insert("a");
        }
        for _ in 0..TYPING_UNDO_LIMIT + 5 {
            edit.undo();
        }
        assert_eq!(edit.text(), "aaaaa");
    }

    #[test]
    fn arrows_collapse_a_selection_to_its_side() {
        let mut edit = TextEdit::new("abcd");
        edit.select_all();
        edit.left(false);
        assert_eq!(edit.cursor_utf16(), 0);
        edit.select_all();
        edit.right(false);
        assert_eq!(edit.cursor_utf16(), 4);
        edit.right(false);
        assert_eq!(edit.cursor_utf16(), 4);
    }

    #[test]
    fn home_and_end_stay_on_the_line() {
        let mut edit = TextEdit::new("ab\ncd\nef");
        edit.go_to_utf16(4, false);
        edit.line_start(false);
        assert_eq!(edit.cursor_utf16(), 3);
        edit.line_end(true);
        assert_eq!(edit.selected_text(), "cd");
    }

    #[test]
    fn utf16_offsets_convert_both_ways() {
        let mut edit = TextEdit::new("a😀b");
        for (offset, landed) in [(0, 0), (1, 1), (3, 3), (4, 4), (99, 4)] {
            edit.go_to_utf16(offset, false);
            assert_eq!(edit.cursor_utf16(), landed);
        }
    }
}
