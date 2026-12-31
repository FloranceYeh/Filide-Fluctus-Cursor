use crate::PlatformError;

pub const EXT_KEY_STR: &str = "Software\\Classes\\.ffcpack";
pub const PROG_ID: &str = "FilideFluctusCursor.Pack";
pub const PROG_ID_KEY_STR: &str = "Software\\Classes\\FilideFluctusCursor.Pack";

pub const MOTION_EXT_KEY_STR: &str = "Software\\Classes\\.ffmpack";
pub const MOTION_PROG_ID: &str = "FilideFluctusCursor.MotionPack";
pub const MOTION_PROG_ID_KEY_STR: &str = "Software\\Classes\\FilideFluctusCursor.MotionPack";

pub const ATTACHMENT_EXT_KEY_STR: &str = "Software\\Classes\\.ffapack";
pub const ATTACHMENT_PROG_ID: &str = "FilideFluctusCursor.AttachmentPack";
pub const ATTACHMENT_PROG_ID_KEY_STR: &str =
    "Software\\Classes\\FilideFluctusCursor.AttachmentPack";

/// Synchronizes the current-user (HKCU, no-admin) `.ffcpack` file association.
#[cfg(windows)]
pub fn sync_association(enabled: bool, icon_index: u32) -> Result<(), PlatformError> {
    use windows::core::w;
    sync_ext_association(
        enabled,
        icon_index,
        w!("Software\\Classes\\.ffcpack"),
        w!("Software\\Classes\\FilideFluctusCursor.Pack"),
        w!("Software\\Classes\\FilideFluctusCursor.Pack\\DefaultIcon"),
        w!("Software\\Classes\\FilideFluctusCursor.Pack\\shell\\open\\command"),
        PROG_ID,
        "Fluctus Cursor Pack",
    )
}

/// Synchronizes the current-user (HKCU, no-admin) `.ffmpack` file association.
#[cfg(windows)]
pub fn sync_motion_pack_association(enabled: bool, icon_index: u32) -> Result<(), PlatformError> {
    use windows::core::w;
    sync_ext_association(
        enabled,
        icon_index,
        w!("Software\\Classes\\.ffmpack"),
        w!("Software\\Classes\\FilideFluctusCursor.MotionPack"),
        w!("Software\\Classes\\FilideFluctusCursor.MotionPack\\DefaultIcon"),
        w!("Software\\Classes\\FilideFluctusCursor.MotionPack\\shell\\open\\command"),
        MOTION_PROG_ID,
        "Fluctus Motion Pack",
    )
}

/// Synchronizes the current-user (HKCU, no-admin) `.ffapack` file association.
#[cfg(windows)]
pub fn sync_attachment_pack_association(
    enabled: bool,
    icon_index: u32,
) -> Result<(), PlatformError> {
    use windows::core::w;
    sync_ext_association(
        enabled,
        icon_index,
        w!("Software\\Classes\\.ffapack"),
        w!("Software\\Classes\\FilideFluctusCursor.AttachmentPack"),
        w!("Software\\Classes\\FilideFluctusCursor.AttachmentPack\\DefaultIcon"),
        w!("Software\\Classes\\FilideFluctusCursor.AttachmentPack\\shell\\open\\command"),
        ATTACHMENT_PROG_ID,
        "Fluctus Attachment Pack",
    )
}

