#![cfg_attr(windows, windows_subsystem = "windows")]

mod logging;
#[cfg(target_os = "macos")]
mod macos_runtime;
#[cfg(target_os = "macos")]
mod macos_session;
mod settings;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_runtime;
#[cfg(windows)]
mod windows_tray;

use std::path::PathBuf;

use anyhow::Result;

#[derive(Debug, PartialEq, Eq)]
enum LaunchMode {
    Capabilities,
    #[cfg(target_os = "macos")]
    MacHideHelper,
    #[cfg(target_os = "macos")]
    MacRuntime {
        config: PathBuf,
    },
    #[cfg(target_os = "macos")]
    MacPrototype {
        config: Option<String>,
    },
    #[cfg(windows)]
    WindowsGuard,
    #[cfg(windows)]
    WindowsDumpFingerprints,
    #[cfg(target_os = "macos")]
    MacSettings {
        config: Option<String>,
    },
    Gui {
        config: Option<String>,
        import: Option<PathBuf>,
    },
    #[cfg(target_os = "macos")]
    MacMenu {
        config: Option<String>,
    },
    #[cfg(windows)]
    Windows {
        import: Option<PathBuf>,
    },
    #[cfg(not(any(windows, target_os = "macos")))]
    Unsupported,
}

fn parse_arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn filter_debug_flag(args: &[String]) -> (bool, Vec<String>) {
    let requested = args.iter().any(|arg| arg == "--debug")
        || std::env::var("FFC_DEBUG_MODE").is_ok_and(|value| value == "1");
    let filtered = args
        .iter()
        .filter(|arg| arg.as_str() != "--debug")
        .cloned()
        .collect();
    (requested, filtered)
}

