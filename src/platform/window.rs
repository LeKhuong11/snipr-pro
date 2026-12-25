//! Creates windows and turns raw messages into safe `Event`s.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_ESCAPE, VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::geometry::{Point, Rect};

/// Sent by the tray icon; the mouse message is in `lParam`.
pub(super) const WM_TRAY: u32 = WM_APP + 1;
/// Sent by a second launch to the instance that already runs.
const WM_LAUNCHED_AGAIN: u32 = WM_APP + 2;
const HIDDEN_CLASS: PCWSTR = w!("SniprPro.Hidden");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Escape,
    Enter,
    Space,
    Char(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Paint,
    MouseMove(Point),
    LeftDown(Point),
    LeftUp(Point),
    RightUp,
    KeyDown(Key),
    KeyUp(Key),
    CaptureHotkey,
    /// The user started the app while it was already running.
    LaunchedAgain,
    TrayClick,
    TrayMenu,
    /// Explorer restarted: tray icons must be added again.
    TaskbarCreated,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Never shown; receives hotkeys and tray messages.
    Hidden,
    /// Borderless and topmost, with a crosshair cursor.
    Overlay,
}

type Handler = RefCell<Box<dyn FnMut(WindowRef, Event)>>;

/// A borrowed window handle, passed to event handlers.
#[derive(Clone, Copy, PartialEq)]
pub struct WindowRef(pub(super) HWND);

impl WindowRef {
    pub fn redraw(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { InvalidateRect(Some(self.0), None, false) };
    }

    /// Runs a pending paint immediately instead of waiting for the message loop.
    pub fn paint_now(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { UpdateWindow(self.0) };
    }

    pub fn show_and_focus(self) {
        // SAFETY: a stale handle only makes the calls fail.
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOW);
            let _ = SetForegroundWindow(self.0);
        }
    }
}

/// Owns a window and its event handler; destroys the window on drop.
pub struct Window {
    handle: WindowRef,
    _handler: Rc<Handler>,
}

impl Window {
    pub fn new(
        kind: Kind,
        area: Rect,
        handler: impl FnMut(WindowRef, Event) + 'static,
    ) -> Result<Self> {
        let (class, cursor, ex_style) = match kind {
            Kind::Hidden => (HIDDEN_CLASS, IDC_ARROW, WS_EX_TOOLWINDOW),
            Kind::Overlay => (
                w!("SniprPro.Overlay"),
                IDC_CROSS,
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            ),
        };
        let handler: Rc<Handler> = Rc::new(RefCell::new(Box::new(handler)));
        // SAFETY: `window_proc` matches WNDPROC. The user-data pointer stays valid
        // because `Window` keeps the Rc until after it clears the pointer in `drop`.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // Registering an existing class fails, which is fine: it is identical.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, cursor)?,
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                ex_style,
                class,
                w!("Snipr Pro"),
                WS_POPUP,
                area.left,
                area.top,
                area.width(),
                area.height(),
                None,
                None,
                Some(instance),
                None,
            )?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&handler) as isize);
            hwnd
        };
        Ok(Self {
            handle: WindowRef(hwnd),
            _handler: handler,
        })
    }

    pub fn handle(&self) -> WindowRef {
        self.handle
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: this type owns the window; no event is delivered after the
        // pointer is cleared.
        unsafe {
            SetWindowLongPtrW(self.handle.0, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.handle.0);
        }
    }
}

/// Dispatches messages until `done` returns true or the app quits.
pub fn pump_until(done: impl Fn() -> bool) {
    let mut msg = MSG::default();
    while !done() {
        // SAFETY: `msg` is a valid out pointer for the whole loop.
        unsafe {
            match GetMessageW(&mut msg, None, 0, 0).0 {
                0 => {
                    // Let the outer loop see the quit request too.
                    PostQuitMessage(msg.wParam.0 as i32);
                    return;
                }
                -1 => return,
                _ => {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

pub fn tell_running_instance() -> Result<()> {
    // SAFETY: the class name is a valid literal; a stale handle only fails.
    unsafe {
        let running = FindWindowW(HIDDEN_CLASS, None)?;
        PostMessageW(Some(running), WM_LAUNCHED_AGAIN, WPARAM(0), LPARAM(0))
    }
}

pub fn quit() {
    // SAFETY: only posts a message to the current thread.
    unsafe { PostQuitMessage(0) };
}

pub fn cursor_position() -> Result<Point> {
    let mut p = Default::default();
    // SAFETY: `p` is a valid out pointer.
    unsafe { GetCursorPos(&mut p)? };
    Ok(Point { x: p.x, y: p.y })
}

fn taskbar_created_message() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    // SAFETY: the name is a valid literal.
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn key_from(wparam: WPARAM) -> Option<Key> {
    let code = u16::try_from(wparam.0).ok()?;
    match code {
        c if c == VK_ESCAPE.0 => Some(Key::Escape),
        c if c == VK_RETURN.0 => Some(Key::Enter),
        c if c == VK_SPACE.0 => Some(Key::Space),
        // Virtual-key codes of A-Z are their ASCII capitals.
        0x41..=0x5A => char::from_u32(code.into()).map(Key::Char),
        _ => None,
    }
}

fn point_from(lparam: LPARAM) -> Point {
    // The halves are signed: they go negative while the mouse is captured.
    Point {
        x: (lparam.0 & 0xFFFF) as i16 as i32,
        y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    }
}

fn to_event(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
    match msg {
        WM_PAINT => Some(Event::Paint),
        WM_MOUSEMOVE => Some(Event::MouseMove(point_from(lparam))),
        WM_LBUTTONDOWN => Some(Event::LeftDown(point_from(lparam))),
        WM_LBUTTONUP => Some(Event::LeftUp(point_from(lparam))),
        WM_RBUTTONUP => Some(Event::RightUp),
        WM_KEYDOWN => key_from(wparam).map(Event::KeyDown),
        WM_KEYUP => key_from(wparam).map(Event::KeyUp),
        WM_HOTKEY => Some(Event::CaptureHotkey),
        WM_LAUNCHED_AGAIN => Some(Event::LaunchedAgain),
        WM_TRAY => match lparam.0 as u32 {
            WM_LBUTTONUP => Some(Event::TrayClick),
            WM_RBUTTONUP => Some(Event::TrayMenu),
            _ => None,
        },
        m if m == taskbar_created_message() => Some(Event::TaskbarCreated),
        _ => None,
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: user data is either 0 or a pointer to the handler that the owning
    // `Window` keeps alive; the extra strong count covers this call.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Handler;
        if !ptr.is_null()
            && let Some(event) = to_event(msg, wparam, lparam)
        {
            Rc::increment_strong_count(ptr);
            let handler = Rc::from_raw(ptr);
            // Already borrowed means a nested message: use the default handling.
            if let Ok(mut handle) = handler.try_borrow_mut() {
                match event {
                    // Keep receiving the mouse when a drag leaves the window.
                    Event::LeftDown(_) => {
                        SetCapture(hwnd);
                    }
                    Event::LeftUp(_) => {
                        let _ = ReleaseCapture();
                    }
                    _ => {}
                }
                handle(WindowRef(hwnd), event);
                if event == Event::Paint {
                    let _ = ValidateRect(Some(hwnd), None);
                }
                return LRESULT(0);
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}
