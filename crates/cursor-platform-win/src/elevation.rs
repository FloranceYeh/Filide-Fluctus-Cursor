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

#[cfg(windows)]
const SECURITY_MANDATORY_MEDIUM_RID: u32 = 0x2000;

/// Returns the current process token's mandatory integrity level RID on Windows.
#[cfg(windows)]
pub fn current_process_integrity_rid() -> Option<u32> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
        TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    // SAFETY: Queries the current process token read-only for mandatory integrity level.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return None;
    }

    let mut needed = 0u32;
    // SAFETY: Size-query call with null buffer.
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed == 0 {
        // SAFETY: Closes token handle obtained from `OpenProcessToken`.
        let _ = unsafe { CloseHandle(token) };
        return None;
    }

    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: `buffer` is 8-byte aligned and has at least `needed` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .is_ok();
    // SAFETY: Closes token handle obtained from `OpenProcessToken`.
    let _ = unsafe { CloseHandle(token) };
    if !ok {
        return None;
    }

    // SAFETY: `GetTokenInformation(TokenIntegrityLevel)` succeeded and populated `TOKEN_MANDATORY_LABEL`.
    let label = unsafe { &*(buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()) };
    let sid = label.Label.Sid;
    if sid.0.is_null() {
        return None;
    }
    // SAFETY: `sid` points into `buffer` for the lifetime of this function.
    let count = unsafe { *GetSidSubAuthorityCount(sid) };
    if count == 0 {
        return None;
    }
    // SAFETY: `count - 1` is a valid sub-authority index for `sid`.
    let rid = unsafe { *GetSidSubAuthority(sid, u32::from(count - 1)) };
    Some(rid)
}

/// Returns `true` when the current Windows process is running below Medium integrity level.
#[cfg(windows)]
pub fn is_current_process_low_integrity() -> bool {
    current_process_integrity_rid().is_some_and(|rid| rid < SECURITY_MANDATORY_MEDIUM_RID)
}

#[cfg(not(windows))]
pub fn is_current_process_low_integrity() -> bool {
    false
}

/// Displays a native warning dialog when the Windows binary is running at Low integrity level.
#[cfg(windows)]
pub fn show_low_integrity_warning(exe_path: &Path) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};

    let title_str = format!(
        "{}\0",
        cursor_core::i18n::t_cur("errors.platform.win_low_integrity_title")
    );
    let title: Vec<u16> = title_str.encode_utf16().collect();
    let path_str = exe_path.display().to_string();
    let msg = format!(
        "{}\0",
        cursor_core::i18n::t_cur_fmt(
            "errors.platform.win_low_integrity_body",
            &[("path", &path_str)],
        )
    );
    let body: Vec<u16> = msg.encode_utf16().collect();
    // SAFETY: Both strings are valid null-terminated UTF-16 buffers.
    unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(body.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONWARNING,
        );
    }
}

#[cfg(not(windows))]
pub fn show_low_integrity_warning(_exe_path: &std::path::Path) {}

