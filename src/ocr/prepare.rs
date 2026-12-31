//! Turns a picture into what Tesseract reads best: dark text on a light
//! background, in grey and enlarged.

use super::pieces::Grey;
use crate::config::behavior::READING_MAX_PIXELS;
use crate::image::{BYTES_PER_PIXEL, Image};

const MAX_ZOOM: i32 = 3;
/// Tesseract refuses pictures with a side of 32,768 or more.
const MAX_SIDE: i64 = 32_000;
const DARK_BELOW: usize = 128;
/// Pixels that are blended into one, along each axis.
const TAPS: usize = 4;
/// Pixels repeated beyond each edge, so that every blend has all its parts.
const MARGIN: usize = 2;

/// Rows of a BMP file take a multiple of this many bytes.
const BMP_ALIGN: usize = 4;
const BMP_HEADER: usize = 54;
const BMP_INFO_SIZE: i32 = 40;
const BMP_PLANES: u16 = 1;
const BMP_BITS: u16 = 8;

pub struct Prepared {
    /// A grey BMP file. Tesseract's library reads this format straight from
    /// memory, while it would first write a PGM file to the disk.
    pub bmp: Vec<u8>,
    pub zoom: i32,
}

/// `None` when the picture is too large to read.
pub fn prepare(image: &Image) -> Option<Prepared> {
    if is_too_large(image) {
        return None;
    }
    let mut grey = to_grey(image);
    if is_dark(&grey.pixels) {
        for value in &mut grey.pixels {
            *value = 255 - *value;
        }
    }
    prepare_grey(&grey)
}

/// The same for a picture that already has dark text on a light background.
pub fn prepare_grey(grey: &Grey) -> Option<Prepared> {
    let zoom = zoom_for(grey.width, grey.height)?;
    let mut bmp = bmp_header(grey.width * zoom, grey.height * zoom);
    enlarge(&grey.pixels, grey.width as usize, zoom as usize, &mut bmp);
    Some(Prepared { bmp, zoom })
}

