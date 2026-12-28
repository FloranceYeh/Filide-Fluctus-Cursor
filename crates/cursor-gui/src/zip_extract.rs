//! Minimal, zero-`unsafe` ZIP Central Directory parser and single-file extractor.
//!
//! Uses `flate2` and `crc32fast` (already present in `Cargo.lock`) so in-app updates
//! require zero new external crates while defending against zip-slip, symlinks,
//! zip bombs, and corrupted payloads.

#[cfg(any(all(windows, target_arch = "x86_64"), test))]
use std::io::Read;

#[cfg(any(all(windows, target_arch = "x86_64"), test))]
use flate2::read::DeflateDecoder;

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_HEADER_SIG: u32 = 0x0201_4b50;
#[cfg(any(all(windows, target_arch = "x86_64"), test))]
const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const EOCD_MIN_LEN: usize = 22;
const MAX_ZIP_COMMENT_LEN: usize = 65_535;
const MAX_CD_ENTRIES: usize = 4_096;

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(any(all(windows, target_arch = "x86_64"), test)), allow(dead_code))]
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
        return Err("ZIP 条目路径为空".to_owned());
    }
    if name.contains('\0') || name.chars().any(char::is_control) {
        return Err(format!("ZIP 条目路径包含非法控制字符：{name}"));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(format!("ZIP 条目不允许使用绝对路径：{name}"));
    }
    for (idx, part) in name.split(['/', '\\']).enumerate() {
        if part == ".." {
            return Err(format!("ZIP 条目不允许路径穿越：{name}"));
        }
        if idx == 0 && part.contains(':') {
            return Err(format!("ZIP 条目不允许包含盘符前缀：{name}"));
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
        find_eocd_offset(bytes).ok_or_else(|| "无法识别更新压缩包（缺少 EOCD 标记）".to_owned())?;

    let disk_number = read_u16_le(bytes, eocd + 4).ok_or("EOCD 数据截断")?;
    let cd_disk = read_u16_le(bytes, eocd + 6).ok_or("EOCD 数据截断")?;
    let entries_on_disk = read_u16_le(bytes, eocd + 8).ok_or("EOCD 数据截断")?;
    let total_entries = read_u16_le(bytes, eocd + 10).ok_or("EOCD 数据截断")?;
    let cd_size = read_u32_le(bytes, eocd + 12).ok_or("EOCD 数据截断")?;
    let cd_offset = read_u32_le(bytes, eocd + 16).ok_or("EOCD 数据截断")?;

    if disk_number != 0 || cd_disk != 0 || entries_on_disk != total_entries {
        return Err("不支持分卷 ZIP 更新包".to_owned());
    }
    if total_entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
        return Err("不支持 ZIP64 格式更新包".to_owned());
    }
    if usize::from(total_entries) > MAX_CD_ENTRIES {
        return Err("更新压缩包条目数量超出安全上限".to_owned());
    }

    let cd_start = cd_offset as usize;
    let cd_end = cd_start
        .checked_add(cd_size as usize)
        .filter(|&end| end <= eocd)
        .ok_or_else(|| "ZIP 中央目录边界无效".to_owned())?;

    let mut entries = Vec::with_capacity(usize::from(total_entries));
    let mut cursor = cd_start;
    for _ in 0..total_entries {
        if cursor.checked_add(46).map_or(true, |end| end > cd_end) {
            return Err("ZIP 中央目录条目截断".to_owned());
        }
        if read_u32_le(bytes, cursor) != Some(CD_HEADER_SIG) {
            return Err("ZIP 中央目录签名无效".to_owned());
        }
        let compression_method = read_u16_le(bytes, cursor + 10).ok_or("ZIP 条目截断")?;
        let crc32 = read_u32_le(bytes, cursor + 16).ok_or("ZIP 条目截断")?;
        let compressed_size = read_u32_le(bytes, cursor + 20).ok_or("ZIP 条目截断")?;
        let uncompressed_size = read_u32_le(bytes, cursor + 24).ok_or("ZIP 条目截断")?;
        let name_len = read_u16_le(bytes, cursor + 28).ok_or("ZIP 条目截断")? as usize;
        let extra_len = read_u16_le(bytes, cursor + 30).ok_or("ZIP 条目截断")? as usize;
        let comment_len = read_u16_le(bytes, cursor + 32).ok_or("ZIP 条目截断")? as usize;
        let external_attrs = read_u32_le(bytes, cursor + 38).ok_or("ZIP 条目截断")?;
        let local_header_offset = read_u32_le(bytes, cursor + 42).ok_or("ZIP 条目截断")?;

        if compressed_size == u32::MAX
            || uncompressed_size == u32::MAX
            || local_header_offset == u32::MAX
        {
            return Err("不支持 ZIP64 条目".to_owned());
        }

        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|&end| end <= cd_end)
            .ok_or_else(|| "ZIP 文件名长度越界".to_owned())?;
        let raw_name = &bytes[name_start..name_end];
        let name = std::str::from_utf8(raw_name)
            .map_err(|_| "ZIP 条目文件名不是有效的 UTF-8".to_owned())?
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
            .ok_or_else(|| "ZIP 扩展字段越界".to_owned())?;
    }

    Ok(entries)
}

