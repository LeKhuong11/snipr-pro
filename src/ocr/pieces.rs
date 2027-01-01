//! Finds the separate pieces of text in a picture and puts them below each
//! other, so that Tesseract mixes up neither columns nor text and photos.

use std::slice;

use super::prepare::fits_enlarged;
use super::zeros::remove_slashes;
use crate::geometry::Rect;

/// Neighboring pixels that differ by more than this, of 255, form an edge.
const EDGE: u8 = 24;
/// In pixels. Shapes outside these heights do not tell how high the letters are.
const LETTER_HEIGHTS: std::ops::RangeInclusive<i32> = 6..=60;
/// Shapes this many letters high are not text, but never below `MIN_BIG`.
const BIG: i32 = 4;
const MIN_BIG: i32 = 48;
/// A big shape is a photo when more than this part of it is edges, not counting
/// straight ones, which are those of frames and tables with text in them.
const PHOTO_EDGES: f32 = 0.12;
/// In pixels. Longer than the strokes of most letters.
const STRAIGHT_EDGE: usize = 24;
/// Shapes wider than this many letters are lines when they are flat, and frames
/// when less than this part of their edges is not straight.
const LINE_WIDTH: i32 = 3;
const LINE_HEIGHT: i32 = 4;
const FRAME_UNEVEN: f32 = 0.25;
/// In pixels. The lines that show how far code is indented are at most this wide.
const GUIDE_WIDTH: i32 = 3;
/// In letter heights: how long they are at least, and the empty space on each side.
const GUIDE_LENGTH: f32 = 1.5;
const GUIDE_LEFT: f32 = 2.0;
const GUIDE_RIGHT: f32 = 1.0;
/// Lines shorter than this may be the sign `|`, which has text closer behind it.
const SURE_GUIDE_LENGTH: f32 = 3.0;
const SHORT_GUIDE_RIGHT: f32 = 2.5;
/// In letter heights. Words further apart are in different pieces.
const WORD_GAP: f32 = 1.0;
/// The same for letters in different parts. Columns of Japanese are often closer
/// than words are.
const LETTER_GAP: f32 = 0.35;
const MIN_GAP: f32 = 2.0;
const MIN_WIDTH: i32 = 2;
const MIN_HEIGHT: i32 = 5;
/// How many of the last rows a piece may belong to.
const ROWS_BACK: usize = 6;

/// Kept around a piece, as far as the picture reaches.
const PADDING: i32 = 2;
/// White space between pieces, and beside them.
const BETWEEN: i32 = 8;
const BESIDE: i32 = 10;
/// Pieces less than this many times as wide as they are high are short.
const SHORT: f32 = 4.0;
/// Space between pieces in a row, in heights. With more, Tesseract reads them as
/// if each was alone.
const COMPANY_GAP: f32 = 0.6;
/// In pixels. Large pictures become several sheets, which are read at the same time.
const SHEET_SIZE: i32 = 1_000_000;
const WHITE: u8 = 255;
const DARK_BELOW: u8 = 128;
/// Shades that are counted as one when looking for the background.
const SHADES: u8 = 8;

/// A grey picture, one byte per pixel.
pub struct Grey {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// A group of touching pixels.
struct Shape {
    area: Rect,
    pixels: usize,
    /// How many of its pixels are not part of a long straight edge.
    uneven: usize,
}

/// Words that follow each other in a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub area: Rect,
    /// The areas of its words, from left to right.
    pub parts: Vec<Rect>,
}

