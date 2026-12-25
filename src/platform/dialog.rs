//! The standard Windows "Save as" dialog.

use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_CANCELLED;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, Result, w};

use super::window::WindowRef;

/// Returns `None` when the user cancels. The `owner` does not react meanwhile.
pub fn ask_save_path(owner: Option<WindowRef>, default_name: &str) -> Result<Option<PathBuf>> {
    let png = COMDLG_FILTERSPEC {
        pszName: w!("PNG"),
        pszSpec: w!("*.png"),
    };
    // SAFETY: COM is initialized on the main thread, every string outlives its
    // call, and the returned path is copied before it is freed.
    unsafe {
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetFileTypes(&[png])?;
        dialog.SetDefaultExtension(w!("png"))?;
        dialog.SetFileName(&HSTRING::from(default_name))?;
        match dialog.Show(owner.map(|w| w.0)) {
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            shown => shown?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let copied = path.to_hstring();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(copied.to_os_string().into()))
    }
}
