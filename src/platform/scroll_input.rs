//! Observes wheel input during a scroll capture without consuming it.

use std::cell::Cell;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, MSLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_MOUSE_LL, WM_MOUSEWHEEL,
};

use super::Result;
use crate::geometry::{Point, Rect};

thread_local! {
    static WHEEL: Cell<Option<(Rect, bool)>> = const { Cell::new(None) };
}

pub struct ScrollWheel(HHOOK);

impl ScrollWheel {
    pub fn watch(area: Rect) -> Result<Self> {
        // SAFETY: the callback has HOOKPROC's signature and lives for the entire hook.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(on_mouse),
                Some(GetModuleHandleW(None)?.into()),
                0,
            )?
        };
        WHEEL.set(Some((area, false)));
        Ok(Self(hook))
    }

    pub fn take() -> bool {
        WHEEL.get().is_some_and(|(area, moved)| {
            WHEEL.set(Some((area, false)));
            moved
        })
    }
}

impl Drop for ScrollWheel {
    fn drop(&mut self) {
        WHEEL.set(None);
        // SAFETY: this type owns the hook, and releases it once on the installing thread.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && message.0 == WM_MOUSEWHEEL as usize {
        let _ = WHEEL.try_with(|wheel| {
            if let Some((area, false)) = wheel.get() {
                // SAFETY: Windows supplies an MSLLHOOKSTRUCT for this wheel event.
                let at = unsafe { (*(data.0 as *const MSLLHOOKSTRUCT)).pt };
                if area.contains(Point { x: at.x, y: at.y }) {
                    wheel.set(Some((area, true)));
                }
            }
        });
    }
    // SAFETY: the original hook arguments are passed on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}
