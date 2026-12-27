//! macOS HTTPS transport backed by Foundation's `NSURLSession`.

use crate::PlatformError;
#[cfg(target_os = "macos")]
use std::ffi::{CStr, CString};

#[cfg(target_os = "macos")]
const COMMUNITY_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/";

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
        if let Some(path) = url.strip_prefix(COMMUNITY_RAW_PREFIX) {
            if path.is_empty() || path.contains('?') || path.contains('#') {
                return Err(PlatformError::MacOs(
                    "invalid community pack path".to_owned(),
                ));
            }
            let api_url = format!(
                "https://api.github.com/repos/FloranceYeh/Fluctus-Community-Packs/contents/{path}?ref=main"
            );
            // Contents API wraps the file in JSON/base64, so allow the wire
            // response to be larger than the decoded pack while retaining the
            // decoded `max_bytes` limit below.
            let wire_limit = max_bytes
                .saturating_add(max_bytes / 2)
                .saturating_add(64 * 1024);
            let envelope = native_http_get_bytes(&api_url, wire_limit)?;
            return decode_github_contents(&envelope, max_bytes);
        }
        native_http_get_bytes(url, max_bytes)
    }
}

#[cfg(target_os = "macos")]
fn native_http_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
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

#[cfg(target_os = "macos")]
fn decode_github_contents(envelope: &[u8], max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    let value: serde_json::Value = serde_json::from_slice(envelope).map_err(|error| {
        PlatformError::MacOs(format!("GitHub Contents API JSON error: {error}"))
    })?;
    let encoding = value
        .get("encoding")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if encoding != "base64" {
        return Err(PlatformError::MacOs(format!(
            "GitHub Contents API returned unsupported encoding: {encoding:?}"
        )));
    }
    let content = value
        .get("content")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            PlatformError::MacOs("GitHub Contents API response has no content".into())
        })?;
    let bytes = decode_base64(content).map_err(|error| {
        PlatformError::MacOs(format!("GitHub Contents API base64 error: {error}"))
    })?;
    if bytes.len() > max_bytes {
        return Err(PlatformError::MacOs(format!(
            "decoded HTTPS response exceeded size limit ({max_bytes} bytes)"
        )));
    }
    Ok(bytes)
}

#[cfg(target_os = "macos")]
fn decode_base64(input: &str) -> Result<Vec<u8>, &'static str> {
    let compact: Vec<u8> = input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if compact.len() % 4 != 0 {
        return Err("length is not a multiple of four");
    }
    let mut output = Vec::with_capacity(compact.len() / 4 * 3);
    for (index, chunk) in compact.chunks_exact(4).enumerate() {
        let last = (index + 1) * 4 == compact.len();
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        if chunk[0] == b'=' || chunk[1] == b'=' || (pad2 && !pad3) || (!last && (pad2 || pad3)) {
            return Err("invalid padding");
        }
        let a = base64_value(chunk[0]).ok_or("invalid character")?;
        let b = base64_value(chunk[1]).ok_or("invalid character")?;
        output.push((a << 2 | b >> 4) as u8);
        if !pad2 {
            let c = base64_value(chunk[2]).ok_or("invalid character")?;
            output.push((b << 4 | c >> 2) as u8);
            if !pad3 {
                let d = base64_value(chunk[3]).ok_or("invalid character")?;
                output.push((c << 6 | d) as u8);
            }
        }
    }
    Ok(output)
}

#[cfg(target_os = "macos")]
fn base64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some((byte - b'A') as u32),
        b'a'..=b'z' => Some((byte - b'a' + 26) as u32),
        b'0'..=b'9' => Some((byte - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn transport_rejects_non_https_and_zero_limit() {
        assert!(super::http_get_bytes("http://example.com", 1024).is_err());
        assert!(super::http_get_bytes("https://example.com", 0).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn decodes_github_contents_padding_and_line_breaks() {
        assert_eq!(
            super::decode_base64("TQ==").as_deref().ok(),
            Some(b"M".as_slice())
        );
        assert_eq!(
            super::decode_base64("TWE=").as_deref().ok(),
            Some(b"Ma".as_slice())
        );
        assert_eq!(
            super::decode_base64("TWFu\n").as_deref().ok(),
            Some(b"Man".as_slice())
        );
    }
}
