#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs;
use std::path::PathBuf;

const EMBEDDED_DEFAULT_CONFIG: &str = include_str!("../../../assets/default-config.json");

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let config_path = args
        .windows(2)
        .find(|pair| pair[0] == "--config")
        .map(|pair| PathBuf::from(&pair[1]))
        .unwrap_or_else(|| cursor_platform::AppPaths::discover().config_file());

    if let Some(parent) = config_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    if !config_path.exists() {
        let _ = fs::write(&config_path, EMBEDDED_DEFAULT_CONFIG);
    }

    cursor_gui::run_gui(config_path)
}
