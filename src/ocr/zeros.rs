//! Takes the slash out of the zeros of code fonts such as Consolas, as Tesseract
//! reads those as 9, 8 or @.

use std::ops::Range;

use super::pieces::Grey;
use crate::geometry::{Point, Rect};

const WHITE: u8 = 255;
/// Of the darkest pixel around: from here on, a pixel is part of a letter.
const LETTER: f32 = 0.25;
/// The same for letters that are not apart with less.
const LETTER_IN_TOUCH: f32 = 0.45;
/// In pixels. Below this, a slash cannot be told from a blur.
const MIN_HEIGHT: i32 = 7;
/// Width by height.
const SHAPE: std::ops::RangeInclusive<f32> = 0.6..=0.92;
/// Letters are compared at this many points across and down, whatever their size.
const POINTS: usize = 16;

// Measured on 600 letters in 12 fonts and 12 sizes. All are parts of the darkest
// point of the letter.
const MIN_SIDE: f32 = 0.35;
const MIN_END: f32 = 0.95;
const MIN_MIDDLE: f32 = 0.45;
/// How much darker both ends of the slash together are than the same places on the
/// other side.
const MIN_SLASH: f32 = 0.2;
/// How much a zero may change on average when it is turned upside down.
const MAX_TURNED: f32 = 0.28;

/// Clears the slashes within each of `areas`, where text is dark on white.
pub fn remove_slashes(grey: &mut Grey, areas: &[Rect]) {
    for area in areas {
        for shape in letters(grey, area, LETTER) {
            let letters = if shape.width() > shape.height() {
                letters(grey, &shape, LETTER_IN_TOUCH)
            } else {
                vec![shape]
            };
            for letter in letters {
                if is_slashed_zero(grey, &letter) {
                    remove_slash(grey, &letter);
                }
            }
        }
    }
}

fn ink(grey: &Grey, x: i32, y: i32) -> f32 {
    f32::from(WHITE - grey.pixels[(y * grey.width + x) as usize])
}

/// The areas of touching pixels that are darker than a part of the darkest one.
/// Unlike in `pieces::shapes`, corners do not touch, or の is often taken for a zero.
fn letters(grey: &Grey, area: &Rect, part: f32) -> Vec<Rect> {
    let width = area.width();
    let all = || (area.top..area.bottom).flat_map(|y| (area.left..area.right).map(move |x| (x, y)));
    let darkest = all().map(|(x, y)| ink(grey, x, y)).fold(1.0, f32::max);
    let mut is_new: Vec<bool> = all()
        .map(|(x, y)| ink(grey, x, y) >= darkest * part)
        .collect();
    let index = |x: i32, y: i32| ((y - area.top) * width + x - area.left) as usize;
    let mut letters = Vec::new();
    let mut waiting = Vec::new();
    for (x, y) in all() {
        if !std::mem::take(&mut is_new[index(x, y)]) {
            continue;
        }
        waiting.push((x, y));
        let mut letter = Rect::new(x, y, x + 1, y + 1);
        while let Some((x, y)) = waiting.pop() {
            letter = letter.cover(&Rect::new(x, y, x + 1, y + 1));
            for (x, y) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                let is_inside =
                    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y);
                if is_inside && std::mem::take(&mut is_new[index(x, y)]) {
                    waiting.push((x, y));
                }
            }
        }
        letters.push(letter);
    }
    letters
}

