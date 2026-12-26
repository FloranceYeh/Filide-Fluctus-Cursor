//! Minimal Win32 HTTPS GET helper powered by WinINet.
//!
//! Uses `INTERNET_OPEN_TYPE_PRECONFIG` so Windows system proxy settings are
//! respected automatically without pulling any extra Rust HTTP/TLS crates.

use crate::PlatformError;

/// Performs an HTTPS GET request and returns the raw response bytes,
/// enforcing `max_bytes` strictly while streaming.
pub fn http_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    validate_request(url, max_bytes)?;

    #[cfg(windows)]
    {
        wininet_get_bytes(url, max_bytes)
    }
    #[cfg(not(windows))]
    {
        Err(PlatformError::UnsupportedPlatform)
    }
}

fn validate_request(url: &str, max_bytes: usize) -> Result<(), PlatformError> {
    if !url.starts_with("https://") {
        return Err(PlatformError::Win32(
            "only https:// URLs are allowed".to_owned(),
        ));
    }
    if max_bytes == 0 {
        return Err(PlatformError::Win32(
            "max_bytes must be greater than zero".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(windows)]
struct InternetHandle(*mut std::ffi::c_void);

#[cfg(windows)]
impl Drop for InternetHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle was returned by WinINet and is closed exactly once on drop.
            unsafe {
                let _ = windows::Win32::Networking::WinInet::InternetCloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn wininet_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Networking::WinInet::{
        HttpQueryInfoW, InternetOpenUrlW, InternetOpenW, InternetReadFile, InternetSetOptionW,
        HTTP_QUERY_FLAG_NUMBER, HTTP_QUERY_STATUS_CODE, INTERNET_FLAG_NO_CACHE_WRITE,
        INTERNET_FLAG_NO_UI, INTERNET_FLAG_RELOAD, INTERNET_FLAG_SECURE,
        INTERNET_OPEN_TYPE_PRECONFIG, INTERNET_OPTION_CONNECT_TIMEOUT,
        INTERNET_OPTION_RECEIVE_TIMEOUT,
    };

    const TIMEOUT_MS: u32 = 15_000;
    const CHUNK_SIZE: usize = 16 * 1024;

    // SAFETY: Static null-terminated wide user-agent string with default proxy config.
    let session_raw = unsafe {
        InternetOpenW(
            w!("FilideFluctusCursor/1.5"),
            INTERNET_OPEN_TYPE_PRECONFIG.0,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session_raw.is_null() {
        return Err(PlatformError::Win32(format!(
            "InternetOpenW failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    let session = InternetHandle(session_raw);

    let timeout = TIMEOUT_MS;
    // SAFETY: `timeout` is a valid stack `u32` matching `size_of::<u32>()`.
    unsafe {
        let _ = InternetSetOptionW(
            Some(session.0),
            INTERNET_OPTION_CONNECT_TIMEOUT,
            Some((&timeout as *const u32).cast::<c_void>()),
            size_of::<u32>() as u32,
        );
        let _ = InternetSetOptionW(
            Some(session.0),
            INTERNET_OPTION_RECEIVE_TIMEOUT,
            Some((&timeout as *const u32).cast::<c_void>()),
            size_of::<u32>() as u32,
        );
    }

    let wide_url: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let flags = INTERNET_FLAG_RELOAD
        | INTERNET_FLAG_NO_CACHE_WRITE
        | INTERNET_FLAG_SECURE
        | INTERNET_FLAG_NO_UI;
    // SAFETY: `session.0` is live and `wide_url` is null-terminated UTF-16.
    let request_raw =
        unsafe { InternetOpenUrlW(session.0, PCWSTR(wide_url.as_ptr()), None, flags, 0) };
    if request_raw.is_null() {
        return Err(PlatformError::Win32(format!(
            "InternetOpenUrlW failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    let request = InternetHandle(request_raw);

    let mut status_code: u32 = 0;
    let mut status_len = size_of::<u32>() as u32;
    // SAFETY: `HTTP_QUERY_FLAG_NUMBER` writes a `u32` into `status_code`.
    unsafe {
        HttpQueryInfoW(
            request.0,
            HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_len,
            None,
        )
    }
    .map_err(|err| PlatformError::Win32(format!("HttpQueryInfoW failed: {err}")))?;

    if !(200..=299).contains(&status_code) {
        return Err(PlatformError::Win32(format!("HTTP {status_code}")));
    }

    let mut out = Vec::new();
    let mut chunk = vec![0u8; CHUNK_SIZE];
    loop {
        let mut read: u32 = 0;
        // SAFETY: `request.0` is valid and `chunk` is writable for `chunk.len()` bytes.
        unsafe {
            InternetReadFile(
                request.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                chunk.len() as u32,
                &mut read,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("InternetReadFile failed: {err}")))?;

        if read == 0 {
            break;
        }
        let read_usize = read as usize;
        if out.len().saturating_add(read_usize) > max_bytes {
            return Err(PlatformError::Win32(format!(
                "response exceeded limit ({max_bytes} bytes)"
            )));
        }
        out.extend_from_slice(&chunk[..read_usize]);
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_and_zero_limit() {
        assert!(http_get_bytes("http://example.com/a", 1024).is_err());
        assert!(http_get_bytes("file:///C:/a", 1024).is_err());
        assert!(http_get_bytes("https://example.com/a", 0).is_err());
    }
}
