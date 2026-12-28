//! Detached update replacement helper (`--apply-update`) and stale artifact cleanup.

use std::fs;
use std::path::{Path, PathBuf};
#[cfg(any(windows, target_os = "macos"))]
use std::time::Duration;

use anyhow::{bail, Context, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApplyUpdateArgs {
    pub source: PathBuf,
    pub target: PathBuf,
    pub config: Option<PathBuf>,
    pub wait_pids: Vec<u32>,
    pub relaunch_gui: bool,
}

pub(crate) fn parse_apply_update_args(args: &[String]) -> Result<ApplyUpdateArgs> {
    let mut source: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut wait_pids = Vec::new();
    let mut relaunch_gui = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--apply-update" => {}
            "--relaunch-gui" => relaunch_gui = true,
            "--source" => {
                i += 1;
                let value = args
                    .get(i)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .context("--source requires a path")?;
                source = Some(PathBuf::from(value));
            }
            "--target" => {
                i += 1;
                let value = args
                    .get(i)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .context("--target requires a path")?;
                target = Some(PathBuf::from(value));
            }
            "--config" => {
                i += 1;
                let value = args
                    .get(i)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .context("--config requires a path")?;
                config = Some(PathBuf::from(value));
            }
            "--wait-pid" => {
                i += 1;
                let value = args
                    .get(i)
                    .context("--wait-pid requires a numeric process ID")?;
                let pid = value
                    .parse::<u32>()
                    .with_context(|| format!("invalid --wait-pid value: {value}"))?;
                if pid != 0 && !wait_pids.contains(&pid) {
                    wait_pids.push(pid);
                }
            }
            _ => {}
        }
        i += 1;
    }

    let source = source.context("--apply-update requires --source")?;
    let target = target.context("--apply-update requires --target")?;
    Ok(ApplyUpdateArgs {
        source,
        target,
        config,
        wait_pids,
        relaunch_gui,
    })
}

fn backup_path_for(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    target.with_file_name(name)
}

/// Copies `source` beside `target` (safe across drives), moves `target` to `<target>.old`,
/// moves the staged copy into `target`, and rolls back on failure.
#[cfg(any(windows, test))]
pub(crate) fn replace_file_atomically(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staged = parent.join(format!(
        ".Filide-Fluctus-Cursor.update.{}.tmp",
        std::process::id()
    ));
    let backup = backup_path_for(target);

    if staged.exists() {
        let _ = fs::remove_file(&staged);
    }
    fs::copy(source, &staged).with_context(|| {
        format!(
            "failed to copy staged update {} to {}",
            source.display(),
            staged.display()
        )
    })?;

    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }

    let had_target = target.exists();
    if had_target {
        if let Err(err) = fs::rename(target, &backup) {
            let _ = fs::remove_file(&staged);
            return Err(err).with_context(|| {
                format!(
                    "failed to back up {} to {}",
                    target.display(),
                    backup.display()
                )
            });
        }
    }

    if let Err(err) = fs::rename(&staged, target) {
        if had_target && backup.exists() {
            let _ = fs::rename(&backup, target);
        }
        let _ = fs::remove_file(&staged);
        return Err(err).with_context(|| {
            format!(
                "failed to replace {} with {}",
                target.display(),
                staged.display()
            )
        });
    }

    let _ = fs::remove_file(&backup);
    Ok(())
}

#[cfg(windows)]
fn is_valid_pe_file(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 64];
    file.read_exact(&mut header).is_ok() && &header[..2] == b"MZ"
}

#[cfg(windows)]
fn relaunch_windows_target(target: &Path, config: Option<&Path>, relaunch_gui: bool) {
    let mut cmd = std::process::Command::new(target);
    if relaunch_gui {
        cmd.arg("--gui");
    }
    if let Some(cfg) = config {
        cmd.arg("--config").arg(cfg);
    }
    if let Err(err) = cmd.spawn() {
        tracing::error!(?err, target = %target.display(), "failed to relaunch updated executable");
    }
}

