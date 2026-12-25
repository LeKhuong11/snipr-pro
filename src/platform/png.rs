//! PNG encoding with the codec built into Windows.

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME, STATSTG,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::core::Result;

use crate::image::Image;

/// Encodes in memory, so callers write a file or clipboard entry in one go.
pub fn encode(image: &Image) -> Result<Vec<u8>> {
    // SAFETY: COM was initialized by `process::init`. The encoder reads `pixels`
    // only inside WritePixels, and the memory block is read while locked.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = CreateStreamOnHGlobal(Default::default(), true)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_FAIL)?;
        frame.Initialize(None)?;
        frame.SetSize(image.width as u32, image.height as u32)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WritePixels(image.height as u32, image.stride() as u32, &image.pixels)?;
        frame.Commit()?;
        encoder.Commit()?;

        // The memory block may be larger than the data written to it.
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME)?;
        let memory = GetHGlobalFromStream(&stream)?;
        let data = GlobalLock(memory) as *const u8;
        if data.is_null() {
            return Err(E_FAIL.into());
        }
        let bytes = std::slice::from_raw_parts(data, stat.cbSize as usize).to_vec();
        let _ = GlobalUnlock(memory);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Ole::OleInitialize;

    #[test]
    fn encodes_a_complete_png() {
        // SAFETY: plain COM setup for the test thread.
        let _ = unsafe { OleInitialize(None) };
        let image = Image {
            width: 3,
            height: 2,
            pixels: vec![200; 3 * 2 * 4],
        };
        let png = encode(&image).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // Width and height, big-endian, sit at fixed offsets in the IHDR chunk.
        assert_eq!(&png[16..24], [0, 0, 0, 3, 0, 0, 0, 2]);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }
}