/// The pieces of text, row by row and from left to right. Removes the lines from
/// `grey` that show how far code is indented: they touch letters and look like `|`.
pub fn find(grey: &mut Grey) -> Vec<Vec<Piece>> {
    let width = grey.width as usize;
    let mut shapes = edge_shapes(grey);
    let Some(letter) = letter_height(&shapes) else {
        return Vec::new();
    };
    if remove_guides(grey, letter) {
        shapes = edge_shapes(grey);
    }

    let mut text = vec![false; grey.pixels.len()];
    for area in text_shapes(&shapes, letter) {
        for y in area.top..area.bottom {
            let row = y as usize * width;
            text[row + area.left as usize..row + area.right as usize].fill(true);
        }
    }
    let mut parts = areas(&mut text, width, letter, LETTER_GAP);
    parts.sort_by_key(|part| part.left);
    let with_parts = |area: Rect| {
        let is_inside = |part: &&Rect| area.contains(part.center());
        let parts = parts.iter().filter(is_inside).copied().collect();
        Piece { area, parts }
    };
    let rows = to_rows(areas(&mut text, width, letter, WORD_GAP));
    let row = |row: Vec<Rect>| row.into_iter().map(with_parts).collect();
    rows.into_iter().map(row).collect()
}

fn edge_shapes(grey: &Grey) -> Vec<Shape> {
    let edges = edges(grey);
    let mut uneven = edges.clone();
    remove_straight(&mut uneven, grey);
    shapes(&edges, grey.width as usize, &uneven)
}

fn letter_height(shapes: &[Shape]) -> Option<i32> {
    let mut heights: Vec<i32> = shapes.iter().map(|s| s.area.height()).collect();
    heights.retain(|height| LETTER_HEIGHTS.contains(height));
    heights.sort_unstable();
    heights.get(heights.len() / 2).copied()
}

/// Returns whether there were any. Goes from left to right, as removing one makes
/// the space that the next one needs.
fn remove_guides(grey: &mut Grey, letter: i32) -> bool {
    let mut has_any = false;
    for x in 1..grey.width {
        let mut y = 0;
        while y < grey.height {
            let Some(line) = upright_line(grey, x, y) else {
                y += 1;
                continue;
            };
            y = line.bottom;
            if is_guide(grey, &line, letter) {
                has_any = true;
                for y in line.top..line.bottom {
                    let row = (y * grey.width) as usize;
                    let background = grey.pixels[row + x as usize - 1];
                    grey.pixels[row + x as usize..row + line.right as usize].fill(background);
                }
            }
        }
    }
    has_any
}

/// The thin upright line of one shade that starts here.
fn upright_line(grey: &Grey, x: i32, top: i32) -> Option<Rect> {
    let at = |x: i32, y: i32| (y * grey.width + x) as usize;
    if !differ(grey, at(x - 1, top), at(x, top)) {
        return None;
    }
    let last = (x + GUIDE_WIDTH).min(grey.width - 1);
    let right = (x + 1..=last).find(|&right| differ(grey, at(x, top), at(right, top)))?;
    let goes_on = |y: &i32| {
        !differ(grey, at(x, top), at(x, *y))
            && differ(grey, at(x - 1, *y), at(x, *y))
            && differ(grey, at(right - 1, *y), at(right, *y))
    };
    let length = (top..grey.height).take_while(goes_on).count() as i32;
    // None at all when the shade changes little by little.
    (length > 0).then(|| Rect::new(x, top, right, top + length))
}

/// Text may be close to a part of the line, but not to all of it.
fn is_guide(grey: &Grey, line: &Rect, letter: i32) -> bool {
    let reach = |space: f32| (letter as f32 * space) as i32;
    if line.height() < reach(GUIDE_LENGTH) {
        return false;
    }
    let is_same = |x: i32, y: i32| {
        let own = (line.top * grey.width + line.left) as usize;
        (0..grey.width).contains(&x) && !differ(grey, own, (y * grey.width + x) as usize)
    };
    // The frame of a table turns to the side at the end of a line.
    let turns = |y: i32| {
        (0..grey.height).contains(&y)
            && ((1..=letter).all(|by| is_same(line.left - by, y))
                || (0..letter).all(|by| is_same(line.right + by, y)))
    };
    let has_free_part = |length: f32, right: f32| {
        let is_free = |y: i32| {
            is_empty(grey, line.left - reach(GUIDE_LEFT), line.left, y)
                && is_empty(grey, line.right, line.right + reach(right), y)
        };
        let mut free = 0;
        (line.top..line.bottom).any(|y| {
            free = if is_free(y) { free + 1 } else { 0 };
            free >= reach(length)
        })
    };
    !turns(line.top - 1)
        && !turns(line.bottom)
        && (has_free_part(SURE_GUIDE_LENGTH, GUIDE_RIGHT)
            || has_free_part(GUIDE_LENGTH, SHORT_GUIDE_RIGHT))
}

