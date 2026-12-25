//! Process-wide setup.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};
use windows::core::{HSTRING, Result, w};

use super::window::WindowRef;

/// Must run before any window exists, so every coordinate is a physical pixel.
pub fn init() -> Result<()> {
    // SAFETY: plain calls on the main thread, before any window or COM use.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        OleInitialize(None)
    }
}

/// Tests share one process but each runs on its own thread, so only COM is set up.
#[cfg(test)]
pub fn init_com() {
    // SAFETY: a plain call.
    let _ = unsafe { OleInitialize(None) };
}

/// GDI and USER objects this process holds; grows when something is leaked.
#[cfg(test)]
pub fn open_handles() -> u32 {
    use windows::Win32::System::Threading::{
        GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources,
    };
    // SAFETY: plain queries about this process.
    unsafe {
        let process = GetCurrentProcess();
        GetGuiResources(process, GR_GDIOBJECTS) + GetGuiResources(process, GR_USEROBJECTS)
    }
}

/// Returns `false` when another instance already runs.
pub fn claim_single_instance() -> Result<bool> {
    // SAFETY: the name is a valid literal. The handle is left open on purpose:
    // the mutex must live as long as the process.
    unsafe {
        CreateMutexW(None, false, w!("Local\\SniprPro.SingleInstance"))?;
        Ok(GetLastError() != ERROR_ALREADY_EXISTS)
    }
}

/// With an `owner`, that window does not react until the message is closed.
pub fn show_error(owner: Option<WindowRef>, message: &str) {
    // SAFETY: both strings outlive the call; a stale owner only makes it fail.
    unsafe {
        MessageBoxW(
            owner.map(|w| w.0),
            &HSTRING::from(message),
            w!("Snipr Pro"),
            MB_ICONERROR,
        );
    }
}

/// Local time as `2026-12-25_09-05-07`: sortable and valid in a file name.
pub fn timestamp() -> String {
    // SAFETY: a plain query.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Local time as `09:05`.
pub fn clock_time() -> String {
    // SAFETY: a plain query.
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

pub fn ask_yes_no(question: &str) -> bool {
    let style = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND;
    // SAFETY: both strings outlive the call.
    let answer = unsafe { MessageBoxW(None, &HSTRING::from(question), w!("Snipr Pro"), style) };
    answer == IDYES
}

/// Whether the taskbar and notifications are dark, which the user can set apart
/// from the mode for apps. Light when the setting is missing.
pub fn uses_dark_theme() -> bool {
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: `light` is a DWORD and `size` holds its exact size.
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        );
    }
    light == 0
}
