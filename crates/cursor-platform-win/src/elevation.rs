//! Runtime elevation inspection and UAC relaunch helpers.

#[cfg(windows)]
use std::path::Path;

use crate::PlatformError;

/// Returns `true` when the current process token is elevated (Administrator).
#[cfg(windows)]
pub fn is_current_process_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    // SAFETY: Queries the current process token read-only for elevation status.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }

    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0u32;
    // SAFETY: `elevation` buffer size matches `TOKEN_ELEVATION`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    }
    .is_ok();
    // SAFETY: Closes the token handle obtained from `OpenProcessToken`.
    let _ = unsafe { CloseHandle(token) };

    ok && elevation.TokenIsElevated != 0
}

#[cfg(not(windows))]
pub fn is_current_process_elevated() -> bool {
    false
}

/// Launches the current executable with the `runas` verb (triggers Windows UAC prompt).
#[cfg(windows)]
pub fn relaunch_elevated(args: &[String]) -> Result<(), PlatformError> {
    let exe = std::env::current_exe()?;
    relaunch_exe_elevated(&exe, args)
}

#[cfg(not(windows))]
pub fn relaunch_elevated(_args: &[String]) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn relaunch_exe_elevated(
    _exe: &std::path::Path,
    _args: &[String],
) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn relaunch_exe_elevated(exe: &Path, args: &[String]) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let joined = join_windows_args(args);
    let params: Vec<u16> = joined.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: Valid null-terminated UTF-16 strings passed to `ShellExecuteW`.
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(params.as_ptr()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };

    // Per Win32 documentation, values <= 32 indicate an error (including UAC cancellation).
    let code = result.0 as isize;
    if code <= 32 {
        return Err(PlatformError::Win32(format!(
            "ShellExecuteW(runas) failed with code {code}"
        )));
    }
    Ok(())
}

/// Quotes arguments following Windows command-line parsing rules.
#[cfg_attr(not(windows), allow(dead_code))]
fn join_windows_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| quote_windows_arg(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat('\\').take(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat('\\').take(backslashes));
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    out.extend(std::iter::repeat('\\').take(backslashes * 2));
    out.push('"');
    out
}

/// Returns a human-readable OS version string (using `RtlGetVersion` on Windows so
/// Windows 11 builds >= 22000 are reported accurately regardless of app manifest).
#[cfg(windows)]
pub fn os_version_string() -> String {
    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(version_info: *mut OsVersionInfoW) -> i32;
    }

    let mut info = OsVersionInfoW {
        dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
        dw_major_version: 0,
        dw_minor_version: 0,
        dw_build_number: 0,
        dw_platform_id: 0,
        sz_csd_version: [0; 128],
    };
    // SAFETY: `info.dw_os_version_info_size` matches `OsVersionInfoW` and pointer is valid for writes.
    let status = unsafe { RtlGetVersion(&mut info) };
    if status != 0 {
        return std::env::consts::OS.to_owned();
    }
    let name = if info.dw_major_version == 10 && info.dw_build_number >= 22000 {
        "Windows 11"
    } else if info.dw_major_version == 10 {
        "Windows 10"
    } else {
        "Windows"
    };
    format!(
        "{name} ({}.{}.{})",
        info.dw_major_version, info.dw_minor_version, info.dw_build_number
    )
}

#[cfg(not(windows))]
pub fn os_version_string() -> String {
    std::env::consts::OS.to_owned()
}

#[cfg(test)]
#[path = "tests/elevation.rs"]
mod tests;
