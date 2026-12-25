//! Reads image files of any kind Windows knows.

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::Result;

use crate::image::{BYTES_PER_PIXEL, Image};

/// The largest texture every graphics card of the last decade can show.
const MAX_SIDE: u32 = 16384;

/// Transparent parts become white, so the result can be edited like a capture.
pub fn decode(bytes: &[u8]) -> Result<Image> {
    // SAFETY: COM was initialized by `process::init`. The stream copies `bytes`,
    // and `pixels` is exactly as large as the size and stride given with it.
    let mut image = unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = SHCreateMemStream(Some(bytes)).ok_or(E_FAIL)?;
        let decoder = factory.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &decoder.GetFrame(0)?,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut width, mut height) = (0, 0);
        converter.GetSize(&mut width, &mut height)?;
        if width == 0 || height == 0 || width.max(height) > MAX_SIDE {
            return Err(E_INVALIDARG.into());
        }
        let stride = width as usize * BYTES_PER_PIXEL;
        let mut pixels = vec![0; stride * height as usize];
        converter.CopyPixels(std::ptr::null(), stride as u32, &mut pixels)?;
        Image {
            width: width as i32,
            height: height as i32,
            pixels,
        }
    };
    for pixel in image.pixels.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
        let white = 255 - pixel[3];
        // Premultiplied channels never exceed alpha, so this cannot overflow.
        pixel.iter_mut().for_each(|c| *c = c.saturating_add(white));
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{png, process};

    #[test]
    fn transparent_pixels_turn_white() {
        process::init_com();
        let image = Image {
            width: 3,
            height: 1,
            pixels: vec![9, 8, 7, 255, 50, 50, 50, 0, 0, 0, 0, 128],
        };
        let decoded = decode(&png::encode(&image).unwrap()).unwrap();
        assert_eq!(decoded.pixels[..8], [9, 8, 7, 255, 255, 255, 255, 255]);
        assert_eq!(decoded.pixels[8..], [127, 127, 127, 255]);
    }

    #[test]
    fn other_files_are_an_error() {
        process::init_com();
        assert!(decode(b"not an image").is_err());
        assert!(decode(b"").is_err());
    }
}
