use std::fs;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use std::time::SystemTime;

use anyhow::Result;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use cursor_core::Config;

const EMBEDDED_DEFAULT_CONFIG: &str = include_str!("../../../assets/default-config.json");

pub fn default_config_path() -> PathBuf {
    cursor_platform::AppPaths::discover().config_file()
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

#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
pub fn load_or_default(path: impl AsRef<Path>) -> Result<Config> {
    let p = path.as_ref();
    if !p.exists() {
        tracing::warn!(config = %p.display(), "configuration file not found; using embedded defaults");
        let mut cfg: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)?;
        cfg.migrate_legacy_defaults();
        return Ok(cfg);
    }
    match cursor_platform::load_config(p) {
        Ok(config) => Ok(config),
        Err(err) => {
            tracing::warn!(?err, config = %p.display(), "failed to load configuration; using embedded defaults");
            let mut cfg: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG)?;
            cfg.migrate_legacy_defaults();
            Ok(cfg)
        }
    }
}

#[cfg(any(target_os = "macos", test))]
pub fn save_config(path: impl AsRef<Path>, config: &Config) -> Result<()> {
    cursor_platform::save_config_atomic(path.as_ref(), config)?;
    Ok(())
}

#[cfg(windows)]
pub fn update_config<F>(path: impl AsRef<Path>, mutate: F) -> Result<Config>
where
    F: FnOnce(Option<Config>) -> Config,
{
    Ok(cursor_platform::update_config_atomic(
        path.as_ref(),
        mutate,
    )?)
}

/// Lightweight mtime-based config hot-reload watcher (zero extra dependencies).
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
pub struct ConfigWatcher {
    path: PathBuf,
    last_modified: Option<SystemTime>,
}

#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
impl ConfigWatcher {
    pub fn new(path: PathBuf) -> Self {
        let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        Self {
            path,
            last_modified,
        }
    }

    #[cfg(any(windows, test))]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns `Some(Config)` only when the file's modification time advances.
    pub fn poll_reload(&mut self) -> Option<Config> {
        let modified = fs::metadata(&self.path).and_then(|m| m.modified()).ok()?;
        if Some(modified) == self.last_modified {
            return None;
        }
        let cfg = cursor_platform::load_config(&self.path).ok()?;
        self.last_modified = Some(modified);
        Some(cfg)
    }
}

#[cfg(test)]
#[path = "tests/settings.rs"]
mod tests;
