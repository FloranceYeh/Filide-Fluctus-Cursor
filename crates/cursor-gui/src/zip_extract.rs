//! Minimal, zero-`unsafe` ZIP Central Directory parser and single-file extractor.
//!
//! Uses `flate2` and `crc32fast` (already present in `Cargo.lock`) so in-app updates
//! require zero new external crates while defending against zip-slip, symlinks,
//! zip bombs, and corrupted payloads.

use std::io::Read;

use flate2::read::DeflateDecoder;

use crate::i18n::{t_cur, t_cur_fmt};

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_HEADER_SIG: u32 = 0x0201_4b50;
const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const EOCD_MIN_LEN: usize = 22;
const MAX_ZIP_COMMENT_LEN: usize = 65_535;
const MAX_CD_ENTRIES: usize = 4_096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ZipEntryMeta {
    pub name: String,
    pub compression_method: u16,
    pub crc32: u32,
    pub compressed_size: u32,
    pub uncompressed_size: u32,
    pub local_header_offset: u32,
    pub is_symlink: bool,
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub(crate) fn validate_zip_entry_path(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(t_cur("errors.zip.empty_entry_path").to_owned());
    }
    if name.contains('\0') || name.chars().any(char::is_control) {
        return Err(t_cur_fmt(
            "errors.zip.illegal_control_char",
            &[("name", name)],
        ));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(t_cur_fmt("errors.zip.absolute_path", &[("name", name)]));
    }
    for (idx, part) in name.split(['/', '\\']).enumerate() {
        if part == ".." {
            return Err(t_cur_fmt("errors.zip.path_traversal", &[("name", name)]));
        }
        if idx == 0 && part.contains(':') {
            return Err(t_cur_fmt("errors.zip.drive_prefix", &[("name", name)]));
        }
    }
    Ok(())
}

fn find_eocd_offset(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < EOCD_MIN_LEN {
        return None;
    }
    let max_back = bytes.len().min(EOCD_MIN_LEN + MAX_ZIP_COMMENT_LEN);
    let search_start = bytes.len() - max_back;
    let mut pos = bytes.len() - EOCD_MIN_LEN;
    loop {
        if read_u32_le(bytes, pos) == Some(EOCD_SIG) {
            let comment_len = read_u16_le(bytes, pos + 20)? as usize;
            if pos + EOCD_MIN_LEN + comment_len == bytes.len() {
                return Some(pos);
            }
        }
        if pos == search_start {
            return None;
        }
        pos -= 1;
    }
}

/// Parses and path-validates every entry in a standard (non-ZIP64, single-disk) ZIP archive.
pub(crate) fn parse_zip_central_directory(bytes: &[u8]) -> Result<Vec<ZipEntryMeta>, String> {
    let eocd =
        find_eocd_offset(bytes).ok_or_else(|| t_cur("errors.zip.missing_eocd").to_owned())?;

    let disk_number = read_u16_le(bytes, eocd + 4)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;
    let cd_disk = read_u16_le(bytes, eocd + 6)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;
    let entries_on_disk = read_u16_le(bytes, eocd + 8)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;
    let total_entries = read_u16_le(bytes, eocd + 10)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;
    let cd_size = read_u32_le(bytes, eocd + 12)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;
    let cd_offset = read_u32_le(bytes, eocd + 16)
        .ok_or_else(|| t_cur("errors.zip.eocd_truncated").to_owned())?;

    if disk_number != 0 || cd_disk != 0 || entries_on_disk != total_entries {
        return Err(t_cur("errors.zip.split_archive_unsupported").to_owned());
    }
    if total_entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
        return Err(t_cur("errors.zip.zip64_archive_unsupported").to_owned());
    }
    if usize::from(total_entries) > MAX_CD_ENTRIES {
        return Err(t_cur("errors.zip.entry_count_exceeded").to_owned());
    }

    let cd_start = cd_offset as usize;
    let cd_end = cd_start
        .checked_add(cd_size as usize)
        .filter(|&end| end <= eocd)
        .ok_or_else(|| t_cur("errors.zip.cd_bounds_invalid").to_owned())?;

    let mut entries = Vec::with_capacity(usize::from(total_entries));
    let mut cursor = cd_start;
    for _ in 0..total_entries {
        if cursor.checked_add(46).map_or(true, |end| end > cd_end) {
            return Err(t_cur("errors.zip.cd_entry_truncated").to_owned());
        }
        if read_u32_le(bytes, cursor) != Some(CD_HEADER_SIG) {
            return Err(t_cur("errors.zip.cd_signature_invalid").to_owned());
        }
        let compression_method = read_u16_le(bytes, cursor + 10)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;
        let crc32 = read_u32_le(bytes, cursor + 16)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;
        let compressed_size = read_u32_le(bytes, cursor + 20)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;
        let uncompressed_size = read_u32_le(bytes, cursor + 24)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;
        let name_len = read_u16_le(bytes, cursor + 28)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?
            as usize;
        let extra_len = read_u16_le(bytes, cursor + 30)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?
            as usize;
        let comment_len = read_u16_le(bytes, cursor + 32)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?
            as usize;
        let external_attrs = read_u32_le(bytes, cursor + 38)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;
        let local_header_offset = read_u32_le(bytes, cursor + 42)
            .ok_or_else(|| t_cur("errors.zip.entry_truncated").to_owned())?;

        if compressed_size == u32::MAX
            || uncompressed_size == u32::MAX
            || local_header_offset == u32::MAX
        {
            return Err(t_cur("errors.zip.zip64_entry_unsupported").to_owned());
        }

        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|&end| end <= cd_end)
            .ok_or_else(|| t_cur("errors.zip.filename_out_of_bounds").to_owned())?;
        let raw_name = &bytes[name_start..name_end];
        let name = std::str::from_utf8(raw_name)
            .map_err(|_| t_cur("errors.zip.filename_invalid_utf8").to_owned())?
            .to_owned();
        validate_zip_entry_path(&name)?;

        let unix_mode = external_attrs >> 16;
        let is_symlink = (unix_mode & 0o170_000) == 0o120_000;

        entries.push(ZipEntryMeta {
            name,
            compression_method,
            crc32,
            compressed_size,
            uncompressed_size,
            local_header_offset,
            is_symlink,
        });

        cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .filter(|&end| end <= cd_end)
            .ok_or_else(|| t_cur("errors.zip.extra_out_of_bounds").to_owned())?;
    }

    Ok(entries)
}

