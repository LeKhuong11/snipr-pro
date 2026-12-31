//! Creates windows and turns raw messages into safe `Event`s.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, InvalidateRect, RGN_DIFF, RGN_ERROR, ScreenToClient,
    SetWindowRgn, UpdateWindow, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::HDROP;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use super::dragdrop::Dropped;
use super::tray::create_icon;
use crate::geometry::{Point, Rect};

/// Sent by the tray icon; the mouse message is in `lParam`.
pub(super) const WM_TRAY: u32 = WM_APP + 1;
/// Sent by a second launch to the instance that already runs.
const WM_LAUNCHED_AGAIN: u32 = WM_APP + 2;
const WM_POPUP_CLOSED: u32 = WM_APP + 3;
const HIDDEN_CLASS: PCWSTR = w!("SniprPro.Hidden");
const EDITOR_CLASS: PCWSTR = w!("SniprPro.Editor");
const WM_WINDOWS_CHANGED: u32 = WM_APP + 4;
const WM_DEACTIVATED: u32 = WM_APP + 5;
const WM_WOKEN: u32 = WM_APP + 6;
const TIMER_ID: usize = 1;
/// The pencil that Windows uses for handwriting. The `windows` crate has no name for it.
const IDC_PEN: PCWSTR = PCWSTR(32631 as _);
const DEFAULT_DPI: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Escape,
    Enter,
    Space,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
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
    /// One UTF-16 unit of typed text, control characters included.
    Typed(u16),
    /// Replaces the second `LeftDown` of a double click. Sent to editors and pins.
    DoubleClick(Point),
    /// Wheel notches; positive means up or left.
    Wheel {
        at: Point,
        dx: f32,
        dy: f32,
    },
    /// The window has a new size or display scaling.
    Resized,
    Dropped(Dropped),
    /// The user switched to another window.
    Deactivated,
    /// The user wants to close the window; it stays until its owner drops it.
    Close,
    CaptureHotkey,
    /// The user started the app while it was already running.
    LaunchedAgain,
    /// The mouse left the window. Sent only to popups.
    MouseLeave,
    Timer,
    /// The popup is done and can be destroyed.
    PopupClosed(WindowRef),
    /// An editor or pin was closed, or one of them has a request.
    WindowsChanged,
    TrayClick,
    TrayMenu,
    /// Work on another thread has a result.
    Woken,
    /// Explorer restarted: tray icons must be added again.
    TaskbarCreated,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Never shown; receives hotkeys and tray messages.
    Hidden,
    /// Borderless and topmost, with a crosshair cursor.
    Overlay,
    /// Topmost with a transparent background; never takes keyboard focus.
    Popup,
    /// A normal window with a title bar that accepts dropped files.
    Editor,
    /// Borderless and topmost, with adjustable opacity.
    Pin,
    /// A layered, click-through guide with a hole for the live capture region.
    ScrollGuide,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cursor {
    Arrow,
    Cross,
    Pen,
    Text,
    Hidden,
    Move,
    ResizeNwSe,
    ResizeNeSw,
    ResizeWe,
    ResizeNs,
}

struct Shared {
    handler: RefCell<Box<dyn FnMut(WindowRef, Event)>>,
    /// Smallest size inside the frame, at 100% scaling.
    min_size: Cell<(i32, i32)>,
}

/// Sends `Event::Woken` to a window from any thread.
#[derive(Clone, Copy)]
pub struct Waker(isize);

impl Waker {
    pub fn wake(self) {
        let window = HWND(self.0 as _);
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { PostMessageW(Some(window), WM_WOKEN, WPARAM(0), LPARAM(0)) };
    }
}

/// A borrowed window handle, passed to event handlers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowRef(pub(super) HWND);

impl WindowRef {
    pub fn waker(self) -> Waker {
        Waker(self.0.0 as isize)
    }

    pub fn redraw(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { InvalidateRect(Some(self.0), None, false) };
    }

