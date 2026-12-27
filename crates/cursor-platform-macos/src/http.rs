//! macOS HTTPS transport backed by Foundation's `NSURLSession`.

use crate::PlatformError;
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};

#[cfg(target_os = "macos")]
extern "C" {
    fn ffc_http_get_bytes(
        url: *const std::ffi::c_char,
        max_bytes: usize,
        out_len: *mut usize,
        out_error: *mut *mut std::ffi::c_char,
    ) -> *mut u8;
    fn ffc_http_free_bytes(bytes: *mut u8);
    fn ffc_http_free_error(error: *mut std::ffi::c_char);
}

pub fn http_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    if !url.starts_with("https://") {
        return Err(PlatformError::MacOs(
            "only https:// URLs are allowed".to_owned(),
        ));
    }
    if max_bytes == 0 {
        return Err(PlatformError::MacOs(
            "max_bytes must be greater than zero".to_owned(),
        ));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        return Err(PlatformError::UnsupportedPlatform);
    }
    #[cfg(target_os = "macos")]
    {
        let url = CString::new(url)
            .map_err(|_| PlatformError::MacOs("URL contains an embedded NUL".to_owned()))?;
        let mut length = 0usize;
        let mut error = std::ptr::null_mut();
        // SAFETY: the URL is a live NUL-terminated string, output pointers point
        // to local variables, and the native function transfers a malloc buffer.
        let bytes = unsafe { ffc_http_get_bytes(url.as_ptr(), max_bytes, &mut length, &mut error) };
        if bytes.is_null() {
            let message = if error.is_null() {
                "HTTPS request failed".to_owned()
            } else {
                // SAFETY: the native side returns a valid NUL-terminated error.
                let message = unsafe { CStr::from_ptr(error) }
                    .to_string_lossy()
                    .into_owned();
                // SAFETY: the native side allocated this error with malloc.
                unsafe { ffc_http_free_error(error) };
                message
            };
            return Err(PlatformError::MacOs(message));
        }
        // SAFETY: the native side allocated exactly `length` initialized bytes.
        let result = unsafe { std::slice::from_raw_parts(bytes, length).to_vec() };
        // SAFETY: release the buffer allocated by the native side exactly once.
        unsafe { ffc_http_free_bytes(bytes) };
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn transport_rejects_non_https_and_zero_limit() {
        assert!(super::http_get_bytes("http://example.com", 1024).is_err());
        assert!(super::http_get_bytes("https://example.com", 0).is_err());
    }
}
