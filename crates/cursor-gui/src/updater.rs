//! In-app GitHub Releases checker, SHA-256 verifier, and staged self-updater.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use cursor_platform::PlatformServices;
use eframe::egui;
use serde::Deserialize;

use crate::i18n::{t_cur, t_cur_fmt};
use crate::marketplace::sha256_hex;
#[cfg(any(all(windows, target_arch = "x86_64"), target_os = "macos"))]
use crate::zip_extract;

pub(crate) const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/AdrianoHG/Filide-Fluctus-Cursor/releases/latest";
pub(crate) const RELEASES_ATOM_URL: &str =
    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases.atom";
pub(crate) const RELEASE_DOWNLOAD_PREFIX: &str =
    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/";
pub(crate) const RELEASE_TAG_URL_PREFIX: &str =
    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/";
pub(crate) const RELEASES_HTML_PREFIX: &str =
    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/";

pub(crate) const MAX_RELEASE_META_BYTES: usize = 512 * 1024;
pub(crate) const MAX_SHA256_FILE_BYTES: usize = 4 * 1024;
pub(crate) const MAX_UPDATE_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) const MAX_EXTRACTED_EXE_BYTES: usize = 96 * 1024 * 1024;

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum UpdatePlatform {
    WindowsX64,
    MacOsUniversal,
    ArchLinuxX64,
    Unsupported,
}

impl UpdatePlatform {
    pub(crate) fn current() -> Self {
        #[cfg(all(windows, target_arch = "x86_64"))]
        {
            Self::WindowsX64
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOsUniversal
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            if cursor_platform_linux::arch_update::is_arch_x86_64() {
                Self::ArchLinuxX64
            } else {
                Self::Unsupported
            }
        }
        #[cfg(not(any(
            all(windows, target_arch = "x86_64"),
            target_os = "macos",
            all(target_os = "linux", target_arch = "x86_64")
        )))]
        {
            Self::Unsupported
        }
    }

    pub(crate) fn asset_suffix(self) -> Option<&'static str> {
        match self {
            Self::WindowsX64 => Some("-windows-x64.zip"),
            Self::MacOsUniversal => Some("-macos-universal.zip"),
            Self::ArchLinuxX64 => Some("-archlinux-x86_64.pkg.tar.zst"),
            Self::Unsupported => None,
        }
    }

    pub(crate) fn expected_asset_name(self, tag: &str) -> Option<String> {
        let suffix = self.asset_suffix()?;
        Some(format!("Filide-Fluctus-Cursor-{tag}{suffix}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub published_at: Option<String>,
    pub notes: String,
    pub html_url: String,
    pub asset: Option<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateStatus {
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        checked_version: String,
    },
    Available {
        release: ReleaseInfo,
        manual: bool,
    },
    Installing {
        tag: String,
        stage: String,
    },
    ReadyManual {
        tag: String,
        message: String,
        folder: PathBuf,
        html_url: String,
    },
    Error {
        message: String,
        retryable: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateEvent {
    StatusMessage(String),
    RestartForUpdate,
}

#[derive(Debug)]
enum WorkerResult {
    CheckDone {
        manual: bool,
        outcome: Result<ReleaseInfo, String>,
    },
    InstallStage {
        tag: String,
        stage: String,
    },
    InstallDone {
        tag: String,
        html_url: String,
        outcome: Result<InstallOutcome, String>,
    },
}

#[derive(Debug)]
#[cfg_attr(
    not(any(
        all(windows, target_arch = "x86_64"),
        target_os = "macos",
        all(target_os = "linux", target_arch = "x86_64")
    )),
    allow(dead_code)
)]
pub(crate) enum InstallOutcome {
    Restarting,
    ManualRequired { message: String, folder: PathBuf },
}

#[derive(Debug, Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAssetPayload>,
}

#[derive(Debug, Deserialize)]
struct GitHubAssetPayload {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// Parses a strict stable SemVer tag (`vX.Y.Z` or `X.Y.Z`). Rejects prerelease suffixes (`-...`).
pub(crate) fn parse_stable_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() || trimmed.contains('-') {
        return None;
    }
    let core = trimmed.split('+').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_version_triple_lenient(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub(crate) fn is_newer_release(latest_tag: &str, current_version: &str) -> bool {
    match (
        parse_stable_semver(latest_tag),
        parse_version_triple_lenient(current_version),
    ) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

pub(crate) fn validate_release_download_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || !trimmed.starts_with(RELEASE_DOWNLOAD_PREFIX) {
        return Err(t_cur("errors.updater.url_not_whitelisted").to_owned());
    }
    let rest = &trimmed[RELEASE_DOWNLOAD_PREFIX.len()..];
    let lower = rest.to_ascii_lowercase();
    if rest.is_empty()
        || rest.contains('\0')
        || rest.contains('\\')
        || rest.contains("..")
        || rest.contains('?')
        || rest.contains('#')
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || rest
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace())
        || rest.split('/').any(str::is_empty)
    {
        return Err(t_cur("errors.updater.url_illegal_chars").to_owned());
    }
    Ok(())
}

pub(crate) fn parse_sha256_digest(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))
        .unwrap_or(trimmed);
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

pub(crate) fn parse_sha256_sidecar(raw: &str, expected_filename: &str) -> Result<String, String> {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .ok_or_else(|| t_cur("errors.updater.sha256_empty").to_owned())?;
    let mut parts = line.split_whitespace();
    let hash_token = parts
        .next()
        .ok_or_else(|| t_cur("errors.updater.sha256_format_invalid").to_owned())?;
    let hash = parse_sha256_digest(hash_token)
        .ok_or_else(|| t_cur("errors.updater.sha256_digest_invalid").to_owned())?;
    if let Some(raw_name) = parts.next() {
        let cleaned = raw_name.trim_start_matches('*');
        let base = cleaned
            .rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or(cleaned);
        if !base.eq_ignore_ascii_case(expected_filename) {
            return Err(t_cur_fmt(
                "errors.updater.sha256_target_mismatch",
                &[("expected", expected_filename), ("actual", base)],
            ));
        }
    }
    Ok(hash)
}

fn validate_release_html_url(raw: Option<String>, tag: &str) -> String {
    if let Some(url) = raw {
        let trimmed = url.trim();
        if trimmed.starts_with(RELEASES_HTML_PREFIX)
            && !trimmed
                .chars()
                .any(|c| c.is_ascii_control() || c.is_whitespace())
        {
            return trimmed.to_owned();
        }
    }
    format!("{RELEASE_TAG_URL_PREFIX}{tag}")
}

fn format_published_date(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.split('T').next().unwrap_or(trimmed).to_owned())
}

