#![cfg_attr(windows, windows_subsystem = "windows")]

mod logging;
mod runtime;
mod settings;
mod tray;

use std::path::PathBuf;

use anyhow::Result;
use cursor_platform_win::ipc::send_import_path;
use cursor_platform_win::process_watch::wait_for_process_exit;
use cursor_platform_win::single_instance::SingleInstanceGuard;
use cursor_platform_win::system_cursor::restore_from_backup_file;
use cursor_platform_win::PlatformError;

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn parse_import_path(args: &[String]) -> Option<PathBuf> {
    if let Some(raw) = parse_arg(args, "--import") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    args.iter().skip(1).find_map(|arg| {
        if arg.starts_with('-') {
            return None;
        }
        let path = PathBuf::from(arg);
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ffcpack"))
            .then_some(path)
    })
}

fn resolve_config_path(explicit: Option<String>) -> PathBuf {
    if let Some(arg) = explicit {
        return PathBuf::from(arg);
    }
    settings::ensure_default_config().unwrap_or_else(|err| {
        tracing::error!(?err, "failed to create default configuration file");
        settings::default_config_path()
    })
}

fn run_guard_mode(args: &[String]) -> Result<()> {
    let Some(pid_str) = parse_arg(args, "--pid") else {
        return Ok(());
    };
    let Ok(pid) = pid_str.parse::<u32>() else {
        return Ok(());
    };
    let Some(backup_str) = parse_arg(args, "--backup") else {
        return Ok(());
    };
    let backup_path = PathBuf::from(backup_str);
    let session = parse_arg(args, "--session");

    if wait_for_process_exit(pid).is_ok() && backup_path.exists() {
        let _ = restore_from_backup_file(&backup_path, session.as_deref());
    }
    Ok(())
}

fn main() -> Result<()> {
    cursor_platform_win::dpi::enable_per_monitor_dpi_awareness();
    let args: Vec<String> = std::env::args().collect();

    // Subcommand 1: crash-recovery guard mode (runs alongside main process).
    if args.iter().any(|a| a == "--guard") {
        return run_guard_mode(&args);
    }

    let import_path = parse_import_path(&args);

    // Subcommand 2: MD3 settings GUI mode (runs alongside main process).
    if args.iter().any(|a| a == "--gui") {
        let cfg_path = resolve_config_path(parse_arg(&args, "--config"));
        let _ = cursor_gui::run_gui_with_import(cfg_path, import_path);
        return Ok(());
    }

    logging::init();
    // When relaunching with UAC elevation, wait for the previous instance to release
    // the single-instance mutex and cursor lease first.
    if let Some(wait_pid_str) = parse_arg(&args, "--wait-pid") {
        if let Ok(wait_pid) = wait_pid_str.parse::<u32>() {
            let _ = wait_for_process_exit(wait_pid);
        }
    }
    let _instance = match SingleInstanceGuard::acquire("Local\\FilideFluctusCursor") {
        Ok(guard) => guard,
        Err(PlatformError::AlreadyRunning) => {
            if let Some(path) = import_path {
                if let Err(err) = send_import_path(&path) {
                    tracing::error!(?err, path = %path.display(), "failed to forward .ffcpack import to running instance");
                }
            }
            return Ok(());
        }
        Err(err) => return Err(err.into()),
    };

    // Recover any leftover cursor backup from a previous unclean shutdown.
    let backup_path = runtime::default_backup_path();
    if backup_path.exists() {
        tracing::warn!(
            backup = %backup_path.display(),
            "found leftover cursor backup; restoring system cursors before starting"
        );
        let _ = restore_from_backup_file(&backup_path, None);
    }

    let config_path = resolve_config_path(parse_arg(&args, "--config"));
    let config = settings::load_or_default(&config_path)?;
    tracing::info!(
        config = %config_path.display(),
        ?config.theme,
        max_fps = config.max_fps,
        "starting Filide-Fluctus-Cursor"
    );

    let mut rt = runtime::AppRuntime::new(config, config_path)?;
    if let Some(path) = import_path {
        rt.handle_import_request(&path);
    }
    let run_once = args.iter().any(|arg| arg == "--once");
    if run_once {
        let _ = rt.step(0.0, 1.0 / 120.0)?;
    } else {
        rt.run_loop()?;
    }
    Ok(())
}
