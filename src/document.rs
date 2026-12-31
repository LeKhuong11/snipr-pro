//! An image being edited: its annotations, crop and undo history.

use std::rc::Rc;

use crate::annotation::{Annotation, Shape};
use crate::config::behavior::READ_TEXTS_LIMIT;
use crate::geometry::{Point, Rect};
use crate::image::Image;
use crate::ocr::Language;
use crate::ocr::reading::Reading;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Background {
    pub palette: usize,
    pub padding: usize,
    pub rounded: bool,
}

impl Background {
    pub const PADDING: [i32; 3] = [16, 28, 44];

    pub fn inset(self) -> i32 {
        Self::PADDING[self.padding]
    }
}

impl Default for Background {
    fn default() -> Self {
        Self {
            palette: 0,
            padding: 1,
            rounded: true,
        }
    }
}

/// Everything an undo step restores.
#[derive(Clone, PartialEq)]
pub struct Edits {
    pub annotations: Vec<Annotation>,
    /// The part of the image to keep. The rest is only cut off on export, so
    /// cropping can be undone.
    pub crop: Rect,
    pub background: Option<Background>,
}

/// All that decides which text can be read.
#[derive(Clone, Debug, PartialEq)]
pub struct TextSource {
    redactions: Vec<Annotation>,
    /// The part of the image that is read.
    pub area: Rect,
}

/// What was read, so that it does not have to be read again.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadText {
    pub reading: Reading,
    pub languages: Vec<Language>,
    /// With the changes that the user made to it.
    pub text: String,
}

pub struct Document {
    pub image: Rc<Image>,
    /// When the image was taken, for the user to recognize it.
    time: String,
    edits: Edits,
    undo: Vec<Edits>,
    redo: Vec<Edits>,
    /// The edits that were last copied or saved; at first none at all.
    exported: Edits,
    /// Oldest first.
    read_texts: Vec<(TextSource, ReadText)>,
}

impl Document {
    pub fn new(image: Rc<Image>, time: String) -> Self {
        let edits = Edits {
            annotations: Vec::new(),
            crop: image.bounds(),
            background: None,
        };
        Self {
            exported: edits.clone(),
            edits,
            image,
            time,
            undo: Vec::new(),
            redo: Vec::new(),
            read_texts: Vec::new(),
        }
    }

    pub fn edits(&self) -> &Edits {
        &self.edits
    }

    /// One line for a menu.
    pub fn label(&self) -> String {
        let crop = self.crop();
        let size = format!("{}   {} × {}", self.time, crop.width(), crop.height());
        match self.annotations().len() {
            0 => size,
            count => format!("{size}   {count} chú thích"),
        }
    }

    pub fn mark_exported(&mut self) {
        self.exported = self.edits.clone();
    }

    pub fn has_unexported_edits(&self) -> bool {
        self.edits != self.exported
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.edits.annotations
    }

    pub fn crop(&self) -> Rect {
        self.edits.crop
    }

    /// `chosen` is the part to read; `None` for all that is left of the image.
    pub fn text_source(&self, chosen: Option<Rect>) -> TextSource {
        let redactions = self.annotations().iter().filter(|a| a.is_redaction());
        TextSource {
            redactions: redactions.cloned().collect(),
            area: chosen.unwrap_or(self.crop()),
        }
    }

    /// What was read before from exactly the same source.
    pub fn read_text(&self, source: &TextSource) -> Option<&ReadText> {
        let mut texts = self.read_texts.iter();
        texts.find(|(of, _)| of == source).map(|(_, text)| text)
    }

    pub fn keep_read_text(&mut self, source: TextSource, text: ReadText) {
        self.read_texts.retain(|(of, _)| *of != source);
        if self.read_texts.len() == READ_TEXTS_LIMIT {
            self.read_texts.remove(0);
        }
        self.read_texts.push((source, text));
    }

    /// Keeps what the user changed in a text that was read.
    pub fn change_read_text(&mut self, source: &TextSource, text: String) {
        let mut texts = self.read_texts.iter_mut();
        if let Some((_, read)) = texts.find(|(of, _)| of == source) {
            read.text = text;
        }
    }

