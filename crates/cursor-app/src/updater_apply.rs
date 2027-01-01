//! Detached update replacement helper (`--apply-update`) and stale artifact cleanup.

use std::fs;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::time::Duration;

use anyhow::{bail, Context, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApplyUpdateArgs {
    pub source: PathBuf,
    pub target: PathBuf,
    pub config: Option<PathBuf>,
    pub wait_pids: Vec<u32>,
    pub relaunch_gui: bool,
    pub restart_tray_pid: Option<u32>,
    pub reload_kwin_effect: bool,
}

pub(crate) fn parse_apply_update_args(args: &[String]) -> Result<ApplyUpdateArgs> {
    let mut source: Option<PathBuf> = None;
    let mut target: Option<PathBuf> = None;
    let mut config: Option<PathBuf> = None;
    let mut wait_pids = Vec::new();
    let mut relaunch_gui = false;
    let mut restart_tray_pid: Option<u32> = None;
    let mut reload_kwin_effect = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--apply-update" => {}
            "--relaunch-gui" => relaunch_gui = true,
            "--reload-kwin-effect" => reload_kwin_effect = true,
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
            "--restart-tray-pid" => {
                i += 1;
                let value = args
                    .get(i)
                    .context("--restart-tray-pid requires a numeric process ID")?;
                let pid = value
                    .parse::<u32>()
                    .with_context(|| format!("invalid --restart-tray-pid value: {value}"))?;
                if pid != 0 {
                    restart_tray_pid = Some(pid);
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
        restart_tray_pid,
        reload_kwin_effect,
    })
}

#[cfg(any(target_os = "macos", test))]
fn backup_path_for(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    target.with_file_name(name)
}

/// Stage on the destination volume and keep a recovery copy until launch succeeds.
#[cfg(any(windows, test))]
fn replace_file_atomically(source: &Path, target: &Path) -> Result<PathBuf> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let staged = parent.join(format!(
        ".Filide-Fluctus-Cursor.update.{}.tmp",
        std::process::id()
    ));
    let backup = staged.with_extension("bak");
    if let Err(err) = fs::copy(source, &staged) {
        let _ = fs::remove_file(&staged);
        return Err(err).context("failed to stage updated executable");
    }
    #[cfg(windows)]
    if let Err(err) = cursor_platform_win::elevation::preserve_file_integrity_label(target, &staged)
    {
        tracing::warn!(
            ?err,
            "could not preserve integrity label on staged executable"
        );
    }
    if let Err(err) = fs::copy(target, &backup) {
        let _ = fs::remove_file(&staged);
        let _ = fs::remove_file(&backup);
        return Err(err).context("failed to back up executable");
    }
    #[cfg(windows)]
    if let Err(err) = cursor_platform_win::elevation::preserve_file_integrity_label(target, &backup)
    {
        tracing::warn!(
            ?err,
            "could not preserve integrity label on backup executable"
        );
    }
    if let Err(err) = fs::rename(&staged, target) {
        let _ = fs::remove_file(&staged);
        let _ = fs::remove_file(&backup);
        return Err(err).context("failed to replace executable");
    }
    Ok(backup)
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
fn relaunch_windows_target(args: &ApplyUpdateArgs) -> Result<()> {
    let mut cmd = std::process::Command::new(&args.target);
    if args.relaunch_gui {
        cmd.arg("--gui");
    }
    if let Some(cfg) = &args.config {
        cmd.arg("--config").arg(cfg);
    }
    cmd.spawn().context("failed to relaunch executable")?;
    Ok(())
}

#[cfg(windows)]
pub(crate) fn run_apply_update(args: ApplyUpdateArgs) -> Result<()> {
    apply_windows_update(args, Duration::from_secs(15))
}

#[cfg(windows)]
fn apply_windows_update(args: ApplyUpdateArgs, timeout: Duration) -> Result<()> {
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

    for &pid in &args.wait_pids {
        if !cursor_platform_win::process_watch::wait_for_process_exit_timeout(pid, timeout)? {
            bail!("timed out waiting for process {pid} to exit before updating");
        }
    }

    let mut retries = 29;
    let backup = loop {
        match replace_file_atomically(&args.source, &args.target) {
            Ok(backup) => break backup,
            Err(_) if retries > 0 => {
                retries -= 1;
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(err) => {
                relaunch_windows_target(&args)?;
                return Err(err);
            }
        }
    };

    if let Err(err) = relaunch_windows_target(&args) {
        fs::rename(&backup, &args.target).with_context(|| {
            format!(
                "rollback failed, original executable saved at {}",
                backup.display()
            )
        })?;
        relaunch_windows_target(&args).context("failed to restart original executable")?;
        return Err(err).context("update rolled back");
    }

    let _ = fs::remove_file(backup);
    let _ = fs::remove_file(&args.source);
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn wait_for_pid_unix(pid: u32, timeout: Duration) -> Result<()> {
    let deadline = std::time::Instant::now() + timeout;
    let raw_pid = i32::try_from(pid).context("invalid process ID")?;
    while std::time::Instant::now() < deadline {
        // SAFETY: Signal 0 only probes process existence without sending a signal.
        let rc = unsafe { libc::kill(raw_pid, 0) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ESRCH) {
                return Ok(());
            }
            return Err(err).context("could not check process status");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    bail!("timed out waiting for process {pid} to exit before updating")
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
        wait_for_pid_unix(pid, Duration::from_secs(15))?;
    }
    let replace_res = replace_app_bundle_atomically(&args.source, &args.target);
    if replace_res.is_ok() {
        let _ = fs::remove_dir_all(&args.source);
    }
    if args.target.exists() {
        let mut cmd = std::process::Command::new("/usr/bin/open");
        cmd.arg("-n").arg(&args.target);
        if args.relaunch_gui || args.config.is_some() {
            cmd.arg("--args");
            if args.relaunch_gui {
                cmd.arg("--gui");
            }
            if let Some(cfg) = args.config.as_deref() {
                cmd.arg("--config").arg(cfg);
            }
        }
        let _ = cmd.spawn();
    }
    replace_res
}

#[cfg(any(target_os = "linux", test))]
fn append_post_update_notice(cache_dir: &Path, suffix: &str) {
    let notice_path = cache_dir.join("updates").join("post-update-notice.txt");
    if let Some(parent) = notice_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let existing = fs::read_to_string(&notice_path).unwrap_or_default();
    let trimmed = existing.trim();
    let combined = if trimmed.is_empty() {
        suffix.to_owned()
    } else {
        format!("{trimmed}；{suffix}")
    };
    let _ = fs::write(notice_path, combined);
}

#[cfg(target_os = "linux")]
pub(crate) fn run_apply_update(args: ApplyUpdateArgs) -> Result<()> {
    anyhow::ensure!(
        args.target.is_file(),
        "update target executable is missing: {}",
        args.target.display()
    );
    for pid in args.wait_pids {
        wait_for_pid_unix(pid, Duration::from_secs(15))?;
    }
    if args.reload_kwin_effect {
        if let Err(err) = cursor_platform_linux::arch_update::reload_kwin_effect() {
            tracing::warn!(%err, "failed to reload KWin effect after Arch update");
        }
    }
    if let Some(tray_pid) = args.restart_tray_pid {
        if let Err(err) = cursor_platform_linux::arch_update::restart_tray(tray_pid) {
            tracing::warn!(%err, tray_pid, "failed to restart KDE tray after Arch update");
            append_post_update_notice(
                &cursor_platform::AppPaths::discover().cache_dir,
                cursor_core::i18n::t_cur("errors.updater.old_tray_exit_timeout"),
            );
        }
    }
    if args
        .source
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".pkg.tar.zst"))
    {
        let _ = fs::remove_file(&args.source);
    }
    if args.relaunch_gui {
        let mut launch_args = vec!["--gui".to_owned()];
        if let Some(cfg) = args.config.as_deref() {
            launch_args.push("--config".to_owned());
            launch_args.push(cfg.to_string_lossy().into_owned());
        }
        cursor_platform_linux::arch_update::spawn_detached_in_scope(&args.target, &launch_args)
            .context("failed to relaunch updated GUI")?;
    }
    // Remove the copied helper binary and its staging directory (safe on Linux while running).
    if let Ok(exe) = std::env::current_exe() {
        if exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n == "ffc-updater-helper")
        {
            let _ = fs::remove_file(&exe);
            if let Some(dir) = exe.parent() {
                let _ = fs::remove_dir(dir);
            }
        }
    }
    if let Some(dir) = args.source.parent() {
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub(crate) fn run_apply_update(_args: ApplyUpdateArgs) -> Result<()> {
    bail!(
        "in-app update replacement is unsupported on {}",
        std::env::consts::OS
    )
}

/// Best-effort cleanup of `.old` backups and abandoned staging directories older than 60s.
pub(crate) fn cleanup_stale_update_artifacts() {
    #[cfg(target_os = "macos")]
    if let Ok(exe) = std::env::current_exe() {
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
            "--restart-tray-pid",
            "321",
            "--reload-kwin-effect",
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
        assert_eq!(parsed.restart_tray_pid, Some(321));
        assert!(parsed.reload_kwin_effect);

        let missing: Vec<String> = ["helper.exe", "--apply-update", "--source", "new.exe"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        assert!(parse_apply_update_args(&missing).is_err());
        Ok(())
    }

    #[test]
    fn replace_file_atomically_retains_original_until_relaunch() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("ffc_atomic_swap_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;

        let source = dir.join("staged.exe");
        let target = dir.join("app.exe");
        let unrelated = backup_path_for(&target);
        fs::write(&source, b"new-binary-content")?;
        fs::write(&target, b"old-binary-content")?;
        fs::write(&unrelated, b"user-backup")?;

        let backup = replace_file_atomically(&source, &target)?;
        assert_eq!(fs::read(&target)?, b"new-binary-content");
        assert_eq!(fs::read(backup)?, b"old-binary-content");
        assert_eq!(fs::read(unrelated)?, b"user-backup");

        // Missing source leaves existing target intact.
        let missing = dir.join("missing.exe");
        assert!(replace_file_atomically(&missing, &target).is_err());
        assert_eq!(fs::read(&target)?, b"new-binary-content");

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn append_post_update_notice_creates_and_appends() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("ffc_update_notice_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let notice = dir.join("updates").join("post-update-notice.txt");

        append_post_update_notice(&dir, "请手动重启托盘");
        assert_eq!(fs::read_to_string(&notice)?, "请手动重启托盘");

        fs::write(&notice, "已更新至 v2.2.2\n")?;
        append_post_update_notice(&dir, "旧托盘未在超时内退出，请手动重启托盘");
        assert_eq!(
            fs::read_to_string(&notice)?,
            "已更新至 v2.2.2；旧托盘未在超时内退出，请手动重启托盘"
        );

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn windows_update_preserves_target_on_timeout_and_rolls_back_failed_launch() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("ffc_update_rollback_{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let mut args = ApplyUpdateArgs {
            source: dir.join("staged.exe"),
            target: dir.join("app.exe"),
            config: None,
            wait_pids: vec![std::process::id()],
            relaunch_gui: true,
            restart_tray_pid: None,
            reload_kwin_effect: false,
        };
        let mut invalid = [0u8; 64];
        invalid[..2].copy_from_slice(b"MZ");
        fs::write(&args.source, invalid)?;
        fs::write(&args.target, b"old-binary-content")?;
        let result = apply_windows_update(args.clone(), Duration::ZERO);
        assert!(result.is_err_and(|err| err.to_string().contains("timed out")));
        assert_eq!(fs::read(&args.target)?, b"old-binary-content");

        args.wait_pids.clear();
        let result = run_apply_update(args.clone());
        assert!(result.is_err_and(|err| err.to_string().contains("restart original")));
        assert_eq!(fs::read(&args.target)?, b"old-binary-content");
        assert_eq!(fs::read(&args.source)?, invalid);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
