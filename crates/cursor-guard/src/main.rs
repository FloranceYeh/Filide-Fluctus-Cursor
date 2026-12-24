//! Minimal standalone recovery process.
//! Waits on the main `cursor-app` PID handle and restores the Windows cursor scheme
//! from `cursor-scheme-backup.json` if the main process crashes or is terminated.

use std::env;
use std::path::PathBuf;

use cursor_platform_win::system_cursor::CursorSchemeBackup;

fn main() {
    let args: Vec<String> = env::args().collect();
    let backup_path = args
        .windows(2)
        .find(|w| w[0] == "--backup")
        .map(|w| PathBuf::from(&w[1]));

    if let Some(path) = backup_path {
        if path.exists() {
            if let Ok(backup) = CursorSchemeBackup::read_from(&path) {
                // TODO(win32): OpenProcess(SYNCHRONIZE, pid), WaitForSingleObject, then restore.
                let _ = backup.session_id;
            }
        }
    }
}
