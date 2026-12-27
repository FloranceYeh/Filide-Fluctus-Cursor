#![cfg_attr(windows, windows_subsystem = "windows")]

mod logging;
#[cfg(target_os = "macos")]
mod macos_prototype;
#[cfg(windows)]
mod runtime;
mod settings;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;

use anyhow::Result;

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

fn should_open_gui(args: &[String]) -> bool {
    // Finder launches the app without a mode (older versions may pass a PSN).
    args.iter().any(|a| a == "--gui")
        || (cfg!(target_os = "macos") && args.iter().skip(1).all(|a| a.starts_with("-psn_")))
}

fn main() -> Result<()> {
    #[cfg(windows)]
    cursor_platform_win::dpi::enable_per_monitor_dpi_awareness();
    let args: Vec<String> = std::env::args().collect();
    let services = cursor_platform_desktop::native_services();
    if args.iter().any(|a| a == "--capabilities") {
        println!("backend: {:#?}", services.backend());
        println!("capabilities: {:#?}", services.capabilities());
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--macos-hide-helper") {
        return macos_prototype::run_hide_helper();
    }
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--macos-prototype") {
        logging::init();
        let path = resolve_config_path(parse_arg(&args, "--config"));
        let seconds = macos_prototype::parse_seconds(&args)?;
        return macos_prototype::run(path, seconds);
    }
    #[cfg(windows)]
    if args.iter().any(|a| a == "--guard") {
        return windows::run_guard_mode(&args);
    }
    #[cfg(windows)]
    if args.iter().any(|a| a == "--dump-fingerprints") {
        return windows::run_dump_fingerprints(&args);
    }
    let import_path = parse_import_path(&args);
    if should_open_gui(&args) {
        logging::init();
        let path = resolve_config_path(parse_arg(&args, "--config"));
        return cursor_gui::run_gui_with_services(path, import_path, services)
            .map_err(|err| anyhow::anyhow!("settings GUI failed: {err}"));
    }
    #[cfg(windows)]
    {
        windows::run(&args, import_path)
    }
    #[cfg(not(windows))]
    {
        let _ = import_path;
        anyhow::bail!("System cursor backend is not implemented on {}. Use --gui for shared settings, cursor packs, motion packs and live preview, or --capabilities for supported operations.", std::env::consts::OS)
    }
}

#[cfg(test)]
#[path = "tests/main.rs"]
mod tests;