/// Extracts a single non-symlink entry using Stored (0) or Deflate (8) compression,
/// strictly enforcing `max_bytes` and verifying both uncompressed size and CRC-32.
#[cfg(any(all(windows, target_arch = "x86_64"), test))]
pub(crate) fn extract_zip_entry(
    bytes: &[u8],
    entry: &ZipEntryMeta,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if entry.is_symlink {
        return Err(format!("出于安全考虑拒绝解压符号链接：{}", entry.name));
    }
    if entry.uncompressed_size as usize > max_bytes {
        return Err(format!(
            "更新文件大小超过上限（{} 字节）",
            entry.uncompressed_size
        ));
    }

    let local = entry.local_header_offset as usize;
    if read_u32_le(bytes, local) != Some(LOCAL_HEADER_SIG) {
        return Err("ZIP 本地文件头签名无效".to_owned());
    }
    let local_name_len = read_u16_le(bytes, local + 26).ok_or("ZIP 本地头截断")? as usize;
    let local_extra_len = read_u16_le(bytes, local + 28).ok_or("ZIP 本地头截断")? as usize;
    let data_start = local
        .checked_add(30)
        .and_then(|v| v.checked_add(local_name_len))
        .and_then(|v| v.checked_add(local_extra_len))
        .ok_or_else(|| "ZIP 数据偏移溢出".to_owned())?;
    let data_end = data_start
        .checked_add(entry.compressed_size as usize)
        .filter(|&end| end <= bytes.len())
        .ok_or_else(|| "ZIP 压缩数据边界越界".to_owned())?;
    let compressed = &bytes[data_start..data_end];

    let out = match entry.compression_method {
        0 => {
            if compressed.len() > max_bytes {
                return Err("更新文件大小超过上限".to_owned());
            }
            compressed.to_vec()
        }
        8 => {
            let cap = (entry.uncompressed_size as usize).min(max_bytes);
            let mut decoded = Vec::with_capacity(cap);
            let limit = (max_bytes as u64).saturating_add(1);
            let mut decoder = DeflateDecoder::new(compressed).take(limit);
            decoder
                .read_to_end(&mut decoded)
                .map_err(|err| format!("解压更新文件失败：{err}"))?;
            if decoded.len() > max_bytes {
                return Err("解压后的文件超过安全大小上限".to_owned());
            }
            decoded
        }
        method => {
            return Err(format!("不支持的 ZIP 压缩方式：{method}"));
        }
    };

    if out.len() != entry.uncompressed_size as usize {
        return Err(format!(
            "解压后文件大小不匹配（期望 {} 字节，实际 {} 字节）",
            entry.uncompressed_size,
            out.len()
        ));
    }
    let actual_crc = crc32fast::hash(&out);
    if actual_crc != entry.crc32 {
        return Err("更新文件 CRC-32 校验失败".to_owned());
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
        [] => return Err(format!("更新压缩包中未找到 {TARGET_EXE}")),
        _ => return Err(format!("更新压缩包中包含多个 {TARGET_EXE}，已取消更新")),
    };

    let exe_bytes = extract_zip_entry(zip_bytes, entry, max_exe_bytes)?;
    if exe_bytes.len() < 64 || &exe_bytes[..2] != b"MZ" {
        return Err("提取的可执行文件头部校验失败（非有效 PE 文件）".to_owned());
    }
    Ok(exe_bytes)
}
