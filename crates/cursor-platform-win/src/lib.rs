//! Isolated Win32 / COM boundary.
//! All `unsafe` FFI calls for input sampling, system cursor replacement,
//! DPI queries, overlay window management, and shell detection live here.

pub mod autostart;
pub mod cursor_mappings;
pub mod dpi;
pub mod elevation;
pub mod file_assoc;
pub mod fingerprint;
pub mod fingerprint_store;
pub mod http;
pub mod ipc;
pub mod overlay_win;
pub mod process_watch;
pub mod refresh;
pub mod remote;
#[cfg(windows)]
pub mod services;
#[cfg(windows)]
pub mod signals;
pub mod shell_guard;
pub mod single_instance;
pub mod system_cursor;
pub mod timer;
pub mod tracker;
#[cfg(windows)]
mod wheel_hook;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("Platform operation is only implemented on Windows")]
    UnsupportedPlatform,
    #[error("Another instance is already running")]
    AlreadyRunning,
    #[error("Backup I/O failed: {0}")]
    BackupIo(#[from] std::io::Error),
    #[error("Backup JSON error: {0}")]
    BackupJson(#[from] serde_json::Error),
    #[error("Win32 error: {0}")]
    Win32(String),
}
