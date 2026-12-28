//! The latest images with their annotations, so they can be edited again.
//! They live in memory only and are gone when the app quits.

use std::rc::Rc;

use crate::config::behavior::{RECENT_LIMIT, RECENT_MAX_BYTES};
use crate::document::Document;
use crate::image::Image;

/// Newest first. A document leaves the list while an editor has it open, so new
/// captures cannot push it out.
#[derive(Default)]
pub struct Recent {
    documents: Vec<Document>,
}

impl Recent {
    pub fn add(&mut self, document: Document) {
        self.documents.insert(0, document);
        let mut bytes = 0;
        let kept = self.documents.iter().take_while(|d| {
            bytes += d.image.pixels.len();
            bytes <= RECENT_MAX_BYTES
        });
        // The newest one stays even if it is over the limit on its own.
        let kept = kept.count().clamp(1, RECENT_LIMIT);
        self.documents.truncate(kept);
    }

    pub fn take(&mut self, index: usize) -> Option<Document> {
        (index < self.documents.len()).then(|| self.documents.remove(index))
    }

    pub fn take_image(&mut self, image: &Rc<Image>) -> Option<Document> {
        let index = self
            .documents
            .iter()
            .position(|d| Rc::ptr_eq(&d.image, image));
        self.take(index?)
    }

    pub fn labels(&self) -> Vec<String> {
        self.documents.iter().map(Document::label).collect()
    }

    pub fn has_unexported_edits(&self) -> bool {
        self.documents.iter().any(Document::has_unexported_edits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(width: i32) -> Document {
        let image = Image {
            width,
            height: 1,
            pixels: vec![0; width as usize * 4],
        };
        Document::new(Rc::new(image), "09:05".into())
    }

    fn widths(recent: &Recent) -> Vec<i32> {
        recent.documents.iter().map(|d| d.image.width).collect()
    }

    #[test]
    fn the_sixth_image_pushes_out_the_oldest() {
        let mut recent = Recent::default();
        (1..=6).for_each(|width| recent.add(document(width)));
        assert_eq!(widths(&recent), [6, 5, 4, 3, 2]);
    }

    #[test]
    fn large_images_push_out_older_ones_sooner() {
        let half = RECENT_MAX_BYTES / 4 / 2;
        let mut recent = Recent::default();
        recent.add(document(1));
        recent.add(document(half as i32));
        recent.add(document(half as i32));
        assert_eq!(widths(&recent), [half as i32; 2]);
        recent.add(document(half as i32 * 3));
        assert_eq!(widths(&recent), [half as i32 * 3]);
    }

    #[test]
    fn an_open_image_is_not_pushed_out_and_returns_to_the_front() {
        let mut recent = Recent::default();
        recent.add(document(1));
        let open = recent.take(0).unwrap();
        (2..=7).for_each(|width| recent.add(document(width)));
        recent.add(open);
        assert_eq!(widths(&recent), [1, 7, 6, 5, 4]);
        assert!(recent.take(5).is_none());
    }

    #[test]
    fn an_image_is_found_by_identity() {
        let mut recent = Recent::default();
        (1..=3).for_each(|width| recent.add(document(width)));
        let image = recent.documents[1].image.clone();
        assert_eq!(recent.take_image(&image).unwrap().image.width, 2);
        assert!(recent.take_image(&image).is_none());
        assert_eq!(widths(&recent), [3, 1]);
    }
}
