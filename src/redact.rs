//! Hides part of an image so that it cannot be recovered from the result.

use std::hash::{BuildHasher, Hasher, RandomState};

use crate::geometry::Rect;
use crate::image::{BYTES_PER_PIXEL, Image};

const BLOCK_SIZE: i32 = 12;
/// How far a block's channels may differ from the average color.
const SPREAD: i32 = 36;

pub fn new_seed() -> u64 {
    RandomState::new().build_hasher().finish()
}

/// Covers `area` with blocks of random color around the area's average color.
/// No block depends on the pixels below it: ordinary pixelation and blur keep
/// enough of the original for text to be guessed back.
pub fn mosaic(image: &mut Image, area: Rect, seed: u64) {
    let Some(visible) = area.intersect(&image.bounds()) else {
        return;
    };
    let average = average_color(image, visible);
    let mut random = seed;
    // The grid follows `area`, so the pattern stays put when it hangs off the edge.
    for top in (area.top..area.bottom).step_by(BLOCK_SIZE as usize) {
        for left in (area.left..area.right).step_by(BLOCK_SIZE as usize) {
            let bits = next_random(&mut random);
            let channel = |i: usize| {
                let noise = (bits >> (i * 16) & 0xFFFF) as i32 % (SPREAD * 2 + 1) - SPREAD;
                (average[i] + noise).clamp(0, 255) as u8
            };
            let block = Rect::new(left, top, left + BLOCK_SIZE, top + BLOCK_SIZE);
            if let Some(block) = block.intersect(&visible) {
                fill(image, block, [channel(0), channel(1), channel(2), 255]);
            }
        }
    }
}

/// Covers `area` with one color, given as `0xRRGGBB`.
pub fn solid(image: &mut Image, area: Rect, color: u32) {
    if let Some(area) = area.intersect(&image.bounds()) {
        let [b, g, r, _] = color.to_le_bytes();
        fill(image, area, [b, g, r, 255]);
    }
}

fn row(image: &Image, area: Rect, y: i32) -> std::ops::Range<usize> {
    let start = y as usize * image.stride() + area.left as usize * BYTES_PER_PIXEL;
    start..start + area.width() as usize * BYTES_PER_PIXEL
}

fn fill(image: &mut Image, area: Rect, bgra: [u8; BYTES_PER_PIXEL]) {
    for y in area.top..area.bottom {
        let row = row(image, area, y);
        for pixel in image.pixels[row].as_chunks_mut().0 {
            *pixel = bgra;
        }
    }
}

fn average_color(image: &Image, area: Rect) -> [i32; 3] {
    let mut sums = [0u64; 3];
    for y in area.top..area.bottom {
        for pixel in image.pixels[row(image, area, y)]
            .as_chunks::<BYTES_PER_PIXEL>()
            .0
        {
            for (sum, channel) in sums.iter_mut().zip(pixel) {
                *sum += u64::from(*channel);
            }
        }
    }
    let count = area.width() as u64 * area.height() as u64;
    sums.map(|sum| (sum / count) as i32)
}

/// SplitMix64.
fn next_random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    /// Black and white pixels; `flip` swaps them, which keeps the average.
    fn checkered(flip: bool) -> Image {
        let (width, height) = (60, 40);
        let pixels = (0..width * height)
            .flat_map(|i| {
                let white = ((i % width) + (i / width)) % 2 == i32::from(flip);
                let v = if white { 255 } else { 0 };
                [v, v, v, 255]
            })
            .collect();
        Image {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn different_content_with_the_same_average_looks_the_same() {
        let area = Rect::new(0, 0, 60, 40);
        let (mut a, mut b) = (checkered(false), checkered(true));
        assert_ne!(a, b);
        mosaic(&mut a, area, 42);
        mosaic(&mut b, area, 42);
        assert_eq!(a, b);
        mosaic(&mut b, area, 43);
        assert_ne!(a, b);
    }

    #[test]
    fn every_pixel_inside_changes_and_none_outside() {
        let area = Rect::new(7, 5, 44, 33);
        let original = checkered(false);
        for hide in [(|i, r| mosaic(i, r, 1)) as fn(&mut Image, Rect), |i, r| {
            solid(i, r, 0x336699)
        }] {
            let mut image = original.clone();
            hide(&mut image, area);
            for (i, (new, old)) in image
                .pixels
                .chunks(4)
                .zip(original.pixels.chunks(4))
                .enumerate()
            {
                let at = Point {
                    x: i as i32 % 60,
                    y: i as i32 / 60,
                };
                assert_eq!(new != old, area.contains(at), "{at:?}");
            }
        }
    }

    #[test]
    fn areas_past_the_edge_are_clipped() {
        for area in [
            Rect::new(-20, -20, 10, 10),
            Rect::new(50, 30, 500, 500),
            Rect::new(100, 100, 120, 120),
        ] {
            let mut image = checkered(false);
            mosaic(&mut image, area, 9);
            solid(&mut image, area, 0);
            assert_eq!(image.pixels.len(), 60 * 40 * 4);
        }
    }

    #[test]
    fn solid_writes_bgr() {
        let mut image = checkered(false);
        solid(&mut image, Rect::new(0, 0, 60, 40), 0x2F6FED);
        let origin = Point { x: 0, y: 0 };
        assert_eq!(image.hex_color(origin).as_deref(), Some("#2F6FED"));
    }
}