/// Extracts a single non-symlink entry using Stored (0) or Deflate (8) compression,
/// strictly enforcing `max_bytes` and verifying both uncompressed size and CRC-32.
pub(crate) fn extract_zip_entry(
    bytes: &[u8],
    entry: &ZipEntryMeta,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if entry.is_symlink {
        return Err(t_cur_fmt(
            "errors.zip.symlink_rejected",
            &[("name", &entry.name)],
        ));
    }
    if entry.uncompressed_size as usize > max_bytes {
        let limit = entry.uncompressed_size.to_string();
        return Err(t_cur_fmt(
            "errors.zip.file_too_large_bytes",
            &[("limit", &limit)],
        ));
    }

    let local = entry.local_header_offset as usize;
    if read_u32_le(bytes, local) != Some(LOCAL_HEADER_SIG) {
        return Err(t_cur("errors.zip.local_sig_invalid").to_owned());
    }
    let local_name_len = read_u16_le(bytes, local + 26)
        .ok_or_else(|| t_cur("errors.zip.local_header_truncated").to_owned())?
        as usize;
    let local_extra_len = read_u16_le(bytes, local + 28)
        .ok_or_else(|| t_cur("errors.zip.local_header_truncated").to_owned())?
        as usize;
    let data_start = local
        .checked_add(30)
        .and_then(|v| v.checked_add(local_name_len))
        .and_then(|v| v.checked_add(local_extra_len))
        .ok_or_else(|| t_cur("errors.zip.data_offset_overflow").to_owned())?;
    let data_end = data_start
        .checked_add(entry.compressed_size as usize)
        .filter(|&end| end <= bytes.len())
        .ok_or_else(|| t_cur("errors.zip.compressed_bounds_invalid").to_owned())?;
    let compressed = &bytes[data_start..data_end];

    let out = match entry.compression_method {
        0 => {
            if compressed.len() > max_bytes {
                return Err(t_cur("errors.zip.file_too_large").to_owned());
            }
            compressed.to_vec()
        }
        8 => {
            let cap = (entry.uncompressed_size as usize).min(max_bytes);
            let mut decoded = Vec::with_capacity(cap);
            let limit = (max_bytes as u64).saturating_add(1);
            let mut decoder = DeflateDecoder::new(compressed).take(limit);
            decoder.read_to_end(&mut decoded).map_err(|err| {
                let err_s = err.to_string();
                t_cur_fmt("errors.zip.extract_failed", &[("err", &err_s)])
            })?;
            if decoded.len() > max_bytes {
                return Err(t_cur("errors.zip.extracted_too_large").to_owned());
            }
            decoded
        }
        method => {
            let method_s = method.to_string();
            return Err(t_cur_fmt(
                "errors.zip.unsupported_method",
                &[("method", &method_s)],
            ));
        }
    };

    if out.len() != entry.uncompressed_size as usize {
        let expected = entry.uncompressed_size.to_string();
        let actual = out.len().to_string();
        return Err(t_cur_fmt(
            "errors.zip.size_mismatch",
            &[("expected", &expected), ("actual", &actual)],
        ));
    }
    let actual_crc = crc32fast::hash(&out);
    if actual_crc != entry.crc32 {
        return Err(t_cur("errors.zip.crc32_mismatch").to_owned());
    }
    Ok(out)
}

#[cfg(any(all(windows, target_arch = "x86_64"), test))]
pub(crate) fn extract_windows_release_exe(
    zip_bytes: &[u8],
    max_exe_bytes: usize,
) -> Result<Vec<u8>, String> {
    const TARGET_EXE: &str = "Filide-Fluctus-Cursor.exe";

    let entries = parse_zip_central_directory(zip_bytes)?;
    let matches: Vec<&ZipEntryMeta> = entries
        .iter()
        .filter(|entry| {
            let normalized = entry.name.replace('\\', "/");
            if normalized.ends_with('/') {
                return false;
            }
            let parts: Vec<&str> = normalized.split('/').collect();
            let depth_ok = parts.len() == 1 || parts.len() == 2;
            depth_ok
                && parts
                    .last()
                    .is_some_and(|name| name.eq_ignore_ascii_case(TARGET_EXE))
        })
        .collect();

    let entry = match matches.as_slice() {
        [single] => *single,
        [] => return Err(t_cur_fmt("errors.zip.exe_missing", &[("exe", TARGET_EXE)])),
        _ => return Err(t_cur_fmt("errors.zip.exe_multiple", &[("exe", TARGET_EXE)])),
    };

    let exe_bytes = extract_zip_entry(zip_bytes, entry, max_exe_bytes)?;
    if exe_bytes.len() < 64 || &exe_bytes[..2] != b"MZ" {
        return Err(t_cur("errors.zip.invalid_pe_header").to_owned());
    }
    Ok(exe_bytes)
}