pub(crate) fn parse_github_release_json(
    bytes: &[u8],
    platform: UpdatePlatform,
) -> Result<ReleaseInfo, String> {
    let payload: GitHubReleasePayload = serde_json::from_slice(bytes).map_err(|err| {
        let err_s = err.to_string();
        t_cur_fmt("errors.updater.parse_release_failed", &[("err", &err_s)])
    })?;
    if payload.draft || payload.prerelease {
        return Err(t_cur("errors.updater.draft_or_prerelease_skipped").to_owned());
    }
    let tag = payload.tag_name.trim().to_owned();
    if parse_stable_semver(&tag).is_none() {
        return Err(t_cur_fmt(
            "errors.updater.parse_version_failed",
            &[("tag", &tag)],
        ));
    }

    let asset = if let Some(expected_name) = platform.expected_asset_name(&tag) {
        let fallback_suffix = platform.asset_suffix().unwrap_or_default();
        let matched = payload
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&expected_name))
            .or_else(|| {
                payload
                    .assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(fallback_suffix))
            });
        if let Some(matched) = matched {
            validate_release_download_url(&matched.browser_download_url)?;
            let sha_name = format!("{}.sha256", matched.name);
            let sha_url = payload
                .assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(&sha_name))
                .and_then(|a| {
                    validate_release_download_url(&a.browser_download_url)
                        .ok()
                        .map(|()| a.browser_download_url.clone())
                });
            let sha256 = matched.digest.as_deref().and_then(parse_sha256_digest);
            Some(ReleaseAsset {
                name: matched.name.clone(),
                download_url: matched.browser_download_url.clone(),
                size_bytes: matched.size,
                sha256,
                sha256_url: sha_url,
            })
        } else {
            None
        }
    } else {
        None
    };

    let display_name = payload
        .name
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| tag.clone());

    Ok(ReleaseInfo {
        html_url: validate_release_html_url(payload.html_url, &tag),
        published_at: format_published_date(payload.published_at.as_deref()),
        notes: payload.body.unwrap_or_default().trim().to_owned(),
        tag,
        name: display_name,
        asset,
    })
}

fn extract_tag_inner<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let start_idx = xml.find(&open)?;
    let after_open = &xml[start_idx + open.len()..];
    let gt = after_open.find('>')?;
    let body = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end_idx = body.find(&close)?;
    Some(&body[..end_idx])
}

fn extract_link_href(xml: &str) -> Option<&str> {
    let mut rest = xml;
    while let Some(idx) = rest.find("<link") {
        let after = &rest[idx + 5..];
        let tag_end = after.find('>')?;
        let attrs = &after[..tag_end];
        if let Some(href_idx) = attrs.find("href=\"") {
            let val = &attrs[href_idx + 6..];
            if let Some(end_quote) = val.find('"') {
                return Some(&val[..end_quote]);
            }
        }
        rest = &after[tag_end + 1..];
    }
    None
}