/// A closed outline that is empty inside but for a stroke from the lower left to
/// the upper right. In 8 and in 日, both sides of the inside are the same.
fn is_slashed_zero(grey: &Grey, letter: &Rect) -> bool {
    let shape = letter.width() as f32 / letter.height() as f32;
    if letter.height() < MIN_HEIGHT || !SHAPE.contains(&shape) {
        return false;
    }
    let points = points(grey, letter);
    let most = |xs: Range<usize>, ys: Range<usize>| {
        let rows = points[ys].iter().flat_map(|row| &row[xs.clone()]);
        rows.copied().fold(0.0, f32::max)
    };
    let mean = |xs: Range<usize>, ys: Range<usize>| {
        let count = (xs.len() * ys.len()) as f32;
        let rows = points[ys].iter().flat_map(|row| &row[xs.clone()]);
        rows.sum::<f32>() / count
    };
    let is_side = |xs: Range<usize>| (4..12).all(|y| most(xs.clone(), y..y + 1) >= MIN_SIDE);
    let (left, right, upper, lower) = (5..8, 8..11, 3..7, 9..13);
    let upper_slash = mean(right.clone(), upper.clone()) - mean(left.clone(), upper);
    let lower_slash = mean(left, lower.clone()) - mean(right, lower);
    let all = points.as_flattened();
    let turned = all.iter().zip(all.iter().rev());
    let turned: f32 = turned.map(|(a, b)| (a - b).abs()).sum();
    is_side(0..6)
        && is_side(10..16)
        && most(6..10, 0..3) >= MIN_END
        && most(6..10, 13..16) >= MIN_END
        && most(6..10, 6..10) >= MIN_MIDDLE
        && upper_slash + lower_slash > MIN_SLASH
        && turned < MAX_TURNED * all.len() as f32
}

/// How dark a letter is at points spread evenly over it, from 0 to 1.
fn points(grey: &Grey, letter: &Rect) -> [[f32; POINTS]; POINTS] {
    let pixel = |x: i32, y: i32| {
        let x = x.clamp(letter.left, letter.right - 1);
        ink(grey, x, y.clamp(letter.top, letter.bottom - 1))
    };
    // The pixel before a point, and how far the point is from its middle.
    let place = |i: usize, start: i32, size: i32| {
        let at = (i as f32 + 0.5) / POINTS as f32 * size as f32 - 0.5;
        (start + at.floor() as i32, at - at.floor())
    };
    let mix = |a: f32, b: f32, part: f32| a * (1.0 - part) + b * part;
    let mut points = [[0.0; POINTS]; POINTS];
    for (i, row) in points.iter_mut().enumerate() {
        let (y, down) = place(i, letter.top, letter.height());
        for (i, point) in row.iter_mut().enumerate() {
            let (x, across) = place(i, letter.left, letter.width());
            let upper = mix(pixel(x, y), pixel(x + 1, y), across);
            let lower = mix(pixel(x, y + 1), pixel(x + 1, y + 1), across);
            *point = mix(upper, lower, down);
        }
    }
    let darkest = points.as_flattened().iter().copied().fold(1.0, f32::max);
    for point in points.as_flattened_mut() {
        *point /= darkest;
    }
    points
}

