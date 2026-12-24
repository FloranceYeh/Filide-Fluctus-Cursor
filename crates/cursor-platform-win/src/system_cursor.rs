use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::PlatformError;

/// Persisted snapshot of the user's original Windows cursor scheme for crash recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorSchemeBackup {
    pub session_id: String,
    pub saved_at_unix: u64,
    pub registry_entries: Vec<(String, Option<String>)>,
}

impl CursorSchemeBackup {
    pub fn write_to(&self, path: impl AsRef<Path>) -> Result<(), PlatformError> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn read_from(path: impl AsRef<Path>) -> Result<Self, PlatformError> {
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }
}

/// RAII handle that restores original OS cursors on normal drop.
#[derive(Debug)]
pub struct SystemCursorLease {
    backup_path: PathBuf,
    active: bool,
}

impl SystemCursorLease {
    pub fn new(backup_path: PathBuf) -> Self {
        Self {
            backup_path,
            active: false,
        }
    }

    /// TODO(win32): Call `SetSystemCursor` after writing `CursorSchemeBackup` and starting `cursor-guard`.
    pub fn hide_native(&mut self) -> Result<(), PlatformError> {
        self.active = true;
        Ok(())
    }

    /// TODO(win32): Restore original scheme from backup and remove backup file.
    pub fn restore(&mut self) -> Result<(), PlatformError> {
        if self.active {
            tracing::info!(backup = %self.backup_path.display(), "restoring system cursor scheme");
            self.active = false;
        }
        Ok(())
    }
}

impl Drop for SystemCursorLease {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}
