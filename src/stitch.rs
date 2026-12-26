//! Joins successive views of a vertically scrolled region.

use std::hash::{DefaultHasher, Hasher};

use crate::geometry::Rect;
use crate::image::{BYTES_PER_PIXEL, Image};

const MAX_HEIGHT: i32 = 8192;
const MAX_BYTES: usize = 96 * 1024 * 1024;
const MIN_MATCH: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    Unchanged,
    Extended,
    Gap,
    Limit,
}

pub struct Stitch {
    image: Image,
    latest_rows: Vec<RowKey>,
}

impl Stitch {
    pub fn supports(area: Rect) -> bool {
        area.height() >= MIN_MATCH as i32 * 2
            && area.height() <= MAX_HEIGHT
            && area.width() >= 16
            && area.width() as usize * area.height() as usize * BYTES_PER_PIXEL <= MAX_BYTES
    }

    pub fn new(image: Image) -> Self {
        let latest_rows = row_keys(&image);
        Self { image, latest_rows }
    }

    pub fn height(&self) -> i32 {
        self.image.height
    }

    pub fn add(&mut self, frame: &Image) -> Added {
        let rows = row_keys(frame);
        let previous = &self.latest_rows;
        if rows.len() != previous.len() || frame.width != self.image.width {
            return Added::Gap;
        }
        let movement = match movement(previous, &rows, |a, b| (a.full == b.full).then_some(a.full))
        {
            Movement::Gap => {
                match movement(previous, &rows, |a, b| (a.body == b.body).then_some(a.body)) {
                    Movement::Gap => match movement(previous, &rows, matching_bands) {
                        Movement::Still if !stationary_has_detail(previous, &rows) => Movement::Gap,
                        known => known,
                    },
                    known => known,
                }
            }
            known => known,
        };
        let (offset, matched) = match movement {
            Movement::Forward(offset, overlap) => (offset, overlap),
            Movement::Still | Movement::Backward => return Added::Unchanged,
            Movement::Gap => return Added::Gap,
        };

        let stride = frame.stride();
        let extra = offset * stride;
        let height = self.image.height + offset as i32;
        if height > MAX_HEIGHT
            || self.image.pixels.len() + extra > MAX_BYTES
            || self.image.pixels.try_reserve(extra).is_err()
        {
            return Added::Limit;
        }
        // Replace everything below the shared seam, including any fixed footer.
        let tail = self.image.height as usize - rows.len();
        self.image
            .pixels
            .truncate((tail + matched.end + offset) * stride);
        self.image
            .pixels
            .extend_from_slice(&frame.pixels[matched.end * stride..]);
        self.image.height = height;
        self.latest_rows = rows;
        Added::Extended
    }

    pub fn finish(self) -> Image {
        self.image
    }
}

const BANDS: usize = 4;

struct RowKey {
    full: u64,
    body: u64,
    bands: [u64; BANDS],
}

fn row_keys(image: &Image) -> Vec<RowKey> {
    let width = image.width as usize;
    let edge = (width / 8).clamp(2, 24) * BYTES_PER_PIXEL;
    image
        .pixels
        .chunks_exact(image.stride())
        .map(|row| {
            // Keep the full row, but also allow a match without a changing scrollbar.
            let mut body = DefaultHasher::new();
            let bands = std::array::from_fn(|i| {
                let left = width * i / BANDS * BYTES_PER_PIXEL;
                let right = width * (i + 1) / BANDS * BYTES_PER_PIXEL;
                let mut band = DefaultHasher::new();
                if i == BANDS - 1 {
                    band.write(&row[left..right - edge]);
                    body.write_u64(band.finish());
                    band.write(&row[right - edge..right]);
                } else {
                    band.write(&row[left..right]);
                    body.write_u64(band.finish());
                }
                band.finish()
            });
            let mut full = DefaultHasher::new();
            for band in bands {
                full.write_u64(band);
            }
            RowKey {
                full: full.finish(),
                body: body.finish(),
                bands,
            }
        })
        .collect()
}

fn matching_bands(a: &RowKey, b: &RowKey) -> Option<u64> {
    // Local repaints can change one strip even when the page moved as a whole.
    let mut matches = 0;
    let mut detail = 0u64;
    for (a, b) in a.bands.into_iter().zip(b.bands) {
        if a == b {
            matches += 1;
            detail = detail.rotate_left(13).wrapping_add(a);
        }
    }
    (matches >= BANDS - 1).then_some(detail)
}

fn stationary_has_detail(previous: &[RowKey], next: &[RowKey]) -> bool {
    let mut details = [None; 3];
    for detail in previous
        .iter()
        .zip(next)
        .filter_map(|(a, b)| matching_bands(a, b))
    {
        if !details.contains(&Some(detail))
            && let Some(slot) = details.iter_mut().find(|slot| slot.is_none())
        {
            *slot = Some(detail);
            if details[2].is_some() {
                return true;
            }
        }
    }
    false
}

enum Movement {
    Still,
    Forward(usize, Overlap),
    Backward,
    Gap,
}

fn movement(
    previous: &[RowKey],
    next: &[RowKey],
    matches: impl Fn(&RowKey, &RowKey) -> Option<u64> + Copy,
) -> Movement {
    let still = previous
        .iter()
        .zip(next)
        .filter(|(a, b)| matches(a, b).is_some())
        .count();
    if still == previous.len() {
        return Movement::Still;
    }
    let forward = best_overlap(previous, next, matches).filter(|(_, overlap)| overlap.hits > still);
    let reverse = best_overlap(next, previous, matches).filter(|(_, overlap)| overlap.hits > still);
    match (forward, reverse) {
        (Some((offset, overlap)), Some((_, back))) if overlap.score() > back.score() => {
            Movement::Forward(offset, overlap)
        }
        (Some((_, overlap)), Some((_, back))) if overlap.score() < back.score() => {
            Movement::Backward
        }
        (Some((offset, overlap)), None) => Movement::Forward(offset, overlap),
        (None, Some(_)) => Movement::Backward,
        _ if still >= previous.len() * 3 / 4 => Movement::Still,
        _ => Movement::Gap,
    }
}