/// The pixels between two parts of a letter, each from 0 to 1.
fn part(letter: &Rect, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Rect {
    let across = |part: f32| letter.left + (letter.width() as f32 * part).round() as i32;
    let down = |part: f32| letter.top + (letter.height() as f32 * part).round() as i32;
    Rect::new(across(left), down(top), across(right), down(bottom))
}

/// Clears what differs from the same place on the other side, which is only the
/// slash, and then its middle.
fn remove_slash(grey: &mut Grey, letter: &Rect) {
    let inside = part(letter, (0.25, 0.75), (0.2, 0.8));
    let middle = part(letter, (0.3, 0.7), (0.3, 0.7));
    let mut cleared = Vec::new();
    for y in inside.top..inside.bottom {
        for x in inside.left..inside.right {
            let across = letter.left + letter.right - 1 - x;
            let down = letter.top + letter.bottom - 1 - y;
            let least = if middle.contains(Point { x, y }) {
                0.0
            } else {
                let opposite = ink(grey, across, y).min(ink(grey, x, down));
                ink(grey, x, y).min(opposite)
            };
            cleared.push((x, y, WHITE - least as u8));
        }
    }
    for (x, y, shade) in cleared {
        grey.pixels[(y * grey.width + x) as usize] = shade;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Digits of Consolas in 14 pixels, as Windows draws them.
    const ZERO: [[u8; 8]; 9] = [
        [0, 24, 152, 159, 159, 54, 0, 0],
        [7, 145, 54, 0, 43, 153, 32, 0],
        [68, 126, 6, 0, 3, 119, 78, 0],
        [96, 78, 0, 0, 96, 159, 105, 0],
        [96, 78, 68, 159, 105, 43, 126, 6],
        [96, 159, 105, 0, 0, 68, 105, 0],
        [68, 126, 6, 0, 0, 96, 78, 0],
        [24, 152, 78, 0, 24, 146, 32, 0],
        [0, 24, 152, 159, 153, 32, 0, 0],
    ];
    const EIGHT: [[u8; 8]; 9] = [
        [0, 0, 130, 255, 255, 255, 79, 0],
        [0, 88, 165, 0, 0, 53, 242, 19],
        [0, 130, 116, 0, 0, 29, 220, 19],
        [0, 53, 255, 79, 4, 166, 165, 0],
        [0, 0, 7, 220, 255, 116, 0, 0],
        [0, 53, 247, 48, 7, 220, 195, 9],
        [4, 166, 116, 0, 0, 7, 220, 79],
        [4, 166, 165, 0, 0, 53, 247, 48],
        [0, 7, 220, 255, 255, 247, 48, 0],
    ];

    /// Shows the digits side by side, `gap` pixels apart.
    fn picture(digits: &[[[u8; 8]; 9]], gap: usize) -> Grey {
        blurred_picture(digits, gap, 0)
    }

    /// The same with `blur` in the gaps.
    fn blurred_picture(digits: &[[[u8; 8]; 9]], gap: usize, blur: u8) -> Grey {
        let width = 4 + digits.len() * (8 + gap);
        let mut pixels = vec![WHITE; width * 13];
        for (i, digit) in digits.iter().enumerate() {
            for (y, row) in digit.iter().enumerate() {
                let start = (y + 2) * width + 2 + i * (8 + gap);
                for (pixel, ink) in pixels[start..].iter_mut().zip(row) {
                    *pixel = WHITE - ink;
                }
                pixels[start + 8..start + 8 + gap].fill(WHITE - blur);
            }
        }
        Grey {
            width: width as i32,
            height: 13,
            pixels,
        }
    }

    fn without_slashes(mut grey: Grey) -> Grey {
        let all = Rect::new(0, 0, grey.width, grey.height);
        remove_slashes(&mut grey, &[all]);
        grey
    }

    #[test]
    fn a_zero_loses_its_slash_and_keeps_its_outline() {
        for (gap, blur) in [(1, 0), (3, 0), (1, 45)] {
            let grey = without_slashes(blurred_picture(&[ZERO, ZERO], gap, blur));
            for left in [2, 10 + gap as i32] {
                let shade = |x: i32, y: i32| ink(&grey, left + x, 2 + y);
                assert!(shade(3, 4) < 20.0, "middle, gap {gap}");
                assert!(shade(4, 3) < 20.0 && shade(2, 5) < 20.0, "gap {gap}");
                for (x, y) in [(0, 4), (6, 4), (3, 0), (3, 8)] {
                    let before = f32::from(ZERO[y as usize][x as usize]);
                    assert_eq!(shade(x, y), before, "{x}, {y}");
                }
            }
        }
    }

    #[test]
    fn other_letters_stay_as_they_are() {
        let mut plain = ZERO;
        for row in &mut plain[2..7] {
            row[2..6].fill(0);
        }
        let mut backslash = ZERO;
        backslash.iter_mut().for_each(|row| row.reverse());
        for digit in [EIGHT, plain, backslash] {
            let before = picture(&[digit], 0);
            let after = without_slashes(picture(&[digit], 0));
            assert_eq!(before.pixels, after.pixels);
        }
    }

    #[test]
    fn nothing_to_read_is_no_problem() {
        without_slashes(picture(&[], 0));
        without_slashes(picture(&[[[0; 8]; 9]], 0));
        remove_slashes(&mut picture(&[ZERO], 0), &[]);
    }
}
