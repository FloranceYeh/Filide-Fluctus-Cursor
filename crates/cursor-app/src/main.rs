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
            .is_some_and(|ext| {
                ext.eq_ignore_ascii_case("ffcpack") || ext.eq_ignore_ascii_case("ffmpack")
            })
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

fn run_dump_fingerprints(args: &[String]) -> Result<()> {
    use std::collections::HashSet;
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::time::{Duration, Instant};

    use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
    use cursor_platform_win::tracker::CursorTracker;

    let out_path = parse_arg(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fingerprints-dump.txt"));
    let max_secs: u64 = parse_arg(args, "--seconds")
        .and_then(|s| s.parse().ok())
        .unwrap_or(45);

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&out_path)?;

    let header =
        format!("=== Filide-Fluctus-Cursor fingerprint dump (duration: {max_secs}s) ===\n");
    let _ = file.write_all(header.as_bytes());
    let _ = file.flush();

    let tracker = CursorTracker::new_without_hook();
    let mut seen: HashSet<isize> = HashSet::new();
    let start = Instant::now();
    let mut count = 0usize;

    while start.elapsed() < Duration::from_secs(max_secs) {
        let raw = CursorTracker::current_hcursor();
        if raw != 0 && !tracker.is_known_standard_handle(raw) && seen.insert(raw) {
            if let Some(fp) = capture_hcursor_fingerprint(raw) {
                count += 1;
                let elapsed = start.elapsed().as_secs_f32();
                let label = format!("#{count} t={elapsed:.2}s hcursor=0x{raw:x}");
                let block = format!("{}\n\n", fp.format_rust_literal(&label));
                let _ = file.write_all(block.as_bytes());
                let _ = file.flush();
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let footer = format!(
        "=== done: captured {count} custom cursor(s) -> {} ===\n",
        out_path.display()
    );
    let _ = file.write_all(footer.as_bytes());
    let _ = file.flush();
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

    // Subcommand 3: one-shot custom HCURSOR fingerprint collector (writes Rust literals to a file).
    if args.iter().any(|a| a == "--dump-fingerprints") {
        return run_dump_fingerprints(&args);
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

#[cfg(test)]
#[path = "tests/main.rs"]
mod tests;
