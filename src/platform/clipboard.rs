//! Writes images and text to the clipboard.

use std::time::Duration;

use windows::Win32::Foundation::{E_FAIL, GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIBV5, CF_UNICODETEXT};
use windows::core::{Result, w};

use super::png;
use super::window::WindowRef;
use crate::image::Image;

/// Another app may hold the clipboard for a moment.
const OPEN_ATTEMPTS: u32 = 10;
const OPEN_RETRY_DELAY: Duration = Duration::from_millis(20);

const DIBV5_HEADER_LEN: u32 = 124;
const BI_BITFIELDS: u32 = 3;
const LCS_SRGB: u32 = 0x7352_4742;
const LCS_GM_IMAGES: u32 = 4;

struct OpenedClipboard;

impl OpenedClipboard {
    fn open(owner: WindowRef) -> Result<Self> {
        let mut attempt = 1;
        loop {
            // SAFETY: a plain call; success is balanced by `drop`.
            match unsafe { OpenClipboard(Some(owner.0)) } {
                Ok(()) => return Ok(Self),
                Err(e) if attempt == OPEN_ATTEMPTS => return Err(e),
                Err(_) => std::thread::sleep(OPEN_RETRY_DELAY),
            }
            attempt += 1;
        }
    }

    fn set(&self, format: u32, data: &[u8]) -> Result<()> {
        // SAFETY: the block is `data.len()` bytes and written while locked. The
        // system owns it once SetClipboardData succeeds; otherwise it is freed.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
            let target = GlobalLock(memory) as *mut u8;
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(E_FAIL.into());
            }
            target.copy_from_nonoverlapping(data.as_ptr(), data.len());
            let _ = GlobalUnlock(memory);
            if let Err(e) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(e);
            }
        }
        Ok(())
    }
}

impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        // SAFETY: this value exists only while the clipboard is open.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Copies an untouched capture. It goes into the Win+V history but is kept out
/// of cloud sync, because nothing in it has been redacted yet.
pub fn write_capture(owner: WindowRef, image: &Image) -> Result<()> {
    // Encode before opening, so other apps are not blocked meanwhile.
    let (png, dib) = (png::encode(image)?, dib_v5(image));
    let clipboard = OpenedClipboard::open(owner)?;
    // SAFETY: the clipboard is open, and the format names are valid literals.
    let (png_format, cloud_format) = unsafe {
        EmptyClipboard()?;
        (
            RegisterClipboardFormatW(w!("PNG")),
            RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
        )
    };
    clipboard.set(cloud_format, &0u32.to_ne_bytes())?;
    clipboard.set(png_format, &png)?;
    clipboard.set(CF_DIBV5.0.into(), &dib)
}

pub fn write_text(owner: WindowRef, text: &str) -> Result<()> {
    let utf16: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_ne_bytes)
        .collect();
    let clipboard = OpenedClipboard::open(owner)?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard()? };
    clipboard.set(CF_UNICODETEXT.0.into(), &utf16)
}

/// A BITMAPV5HEADER followed by the pixels, bottom row first: some apps do not
/// read top-down bitmaps.
fn dib_v5(image: &Image) -> Vec<u8> {
    let mut dib = Vec::with_capacity(DIBV5_HEADER_LEN as usize + image.pixels.len());
    let mut put = |value: u32| dib.extend_from_slice(&value.to_le_bytes());
    put(DIBV5_HEADER_LEN);
    put(image.width as u32);
    put(image.height as u32);
    put(1 | 32 << 16); // planes, bits per pixel
    put(BI_BITFIELDS);
    put(image.pixels.len() as u32);
    (0..4).for_each(|_| put(0)); // resolution, palette
    put(0x00FF_0000); // red mask
    put(0x0000_FF00); // green mask
    put(0x0000_00FF); // blue mask
    put(0xFF00_0000); // alpha mask
    put(LCS_SRGB);
    (0..12).for_each(|_| put(0)); // endpoints and gamma, unused for sRGB
    put(LCS_GM_IMAGES);
    (0..3).for_each(|_| put(0)); // color profile, reserved
    for row in image.pixels.chunks_exact(image.stride()).rev() {
        dib.extend_from_slice(row);
    }
    dib
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_has_a_full_header_and_bottom_up_rows() {
        let image = Image {
            width: 1,
            height: 2,
            pixels: vec![1, 2, 3, 255, 4, 5, 6, 255],
        };
        let dib = dib_v5(&image);
        let field = |i: usize| u32::from_le_bytes(dib[i..i + 4].try_into().unwrap());
        assert_eq!(field(0), 124);
        assert_eq!((field(4), field(8)), (1, 2));
        assert_eq!(field(16), BI_BITFIELDS);
        assert_eq!(field(40), 0x00FF_0000);
        assert_eq!(field(56), LCS_SRGB);
        assert_eq!(field(108), LCS_GM_IMAGES);
        assert_eq!(&dib[124..], [4, 5, 6, 255, 1, 2, 3, 255]);
    }
}
