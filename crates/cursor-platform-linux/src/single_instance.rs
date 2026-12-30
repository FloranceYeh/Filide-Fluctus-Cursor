//! Single-instance lock and lightweight Unix-socket IPC for the Linux settings GUI.

use std::path::{Path, PathBuf};

use crate::PlatformError;

pub const GUI_LOCK_FILE_NAME: &str = "filide-fluctus-cursor-gui.lock";
pub const GUI_SOCKET_FILE_NAME: &str = "filide-fluctus-cursor-gui.sock";
pub const TRAY_LOCK_FILE_NAME: &str = "fluctus-cursor-tray.lock";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuiIpcCommand {
    Focus,
    Import(PathBuf),
}

#[derive(Debug)]
pub enum GuiInstanceOutcome {
    Primary(GuiSingleInstance),
    ForwardedToExisting,
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct GuiSingleInstance {
    _lock_file: std::fs::File,
    sock_path: PathBuf,
    listener: std::os::unix::net::UnixListener,
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct GuiSingleInstance;

/// Returns the per-user runtime directory used for single-instance locks and sockets.
/// Matches `poc/linux-tray/tray.cpp`.
pub fn runtime_ipc_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
        {
            if dir.is_dir() {
                return dir;
            }
        }
        // SAFETY: `getuid` takes no arguments and cannot fail.
        let uid = unsafe { libc::getuid() };
        let fallback = std::env::temp_dir().join(format!("filide-fluctus-cursor-{uid}"));
        ensure_private_dir(&fallback);
        fallback
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::env::temp_dir().join("filide-fluctus-cursor")
    }
}

pub fn tray_lock_path() -> PathBuf {
    runtime_ipc_dir().join(TRAY_LOCK_FILE_NAME)
}

#[cfg(target_os = "linux")]
fn ensure_private_dir(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
}

#[cfg(target_os = "linux")]
fn open_lock_file(lock_path: &Path) -> Result<std::fs::File, PlatformError> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(parent) = lock_path.parent() {
        ensure_private_dir(parent);
    }
    std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(lock_path)
        .map_err(PlatformError::Io)
}

#[cfg(target_os = "linux")]
fn try_flock_exclusive(file: &std::fs::File) -> Result<bool, PlatformError> {
    use std::os::fd::AsRawFd;
    // SAFETY: `file` owns a live open descriptor for the duration of this call.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        return Ok(true);
    }
    let err = std::io::Error::last_os_error();
    if err.kind() == std::io::ErrorKind::WouldBlock {
        Ok(false)
    } else {
        Err(PlatformError::Io(err))
    }
}

#[cfg(target_os = "linux")]
fn build_ipc_payload(import: Option<&Path>) -> Vec<u8> {
    if let Some(path) = import {
        let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let text = resolved.to_string_lossy();
        if !text.is_empty() && !text.contains(['\0', '\r', '\n']) {
            return format!("IMPORT\t{text}\n").into_bytes();
        }
    }
    b"FOCUS\n".to_vec()
}

#[cfg(target_os = "linux")]
fn try_send_ipc_command(sock_path: &Path, payload: &[u8]) -> bool {
    use std::io::Write;
    use std::os::unix::net::UnixStream;
    use std::time::{Duration, Instant};

    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        if let Ok(mut stream) = UnixStream::connect(sock_path) {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
            let wrote = stream.write_all(payload).is_ok() && stream.flush().is_ok();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            return wrote;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "linux")]
fn bind_ipc_listener(sock_path: &Path) -> Result<std::os::unix::net::UnixListener, PlatformError> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    let _ = std::fs::remove_file(sock_path);
    let listener = UnixListener::bind(sock_path)?;
    let _ = std::fs::set_permissions(sock_path, std::fs::Permissions::from_mode(0o600));
    listener.set_nonblocking(true)?;
    Ok(listener)
}

#[cfg(target_os = "linux")]
fn parse_ipc_line(raw: &str) -> GuiIpcCommand {
    let first_line = raw.lines().next().unwrap_or_default().trim();
    if let Some(path) = first_line.strip_prefix("IMPORT\t") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            return GuiIpcCommand::Import(PathBuf::from(trimmed));
        }
    }
    GuiIpcCommand::Focus
}

#[cfg(target_os = "linux")]
impl GuiSingleInstance {
    pub fn acquire_default(import: Option<&Path>) -> Result<GuiInstanceOutcome, PlatformError> {
        Self::acquire_in_dir(&runtime_ipc_dir(), import)
    }

