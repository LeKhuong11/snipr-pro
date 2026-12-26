//! An owned bitmap: BGRA, 4 bytes per pixel, rows top to bottom.

use crate::geometry::{Point, Rect};

pub const BYTES_PER_PIXEL: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

impl Image {
    pub fn stride(&self) -> usize {
        self.width as usize * BYTES_PER_PIXEL
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    fn offset_of(&self, p: Point) -> usize {
        p.y as usize * self.stride() + p.x as usize * BYTES_PER_PIXEL
    }

    /// The part of `area` inside the image, or `None` when nothing overlaps.
    pub fn crop(&self, area: Rect) -> Option<Image> {
        let area = area.intersect(&self.bounds())?;
        let row_len = area.width() as usize * BYTES_PER_PIXEL;
        let mut pixels = Vec::with_capacity(row_len * area.height() as usize);
        for y in area.top..area.bottom {
            let start = self.offset_of(Point { x: area.left, y });
            pixels.extend_from_slice(&self.pixels[start..start + row_len]);
        }
        Some(Image {
            width: area.width(),
            height: area.height(),
            pixels,
        })
    }

    /// Pixel color as `#RRGGBB`.
    pub fn hex_color(&self, p: Point) -> Option<String> {
        let [r, g, b] = self.rgb_at(p)?;
        Some(format!("#{r:02X}{g:02X}{b:02X}"))
    }

    pub fn rgb_at(&self, p: Point) -> Option<[u8; 3]> {
        if !self.bounds().contains(p) {
            return None;
        }
        let i = self.offset_of(p);
        let (b, g, r) = (self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]);
        Some([r, g, b])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each pixel's blue channel holds its index, so crops are easy to check.
    fn numbered(width: i32, height: i32) -> Image {
        let pixels = (0..width * height)
            .flat_map(|i| [i as u8, 0, 0, 255])
            .collect();
        Image {
            width,
            height,
            pixels,
        }
    }

    fn blues(image: &Image) -> Vec<u8> {
        image.pixels.iter().step_by(4).copied().collect()
    }

    #[test]
    fn crop_takes_the_right_pixels() {
        let crop = numbered(4, 3).crop(Rect::new(1, 1, 3, 3)).unwrap();
        assert_eq!((crop.width, crop.height), (2, 2));
        assert_eq!(blues(&crop), [5, 6, 9, 10]);
    }

    #[test]
    fn crop_is_clipped_to_the_image() {
        let crop = numbered(4, 3).crop(Rect::new(-5, 2, 2, 99)).unwrap();
        assert_eq!(blues(&crop), [8, 9]);
        assert_eq!(numbered(4, 3).crop(Rect::new(4, 0, 9, 3)), None);
    }

    #[test]
    fn hex_color_reads_bgra() {
        let image = Image {
            width: 1,
            height: 1,
            pixels: vec![0xED, 0x6F, 0x2F, 255],
        };
        let origin = Point { x: 0, y: 0 };
        assert_eq!(image.hex_color(origin).as_deref(), Some("#2F6FED"));
        assert_eq!(image.hex_color(Point { x: 1, y: 0 }), None);
    }
}
