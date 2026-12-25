//! Dragging a file out of the app.

use std::path::Path;

use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::{
    BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHDoDragDrop,
};
use windows::core::{HSTRING, Result};

use super::window::WindowRef;

/// Blocks until the user drops the file or cancels; `true` when it was dropped.
pub fn drag_file(window: WindowRef, path: &Path) -> Result<bool> {
    // SAFETY: OLE is initialized on the main thread and the path outlives the call.
    unsafe {
        // The drag loop needs the mouse capture that the press gave our window.
        let _ = ReleaseCapture();
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let effect = SHDoDragDrop(Some(window.0), &data, None, DROPEFFECT_COPY)?;
        Ok(effect != DROPEFFECT_NONE)
    }
}