/// Whether nothing stands out in this part of a row, as far as the picture reaches.
fn is_empty(grey: &Grey, left: i32, right: i32, y: i32) -> bool {
    let row = y * grey.width;
    let (first, last) = (left.max(0), right.min(grey.width) - 1);
    (first..last).all(|x| !differ(grey, (row + x) as usize, (row + x + 1) as usize))
}

/// The areas of text that has no gaps wider than `gap`, in letter heights. Fills
/// the narrower ones in `text`.
fn areas(text: &mut [bool], width: usize, letter: i32, gap: f32) -> Vec<Rect> {
    let gap = (letter as f32 * gap).round().max(MIN_GAP) as i32;
    fill_gaps(text, width, gap as usize);
    let shapes = shapes(text, width, text);
    let mut areas: Vec<Rect> = shapes.iter().map(|shape| shape.area).collect();
    areas.retain(|area| area.width() >= MIN_WIDTH);
    areas.sort_by_key(|area| (area.top + area.bottom, area.left));
    let mut areas = join(areas, letter, gap);
    areas.retain(|area| area.height() * 2 >= letter && area.height() >= MIN_HEIGHT);
    areas
}

fn differ(grey: &Grey, a: usize, b: usize) -> bool {
    grey.pixels[a].abs_diff(grey.pixels[b]) > EDGE
}

fn edges(grey: &Grey) -> Vec<bool> {
    let width = grey.width as usize;
    let mut edges = vec![false; grey.pixels.len()];
    for i in 0..edges.len() {
        let right = ((i + 1) % width != 0).then_some(i + 1);
        let below = Some(i + width).filter(|&below| below < edges.len());
        for next in [right, below].into_iter().flatten() {
            if differ(grey, i, next) {
                edges[i] = true;
                edges[next] = true;
            }
        }
    }
    edges
}

/// Clears the long edges that run straight across or down.
fn remove_straight(edges: &mut [bool], grey: &Grey) {
    let (width, height) = (grey.width as usize, grey.height as usize);
    // The step along an edge, the one to its other side, and how many of each.
    for (along, across, length, count) in [(1, width, width, height), (width, 1, height, width)] {
        for start in (0..count.saturating_sub(1)).map(|line| line * across) {
            let mut run = 0;
            for i in 0..=length {
                let at = start + i * along;
                let is_edge = i < length && differ(grey, at, at + across);
                if is_edge && run > 0 && !differ(grey, at - along, at) {
                    run += 1;
                    continue;
                }
                if run >= STRAIGHT_EDGE {
                    for at in (1..=run).map(|back| at - back * along) {
                        edges[at] = false;
                        edges[at + across] = false;
                    }
                }
                run = usize::from(is_edge);
            }
        }
    }
}

