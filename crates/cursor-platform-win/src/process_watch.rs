use crate::PlatformError;

/// Blocks until the given process ID exits (used by `cursor-guard` to detect crashes).
#[cfg(windows)]
pub fn wait_for_process_exit(pid: u32) -> Result<(), PlatformError> {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
    };

    // SAFETY: Requesting minimal `PROCESS_SYNCHRONIZE` access to wait for process termination.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
        .map_err(|err| PlatformError::Win32(format!("OpenProcess({pid}) failed: {err}")))?;

    // SAFETY: `handle` is valid and has SYNCHRONIZE permission.
    let wait_res = unsafe { WaitForSingleObject(handle, INFINITE) };
    // SAFETY: Close the handle immediately after waiting.
    let _ = unsafe { CloseHandle(handle) };

    if wait_res == WAIT_OBJECT_0 {
        Ok(())
    } else {
        Err(PlatformError::Win32(format!(
            "WaitForSingleObject returned unexpected status: {}",
            wait_res.0
        )))
    }
}

#[cfg(not(windows))]
pub fn wait_for_process_exit(_pid: u32) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

/// Waits up to `timeout` for `pid` to exit. Returns `Ok(true)` if the process
/// has exited (or could not be opened because it already terminated) and `Ok(false)` on timeout.
#[cfg(windows)]
pub fn wait_for_process_exit_timeout(
    pid: u32,
    timeout: std::time::Duration,
) -> Result<bool, PlatformError> {
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    // SAFETY: Requesting minimal `PROCESS_SYNCHRONIZE` access to wait for process termination.
    let handle = match unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        Ok(handle) => handle,
        Err(err) if pid != 0 && err.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
            return Ok(true)
        }
        Err(err) => {
            return Err(PlatformError::Win32(format!(
                "OpenProcess({pid}) failed: {err}"
            )))
        }
    };
    let timeout_ms = timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
    // SAFETY: `handle` is valid and has SYNCHRONIZE permission.
    let wait_res = unsafe { WaitForSingleObject(handle, timeout_ms) };
    // SAFETY: Close the handle immediately after waiting.
    let _ = unsafe { CloseHandle(handle) };

    if wait_res == WAIT_OBJECT_0 {
        Ok(true)
    } else if wait_res == WAIT_TIMEOUT {
        Ok(false)
    } else {
        Err(PlatformError::Win32(format!(
            "WaitForSingleObject returned unexpected status: {}",
            wait_res.0
        )))
    }
}

#[cfg(not(windows))]
pub fn wait_for_process_exit_timeout(
    _pid: u32,
    _timeout: std::time::Duration,
) -> Result<bool, PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}
