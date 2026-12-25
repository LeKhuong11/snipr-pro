//! The notification-area icon, its menu and its balloon messages.

use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

use super::window::{WM_TRAY, WindowRef, cursor_position};

const ICON_ID: u32 = 1;
const ICON_SIZE: i32 = 32;
const ICON_CORNER: i32 = 7;
const ACCENT_BGRA: [u8; 4] = [0xED, 0x6F, 0x2F, 255];
const WHITE_BGRA: [u8; 4] = [255; 4];

pub struct Tray {
    window: WindowRef,
    icon: HICON,
}

impl Tray {
    pub fn new(window: WindowRef) -> Result<Self> {
        let tray = Self {
            window,
            icon: create_icon()?,
        };
        tray.add();
        Ok(tray)
    }

    /// Also called again after Explorer restarts.
    pub fn add(&self) {
        let mut data = self.data(NIF_ICON | NIF_MESSAGE | NIF_TIP);
        copy_text(&mut data.szTip, "Snipr Pro (Win+Shift+S)");
        // SAFETY: `data` is initialized and carries its own size.
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    }

    pub fn notify(&self, message: &str) {
        let mut data = self.data(NIF_INFO);
        copy_text(&mut data.szInfoTitle, "Snipr Pro");
        copy_text(&mut data.szInfo, message);
        // SAFETY: `data` is initialized and carries its own size.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    /// Shows a menu at the cursor and returns the index of the chosen item.
    pub fn menu(&self, items: &[&str]) -> Result<Option<usize>> {
        let at = cursor_position()?;
        // SAFETY: the menu is destroyed on every path after it is created.
        unsafe {
            let menu = CreatePopupMenu()?;
            for (i, item) in items.iter().enumerate() {
                // Id 0 means "nothing chosen", so ids start at 1.
                let _ = AppendMenuW(menu, MF_STRING, i + 1, &HSTRING::from(*item));
            }
            // Without this the menu stays open when the user clicks elsewhere.
            let _ = SetForegroundWindow(self.window.0);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, self.window.0, None).0;
            let _ = DestroyMenu(menu);
            Ok(usize::try_from(chosen)
                .ok()
                .and_then(|id| id.checked_sub(1)))
        }
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.0,
            uID: ICON_ID,
            uFlags: flags,
            uCallbackMessage: WM_TRAY,
            hIcon: self.icon,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let data = self.data(NOTIFY_ICON_DATA_FLAGS(0));
        // SAFETY: removes our own icon, then frees the handle this type owns.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// Copies `text`, cut to fit and always zero-terminated.
fn copy_text(target: &mut [u16], text: &str) {
    let room = target.len() - 1;
    for (slot, unit) in target[..room].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

/// The app's icon. The caller owns the handle.
pub(super) fn create_icon() -> Result<HICON> {
    let pixels = icon_pixels();
    // All-zero mask: transparency comes from the alpha channel instead.
    let mask = [0u8; (ICON_SIZE * ICON_SIZE / 8) as usize];
    // SAFETY: both buffers match the given size and depth.
    unsafe {
        CreateIcon(
            None,
            ICON_SIZE,
            ICON_SIZE,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    }
}

/// White selection corners on a rounded accent square.
fn icon_pixels() -> Vec<u8> {
    let last = ICON_SIZE - 1;
    let mut pixels = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            // Distances from the nearest edge: the icon is symmetric.
            let (dx, dy) = (x.min(last - x), y.min(last - y));
            let (cx, cy) = (ICON_CORNER - dx, ICON_CORNER - dy);
            let outside = cx > 0 && cy > 0 && cx * cx + cy * cy > ICON_CORNER * ICON_CORNER;
            let bracket = (7..14).contains(&dx) && (7..10).contains(&dy)
                || (7..10).contains(&dx) && (7..14).contains(&dy);
            pixels.extend(match (outside, bracket) {
                (true, _) => [0; 4],
                (_, true) => WHITE_BGRA,
                _ => ACCENT_BGRA,
            });
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut_and_terminated() {
        let mut target = [0u16; 4];
        copy_text(&mut target, "abcdef");
        assert_eq!(target, [97, 98, 99, 0]);
    }
}
