//! Shared cross-process atomic configuration persistence with OS-managed exclusive locking
//! (Windows `share_mode(0)` / Unix `flock(2)`) and 3-way field merging so concurrent GUI and
//! Runtime saves never lose updates or overwrite valid disk configs on read errors.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use cursor_core::Config;

/// Maximum time to wait for a concurrent process/thread to finish saving `config.json`.
const LOCK_TIMEOUT: Duration = Duration::from_millis(250);
/// Poll interval while waiting on the sibling `.lock` file.
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(2);
/// Transient retries for reading/renaming when another reader briefly inspects `config.json`.
const TRANSIENT_IO_RETRIES: usize = 5;
const TRANSIENT_IO_BACKOFF: Duration = Duration::from_millis(5);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, thiserror::Error)]
pub enum ConfigStoreError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl ConfigStoreError {
    /// Returns `true` only when the config file was confirmed absent (`ErrorKind::NotFound`).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Io(err) if err.kind() == io::ErrorKind::NotFound)
    }

    /// Returns `true` when the error is a transient lock contention or file sharing conflict
    /// that can succeed on automatic retry without modifying the existing file.
    pub fn is_transient_contention(&self) -> bool {
        match self {
            Self::Io(err) => {
                matches!(
                    err.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) || {
                    #[cfg(windows)]
                    {
                        matches!(err.raw_os_error(), Some(32 | 33))
                    }
                    #[cfg(not(windows))]
                    {
                        false
                    }
                }
            }
            Self::Json(_) => false,
        }
    }
}

/// Metadata and content fingerprint for a persisted config snapshot.
///
/// Including a 64-bit content hash alongside `(modified, len)` ensures rapid same-length
/// concurrent writes within the same filesystem timestamp tick are still reliably distinguished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigFileSignature {
    modified: SystemTime,
    len: u64,
    content_hash: u64,
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn signature_from_meta_and_bytes(meta: &fs::Metadata, bytes: &[u8]) -> Option<ConfigFileSignature> {
    let modified = meta.modified().ok()?;
    Some(ConfigFileSignature {
        modified,
        len: bytes.len() as u64,
        content_hash: fnv1a_64(bytes),
    })
}

pub fn config_file_signature(path: &Path) -> Option<ConfigFileSignature> {
    use std::io::Read;

    let mut file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let mut bytes = Vec::with_capacity(meta.len().min(1024 * 1024) as usize);
    file.read_to_end(&mut bytes).ok()?;
    signature_from_meta_and_bytes(&meta, &bytes)
}

/// Loads and parses a config file, applying one-time legacy field migration so legacy fields
/// become explicit and independent on subsequent edits.
pub fn load_config(path: &Path) -> Result<Config, ConfigStoreError> {
    let raw = fs::read_to_string(path)?;
    let mut cfg: Config = serde_json::from_str(&raw)?;
    cfg.migrate_legacy_defaults();
    Ok(cfg)
}

fn load_config_with_signature_unlocked(
    path: &Path,
) -> Result<(Config, Option<ConfigFileSignature>), ConfigStoreError> {
    use std::io::Read;

    let mut file = fs::File::open(path)?;
    let meta = file.metadata().ok();
    let mut raw = String::new();
    file.read_to_string(&mut raw)?;
    let mut cfg: Config = serde_json::from_str(&raw)?;
    cfg.migrate_legacy_defaults();
    let sig = meta
        .as_ref()
        .and_then(|m| signature_from_meta_and_bytes(m, raw.as_bytes()));
    Ok((cfg, sig))
}

