#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

//! Minimal standalone recovery process.
//! Waits on the main `Filide-Fluctus-Cursor` PID handle and restores the Windows cursor scheme
//! from `cursor-scheme-backup.json` if the main process crashes or is terminated.
//!
//! Usage:
//!   cursor-guard --pid <main_pid> --session <session_id> --backup <path>

#[cfg(windows)]
use std::env;
#[cfg(windows)]
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(windows)]
use cursor_platform_win::process_watch::wait_for_process_exit;
#[cfg(windows)]
use cursor_platform_win::system_cursor::restore_from_backup_file;

#[cfg(any(windows, test))]
fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    let Some(pid_str) = parse_arg(&args, "--pid") else {
        return ExitCode::FAILURE;
    };
    let Ok(pid) = pid_str.parse::<u32>() else {
        return ExitCode::FAILURE;
    };
    let Some(backup_str) = parse_arg(&args, "--backup") else {
        return ExitCode::FAILURE;
    };
    let backup_path = PathBuf::from(backup_str);
    let session = parse_arg(&args, "--session");

    if wait_for_process_exit(pid).is_err() {
        return ExitCode::FAILURE;
    }

    // If the main process exited cleanly, it already removed the backup file.
    if backup_path.exists() && restore_from_backup_file(&backup_path, session.as_deref()).is_err() {
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

#[cfg(test)]
#[path = "tests/main.rs"]
mod tests;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Windows cursor recovery is unavailable on this platform");
    ExitCode::FAILURE
}