    /// Runs a pending paint immediately instead of waiting for the message loop.
    pub fn paint_now(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { UpdateWindow(self.0) };
    }

    pub fn show_without_focus(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
    }

    /// Leaves the window out of screenshots while it stays visible. Fails before
    /// Windows 10 version 2004.
    pub fn exclude_from_capture(self) -> Result<()> {
        // SAFETY: a stale handle only makes the call fail.
        unsafe { SetWindowDisplayAffinity(self.0, WDA_EXCLUDEFROMCAPTURE) }
    }

    pub fn hide(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    /// Sends one `Event::Timer` after `delay_ms`, unless started again or stopped.
    pub fn start_timer(self, delay_ms: u32) {
        // SAFETY: a stale handle only makes the call fail.
        unsafe { SetTimer(Some(self.0), TIMER_ID, delay_ms, None) };
    }

    pub fn stop_timer(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { KillTimer(Some(self.0), TIMER_ID) };
    }

    /// Asks for one `Event::MouseLeave` when the mouse leaves.
    pub fn watch_mouse_leave(self) {
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.0,
            dwHoverTime: 0,
        };
        // SAFETY: `request` is initialized and carries its own size.
        let _ = unsafe { TrackMouseEvent(&mut request) };
    }

    /// Tells this window that `popup` is done.
    pub fn post_popup_closed(self, popup: WindowRef) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe {
            PostMessageW(
                Some(self.0),
                WM_POPUP_CLOSED,
                WPARAM(popup.0.0 as usize),
                LPARAM(0),
            )
        };
    }

    pub fn show_and_focus(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { ShowWindow(self.0, SW_SHOW) };
        self.focus();
    }

    pub fn post_windows_changed(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { PostMessageW(Some(self.0), WM_WINDOWS_CHANGED, WPARAM(0), LPARAM(0)) };
    }

    /// Size inside the window frame.
    pub fn inner_size(self) -> (i32, i32) {
        let mut area = RECT::default();
        // SAFETY: `area` is a valid out pointer.
        let _ = unsafe { GetClientRect(self.0, &mut area) };
        (area.right, area.bottom)
    }

    /// Position on the screen, frame included.
    pub fn area(self) -> Rect {
        let mut area = RECT::default();
        // SAFETY: `area` is a valid out pointer.
        let _ = unsafe { GetWindowRect(self.0, &mut area) };
        area.into()
    }

    pub fn set_area(self, r: Rect) {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { SetWindowPos(self.0, None, r.left, r.top, r.width(), r.height(), flags) };
    }

    /// From 0.0 to 1.0. Only for layered windows, which stay invisible without it.
    pub fn set_opacity(self, opacity: f32) {
        let alpha = (opacity * 255.0).round() as u8;
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { SetLayeredWindowAttributes(self.0, COLORREF(0), alpha, LWA_ALPHA) };
    }

    pub fn set_cutout(self, outer: Rect, hole: Rect) -> Result<()> {
        // SAFETY: both regions are ours until SetWindowRgn takes ownership of the outer one.
        unsafe {
            let region = CreateRectRgn(outer.left, outer.top, outer.right, outer.bottom);
            if region.is_invalid() {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_FAIL,
                ));
            }
            let cutout = CreateRectRgn(hole.left, hole.top, hole.right, hole.bottom);
            let installed = if cutout.is_invalid() {
                false
            } else {
                let combined = CombineRgn(Some(region), Some(region), Some(cutout), RGN_DIFF);
                let _ = DeleteObject(cutout.into());
                combined != RGN_ERROR && SetWindowRgn(self.0, Some(region), false) != 0
            };
            if installed {
                Ok(())
            } else {
                let _ = DeleteObject(region.into());
                Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_FAIL,
                ))
            }
        }
    }

    /// 1.0 at 100% display scaling.
    pub fn scale(self) -> f32 {
        // SAFETY: a stale handle returns 0.
        match unsafe { GetDpiForWindow(self.0) } {
            0 => 1.0,
            dpi => dpi as f32 / DEFAULT_DPI,
        }
    }

    pub fn use_dark_title_bar(self, dark: bool) {
        let dark = BOOL::from(dark);
        // SAFETY: the value is a BOOL passed with its size. Windows versions that
        // do not know the attribute only return an error.
        let _ = unsafe {
            DwmSetWindowAttribute(
                self.0,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            )
        };
    }

    pub fn focus(self) {
        // SAFETY: a stale handle only makes the call fail.
        let _ = unsafe { SetForegroundWindow(self.0) };
    }
}