fn shapes(mask: &[bool], width: usize, uneven: &[bool]) -> Vec<Shape> {
    let height = mask.len() / width;
    let mut is_new = mask.to_vec();
    let mut shapes = Vec::new();
    let mut waiting = Vec::new();
    for start in 0..mask.len() {
        if !std::mem::take(&mut is_new[start]) {
            continue;
        }
        waiting.push(start);
        let mut area = pixel_area(start, width);
        let (mut pixels, mut uneven_pixels) = (0, 0);
        while let Some(i) = waiting.pop() {
            area = area.cover(&pixel_area(i, width));
            pixels += 1;
            uneven_pixels += usize::from(uneven[i]);
            let (x, y) = (i % width, i / width);
            for y in y.saturating_sub(1)..(y + 2).min(height) {
                for x in x.saturating_sub(1)..(x + 2).min(width) {
                    let next = y * width + x;
                    if std::mem::take(&mut is_new[next]) {
                        waiting.push(next);
                    }
                }
            }
        }
        shapes.push(Shape {
            area,
            pixels,
            uneven: uneven_pixels,
        });
    }
    shapes
}

fn pixel_area(i: usize, width: usize) -> Rect {
    let (x, y) = ((i % width) as i32, (i / width) as i32);
    Rect::new(x, y, x + 1, y + 1)
}

/// Leaves out photos with all that is in them, and lines and frames.
fn text_shapes(shapes: &[Shape], letter: i32) -> Vec<Rect> {
    let big = (letter * BIG).max(MIN_BIG);
    let is_photo = |shape: &&Shape| {
        let (width, height) = (shape.area.width(), shape.area.height());
        let edges = shape.uneven as f32 / (width as f32 * height as f32);
        width >= big && height >= big && edges > PHOTO_EDGES
    };
    let photos: Vec<Rect> = shapes.iter().filter(is_photo).map(|s| s.area).collect();
    let is_text = |shape: &&Shape| {
        let area = shape.area;
        let is_wide = area.width() > letter * LINE_WIDTH;
        let is_frame = (shape.uneven as f32) < shape.pixels as f32 * FRAME_UNEVEN;
        let is_line = is_wide && (area.height() <= LINE_HEIGHT || is_frame);
        let is_in_photo = || photos.iter().any(|photo| photo.contains(area.center()));
        area.height() < big && !is_line && !is_in_photo()
    };
    shapes.iter().filter(is_text).map(|s| s.area).collect()
}

/// Turns letters that are close to each other in a row into one shape.
fn fill_gaps(mask: &mut [bool], width: usize, gap: usize) {
    for row in mask.chunks_exact_mut(width) {
        let mut last = None;
        for x in 0..width {
            if row[x] {
                if let Some(last) = last
                    && x - last <= gap
                {
                    row[last..x].fill(true);
                }
                last = Some(x);
            }
        }
    }
}

/// Joins pieces that belong together until none do.
fn join(mut pieces: Vec<Rect>, letter: i32, gap: i32) -> Vec<Rect> {
    loop {
        let before = pieces.len();
        let mut joined: Vec<Rect> = Vec::with_capacity(before);
        for piece in pieces {
            let same = |other: &&mut Rect| belong_together(other, &piece, letter, gap);
            match joined.iter_mut().rev().find(same) {
                Some(other) => *other = other.cover(&piece),
                None => joined.push(piece),
            }
        }
        if joined.len() == before {
            return joined;
        }
        pieces = joined;
    }
}

fn belong_together(a: &Rect, b: &Rect, letter: i32, gap: i32) -> bool {
    // Negative when they overlap.
    let across = a.left.max(b.left) - a.right.min(b.right);
    let down = a.top.max(b.top) - a.bottom.min(b.bottom);
    let smaller = a.height().min(b.height());
    let is_beside = across <= gap && down <= -smaller / 2;
    // An accent or a dot over its letter, which together stay below two lines.
    let is_mark =
        across < 0 && down <= 2 && smaller * 2 <= letter && a.cover(b).height() * 5 <= letter * 9;
    is_beside || is_mark
}