fn parse_import_path(args: &[String]) -> Option<PathBuf> {
    if let Some(raw) = parse_arg(args, "--import") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    args.windows(2).find_map(|pair| {
        let arg = &pair[1];
        if pair[0] == "--config" || arg.starts_with('-') {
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

fn should_open_gui(args: &[String], importing: bool) -> bool {
    args.iter().any(|a| a == "--gui") || (cfg!(target_os = "macos") && importing)
}

#[cfg(target_os = "macos")]
fn menu_launch(args: &[String]) -> bool {
    let mut options = args.iter().skip(1);
    while let Some(arg) = options.next() {
        if !arg.starts_with("-psn_") && (arg != "--config" || options.next().is_none()) {
            return false;
        }
    }
    true
}

#[cfg(target_os = "macos")]
fn unsupported_launch_mode() -> Result<LaunchMode> {
    Err(anyhow::anyhow!(
        "Unsupported startup mode on {}. Use --gui for shared settings, cursor packs, motion packs and live preview, or --capabilities for supported operations.",
        std::env::consts::OS
    ))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn unsupported_launch_mode() -> Result<LaunchMode> {
    Ok(LaunchMode::Unsupported)
}

fn parse_launch_mode(args: &[String]) -> Result<LaunchMode> {
    if args.iter().any(|a| a == "--capabilities") {
        return Ok(LaunchMode::Capabilities);
    }
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--macos-hide-helper") {
        return Ok(LaunchMode::MacHideHelper);
    }
    #[cfg(target_os = "macos")]
    if args.get(1).is_some_and(|arg| arg == "--macos-runtime") {
        let config = parse_arg(args, "--config")
            .ok_or_else(|| anyhow::anyhow!("--macos-runtime requires --config"))?;
        return Ok(LaunchMode::MacRuntime {
            config: config.into(),
        });
    }
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--macos-prototype") {
        return Ok(LaunchMode::MacPrototype {
            config: parse_arg(args, "--config"),
        });
    }
    #[cfg(windows)]
    if args.iter().any(|a| a == "--guard") {
        return Ok(LaunchMode::WindowsGuard);
    }
    #[cfg(windows)]
    if args.iter().any(|a| a == "--dump-fingerprints") {
        return Ok(LaunchMode::WindowsDumpFingerprints);
    }

    let import = parse_import_path(args);
    #[cfg(target_os = "macos")]
    if args.get(1).is_some_and(|arg| arg == "--macos-settings") {
        return Ok(LaunchMode::MacSettings {
            config: parse_arg(args, "--config"),
        });
    }
    if should_open_gui(args, import.is_some()) {
        return Ok(LaunchMode::Gui {
            config: parse_arg(args, "--config"),
            import,
        });
    }
    #[cfg(target_os = "macos")]
    if menu_launch(args) {
        return Ok(LaunchMode::MacMenu {
            config: parse_arg(args, "--config"),
        });
    }
    #[cfg(windows)]
    {
        Ok(LaunchMode::Windows { import })
    }
    #[cfg(not(windows))]
    {
        unsupported_launch_mode()
    }
}

fn main() -> Result<()> {
    #[cfg(windows)]
    cursor_platform_win::dpi::enable_per_monitor_dpi_awareness();
    let raw_args: Vec<String> = std::env::args().collect();
    let (debug, args) = filter_debug_flag(&raw_args);
    cursor_gui::set_debug_mode(debug);
    if debug {
        std::env::set_var("FFC_DEBUG_MODE", "1");
    }
    let services = cursor_platform_desktop::native_services();
    match parse_launch_mode(&args)? {
        LaunchMode::Capabilities => {
            println!("backend: {:#?}", services.backend());
            println!("capabilities: {:#?}", services.capabilities());
            Ok(())
        }
        #[cfg(target_os = "macos")]
        LaunchMode::MacHideHelper => macos_runtime::run_hide_helper(),
        #[cfg(target_os = "macos")]
        LaunchMode::MacRuntime { config } => {
            macos_session::accept()?;
            macos_runtime::run(config, None)
        }
        #[cfg(target_os = "macos")]
        LaunchMode::MacPrototype { config } => {
            logging::init();
            let path = resolve_config_path(config);
            let seconds = macos_runtime::parse_seconds(&args)?;
            macos_runtime::run(path, Some(seconds))
        }
        #[cfg(windows)]
        LaunchMode::WindowsGuard => windows::run_guard_mode(&args),
        #[cfg(windows)]
        LaunchMode::WindowsDumpFingerprints => windows::run_dump_fingerprints(&args),
        #[cfg(target_os = "macos")]
        LaunchMode::MacSettings { config } => {
            macos_session::accept()?;
            logging::init();
            let path = resolve_config_path(config);
            cursor_platform_desktop::prepare_gui_process()
                .map_err(|err| anyhow::anyhow!("could not activate settings GUI: {err}"))?;
            cursor_gui::run_gui_with_commands(
                path,
                None,
                services,
                Some(Box::new(macos_session::settings_command)),
            )
            .map_err(|err| anyhow::anyhow!("settings GUI failed: {err}"))
        }
        LaunchMode::Gui { config, import } => {
            logging::init();
            let path = resolve_config_path(config);
            cursor_platform_desktop::prepare_gui_process()
                .map_err(|err| anyhow::anyhow!("could not activate settings GUI: {err}"))?;
            cursor_gui::run_gui_with_services(path, import, services)
                .map_err(|err| anyhow::anyhow!("settings GUI failed: {err}"))
        }
        #[cfg(target_os = "macos")]
        LaunchMode::MacMenu { config } => {
            logging::init();
            let path = resolve_config_path(config);
            macos_session::run(path)
        }
        #[cfg(windows)]
        LaunchMode::Windows { import } => windows::run(&args, import),
        #[cfg(not(any(windows, target_os = "macos")))]
        LaunchMode::Unsupported => anyhow::bail!(
            "Unsupported startup mode on {}. Use --gui for shared settings, cursor packs, motion packs and live preview, or --capabilities for supported operations.",
            std::env::consts::OS
        ),
    }
}

#[cfg(test)]
#[path = "tests/main.rs"]
mod tests;
