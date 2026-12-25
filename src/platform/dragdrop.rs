//! Dragging a file out of the app, and files dropped onto it.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_NONE};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragFinish, DragQueryFileW, HDROP, IShellItem, SHCreateItemFromParsingName,
    SHDoDragDrop,
};
use windows::core::{HSTRING, Result};

use super::window::WindowRef;

/// Files dropped onto a window. Call `finish` exactly once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dropped(pub(super) HDROP);

impl Dropped {
    /// Releases the list and returns its first file.
    pub fn finish(self) -> Option<PathBuf> {
        let path = first_file(self.0);
        // SAFETY: the handle came with WM_DROPFILES and is released once.
        unsafe { DragFinish(self.0) };
        path
    }
}

pub(super) fn first_file(files: HDROP) -> Option<PathBuf> {
    // SAFETY: `files` is a valid list, and the buffer has room for the name and
    // its terminator.
    unsafe {
        let length = DragQueryFileW(files, 0, None);
        let mut name = vec![0; length as usize + 1];
        let copied = DragQueryFileW(files, 0, Some(&mut name)) as usize;
        (copied > 0).then(|| OsString::from_wide(&name[..copied]).into())
    }
}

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