/// Owns a window and its event handler; destroys the window on drop.
pub struct Window {
    handle: WindowRef,
    shared: Rc<Shared>,
}

impl Window {
    pub fn new(
        kind: Kind,
        area: Rect,
        handler: impl FnMut(WindowRef, Event) + 'static,
    ) -> Result<Self> {
        let (class, cursor, style, ex_style) = match kind {
            Kind::Hidden => (HIDDEN_CLASS, IDC_ARROW, WS_POPUP, WS_EX_TOOLWINDOW),
            Kind::Overlay => (
                w!("SniprPro.Overlay"),
                IDC_CROSS,
                WS_POPUP,
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            ),
            Kind::Popup => (
                w!("SniprPro.Popup"),
                IDC_HAND,
                WS_POPUP,
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            ),
            Kind::Editor => (
                EDITOR_CLASS,
                IDC_ARROW,
                WS_OVERLAPPEDWINDOW,
                WS_EX_ACCEPTFILES,
            ),
            Kind::Pin => (
                w!("SniprPro.Pin"),
                IDC_SIZEALL,
                WS_POPUP,
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            ),
            Kind::ScrollGuide => (
                w!("SniprPro.ScrollGuide"),
                IDC_ARROW,
                WS_POPUP,
                WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
            ),
        };
        let shared = Rc::new(Shared {
            handler: RefCell::new(Box::new(handler)),
            min_size: Cell::default(),
        });
        // SAFETY: `window_proc` matches WNDPROC. The user-data pointer stays valid
        // because `Window` keeps the Rc until after it clears the pointer in `drop`.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?.into();
            // Registering an existing class fails, which is fine: it is identical.
            if kind != Kind::Editor {
                RegisterClassW(&WNDCLASSW {
                    style: if kind == Kind::Pin {
                        CS_DBLCLKS
                    } else {
                        WNDCLASS_STYLES(0)
                    },
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    hCursor: if matches!(kind, Kind::Overlay | Kind::Pin) {
                        HCURSOR::default()
                    } else {
                        LoadCursorW(None, cursor)?
                    },
                    lpszClassName: class,
                    ..Default::default()
                });
            } else if GetClassInfoW(Some(instance), class, &mut WNDCLASSW::default()).is_err() {
                RegisterClassW(&WNDCLASSW {
                    style: CS_DBLCLKS,
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    // The class keeps the icon until the process ends.
                    hIcon: create_icon()?,
                    // No cursor: editors set their own while the mouse moves.
                    lpszClassName: class,
                    ..Default::default()
                });
            }
            let hwnd = CreateWindowExW(
                ex_style,
                class,
                w!("Snipr Pro"),
                style,
                area.left,
                area.top,
                area.width(),
                area.height(),
                None,
                None,
                Some(instance),
                None,
            )?;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&shared) as isize);
            hwnd
        };
        let window = Self {
            handle: WindowRef(hwnd),
            shared,
        };
        if kind == Kind::Popup {
            make_transparent(hwnd)?;
        }
        Ok(window)
    }

    /// The user cannot make the window smaller than this; sizes at 100% scaling.
    pub fn set_min_size(&self, width: i32, height: i32) {
        self.shared.min_size.set((width, height));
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

/// Lets the desktop show through wherever the window paints with alpha.
fn make_transparent(hwnd: HWND) -> Result<()> {
    // SAFETY: the region is ours and freed after the call. An empty blur region
    // turns on per-pixel alpha without blurring anything.
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        let result = DwmEnableBlurBehindWindow(
            hwnd,
            &DWM_BLURBEHIND {
                dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                fEnable: true.into(),
                hRgnBlur: region,
                ..Default::default()
            },
        );
        let _ = DeleteObject(region.into());
        result
    }
}

