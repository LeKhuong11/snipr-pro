//! Downloads over HTTPS with the client built into Windows.

use std::ffi::c_void;

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

use crate::config::behavior::NETWORK_TIMEOUT_MS;

const HTTPS_PORT: u16 = 443;
const STATUS_OK: u32 = 200;
const CHUNK: usize = 64 * 1024;

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        if raw.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from WinHTTP and is closed once.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Follows redirects, but never to plain HTTP. Fails on any status but 200 and
/// when the answer is longer than `limit` bytes. `progress` gets the percentage
/// done after every part, if the server tells the size.
pub fn get(host: &str, path: &str, limit: usize, progress: impl Fn(u32)) -> Result<Vec<u8>> {
    // SAFETY: all strings and buffers outlive the calls they are passed to, and
    // the handles are closed in reverse order of opening.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("snipr-pro"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(
            session.0,
            NETWORK_TIMEOUT_MS,
            NETWORK_TIMEOUT_MS,
            NETWORK_TIMEOUT_MS,
            NETWORK_TIMEOUT_MS,
        )?;
        let connection = Handle::new(WinHttpConnect(
            session.0,
            &HSTRING::from(host),
            HTTPS_PORT,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let header = |id| {
            let mut value = 0u32;
            let mut size = size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                request.0,
                id | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut value).cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .map(|()| value)
        };
        let status = header(WINHTTP_QUERY_STATUS_CODE)?;
        if status != STATUS_OK {
            return Err(Error::new(E_FAIL, format!("HTTP {status}")));
        }

        let length = header(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as usize;
        let mut body = Vec::new();
        let mut chunk = vec![0u8; CHUNK];
        loop {
            let mut read = 0;
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                CHUNK as u32,
                &mut read,
            )?;
            if read == 0 {
                return Ok(body);
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() > limit {
                return Err(Error::new(E_FAIL, "too long"));
            }
            if let Some(percent) = (body.len() * 100).checked_div(length) {
                progress(percent.min(100) as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Needs the network: `cargo test -- --ignored downloads_report_their_progress`
    #[test]
    #[ignore]
    fn downloads_report_their_progress() {
        const PATH: &str = "/LeKhuong11/snipr-pro/releases/latest/download/snipr-pro.exe";
        const LIMIT: usize = 32 * 1024 * 1024;
        let seen = RefCell::new(Vec::new());
        let body = get("github.com", PATH, LIMIT, |p| seen.borrow_mut().push(p)).unwrap();
        let seen = seen.into_inner();
        assert!(body.starts_with(b"MZ"));
        assert!(seen.is_sorted() && seen.len() > 2, "{seen:?}");
        assert_eq!(seen.last(), Some(&100));
    }
}
