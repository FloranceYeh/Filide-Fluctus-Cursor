#![cfg_attr(windows, windows_subsystem = "windows")]

mod logging;
mod runtime;
mod settings;
mod tray;

use std::path::PathBuf;

use anyhow::Result;
use cursor_platform_win::single_instance::SingleInstanceGuard;
use cursor_platform_win::system_cursor::restore_from_backup_file;

fn resolve_config_path() -> PathBuf {
    if let Some(arg) = std::env::args().nth(1).filter(|s| !s.starts_with("--")) {
        return PathBuf::from(arg);
    }
    let candidates = [
        PathBuf::from("default-config.json"),
        PathBuf::from("assets/default-config.json"),
    ];
    for c in &candidates {
        if c.exists() {
            return c.clone();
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

fn main() -> Result<()> {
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

    let config_path = resolve_config_path();
    let config = settings::load_or_default(&config_path)?;
    tracing::info!(
        config = %config_path.display(),
        ?config.theme,
        max_fps = config.max_fps,
        "starting Filide-Fluctus-Cursor"
    );

    let mut rt = runtime::AppRuntime::new(config, config_path)?;
    let run_once = std::env::args().any(|arg| arg == "--once");
    if run_once {
        let _ = rt.step(0.0, 1.0 / 120.0)?;
    } else {
        rt.run_loop()?;
    }
    Ok(())
}