fn decode_xml_entities(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let lower = tag_buf.trim().to_ascii_lowercase();
                if lower.starts_with("br")
                    || lower.starts_with("/p")
                    || lower.starts_with("/li")
                    || lower.starts_with("/h")
                {
                    out.push('\n');
                } else if lower == "li" {
                    out.push_str("• ");
                }
            }
            _ if in_tag => tag_buf.push(ch),
            _ => out.push(ch),
        }
    }
    out.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// Fallback parser for `https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases.atom`,
/// avoiding anonymous GitHub REST API rate limits on shared proxy IPs.
pub(crate) fn parse_releases_atom(
    bytes: &[u8],
    platform: UpdatePlatform,
) -> Result<ReleaseInfo, String> {
    let xml = std::str::from_utf8(bytes)
        .map_err(|_| t_cur("errors.updater.atom_invalid_utf8").to_owned())?;
    let mut best: Option<((u64, u64, u64), ReleaseInfo)> = None;
    let mut rest = xml;
    while let Some(entry_start) = rest.find("<entry>") {
        let after_start = &rest[entry_start + 7..];
        let Some(entry_end) = after_start.find("</entry>") else {
            break;
        };
        let entry = &after_start[..entry_end];
        rest = &after_start[entry_end + 8..];

        let tag_opt = extract_link_href(entry)
            .and_then(|href| href.strip_prefix(RELEASE_TAG_URL_PREFIX))
            .map(|t| t.split(['?', '#']).next().unwrap_or(t).trim())
            .or_else(|| {
                extract_tag_inner(entry, "id")
                    .and_then(|id| id.rsplit('/').next())
                    .map(str::trim)
            });
        let Some(tag) = tag_opt else {
            continue;
        };
        let Some(version) = parse_stable_semver(tag) else {
            continue;
        };
        let title = extract_tag_inner(entry, "title")
            .map(|t| decode_xml_entities(t.trim()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| tag.to_owned());
        let published_at = format_published_date(extract_tag_inner(entry, "updated"));
        let notes = extract_tag_inner(entry, "content")
            .map(|c| decode_xml_entities(&strip_html_tags(&decode_xml_entities(c))))
            .unwrap_or_default();

        let asset = platform.expected_asset_name(tag).and_then(|name| {
            let download_url = format!("{RELEASE_DOWNLOAD_PREFIX}{tag}/{name}");
            let sha_url = format!("{download_url}.sha256");
            validate_release_download_url(&download_url).ok()?;
            validate_release_download_url(&sha_url).ok()?;
            Some(ReleaseAsset {
                name,
                download_url,
                size_bytes: 0,
                sha256: None,
                sha256_url: Some(sha_url),
            })
        });

        let info = ReleaseInfo {
            tag: tag.to_owned(),
            name: title,
            published_at,
            notes,
            html_url: format!("{RELEASE_TAG_URL_PREFIX}{tag}"),
            asset,
        };
        if best.as_ref().map_or(true, |(prev, _)| version > *prev) {
            best = Some((version, info));
        }
    }

    best.map(|(_, info)| info)
        .ok_or_else(|| t_cur("errors.updater.atom_no_stable").to_owned())
}

pub(crate) fn fetch_latest_release(
    services: &dyn PlatformServices,
    platform: UpdatePlatform,
) -> Result<ReleaseInfo, String> {
    let api_err = match services.http_get_bytes(LATEST_RELEASE_API_URL, MAX_RELEASE_META_BYTES) {
        Ok(bytes) => match parse_github_release_json(&bytes, platform) {
            Ok(info) => return Ok(info),
            Err(err) => err,
        },
        Err(err) => err.to_string(),
    };

    match services.http_get_bytes(RELEASES_ATOM_URL, MAX_RELEASE_META_BYTES) {
        Ok(bytes) => parse_releases_atom(&bytes, platform),
        Err(atom_err) => {
            let atom_s = atom_err.to_string();
            Err(t_cur_fmt(
                "errors.updater.check_failed",
                &[("api_err", &api_err), ("atom_err", &atom_s)],
            ))
        }
    }
}

pub(crate) fn download_and_verify_release(
    services: &dyn PlatformServices,
    release: &ReleaseInfo,
) -> Result<(ReleaseAsset, Vec<u8>), String> {
    let asset = release
        .asset
        .clone()
        .ok_or_else(|| t_cur("errors.updater.no_platform_asset").to_owned())?;
    validate_release_download_url(&asset.download_url)?;

    let expected_sha = if let Some(hash) = asset.sha256.as_deref().and_then(parse_sha256_digest) {
        hash
    } else if let Some(sha_url) = asset.sha256_url.as_deref() {
        validate_release_download_url(sha_url)?;
        let sha_bytes = services
            .http_get_bytes(sha_url, MAX_SHA256_FILE_BYTES)
            .map_err(|err| {
                let err_s = err.to_string();
                t_cur_fmt("errors.updater.download_sha256_failed", &[("err", &err_s)])
            })?;
        let raw = std::str::from_utf8(&sha_bytes)
            .map_err(|_| t_cur("errors.updater.sha256_not_text").to_owned())?;
        parse_sha256_sidecar(raw, &asset.name)?
    } else {
        return Err(t_cur("errors.updater.missing_sha256").to_owned());
    };

    let zip_bytes = services
        .http_get_bytes(&asset.download_url, MAX_UPDATE_ARCHIVE_BYTES)
        .map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.download_pkg_failed", &[("err", &err_s)])
        })?;
    if zip_bytes.is_empty() {
        return Err(t_cur("errors.updater.empty_pkg").to_owned());
    }
    if asset.size_bytes > 0 && zip_bytes.len() as u64 != asset.size_bytes {
        let expected = asset.size_bytes.to_string();
        let actual = zip_bytes.len().to_string();
        return Err(t_cur_fmt(
            "errors.updater.pkg_size_mismatch",
            &[("expected", &expected), ("actual", &actual)],
        ));
    }
    let actual_sha = sha256_hex(&zip_bytes);
    if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        return Err(t_cur("errors.updater.pkg_sha256_mismatch").to_owned());
    }
    Ok((asset, zip_bytes))
}

