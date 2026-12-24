#![forbid(unsafe_code)]

//! Minimal standalone recovery process.
//! Waits on the main `cursor-app` PID handle and restores the Windows cursor scheme
//! from `cursor-scheme-backup.json` if the main process crashes or is terminated.
//!
//! Usage:
//!   cursor-guard --pid <main_pid> --session <session_id> --backup <path>

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use cursor_platform_win::process_watch::wait_for_process_exit;
use cursor_platform_win::system_cursor::restore_from_backup_file;

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();

    let Some(pid_str) = parse_arg(&args, "--pid") else {
        eprintln!("usage: cursor-guard --pid <main_pid> --backup <path> [--session <id>]");
        return ExitCode::FAILURE;
    };
    let Ok(pid) = pid_str.parse::<u32>() else {
        eprintln!("invalid --pid value: {pid_str}");
        return ExitCode::FAILURE;
    };
    let Some(backup_str) = parse_arg(&args, "--backup") else {
        eprintln!("missing --backup argument");
        return ExitCode::FAILURE;
    };
    let backup_path = PathBuf::from(backup_str);
    let session = parse_arg(&args, "--session");

    if let Err(err) = wait_for_process_exit(pid) {
        eprintln!("cursor-guard wait error: {err}");
        return ExitCode::FAILURE;
    }

    // If the main process exited cleanly, it already removed the backup file.
    if backup_path.exists() {
        if let Err(err) = restore_from_backup_file(&backup_path, session.as_deref()) {
            eprintln!("cursor-guard restore failed: {err}");
            return ExitCode::FAILURE;
        }
    }

    ExitCode::SUCCESS
}