    pub fn acquire_in_dir(
        dir: &Path,
        import: Option<&Path>,
    ) -> Result<GuiInstanceOutcome, PlatformError> {
        ensure_private_dir(dir);
        let lock_path = dir.join(GUI_LOCK_FILE_NAME);
        let sock_path = dir.join(GUI_SOCKET_FILE_NAME);
        let lock_file = open_lock_file(&lock_path)?;

        if try_flock_exclusive(&lock_file)? {
            let listener = bind_ipc_listener(&sock_path)?;
            return Ok(GuiInstanceOutcome::Primary(Self {
                _lock_file: lock_file,
                sock_path,
                listener,
            }));
        }

        let payload = build_ipc_payload(import);
        if try_send_ipc_command(&sock_path, &payload) {
            return Ok(GuiInstanceOutcome::ForwardedToExisting);
        }

        // The previous owner may have exited while we were attempting to connect.
        if try_flock_exclusive(&lock_file)? {
            let listener = bind_ipc_listener(&sock_path)?;
            return Ok(GuiInstanceOutcome::Primary(Self {
                _lock_file: lock_file,
                sock_path,
                listener,
            }));
        }

        // Another instance still holds the lock; avoid opening a duplicate window.
        Ok(GuiInstanceOutcome::ForwardedToExisting)
    }

    pub fn poll_command(&self) -> Option<GuiIpcCommand> {
        use std::io::Read;
        use std::time::Duration;

        let (stream, _) = self.listener.accept().ok()?;
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
        let mut buf = Vec::new();
        let _ = stream.take(4096).read_to_end(&mut buf);
        let text = String::from_utf8_lossy(&buf);
        Some(parse_ipc_line(&text))
    }
}

#[cfg(target_os = "linux")]
impl Drop for GuiSingleInstance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.sock_path);
    }
}

#[cfg(not(target_os = "linux"))]
impl GuiSingleInstance {
    pub fn acquire_default(_import: Option<&Path>) -> Result<GuiInstanceOutcome, PlatformError> {
        Ok(GuiInstanceOutcome::Primary(Self))
    }

    pub fn acquire_in_dir(
        _dir: &Path,
        _import: Option<&Path>,
    ) -> Result<GuiInstanceOutcome, PlatformError> {
        Ok(GuiInstanceOutcome::Primary(Self))
    }

    pub fn poll_command(&self) -> Option<GuiIpcCommand> {
        None
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_ipc_dir(label: &str) -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ffc-single-instance-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn second_instance_forwards_focus_and_import_and_drop_releases_lock() -> Result<(), String> {
        let dir = temp_ipc_dir("ipc");
        let pack_file = dir.join("sample.ffcpack");
        ensure_private_dir(&dir);
        std::fs::write(&pack_file, b"{}").map_err(|e| e.to_string())?;
        let canonical_pack = std::fs::canonicalize(&pack_file).map_err(|e| e.to_string())?;

        let primary =
            match GuiSingleInstance::acquire_in_dir(&dir, None).map_err(|e| e.to_string())? {
                GuiInstanceOutcome::Primary(instance) => instance,
                GuiInstanceOutcome::ForwardedToExisting => {
                    return Err("expected first acquire to become primary".to_owned());
                }
            };
        assert!(primary.poll_command().is_none());

        match GuiSingleInstance::acquire_in_dir(&dir, None).map_err(|e| e.to_string())? {
            GuiInstanceOutcome::ForwardedToExisting => {}
            GuiInstanceOutcome::Primary(_) => {
                return Err("expected second acquire to forward focus".to_owned());
            }
        }
        assert_eq!(primary.poll_command(), Some(GuiIpcCommand::Focus));

        match GuiSingleInstance::acquire_in_dir(&dir, Some(&pack_file))
            .map_err(|e| e.to_string())?
        {
            GuiInstanceOutcome::ForwardedToExisting => {}
            GuiInstanceOutcome::Primary(_) => {
                return Err("expected import acquire to forward to primary".to_owned());
            }
        }
        assert_eq!(
            primary.poll_command(),
            Some(GuiIpcCommand::Import(canonical_pack))
        );

        let sock_path = dir.join(GUI_SOCKET_FILE_NAME);
        assert!(sock_path.exists());
        drop(primary);
        assert!(!sock_path.exists());

        let next = GuiSingleInstance::acquire_in_dir(&dir, None).map_err(|e| e.to_string())?;
        assert!(matches!(next, GuiInstanceOutcome::Primary(_)));
        drop(next);

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn parses_ipc_lines_safely() {
        assert_eq!(parse_ipc_line("FOCUS\n"), GuiIpcCommand::Focus);
        assert_eq!(parse_ipc_line(""), GuiIpcCommand::Focus);
        assert_eq!(parse_ipc_line("IMPORT\t  \n"), GuiIpcCommand::Focus);
        assert_eq!(
            parse_ipc_line("IMPORT\t/tmp/test.ffcpack\n"),
            GuiIpcCommand::Import(PathBuf::from("/tmp/test.ffcpack"))
        );
    }
}
