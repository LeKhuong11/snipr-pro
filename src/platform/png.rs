//! PNG encoding with the codec built into Windows.

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, GetHGlobalFromStream, IPropertyBag2, PROPBAG2,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME, STATSTG,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{PWSTR, Result};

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
        let (mut frame, mut options) = (None, None);
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or(E_FAIL)?;
        let options: IPropertyBag2 = options.ok_or(E_FAIL)?;
        let mut name: Vec<u16> = "FilterOption\0".encode_utf16().collect();
        let option = PROPBAG2 {
            pstrName: PWSTR(name.as_mut_ptr()),
            ..Default::default()
        };
        // Faster than the default for text and photos alike, at about the same size.
        let filter = VARIANT::from(WICPngFilterUp.0 as u8);
        options.Write(1, &option, &filter)?;
        frame.Initialize(&options)?;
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

    #[test]
    fn encodes_a_complete_png() {
        crate::platform::process::init_com();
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
