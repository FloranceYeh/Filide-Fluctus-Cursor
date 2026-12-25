use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use crate::PlatformError;

pub const IMPORT_PIPE_NAME: &str = r"\\.\pipe\FilideFluctusCursor.Import";

/// Background listener for forwarding `.ffcpack` import paths from secondary
/// double-click invocations to the already-running single instance via a Windows named pipe.
#[derive(Debug)]
pub struct ImportPipeServer {
    rx: Receiver<PathBuf>,
}

impl ImportPipeServer {
    pub fn try_poll(&self) -> Option<PathBuf> {
        self.rx.try_recv().ok()
    }
}

#[cfg(windows)]
impl ImportPipeServer {
    pub fn start() -> Self {
        use std::sync::mpsc;
        use std::thread;
        use windows::core::{w, HSTRING};
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
        use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
        use windows::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
            PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        };

        let (tx, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("ffcpack-ipc".to_owned())
            .spawn(move || {
                let pipe_name = HSTRING::from(IMPORT_PIPE_NAME);
                // Allow Authenticated Users to connect/write even when the primary
                // instance is running elevated (High integrity) and Explorer is Medium.
                let mut sd = PSECURITY_DESCRIPTOR::default();
                let has_sd = unsafe {
                    ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        w!("D:(A;;GA;;;AU)S:(ML;;NW;;;LW)"),
                        SDDL_REVISION_1,
                        &mut sd,
                        None,
                    )
                }
                .is_ok();
                let sa = SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0,
                    bInheritHandle: false.into(),
                };
                let sa_ptr = if has_sd { Some(&sa as *const _) } else { None };

                loop {
                    // SAFETY: Creates a local message-mode inbound named pipe instance.
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            &pipe_name,
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                            PIPE_UNLIMITED_INSTANCES,
                            0,
                            8192,
                            0,
                            sa_ptr,
                        )
                    };
                    if pipe.is_invalid() {
                        thread::sleep(std::time::Duration::from_millis(200));
                        continue;
                    }

                    // SAFETY: `pipe` is a valid named pipe handle; waits for a client connection.
                    let _ = unsafe { ConnectNamedPipe(pipe, None) };

                    let mut buf = vec![0u8; 8192];
                    let mut read_bytes: u32 = 0;
                    // SAFETY: `buf` is valid for writes up to `buf.len()` bytes.
                    let read_ok =
                        unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut read_bytes), None) }
                            .is_ok();
                    if read_ok && read_bytes > 0 {
                        let raw = String::from_utf8_lossy(&buf[..read_bytes as usize])
                            .trim()
                            .to_owned();
                        if !raw.is_empty() && tx.send(PathBuf::from(raw)).is_err() {
                            // SAFETY: Clean up handle before exiting background loop.
                            let _ = unsafe { DisconnectNamedPipe(pipe) };
                            let _ = unsafe { CloseHandle(pipe) };
                            return;
                        }
                    }

                    // SAFETY: Disconnect and close this connection handle cleanly.
                    let _ = unsafe { DisconnectNamedPipe(pipe) };
                    let _ = unsafe { CloseHandle(pipe) };
                }
            });
        Self { rx }
    }
}

#[cfg(not(windows))]
impl ImportPipeServer {
    pub fn start() -> Self {
        let (_tx, rx) = std::sync::mpsc::channel();
        Self { rx }
    }
}

/// Sends a `.ffcpack` file path to the running primary instance over the named pipe.
#[cfg(windows)]
pub fn send_import_path(path: &Path) -> Result<(), PlatformError> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
    };

    let pipe_name = HSTRING::from(IMPORT_PIPE_NAME);
    // SAFETY: Opens an existing named pipe for write-only delivery of the UTF-8 path.
    let handle = unsafe {
        CreateFileW(
            &pipe_name,
            GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|err| PlatformError::Win32(format!("CreateFileW(pipe) failed: {err}")))?;

    let payload = path.to_string_lossy();
    let bytes = payload.as_bytes();
    let mut written: u32 = 0;
    // SAFETY: `bytes` remains valid for the duration of `WriteFile`.
    let write_res = unsafe { WriteFile(handle, Some(bytes), Some(&mut written), None) };
    // SAFETY: We exclusively own `handle`.
    let _ = unsafe { CloseHandle(handle) };

    write_res.map_err(|err| PlatformError::Win32(format!("WriteFile(pipe) failed: {err}")))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn send_import_path(_path: &Path) -> Result<(), PlatformError> {
    Err(PlatformError::UnsupportedPlatform)
}

/// Brings an existing top-level window matching `title` to the foreground when running on Windows.
#[cfg(windows)]
pub fn focus_window_by_title(title: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let wide = HSTRING::from(title);
    // SAFETY: Looks up top-level window by title and restores/focuses it if found.
    if let Ok(hwnd) = unsafe { FindWindowW(None, &wide) } {
        if !hwnd.is_invalid() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn focus_window_by_title(_title: &str) {}
