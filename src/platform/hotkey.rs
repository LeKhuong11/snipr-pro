//! The capture hotkeys: Win+Shift+S and PrtScn.
//!
//! Windows reserves Win+Shift+S, so a low-level keyboard hook swallows the S and
//! injects a private hotkey instead. Going through a real hotkey keeps the Start
//! menu closed and gives this app the right to take keyboard focus.
//! The hook only compares keys; it never stores or logs them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

use super::window::{WindowRef, pump_until};

const RELAY_ID: i32 = 1;
const PRINT_SCREEN_ID: i32 = 2;
/// Exists on no common keyboard, so it cannot clash with a real shortcut.
const RELAY_KEY: VIRTUAL_KEY = VK_F24;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Pass,
    Swallow,
    SwallowAndCapture,
}

/// Decides what to do with an S key event. `held` says whether the S currently
/// down was swallowed, so its repeats and release are swallowed too.
fn on_s_key(down: bool, combo: bool, held: bool) -> (Action, bool) {
    match (down, held) {
        (true, true) => (Action::Swallow, true),
        (true, false) if combo => (Action::SwallowAndCapture, true),
        (false, true) => (Action::Swallow, false),
        _ => (Action::Pass, false),
    }
}

/// Registers PrtScn. Fails when another app already owns it.
pub fn register_print_screen(window: WindowRef) -> Result<()> {
    // SAFETY: a plain registration for a window of this thread.
    unsafe {
        RegisterHotKey(
            Some(window.0),
            PRINT_SCREEN_ID,
            MOD_NOREPEAT,
            VK_SNAPSHOT.0.into(),
        )
    }
}

pub fn unregister_print_screen(window: WindowRef) {
    // SAFETY: a plain call; it only fails when the key was not registered.
    let _ = unsafe { UnregisterHotKey(Some(window.0), PRINT_SCREEN_ID) };
}

/// Takes over Win+Shift+S for as long as the process runs.
pub fn take_over_win_shift_s(window: WindowRef) -> Result<()> {
    // SAFETY: a plain registration for a window of this thread.
    unsafe {
        RegisterHotKey(
            Some(window.0),
            RELAY_ID,
            MOD_WIN | MOD_SHIFT | MOD_NOREPEAT,
            RELAY_KEY.0.into(),
        )?;
    }
    // The hook has its own thread: Windows drops hooks that answer slowly, and
    // the main thread can be busy drawing.
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: `keyboard_hook` matches HOOKPROC and lives in this module.
        let hook = unsafe {
            GetModuleHandleW(None).and_then(|module| {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(module.into()), 0)
            })
        };
        let installed = hook.is_ok();
        let _ = sender.send(hook.map(|_| ()));
        if installed {
            pump_until(|| false);
        }
    });
    receiver
        .recv()
        .unwrap_or_else(|_| Err(windows::Win32::Foundation::E_FAIL.into()))
}

extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    static HELD: AtomicBool = AtomicBool::new(false);
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, lParam points to a KBDLLHOOKSTRUCT.
        let key = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        if key == u32::from(VK_S.0) {
            let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let combo = (is_down(VK_LWIN) || is_down(VK_RWIN))
                && is_down(VK_SHIFT)
                && !is_down(VK_CONTROL)
                && !is_down(VK_MENU);
            let (action, held) = on_s_key(down, combo, HELD.load(Ordering::Relaxed));
            HELD.store(held, Ordering::Relaxed);
            if action == Action::SwallowAndCapture {
                send_relay_key();
            }
            if action != Action::Pass {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: passes the event on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: a plain state query; the sign bit means "down now".
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

fn send_relay_key() {
    let event = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: RELAY_KEY,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [event(KEYBD_EVENT_FLAGS(0)), event(KEYEVENTF_KEYUP)];
    // SAFETY: the slice holds fully initialized INPUT values.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_captures_once_and_swallows_repeats_and_release() {
        assert_eq!(
            on_s_key(true, true, false),
            (Action::SwallowAndCapture, true)
        );
        assert_eq!(on_s_key(true, true, true), (Action::Swallow, true));
        assert_eq!(on_s_key(false, true, true), (Action::Swallow, false));
    }

    #[test]
    fn release_is_swallowed_even_after_the_modifiers_went_up() {
        assert_eq!(on_s_key(true, false, true), (Action::Swallow, true));
        assert_eq!(on_s_key(false, false, true), (Action::Swallow, false));
    }

    #[test]
    fn plain_s_is_untouched() {
        assert_eq!(on_s_key(true, false, false), (Action::Pass, false));
        assert_eq!(on_s_key(false, false, false), (Action::Pass, false));
        assert_eq!(on_s_key(false, true, false), (Action::Pass, false));
    }
}
