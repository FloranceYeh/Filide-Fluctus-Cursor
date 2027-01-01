//! On-demand downloader and local manager for external `FilideFont` variants.
//!
//! Supports three static Regular+SemiBold variants stored in separate
//! subdirectories under `<app_fonts_dir>/<variant>/` so users can download,
//! switch, and delete each variant independently without bloating the binary.

use std::path::{Path, PathBuf};

use cursor_platform::{AppPaths, PlatformServices};

use crate::zip_extract;

pub(crate) const FONT_RELEASE_URL_PREFIX: &str =
    "https://github.com/FloranceYeh/Filide-Font/releases/download/fluctus-fonts/";

pub(crate) const MAX_FONT_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
pub(crate) const MAX_FONT_FILE_BYTES: usize = 24 * 1024 * 1024;

const ACTIVE_MARKER_FILE: &str = "active.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FontVariant {
    Basic,
    Sc,
    CjkSc,
}

impl FontVariant {
    pub(crate) const ALL: [Self; 3] = [Self::Basic, Self::Sc, Self::CjkSc];

    pub(crate) const fn is_builtin(self) -> bool {
        matches!(self, Self::Basic)
    }

    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::Sc => "sc",
            Self::CjkSc => "cjk-sc",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Basic => crate::i18n::t_cur("common.font_variant.basic"),
            Self::Sc => crate::i18n::t_cur("common.font_variant.sc"),
            Self::CjkSc => crate::i18n::t_cur("common.font_variant.cjk_sc"),
        }
    }

    pub(crate) const fn archive_name(self) -> &'static str {
        match self {
            Self::Basic => "FilideFont-Basic.zip",
            Self::Sc => "FilideFont-SC.zip",
            Self::CjkSc => "FilideFont-CJK-SC.zip",
        }
    }

    pub(crate) fn download_url(self) -> String {
        format!("{FONT_RELEASE_URL_PREFIX}{}", self.archive_name())
    }

    pub(crate) const fn regular_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Basic => &["FilideFont-Regular.ttf", "FilideFontNF-Regular.ttf"],
            Self::Sc => &["FilideFontSC-Regular.ttf"],
            Self::CjkSc => &["FilideFontCJKSC-Regular.ttf"],
        }
    }

    pub(crate) const fn semibold_candidates(self) -> &'static [&'static str] {
        match self {
            Self::Basic => &["FilideFont-SemiBold.ttf", "FilideFontNF-SemiBold.ttf"],
            Self::Sc => &["FilideFontSC-SemiBold.ttf"],
            Self::CjkSc => &["FilideFontCJKSC-SemiBold.ttf"],
        }
    }

    pub(crate) fn from_id(id: &str) -> Option<Self> {
        match id.trim() {
            "basic" => Some(Self::Basic),
            "sc" => Some(Self::Sc),
            "cjk-sc" => Some(Self::CjkSc),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DownloadedFonts {
    pub variant: FontVariant,
    pub regular: Vec<u8>,
    pub semibold: Vec<u8>,
    pub install_dir: PathBuf,
}

pub(crate) fn validate_font_download_url(url: &str) -> Result<(), String> {
    if !url.starts_with(FONT_RELEASE_URL_PREFIX) {
        return Err(crate::i18n::t_cur_fmt(
            "errors.font.disallowed_url",
            &[("url", url)],
        ));
    }
    if url.contains("..") || url.contains('\\') || url.chars().any(char::is_whitespace) {
        return Err(crate::i18n::t_cur("errors.font.invalid_url").to_owned());
    }
    Ok(())
}

pub(crate) fn app_fonts_dir() -> PathBuf {
    AppPaths::discover().config_dir.join("fonts")
}

pub(crate) fn variant_dir_in(base_dir: &Path, variant: FontVariant) -> PathBuf {
    base_dir.join(variant.id())
}

fn find_variant_file(dir: &Path, candidates: &[&str]) -> Option<PathBuf> {
    for &name in candidates {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub(crate) fn is_variant_installed_in(base_dir: &Path, variant: FontVariant) -> bool {
    let dir = variant_dir_in(base_dir, variant);
    find_variant_file(&dir, variant.regular_candidates()).is_some()
        && find_variant_file(&dir, variant.semibold_candidates()).is_some()
}

pub(crate) fn read_active_variant_in(base_dir: &Path) -> Option<FontVariant> {
    let raw = std::fs::read_to_string(base_dir.join(ACTIVE_MARKER_FILE)).ok()?;
    let variant = FontVariant::from_id(&raw)?;
    is_variant_installed_in(base_dir, variant).then_some(variant)
}

pub(crate) fn write_active_variant_in(base_dir: &Path, variant: Option<FontVariant>) {
    let marker = base_dir.join(ACTIVE_MARKER_FILE);
    match variant {
        Some(v) => {
            let _ = std::fs::create_dir_all(base_dir);
            let _ = std::fs::write(marker, v.id());
        }
        None => {
            let _ = std::fs::remove_file(marker);
        }
    }
}

pub(crate) fn load_variant_bytes_in(
    base_dir: &Path,
    variant: FontVariant,
) -> Option<(Vec<u8>, Vec<u8>)> {
    let dir = variant_dir_in(base_dir, variant);
    let reg_path = find_variant_file(&dir, variant.regular_candidates())?;
    let semi_path = find_variant_file(&dir, variant.semibold_candidates())?;
    let regular = std::fs::read(reg_path).ok()?;
    let semibold = std::fs::read(semi_path).ok()?;
    Some((regular, semibold))
}

pub(crate) fn delete_variant_in(base_dir: &Path, variant: FontVariant) -> Result<(), String> {
    if variant.is_builtin() {
        return Err(crate::i18n::t_cur("errors.font.cannot_delete_builtin").to_owned());
    }
    let dir = variant_dir_in(base_dir, variant);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|err| {
            let path = dir.display().to_string();
            let err_s = err.to_string();
            crate::i18n::t_cur_fmt(
                "errors.font.delete_failed",
                &[("label", variant.label()), ("path", &path), ("err", &err_s)],
            )
        })?;
    }
    if read_active_variant_in(base_dir).is_none() {
        let marker = base_dir.join(ACTIVE_MARKER_FILE);
        if marker.exists() {
            let _ = std::fs::remove_file(marker);
        }
    }
    Ok(())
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
    std::fs::create_dir_all(dir).map_err(|err| {
        let path = dir.display().to_string();
        let err_s = err.to_string();
        crate::i18n::t_cur_fmt(
            "errors.font.create_dir_failed",
            &[("path", &path), ("err", &err_s)],
        )
    })?;
    let target = dir.join(filename);
    let tmp = dir.join(format!("{filename}.tmp"));
    std::fs::write(&tmp, bytes).map_err(|err| {
        let path = tmp.display().to_string();
        let err_s = err.to_string();
        crate::i18n::t_cur_fmt(
            "errors.font.write_tmp_failed",
            &[("path", &path), ("err", &err_s)],
        )
    })?;
    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    std::fs::rename(&tmp, &target).map_err(|err| {
        let _ = std::fs::remove_file(&tmp);
        {
            let path = target.display().to_string();
            let err_s = err.to_string();
            crate::i18n::t_cur_fmt(
                "errors.font.save_failed",
                &[("path", &path), ("err", &err_s)],
            )
        }
    })?;
    Ok(target)
}

/// Extracts Regular and SemiBold TTF files for `variant` from a release ZIP and
/// writes them atomically into `<base_dir>/<variant>/`.
pub(crate) fn extract_and_install_variant(
    zip_bytes: &[u8],
    base_dir: &Path,
    variant: FontVariant,
) -> Result<DownloadedFonts, String> {
    let entries = zip_extract::parse_zip_central_directory(zip_bytes)?;
    let (reg_entry, reg_name) = pick_matching_entry(&entries, variant.regular_candidates())
        .ok_or_else(|| {
            crate::i18n::t_cur_fmt(
                "errors.font.missing_regular_ttf",
                &[("label", variant.label())],
            )
        })?;
    let (semi_entry, semi_name) = pick_matching_entry(&entries, variant.semibold_candidates())
        .ok_or_else(|| {
            crate::i18n::t_cur_fmt(
                "errors.font.missing_semibold_ttf",
                &[("label", variant.label())],
            )
        })?;

    let regular = zip_extract::extract_zip_entry(zip_bytes, reg_entry, MAX_FONT_FILE_BYTES)?;
    let semibold = zip_extract::extract_zip_entry(zip_bytes, semi_entry, MAX_FONT_FILE_BYTES)?;

    let install_dir = variant_dir_in(base_dir, variant);
    write_file_atomic(&install_dir, reg_name, &regular)?;
    write_file_atomic(&install_dir, semi_name, &semibold)?;
    write_active_variant_in(base_dir, Some(variant));

    Ok(DownloadedFonts {
        variant,
        regular,
        semibold,
        install_dir,
    })
}

/// Downloads the official archive for `variant` and installs it into
/// `<base_dir>/<variant>/`.
pub(crate) fn download_and_install_variant(
    services: &dyn PlatformServices,
    base_dir: &Path,
    variant: FontVariant,
) -> Result<DownloadedFonts, String> {
    let url = variant.download_url();
    validate_font_download_url(&url)?;
    let zip_bytes = services
        .http_get_bytes(&url, MAX_FONT_ARCHIVE_BYTES)
        .map_err(|err| err.to_string())?;
    if zip_bytes.is_empty() {
        return Err(crate::i18n::t_cur("errors.font.empty_archive").to_owned());
    }
    extract_and_install_variant(&zip_bytes, base_dir, variant)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    fn push_stored_entry(archive: &mut Vec<u8>, central: &mut Vec<u8>, name: &str, content: &[u8]) {
        let local_offset = archive.len() as u32;
        let crc = crc32fast::hash(content);
        let name_bytes = name.as_bytes();

        archive.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        archive.extend_from_slice(&20u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(&crc.to_le_bytes());
        archive.extend_from_slice(&(content.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(content.len() as u32).to_le_bytes());
        archive.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        archive.extend_from_slice(&0u16.to_le_bytes());
        archive.extend_from_slice(name_bytes);
        archive.extend_from_slice(content);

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
        assert_eq!(
            FontVariant::Basic.download_url(),
            "https://github.com/FloranceYeh/Filide-Font/releases/download/fluctus-fonts/FilideFont-Basic.zip"
        );
        assert_eq!(
            FontVariant::Sc.download_url(),
            "https://github.com/FloranceYeh/Filide-Font/releases/download/fluctus-fonts/FilideFont-SC.zip"
        );
        assert_eq!(
            FontVariant::CjkSc.download_url(),
            "https://github.com/FloranceYeh/Filide-Font/releases/download/fluctus-fonts/FilideFont-CJK-SC.zip"
        );
        for v in FontVariant::ALL {
            assert!(validate_font_download_url(&v.download_url()).is_ok());
        }
        assert!(validate_font_download_url("https://example.com/font.zip").is_err());
        assert!(validate_font_download_url(
            "https://github.com/FloranceYeh/Filide-Font/releases/download/fluctus-fonts/../evil.zip"
        )
        .is_err());
    }

    #[test]
    fn extracts_switches_and_deletes_font_variants_atomically() {
        let temp_dir = std::env::temp_dir().join(format!(
            "filide-font-variants-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));

        let sc_zip = build_zip(&[
            ("FilideFont-SC/FilideFontSC-Regular.ttf", b"SC_REG"),
            ("FilideFont-SC/FilideFontSC-SemiBold.ttf", b"SC_SEMI"),
        ]);
        let installed =
            extract_and_install_variant(&sc_zip, &temp_dir, FontVariant::Sc).expect("install sc");
        assert_eq!(installed.variant, FontVariant::Sc);
        assert!(is_variant_installed_in(&temp_dir, FontVariant::Sc));
        assert!(!is_variant_installed_in(&temp_dir, FontVariant::Basic));
        assert_eq!(read_active_variant_in(&temp_dir), Some(FontVariant::Sc));

        let (reg, semi) =
            load_variant_bytes_in(&temp_dir, FontVariant::Sc).expect("load installed sc");
        assert_eq!(reg, b"SC_REG");
        assert_eq!(semi, b"SC_SEMI");

        delete_variant_in(&temp_dir, FontVariant::Sc).expect("delete sc");
        assert!(!is_variant_installed_in(&temp_dir, FontVariant::Sc));
        assert_eq!(read_active_variant_in(&temp_dir), None);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
