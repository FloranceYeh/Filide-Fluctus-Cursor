use std::path::Path;

use crate::PlatformError;

#[cfg(windows)]
const TASK_NAME: &str = "FilideFluctusCursor";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Updates Windows logon startup registration using the standard `HKCU\...\Run` entry.
pub fn set_enabled(enabled: bool, config_path: &Path) -> Result<(), PlatformError> {
    set_enabled_with_elevation(enabled, config_path, false)
}

/// Updates Windows logon startup registration.
///
/// - When `enabled && elevated`: creates/updates a Task Scheduler `ONLOGON` task with
///   `/RL HIGHEST` (silent elevated startup without UAC prompts) and removes any legacy
///   `HKCU\...\Run` entry so the app does not launch twice.
/// - When `enabled && !elevated`: writes the `HKCU\...\Run` entry and best-effort removes
///   any leftover scheduled task.
/// - When `!enabled`: removes both the `HKCU\...\Run` entry and the scheduled task.
#[cfg(windows)]
pub fn set_enabled_with_elevation(
    enabled: bool,
    config_path: &Path,
    elevated: bool,
) -> Result<(), PlatformError> {
    if enabled && elevated {
        let executable = std::env::current_exe()?;
        let command = format_startup_command(&executable, config_path);
        create_elevated_logon_task(&command)?;
        if let Err(err) = set_run_key(None) {
            tracing::warn!(
                ?err,
                "failed to remove legacy Run key after creating elevated task"
            );
        }
        return Ok(());
    }

    if enabled {
        let executable = std::env::current_exe()?;
        let command = format_startup_command(&executable, config_path);
        set_run_key(Some(&command))?;
        if let Err(err) = delete_elevated_logon_task() {
            tracing::warn!(
                ?err,
                "failed to remove elevated scheduled task while switching to standard Run entry"
            );
            return Err(err);
        }
        return Ok(());
    }

    let run_res = set_run_key(None);
    let task_res = delete_elevated_logon_task();
    run_res?;
    task_res
}

#[cfg(not(windows))]
pub fn set_enabled_with_elevation(
    _enabled: bool,
    _config_path: &Path,
    _elevated: bool,
) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn format_startup_command(executable: &Path, config_path: &Path) -> String {
    format!(
        "\"{}\" --config \"{}\"",
        executable.display(),
        config_path.display()
    )
}

#[cfg(windows)]
fn create_elevated_logon_task(command: &str) -> Result<(), PlatformError> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let output = Command::new("schtasks")
        .args([
            "/Create", "/F", "/TN", TASK_NAME, "/SC", "ONLOGON", "/RL", "HIGHEST", "/TR", command,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| PlatformError::Win32(format!("failed to spawn schtasks: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(PlatformError::Win32(format!(
            "schtasks /Create failed ({}): {} {}",
            output.status,
            stdout.trim(),
            stderr.trim()
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn delete_elevated_logon_task() -> Result<(), PlatformError> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let query = Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| PlatformError::Win32(format!("failed to spawn schtasks /Query: {err}")))?;
    if !query.status.success() {
        let stderr = String::from_utf8_lossy(&query.stderr);
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("access is denied") || stderr.contains("拒绝访问") {
            return Err(PlatformError::Win32(format!(
                "schtasks /Query denied access for {TASK_NAME}: {}",
                stderr.trim()
            )));
        }
        // Task does not exist.
        return Ok(());
    }

    let output = Command::new("schtasks")
        .args(["/Delete", "/F", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|err| PlatformError::Win32(format!("failed to spawn schtasks /Delete: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(PlatformError::Win32(format!(
            "schtasks /Delete failed ({}): {} {}",
            output.status,
            stdout.trim(),
            stderr.trim()
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn set_run_key(command: Option<&str>) -> Result<(), PlatformError> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const VALUE_NAME: PCWSTR = w!("FilideFluctusCursor");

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

    let update_result = match command {
        Some(cmd) => {
            let mut utf16: Vec<u16> = cmd.encode_utf16().collect();
            utf16.push(0);
            // SAFETY: `utf16` is a null-terminated UTF-16 REG_SZ value.
            let bytes =
                unsafe { std::slice::from_raw_parts(utf16.as_ptr().cast::<u8>(), utf16.len() * 2) };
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

#[cfg(test)]
#[path = "tests/autostart.rs"]
mod tests;
