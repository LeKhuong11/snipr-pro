//! Joins successive views of a vertically scrolled region.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hasher};
use std::ops::Range;

use crate::config::behavior::{STITCH_MAX_BYTES, STITCH_MAX_HEIGHT};
use crate::geometry::Rect;
use crate::image::{BYTES_PER_PIXEL, Image};

const MIN_MATCH: usize = 12;
const MAX_ANCHOR_REPEATS: usize = 4;
const MAX_CANDIDATES: usize = 12;
const MAX_REWIND_CHECKPOINTS: usize = 8;
const MAX_REPAINT_ROWS: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    Unchanged,
    Extended,
    Gap,
    Limit,
}

pub struct Stitch {
    image: Image,
    /// The view that was joined last.
    latest: Image,
    latest_rows: Vec<RowKey>,
    rewind_checkpoints: VecDeque<Checkpoint>,
    steps: Vec<Step>,
    /// Rows at the bottom that were the same in every view.
    footer: usize,
}

/// One extension of the image.
struct Step {
    old_height: usize,
    offset: usize,
    /// Columns that did not scroll, such as those of a sidebar.
    fixed: Vec<Range<usize>>,
}

struct Checkpoint {
    top: i32,
    rows: Vec<RowKey>,
}

impl Stitch {
    pub fn supports(area: Rect) -> bool {
        area.height() >= MIN_MATCH as i32 * 2
            && area.height() <= STITCH_MAX_HEIGHT
            && area.width() >= 16
            && area.width() as usize * area.height() as usize * BYTES_PER_PIXEL <= STITCH_MAX_BYTES
    }

    pub fn new(image: Image) -> Self {
        let latest_rows = row_keys(&image);
        Self {
            footer: image.height as usize,
            latest: image.clone(),
            image,
            latest_rows,
            rewind_checkpoints: VecDeque::new(),
            steps: Vec::new(),
        }
    }

    pub fn height(&self) -> i32 {
        self.image.height
    }

    pub fn add(&mut self, frame: &Image) -> Added {
        self.add_frame(frame, false)
    }

    pub fn add_during_hover(&mut self, frame: &Image) -> Added {
        self.add_frame(frame, true)
    }

    fn add_frame(&mut self, frame: &Image, allow_repaint: bool) -> Added {
        // Much cheaper than hashing, and the usual case while nothing scrolls.
        if *frame == self.latest {
            return Added::Unchanged;
        }
        let rows = row_keys(frame);
        let previous = &self.latest_rows;
        if rows.len() != previous.len() || frame.width != self.image.width {
            return Added::Gap;
        }
        let movement = [
            RowMatch::Full,
            RowMatch::Body,
            RowMatch::Bands,
            RowMatch::BandPair(1),
            RowMatch::BandPair(0),
            RowMatch::BandPair(2),
        ]
        .into_iter()
        .map(|kind| movement(previous, &rows, kind))
        .find(|movement| !matches!(movement, Movement::Gap))
        .unwrap_or(Movement::Gap);
        let (offset, matched) = match movement {
            Movement::Forward(offset, overlap) => (offset, overlap),
            Movement::Still | Movement::Backward => return Added::Unchanged,
            Movement::Gap if allow_repaint && localized_repaint(previous, &rows) => {
                return Added::Unchanged;
            }
            Movement::Gap if self.matches_joined_content(&rows) => return Added::Unchanged,
            Movement::Gap => return Added::Gap,
        };

        let stride = frame.stride();
        let extra = offset * stride;
        let height = self.image.height + offset as i32;
        if height > STITCH_MAX_HEIGHT
            || self.image.pixels.len() + extra > STITCH_MAX_BYTES
            || self.image.pixels.try_reserve(extra).is_err()
        {
            return Added::Limit;
        }
        let footer = previous
            .iter()
            .rev()
            .zip(rows.iter().rev())
            .take_while(|(a, b)| a.full == b.full)
            .count();
        let fixed = fixed_columns(&self.latest, frame, offset);
        // Replace everything below the shared seam, including any fixed footer. Fixed
        // columns keep what they already show; `finish` completes them.
        let old_height = self.image.height as usize;
        let shift = old_height - rows.len() + offset;
        for y in matched.end..rows.len() - offset {
            let mut from = 0;
            for keep in &fixed {
                copy_cells(&mut self.image, y + shift, frame, y, from..keep.start);
                from = keep.end;
            }
            let rest = from..frame.width as usize;
            copy_cells(&mut self.image, y + shift, frame, y, rest);
        }
        self.image
            .pixels
            .extend_from_slice(&frame.pixels[(rows.len() - offset) * stride..]);
        self.footer = self.footer.min(footer);
        self.latest.clone_from(frame);
        self.steps.push(Step {
            old_height,
            offset,
            fixed,
        });
        let checkpoint_top = self.image.height - frame.height;
        self.image.height = height;
        let previous = std::mem::replace(&mut self.latest_rows, rows);
        // Keep overlapping checkpoints so older joined content can be recognized on rewind.
        if self
            .rewind_checkpoints
            .back()
            .is_none_or(|last| checkpoint_top - last.top >= frame.height / 2)
        {
            if self.rewind_checkpoints.len() == MAX_REWIND_CHECKPOINTS {
                self.rewind_checkpoints.pop_front();
            }
            self.rewind_checkpoints.push_back(Checkpoint {
                top: checkpoint_top,
                rows: previous,
            });
        }
        Added::Extended
    }

