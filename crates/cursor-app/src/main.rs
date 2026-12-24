#![cfg_attr(windows, windows_subsystem = "windows")]

mod logging;
mod runtime;
mod settings;
mod tray;

use std::path::PathBuf;

use anyhow::Result;
use cursor_platform_win::process_watch::wait_for_process_exit;
use cursor_platform_win::single_instance::SingleInstanceGuard;
use cursor_platform_win::system_cursor::restore_from_backup_file;

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn resolve_config_path(explicit: Option<String>) -> PathBuf {
    if let Some(arg) = explicit {
        return PathBuf::from(arg);
    }
    for c in ["default-config.json", "assets/default-config.json"] {
        let p = PathBuf::from(c);
        if p.exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..5 {
            let Some(d) = dir else { break };
            for rel in ["default-config.json", "assets/default-config.json"] {
                let p = d.join(rel);
                if p.exists() {
                    return p;
                }
            }
            dir = d.parent();
        }
    }
    PathBuf::from("default-config.json")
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

    // Subcommand 2: MD3 settings GUI mode (runs alongside main process).
    if args.iter().any(|a| a == "--gui") {
        let cfg_path = resolve_config_path(parse_arg(&args, "--config"));
        let _ = cursor_gui::run_gui(cfg_path);
        return Ok(());
    }

    logging::init();
    let _instance = SingleInstanceGuard::acquire("Local\\FilideFluctusCursor")?;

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
    let run_once = args.iter().any(|arg| arg == "--once");
    if run_once {
        let _ = rt.step(0.0, 1.0 / 120.0)?;
    } else {
        rt.run_loop()?;
    }
    Ok(())
}
