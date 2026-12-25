//! Monitors and windows as they are on screen right now.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

use crate::geometry::Rect;

const DEFAULT_DPI: f32 = 96.0;

/// Desktop background windows: a click there means "the whole monitor".
const DESKTOP_CLASSES: [&str; 2] = ["Progman", "WorkerW"];

#[derive(Clone, Copy, Debug)]
pub struct Monitor {
    pub area: Rect,
    /// `area` without the taskbar.
    pub work_area: Rect,
    /// 1.0 at 100% display scaling.
    pub scale: f32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect::new(r.left, r.top, r.right, r.bottom)
    }
}

/// The box around all monitors; its origin may be negative.
pub fn virtual_screen() -> Rect {
    // SAFETY: plain metric queries.
    unsafe {
        let (x, y) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        Rect::new(
            x,
            y,
            x + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            y + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

pub fn monitors() -> Vec<Monitor> {
    let mut found: Vec<Monitor> = Vec::new();
    // SAFETY: the callback runs only during this call, while `found` is alive.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(on_monitor),
            LPARAM(&raw mut found as isize),
        );
    }
    found
}

extern "system" fn on_monitor(monitor: HMONITOR, _: HDC, area: *mut RECT, out: LPARAM) -> BOOL {
    let (mut dpi, mut dpi_y) = (0, 0);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Windows passes a valid rect, and `out` is the Vec from `monitors`.
    unsafe {
        let known = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_ok();
        let area = Rect::from(*area);
        let has_info = GetMonitorInfoW(monitor, &mut info).as_bool();
        (*(out.0 as *mut Vec<Monitor>)).push(Monitor {
            area,
            work_area: if has_info { info.rcWork.into() } else { area },
            scale: if known { dpi as f32 / DEFAULT_DPI } else { 1.0 },
        });
    }
    true.into()
}

/// Visible top-level windows, front to back, without the desktop background.
pub fn visible_windows(monitors: &[Monitor]) -> Vec<Rect> {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback runs only during this call, while `handles` is alive.
    unsafe {
        let _ = EnumWindows(Some(on_window), LPARAM(&raw mut handles as isize));
    }
    handles
        .into_iter()
        .filter_map(|hwnd| visible_bounds(hwnd, monitors))
        .collect()
}

extern "system" fn on_window(hwnd: HWND, out: LPARAM) -> BOOL {
    // SAFETY: `out` is the Vec from `visible_windows`.
    unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
    true.into()
}

fn visible_bounds(hwnd: HWND, monitors: &[Monitor]) -> Option<Rect> {
    let mut cloaked = 0u32;
    let mut bounds = RECT::default();
    let mut class = [0u16; 32];
    // SAFETY: each out pointer is valid and passed with its exact size. A window
    // that closed meanwhile only makes the calls fail.
    let (class_len, maximized) = unsafe {
        let click_through = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0;
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || click_through {
            return None;
        }
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
        (GetClassNameW(hwnd, &mut class), IsZoomed(hwnd).as_bool())
    };
    let class = String::from_utf16_lossy(&class[..class_len.max(0) as usize]);
    let bounds = Rect::from(bounds);
    if cloaked != 0 || bounds.is_empty() || DESKTOP_CLASSES.contains(&class.as_str()) {
        return None;
    }
    if maximized {
        // A maximized window reaches a few pixels past its monitor.
        let monitor = monitors.iter().find(|m| m.area.contains(bounds.center()))?;
        return bounds.intersect(&monitor.area);
    }
    Some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitors_lie_inside_the_virtual_screen() {
        let monitors = monitors();
        assert!(!monitors.is_empty());
        for m in &monitors {
            assert_eq!(m.area.intersect(&virtual_screen()), Some(m.area));
            assert_eq!(m.work_area.intersect(&m.area), Some(m.work_area));
            assert!(m.scale >= 1.0);
        }
    }

    #[test]
    fn listed_windows_are_never_empty() {
        assert!(visible_windows(&monitors()).iter().all(|w| !w.is_empty()));
    }
}
