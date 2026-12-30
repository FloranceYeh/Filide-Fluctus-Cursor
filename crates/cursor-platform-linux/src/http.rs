//! Lean HTTPS GET helper for Linux backed by system `curl`.
//!
//! Avoids pulling heavy Rust HTTP/TLS crates while honoring system proxy
//! environment variables (`HTTPS_PROXY` / `ALL_PROXY` / `NO_PROXY`), enforcing
//! HTTPS-only redirects, strict streaming `max_bytes` limits, finite timeouts,
//! and GitHub Contents API raw fallback on transient CDN/proxy failures.

use crate::PlatformError;

#[cfg(any(target_os = "linux", test))]
const COMMUNITY_RAW_PREFIX: &str =
    "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/";

pub fn is_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        command_exists("curl")
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn command_exists(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

pub fn http_get_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    validate_request(url, max_bytes)?;

    #[cfg(target_os = "linux")]
    {
        if !is_available() {
            return Err(PlatformError::Unsupported("HTTPS (curl not found)"));
        }
        curl_get_bytes_with_fallback(url, max_bytes)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err(PlatformError::UnsupportedPlatform)
    }
}

fn validate_request(url: &str, max_bytes: usize) -> Result<(), PlatformError> {
    if !url.starts_with("https://") {
        return Err(PlatformError::Linux(
            "only https:// URLs are allowed".to_owned(),
        ));
    }
    if url.contains('\0') {
        return Err(PlatformError::Linux(
            "URL contains an embedded NUL".to_owned(),
        ));
    }
    if max_bytes == 0 {
        return Err(PlatformError::Linux(
            "max_bytes must be greater than zero".to_owned(),
        ));
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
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

#[cfg(any(target_os = "linux", test))]
pub(crate) fn jsdelivr_fallback_url(url: &str) -> Option<String> {
    let path = validated_community_path(url)?;
    Some(format!(
        "https://cdn.jsdelivr.net/gh/FloranceYeh/Fluctus-Community-Packs@main/{path}"
    ))
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn github_contents_api_fallback_url(url: &str) -> Option<String> {
    let path = validated_community_path(url)?;
    Some(format!(
        "https://api.github.com/repos/FloranceYeh/Fluctus-Community-Packs/contents/{path}?ref=main"
    ))
}

#[cfg(target_os = "linux")]
enum CurlError {
    Retryable(String),
    Fatal(String),
}

#[cfg(target_os = "linux")]
impl CurlError {
    fn into_platform_error(self) -> PlatformError {
        match self {
            Self::Retryable(msg) | Self::Fatal(msg) => PlatformError::Linux(msg),
        }
    }
}

#[cfg(target_os = "linux")]
fn curl_get_bytes_with_fallback(url: &str, max_bytes: usize) -> Result<Vec<u8>, PlatformError> {
    let mut last_err = match curl_fetch_once(url, false, max_bytes) {
        Ok(bytes) => return Ok(bytes),
        Err(err) => err,
    };

    if matches!(last_err, CurlError::Retryable(_)) {
        std::thread::sleep(std::time::Duration::from_millis(300));
        match curl_fetch_once(url, false, max_bytes) {
            Ok(bytes) => return Ok(bytes),
            Err(err) => last_err = err,
        }
    }

    if matches!(last_err, CurlError::Retryable(_)) {
        if let Some(cdn_url) = jsdelivr_fallback_url(url) {
            tracing::warn!(
                url,
                cdn_url,
                "primary community fetch failed transiently; falling back to jsDelivr CDN"
            );
            match curl_fetch_once(&cdn_url, false, max_bytes) {
                Ok(bytes) => return Ok(bytes),
                Err(err @ CurlError::Fatal(_)) => return Err(err.into_platform_error()),
                Err(err) => last_err = err,
            }
        }
        if let Some(api_url) = github_contents_api_fallback_url(url) {
            tracing::warn!(
                url,
                api_url,
                "jsDelivr fallback failed; falling back to GitHub Contents API"
            );
            return curl_fetch_once(&api_url, true, max_bytes)
                .map_err(CurlError::into_platform_error);
        }
    }

    Err(last_err.into_platform_error())
}

#[cfg(target_os = "linux")]
fn curl_fetch_once(
    url: &str,
    github_raw_api: bool,
    max_bytes: usize,
) -> Result<Vec<u8>, CurlError> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let mut cmd = Command::new("curl");
    cmd.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--max-redirs",
        "5",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "15",
        "--user-agent",
        "FilideFluctusCursor/1.6",
    ]);
    if max_bytes > 2 * 1024 * 1024 {
        cmd.args([
            "--max-time",
            "300",
            "--speed-time",
            "30",
            "--speed-limit",
            "1024",
        ]);
    } else {
        cmd.args(["--max-time", "25"]);
    }
    if github_raw_api {
        cmd.args([
            "-H",
            "Accept: application/vnd.github.raw+json",
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
        ]);
    }
    cmd.arg("--").arg(url);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|err| CurlError::Fatal(format!("failed to spawn curl: {err}")))?;

    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    if let Some(mut stdout) = child.stdout.take() {
        loop {
            let read = match stdout.read(&mut chunk) {
                Ok(n) => n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CurlError::Retryable(format!(
                        "failed reading curl stdout: {err}"
                    )));
                }
            };
            if read == 0 {
                break;
            }
            if out.len().saturating_add(read) > max_bytes {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CurlError::Fatal(format!(
                    "response exceeded limit ({max_bytes} bytes)"
                )));
            }
            out.extend_from_slice(&chunk[..read]);
        }
    }

    let mut stderr_text = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut stderr_text);
    }
    let status = child
        .wait()
        .map_err(|err| CurlError::Fatal(format!("failed waiting for curl: {err}")))?;
    if !status.success() {
        let msg = stderr_text.trim();
        let detail = if msg.is_empty() {
            format!("curl exited with status {status}")
        } else {
            msg.to_owned()
        };
        let is_transient = detail.contains("502")
            || detail.contains("503")
            || detail.contains("504")
            || detail.contains("429")
            || detail.contains("timed out")
            || detail.contains("reset")
            || detail.contains("CONNECT")
            || matches!(status.code(), Some(7 | 18 | 28 | 35 | 52 | 55 | 56));
        return if is_transient {
            Err(CurlError::Retryable(detail))
        } else {
            Err(CurlError::Fatal(detail))
        };
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_nul_and_zero_limit() {
        assert!(http_get_bytes("http://example.com/a", 1024).is_err());
        assert!(http_get_bytes("file:///etc/passwd", 1024).is_err());
        assert!(http_get_bytes("https://example.com/a\0b", 1024).is_err());
        assert!(http_get_bytes("https://example.com/a", 0).is_err());
    }

    #[test]
    fn maps_community_url_and_blocks_traversal() {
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
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/../a",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a/%2e%2e/b",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a?x=1",
            "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/a#frag",
        ] {
            assert_eq!(jsdelivr_fallback_url(bad), None);
            assert_eq!(github_contents_api_fallback_url(bad), None);
        }
    }
}
