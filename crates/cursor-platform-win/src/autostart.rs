use std::path::Path;

use crate::PlatformError;

#[cfg(windows)]
pub fn set_enabled(enabled: bool, config_path: &Path) -> Result<(), PlatformError> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const VALUE_NAME: PCWSTR = w!("FilideFluctusCursor");

    let startup_command = if enabled {
        let executable = std::env::current_exe()?;
        let mut command = Vec::new();
        append_quoted_path(&mut command, &executable);
        command.extend(" --config ".encode_utf16());
        append_quoted_path(&mut command, config_path);
        command.push(0);
        Some(command)
    } else {
        None
    };

    let mut key = HKEY::default();
    // SAFETY: Creates or opens the current user's Run key with value-write access.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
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
            "RegCreateKeyExW(Run) failed: {status:?}"
        )));
    }

    let update_result = match startup_command {
        Some(command) => {
            // SAFETY: `command` is a null-terminated UTF-16 REG_SZ value.
            let bytes = unsafe {
                std::slice::from_raw_parts(command.as_ptr().cast::<u8>(), command.len() * 2)
            };
            // SAFETY: `key` is open with KEY_SET_VALUE and `bytes` remains valid for this call.
            let status = unsafe { RegSetValueExW(key, VALUE_NAME, 0, REG_SZ, Some(bytes)) };
            if status.is_err() {
                Err(PlatformError::Win32(format!(
                    "RegSetValueExW(FilideFluctusCursor) failed: {status:?}"
                )))
            } else {
                Ok(())
            }
        }
        None => {
            // SAFETY: `key` is open with KEY_SET_VALUE.
            let status = unsafe { RegDeleteValueW(key, VALUE_NAME) };
            if status.is_err() && status != ERROR_FILE_NOT_FOUND {
                Err(PlatformError::Win32(format!(
                    "RegDeleteValueW(FilideFluctusCursor) failed: {status:?}"
                )))
            } else {
                Ok(())
            }
        }
    };

    // SAFETY: `key` was successfully opened by `RegCreateKeyExW`.
    let close_status = unsafe { RegCloseKey(key) };
    update_result?;
    if close_status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegCloseKey(Run) failed: {close_status:?}"
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn append_quoted_path(command: &mut Vec<u16>, path: &Path) {
    use std::os::windows::ffi::OsStrExt;

    command.push(b'"' as u16);
    command.extend(path.as_os_str().encode_wide());
    command.push(b'"' as u16);
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool, _config_path: &Path) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}