/// Waits until hidden windows are really gone from the screen.
pub fn wait_for_screen_update() {
    // SAFETY: a plain call.
    let _ = unsafe { DwmFlush() };
}

pub fn foreground() -> Option<WindowRef> {
    // SAFETY: a plain query. Callers may use a stale handle only through checked wrappers.
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid()).then_some(WindowRef(hwnd))
}

/// Mouse travel, in pixels, that turns a press into a drag.
pub fn drag_threshold() -> i32 {
    // SAFETY: a plain metric query.
    unsafe { GetSystemMetrics(SM_CXDRAG) }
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

pub fn set_cursor(cursor: Cursor) {
    let name = match cursor {
        Cursor::Arrow => Some(IDC_ARROW),
        Cursor::Cross => Some(IDC_CROSS),
        Cursor::Pen => Some(IDC_PEN),
        Cursor::Text => Some(IDC_IBEAM),
        Cursor::Hidden => None,
        Cursor::Move => Some(IDC_SIZEALL),
        Cursor::ResizeNwSe => Some(IDC_SIZENWSE),
        Cursor::ResizeNeSw => Some(IDC_SIZENESW),
        Cursor::ResizeWe => Some(IDC_SIZEWE),
        Cursor::ResizeNs => Some(IDC_SIZENS),
    };
    // SAFETY: system cursors are shared and never freed.
    unsafe { SetCursor(name.and_then(|name| LoadCursorW(None, name).ok())) };
}

/// Ends `pump_until` on another thread of this process.
pub(super) fn quit_thread(id: u32) {
    // SAFETY: only posts a message; an ended thread only makes the call fail.
    let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: a plain query. The sign bit means "down".
    unsafe { GetKeyState(key.0.into()) < 0 }
}

pub fn ctrl_is_down() -> bool {
    is_down(VK_CONTROL)
}

pub fn shift_is_down() -> bool {
    is_down(VK_SHIFT)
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
        c if c == VK_DELETE.0 => Some(Key::Delete),
        c if c == VK_LEFT.0 => Some(Key::Left),
        c if c == VK_RIGHT.0 => Some(Key::Right),
        c if c == VK_UP.0 => Some(Key::Up),
        c if c == VK_DOWN.0 => Some(Key::Down),
        c if c == VK_HOME.0 => Some(Key::Home),
        c if c == VK_END.0 => Some(Key::End),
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

/// Wheel messages carry screen coordinates.
fn wheel(hwnd: HWND, wparam: WPARAM, lparam: LPARAM, horizontal: bool) -> Event {
    let Point { x, y } = point_from(lparam);
    let mut at = POINT { x, y };
    // SAFETY: `at` is a valid in/out pointer.
    let _ = unsafe { ScreenToClient(hwnd, &mut at) };
    let notches = f32::from((wparam.0 >> 16) as i16) / WHEEL_DELTA as f32;
    Event::Wheel {
        at: Point { x: at.x, y: at.y },
        // A positive horizontal wheel means right.
        dx: if horizontal { -notches } else { 0.0 },
        dy: if horizontal { 0.0 } else { notches },
    }
}

fn to_event(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Event> {
    match msg {
        WM_LBUTTONDBLCLK => Some(Event::DoubleClick(point_from(lparam))),
        WM_CHAR => Some(Event::Typed(wparam.0 as u16)),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(wheel(hwnd, wparam, lparam, msg == WM_MOUSEHWHEEL)),
        WM_SIZE | WM_DPICHANGED => Some(Event::Resized),
        WM_DROPFILES => Some(Event::Dropped(Dropped(HDROP(wparam.0 as _)))),
        WM_DEACTIVATED => Some(Event::Deactivated),
        WM_CLOSE => Some(Event::Close),
        WM_WINDOWS_CHANGED => Some(Event::WindowsChanged),
        WM_WOKEN => Some(Event::Woken),
        WM_PAINT => Some(Event::Paint),
        WM_MOUSEMOVE => Some(Event::MouseMove(point_from(lparam))),
        WM_LBUTTONDOWN => Some(Event::LeftDown(point_from(lparam))),
        WM_LBUTTONUP => Some(Event::LeftUp(point_from(lparam))),
        WM_RBUTTONUP => Some(Event::RightUp),
        WM_KEYDOWN => key_from(wparam).map(Event::KeyDown),
        WM_KEYUP => key_from(wparam).map(Event::KeyUp),
        WM_HOTKEY => Some(Event::CaptureHotkey),
        WM_LAUNCHED_AGAIN => Some(Event::LaunchedAgain),
        WM_POPUP_CLOSED => Some(Event::PopupClosed(WindowRef(HWND(wparam.0 as _)))),
        WM_MOUSELEAVE => Some(Event::MouseLeave),
        WM_TIMER => Some(Event::Timer),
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
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Shared;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        Rc::increment_strong_count(ptr);
        let shared = Rc::from_raw(ptr);
        match msg {
            WM_GETMINMAXINFO => {
                let limits = &mut *(lparam.0 as *mut MINMAXINFO);
                limits.ptMinTrackSize = min_outer_size(hwnd, shared.min_size.get());
                return LRESULT(0);
            }
            WM_ACTIVATE if wparam.0 as u32 & 0xFFFF == WA_INACTIVE => {
                // Posted, so slow work does not hold up the window that takes over,
                // such as the capture overlay.
                let _ = PostMessageW(Some(hwnd), WM_DEACTIVATED, WPARAM(0), LPARAM(0));
            }
            // Only framed windows resize; a pin keeps its pixels on every monitor.
            WM_DPICHANGED if GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 => {
                // Windows suggests where the window should be at the new scaling.
                let r = Rect::from(*(lparam.0 as *const RECT));
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.width(), r.height(), flags);
            }
            _ => {}
        }
        if let Some(event) = to_event(hwnd, msg, wparam, lparam) {
            // Already borrowed means a nested message: use the default handling.
            if let Ok(mut handle) = shared.handler.try_borrow_mut() {
                match event {
                    // Keep receiving the mouse when a drag leaves the window.
                    Event::LeftDown(_) | Event::DoubleClick(_) => {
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
            if event == Event::Close {
                // The default would destroy a window that `Window` still owns.
                return LRESULT(0);
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// The smallest window whose inside is `inner`, given at 100% scaling.
fn min_outer_size(hwnd: HWND, inner: (i32, i32)) -> POINT {
    let scale = WindowRef(hwnd).scale();
    let px = |size: i32| (size as f32 * scale).round() as i32;
    let mut outer = RECT {
        right: px(inner.0),
        bottom: px(inner.1),
        ..Default::default()
    };
    // SAFETY: `outer` is a valid in/out pointer.
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
        let ex_style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let dpi = (scale * DEFAULT_DPI) as u32;
        let _ = AdjustWindowRectExForDpi(&mut outer, style, false, ex_style, dpi);
    }
    POINT {
        x: outer.right - outer.left,
        y: outer.bottom - outer.top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_has_a_pen_cursor() {
        // SAFETY: system cursors are shared and never freed.
        assert!(unsafe { LoadCursorW(None, IDC_PEN) }.is_ok());
    }
}