    fn matches_joined_content(&self, rows: &[RowKey]) -> bool {
        let latest_top = self.image.height - rows.len() as i32;
        self.rewind_checkpoints.iter().rev().any(|checkpoint| {
            // Rewind matches can clear the warning but never change the stitched image.
            [RowMatch::Full, RowMatch::Body].into_iter().any(|kind| {
                match movement(&checkpoint.rows, rows, kind) {
                    Movement::Still | Movement::Backward => true,
                    Movement::Forward(offset, _) => checkpoint.top + offset as i32 <= latest_top,
                    Movement::Gap => false,
                }
            })
        })
    }

    pub fn finish(mut self) -> Image {
        if self.steps.is_empty() {
            return self.image;
        }
        let body = 0..self.latest.height as usize - self.footer;
        let mut backgrounds = HashMap::new();
        for step in &self.steps {
            let top = step.old_height - self.footer;
            for x in step.fixed.iter().cloned().flatten() {
                let color = *backgrounds
                    .entry(x)
                    .or_insert_with(|| most_common_color(&self.latest, x, body.clone()));
                for y in top..top + step.offset {
                    let at = y * self.image.stride() + x * BYTES_PER_PIXEL;
                    self.image.pixels[at..at + BYTES_PER_PIXEL].copy_from_slice(&color);
                }
            }
        }
        // The footer may have been covered by the columns just filled.
        let footer = self.footer * self.image.stride();
        let (to, from) = (self.image.pixels.len(), self.latest.pixels.len());
        self.image.pixels[to - footer..].copy_from_slice(&self.latest.pixels[from - footer..]);
        self.image
    }
}

fn copy_cells(to: &mut Image, to_y: usize, from: &Image, from_y: usize, columns: Range<usize>) {
    let cells = |y: usize| {
        let row = y * from.stride();
        row + columns.start * BYTES_PER_PIXEL..row + columns.end * BYTES_PER_PIXEL
    };
    to.pixels[cells(to_y)].copy_from_slice(&from.pixels[cells(from_y)]);
}

/// The columns that stayed in place while the rest moved up by `offset` rows.
fn fixed_columns(previous: &Image, next: &Image, offset: usize) -> Vec<Range<usize>> {
    let width = next.width as usize;
    let row = |image: &'_ Image, y: usize| {
        let start = y * image.stride();
        start..start + image.stride()
    };
    let changed = |y: &usize| previous.pixels[row(previous, *y)] != next.pixels[row(next, *y)];
    let mut rows = 0..next.height as usize;
    // Bars above and below the scrolling part say nothing about their columns.
    let (Some(top), Some(bottom)) = (rows.clone().find(changed), rows.rfind(changed)) else {
        return Vec::new();
    };
    // For each column, how many pixels contradict "stayed" and "scrolled".
    let mut contradictions = vec![(0u32, 0u32); width];
    let count = |before: &[u8], after: &[u8], add: &mut dyn FnMut(usize)| {
        let cells = before.as_chunks::<BYTES_PER_PIXEL>().0.iter();
        for (x, (a, b)) in cells
            .zip(after.as_chunks::<BYTES_PER_PIXEL>().0)
            .enumerate()
        {
            if a != b {
                add(x);
            }
        }
    };
    for y in top..=bottom {
        let after = &next.pixels[row(next, y)];
        let before = &previous.pixels[row(previous, y)];
        count(before, after, &mut |x| contradictions[x].0 += 1);
        if y + offset <= bottom {
            let before = &previous.pixels[row(previous, y + offset)];
            count(before, after, &mut |x| contradictions[x].1 += 1);
        }
    }
    let mut fixed: Vec<Range<usize>> = Vec::new();
    for (x, (stayed, scrolled)) in contradictions.into_iter().enumerate() {
        // Clearly more, so that an animation in scrolling content does not count.
        if scrolled > stayed * 2 {
            match fixed.last_mut() {
                Some(last) if last.end == x => last.end += 1,
                _ => fixed.push(x..x + 1),
            }
        }
    }
    fixed
}

