//! Hides part of an image so that it cannot be recovered from the result.

use crate::config::behavior::MOSAIC_BLOCK_SIZE;
use crate::config::colors::MOSAIC_COLORS;
use crate::geometry::Rect;
use crate::image::{BYTES_PER_PIXEL, Image};

/// Covers `area` with a checkerboard of two fixed colors. Nothing in it comes from
/// the image: ordinary pixelation and blur keep enough of the original for text to
/// be guessed back.
pub fn mosaic(image: &mut Image, area: Rect) {
    // The grid follows `area`, so the pattern stays put when it hangs off the edge.
    for (row, top) in (area.top..area.bottom)
        .step_by(MOSAIC_BLOCK_SIZE as usize)
        .enumerate()
    {
        for (column, left) in (area.left..area.right)
            .step_by(MOSAIC_BLOCK_SIZE as usize)
            .enumerate()
        {
            let block = Rect::new(left, top, left + MOSAIC_BLOCK_SIZE, top + MOSAIC_BLOCK_SIZE);
            if let Some(block) = block.intersect(&area) {
                solid(image, block, MOSAIC_COLORS[(row + column) % 2]);
            }
        }
    }
}

/// The part of a mosaic that repeats.
pub fn mosaic_tile() -> Image {
    let side = MOSAIC_BLOCK_SIZE * 2;
    let mut tile = Image {
        width: side,
        height: side,
        pixels: vec![0; (side * side) as usize * BYTES_PER_PIXEL],
    };
    let area = tile.bounds();
    mosaic(&mut tile, area);
    tile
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    /// Black and white pixels; `flip` swaps them.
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
    fn a_mosaic_does_not_depend_on_what_it_covers() {
        let area = Rect::new(0, 0, 60, 40);
        let (mut a, mut b) = (checkered(false), checkered(true));
        assert_ne!(a, b);
        mosaic(&mut a, area);
        mosaic(&mut b, area);
        assert_eq!(a, b);
    }

    #[test]
    fn a_mosaic_alternates_two_colors_from_its_corner() {
        let mut image = checkered(false);
        mosaic(&mut image, Rect::new(5, 5, 55, 35));
        let color = |x, y| image.hex_color(Point { x, y }).unwrap();
        assert_eq!([color(5, 5), color(14, 14)], ["#E4E7EC", "#E4E7EC"]);
        assert_eq!([color(15, 5), color(5, 15)], ["#C5CAD3", "#C5CAD3"]);
        assert_eq!(color(15, 15), "#E4E7EC");
    }

    #[test]
    fn every_pixel_inside_changes_and_none_outside() {
        let area = Rect::new(7, 5, 44, 33);
        let original = checkered(false);
        for hide in [mosaic as fn(&mut Image, Rect), |i, r| solid(i, r, 0x336699)] {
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
            mosaic(&mut image, area);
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