pub(crate) fn post_update_notice_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("updates").join("post-update-notice.txt")
}

fn create_stage_dir(cache_dir: &Path, tag: &str) -> Result<PathBuf, String> {
    let safe_tag: String = tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = cache_dir
        .join("updates")
        .join(format!("stage-{safe_tag}-{}-{seq}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|err| {
        let err_s = err.to_string();
        t_cur_fmt("errors.updater.create_tmp_dir_failed", &[("err", &err_s)])
    })?;
    Ok(dir)
}

#[cfg(any(all(windows, target_arch = "x86_64"), target_os = "macos"))]
fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".ffc-update-probe-{}.tmp", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn detect_macos_app_bundle(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name()?.to_str()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    if app_dir.extension()?.to_str()? != "app" {
        return None;
    }
    Some(app_dir.to_path_buf())
}

fn install_release_update(
    services: &dyn PlatformServices,
    release: &ReleaseInfo,
    config_path: &Path,
    daemon_pid: Option<u32>,
    stage_tx: &mpsc::Sender<WorkerResult>,
) -> Result<InstallOutcome, String> {
    let _ = stage_tx.send(WorkerResult::InstallStage {
        tag: release.tag.clone(),
        stage: t_cur("errors.updater.stage_downloading").to_owned(),
    });
    let (asset, zip_bytes) = download_and_verify_release(services, release)?;

    let _ = stage_tx.send(WorkerResult::InstallStage {
        tag: release.tag.clone(),
        stage: t_cur("errors.updater.stage_extracting").to_owned(),
    });
    let stage_dir = create_stage_dir(&services.paths().cache_dir, &release.tag)?;

    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        let _ = &asset;
        let exe_bytes =
            zip_extract::extract_windows_release_exe(&zip_bytes, MAX_EXTRACTED_EXE_BYTES)?;
        let staged_exe = stage_dir.join("Filide-Fluctus-Cursor.exe");
        fs::write(&staged_exe, &exe_bytes).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.write_exe_failed", &[("err", &err_s)])
        })?;

        let current_exe = std::env::current_exe().map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.get_current_exe_failed", &[("err", &err_s)])
        })?;
        let target_dir = current_exe
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| t_cur("errors.updater.get_current_dir_failed").to_owned())?;
        let helper_exe = stage_dir.join("ffc-updater-helper.exe");
        fs::copy(&current_exe, &helper_exe).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.prepare_helper_failed", &[("err", &err_s)])
        })?;

        let current_pid = std::process::id();
        let mut args = vec![
            "--apply-update".to_owned(),
            "--source".to_owned(),
            staged_exe.display().to_string(),
            "--target".to_owned(),
            current_exe.display().to_string(),
            "--config".to_owned(),
            config_path.display().to_string(),
            "--wait-pid".to_owned(),
            current_pid.to_string(),
        ];
        if let Some(dpid) = daemon_pid.filter(|&pid| pid != current_pid) {
            args.push("--wait-pid".to_owned());
            args.push(dpid.to_string());
        } else {
            args.push("--relaunch-gui".to_owned());
        }

        if is_dir_writable(target_dir)
            || cursor_platform_win::elevation::is_current_process_elevated()
        {
            std::process::Command::new(&helper_exe)
                .args(&args)
                .spawn()
                .map_err(|err| {
                    let err_s = err.to_string();
                    t_cur_fmt("errors.updater.launch_helper_failed", &[("err", &err_s)])
                })?;
            Ok(InstallOutcome::Restarting)
        } else {
            match cursor_platform_win::elevation::relaunch_exe_elevated(&helper_exe, &args) {
                Ok(()) => Ok(InstallOutcome::Restarting),
                Err(_) => Ok(InstallOutcome::ManualRequired {
                    message: t_cur("errors.updater.win_admin_required").to_owned(),
                    folder: stage_dir,
                }),
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = zip_extract::parse_zip_central_directory(&zip_bytes)?;
        let zip_path = stage_dir.join(&asset.name);
        fs::write(&zip_path, &zip_bytes).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.save_zip_failed", &[("err", &err_s)])
        })?;
        let unpacked = stage_dir.join("unpacked");
        fs::create_dir_all(&unpacked).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt(
                "errors.updater.create_unpack_dir_failed",
                &[("err", &err_s)],
            )
        })?;
        let status = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip_path)
            .arg(&unpacked)
            .status()
            .map_err(|err| {
                let err_s = err.to_string();
                t_cur_fmt("errors.updater.ditto_failed", &[("err", &err_s)])
            })?;
        if !status.success() {
            return Err(t_cur("errors.updater.macos_extract_failed").to_owned());
        }
        let staged_app = unpacked.join("Filide Fluctus Cursor.app");
        let staged_bin = staged_app
            .join("Contents")
            .join("MacOS")
            .join("Filide-Fluctus-Cursor");
        if !staged_bin.is_file() {
            return Err(t_cur("errors.updater.macos_missing_app_exe").to_owned());
        }
        let verify = std::process::Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(&staged_app)
            .status()
            .map_err(|err| {
                let err_s = err.to_string();
                t_cur_fmt("errors.updater.macos_verify_sig_failed", &[("err", &err_s)])
            })?;
        if !verify.success() {
            return Err(t_cur("errors.updater.macos_bad_sig").to_owned());
        }
        let _ = fs::remove_file(&zip_path);

        let Ok(current_exe) = std::env::current_exe() else {
            return Ok(InstallOutcome::ManualRequired {
                message: t_cur("errors.updater.macos_manual_replace").to_owned(),
                folder: unpacked,
            });
        };
        let Some(target_app) = detect_macos_app_bundle(&current_exe) else {
            return Ok(InstallOutcome::ManualRequired {
                message: t_cur("errors.updater.macos_not_in_bundle").to_owned(),
                folder: unpacked,
            });
        };
        let Some(parent) = target_app.parent() else {
            return Ok(InstallOutcome::ManualRequired {
                message: t_cur("errors.updater.macos_unknown_app_dir").to_owned(),
                folder: unpacked,
            });
        };
        if !is_dir_writable(parent) {
            return Ok(InstallOutcome::ManualRequired {
                message: t_cur("errors.updater.macos_dir_readonly").to_owned(),
                folder: unpacked,
            });
        }
        let helper_bin = stage_dir.join("ffc-updater-helper");
        fs::copy(&current_exe, &helper_bin).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.prepare_helper_failed", &[("err", &err_s)])
        })?;
        let current_pid = std::process::id();
        let mut cmd = std::process::Command::new(&helper_bin);
        cmd.arg("--apply-update")
            .arg("--source")
            .arg(&staged_app)
            .arg("--target")
            .arg(&target_app)
            .arg("--config")
            .arg(config_path)
            .arg("--wait-pid")
            .arg(current_pid.to_string());
        if let Some(dpid) = daemon_pid.filter(|&pid| pid != current_pid) {
            cmd.arg("--wait-pid").arg(dpid.to_string());
        } else {
            cmd.arg("--relaunch-gui");
        }
        cmd.spawn().map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.launch_helper_failed", &[("err", &err_s)])
        })?;
        Ok(InstallOutcome::Restarting)
    }

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        use std::os::unix::fs::PermissionsExt;

        use cursor_platform_linux::arch_update::{
            find_running_tray_pid, inspect_arch_package, install_package_via_pkexec,
            is_kwin_effect_loaded, is_owned_by_arch_package, spawn_detached_in_scope,
            ArchPackageCheck, PkexecOutcome, KWIN_PLUGIN_INSTALLED_PATH,
        };

        let _ = daemon_pid;
        fs::set_permissions(&stage_dir, fs::Permissions::from_mode(0o700)).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.chmod_update_dir_failed", &[("err", &err_s)])
        })?;
        let staged_pkg = stage_dir.join(&asset.name);
        fs::write(&staged_pkg, &zip_bytes).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.save_arch_pkg_failed", &[("err", &err_s)])
        })?;
        fs::set_permissions(&staged_pkg, fs::Permissions::from_mode(0o600)).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.chmod_pkg_failed", &[("err", &err_s)])
        })?;

        let _ = stage_tx.send(WorkerResult::InstallStage {
            tag: release.tag.clone(),
            stage: t_cur("errors.updater.stage_arch_verify").to_owned(),
        });
        match inspect_arch_package(&staged_pkg, &release.tag)? {
            ArchPackageCheck::Compatible => {}
            ArchPackageCheck::KwinAbiMismatch {
                pkg_kwin,
                host_kwin,
            } => {
                return Ok(InstallOutcome::ManualRequired {
                    message: t_cur_fmt(
                        "errors.updater.arch_kwin_mismatch",
                        &[("pkg_kwin", &pkg_kwin), ("host_kwin", &host_kwin)],
                    ),
                    folder: stage_dir,
                });
            }
        }

        let current_exe = std::env::current_exe().map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.get_current_exe_failed", &[("err", &err_s)])
        })?;
        if !is_owned_by_arch_package(&current_exe) {
            return Ok(InstallOutcome::ManualRequired {
                message: t_cur("errors.updater.arch_not_pacman").to_owned(),
                folder: stage_dir,
            });
        }

        let helper_bin = stage_dir.join("ffc-updater-helper");
        fs::copy(&current_exe, &helper_bin).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.prepare_helper_failed", &[("err", &err_s)])
        })?;
        fs::set_permissions(&helper_bin, fs::Permissions::from_mode(0o700)).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt("errors.updater.chmod_helper_failed", &[("err", &err_s)])
        })?;

        let old_plugin_sha = fs::read(KWIN_PLUGIN_INSTALLED_PATH)
            .ok()
            .map(|bytes| sha256_hex(&bytes));
        let effect_was_loaded = is_kwin_effect_loaded();
        let tray_pid = find_running_tray_pid();

        let _ = stage_tx.send(WorkerResult::InstallStage {
            tag: release.tag.clone(),
            stage: t_cur("errors.updater.stage_pacman_auth").to_owned(),
        });
        match install_package_via_pkexec(&staged_pkg) {
            PkexecOutcome::Installed => {}
            PkexecOutcome::Cancelled => {
                return Ok(InstallOutcome::ManualRequired {
                    message: t_cur("errors.updater.polkit_cancelled").to_owned(),
                    folder: stage_dir,
                });
            }
            PkexecOutcome::AuthUnavailable => {
                return Ok(InstallOutcome::ManualRequired {
                    message: t_cur("errors.updater.polkit_unavailable").to_owned(),
                    folder: stage_dir,
                });
            }
            PkexecOutcome::Failed(err) => {
                return Err(t_cur_fmt("errors.updater.pacman_failed", &[("err", &err)]));
            }
        }

        let new_plugin_sha = fs::read(KWIN_PLUGIN_INSTALLED_PATH)
            .ok()
            .map(|bytes| sha256_hex(&bytes));
        let plugin_changed = old_plugin_sha != new_plugin_sha;
        let notice = if effect_was_loaded && plugin_changed {
            t_cur_fmt(
                "errors.updater.updated_kwin_restart",
                &[("tag", &release.tag)],
            )
        } else {
            t_cur_fmt("errors.updater.updated_to", &[("tag", &release.tag)])
        };
        let notice_path = post_update_notice_path(&services.paths().cache_dir);
        if let Some(parent) = notice_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&notice_path, notice);

        let mut args = vec![
            "--apply-update".to_owned(),
            "--source".to_owned(),
            staged_pkg.display().to_string(),
            "--target".to_owned(),
            current_exe.display().to_string(),
            "--config".to_owned(),
            config_path.display().to_string(),
            "--wait-pid".to_owned(),
            std::process::id().to_string(),
            "--relaunch-gui".to_owned(),
        ];
        if effect_was_loaded {
            args.push("--reload-kwin-effect".to_owned());
        }
        if let Some(pid) = tray_pid {
            args.push("--restart-tray-pid".to_owned());
            args.push(pid.to_string());
        }
        spawn_detached_in_scope(&helper_bin, &args).map_err(|err| {
            let err_s = err.to_string();
            t_cur_fmt(
                "errors.updater.launch_restart_helper_failed",
                &[("err", &err_s)],
            )
        })?;
        Ok(InstallOutcome::Restarting)
    }

    #[cfg(not(any(
        all(windows, target_arch = "x86_64"),
        target_os = "macos",
        all(target_os = "linux", target_arch = "x86_64")
    )))]
    {
        let _ = (asset, zip_bytes, stage_dir, config_path, daemon_pid);
        Err(t_cur("errors.updater.platform_auto_replace_unsupported").to_owned())
    }
}

