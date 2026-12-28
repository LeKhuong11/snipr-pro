//! Observes wheel input during a scroll capture without consuming it.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{E_FAIL, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_MOUSEWHEEL,
};

use super::Result;
use super::window::{pump_until, quit_thread};
use crate::geometry::{Point, Rect};

/// Whether the wheel turned over the watched area since the last `take`.
static MOVED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Set only on the thread that owns the hook.
    static AREA: Cell<Rect> = Cell::default();
}

/// Only one may exist at a time.
pub struct ScrollWheel {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl ScrollWheel {
    pub fn watch(area: Rect) -> Result<Self> {
        MOVED.store(false, Ordering::Relaxed);
        // Every mouse event waits for the hook to answer, and the main thread is
        // often busy capturing. On that thread the mouse would stutter everywhere.
        let (sender, receiver) = mpsc::channel();
        let thread = thread::spawn(move || {
            AREA.set(area);
            let hook = install();
            let installed = hook.is_ok();
            // SAFETY: a plain query.
            let id = unsafe { GetCurrentThreadId() };
            let _ = sender.send(hook.as_ref().map(|_| id).map_err(Clone::clone));
            if installed {
                pump_until(|| false);
            }
        });
        let thread_id = receiver.recv().unwrap_or_else(|_| Err(E_FAIL.into()))?;
        Ok(Self {
            thread_id,
            thread: Some(thread),
        })
    }

    pub fn take() -> bool {
        MOVED.swap(false, Ordering::Relaxed)
    }
}

impl Drop for ScrollWheel {
    fn drop(&mut self) {
        quit_thread(self.thread_id);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Hook(HHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: this type owns the hook, and releases it once on the installing thread.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

fn install() -> Result<Hook> {
    // SAFETY: `msg` is a valid out pointer, and the callback has HOOKPROC's
    // signature and lives for the entire hook.
    unsafe {
        // Creates the thread's message queue, without which `quit_thread` could fail.
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
        let module = GetModuleHandleW(None)?;
        SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), Some(module.into()), 0).map(Hook)
    }
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && message.0 == WM_MOUSEWHEEL as usize {
        // SAFETY: Windows supplies an MSLLHOOKSTRUCT for this wheel event.
        let at = unsafe { (*(data.0 as *const MSLLHOOKSTRUCT)).pt };
        let area = AREA.try_with(Cell::get).unwrap_or_default();
        if area.contains(Point { x: at.x, y: at.y }) {
            MOVED.store(true, Ordering::Relaxed);
        }
    }
    // SAFETY: the original hook arguments are passed on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_thread_ends_with_its_owner() {
        // `drop` waits for the thread, so this would hang if it did not end.
        for _ in 0..3 {
            drop(ScrollWheel::watch(Rect::new(0, 0, 10, 10)).unwrap());
        }
        assert!(!ScrollWheel::take());
    }
}