fn to_rows(pieces: Vec<Rect>) -> Vec<Vec<Rect>> {
    let is_same_row = |a: &Rect, b: &Rect| {
        let shared = a.bottom.min(b.bottom) - a.top.max(b.top);
        shared * 10 > a.height().min(b.height()) * 6
    };
    let mut rows: Vec<Vec<Rect>> = Vec::new();
    for piece in pieces {
        let mut last = rows.iter_mut().rev().take(ROWS_BACK);
        match last.find(|row| row.iter().any(|other| is_same_row(other, &piece))) {
            Some(row) => row.push(piece),
            None => rows.push(vec![piece]),
        }
    }
    rows.sort_by_key(|row| row.iter().map(|piece| piece.top).min());
    for row in &mut rows {
        row.sort_by_key(|piece| piece.left);
    }
    rows
}

/// Splits rows into groups, each small enough to be enlarged fully as a sheet.
pub fn groups(rows: &[Vec<Rect>]) -> Vec<&[Vec<Rect>]> {
    let mut groups = Vec::new();
    let (mut start, mut width, mut height) = (0, 0, BETWEEN);
    for (i, row) in rows.iter().enumerate() {
        let size = arrange(slice::from_ref(row)).1;
        width = width.max(size.width());
        height += size.height() - BETWEEN;
        let is_full = width * height > SHEET_SIZE || !fits_enlarged(width, height);
        if i > start && is_full {
            groups.push(&rows[start..i]);
            start = i;
            width = size.width();
            height = size.height();
        }
    }
    if start < rows.len() {
        groups.push(&rows[start..]);
    }
    groups
}

/// Where each piece goes, with some space around it, and the size of the sheet.
fn arrange(rows: &[Vec<Rect>]) -> (Vec<Rect>, Rect) {
    let mut places = Vec::new();
    let mut sheet = Rect::new(0, 0, 0, BETWEEN);
    for row in rows {
        let height = row.iter().map(Rect::height).max().unwrap_or(0) + 2 * PADDING;
        let mut left = BESIDE;
        for (i, piece) in row.iter().enumerate() {
            if i > 0 {
                left += (height as f32 * COMPANY_GAP) as i32;
            }
            let area = piece.expand(PADDING);
            let top = sheet.bottom + (height - area.height()) / 2;
            let place = area.offset(left - area.left, top - area.top);
            left = place.right;
            places.push(place);
        }
        sheet.right = sheet.right.max(left + BESIDE);
        sheet.bottom += height + BETWEEN;
    }
    (places, sheet)
}

/// The rows below each other, dark on white, and where each piece is. Pieces that
/// share a row become equally dark, as pale signs beside darker text are misread.
pub fn sheet(grey: &Grey, rows: &[Vec<Rect>]) -> (Grey, Vec<Rect>) {
    let picture = Rect::new(0, 0, grey.width, grey.height);
    let (places, size) = arrange(rows);
    let mut sheet = Grey {
        width: size.width(),
        height: size.height(),
        pixels: vec![WHITE; size.width() as usize * size.height() as usize],
    };
    let pieces = rows
        .iter()
        .flat_map(|row| row.iter().map(|piece| (piece, row.len() > 1)));
    for ((piece, is_shared), place) in pieces.zip(&places) {
        let area = piece.expand(PADDING);
        let source = area.intersect(&picture).unwrap_or(*piece);
        let left = (place.left + source.left - area.left) as usize;
        let top = place.top + source.top - area.top;
        let background = background(grey, &source);
        let ink = |pixel: u8| {
            if background < DARK_BELOW {
                pixel.saturating_sub(background)
            } else {
                background.saturating_sub(pixel)
            }
        };
        let darkest = if is_shared {
            pixels(grey, &source).map(ink).max().unwrap_or(0).max(1)
        } else {
            WHITE
        };
        for (from, to) in (source.top..source.bottom).zip(top..) {
            let from = from as usize * grey.width as usize;
            let from = &grey.pixels[from + source.left as usize..from + source.right as usize];
            let to = to as usize * sheet.width as usize + left;
            for (to, &from) in sheet.pixels[to..].iter_mut().zip(from) {
                let ink = u32::from(ink(from)) * u32::from(WHITE) / u32::from(darkest);
                *to = WHITE - ink as u8;
            }
        }
    }
    remove_slashes(&mut sheet, &places);
    (sheet, places)
}