pub(crate) fn format_bytes_human(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[derive(Debug)]
pub(crate) struct UpdaterState {
    services: Arc<dyn PlatformServices>,
    config_path: PathBuf,
    daemon_pid: Option<u32>,
    platform: UpdatePlatform,
    current_version: &'static str,
    pub status: UpdateStatus,
    pub auto_check_triggered: bool,
    worker_rx: Option<Receiver<WorkerResult>>,
}

impl UpdaterState {
    pub(crate) fn new(
        services: Arc<dyn PlatformServices>,
        config_path: PathBuf,
        daemon_pid: Option<u32>,
    ) -> Self {
        Self {
            services,
            config_path,
            daemon_pid: daemon_pid.filter(|&pid| pid != 0 && pid != std::process::id()),
            platform: UpdatePlatform::current(),
            current_version: env!("CARGO_PKG_VERSION"),
            status: UpdateStatus::Idle,
            auto_check_triggered: false,
            worker_rx: None,
        }
    }

    pub(crate) fn request_daemon_exit(&self) -> std::io::Result<()> {
        let Some(pid) = self.daemon_pid else {
            return Ok(());
        };
        let signal = crate::update_quit_signal_path(&self.config_path, pid);
        if let Some(parent) = signal.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(signal, b"update")
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(
            self.status,
            UpdateStatus::Checking { .. } | UpdateStatus::Installing { .. }
        )
    }

    pub(crate) fn has_unignored_update(&self, ignored_version: Option<&str>) -> bool {
        match &self.status {
            UpdateStatus::Available { release, manual } => {
                *manual || ignored_version != Some(release.tag.as_str())
            }
            _ => false,
        }
    }

    pub(crate) fn start_check(&mut self, manual: bool, ctx: &egui::Context) {
        if self.is_busy() || !self.services.capabilities().https {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);
        self.status = UpdateStatus::Checking { manual };
        let services = Arc::clone(&self.services);
        let platform = self.platform;
        let egui_ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("ffc-update-check".to_owned())
            .spawn(move || {
                let outcome = fetch_latest_release(services.as_ref(), platform);
                let _ = tx.send(WorkerResult::CheckDone { manual, outcome });
                egui_ctx.request_repaint();
            });
        if let Err(err) = spawned {
            self.worker_rx = None;
            let err_s = err.to_string();
            self.status = UpdateStatus::Error {
                message: t_cur_fmt(
                    "errors.updater.spawn_check_thread_failed",
                    &[("err", &err_s)],
                ),
                retryable: true,
            };
        }
    }

    pub(crate) fn start_install(&mut self, release: ReleaseInfo, ctx: &egui::Context) {
        if self.is_busy() || !self.services.capabilities().in_app_update {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.worker_rx = Some(rx);
        self.status = UpdateStatus::Installing {
            tag: release.tag.clone(),
            stage: t_cur("errors.updater.stage_preparing_download").to_owned(),
        };
        let services = Arc::clone(&self.services);
        let config_path = self.config_path.clone();
        let daemon_pid = self.daemon_pid;
        let html_url = release.html_url.clone();
        let tag = release.tag.clone();
        let egui_ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("ffc-update-install".to_owned())
            .spawn(move || {
                let outcome = install_release_update(
                    services.as_ref(),
                    &release,
                    &config_path,
                    daemon_pid,
                    &tx,
                );
                let _ = tx.send(WorkerResult::InstallDone {
                    tag,
                    html_url,
                    outcome,
                });
                egui_ctx.request_repaint();
            });
        if let Err(err) = spawned {
            self.worker_rx = None;
            let err_s = err.to_string();
            self.status = UpdateStatus::Error {
                message: t_cur_fmt(
                    "errors.updater.spawn_download_thread_failed",
                    &[("err", &err_s)],
                ),
                retryable: true,
            };
        }
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) -> Vec<UpdateEvent> {
        let mut events = Vec::new();
        let mut disconnected = false;
        let mut finished = false;
        if let Some(rx) = &self.worker_rx {
            loop {
                match rx.try_recv() {
                    Ok(WorkerResult::CheckDone { manual, outcome }) => {
                        finished = true;
                        match outcome {
                            Ok(release) => {
                                if is_newer_release(&release.tag, self.current_version) {
                                    let msg = t_cur_fmt(
                                        "errors.updater.found_new_version",
                                        &[("tag", &release.tag)],
                                    );
                                    self.status = UpdateStatus::Available { release, manual };
                                    if manual {
                                        events.push(UpdateEvent::StatusMessage(msg));
                                    }
                                } else {
                                    self.status = UpdateStatus::UpToDate {
                                        checked_version: self.current_version.to_owned(),
                                    };
                                    if manual {
                                        events.push(UpdateEvent::StatusMessage(
                                            t_cur("errors.updater.up_to_date").to_owned(),
                                        ));
                                    }
                                }
                            }
                            Err(message) => {
                                // Stay quiet on background auto-check failures so offline users aren't spammed.
                                if manual {
                                    self.status = UpdateStatus::Error {
                                        message: message.clone(),
                                        retryable: true,
                                    };
                                    events.push(UpdateEvent::StatusMessage(message));
                                } else {
                                    self.status = UpdateStatus::Idle;
                                }
                            }
                        }
                    }
                    Ok(WorkerResult::InstallStage { tag, stage }) => {
                        self.status = UpdateStatus::Installing { tag, stage };
                    }
                    Ok(WorkerResult::InstallDone {
                        tag,
                        html_url,
                        outcome,
                    }) => {
                        finished = true;
                        match outcome {
                            Ok(InstallOutcome::Restarting) => {
                                self.status = UpdateStatus::Installing {
                                    tag: tag.clone(),
                                    stage: t_cur("errors.updater.stage_restarting").to_owned(),
                                };
                                events.push(UpdateEvent::StatusMessage(t_cur_fmt(
                                    "errors.updater.stage_restarting_tag",
                                    &[("tag", &tag)],
                                )));
                                events.push(UpdateEvent::RestartForUpdate);
                            }
                            Ok(InstallOutcome::ManualRequired { message, folder }) => {
                                events.push(UpdateEvent::StatusMessage(
                                    t_cur("errors.updater.manual_replace_ready").to_owned(),
                                ));
                                self.status = UpdateStatus::ReadyManual {
                                    tag,
                                    message,
                                    folder,
                                    html_url,
                                };
                            }
                            Err(message) => {
                                events.push(UpdateEvent::StatusMessage(message.clone()));
                                self.status = UpdateStatus::Error {
                                    message,
                                    retryable: true,
                                };
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if finished || disconnected {
            self.worker_rx = None;
            if disconnected && !finished && self.is_busy() {
                self.status = UpdateStatus::Error {
                    message: t_cur("errors.updater.unexpected_abort").to_owned(),
                    retryable: true,
                };
            }
        } else if self.is_busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        events
    }
}

/// Selects a marked release-note section in the UI language; Portuguese prefers
/// English when the fork has not published Portuguese notes for an older release.
pub(crate) fn localized_release_notes(notes: &str, lang: cursor_core::Language) -> &str {
    const MARKERS: [&str; 3] = [
        "<!-- i18n:zh-CN -->",
        "<!-- i18n:en -->",
        "<!-- i18n:pt-BR -->",
    ];
    let sections = MARKERS.map(|marker| notes.find(marker));
    let order = match lang {
        cursor_core::Language::ZhCn => [0, 1, 2],
        cursor_core::Language::En => [1, 0, 2],
        cursor_core::Language::PtBr => [2, 1, 0],
    };
    let Some((idx, start_marker)) = order
        .into_iter()
        .find_map(|idx| sections[idx].map(|pos| (idx, pos)))
    else {
        return notes.trim();
    };
    let start = start_marker + MARKERS[idx].len();
    let end = sections
        .into_iter()
        .flatten()
        .filter(|&pos| pos > start_marker)
        .min()
        .unwrap_or(notes.len());
    let trimmed = notes[start..end].trim();
    trimmed
        .strip_suffix("---")
        .map(str::trim)
        .unwrap_or(trimmed)
}

#[cfg(test)]
mod i18n_notes_tests {
    use super::localized_release_notes;

    #[test]
    fn localized_release_notes_selects_active_language_and_falls_back() {
        let bilingual = "<!-- i18n:zh-CN -->\n## 更新\n- 新增 i18n\n\n## 贡献者\n- @alice\n\n---\n\n<!-- i18n:en -->\n## Changes\n- Added i18n\n\n## Contributors\n- @alice";
        assert_eq!(
            localized_release_notes(bilingual, cursor_core::Language::ZhCn),
            "## 更新\n- 新增 i18n\n\n## 贡献者\n- @alice"
        );
        assert_eq!(
            localized_release_notes(bilingual, cursor_core::Language::En),
            "## Changes\n- Added i18n\n\n## Contributors\n- @alice"
        );

        let zh_only = "<!-- i18n:zh-CN -->\n仅中文说明";
        assert_eq!(
            localized_release_notes(zh_only, cursor_core::Language::En),
            "仅中文说明"
        );

        let trilingual = "<!-- i18n:zh-CN -->\nChinese\n---\n<!-- i18n:en -->\nEnglish\n---\n<!-- i18n:pt-BR -->\nPortuguês do Brasil";
        assert_eq!(
            localized_release_notes(trilingual, cursor_core::Language::PtBr),
            "Português do Brasil"
        );
        assert_eq!(
            localized_release_notes(trilingual, cursor_core::Language::En),
            "English"
        );
        assert_eq!(
            localized_release_notes(bilingual, cursor_core::Language::PtBr),
            "## Changes\n- Added i18n\n\n## Contributors\n- @alice"
        );
        let legacy = "Plain single-language notes";
        assert_eq!(
            localized_release_notes(legacy, cursor_core::Language::ZhCn),
            "Plain single-language notes"
        );
    }
}

#[cfg(test)]
#[path = "tests/updater.rs"]
mod tests;
