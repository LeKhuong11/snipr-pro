//! Starting with Windows, through the current user's `Run` registry key.

use std::os::windows::ffi::OsStrExt;

use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, Result, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("Snipr Pro");
/// Windows ignores longer commands in this key.
const MAX_COMMAND: usize = 260;

/// The path of this exe in quotes, as zero-terminated UTF-16.
fn command() -> Result<Vec<u16>> {
    let quote = u16::from(b'"');
    let exe = std::env::current_exe()?;
    let path = exe.as_os_str().encode_wide();
    Ok([quote].into_iter().chain(path).chain([quote, 0]).collect())
}

/// False as well when the entry starts another copy of the app.
pub fn is_enabled() -> bool {
    is_enabled_in(RUN_KEY)
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    set_enabled_in(RUN_KEY, enabled)
}

fn is_enabled_in(key: PCWSTR) -> bool {
    let mut stored = [0u16; MAX_COMMAND + 1];
    let mut size = size_of_val(&stored) as u32;
    // SAFETY: the buffer is passed with its size in bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            VALUE_NAME,
            RRF_RT_REG_SZ,
            None,
            Some((&raw mut stored).cast()),
            Some(&mut size),
        )
    };
    let stored = &stored[..size as usize / 2];
    read.is_ok() && command().is_ok_and(|command| command == stored)
}

fn set_enabled_in(key: PCWSTR, enabled: bool) -> Result<()> {
    let command = command()?;
    // SAFETY: the names are valid literals, and the data is passed with its size
    // in bytes.
    unsafe {
        if enabled {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                VALUE_NAME,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                size_of_val(command.as_slice()) as u32,
            )
            .ok()
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key, VALUE_NAME).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::HSTRING;

    #[test]
    fn can_be_switched_on_and_off() {
        // A key of its own, so the test never changes what starts with Windows.
        const KEY: PCWSTR = w!("Software\\SniprProTest");
        assert!(!is_enabled_in(KEY));
        set_enabled_in(KEY, true).unwrap();
        assert!(is_enabled_in(KEY));
        let other = HSTRING::from("\"C:\\other.exe\"");
        // SAFETY: the data is passed with its size, terminator included.
        unsafe {
            let size = (other.len() as u32 + 1) * 2;
            let data = Some(other.as_ptr().cast());
            RegSetKeyValueW(HKEY_CURRENT_USER, KEY, VALUE_NAME, REG_SZ.0, data, size)
                .ok()
                .unwrap();
        }
        assert!(!is_enabled_in(KEY));
        set_enabled_in(KEY, false).unwrap();
        assert!(!is_enabled_in(KEY));
        // SAFETY: deletes only the test's own key.
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, KEY) };
    }
}