/// Shared HKCU file-association writer.
///
/// - When `enabled` is `true`, compares the registered executable path in `DefaultIcon`
///   and `shell\open\command` against `std::env::current_exe()`. Writes/updates only when
///   missing or moved, then notifies Explorer via `SHChangeNotify(SHCNE_ASSOCCHANGED, ...)`.
/// - When `enabled` is `false`, deletes the HKCU extension and ProgID keys and notifies
///   Explorer if any key existed.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn sync_ext_association(
    enabled: bool,
    icon_index: u32,
    ext_key: windows::core::PCWSTR,
    prog_key: windows::core::PCWSTR,
    icon_key: windows::core::PCWSTR,
    cmd_key: windows::core::PCWSTR,
    prog_id: &str,
    description: &str,
) -> Result<(), PlatformError> {
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

    if !enabled {
        let mut changed = false;
        for key_path in [ext_key, prog_key] {
            // SAFETY: Deletes only our own HKCU user-class keys if present.
            let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key_path) };
            if status.is_ok() {
                changed = true;
            } else if status != ERROR_FILE_NOT_FOUND {
                return Err(PlatformError::Win32(format!(
                    "RegDeleteTreeW failed: {status:?}"
                )));
            }
        }
        if changed {
            // SAFETY: Notifies shell of association changes with no extra pointers.
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        }
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let exe_str = exe.to_string_lossy();
    let expected_icon = format!("\"{exe_str}\",{icon_index}");
    let expected_cmd = format!("\"{exe_str}\" --import \"%1\"");

    let cur_ext = query_default_sz(ext_key);
    let cur_icon = query_default_sz(icon_key);
    let cur_cmd = query_default_sz(cmd_key);
    if cur_ext.as_deref() == Some(prog_id)
        && cur_icon.as_deref() == Some(expected_icon.as_str())
        && cur_cmd.as_deref() == Some(expected_cmd.as_str())
    {
        return Ok(());
    }

    set_default_sz(ext_key, prog_id)?;
    set_default_sz(prog_key, description)?;
    set_default_sz(icon_key, &expected_icon)?;
    set_default_sz(cmd_key, &expected_cmd)?;

    // SAFETY: Notifies Explorer so file icons and double-click handlers refresh immediately.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

#[cfg(windows)]
fn query_default_sz(subkey: windows::core::PCWSTR) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
        REG_VALUE_TYPE,
    };

    let mut key = HKEY::default();
    // SAFETY: Opens HKCU subkey read-only.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_QUERY_VALUE, &mut key) };
    if status.is_err() {
        return None;
    }

    let mut buf_len: u32 = 0;
    let mut val_type = REG_VALUE_TYPE::default();
    // SAFETY: Queries required byte size for the default value.
    let status = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR::null(),
            None,
            Some(&mut val_type),
            None,
            Some(&mut buf_len),
        )
    };
    if status.is_err() || buf_len < 2 {
        // SAFETY: `key` was opened by `RegOpenKeyExW`.
        let _ = unsafe { RegCloseKey(key) };
        return None;
    }

    let mut bytes = vec![0u8; buf_len as usize];
    // SAFETY: `bytes` has capacity `buf_len` matching the registry query.
    let status = unsafe {
        RegQueryValueExW(
            key,
            PCWSTR::null(),
            None,
            Some(&mut val_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut buf_len),
        )
    };
    // SAFETY: `key` was opened by `RegOpenKeyExW`.
    let _ = unsafe { RegCloseKey(key) };
    if status.is_err() {
        return None;
    }

    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let trimmed = u16s
        .iter()
        .position(|&c| c == 0)
        .map_or(&u16s[..], |end| &u16s[..end]);
    Some(String::from_utf16_lossy(trimmed))
}

#[cfg(windows)]
fn set_default_sz(subkey: windows::core::PCWSTR, value: &str) -> Result<(), PlatformError> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let mut key = HKEY::default();
    // SAFETY: Creates or opens our HKCU subkey with write access.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey,
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    };
    if status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegCreateKeyExW failed: {status:?}"
        )));
    }

    let mut wide: Vec<u16> = value.encode_utf16().collect();
    wide.push(0);
    // SAFETY: `wide` is null-terminated UTF-16 backing the REG_SZ write.
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
    // SAFETY: `key` is open with KEY_SET_VALUE and `bytes` stays valid for the call.
    let set_status = unsafe { RegSetValueExW(key, PCWSTR::null(), 0, REG_SZ, Some(bytes)) };
    // SAFETY: `key` was opened by `RegCreateKeyExW`.
    let close_status = unsafe { RegCloseKey(key) };

    if set_status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegSetValueExW failed: {set_status:?}"
        )));
    }
    if close_status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegCloseKey failed: {close_status:?}"
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn sync_association(_enabled: bool, _icon_index: u32) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn sync_motion_pack_association(_enabled: bool, _icon_index: u32) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn sync_attachment_pack_association(
    _enabled: bool,
    _icon_index: u32,
) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}
