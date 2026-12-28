use crate::PlatformError;

/// Named mutex guard ensuring only one instance modifies the OS cursor scheme.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    _name: String,
    #[cfg(windows)]
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Result<Self, PlatformError> {
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
        use windows::Win32::System::Threading::CreateMutexW;

        let wide_name = HSTRING::from(name);
        // SAFETY: `wide_name` is a valid null-terminated UTF-16 string and we own the returned handle.
        let handle = match unsafe { CreateMutexW(None, false, &wide_name) } {
            Ok(h) => h,
            // Elevated primary instances create a mutex with a high-integrity DACL,
            // so a non-elevated secondary invocation receives ERROR_ACCESS_DENIED.
            Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => {
                return Err(PlatformError::AlreadyRunning);
            }
            Err(err) => {
                return Err(PlatformError::Win32(format!("CreateMutexW failed: {err}")));
            }
        };

        // SAFETY: `GetLastError` reads the calling thread's last-error value immediately after CreateMutexW.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: `handle` is a valid handle returned by `CreateMutexW`.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
            return Err(PlatformError::AlreadyRunning);
        }

        Ok(Self {
            _name: name.to_owned(),
            handle,
        })
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: We exclusively own `self.handle` and close it once on drop.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.handle) };
        }
    }
}

#[cfg(not(windows))]
impl SingleInstanceGuard {
    pub fn acquire(name: &str) -> Result<Self, PlatformError> {
        Ok(Self {
            _name: name.to_owned(),
        })
    }
}