#[derive(Default)]
struct Overlap {
    hits: usize,
    run: usize,
    end: usize,
}

impl Overlap {
    fn score(&self) -> (usize, usize) {
        (self.hits, self.run)
    }
}

fn best_overlap(
    previous: &[RowKey],
    next: &[RowKey],
    matches: impl Fn(&RowKey, &RowKey) -> Option<u64>,
) -> Option<(usize, Overlap)> {
    let min_hits = (previous.len() / 5).max(MIN_MATCH);
    let mut best: Option<(usize, Overlap)> = None;
    let mut ambiguous = false;
    for offset in 1..=previous.len().saturating_sub(min_hits) {
        let mut overlap = Overlap::default();
        let mut run = 0;
        let mut details = 0;
        let mut last_match = None;
        for (index, (a, b)) in previous[offset..].iter().zip(next).enumerate() {
            if let Some(detail) = matches(a, b) {
                if last_match != Some(detail) {
                    details += 1;
                    last_match = Some(detail);
                }
                overlap.hits += 1;
                run += 1;
                if run > overlap.run {
                    overlap.run = run;
                    overlap.end = index + 1;
                }
            } else {
                run = 0;
            }
        }
        // Flat rows alone cannot identify how far the page moved.
        if overlap.hits < min_hits || overlap.run < MIN_MATCH || details < 3 {
            continue;
        }
        match best
            .as_ref()
            .map(|(_, best)| overlap.score().cmp(&best.score()))
        {
            None | Some(std::cmp::Ordering::Greater) => {
                best = Some((offset, overlap));
                ambiguous = false;
            }
            Some(std::cmp::Ordering::Equal) => ambiguous = true,
            _ => {}
        }
    }
    best.filter(|_| !ambiguous)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(top: u8) -> Image {
        let pixels = [240, 241]
            .into_iter()
            .chain(top..top + 60)
            .chain([242, 243])
            .flat_map(|row| [row, row, row, 255].repeat(32))
            .collect();
        Image {
            width: 32,
            height: 64,
            pixels,
        }
    }

    #[test]
    fn joins_overlapping_frames_and_keeps_fixed_bars_once() {
        let mut stitch = Stitch::new(viewport(0));
        assert_eq!(stitch.add(&viewport(20)), Added::Extended);
        assert_eq!(stitch.add(&viewport(40)), Added::Extended);
        let image = stitch.finish();
        let rows: Vec<u8> = image
            .pixels
            .chunks_exact(image.stride())
            .map(|row| row[0])
            .collect();
        assert_eq!(
            rows,
            [240, 241]
                .into_iter()
                .chain(0..100)
                .chain([242, 243])
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn ignores_repeat_and_reverse_scroll_and_recovers_after_a_gap() {
        let mut stitch = Stitch::new(viewport(0));
        assert_eq!(stitch.add(&viewport(20)), Added::Extended);
        assert_eq!(stitch.add(&viewport(20)), Added::Unchanged);
        assert_eq!(stitch.add(&viewport(5)), Added::Unchanged);
        assert_eq!(stitch.add(&viewport(120)), Added::Gap);
        assert_eq!(stitch.add(&viewport(30)), Added::Extended);
        assert_eq!(stitch.finish().height, 94);
    }

    #[test]
    fn keeps_stitching_when_the_scrollbar_changes_and_the_user_rewinds() {
        let frame = |top| {
            let mut image = viewport(top);
            let stride = image.stride();
            for row in image.pixels.chunks_exact_mut(stride) {
                row[stride - 8..].fill(top);
            }
            image
        };
        let mut stitch = Stitch::new(frame(0));
        assert_eq!(stitch.add(&frame(20)), Added::Extended);
        assert_eq!(stitch.add(&frame(120)), Added::Gap);
        assert_eq!(stitch.add(&frame(10)), Added::Unchanged);
        assert_eq!(stitch.add(&frame(40)), Added::Extended);
        assert_eq!(stitch.finish().height, 104);
    }

    #[test]
    fn detects_content_that_only_changes_at_the_left_edge() {
        let narrow = |top| {
            let mut image = viewport(top);
            let stride = image.stride();
            for row in image.pixels.chunks_exact_mut(stride) {
                row[4..].fill(255);
            }
            image
        };
        let mut stitch = Stitch::new(narrow(0));
        assert_eq!(stitch.add(&narrow(20)), Added::Extended);
        assert_eq!(stitch.finish().height, 84);
    }

    #[test]
    fn stitches_the_first_scroll_when_a_side_panel_changes_appearance() {
        let mut first = viewport(0);
        let stride = first.stride();
        for row in first.pixels.chunks_exact_mut(stride) {
            row[..stride / 4].fill(220);
        }
        let mut stitch = Stitch::new(first);
        assert_eq!(stitch.add(&viewport(0)), Added::Unchanged);
        assert_eq!(stitch.add(&viewport(14)), Added::Extended);
        assert_eq!(stitch.add(&viewport(28)), Added::Extended);
        assert_eq!(stitch.finish().height, 92);
    }
}
