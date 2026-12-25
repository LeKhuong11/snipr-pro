//! Process-wide setup.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, Result, w};

/// Must run before any window exists, so every coordinate is a physical pixel.
pub fn init() -> Result<()> {
    // SAFETY: plain calls on the main thread, before any window or COM use.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        OleInitialize(None)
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

pub fn show_error(message: &str) {
    // SAFETY: both strings outlive the call.
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("Snipr Pro"), MB_ICONERROR);
    }
}
