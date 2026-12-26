use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;
use cursor_core::Config;

const EMBEDDED_DEFAULT_CONFIG: &str = include_str!("../../../assets/default-config.json");

pub fn default_config_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("FilideFluctusCursor").join("default-config.json")
}

pub fn ensure_default_config() -> Result<PathBuf> {
    let path = default_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if !path.exists() {
        fs::write(&path, EMBEDDED_DEFAULT_CONFIG)?;
        tracing::info!(config = %path.display(), "created default configuration");
    }
    Ok(path)
}

pub fn load_or_default(path: impl AsRef<Path>) -> Result<Config> {
    let p = path.as_ref();
    if !p.exists() {
        tracing::warn!(config = %p.display(), "configuration file not found; using embedded defaults");
        return Ok(serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)?);
    }
    let raw = match fs::read_to_string(p) {
        Ok(raw) => raw,
        Err(err) => {
            tracing::warn!(?err, config = %p.display(), "failed to read configuration; using embedded defaults");
            return Ok(serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)?);
        }
    };
    match serde_json::from_str(&raw) {
        Ok(config) => Ok(config),
        Err(err) => {
            tracing::warn!(?err, config = %p.display(), "invalid configuration; using embedded defaults");
            Ok(serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)?)
        }
    }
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

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