/// The nearest pieces before and after a short one that are wide enough to tell how
/// big its letters are. None for a wide one.
pub fn company(pieces: &[Rect], short: usize) -> impl Iterator<Item = usize> + use<> {
    let is_short = |area: &Rect| (area.width() as f32) < area.height() as f32 * SHORT;
    let own = pieces[short];
    let is_company = |&i: &usize| {
        let area = &pieces[i];
        let is_same_size = area.height() < own.height() * 2 && own.height() < area.height() * 2;
        is_short(&own) && !is_short(area) && is_same_size
    };
    let before = (0..short).rev().find(is_company);
    let after = (short + 1..pieces.len()).find(is_company);
    before.into_iter().chain(after)
}

fn pixels<'a>(grey: &'a Grey, area: &Rect) -> impl Iterator<Item = u8> + 'a {
    let (left, right) = (area.left as usize, area.right as usize);
    let rows = grey.pixels.chunks_exact(grey.width as usize);
    let rows = rows.skip(area.top as usize).take(area.height() as usize);
    rows.flat_map(move |row| row[left..right].iter().copied())
}

/// The shade that covers most of an area.
fn background(grey: &Grey, area: &Rect) -> u8 {
    let mut counts = [0usize; 256 / SHADES as usize];
    for pixel in pixels(grey, area) {
        counts[usize::from(pixel / SHADES)] += 1;
    }
    let most = (0u8..).zip(counts).max_by_key(|&(_, count)| count);
    most.map_or(WHITE, |(shade, _)| shade * SHADES + SHADES / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(width: i32, height: i32, shade: u8) -> Grey {
        Grey {
            width,
            height,
            pixels: vec![shade; (width * height) as usize],
        }
    }

    fn fill(grey: &mut Grey, area: Rect, shade: u8) {
        for y in area.top..area.bottom {
            for x in area.left..area.right {
                grey.pixels[(y * grey.width + x) as usize] = shade;
            }
        }
    }

    /// Letters are 8 x 12 pixels, 3 apart.
    fn word(grey: &mut Grey, left: i32, top: i32, letters: i32) {
        for i in 0..letters {
            let x = left + i * 11;
            fill(grey, Rect::new(x, top, x + 8, top + 12), 0);
        }
    }

    #[test]
    fn words_far_apart_are_separate_pieces_in_one_row() {
        let mut grey = blank(300, 80, 255);
        word(&mut grey, 10, 10, 4);
        word(&mut grey, 150, 11, 3);
        word(&mut grey, 10, 40, 5);
        let rows = find(&mut grey);
        let counts: Vec<usize> = rows.iter().map(Vec::len).collect();
        assert_eq!(counts, [2, 1]);
        // Edges take one more pixel on every side.
        assert_eq!(rows[0][0].area, Rect::new(9, 9, 52, 23));
        assert!(rows[0][1].area.left > 140);
    }

    #[test]
    fn words_of_a_line_are_the_parts_of_one_piece() {
        let mut grey = blank(300, 40, 255);
        word(&mut grey, 10, 10, 3);
        word(&mut grey, 53, 10, 3);
        let pieces = find(&mut grey).concat();
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].area, Rect::new(9, 9, 84, 23));
        let parts = [Rect::new(9, 9, 41, 23), Rect::new(52, 9, 84, 23)];
        assert_eq!(pieces[0].parts, parts);
    }

    /// Three lines of code, the last two of them indented.
    fn code() -> Grey {
        let mut grey = blank(300, 100, 255);
        word(&mut grey, 40, 10, 8);
        word(&mut grey, 80, 34, 5);
        word(&mut grey, 80, 58, 5);
        grey
    }

    #[test]
    fn lines_that_show_the_indentation_are_no_text() {
        let without = find(&mut code());
        assert_eq!(without.concat().len(), 3);
        let mut grey = code();
        // One touches the first letter above it, the other is one line of text long.
        fill(&mut grey, Rect::new(41, 22, 42, 80), 150);
        fill(&mut grey, Rect::new(4, 30, 5, 52), 150);
        assert_eq!(find(&mut grey), without);
        assert!(grey.pixels == code().pixels);
    }

    #[test]
    fn a_line_goes_as_a_whole_even_close_to_text() {
        let mut grey = blank(300, 100, 255);
        word(&mut grey, 80, 10, 5);
        word(&mut grey, 10, 60, 5);
        word(&mut grey, 80, 60, 5);
        word(&mut grey, 80, 80, 5);
        let without = grey.pixels.clone();
        fill(&mut grey, Rect::new(68, 0, 69, 100), 100);
        assert_eq!(find(&mut grey).len(), 3);
        assert!(grey.pixels == without);
    }

    #[test]
    fn lines_that_fade_out_do_not_stop_the_search() {
        let mut grey = code();
        for (x, shade) in (20..).zip([100, 115, 130, 145]) {
            fill(&mut grey, Rect::new(x, 20, x + 1, 80), shade);
        }
        assert!(!find(&mut grey).is_empty());
    }

    #[test]
    fn upright_signs_and_frames_stay() {
        // A sign right before its text, one between words, and a cell of a table.
        for area in [
            Rect::new(66, 32, 67, 50),
            Rect::new(140, 32, 141, 50),
            Rect::new(20, 28, 21, 80),
        ] {
            let mut grey = code();
            word(&mut grey, 152, 34, 3);
            fill(&mut grey, area, 100);
            if area.height() > 20 {
                fill(&mut grey, Rect::new(20, 28, 280, 29), 100);
                fill(&mut grey, Rect::new(20, 79, 280, 80), 100);
            }
            find(&mut grey);
            let middle = (area.center().y * grey.width + area.left) as usize;
            assert_eq!(grey.pixels[middle], 100, "{area:?}");
        }
    }

    #[test]
    fn an_accent_belongs_to_its_letter() {
        let mut grey = blank(120, 60, 255);
        word(&mut grey, 10, 20, 4);
        fill(&mut grey, Rect::new(22, 14, 27, 17), 0);
        let rows = find(&mut grey);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 1);
        assert_eq!(rows[0][0].area, Rect::new(9, 13, 52, 33));
    }

    #[test]
    fn photos_and_lines_are_left_out_but_text_in_a_frame_is_kept() {
        let mut grey = blank(400, 200, 255);
        for (i, y) in (10..130).enumerate() {
            for x in 10..130 {
                let shade = ((x * 7 + i as i32 * 13) % 5 * 60) as u8;
                fill(&mut grey, Rect::new(x, y, x + 1, y + 1), shade);
            }
        }
        fill(&mut grey, Rect::new(10, 150, 390, 152), 0);
        fill(&mut grey, Rect::new(200, 10, 390, 100), 0);
        fill(&mut grey, Rect::new(202, 12, 388, 98), 255);
        word(&mut grey, 230, 40, 6);
        word(&mut grey, 10, 170, 6);
        let pieces = find(&mut grey).concat();
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(pieces[0].area.left > 200 && pieces[1].area.top > 160);
    }

    #[test]
    fn the_frame_of_a_button_is_not_part_of_its_text() {
        let mut grey = blank(200, 80, 255);
        fill(&mut grey, Rect::new(10, 10, 110, 40), 100);
        fill(&mut grey, Rect::new(11, 11, 109, 39), 255);
        word(&mut grey, 38, 19, 4);
        word(&mut grey, 10, 55, 4);
        let pieces = find(&mut grey).concat();
        assert_eq!(pieces[0].area, Rect::new(37, 18, 80, 32));
        assert_eq!(pieces.len(), 2);
    }

    #[test]
    fn text_in_the_cells_of_a_table_is_kept() {
        let mut grey = blank(400, 200, 255);
        for y in (10..=160).step_by(30) {
            fill(&mut grey, Rect::new(10, y, 311, y + 1), 100);
        }
        for x in (10..=310).step_by(100) {
            fill(&mut grey, Rect::new(x, 10, x + 1, 161), 100);
        }
        for row in 0..5 {
            for column in 0..3 {
                word(&mut grey, 30 + column * 100, 19 + row * 30, 4);
            }
        }
        let counts: Vec<usize> = find(&mut grey).iter().map(Vec::len).collect();
        assert_eq!(counts, [3; 5]);
    }

    #[test]
    fn pictures_without_edges_have_no_pieces() {
        assert!(find(&mut blank(1, 1, 0)).is_empty());
        assert!(find(&mut blank(200, 100, 128)).is_empty());
    }

    #[test]
    fn pieces_become_dark_text_on_white() {
        let mut grey = blank(200, 60, 30);
        fill(&mut grey, Rect::new(0, 30, 200, 60), 200);
        let pieces = [Rect::new(10, 10, 40, 22), Rect::new(0, 40, 30, 52)];
        for (piece, shade) in pieces.iter().zip([230, 10]) {
            let middle = piece.center().x;
            let stroke = Rect::new(middle - 2, piece.top, middle + 3, piece.bottom);
            fill(&mut grey, stroke, shade);
        }
        let (sheet, places) = super::sheet(&grey, &pieces.map(|piece| vec![piece]));
        assert_eq!(places.len(), 2);
        assert!(places[0].bottom < places[1].top);
        for place in places {
            let at = |x: i32, y: i32| sheet.pixels[(y * sheet.width + x) as usize];
            let corner = at(place.right - 1, place.top);
            assert!(corner > 245, "background {corner}");
            let middle = at(place.center().x, place.center().y);
            assert!(middle < 70, "text {middle}");
        }
    }

    #[test]
    fn many_pieces_are_spread_over_sheets_in_order() {
        let rows: Vec<Vec<Rect>> = (0..3000)
            .map(|i| vec![Rect::new(0, i * 20, 900, i * 20 + 14)])
            .collect();
        let groups = groups(&rows);
        assert!(groups.len() > 1);
        assert_eq!(groups.concat(), rows);
        let grey = blank(900, 60_000, 255);
        for group in groups {
            let (sheet, _) = sheet(&grey, group);
            assert!(fits_enlarged(sheet.width, sheet.height));
        }
        assert!(super::groups(&[]).is_empty());
    }

    #[test]
    fn short_pieces_get_the_nearest_wide_ones_of_their_size() {
        let at = |top: i32, width: i32, height: i32| Rect::new(0, top, width, top + height);
        let pieces = [
            at(0, 200, 14),
            at(20, 20, 14),
            at(40, 30, 14),
            at(60, 400, 60),
            at(130, 300, 14),
        ];
        let company = |pieces: &[Rect], short| company(pieces, short).collect::<Vec<_>>();
        assert_eq!(company(&pieces, 1), [0, 4]);
        assert_eq!(company(&pieces[1..], 1), [3]);
        assert!(company(&pieces, 0).is_empty(), "wide itself");
        assert!(company(&pieces[1..3], 0).is_empty());
    }

    #[test]
    fn pieces_of_a_row_are_beside_each_other() {
        let mut grey = blank(300, 60, 255);
        fill(&mut grey, Rect::new(28, 30, 32, 40), 180);
        let row = vec![Rect::new(0, 0, 100, 14), Rect::new(20, 30, 40, 40)];
        let (sheet, places) = sheet(&grey, &[row]);
        assert!(places[0].right < places[1].left && places[1].right < sheet.width);
        assert_eq!(places[0].center().y, places[1].center().y);
        let darkest = pixels(&sheet, &places[1]).min();
        assert_eq!(darkest, Some(0), "pale signs become dark");
    }
}
