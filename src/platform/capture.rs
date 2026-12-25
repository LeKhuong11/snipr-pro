//! Copies the screen into an `Image` with GDI.

use std::ffi::c_void;

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{Error, Result};

use crate::geometry::Rect;
use crate::image::{BYTES_PER_PIXEL, Image};

struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: the handle came from GetDC(None) and is released once.
        unsafe { ReleaseDC(None, self.0) };
    }
}

/// A memory DC with a bitmap selected into it.
struct MemoryDc {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: this type owns both handles; the original object goes back
        // first because a selected bitmap cannot be deleted.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Captures `area`, given in screen coordinates.
pub fn capture(area: Rect) -> Result<Image> {
    if area.is_empty() {
        return Err(Error::from_hresult(E_FAIL));
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: area.width(),
            // Negative height means rows run top to bottom.
            biHeight: -area.height(),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let len = area.width() as usize * area.height() as usize * BYTES_PER_PIXEL;
    // SAFETY: every handle is checked and owned by a guard. `bits` points to
    // `len` bytes that stay valid while `memory` holds the bitmap.
    let mut pixels = unsafe {
        let screen = ScreenDc(GetDC(None));
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen.0), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let dc = CreateCompatibleDC(Some(screen.0));
        if dc.is_invalid() {
            let _ = DeleteObject(bitmap.into());
            return Err(Error::from_hresult(E_FAIL));
        }
        let memory = MemoryDc {
            dc,
            bitmap,
            previous: SelectObject(dc, bitmap.into()),
        };
        BitBlt(
            memory.dc,
            0,
            0,
            area.width(),
            area.height(),
            Some(screen.0),
            area.left,
            area.top,
            SRCCOPY,
        )?;
        let _ = GdiFlush();
        std::slice::from_raw_parts(bits as *const u8, len).to_vec()
    };
    // GDI leaves alpha at 0, which other apps would read as transparent.
    for pixel in pixels.as_chunks_mut::<BYTES_PER_PIXEL>().0 {
        pixel[3] = 255;
    }
    Ok(Image {
        width: area.width(),
        height: area.height(),
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::desktop::virtual_screen;
    use windows::Win32::System::Threading::{GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources};

    #[test]
    fn captures_the_whole_virtual_screen_opaque() {
        let area = virtual_screen();
        let image = capture(area).unwrap();
        assert_eq!((image.width, image.height), (area.width(), area.height()));
        assert!(image.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn does_not_leak_gdi_handles() {
        // SAFETY: the pseudo handle of the current process is always valid.
        let count = || unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) };
        let small = Rect::new(0, 0, 16, 16);
        capture(small).unwrap();
        let before = count();
        for _ in 0..200 {
            capture(small).unwrap();
        }
        // Other tests share the process, so allow a little noise.
        assert!(count() < before + 20);
    }

    #[test]
    fn empty_area_is_an_error() {
        assert!(capture(Rect::new(5, 5, 5, 9)).is_err());
    }
}
