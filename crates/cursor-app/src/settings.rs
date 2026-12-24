use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use cursor_core::Config;

pub fn load_or_default(path: impl AsRef<Path>) -> Result<Config> {
    let p = path.as_ref();
    if !p.exists() {
        return Ok(Config::default());
    }
    let raw = fs::read_to_string(p)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_config(path: impl AsRef<Path>, config: &Config) -> Result<()> {
    let p = path.as_ref();
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(config)?;
    fs::write(p, json)?;
    Ok(())
}

/// Lightweight mtime-based config hot-reload watcher (zero extra dependencies).
pub struct ConfigWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
}

impl ConfigWatcher {
    pub fn new(path: PathBuf) -> Self {
        let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self {
            path,
            last_modified,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns `Some(Config)` only when the file's modification time advances.
    pub fn poll_reload(&mut self) -> Option<Config> {
        let modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok()?;
        if Some(modified) == self.last_modified {
            return None;
        }
        let raw = fs::read_to_string(&self.path).ok()?;
        let cfg = serde_json::from_str::<Config>(&raw).ok()?;
        self.last_modified = Some(modified);
        Some(cfg)
    }
}
