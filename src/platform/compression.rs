//! Unpacks data with the LZMS format built into Windows.

use std::io;

use windows::Win32::Storage::Compression::*;
use windows::core::Result;

/// Fails unless the result is exactly `size` bytes long.
pub fn decompress(packed: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut handle = DECOMPRESSOR_HANDLE::default();
    let mut data = vec![0; size];
    let mut written = 0;
    // SAFETY: both buffers are passed with their sizes, and the handle is closed once.
    unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle)?;
        let result = Decompress(
            handle,
            Some(packed.as_ptr().cast()),
            packed.len(),
            Some(data.as_mut_ptr().cast()),
            data.len(),
            Some(&mut written),
        );
        let _ = CloseDecompressor(handle);
        result?;
    }
    if written != size {
        return Err(io::Error::from(io::ErrorKind::InvalidData).into());
    }
    Ok(data)
}

/// Packs data the way `ocr/pack.ps1` does.
#[cfg(test)]
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut handle = COMPRESSOR_HANDLE::default();
    let mut size = 0;
    // Small data grows a little.
    let mut packed = vec![0; data.len() + 1024];
    // SAFETY: both buffers are passed with their sizes, and the handle is closed once.
    unsafe {
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle).unwrap();
        let result = Compress(
            handle,
            Some(data.as_ptr().cast()),
            data.len(),
            Some(packed.as_mut_ptr().cast()),
            packed.len(),
            &mut size,
        );
        CloseCompressor(handle).unwrap();
        result.unwrap();
    }
    packed.truncate(size);
    packed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_data_comes_back_unchanged() {
        let data: Vec<u8> = (0..50_000u32).map(|i| (i * i / 7) as u8).collect();
        let packed = compress(&data);
        assert!(packed.len() < data.len());
        assert_eq!(decompress(&packed, data.len()).unwrap(), data);
    }

    #[test]
    fn damaged_data_or_another_size_is_an_error() {
        let data = vec![7; 5000];
        let packed = compress(&data);
        assert!(decompress(&packed[..packed.len() / 2], data.len()).is_err());
        assert!(decompress(&packed, data.len() - 1).is_err());
        assert!(decompress(&packed, data.len() + 1).is_err());
        assert!(decompress(b"not packed", 10).is_err());
        assert!(decompress(b"", 10).is_err());
    }
}
