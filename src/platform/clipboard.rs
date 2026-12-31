//! Writes images and text to the clipboard.

use std::time::Duration;

use windows::Win32::Foundation::{E_FAIL, GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::HDROP;
use windows::core::{Result, w};

use super::dragdrop::first_file;
use super::window::WindowRef;
use super::{decode, png};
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

    /// What is on the clipboard still goes into the Win+V history.
    fn keep_off_cloud(&self) -> Result<()> {
        // SAFETY: the format name is a valid literal.
        let format = unsafe { RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")) };
        self.set(format, &0u32.to_ne_bytes())
    }

    /// `None` when the clipboard holds nothing in this format.
    fn get(&self, format: u32) -> Option<Vec<u8>> {
        // SAFETY: the clipboard owns the block and stays open meanwhile; the block
        // is copied while locked, up to its own size.
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let data = GlobalLock(memory) as *const u8;
            if data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(data, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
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
    write_image(owner, image, false)
}

/// Copies an image the user finished editing.
pub fn write_edited(owner: WindowRef, image: &Image) -> Result<()> {
    write_image(owner, image, true)
}

fn write_image(owner: WindowRef, image: &Image, allow_cloud: bool) -> Result<()> {
    // Encode before opening, so other apps are not blocked meanwhile.
    let (png, dib) = (png::encode(image)?, dib_v5(image));
    let clipboard = OpenedClipboard::open(owner)?;
    // SAFETY: the clipboard is open, and the format name is a valid literal.
    let png_format = unsafe {
        EmptyClipboard()?;
        RegisterClipboardFormatW(w!("PNG"))
    };
    if !allow_cloud {
        clipboard.keep_off_cloud()?;
    }
    clipboard.set(png_format, &png)?;
    clipboard.set(CF_DIBV5.0.into(), &dib)
}

pub fn write_text(owner: WindowRef, text: &str) -> Result<()> {
    write_unicode(owner, text, true)
}

/// Copies text from an untouched capture. Like the capture itself, it is kept out
/// of cloud sync.
pub fn write_captured_text(owner: WindowRef, text: &str) -> Result<()> {
    write_unicode(owner, text, false)
}

fn write_unicode(owner: WindowRef, text: &str, allow_cloud: bool) -> Result<()> {
    // Windows expects both characters at the end of a line.
    let utf16: Vec<u8> = text
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_ne_bytes)
        .collect();
    let clipboard = OpenedClipboard::open(owner)?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard()? };
    if !allow_cloud {
        clipboard.keep_off_cloud()?;
    }
    clipboard.set(CF_UNICODETEXT.0.into(), &utf16)
}

/// `None` when there is no image. A copied image file counts as one.
pub fn read_image(owner: WindowRef) -> Result<Option<Image>> {
    let clipboard = OpenedClipboard::open(owner)?;
    // SAFETY: the format name is a valid literal.
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    // SAFETY: the clipboard is open, and it keeps the file list.
    let files = unsafe { GetClipboardData(CF_HDROP.0.into()) };
    let bytes = if let Some(png) = clipboard.get(png_format) {
        png
    } else if let Some(dib) = clipboard.get(CF_DIB.0.into()) {
        bmp_file(&dib).ok_or(E_FAIL)?
    } else if let Some(path) = files.ok().and_then(|f| first_file(HDROP(f.0))) {
        std::fs::read(path)?
    } else {
        return Ok(None);
    };
    drop(clipboard);
    decode::decode(&bytes).map(Some)
}

pub fn read_text(owner: WindowRef) -> Result<Option<String>> {
    let clipboard = OpenedClipboard::open(owner)?;
    let Some(bytes) = clipboard.get(CF_UNICODETEXT.0.into()) else {
        return Ok(None);
    };
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|unit| u16::from_ne_bytes(*unit))
        .take_while(|unit| *unit != 0)
        .collect();
    Ok(Some(String::from_utf16_lossy(&units)))
}

/// Turns a clipboard bitmap into a .bmp file by adding the file header, so the
/// image decoder can read any bit depth. `None` when the data is cut off.
fn bmp_file(dib: &[u8]) -> Option<Vec<u8>> {
    const FILE_HEADER_LEN: u32 = 14;
    const OLD_HEADER_LEN: u32 = 40;
    let field = |i: usize| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let header_len = field(0)?;
    let (depth, compression, used_colors) = (field(12)? >> 16, field(16)?, field(32)?);
    // Newer headers contain the masks themselves.
    let masks = if header_len == OLD_HEADER_LEN && compression == BI_BITFIELDS {
        12
    } else {
        0
    };
    let colors = match depth {
        1..=8 if used_colors == 0 => 1 << depth,
        _ => used_colors,
    };
    let pixels_at = colors
        .checked_mul(4)?
        .checked_add(FILE_HEADER_LEN + masks)?
        .checked_add(header_len)?;
    let mut file = Vec::with_capacity(FILE_HEADER_LEN as usize + dib.len());
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&(FILE_HEADER_LEN + dib.len() as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&pixels_at.to_le_bytes());
    file.extend_from_slice(dib);
    Some(file)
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
    fn clipboard_bitmaps_decode_to_the_same_pixels() {
        crate::platform::process::init_com();
        let image = Image {
            width: 3,
            height: 2,
            pixels: (0..6).flat_map(|i| [i * 10, i, 200 - i, 255]).collect(),
        };
        let v5 = bmp_file(&dib_v5(&image)).unwrap();
        assert_eq!(decode::decode(&v5).unwrap(), image);

        // The older kind without alpha, which most apps put on the clipboard.
        let mut old = vec![0; 40];
        for (at, value) in [(0, 40u32), (4, 1), (8, 1), (12, 1 | 32 << 16)] {
            old[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        old.extend([1, 2, 3, 0]);
        let decoded = decode::decode(&bmp_file(&old).unwrap()).unwrap();
        assert_eq!(decoded.pixels, [1, 2, 3, 255]);
        assert_eq!(bmp_file(&old[..20]), None);
    }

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
