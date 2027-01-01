//! First-launch on-demand downloader for external `FilideFont` files.
//!
//! Reuses `DesktopServices::http_get_bytes` and `zip_extract` (zero new crates)
//! so the release binary stays small while the UI upgrades seamlessly from the
//! system CJK fallback font to `FilideFont` once downloaded into the app's
//! persistent user data directory.

use std::path::{Path, PathBuf};

use cursor_platform::{AppPaths, PlatformServices};

use crate::zip_extract;

pub(crate) const FONT_RELEASE_URL_PREFIX: &str =
    "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/";
pub(crate) const DEFAULT_FONT_ARCHIVE_URL: &str =
    "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/latest/download/FilideFont-SC.zip";

pub(crate) const MAX_FONT_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const MAX_FONT_FILE_BYTES: usize = 24 * 1024 * 1024;

const REGULAR_NAMES: &[&str] = &["FilideFontCJKSC-Regular.ttf", "FilideFontSC-Regular.ttf"];
const SEMIBOLD_NAMES: &[&str] = &["FilideFontCJKSC-SemiBold.ttf", "FilideFontSC-SemiBold.ttf"];

#[derive(Debug, Clone)]
pub(crate) struct DownloadedFonts {
    pub regular: Vec<u8>,
    pub semibold: Vec<u8>,
    pub install_dir: PathBuf,
}

pub(crate) fn validate_font_download_url(url: &str) -> Result<(), String> {
    if !url.starts_with(FONT_RELEASE_URL_PREFIX) {
        return Err(format!("不允许从非官方字体地址下载：{url}"));
    }
    if url.contains("..") || url.contains('\\') || url.chars().any(char::is_whitespace) {
        return Err("字体下载地址格式无效".to_owned());
    }
    Ok(())
}

pub(crate) fn app_fonts_dir() -> PathBuf {
    AppPaths::discover().config_dir.join("fonts")
}

fn entry_basename(entry_name: &str) -> &str {
    entry_name.rsplit(['/', '\\']).next().unwrap_or(entry_name)
}

fn pick_matching_entry<'a>(
    entries: &'a [zip_extract::ZipEntryMeta],
    candidates: &[&str],
) -> Option<(&'a zip_extract::ZipEntryMeta, &'a str)> {
    for &wanted in candidates {
        if let Some(entry) = entries
            .iter()
            .find(|e| !e.is_symlink && entry_basename(&e.name).eq_ignore_ascii_case(wanted))
        {
            return Some((entry, entry_basename(&entry.name)));
        }
    }
    None
}

fn write_file_atomic(dir: &Path, filename: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir)
        .map_err(|err| format!("创建字体目录失败（{}）：{err}", dir.display()))?;
    let target = dir.join(filename);
    let tmp = dir.join(format!("{filename}.tmp"));
    std::fs::write(&tmp, bytes)
        .map_err(|err| format!("写入临时字体文件失败（{}）：{err}", tmp.display()))?;
    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    std::fs::rename(&tmp, &target).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        format!("保存字体文件失败（{}）：{err}", target.display())
    })?;
    Ok(target)
}

/// Extracts Regular and SemiBold TTF files from a `Filide-Font` release ZIP and
/// writes them atomically into `target_dir`.
pub(crate) fn extract_and_install_fonts(
    zip_bytes: &[u8],
    target_dir: &Path,
) -> Result<DownloadedFonts, String> {
    let entries = zip_extract::parse_zip_central_directory(zip_bytes)?;
    let (reg_entry, reg_name) = pick_matching_entry(&entries, REGULAR_NAMES)
        .ok_or_else(|| "字体压缩包中未找到 Regular TTF 文件".to_owned())?;
    let (semi_entry, semi_name) = pick_matching_entry(&entries, SEMIBOLD_NAMES)
        .ok_or_else(|| "字体压缩包中未找到 SemiBold TTF 文件".to_owned())?;

    let regular = zip_extract::extract_zip_entry(zip_bytes, reg_entry, MAX_FONT_FILE_BYTES)?;
    let semibold = zip_extract::extract_zip_entry(zip_bytes, semi_entry, MAX_FONT_FILE_BYTES)?;

    write_file_atomic(target_dir, reg_name, &regular)?;
    write_file_atomic(target_dir, semi_name, &semibold)?;

    Ok(DownloadedFonts {
        regular,
        semibold,
        install_dir: target_dir.to_path_buf(),
    })
}

/// Downloads the official `Filide-Font` SC archive and installs it into the
/// persistent per-user app fonts directory.
pub(crate) fn download_and_install_fonts(
    services: &dyn PlatformServices,
    url: &str,
    target_dir: &Path,
) -> Result<DownloadedFonts, String> {
    validate_font_download_url(url)?;
    let zip_bytes = services
        .http_get_bytes(url, MAX_FONT_ARCHIVE_BYTES)
        .map_err(|err| err.to_string())?;
    if zip_bytes.is_empty() {
        return Err("下载的字体压缩包为空".to_owned());
    }
    extract_and_install_fonts(&zip_bytes, target_dir)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn push_stored_entry(archive: &mut Vec<u8>, central: &mut Vec<u8>, name: &str, content: &[u8]) {
        let local_offset = archive.len() as u32;
        let crc = crc32fast::hash(content);
        let name_bytes = name.as_bytes();

        // Local file header
        archive.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        archive.extend_from_slice(&20u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes()); // stored
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&crc.to_le_bytes());
        archive.extend_from_slice(&(content.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(content.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(content);

        // Central directory header
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(content.len() as u32).to_le_bytes());
        central.extend_from_slice(&(content.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            push_stored_entry(&mut archive, &mut central, name, data);
        }
        let cd_offset = archive.len() as u32;
        let cd_size = central.len() as u32;
        archive.extend_from_slice(&central);
        archive.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&(files.len() as u16).to_le_bytes());
        archive.extend_from_slice(&(files.len() as u16).to_le_bytes());
        archive.extend_from_slice(&cd_size.to_le_bytes());
        archive.extend_from_slice(&cd_offset.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive
    }

    #[test]
    fn validates_official_font_release_urls() {
        assert!(validate_font_download_url(DEFAULT_FONT_ARCHIVE_URL).is_ok());
        assert!(validate_font_download_url("https://example.com/font.zip").is_err());
        assert!(validate_font_download_url(
            "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/../evil.zip"
        )
        .is_err());
    }

    #[test]
    fn extracts_and_installs_sc_fonts_atomically() {
        let zip_bytes = build_zip(&[
            ("FilideFont-SC/README.txt", b"ignored"),
            ("FilideFont-SC/FilideFontSC-Regular.ttf", b"REG_FONT_DATA"),
            ("FilideFont-SC/FilideFontSC-SemiBold.ttf", b"SEMI_FONT_DATA"),
        ]);
        let temp_dir = std::env::temp_dir().join(format!(
            "filide-font-fetch-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let installed =
            extract_and_install_fonts(&zip_bytes, &temp_dir).expect("should extract SC fonts");
        assert_eq!(installed.regular, b"REG_FONT_DATA");
        assert_eq!(installed.semibold, b"SEMI_FONT_DATA");
        assert_eq!(
            std::fs::read(temp_dir.join("FilideFontSC-Regular.ttf")).expect("read reg"),
            b"REG_FONT_DATA"
        );
        assert_eq!(
            std::fs::read(temp_dir.join("FilideFontSC-SemiBold.ttf")).expect("read semi"),
            b"SEMI_FONT_DATA"
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
