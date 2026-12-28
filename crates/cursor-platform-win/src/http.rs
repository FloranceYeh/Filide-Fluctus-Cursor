//! Minimal Win32 HTTPS GET helper powered by WinINet.
//!
//! Uses `INTERNET_OPEN_TYPE_PRECONFIG` so Windows system proxy settings are
//! respected automatically without pulling any extra Rust HTTP/TLS crates.
//! Transient proxy/CDN failures on `raw.githubusercontent.com` retry once,
//! fall back to jsDelivr CDN, and finally fall back to the GitHub Contents API
//! (`Accept: application/vnd.github.raw+json`).

use crate::PlatformError;

#[cfg(any(windows, test))]
const COMMUNITY_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/";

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
    if url.contains('\0') {
        return Err(PlatformError::Win32(
            "URL contains an embedded NUL".to_owned(),
        ));
    }
    if max_bytes == 0 {
        return Err(PlatformError::Win32(
            "max_bytes must be greater than zero".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn validated_community_path(url: &str) -> Option<&str> {
    let path = url.strip_prefix(COMMUNITY_RAW_PREFIX)?;
    if path.is_empty() || path.starts_with('/') || path.ends_with('/') {
        return None;
    }
    let lower = path.to_ascii_lowercase();
    if path.contains('?')
        || path.contains('#')
        || path.contains('\\')
        || path.contains("..")
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || path
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace())
        || path.split('/').any(str::is_empty)
    {
        return None;
    }
    Some(path)
}

#[cfg(any(windows, test))]
/// Maps a validated `Fluctus-Community-Packs` raw URL to the jsDelivr CDN mirror,
/// avoiding GitHub REST API unauthenticated rate limits on shared proxy IPs.
pub(crate) fn jsdelivr_fallback_url(url: &str) -> Option<String> {
    let path = validated_community_path(url)?;
    Some(format!(
        "https://cdn.jsdelivr.net/gh/FloranceYeh/Fluctus-Community-Packs@main/{path}"
    ))
}

#[cfg(any(windows, test))]
/// Maps a validated `Fluctus-Community-Packs` raw URL to the GitHub Contents API
/// endpoint, returning `None` for non-community URLs or suspicious paths.
pub(crate) fn github_contents_api_fallback_url(url: &str) -> Option<String> {
    let path = validated_community_path(url)?;
    Some(format!(
        "https://api.github.com/repos/FloranceYeh/Fluctus-Community-Packs/contents/{path}?ref=main"
    ))
}

#[cfg(windows)]
enum FetchError {
    HttpStatus(u32),
    Transport(String),
    LimitExceeded(String),
}

#[cfg(windows)]
impl FetchError {
    fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::HttpStatus(429 | 502 | 503 | 504) | Self::Transport(_)
        )
    }

    fn into_platform_error(self) -> PlatformError {
        match self {
            Self::HttpStatus(code) => PlatformError::Win32(format!("HTTP {code}")),
            Self::Transport(msg) | Self::LimitExceeded(msg) => PlatformError::Win32(msg),
        }
    }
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

#[cfg(any(windows, test))]
fn total_timeout_for_limit(max_bytes: usize) -> std::time::Duration {
    if max_bytes > 4 * 1024 * 1024 {
        std::time::Duration::from_secs(180)
    } else {
        std::time::Duration::from_secs(25)
    }
}

#[cfg(windows)]
fn wininet_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    use std::time::Duration;

    const GITHUB_API_HEADERS: &str =
        "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
    const GITHUB_RAW_HEADERS: &str =
        "Accept: application/vnd.github.raw+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";

    let default_headers = url
        .starts_with("https://api.github.com/")
        .then_some(GITHUB_API_HEADERS);

    let mut last_err = match wininet_fetch_once(url, default_headers, max_bytes) {
        Ok(bytes) => return Ok(bytes),
        Err(err) => err,
    };

    if last_err.is_retryable() {
        std::thread::sleep(Duration::from_millis(300));
        match wininet_fetch_once(url, default_headers, max_bytes) {
            Ok(bytes) => return Ok(bytes),
            Err(err) => last_err = err,
        }
    }

    if last_err.is_retryable() {
        if let Some(cdn_url) = jsdelivr_fallback_url(url) {
            tracing::warn!(
                url,
                cdn_url,
                "primary community fetch failed transiently; falling back to jsDelivr CDN"
            );
            match wininet_fetch_once(&cdn_url, None, max_bytes) {
                Ok(bytes) => return Ok(bytes),
                Err(err @ FetchError::LimitExceeded(_)) => {
                    return Err(err.into_platform_error());
                }
                Err(err) => last_err = err,
            }
        }
        if let Some(api_url) = github_contents_api_fallback_url(url) {
            tracing::warn!(
                url,
                api_url,
                "jsDelivr fallback failed; falling back to GitHub Contents API"
            );
            return wininet_fetch_once(&api_url, Some(GITHUB_RAW_HEADERS), max_bytes)
                .map_err(FetchError::into_platform_error);
        }
    }

    Err(last_err.into_platform_error())
}

