//! The entry the installer made in Windows Settings.

use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Written by `installer/snipr-pro.wxs`.
const APP_KEY: PCWSTR = w!("Software\\Snipr Pro");
const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
const VERSION_VALUE: PCWSTR = w!("DisplayVersion");
const MAX_TEXT: usize = 512;

/// Windows only knows the version that was installed, not later updates from within
/// the app. Does nothing for a copy that was not installed.
pub fn show_version(version: &str) -> Result<()> {
    let exe = std::env::current_exe()?;
    let is_installed = read(APP_KEY, w!("Path"))
        .is_some_and(|path| path.eq_ignore_ascii_case(&exe.to_string_lossy()));
    let product = read(APP_KEY, w!("ProductCode")).filter(|_| is_installed);
    let Some(product) = product else {
        return Ok(());
    };
    let key = HSTRING::from(format!("{UNINSTALL_KEY}\\{product}"));
    let key = PCWSTR(key.as_ptr());
    if read(key, VERSION_VALUE).is_none() {
        return Ok(());
    }
    let text: Vec<u16> = version.encode_utf16().chain([0]).collect();
    // SAFETY: the names are zero-terminated and outlive the call, and the data is
    // passed with its size in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            VERSION_VALUE,
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            size_of_val(text.as_slice()) as u32,
        )
        .ok()
    }
}

fn read(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut text = [0u16; MAX_TEXT];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the buffer is passed with its size in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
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
