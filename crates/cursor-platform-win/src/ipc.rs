use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use crate::PlatformError;

pub const IMPORT_PIPE_NAME: &str = r"\\.\pipe\FilideFluctusCursor.Import";
/// Sentinel payload sent over [`IMPORT_PIPE_NAME`] to wake the running instance's settings window.
pub const OPEN_SETTINGS_COMMAND: &str = "__FFC_OPEN_SETTINGS__";
#[cfg(windows)]
const MAX_IMPORT_PATH_BYTES: usize = 8192;

/// Background listener for forwarding `.ffcpack` / `.ffmpack` import paths from secondary
/// double-click invocations to the already-running single instance via a Windows named pipe.
#[derive(Debug)]
pub struct ImportPipeServer {
    rx: Receiver<PathBuf>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ImportPipeServer {
    pub fn try_poll(&self) -> Option<PathBuf> {
        self.rx.try_recv().ok()
    }
}

impl Drop for ImportPipeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        #[cfg(windows)]
        {
            use windows::core::HSTRING;
            use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
            use windows::Win32::Storage::FileSystem::{
                CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
            };

            let pipe_name = HSTRING::from(IMPORT_PIPE_NAME);
            // SAFETY: Opening the local pipe wakes its blocked connect. No payload is sent.
            if let Ok(handle) = unsafe {
                CreateFileW(
                    &pipe_name,
                    GENERIC_WRITE.0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
            } {
                // SAFETY: This is the client handle returned by CreateFileW above.
                let _ = unsafe { CloseHandle(handle) };
            }
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(windows)]
fn current_user_sid_string() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token = HANDLE::default();
    // SAFETY: Queries the current process token for read-only SID inspection.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return None;
    }
    let mut needed: u32 = 0;
    // SAFETY: First call queries required buffer size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    if (needed as usize) < std::mem::size_of::<TOKEN_USER>() {
        let _ = unsafe { CloseHandle(token) };
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` holds `needed` bytes for `TokenUser`.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .is_ok();
    let _ = unsafe { CloseHandle(token) };
    if !ok {
        return None;
    }
    // SAFETY: Use unaligned read because `Vec<u8>` has 1-byte alignment.
    let user = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>()) };
    let mut sid_ptr = PWSTR::null();
    // SAFETY: `user.User.Sid` points inside `buf`, which stays live through conversion.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_ptr) }.is_err() || sid_ptr.is_null()
    {
        return None;
    }
    // SAFETY: `ConvertSidToStringSidW` returns a NUL-terminated UTF-16 LocalAlloc string.
    let sid_str = unsafe { sid_ptr.to_string().ok() };
    unsafe {
        let _ = LocalFree(HLOCAL(sid_ptr.0.cast()));
    }
    sid_str
}

#[cfg(windows)]
fn build_pipe_sddl(user_sid: Option<&str>) -> String {
    // Allow write-only access for both the process user SID and Interactive Users (IU)
    // at Medium integrity so Explorer double-clicks (Medium IL) can forward import
    // paths to an elevated (High IL) instance, even when UAC elevated as another admin.
    match user_sid {
        Some(sid) if !sid.is_empty() => {
            format!(
                "D:(A;;GA;;;OW)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GW;;;{sid})(A;;GW;;;IU)S:(ML;;NW;;;ME)"
            )
        }
        _ => "D:(A;;GA;;;OW)(A;;GA;;;SY)(A;;GA;;;BA)(A;;GW;;;IU)S:(ML;;NW;;;ME)".to_owned(),
    }
}

/// Allows drag-and-drop messages from Medium-integrity Explorer into an elevated (High-IL)
/// GUI process by adding them to the process UIPI message filter.
#[cfg(windows)]
pub fn allow_elevated_drag_drop() {
    use windows::Win32::UI::WindowsAndMessaging::{
        ChangeWindowMessageFilter, MSGFLT_ADD, WM_COPYDATA, WM_DROPFILES,
    };

    const WM_COPYGLOBALDATA: u32 = 0x0049;
    // SAFETY: Adding these messages to the current process UIPI filter only unblocks
    // incoming file-drop / copy-data payloads from Explorer when running elevated.
    for msg in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
        let _ = unsafe { ChangeWindowMessageFilter(msg, MSGFLT_ADD) };
    }
}

#[cfg(not(windows))]
pub fn allow_elevated_drag_drop() {}

#[cfg(windows)]
impl ImportPipeServer {
    pub fn start() -> Self {
        use std::sync::mpsc;
        use std::thread;
        use windows::core::HSTRING;
        use windows::Win32::Foundation::{
            CloseHandle, LocalFree, ERROR_MORE_DATA, ERROR_PIPE_CONNECTED, HLOCAL,
        };
        use windows::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };
        use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
        use windows::Win32::Storage::FileSystem::{
            ReadFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND,
        };
        use windows::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_MESSAGE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PIPE_WAIT,
        };

        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(0);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("ffcpack-ipc".to_owned())
            .spawn(move || {
                let pipe_name = HSTRING::from(IMPORT_PIPE_NAME);
                let sddl = HSTRING::from(build_pipe_sddl(current_user_sid_string().as_deref()));
                // Grant only write access to the current user at Medium integrity so
                // Explorer (Medium) can forward paths to an elevated (High) instance
                // without granting ALL/CREATE_PIPE_INSTANCE to Authenticated Users.
                let mut sd = PSECURITY_DESCRIPTOR::default();
                let has_sd = unsafe {
                    ConvertStringSecurityDescriptorToSecurityDescriptorW(
                        &sddl,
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

                // SAFETY: Create a single exclusive local message-mode inbound named pipe.
                let pipe = unsafe {
                    CreateNamedPipeW(
                        &pipe_name,
                        PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
                        PIPE_TYPE_MESSAGE
                            | PIPE_READMODE_MESSAGE
                            | PIPE_WAIT
                            | PIPE_REJECT_REMOTE_CLIENTS,
                        1,
                        0,
                        MAX_IMPORT_PATH_BYTES as u32,
                        0,
                        sa_ptr,
                    )
                };
                if has_sd && !sd.0.is_null() {
                    // SAFETY: Security descriptor allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
                    unsafe {
                        let _ = LocalFree(HLOCAL(sd.0));
                    }
                }
                if pipe.is_invalid() {
                    let _ = ready_tx.send(());
                    tracing::warn!(
                        err = %std::io::Error::last_os_error(),
                        "failed to create exclusive import named pipe"
                    );
                    return;
                }
                let _ = ready_tx.send(());

                while !stop_flag.load(Ordering::Acquire) {
                    // SAFETY: `pipe` is a valid single-instance named pipe handle.
                    let connected = match unsafe { ConnectNamedPipe(pipe, None) } {
                        Ok(()) => true,
                        Err(err) => err.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                    };
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    if !connected {
                        thread::sleep(std::time::Duration::from_millis(50));
                        continue;
                    }

                    let mut payload = Vec::new();
                    let mut chunk = vec![0u8; 2048];
                    let mut oversized = false;
                    let mut read_ok = true;
                    loop {
                        let mut read_bytes: u32 = 0;
                        // SAFETY: `chunk` is valid for writes up to `chunk.len()` bytes.
                        match unsafe {
                            ReadFile(pipe, Some(&mut chunk), Some(&mut read_bytes), None)
                        } {
                            Ok(()) => {
                                if payload.len().saturating_add(read_bytes as usize)
                                    > MAX_IMPORT_PATH_BYTES
                                {
                                    oversized = true;
                                } else {
                                    payload.extend_from_slice(&chunk[..read_bytes as usize]);
                                }
                                break;
                            }
                            Err(err) if err.code() == ERROR_MORE_DATA.to_hresult() => {
                                if payload.len().saturating_add(read_bytes as usize)
                                    > MAX_IMPORT_PATH_BYTES
                                {
                                    oversized = true;
                                    break;
                                }
                                payload.extend_from_slice(&chunk[..read_bytes as usize]);
                            }
                            Err(_) => {
                                read_ok = false;
                                break;
                            }
                        }
                    }

                    // SAFETY: Disconnect immediately before dispatching so next client can queue.
                    let _ = unsafe { DisconnectNamedPipe(pipe) };

                    if read_ok && !oversized && !payload.is_empty() {
                        let raw = String::from_utf8_lossy(&payload).trim().to_owned();
                        if !raw.is_empty() && tx.send(PathBuf::from(raw)).is_err() {
                            break;
                        }
                    } else if oversized {
                        tracing::warn!("rejected oversized import IPC payload");
                    }
                }

                // SAFETY: We exclusively own `pipe`.
                let _ = unsafe { CloseHandle(pipe) };
            })
            .ok();
        if worker.is_some() {
            let _ = ready_rx.recv();
        }
        Self { rx, stop, worker }
    }
}

#[cfg(all(test, windows))]
#[path = "tests/ipc.rs"]
mod tests;

#[cfg(not(windows))]
impl ImportPipeServer {
    pub fn start() -> Self {
        let (_tx, rx) = std::sync::mpsc::channel();
        Self {
            rx,
            stop: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }
}

/// Sends a `.ffcpack` / `.ffmpack` file path to the running primary instance over the named pipe.
#[cfg(windows)]
pub fn send_import_path(path: &Path) -> Result<(), PlatformError> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_BUSY, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_NONE, OPEN_EXISTING,
    };
    use windows::Win32::System::Pipes::WaitNamedPipeW;

    let payload = path.to_string_lossy();
    let bytes = payload.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_IMPORT_PATH_BYTES {
        return Err(PlatformError::Win32(
            "import path payload size is invalid".to_owned(),
        ));
    }

    let pipe_name = HSTRING::from(IMPORT_PIPE_NAME);
    let mut handle = None;
    for attempt in 0..3 {
        // SAFETY: Opens an existing named pipe for write-only delivery of the UTF-8 path.
        match unsafe {
            CreateFileW(
                &pipe_name,
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        } {
            Ok(h) => {
                handle = Some(h);
                break;
            }
            Err(err) if err.code() == ERROR_PIPE_BUSY.to_hresult() && attempt < 2 => {
                // SAFETY: Waits briefly for the single pipe instance to drain the previous client.
                let _ = unsafe { WaitNamedPipeW(&pipe_name, 2000) };
            }
            Err(err) => {
                return Err(PlatformError::Win32(format!(
                    "CreateFileW(pipe) failed: {err}"
                )));
            }
        }
    }
    let Some(handle) = handle else {
        return Err(PlatformError::Win32(
            "CreateFileW(pipe) timed out waiting for busy pipe".to_owned(),
        ));
    };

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

/// Asks the already-running primary instance to open or focus its settings window.
pub fn send_open_settings() -> Result<(), PlatformError> {
    send_import_path(Path::new(OPEN_SETTINGS_COMMAND))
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