fn most_common_color(image: &Image, x: usize, rows: Range<usize>) -> [u8; BYTES_PER_PIXEL] {
    let cells = image.pixels.as_chunks::<BYTES_PER_PIXEL>().0;
    let mut colors: Vec<_> = rows.map(|y| cells[y * image.width as usize + x]).collect();
    colors.sort_unstable();
    colors
        .chunk_by(|a, b| a == b)
        .max_by_key(|same| same.len())
        .map_or([255; BYTES_PER_PIXEL], |same| same[0])
}

const BANDS: usize = 4;

struct RowKey {
    full: u64,
    body: u64,
    bands: [u64; BANDS],
}

fn localized_repaint(previous: &[RowKey], next: &[RowKey]) -> bool {
    let mut changed = previous
        .iter()
        .zip(next)
        .enumerate()
        .filter_map(|(y, (a, b))| (a.full != b.full).then_some(y));
    let Some(top) = changed.next() else {
        return false;
    };
    let bottom = changed.next_back().unwrap_or(top) + 1;
    if bottom - top > (previous.len() / 8).min(MAX_REPAINT_ROWS) {
        return false;
    }

    if overlap(previous, next, RowMatch::Full).details >= MIN_MATCH {
        return true;
    }
    let above = top.checked_sub(1).and_then(|y| previous.get(y));
    let below = previous.get(bottom);
    let Some(background) = above.or(below) else {
        return false;
    };
    // A sparse control can change color in place, but disappearing content is still a gap.
    previous[top..bottom]
        .iter()
        .zip(&next[top..bottom])
        .filter(|(a, b)| a.full != b.full && a.full != background.full && b.full != background.full)
        .take(3)
        .count()
        == 3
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

#[derive(Clone, Copy)]
enum RowMatch {
    Full,
    Body,
    Bands,
    BandPair(usize),
}

impl RowMatch {
    fn keys(self, row: &RowKey) -> &[u64] {
        match self {
            Self::Full => std::slice::from_ref(&row.full),
            Self::Body => std::slice::from_ref(&row.body),
            Self::Bands => &row.bands,
            Self::BandPair(left) => &row.bands[left..left + 2],
        }
    }

    fn matching(self, a: &RowKey, b: &RowKey) -> Option<u64> {
        match self {
            Self::Full => (a.full == b.full).then_some(a.full),
            Self::Body => (a.body == b.body).then_some(a.body),
            Self::Bands => matching_bands(a, b),
            Self::BandPair(_) => {
                let keys = self.keys(a);
                (keys == self.keys(b)).then_some(keys[0].rotate_left(13) ^ keys[1])
            }
        }
    }
}

enum Movement {
    Still,
    Forward(usize, Overlap),
    Backward,
    Gap,
}

fn movement(previous: &[RowKey], next: &[RowKey], kind: RowMatch) -> Movement {
    let still = overlap(previous, next, kind);
    let approximate = matches!(kind, RowMatch::Bands);
    if !approximate && still.hits == previous.len() {
        // An unchanged strip may be a sidebar, not the scrolling content.
        return if matches!(kind, RowMatch::BandPair(_)) {
            Movement::Gap
        } else {
            Movement::Still
        };
    }
    let mut aligned = previous.iter().zip(next);
    let first_change = aligned.position(|(a, b)| kind.matching(a, b).is_none());
    let stationary_score = first_change.map_or_else(
        || still.score(),
        |top| {
            // Fixed browser chrome can have more detail than the page being scrolled.
            let bottom = aligned
                .rposition(|(a, b)| kind.matching(a, b).is_none())
                .map_or(top + 1, |last| top + last + 2);
            overlap(&previous[top..bottom], &next[top..bottom], kind).score()
        },
    );
    let min_hits = (previous.len() / 5).max(MIN_MATCH);
    let mut best = None::<(isize, Overlap)>;
    let mut ambiguous = false;
    for offset in candidates(previous, next, kind, min_hits) {
        let matched = if offset > 0 {
            overlap(&previous[offset as usize..], next, kind)
        } else {
            overlap(previous, &next[offset.unsigned_abs()..], kind)
        };
        if matched.hits < min_hits
            || matched.run < MIN_MATCH
            || matched.details < 3
            || matched.score() <= stationary_score
        {
            continue;
        }
        match best
            .as_ref()
            .map(|(_, best)| matched.score().cmp(&best.score()))
        {
            None | Some(std::cmp::Ordering::Greater) => {
                best = Some((offset, matched));
                ambiguous = false;
            }
            Some(std::cmp::Ordering::Equal) => ambiguous = true,
            _ => {}
        }
    }
    match best {
        Some((offset, matched)) if !ambiguous && offset > 0 => {
            Movement::Forward(offset as usize, matched)
        }
        Some(_) if !ambiguous => Movement::Backward,
        None if approximate && still.hits >= previous.len() * 3 / 4 && still.details >= 3 => {
            Movement::Still
        }
        _ => Movement::Gap,
    }
}

#[derive(Default)]
struct Overlap {
    hits: usize,
    run: usize,
    end: usize,
    details: usize,
}

impl Overlap {
    fn score(&self) -> (usize, usize, usize) {
        // Long flat stretches must not outweigh matching content.
        (self.details, self.hits, self.run)
    }
}

fn overlap(previous: &[RowKey], next: &[RowKey], kind: RowMatch) -> Overlap {
    let mut overlap = Overlap::default();
    let mut run = 0;
    let mut last_match = None;
    for (index, (a, b)) in previous.iter().zip(next).enumerate() {
        if let Some(detail) = kind.matching(a, b) {
            if last_match != Some(detail) {
                overlap.details += 1;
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
    overlap
}

fn candidates(previous: &[RowKey], next: &[RowKey], kind: RowMatch, min_hits: usize) -> Vec<isize> {
    let offsets = ranked_offsets(previous, next, kind, min_hits, false);
    if offsets.is_empty() {
        // Adjacent changes can identify a shift even when every row repeats.
        return ranked_offsets(previous, next, kind, min_hits, true);
    }
    offsets
}

fn ranked_offsets(
    previous: &[RowKey],
    next: &[RowKey],
    kind: RowMatch,
    min_hits: usize,
    transitions: bool,
) -> Vec<isize> {
    let reach = previous.len().saturating_sub(min_hits);
    let mut votes = vec![0usize; reach * 2 + 1];
    let mut index = HashMap::new();
    // Frequent keys are mainly background or repeated decoration. Ignore them as anchors.
    for band in 0..kind.keys(&previous[0]).len() {
        let anchor = |rows: &[RowKey], at: usize| {
            let key = kind.keys(&rows[at])[band];
            if !transitions {
                return Some((key, key));
            }
            let before = kind.keys(rows.get(at.checked_sub(1)?)?)[band];
            (before != key).then_some((before, key))
        };
        index.clear();
        for at in 0..previous.len() {
            let Some(key) = anchor(previous, at) else {
                continue;
            };
            let (positions, count) = index.entry(key).or_insert(([0; MAX_ANCHOR_REPEATS], 0));
            if *count < positions.len() {
                positions[*count] = at;
            }
            *count += 1;
        }
        for at in 0..next.len() {
            if let Some(key) = anchor(next, at)
                && let Some((positions, count)) = index.get(&key)
                && *count <= positions.len()
            {
                for &before in &positions[..*count] {
                    let offset = before as isize - at as isize;
                    if offset != 0 && offset.unsigned_abs() <= reach {
                        votes[(offset + reach as isize) as usize] += 1;
                    }
                }
            }
        }
    }
    let mut ranked: Vec<_> = votes
        .into_iter()
        .enumerate()
        .filter(|&(_, count)| count >= 2)
        .collect();
    ranked.sort_unstable_by_key(|&(_, count)| std::cmp::Reverse(count));
    if let Some(&(_, cutoff)) = ranked.get(MAX_CANDIDATES) {
        // Do not pick an arbitrary shift from an unresolved tie at the cutoff.
        ranked.retain(|&(_, count)| count > cutoff);
    }
    ranked
        .into_iter()
        .map(|(at, _)| at as isize - reach as isize)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stitches_wide_frames_with_fixed_side_columns() {
        let frame = |top: u8| Image {
            width: 64,
            height: 80,
            pixels: (0..80)
                .flat_map(|row| {
                    [row + 100, row + top, row + top, row + 100]
                        .into_iter()
                        .flat_map(|shade| [shade, shade, shade, 255].repeat(16))
                })
                .collect(),
        };
        let mut stitch = Stitch::new(frame(0));
        assert_eq!(stitch.add(&frame(4)), Added::Extended);
        assert_eq!(stitch.add(&frame(0)), Added::Unchanged);
        let image = stitch.finish();
        assert_eq!(image.height, 84);
        for (row, pixels) in image.pixels.chunks_exact(image.stride()).enumerate() {
            assert_eq!(pixels[16 * BYTES_PER_PIXEL], row as u8);
        }
    }

    #[test]
    fn fixed_browser_chrome_does_not_outscore_scrolling_content() {
        let content: Vec<_> = [10, 20, 10, 30, 20, 40, 30, 10, 40, 20]
            .into_iter()
            .flat_map(|row| [row; 8])
            .collect();
        let frame = |top: usize, len: usize| Image {
            width: 32,
            height: (112 + len) as i32,
            pixels: (64..176)
                .take(96)
                .chain(content[top..top + len].iter().copied())
                .chain(160..176)
                .flat_map(|row| [row, row, row, 255].repeat(32))
                .collect(),
        };
        let mut stitch = Stitch::new(frame(0, 64));
        assert_eq!(stitch.add(&frame(4, 64)), Added::Extended);
        assert_eq!(stitch.add(&frame(0, 64)), Added::Unchanged);
        assert_eq!(stitch.finish().pixels, frame(0, 68).pixels);
    }

    #[test]
    fn stitches_a_small_scroll_when_each_row_repeats() {
        let pixels: Vec<u8> = [10, 20, 10, 30, 20, 40, 30, 10, 40, 20, 30, 40]
            .into_iter()
            .flat_map(|row| [row, row, row, 255].repeat(32 * 8))
            .collect();
        let stride = 32 * BYTES_PER_PIXEL;
        let frame = |top: usize| Image {
            width: 32,
            height: 80,
            pixels: pixels[top * stride..(top + 80) * stride].to_vec(),
        };
        let mut stitch = Stitch::new(frame(0));
        assert_eq!(stitch.add(&frame(4)), Added::Extended);
        assert_eq!(stitch.add(&frame(0)), Added::Unchanged);
        assert_eq!(stitch.finish().pixels, pixels[..84 * stride]);
    }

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
    fn rewinding_past_the_last_view_does_not_keep_reporting_a_gap() {
        let mut stitch = Stitch::new(viewport(0));
        for offset in [20, 40, 60, 80] {
            assert_eq!(stitch.add(&viewport(offset)), Added::Extended);
        }
        assert_eq!(stitch.add(&viewport(150)), Added::Gap);
        for offset in [5, 12, 24, 40, 60, 80] {
            assert_eq!(
                stitch.add(&viewport(offset)),
                Added::Unchanged,
                "offset {offset}"
            );
        }
        assert_eq!(stitch.add(&viewport(95)), Added::Extended);
        assert_eq!(stitch.finish().height, 159);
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

    #[test]
    fn sparse_content_is_not_confused_with_a_stationary_frame() {
        let frame = |top| Image {
            width: 32,
            height: 1080,
            pixels: (top..top + 1080)
                .flat_map(|y| {
                    let value = if (540..552).contains(&y) {
                        (y - 540) as u8
                    } else {
                        255
                    };
                    [value, value, value, 255].repeat(32)
                })
                .collect(),
        };
        let mut stitch = Stitch::new(frame(0));
        assert_eq!(stitch.add(&frame(120)), Added::Extended);
        assert_eq!(stitch.height(), 1200);
        assert_eq!(stitch.add(&frame(800)), Added::Gap);
        assert_eq!(stitch.height(), 1200);
    }

    #[test]
    fn a_local_repaint_is_only_ignored_in_hover_mode() {
        let frame = |button| Image {
            width: 32,
            height: 540,
            pixels: (0..540)
                .flat_map(|y| {
                    let value = if (200..232).contains(&y) { button } else { 255 };
                    [value, value, value, 255].repeat(32)
                })
                .collect(),
        };
        let mut stitch = Stitch::new(frame(100));
        assert_eq!(stitch.add_during_hover(&frame(130)), Added::Unchanged);
        assert_eq!(stitch.add(&frame(130)), Added::Gap);
        assert_eq!(stitch.height(), 540);
        assert_eq!(stitch.add(&frame(255)), Added::Gap);
    }

    const PANEL: u8 = 220;

    /// Side panels with a few marks on a plain background, around scrolling content.
    /// The last `footer` rows are a bar across the whole width.
    fn with_side_panels(top: usize, panel_top: usize, footer: usize) -> Image {
        const HEIGHT: usize = 80;
        let panel = |y: usize| match y + panel_top {
            y if y % 20 < 6 => y as u8,
            _ => PANEL,
        };
        Image {
            width: 64,
            height: HEIGHT as i32,
            pixels: (0..HEIGHT)
                .flat_map(|y| {
                    let shades = if y >= HEIGHT - footer {
                        [250 + (y % 4) as u8; 4]
                    } else {
                        let content = (top + y) as u8;
                        [panel(y), content, content, panel(y)]
                    };
                    shades
                        .into_iter()
                        .flat_map(|shade| [shade, shade, shade, 255].repeat(16))
                })
                .collect(),
        }
    }

    fn column(image: &Image, x: usize) -> Vec<u8> {
        let rows = image.pixels.chunks_exact(image.stride());
        rows.map(|row| row[x * BYTES_PER_PIXEL]).collect()
    }

    #[test]
    fn panels_that_do_not_scroll_appear_once() {
        let first = with_side_panels(0, 0, 0);
        let mut stitch = Stitch::new(first.clone());
        for top in [10, 25, 60] {
            assert_eq!(stitch.add(&with_side_panels(top, 0, 0)), Added::Extended);
        }
        let image = stitch.finish();
        assert_eq!(column(&image, 20), (0..140).collect::<Vec<u8>>());
        for x in [0, 15, 48, 63] {
            let mut expected = column(&first, x);
            expected.resize(140, PANEL);
            assert_eq!(column(&image, x), expected, "column {x}");
        }
    }

    #[test]
    fn a_fixed_footer_stays_whole_below_panels_that_do_not_scroll() {
        let first = with_side_panels(0, 0, 8);
        let mut stitch = Stitch::new(first.clone());
        // The first step is shorter than the footer.
        for top in [5, 25, 30] {
            assert_eq!(stitch.add(&with_side_panels(top, 0, 8)), Added::Extended);
        }
        let image = stitch.finish();
        let footer = &column(&first, 0)[72..];
        for x in [0, 20, 63] {
            let mut expected = column(&first, x)[..72].to_vec();
            if x == 20 {
                expected.extend(72..102);
            } else {
                expected.resize(102, PANEL);
            }
            expected.extend(footer);
            assert_eq!(column(&image, x), expected, "column {x}");
        }
    }

    #[test]
    fn panels_that_stop_scrolling_are_not_repeated_from_then_on() {
        let mut stitch = Stitch::new(with_side_panels(0, 0, 0));
        // They move along for 10 rows, then stick.
        for (top, panel_top) in [(10, 10), (30, 10), (50, 10)] {
            assert_eq!(
                stitch.add(&with_side_panels(top, panel_top, 0)),
                Added::Extended
            );
        }
        let image = stitch.finish();
        let mut expected = column(&with_side_panels(0, 0, 0), 0)[..10].to_vec();
        expected.extend(column(&with_side_panels(0, 10, 0), 0));
        expected.resize(130, PANEL);
        assert_eq!(column(&image, 0), expected);
        assert_eq!(column(&image, 20), (0..130).collect::<Vec<u8>>());
    }
}
