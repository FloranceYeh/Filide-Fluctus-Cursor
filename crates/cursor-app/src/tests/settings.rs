use super::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn temp_test_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "filide-cursor-app-settings-test-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn default_config_path_ends_with_expected_suffix() {
    let path = default_config_path();
    assert!(path.ends_with(Path::new("FilideFluctusCursor").join("default-config.json")));
}

#[test]
fn load_or_default_returns_defaults_for_missing_file() {
    let dir = temp_test_dir("missing");
    let cfg = load_or_default(dir.join("nonexistent.json")).expect("fallback to default");
    let expected: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG).expect("embedded config");
    assert_eq!(cfg.max_fps, expected.max_fps);
    assert_eq!(cfg.theme, expected.theme);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn load_or_default_falls_back_on_invalid_json() {
    let dir = temp_test_dir("invalid");
    let path = dir.join("config.json");
    fs::write(&path, "{ not valid json").expect("write invalid json");

    let cfg = load_or_default(&path).expect("fallback on invalid json");
    let expected: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG).expect("embedded config");
    assert_eq!(cfg.max_fps, expected.max_fps);
    assert_eq!(cfg.theme, expected.theme);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_config_creates_parent_dirs_and_round_trips() {
    let dir = temp_test_dir("roundtrip");
    let path = dir.join("nested").join("dir").join("config.json");

    let mut cfg: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG).expect("embedded config");
    cfg.max_fps = 144;
    save_config(&path, &cfg).expect("save config");

    let loaded = load_or_default(&path).expect("load saved config");
    assert_eq!(loaded.max_fps, 144);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_watcher_detects_updates_and_ignores_invalid_json() {
    let dir = temp_test_dir("watcher");
    let path = dir.join("config.json");

    let mut cfg: Config = serde_json::from_str(EMBEDDED_DEFAULT_CONFIG).expect("embedded config");
    cfg.max_fps = 60;
    save_config(&path, &cfg).expect("save initial config");

    let mut watcher = ConfigWatcher::new(path.clone());
    assert_eq!(watcher.path(), path.as_path());
    assert!(watcher.poll_reload().is_none());

    // Advance file mtime reliably without long sleeps on coarse filesystems.
    std::thread::sleep(Duration::from_millis(20));
    cfg.max_fps = 120;
    save_config(&path, &cfg).expect("save updated config");
    // Some filesystems have 1s mtime granularity; touch via mtime loop only if unchanged.
    if let Ok(meta) = fs::metadata(&path) {
        if let Ok(mtime) = meta.modified() {
            if Some(mtime) == watcher.last_modified {
                let _ = fs::File::options()
                    .write(true)
                    .open(&path)
                    .and_then(|f| f.set_modified(mtime + Duration::from_secs(2)));
            }
        }
    }

    let reloaded = watcher.poll_reload().expect("detect updated config");
    assert_eq!(reloaded.max_fps, 120);
    assert!(watcher.poll_reload().is_none());

    // Writing invalid JSON should return None without panicking.
    let prev_mtime = watcher.last_modified;
    fs::write(&path, "broken json").expect("write broken json");
    if let Some(prev) = prev_mtime {
        let _ = fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(prev + Duration::from_secs(4)));
    }
    assert!(watcher.poll_reload().is_none());
    assert_eq!(watcher.last_modified, prev_mtime);

    let _ = fs::remove_dir_all(&dir);
}