/// Preserves `original`'s mandatory integrity label on `destination` (or forces Medium IL
/// if `destination` inherited a Low IL label while `original` has no explicit label).
#[cfg(windows)]
pub fn preserve_file_integrity_label(
    original: &Path,
    destination: &Path,
) -> Result<(), PlatformError> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
    use windows::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows::Win32::Security::{
        AclSizeInformation, AddMandatoryAce, AllocateAndInitializeSid, FreeSid, GetAce,
        GetAclInformation, GetSidSubAuthority, GetSidSubAuthorityCount, InitializeAcl, ACL,
        ACL_REVISION, ACL_SIZE_INFORMATION, LABEL_SECURITY_INFORMATION,
        PROTECTED_SACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SID_IDENTIFIER_AUTHORITY,
        SYSTEM_MANDATORY_LABEL_ACE,
    };

    const SYSTEM_MANDATORY_LABEL_NO_WRITE_UP: u32 = 0x1;

    fn to_wide(p: &Path) -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn sacl_first_rid(sacl: *const ACL) -> Option<u32> {
        if sacl.is_null() {
            return None;
        }
        let mut info = ACL_SIZE_INFORMATION::default();
        // SAFETY: `sacl` is non-null and returned by `GetNamedSecurityInfoW`.
        if unsafe {
            GetAclInformation(
                sacl,
                (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
                std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        }
        .is_err()
        {
            return None;
        }
        for idx in 0..info.AceCount {
            let mut ace_ptr = std::ptr::null_mut();
            // SAFETY: `idx < info.AceCount`.
            if unsafe { GetAce(sacl, idx, &mut ace_ptr) }.is_err() || ace_ptr.is_null() {
                continue;
            }
            // SAFETY: Mandatory label SACL entries are `SYSTEM_MANDATORY_LABEL_ACE`.
            let ace = unsafe { &*(ace_ptr.cast::<SYSTEM_MANDATORY_LABEL_ACE>()) };
            let sid = PSID((&ace.SidStart as *const u32).cast_mut().cast());
            // SAFETY: `sid` points at the trailing SID inside `ace`.
            let count = unsafe { *GetSidSubAuthorityCount(sid) };
            if count > 0 {
                // SAFETY: `count - 1` is a valid sub-authority index.
                let rid = unsafe { *GetSidSubAuthority(sid, u32::from(count - 1)) };
                return Some(rid);
            }
        }
        None
    }

    let orig_w = to_wide(original);
    let dest_w = to_wide(destination);

    let mut orig_sacl: *mut ACL = std::ptr::null_mut();
    let mut orig_sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: Valid UTF-16 path; queries only `LABEL_SECURITY_INFORMATION`.
    let rc_orig = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(orig_w.as_ptr()),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            None,
            None,
            None,
            Some(&mut orig_sacl),
            &mut orig_sd,
        )
    };
    if rc_orig != ERROR_SUCCESS {
        return Err(PlatformError::Win32(format!(
            "GetNamedSecurityInfoW(original) failed with {rc_orig:?}"
        )));
    }

    let orig_rid = sacl_first_rid(orig_sacl);
    let result = if !orig_sacl.is_null()
        && !matches!(orig_rid, Some(r) if r < SECURITY_MANDATORY_MEDIUM_RID)
    {
        // SAFETY: `orig_sacl` stays valid until `LocalFree(orig_sd)` below.
        let rc_set = unsafe {
            SetNamedSecurityInfoW(
                PWSTR(dest_w.as_ptr().cast_mut()),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION | PROTECTED_SACL_SECURITY_INFORMATION,
                PSID::default(),
                PSID::default(),
                None,
                Some(orig_sacl.cast_const()),
            )
        };
        if rc_set == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(PlatformError::Win32(format!(
                "SetNamedSecurityInfoW(copy label) failed with {rc_set:?}"
            )))
        }
    } else {
        // Original has no explicit mandatory label (normal Medium IL).
        // Inspect destination: if it inherited a Low IL label, override it to Medium IL.
        let mut dest_sacl: *mut ACL = std::ptr::null_mut();
        let mut dest_sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: Valid UTF-16 path; queries only `LABEL_SECURITY_INFORMATION`.
        let rc_dest = unsafe {
            GetNamedSecurityInfoW(
                PCWSTR(dest_w.as_ptr()),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                None,
                None,
                None,
                Some(&mut dest_sacl),
                &mut dest_sd,
            )
        };
        let needs_medium = if rc_dest == ERROR_SUCCESS {
            let rid = sacl_first_rid(dest_sacl);
            if !dest_sd.0.is_null() {
                // SAFETY: `dest_sd` was allocated by `GetNamedSecurityInfoW`.
                let _ = unsafe { LocalFree(HLOCAL(dest_sd.0)) };
            }
            rid.is_some_and(|r| r < SECURITY_MANDATORY_MEDIUM_RID)
        } else {
            false
        };

        if !needs_medium {
            Ok(())
        } else {
            let auth = SID_IDENTIFIER_AUTHORITY {
                Value: [0, 0, 0, 0, 0, 16],
            };
            let mut med_sid = PSID::default();
            // SAFETY: Allocates the standard Medium IL SID (`S-1-16-8192`).
            if let Err(err) = unsafe {
                AllocateAndInitializeSid(
                    &auth,
                    1,
                    SECURITY_MANDATORY_MEDIUM_RID,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    &mut med_sid,
                )
            } {
                Err(PlatformError::Win32(format!(
                    "AllocateAndInitializeSid(Medium IL) failed: {err}"
                )))
            } else {
                let mut acl_buf = [0u8; 64];
                let acl_ptr = acl_buf.as_mut_ptr().cast::<ACL>();
                // SAFETY: `acl_buf` is large enough for ACL header + single mandatory label ACE + 1-subauth SID.
                let init_ok = unsafe { InitializeAcl(acl_ptr, acl_buf.len() as u32, ACL_REVISION) };
                let set_res = if init_ok.is_ok() {
                    // SAFETY: `acl_ptr` is initialized and `med_sid` is valid until `FreeSid`.
                    let ace_ok = unsafe {
                        AddMandatoryAce(
                            acl_ptr,
                            ACL_REVISION,
                            Default::default(),
                            SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
                            med_sid,
                        )
                    };
                    if ace_ok.is_ok() {
                        // SAFETY: Sets protected Medium IL mandatory label on `destination`.
                        let rc_set = unsafe {
                            SetNamedSecurityInfoW(
                                PWSTR(dest_w.as_ptr().cast_mut()),
                                SE_FILE_OBJECT,
                                LABEL_SECURITY_INFORMATION | PROTECTED_SACL_SECURITY_INFORMATION,
                                PSID::default(),
                                PSID::default(),
                                None,
                                Some(acl_ptr.cast_const()),
                            )
                        };
                        if rc_set == ERROR_SUCCESS {
                            Ok(())
                        } else {
                            Err(PlatformError::Win32(format!(
                                "SetNamedSecurityInfoW(Medium IL) failed with {rc_set:?}"
                            )))
                        }
                    } else {
                        Err(PlatformError::Win32("AddMandatoryAce failed".to_owned()))
                    }
                } else {
                    Err(PlatformError::Win32("InitializeAcl failed".to_owned()))
                };
                // SAFETY: `med_sid` was allocated by `AllocateAndInitializeSid`.
                let _ = unsafe { FreeSid(med_sid) };
                set_res
            }
        }
    };

    if !orig_sd.0.is_null() {
        // SAFETY: `orig_sd` was allocated by `GetNamedSecurityInfoW`.
        let _ = unsafe { LocalFree(HLOCAL(orig_sd.0)) };
    }
    result
}

#[cfg(not(windows))]
pub fn preserve_file_integrity_label(
    _original: &std::path::Path,
    _destination: &std::path::Path,
) -> Result<(), PlatformError> {
    Ok(())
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