#[cfg(windows)]
pub(crate) fn run_apply_update(args: ApplyUpdateArgs) -> Result<()> {
    if !is_valid_pe_file(&args.source) {
        bail!(
            "staged update file is missing or not a valid PE executable: {}",
            args.source.display()
        );
    }
    let is_exe = args
        .target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !is_exe {
        bail!(
            "update target is not an .exe file: {}",
            args.target.display()
        );
    }

    for pid in args.wait_pids {
        let _ = cursor_platform_win::process_watch::wait_for_process_exit_timeout(
            pid,
            Duration::from_secs(15),
        );
    }

    let mut last_err = None;
    for attempt in 0..30 {
        match replace_file_atomically(&args.source, &args.target) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(err) => {
                last_err = Some(err);
                if attempt < 29 {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }

    if let Some(err) = last_err {
        if args.target.exists() {
            relaunch_windows_target(&args.target, args.config.as_deref(), args.relaunch_gui);
        }
        return Err(err);
    }

    let _ = fs::remove_file(&args.source);
    relaunch_windows_target(&args.target, args.config.as_deref(), args.relaunch_gui);
    Ok(())
}

#[cfg(target_os = "macos")]
fn wait_for_pid_unix(pid: u32, timeout: Duration) {
    let deadline = std::time::Instant::now() + timeout;
    let Ok(raw_pid) = i32::try_from(pid) else {
        return;
    };
    while std::time::Instant::now() < deadline {
        // SAFETY: Signal 0 only probes process existence without sending a signal.
        let rc = unsafe { libc::kill(raw_pid, 0) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ESRCH) {
                return;
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(target_os = "macos")]
fn replace_app_bundle_atomically(source: &Path, target: &Path) -> Result<()> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staged = parent.join(format!(
        ".Filide-Fluctus-Cursor.update.{}.app",
        std::process::id()
    ));
    let backup = backup_path_for(target);
    let _ = fs::remove_dir_all(&staged);
    let status = std::process::Command::new("/usr/bin/ditto")
        .arg(source)
        .arg(&staged)
        .status()
        .context("failed to invoke ditto for update staging")?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staged);
        bail!("ditto failed to stage updated app bundle");
    }
    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    let had_target = target.exists();
    if had_target {
        if let Err(err) = fs::rename(target, &backup) {
            let _ = fs::remove_dir_all(&staged);
            return Err(err).context("failed to back up existing app bundle");
        }
    }
    if let Err(err) = fs::rename(&staged, target) {
        if had_target && backup.exists() {
            let _ = fs::rename(&backup, target);
        }
        let _ = fs::remove_dir_all(&staged);
        return Err(err).context("failed to swap updated app bundle into place");
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}

#[cfg(target_os = "macos")]
pub(crate) fn run_apply_update(args: ApplyUpdateArgs) -> Result<()> {
    let source_bin = args
        .source
        .join("Contents")
        .join("MacOS")
        .join("Filide-Fluctus-Cursor");
    if !source_bin.is_file() {
        bail!(
            "staged app bundle is missing executable: {}",
            source_bin.display()
        );
    }
    if args.target.extension().and_then(|e| e.to_str()) != Some("app") {
        bail!(
            "update target is not an .app bundle: {}",
            args.target.display()
        );
    }
    for pid in args.wait_pids {
        wait_for_pid_unix(pid, Duration::from_secs(15));
    }
    let replace_res = replace_app_bundle_atomically(&args.source, &args.target);
    if replace_res.is_ok() {
        let _ = fs::remove_dir_all(&args.source);
    }
    if args.target.exists() {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.arg("-n").arg(&args.target);
        if args.relaunch_gui {
            cmd.args(["--args", "--gui"]);
            if let Some(cfg) = args.config.as_deref() {
                cmd.arg("--config").arg(cfg);
            }
        }
        let _ = cmd.spawn();
    }
    replace_res
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn run_apply_update(_args: ApplyUpdateArgs) -> Result<()> {
    bail!(
        "in-app update replacement is unsupported on {}",
        std::env::consts::OS
    )
}

/// Best-effort cleanup of `.old` backups and abandoned staging directories older than 60s.
pub(crate) fn cleanup_stale_update_artifacts() {
    if let Ok(exe) = std::env::current_exe() {
        let old_exe = backup_path_for(&exe);
        if old_exe.is_file() {
            let _ = fs::remove_file(&old_exe);
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(app_dir) = exe
                .parent()
                .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("MacOS"))
                .and_then(Path::parent)
                .filter(|p| p.file_name().and_then(|n| n.to_str()) == Some("Contents"))
                .and_then(Path::parent)
                .filter(|p| p.extension().and_then(|n| n.to_str()) == Some("app"))
            {
                let old_app = backup_path_for(app_dir);
                if old_app.is_dir() {
                    let _ = fs::remove_dir_all(&old_app);
                }
            }
        }
    }

    let updates_dir = cursor_platform::AppPaths::discover()
        .cache_dir
        .join("updates");
    let Ok(entries) = fs::read_dir(&updates_dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with("stage-") {
            continue;
        }
        let is_old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|mtime| now.duration_since(mtime).ok())
            .is_some_and(|age| age > std::time::Duration::from_secs(60));
        if is_old {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_apply_update_args_supports_multiple_wait_pids_and_relaunch_flag() -> Result<()> {
        let args: Vec<String> = [
            "helper.exe",
            "--apply-update",
            "--source",
            "new.exe",
            "--target",
            "old.exe",
            "--config",
            "cfg.json",
            "--wait-pid",
            "100",
            "--wait-pid",
            "200",
            "--wait-pid",
            "100",
            "--relaunch-gui",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let parsed = parse_apply_update_args(&args)?;
        assert_eq!(parsed.source, PathBuf::from("new.exe"));
        assert_eq!(parsed.target, PathBuf::from("old.exe"));
        assert_eq!(parsed.config, Some(PathBuf::from("cfg.json")));
        assert_eq!(parsed.wait_pids, vec![100, 200]);
        assert!(parsed.relaunch_gui);

        let missing: Vec<String> = ["helper.exe", "--apply-update", "--source", "new.exe"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert!(parse_apply_update_args(&missing).is_err());
        Ok(())
    }

    #[test]
    fn replace_file_atomically_replaces_target_and_clears_old_backup() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("ffc_atomic_swap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;

        let source = dir.join("staged.exe");
        let target = dir.join("app.exe");
        let backup = backup_path_for(&target);
        fs::write(&source, b"new-binary-content")?;
        fs::write(&target, b"old-binary-content")?;
        fs::write(&backup, b"stale-backup")?;

        replace_file_atomically(&source, &target)?;
        assert_eq!(fs::read(&target)?, b"new-binary-content");
        assert!(!backup.exists());

        // Missing source leaves existing target intact.
        let missing = dir.join("missing.exe");
        assert!(replace_file_atomically(&missing, &target).is_err());
        assert_eq!(fs::read(&target)?, b"new-binary-content");

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
