use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostOs {
    Windows,
    MacOs,
    Unix,
}

impl HostOs {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Unix
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        Self::resolve(
            HostOs::current(),
            |key| std::env::var_os(key),
            std::env::temp_dir(),
        )
    }

    /// Injectable environment avoids process-global mutations in tests.
    pub fn resolve(os: HostOs, env: impl Fn(&str) -> Option<OsString>, fallback: PathBuf) -> Self {
        let absolute = |key: &str| env(key).map(PathBuf::from).filter(|p| p.is_absolute());
        let fallback = fallback.join("FilideFluctusCursor");
        let home = absolute("HOME");
        match os {
            HostOs::Windows => {
                let base = absolute("LOCALAPPDATA")
                    .map(|p| p.join("FilideFluctusCursor"))
                    .unwrap_or(fallback);
                Self {
                    cache_dir: base.join("cache"),
                    log_dir: base.clone(),
                    config_dir: base,
                }
            }
            HostOs::MacOs => {
                let config = home
                    .as_ref()
                    .map(|p| p.join("Library/Application Support/FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.clone());
                let cache = home
                    .as_ref()
                    .map(|p| p.join("Library/Caches/FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.join("cache"));
                let logs = home
                    .map(|p| p.join("Library/Logs/FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.clone());
                Self {
                    config_dir: config,
                    cache_dir: cache,
                    log_dir: logs,
                }
            }
            HostOs::Unix => {
                let config = absolute("XDG_CONFIG_HOME")
                    .or_else(|| home.as_ref().map(|p| p.join(".config")))
                    .map(|p| p.join("FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.clone());
                let cache = absolute("XDG_CACHE_HOME")
                    .or_else(|| home.as_ref().map(|p| p.join(".cache")))
                    .map(|p| p.join("FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.join("cache"));
                let logs = absolute("XDG_STATE_HOME")
                    .or_else(|| home.map(|p| p.join(".local/state")))
                    .map(|p| p.join("FilideFluctusCursor"))
                    .unwrap_or_else(|| fallback.clone());
                Self {
                    config_dir: config,
                    cache_dir: cache,
                    log_dir: logs,
                }
            }
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("default-config.json")
    }
    pub fn log_file(&self) -> PathBuf {
        self.log_dir.join("app.log")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_paths_preserve_windows_layout_and_use_native_directories() {
        let root = std::env::temp_dir().join("paths-test");
        let env = |_: &str| Some(root.clone().into_os_string());
        let win = AppPaths::resolve(HostOs::Windows, env, root.clone());
        assert_eq!(
            win.config_file(),
            root.join("FilideFluctusCursor/default-config.json")
        );
        assert_eq!(win.cache_dir, root.join("FilideFluctusCursor/cache"));
        let mac = AppPaths::resolve(HostOs::MacOs, env, root.clone());
        assert_eq!(
            mac.config_file(),
            root.join("Library/Application Support/FilideFluctusCursor/default-config.json")
        );
        assert_eq!(
            mac.cache_dir,
            root.join("Library/Caches/FilideFluctusCursor")
        );
        let unix = AppPaths::resolve(HostOs::Unix, env, root.clone());
        assert_eq!(unix.config_dir, root.join("FilideFluctusCursor"));
    }
    #[test]
    fn xdg_directories_are_independent_and_relative_values_fall_back_to_home() {
        let root = std::env::temp_dir().join("xdg-path-test");
        let home = root.join("home");
        let cache = root.join("cache-root");
        let paths = AppPaths::resolve(
            HostOs::Unix,
            |key| match key {
                "HOME" => Some(home.clone().into_os_string()),
                "XDG_CONFIG_HOME" => Some("relative-config".into()),
                "XDG_CACHE_HOME" => Some(cache.clone().into_os_string()),
                _ => None,
            },
            root.clone(),
        );
        assert_eq!(paths.config_dir, home.join(".config/FilideFluctusCursor"));
        assert_eq!(paths.cache_dir, cache.join("FilideFluctusCursor"));
        assert_eq!(paths.log_dir, home.join(".local/state/FilideFluctusCursor"));
    }
    #[test]
    fn missing_or_relative_environment_uses_stable_fallback() {
        let root = std::env::temp_dir();
        for os in [HostOs::Windows, HostOs::MacOs, HostOs::Unix] {
            let absent = AppPaths::resolve(os, |_| None, root.clone());
            let relative = AppPaths::resolve(os, |_| Some("relative".into()), root.clone());
            assert_eq!(absent, relative);
            assert_eq!(
                absent.config_file(),
                root.join("FilideFluctusCursor/default-config.json")
            );
        }
    }
}
