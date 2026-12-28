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
