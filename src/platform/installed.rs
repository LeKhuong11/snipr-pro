//! The entry the installer made in Windows Settings.

use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, Result, w};

/// Written by `installer/snipr-pro.wxs`.
const ENTRY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Snipr Pro");
const MAX_TEXT: usize = 512;

/// Windows only knows the version that was installed, not later updates from within
/// the app. Does nothing for a copy that was not installed.
pub fn show_version(version: &str) -> Result<()> {
    let exe = std::env::current_exe()?;
    // The icon is the exe that was installed.
    let is_installed = read(w!("DisplayIcon"))
        .is_some_and(|path| path.eq_ignore_ascii_case(&exe.to_string_lossy()));
    if !is_installed {
        return Ok(());
    }
    let text: Vec<u16> = version.encode_utf16().chain([0]).collect();
    // SAFETY: the names are zero-terminated and outlive the call, and the data is
    // passed with its size in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            ENTRY,
            w!("DisplayVersion"),
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            size_of_val(text.as_slice()) as u32,
        )
        .ok()
    }
}

fn read(name: PCWSTR) -> Option<String> {
    let mut text = [0u16; MAX_TEXT];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the buffer is passed with its size in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ENTRY,
            name,
            RRF_RT_REG_SZ,
            None,
            Some((&raw mut text).cast()),
            Some(&mut size),
        )
    };
    let text = &text[..size as usize / 2];
    result
        .is_ok()
        .then(|| String::from_utf16_lossy(text).trim_end_matches('\0').into())
}