/// Has no list of colors, which that library takes as shades of grey.
fn bmp_header(width: i32, height: i32) -> Vec<u8> {
    let data = (width as usize).next_multiple_of(BMP_ALIGN) * height as usize;
    let mut bmp = Vec::with_capacity(BMP_HEADER + data);
    bmp.extend(b"BM");
    bmp.extend(((BMP_HEADER + data) as u32).to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend((BMP_HEADER as u32).to_le_bytes());
    // A negative height means that the top row comes first.
    for number in [BMP_INFO_SIZE, width, -height] {
        bmp.extend(number.to_le_bytes());
    }
    bmp.extend(BMP_PLANES.to_le_bytes());
    bmp.extend(BMP_BITS.to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend((data as u32).to_le_bytes());
    bmp.resize(BMP_HEADER, 0);
    bmp
}

pub fn is_too_large(image: &Image) -> bool {
    zoom_for(image.width, image.height).is_none()
}

/// Whether a picture of this size can be enlarged as much as is best.
pub fn fits_enlarged(width: i32, height: i32) -> bool {
    zoom_for(width, height) == Some(MAX_ZOOM)
}

fn zoom_for(width: i32, height: i32) -> Option<i32> {
    (1..=MAX_ZOOM).rev().find(|&zoom| {
        let (width, height) = (i64::from(width * zoom), i64::from(height * zoom));
        width <= MAX_SIDE && height <= MAX_SIDE && width * height <= READING_MAX_PIXELS
    })
}

pub fn to_grey(image: &Image) -> Grey {
    let pixels = image.pixels.as_chunks::<BYTES_PER_PIXEL>().0.iter();
    let pixels = pixels
        .map(|p| {
            let (b, g, r) = (u32::from(p[0]), u32::from(p[1]), u32::from(p[2]));
            ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8
        })
        .collect();
    Grey {
        width: image.width,
        height: image.height,
        pixels,
    }
}

/// Text covers less than half of a picture, so the median is the background.
fn is_dark(grey: &[u8]) -> bool {
    let dark = grey
        .iter()
        .filter(|&&v| usize::from(v) < DARK_BELOW)
        .count();
    dark * 2 > grey.len()
}

/// Where the first of the `TAPS` pixels lies, counted from the pixel being
/// enlarged, and how much each one weighs.
struct Blend {
    first: isize,
    weights: [f32; TAPS],
}

/// One blend for each of the `zoom` pixels that a pixel turns into.
fn blends(zoom: usize) -> Vec<Blend> {
    let blend = |phase: usize| {
        let center = (phase as f32 + 0.5) / zoom as f32 - 0.5;
        let first = center.floor() - 1.0;
        Blend {
            first: first as isize,
            weights: std::array::from_fn(|i| cubic(center - first - i as f32)),
        }
    };
    (0..zoom).map(blend).collect()
}

/// Bicubic weight at a distance, with the same sharpness as in Pillow, which
/// prepared the pictures that the accuracy was first measured on.
fn cubic(distance: f32) -> f32 {
    const A: f32 = -0.5;
    let x = distance.abs();
    if x < 1.0 {
        ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * A
    } else {
        0.0
    }
}

fn to_byte(value: f32) -> u8 {
    // The cast keeps the result within 0 to 255.
    value.round() as u8
}

/// Appends the enlarged picture to `out`, first widening rows, then adding rows.
fn enlarge(grey: &[u8], width: usize, zoom: usize, out: &mut Vec<u8>) {
    let blends = blends(zoom);
    let mut wide = Vec::with_capacity(grey.len() * zoom);
    let mut padded = vec![0; width + 2 * MARGIN];
    for row in grey.chunks_exact(width) {
        padded[..MARGIN].fill(row[0]);
        padded[MARGIN..MARGIN + width].copy_from_slice(row);
        padded[MARGIN + width..].fill(row[width - 1]);
        for x in 0..width {
            for blend in &blends {
                let start = (x + MARGIN).wrapping_add_signed(blend.first);
                let parts = padded[start..start + TAPS].iter().zip(&blend.weights);
                wide.push(to_byte(parts.map(|(&v, w)| f32::from(v) * w).sum()));
            }
        }
    }

    let stride = width * zoom;
    let last = (grey.len() / width) as isize - 1;
    let padding = stride.next_multiple_of(BMP_ALIGN) - stride;
    for y in 0..=last {
        for blend in &blends {
            let [a, b, c, d]: [&[u8]; TAPS] = std::array::from_fn(|i| {
                let row = (y + blend.first + i as isize).clamp(0, last) as usize;
                &wide[row * stride..(row + 1) * stride]
            });
            let [wa, wb, wc, wd] = blend.weights;
            out.extend((0..stride).map(|x| {
                let blended = f32::from(a[x]) * wa
                    + f32::from(b[x]) * wb
                    + f32::from(c[x]) * wc
                    + f32::from(d[x]) * wd;
                to_byte(blended)
            }));
            out.resize(out.len() + padding, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(width: i32, height: i32, bgra: [u8; 4]) -> Image {
        Image {
            width,
            height,
            pixels: bgra.repeat((width * height) as usize),
        }
    }

    /// The rows without what pads them.
    fn data(prepared: &Prepared, width: i32) -> Vec<u8> {
        let width = (width * prepared.zoom) as usize;
        let rows = prepared.bmp[BMP_HEADER..].chunks_exact(width.next_multiple_of(BMP_ALIGN));
        rows.flat_map(|row| row[..width].to_vec()).collect()
    }

    #[test]
    fn the_picture_is_enlarged_as_far_as_the_limits_allow() {
        assert_eq!(zoom_for(100, 100), Some(3));
        assert_eq!(zoom_for(3840, 2160), Some(2));
        assert_eq!(zoom_for(1000, 20_000), Some(1));
        assert_eq!(zoom_for(1000, 32_001), None);
        assert_eq!(zoom_for(1, 1), Some(3));
    }

    #[test]
    fn dark_pictures_are_inverted() {
        let mut dark = filled(10, 10, [0x21, 0x1D, 0x1B, 255]);
        dark.pixels[55 * 4..56 * 4].fill(255);
        let prepared = prepare(&dark).unwrap();
        assert!(data(&prepared, 10)[0] > 200);

        let prepared = prepare(&filled(10, 10, [255; 4])).unwrap();
        assert_eq!(data(&prepared, 10)[0], 255);
    }

    #[test]
    fn the_header_matches_the_data() {
        let bmp = prepare(&filled(3, 2, [255; 4])).unwrap().bmp;
        let number = |at: usize| i32::from_le_bytes(bmp[at..at + 4].try_into().unwrap());
        assert!(bmp.starts_with(b"BM"));
        assert_eq!(number(2) as usize, bmp.len());
        assert_eq!(number(10), 54, "where the pixels start");
        // A negative height means that the top row comes first.
        assert_eq!((number(18), number(22)), (9, -6));
        assert_eq!(bmp[26..30], [1, 0, 8, 0], "one plane, 8 bits per pixel");
        // Every row takes 12 bytes, a multiple of four.
        assert_eq!(number(34), 72);
        assert_eq!(bmp.len(), 54 + 72);
    }

    #[test]
    fn flat_areas_stay_flat() {
        let prepared = prepare(&filled(7, 5, [128, 128, 128, 255])).unwrap();
        assert!(data(&prepared, 7).iter().all(|&grey| grey == 128));
    }

    #[test]
    fn enlarging_keeps_every_side_in_place() {
        // Black on the left, white on the right.
        let mut image = filled(4, 3, [255; 4]);
        for row in image.pixels.as_chunks_mut::<16>().0 {
            row[..4].fill(0);
        }
        let prepared = prepare(&image).unwrap();
        for row in data(&prepared, 4).as_chunks::<12>().0 {
            assert!(row[0] < 20 && row[11] > 235, "{row:?}");
        }
    }
}