#[cfg(windows)]
fn wininet_fetch_once(
    url: &str,
    extra_headers: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>, FetchError> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::time::Instant;
    use windows::core::PCWSTR;
    use windows::Win32::Networking::WinInet::{
        HttpQueryInfoW, InternetOpenUrlW, InternetOpenW, InternetQueryOptionW, InternetReadFile,
        InternetSetOptionW, HTTP_QUERY_FLAG_NUMBER, HTTP_QUERY_STATUS_CODE,
        INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_NO_UI, INTERNET_FLAG_RELOAD,
        INTERNET_FLAG_SECURE, INTERNET_OPEN_TYPE_PRECONFIG, INTERNET_OPTION_CONNECT_TIMEOUT,
        INTERNET_OPTION_RECEIVE_TIMEOUT, INTERNET_OPTION_SEND_TIMEOUT, INTERNET_OPTION_URL,
    };

    const TIMEOUT_MS: u32 = 20_000;
    const CHUNK_SIZE: usize = 16 * 1024;
    let deadline = Instant::now() + total_timeout_for_limit(max_bytes);
    let user_agent: Vec<u16> = concat!("FilideFluctusCursor/", env!("CARGO_PKG_VERSION"))
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    // SAFETY: Null-terminated wide user-agent string with default proxy config.
    let session_raw = unsafe {
        InternetOpenW(
            PCWSTR(user_agent.as_ptr()),
            INTERNET_OPEN_TYPE_PRECONFIG.0,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session_raw.is_null() {
        return Err(FetchError::Transport(format!(
            "InternetOpenW failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    let session = InternetHandle(session_raw);

    let timeout = TIMEOUT_MS;
    // SAFETY: `timeout` is a valid stack `u32` matching `size_of::<u32>()`.
    unsafe {
        for option in [
            INTERNET_OPTION_CONNECT_TIMEOUT,
            INTERNET_OPTION_SEND_TIMEOUT,
            INTERNET_OPTION_RECEIVE_TIMEOUT,
        ] {
            let _ = InternetSetOptionW(
                Some(session.0),
                option,
                Some((&timeout as *const u32).cast::<c_void>()),
                size_of::<u32>() as u32,
            );
        }
    }

    let wide_url: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let wide_headers: Option<Vec<u16>> = extra_headers.map(|h| h.encode_utf16().collect());
    let flags = INTERNET_FLAG_RELOAD
        | INTERNET_FLAG_NO_CACHE_WRITE
        | INTERNET_FLAG_SECURE
        | INTERNET_FLAG_NO_UI;
    // SAFETY: `session.0` is live, `wide_url` is null-terminated UTF-16, and header slice
    // length matches its UTF-16 unit count.
    let request_raw = unsafe {
        InternetOpenUrlW(
            session.0,
            PCWSTR(wide_url.as_ptr()),
            wide_headers.as_deref(),
            flags,
            0,
        )
    };
    if request_raw.is_null() {
        return Err(FetchError::Transport(format!(
            "InternetOpenUrlW failed: {}",
            std::io::Error::last_os_error()
        )));
    }
    let request = InternetHandle(request_raw);

    // Enforce HTTPS-only redirects by inspecting the final resolved URL.
    let mut final_url_bytes: u32 = 0;
    // SAFETY: Querying required buffer size for `INTERNET_OPTION_URL`.
    let _ = unsafe {
        InternetQueryOptionW(
            Some(request.0),
            INTERNET_OPTION_URL,
            None,
            &mut final_url_bytes,
        )
    };
    if final_url_bytes >= 2 {
        let mut final_buf = vec![0u8; final_url_bytes as usize];
        // SAFETY: `final_buf` is allocated to `final_url_bytes` bytes.
        if unsafe {
            InternetQueryOptionW(
                Some(request.0),
                INTERNET_OPTION_URL,
                Some(final_buf.as_mut_ptr().cast::<c_void>()),
                &mut final_url_bytes,
            )
        }
        .is_ok()
        {
            let units: Vec<u16> = final_buf[..(final_url_bytes as usize).min(final_buf.len())]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&u| u != 0)
                .collect();
            let final_url = String::from_utf16_lossy(&units);
            if final_url.len() < 8 || !final_url[..8].eq_ignore_ascii_case("https://") {
                return Err(FetchError::Transport(
                    "HTTPS redirect target is not https://".to_owned(),
                ));
            }
        }
    }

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
    .map_err(|err| FetchError::Transport(format!("HttpQueryInfoW failed: {err}")))?;

    if !(200..=299).contains(&status_code) {
        return Err(FetchError::HttpStatus(status_code));
    }

    let mut out = Vec::new();
    let mut chunk = vec![0u8; CHUNK_SIZE];
    loop {
        if Instant::now() >= deadline {
            return Err(FetchError::Transport(
                "HTTPS request exceeded total timeout".to_owned(),
            ));
        }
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
        .map_err(|err| FetchError::Transport(format!("InternetReadFile failed: {err}")))?;

        if read == 0 {
            break;
        }
        let read_usize = read as usize;
        if out.len().saturating_add(read_usize) > max_bytes {
            return Err(FetchError::LimitExceeded(format!(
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
    fn scales_total_timeout_for_large_downloads() {
        use std::time::Duration;
        assert_eq!(total_timeout_for_limit(512 * 1024), Duration::from_secs(25));
        assert_eq!(
            total_timeout_for_limit(4 * 1024 * 1024),
            Duration::from_secs(25)
        );
        assert_eq!(
            total_timeout_for_limit(4 * 1024 * 1024 + 1),
            Duration::from_secs(180)
        );
        assert_eq!(
            total_timeout_for_limit(64 * 1024 * 1024),
            Duration::from_secs(180)
        );
    }

    #[test]
    fn rejects_non_https_nul_and_zero_limit() {
        assert!(http_get_bytes("http://example.com/a", 1024).is_err());
        assert!(http_get_bytes("file:///C:/a", 1024).is_err());
        assert!(http_get_bytes("https://example.com/a\0b", 1024).is_err());
        assert!(http_get_bytes("https://example.com/a", 0).is_err());
    }

    #[test]
    fn maps_valid_community_urls_and_rejects_traversal() {
        assert_eq!(
            jsdelivr_fallback_url(
                "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/index.json"
            )
            .as_deref(),
            Some("https://cdn.jsdelivr.net/gh/FloranceYeh/Fluctus-Community-Packs@main/index.json")
        );
        assert_eq!(
            github_contents_api_fallback_url(
                "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/index.json"
            )
            .as_deref(),
            Some(
                "https://api.github.com/repos/FloranceYeh/Fluctus-Community-Packs/contents/index.json?ref=main"
            )
        );
        for bad in [
            "https://example.com/index.json",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/../secret",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a/%2e%2e/b",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a%2fb",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a?b=1",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a#frag",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a//b",
        ] {
            assert_eq!(
                jsdelivr_fallback_url(bad),
                None,
                "expected None for jsDelivr {bad}"
            );
            assert_eq!(
                github_contents_api_fallback_url(bad),
                None,
                "expected None for API {bad}"
            );
        }
    }
}