    /// Applies one undoable change. A change that does nothing is not recorded.
    pub fn edit(&mut self, change: impl FnOnce(&mut Edits)) {
        let before = self.edits.clone();
        change(&mut self.edits);
        if self.edits != before {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(earlier) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.edits, earlier));
        }
    }

    pub fn redo(&mut self) {
        if let Some(later) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.edits, later));
        }
    }

    pub fn next_number(&self) -> u32 {
        self.annotations()
            .iter()
            .filter_map(|a| match a.shape {
                Shape::Counter(_, n) => Some(n),
                _ => None,
            })
            .max()
            .map_or(1, |n| n + 1)
    }

    /// The annotation the user sees at `p`. Redactions are drawn below the rest,
    /// so they come last.
    pub fn hit(&self, p: Point, reach: i32) -> Option<usize> {
        let find = |redactions: bool| {
            self.annotations()
                .iter()
                .rposition(|a| a.is_redaction() == redactions && a.is_hit(p, reach))
        };
        find(false).or_else(|| find(true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::Redaction;

    fn document() -> Document {
        Document::new(
            Rc::new(Image {
                width: 100,
                height: 50,
                pixels: vec![0; 100 * 50 * 4],
            }),
            "09:05".into(),
        )
    }

    fn counter(n: u32) -> Annotation {
        Annotation {
            shape: Shape::Counter(Point { x: 10, y: 10 }, n),
            color: 0xFF0000,
            width: 4,
        }
    }

    #[test]
    fn only_the_last_read_texts_are_kept() {
        let mut d = document();
        let source = |d: &Document, i: usize| {
            let right = 10 + i as i32;
            d.text_source(Some(Rect::new(0, 0, right, 10)))
        };
        let read = |text: &str| ReadText {
            reading: Reading::default(),
            languages: vec![Language::English],
            text: text.into(),
        };
        for i in 0..=READ_TEXTS_LIMIT {
            d.keep_read_text(source(&d, i), read("old"));
        }
        let last = source(&d, READ_TEXTS_LIMIT);
        d.keep_read_text(last.clone(), read("new"));
        assert_eq!(d.read_text(&source(&d, 0)), None);
        assert_eq!(d.read_text(&source(&d, 1)), Some(&read("old")));
        assert_eq!(d.read_text(&last), Some(&read("new")));
        assert_eq!(d.read_texts.len(), READ_TEXTS_LIMIT);
    }

    #[test]
    fn every_kind_of_change_is_undone_and_redone() {
        let mut d = document();
        let changes: [fn(&mut Edits); 5] = [
            |e| e.annotations.push(counter(1)),
            |e| e.annotations[0] = e.annotations[0].moved(5, 5),
            |e| e.annotations[0].color = 0x00FF00,
            |e| e.crop = Rect::new(10, 10, 40, 40),
            |e| e.annotations.clear(),
        ];
        let mut states = vec![d.edits.clone()];
        for change in changes {
            d.edit(change);
            states.push(d.edits.clone());
        }
        for state in states.iter().rev().skip(1) {
            d.undo();
            assert!(d.edits == *state);
        }
        assert!(!d.can_undo());
        for state in &states[1..] {
            d.redo();
            assert!(d.edits == *state);
        }
        assert!(!d.can_redo());
    }

    #[test]
    fn a_new_change_after_undo_drops_the_redo_branch() {
        let mut d = document();
        d.edit(|e| e.annotations.push(counter(1)));
        d.undo();
        d.edit(|e| e.annotations.push(counter(5)));
        assert!(!d.can_redo());
        d.redo();
        assert_eq!(d.annotations(), [counter(5)]);
    }

    #[test]
    fn a_change_that_does_nothing_is_not_recorded() {
        let mut d = document();
        d.edit(|_| {});
        assert!(!d.can_undo());
    }

    #[test]
    fn edits_count_as_exported_only_until_the_next_one() {
        let mut d = document();
        assert!(!d.has_unexported_edits());
        d.edit(|e| e.annotations.push(counter(1)));
        assert!(d.has_unexported_edits());
        assert_eq!(d.label(), "09:05   100 × 50   1 chú thích");
        d.mark_exported();
        assert!(!d.has_unexported_edits());
        d.undo();
        assert!(d.has_unexported_edits());
    }

    #[test]
    fn counting_continues_after_undo() {
        let mut d = document();
        assert_eq!(d.next_number(), 1);
        for _ in 0..2 {
            let n = d.next_number();
            d.edit(|e| e.annotations.push(counter(n)));
        }
        assert_eq!(d.next_number(), 3);
        d.undo();
        assert_eq!(d.next_number(), 2);
    }

    #[test]
    fn a_redaction_is_hit_only_where_nothing_else_is() {
        let mut d = document();
        let mosaic = Shape::Redact(Rect::new(0, 0, 100, 50), Redaction::Mosaic);
        d.edit(|e| {
            e.annotations.push(counter(1));
            e.annotations.push(Annotation {
                shape: mosaic,
                ..counter(1)
            });
        });
        assert_eq!(d.hit(Point { x: 10, y: 10 }, 0), Some(0));
        assert_eq!(d.hit(Point { x: 80, y: 40 }, 0), Some(1));
    }
}