/// Loads and migrates `path` while holding the cross-process lock (waiting up to
/// `lock_timeout`), returning the parsed `Config` together with the exact
/// [`ConfigFileSignature`] of that snapshot.
pub fn load_config_with_signature_timeout(
    path: &Path,
    lock_timeout: Duration,
) -> Result<(Config, Option<ConfigFileSignature>), ConfigStoreError> {
    fs::metadata(path)?;
    let _guard = ConfigLockGuard::acquire(path, lock_timeout)?;
    let mut attempt = 0usize;
    loop {
        match load_config_with_signature_unlocked(path) {
            Ok(result) => return Ok(result),
            Err(ConfigStoreError::Io(err))
                if is_transient_share_error(&err) && attempt + 1 < TRANSIENT_IO_RETRIES =>
            {
                attempt += 1;
                thread::sleep(TRANSIENT_IO_BACKOFF);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Loads and migrates `path` while holding the cross-process lock, returning the parsed
/// `Config` together with the exact [`ConfigFileSignature`] of that snapshot.
pub fn load_config_with_signature(
    path: &Path,
) -> Result<(Config, Option<ConfigFileSignature>), ConfigStoreError> {
    load_config_with_signature_timeout(path, LOCK_TIMEOUT)
}

/// 3-way merges top-level config fields so external edits (e.g. tray toggles or global
/// hotkeys) made while the settings GUI is open are preserved unless the GUI explicitly
/// edited the same field.
pub fn merge_external_config(base: &Config, local: &Config, external: &Config) -> Config {
    let (
        Ok(serde_json::Value::Object(base_map)),
        Ok(serde_json::Value::Object(mut local_map)),
        Ok(serde_json::Value::Object(ext_map)),
    ) = (
        serde_json::to_value(base),
        serde_json::to_value(local),
        serde_json::to_value(external),
    )
    else {
        return local.clone();
    };

    for (key, ext_val) in &ext_map {
        let base_val = base_map.get(key);
        let local_val = local_map.get(key);
        if local_val == base_val && Some(ext_val) != base_val {
            local_map.insert(key.clone(), ext_val.clone());
        }
    }
    for (key, base_val) in &base_map {
        if !ext_map.contains_key(key) && local_map.get(key) == Some(base_val) {
            local_map.remove(key);
        }
    }

    let mut merged = serde_json::from_value::<Config>(serde_json::Value::Object(local_map))
        .unwrap_or_else(|_| local.clone());
    merged.migrate_legacy_defaults();
    merged
}

/// Atomically writes `config` to `path` under the cross-process sibling lock.
pub fn save_config_atomic(path: &Path, config: &Config) -> Result<(), ConfigStoreError> {
    let _guard = ConfigLockGuard::acquire(path, LOCK_TIMEOUT)?;
    let _ = write_atomic_unlocked_with_signature(path, config)?;
    Ok(())
}

/// Executes a locked read-modify-write cycle on `path`, returning both the persisted `Config`
/// and the [`ConfigFileSignature`] captured **while still holding** the cross-process exclusive
/// lock (preventing TOCTOU signature skew when another process writes immediately after unlock).
pub fn update_config_atomic_with_signature<F>(
    path: &Path,
    mutate: F,
) -> Result<(Config, Option<ConfigFileSignature>), ConfigStoreError>
where
    F: FnOnce(Option<Config>) -> Config,
{
    let _guard = ConfigLockGuard::acquire(path, LOCK_TIMEOUT)?;
    let on_disk = load_config_for_update(path)?;
    let mut updated = mutate(on_disk);
    updated.migrate_legacy_defaults();
    let sig = write_atomic_unlocked_with_signature(path, &updated)?;
    Ok((updated, sig))
}

/// Executes a locked read-modify-write cycle on `path`:
/// 1. Acquires the cross-process sibling lock (`.lock`, bounded short timeout).
/// 2. Reads and migrates the latest on-disk `Config`:
///    - Returns `Ok(None)` ONLY when the file does not exist (`ErrorKind::NotFound`).
///    - Briefly retries transient sharing/permission errors; propagates all non-`NotFound`
///      I/O or JSON parse errors without overwriting the existing file.
/// 3. Calls `mutate(latest_on_disk)` to produce the updated `Config`.
/// 4. Atomically writes via sibling `.tmp` + rename and releases the lock.
pub fn update_config_atomic<F>(path: &Path, mutate: F) -> Result<Config, ConfigStoreError>
where
    F: FnOnce(Option<Config>) -> Config,
{
    let (updated, _sig) = update_config_atomic_with_signature(path, mutate)?;
    Ok(updated)
}

fn load_config_for_update(path: &Path) -> Result<Option<Config>, ConfigStoreError> {
    let mut attempt = 0usize;
    loop {
        match load_config(path) {
            Ok(cfg) => return Ok(Some(cfg)),
            Err(ConfigStoreError::Io(err)) if err.kind() == io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(ConfigStoreError::Io(err))
                if is_transient_share_error(&err) && attempt + 1 < TRANSIENT_IO_RETRIES =>
            {
                attempt += 1;
                thread::sleep(TRANSIENT_IO_BACKOFF);
            }
            Err(err) => return Err(err),
        }
    }
}

fn is_transient_share_error(err: &io::Error) -> bool {
    #[cfg(windows)]
    {
        // ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33).
        matches!(err.raw_os_error(), Some(32 | 33)) || err.kind() == io::ErrorKind::PermissionDenied
    }
    #[cfg(not(windows))]
    {
        err.kind() == io::ErrorKind::WouldBlock
    }
}

fn lock_path_for(path: &Path) -> PathBuf {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    parent.join(format!(".{file_name}.lock"))
}

#[cfg(windows)]
mod platform_lock {
    use super::*;
    use std::fs::File;
    use std::os::windows::fs::OpenOptionsExt;

    /// OS-managed exclusive lock handle on Windows.
    ///
    /// Holding `.lock` open with `share_mode(0)` guarantees kernel-enforced mutual exclusion
    /// across both threads and processes for the entire lifetime of the handle, regardless of
    /// hold duration, system sleep, or debugger pauses. If the holding process terminates or
    /// crashes, Windows closes the handle and releases the lock automatically. The 0-byte
    /// `.lock` file is intentionally left in place to avoid unlink races.
    #[derive(Debug)]
    pub struct ConfigLockGuard {
        _file: File,
    }

    impl ConfigLockGuard {
        pub(super) fn acquire(config_path: &Path, timeout: Duration) -> io::Result<Self> {
            let parent = config_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            fs::create_dir_all(parent)?;
            let lock_path = lock_path_for(config_path);
            let deadline = Instant::now() + timeout;

            loop {
                match OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .share_mode(0)
                    .open(&lock_path)
                {
                    Ok(file) => return Ok(Self { _file: file }),
                    Err(err) if matches!(err.raw_os_error(), Some(32 | 33)) => {
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                format!("timed out acquiring config lock {}", lock_path.display()),
                            ));
                        }
                        thread::sleep(LOCK_POLL_INTERVAL);
                    }
                    Err(err) => return Err(err),
                }
            }
        }
    }
}

#[cfg(unix)]
mod platform_lock {
    use super::*;
    use rustix::fs::{flock, FlockOperation};
    use rustix::io::Errno;
    use std::fs::File;

    /// OS-managed exclusive `flock(2)` handle on Unix (Linux and macOS).
    ///
    /// Each `OpenOptions::open` creates a distinct open file description, so `flock(LOCK_EX | LOCK_NB)`
    /// enforces kernel-level mutual exclusion across BOTH threads within the same process and
    /// separate processes, for the entire lifetime of the handle (regardless of hold duration,
    /// system sleep, or debugger pauses). When the handle is dropped or the process terminates,
    /// the kernel automatically releases the lock. The 0-byte `.lock` file is intentionally left
    /// in place to eliminate unlink/recreate inode races.
    #[derive(Debug)]
    pub struct ConfigLockGuard {
        _file: File,
    }

    impl ConfigLockGuard {
        pub(super) fn acquire(config_path: &Path, timeout: Duration) -> io::Result<Self> {
            let parent = config_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            fs::create_dir_all(parent)?;
            let lock_path = lock_path_for(config_path);
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock_path)?;
            let deadline = Instant::now() + timeout;

            loop {
                match flock(&file, FlockOperation::NonBlockingLockExclusive) {
                    Ok(()) => return Ok(Self { _file: file }),
                    Err(Errno::INTR) => {
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                format!("timed out acquiring config lock {}", lock_path.display()),
                            ));
                        }
                    }
                    Err(Errno::WOULDBLOCK) => {
                        if Instant::now() >= deadline {
                            return Err(io::Error::new(
                                io::ErrorKind::TimedOut,
                                format!("timed out acquiring config lock {}", lock_path.display()),
                            ));
                        }
                        thread::sleep(LOCK_POLL_INTERVAL);
                    }
                    Err(err) => return Err(io::Error::from_raw_os_error(err.raw_os_error())),
                }
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod platform_lock {
    use super::*;

    #[derive(Debug)]
    pub struct ConfigLockGuard;

    impl ConfigLockGuard {
        pub(super) fn acquire(_config_path: &Path, _timeout: Duration) -> io::Result<Self> {
            Ok(Self)
        }
    }
}

pub use platform_lock::ConfigLockGuard;

/// Acquires the OS-managed exclusive sibling lock for `path` with the given timeout.
///
/// Primarily useful for callers or cross-crate integration tests that need to coordinate
/// explicitly with `config_store`'s cross-process lock.
pub fn acquire_config_lock(path: &Path, timeout: Duration) -> io::Result<ConfigLockGuard> {
    ConfigLockGuard::acquire(path, timeout)
}

fn write_atomic_unlocked_with_signature(
    path: &Path,
    config: &Config,
) -> Result<Option<ConfigFileSignature>, ConfigStoreError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let json = serde_json::to_string_pretty(config)?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let tmp = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, &json)?;

    let mut last_err = None;
    for attempt in 0..TRANSIENT_IO_RETRIES {
        match fs::rename(&tmp, path) {
            Ok(()) => {
                // Capture signature while the caller still holds `ConfigLockGuard`.
                let sig = fs::metadata(path)
                    .ok()
                    .and_then(|meta| signature_from_meta_and_bytes(&meta, json.as_bytes()));
                return Ok(sig);
            }
            Err(err) if is_transient_share_error(&err) && attempt + 1 < TRANSIENT_IO_RETRIES => {
                last_err = Some(err);
                thread::sleep(TRANSIENT_IO_BACKOFF);
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                return Err(err.into());
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err
        .unwrap_or_else(|| io::Error::other("atomic rename failed"))
        .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cursor_core::RemoteControlCompat;
    use std::sync::{Arc, Barrier};

    fn unique_temp_path(label: &str) -> PathBuf {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!(
                "ffc-cfg-store-{label}-{}-{seq}",
                std::process::id()
            ))
            .join("default-config.json")
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn creates_missing_config_and_migrates_legacy_once() {
        let path = unique_temp_path("legacy-once");
        let parent = path.parent().expect("parent");
        fs::create_dir_all(parent).expect("mkdir");

        // Missing file -> `on_disk` is `None` and file is created cleanly.
        let created = update_config_atomic(&path, |disk| {
            assert!(disk.is_none());
            Config::default()
        })
        .expect("create missing config");
        assert_eq!(
            created.remote_control_compat,
            Some(RemoteControlCompat::AllowCapture)
        );

        // Overwrite with legacy JSON lacking `remote_control_compat`.
        fs::write(&path, r#"{"schema_version":2,"exclude_from_capture":true}"#)
            .expect("write legacy");
        let loaded = load_config(&path).expect("load legacy");
        assert_eq!(loaded.remote_control_compat, Some(RemoteControlCompat::Off));

        let saved = update_config_atomic(&path, |disk| {
            let mut cfg = disk.expect("on disk");
            cfg.exclude_from_capture = false;
            cfg
        })
        .expect("save toggle off");
        assert!(!saved.exclude_from_capture);
        assert_eq!(saved.remote_control_compat, Some(RemoteControlCompat::Off));

        let reloaded = load_config(&path).expect("reload");
        assert_eq!(
            reloaded.remote_control_compat,
            Some(RemoteControlCompat::Off)
        );
        let toggled_back = update_config_atomic(&path, |disk| {
            let mut cfg = disk.expect("on disk");
            cfg.exclude_from_capture = true;
            cfg
        })
        .expect("save toggle on");
        assert!(toggled_back.exclude_from_capture);
        assert_eq!(
            toggled_back.remote_control_compat,
            Some(RemoteControlCompat::Off)
        );

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn invalid_json_returns_error_and_preserves_original_file() {
        let path = unique_temp_path("invalid-json");
        let parent = path.parent().expect("parent");
        fs::create_dir_all(parent).expect("mkdir");
        let corrupted = "{ invalid json !!!";
        fs::write(&path, corrupted).expect("write invalid json");

        let res = update_config_atomic(&path, |_| Config::default());
        assert!(matches!(res, Err(ConfigStoreError::Json(_))));
        assert_eq!(fs::read_to_string(&path).expect("read back"), corrupted);

        let _ = fs::remove_dir_all(parent);
    }

    #[cfg(windows)]
    #[test]
    #[allow(clippy::expect_used)]
    fn unreadable_valid_config_is_not_overwritten_by_fallback() {
        use std::os::windows::fs::OpenOptionsExt;

        let path = unique_temp_path("share-conflict");
        let parent = path.parent().expect("parent");
        let initial = Config {
            max_fps: 144,
            exclude_from_capture: true,
            ..Config::default()
        };
        save_config_atomic(&path, &initial).expect("write initial");

        // Block other readers while keeping delete/rename allowed (`FILE_SHARE_DELETE = 4`).
        let blocker = OpenOptions::new()
            .read(true)
            .share_mode(4)
            .open(&path)
            .expect("open share-blocked handle");

        let err = update_config_atomic(&path, |disk| {
            let mut cfg = disk.unwrap_or_else(|| Config {
                max_fps: 60,
                exclude_from_capture: false,
                ..Config::default()
            });
            cfg.gui_window_size = Some([1100.0, 740.0]);
            cfg
        });
        assert!(matches!(err, Err(ConfigStoreError::Io(_))));

        drop(blocker);

        // Original valid config remains untouched, and saving succeeds once unlocked.
        let untouched = load_config(&path).expect("read untouched");
        assert_eq!(untouched.max_fps, 144);
        assert!(untouched.exclude_from_capture);
        assert_eq!(untouched.gui_window_size, None);

        let recovered = update_config_atomic(&path, |disk| {
            let mut cfg = disk.expect("present");
            cfg.gui_window_size = Some([1100.0, 740.0]);
            cfg
        })
        .expect("save succeeds after unlock");
        assert_eq!(recovered.max_fps, 144);
        assert!(recovered.exclude_from_capture);
        assert_eq!(recovered.gui_window_size, Some([1100.0, 740.0]));

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn active_lock_is_never_stolen_and_contender_times_out_within_budget() {
        let path = unique_temp_path("lock-timeout");
        let parent = path.parent().expect("parent");
        save_config_atomic(&path, &Config::default()).expect("write initial");

        let guard = ConfigLockGuard::acquire(&path, LOCK_TIMEOUT).expect("acquire holder lock");
        let started = Instant::now();
        let err = ConfigLockGuard::acquire(&path, Duration::from_millis(80));
        let elapsed = started.elapsed();

        assert!(matches!(err, Err(e) if e.kind() == io::ErrorKind::TimedOut));
        assert!(
            elapsed >= Duration::from_millis(60) && elapsed < Duration::from_millis(600),
            "timeout must stay bounded, got {elapsed:?}"
        );

        drop(guard);

        // Once the holder releases the lock, acquisition succeeds immediately.
        let _reacquired = ConfigLockGuard::acquire(&path, LOCK_TIMEOUT).expect("reacquire");
        drop(_reacquired);
        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn concurrent_gui_merge_and_runtime_toggle_preserve_both_updates() {
        let path = unique_temp_path("concurrent-rw");
        let parent = path.parent().expect("parent");
        let initial = Config {
            max_fps: 144,
            exclude_from_capture: false,
            ..Config::default()
        };
        save_config_atomic(&path, &initial).expect("write initial");

        let barrier = Arc::new(Barrier::new(2));
        let path_gui = path.clone();
        let path_rt = path.clone();
        let base = initial.clone();
        let mut local_gui = initial;
        local_gui.max_fps = 120;

        let b1 = Arc::clone(&barrier);
        let t_gui = thread::spawn(move || {
            update_config_atomic(&path_gui, |disk| {
                b1.wait();
                thread::sleep(Duration::from_millis(20));
                match disk {
                    Some(ext) => merge_external_config(&base, &local_gui, &ext),
                    None => local_gui,
                }
            })
        });

        let b2 = Arc::clone(&barrier);
        let t_rt = thread::spawn(move || {
            b2.wait();
            update_config_atomic(&path_rt, |disk| {
                let mut cfg = disk.expect("on disk");
                cfg.exclude_from_capture = true;
                cfg
            })
        });

        t_gui.join().expect("gui thread").expect("gui save");
        t_rt.join().expect("rt thread").expect("rt save");

        let final_cfg = load_config(&path).expect("final load");
        assert_eq!(final_cfg.max_fps, 120);
        assert!(final_cfg.exclude_from_capture);

        let base2 = final_cfg.clone();
        let mut local_gui2 = final_cfg;
        local_gui2.gui_window_size = Some([1180.0, 780.0]);
        let barrier2 = Arc::new(Barrier::new(2));
        let path_gui2 = path.clone();
        let path_rt2 = path.clone();

        let b3 = Arc::clone(&barrier2);
        let t_rt2 = thread::spawn(move || {
            update_config_atomic(&path_rt2, |disk| {
                b3.wait();
                thread::sleep(Duration::from_millis(20));
                let mut cfg = disk.expect("on disk");
                cfg.exclude_from_capture = false;
                cfg
            })
        });

        let b4 = Arc::clone(&barrier2);
        let t_gui2 = thread::spawn(move || {
            b4.wait();
            update_config_atomic(&path_gui2, |disk| match disk {
                Some(ext) => merge_external_config(&base2, &local_gui2, &ext),
                None => local_gui2,
            })
        });

        t_rt2.join().expect("rt2 thread").expect("rt2 save");
        t_gui2.join().expect("gui2 thread").expect("gui2 save");

        let final_cfg2 = load_config(&path).expect("final load 2");
        assert_eq!(final_cfg2.max_fps, 120);
        assert!(!final_cfg2.exclude_from_capture);
        assert_eq!(final_cfg2.gui_window_size, Some([1180.0, 780.0]));

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn high_contention_threads_preserve_strict_mutual_exclusion_and_zero_lost_updates() {
        use std::sync::atomic::AtomicUsize;

        let path = unique_temp_path("high-contention");
        let parent = path.parent().expect("parent");
        save_config_atomic(&path, &Config::default()).expect("write initial");

        let threads = 8usize;
        let iterations = 60usize;
        let in_critical = Arc::new(AtomicUsize::new(0));
        let overlaps = Arc::new(AtomicUsize::new(0));
        let successes = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(Barrier::new(threads));

        let mut handles = Vec::with_capacity(threads);
        for _ in 0..threads {
            let path = path.clone();
            let in_critical = Arc::clone(&in_critical);
            let overlaps = Arc::clone(&overlaps);
            let successes = Arc::clone(&successes);
            let start = Arc::clone(&start);
            handles.push(thread::spawn(move || {
                start.wait();
                for _ in 0..iterations {
                    let res = update_config_atomic(&path, |disk| {
                        if in_critical.fetch_add(1, Ordering::SeqCst) != 0 {
                            overlaps.fetch_add(1, Ordering::SeqCst);
                        }
                        let mut cfg = disk.expect("config on disk");
                        cfg.static_sync_revision += 1;
                        in_critical.fetch_sub(1, Ordering::SeqCst);
                        cfg
                    });
                    if res.is_ok() {
                        successes.fetch_add(1, Ordering::SeqCst);
                    }
                }
            }));
        }

        for h in handles {
            h.join().expect("worker join");
        }

        let ok_count = successes.load(Ordering::SeqCst) as u64;
        assert!(ok_count > 0, "expected successful config updates");
        assert_eq!(
            overlaps.load(Ordering::SeqCst),
            0,
            "critical section must never overlap"
        );
        let final_cfg = load_config(&path).expect("final load");
        assert_eq!(final_cfg.static_sync_revision, ok_count);

        let _ = fs::remove_dir_all(parent);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn locked_signature_matches_commit_and_distinguishes_same_length_updates() {
        let path = unique_temp_path("locked-sig");
        let parent = path.parent().expect("parent");
        let initial = Config {
            max_fps: 120,
            exclude_from_capture: false,
            ..Config::default()
        };
        save_config_atomic(&path, &initial).expect("write initial");

        let (cfg_a, sig_a) = update_config_atomic_with_signature(&path, |disk| {
            let mut cfg = disk.expect("on disk");
            cfg.max_fps = 144;
            cfg
        })
        .expect("commit A");
        assert_eq!(cfg_a.max_fps, 144);
        let sig_a = sig_a.expect("signature A");
        assert_eq!(config_file_signature(&path), Some(sig_a));

        // Rapid same-byte-length update (`144` -> `165`) within the same timestamp tick must
        // still produce a distinct signature.
        let (cfg_b, sig_b) = update_config_atomic_with_signature(&path, |disk| {
            let mut cfg = disk.expect("on disk");
            cfg.max_fps = 165;
            cfg
        })
        .expect("commit B");
        assert_eq!(cfg_b.max_fps, 165);
        let sig_b = sig_b.expect("signature B");
        assert_ne!(sig_a, sig_b);
        assert_eq!(config_file_signature(&path), Some(sig_b));

        // `load_config_with_signature` returns matching config and signature.
        let (loaded, loaded_sig) = load_config_with_signature(&path).expect("locked load");
        assert_eq!(loaded.max_fps, 165);
        assert_eq!(loaded_sig, Some(sig_b));

        let _ = fs::remove_dir_all(parent);
    }
}
