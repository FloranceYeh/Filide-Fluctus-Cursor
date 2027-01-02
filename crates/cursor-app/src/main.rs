#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod linux_runtime;
mod logging;
#[cfg(target_os = "macos")]
mod macos_runtime;
#[cfg(target_os = "macos")]
mod macos_session;
mod settings;
mod updater_apply;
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
    ApplyUpdate(updater_apply::ApplyUpdateArgs),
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
        daemon_pid: Option<u32>,
    },
    Gui {
        config: Option<String>,
        import: Option<PathBuf>,
        daemon_pid: Option<u32>,
    },
    #[cfg(target_os = "macos")]
    MacMenu {
        config: Option<String>,
    },
    #[cfg(target_os = "linux")]
    LinuxX11Prototype {
        config: Option<String>,
    },
    #[cfg(target_os = "linux")]
    LinuxX11Runtime {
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
                ext.eq_ignore_ascii_case("ffcpack")
                    || ext.eq_ignore_ascii_case("ffmpack")
                    || ext.eq_ignore_ascii_case("ffapack")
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
    args.iter().any(|a| a == "--gui")
        || (cfg!(any(target_os = "macos", target_os = "linux")) && importing)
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
    if args.iter().any(|a| a == "--apply-update") {
        return Ok(LaunchMode::ApplyUpdate(
            updater_apply::parse_apply_update_args(args)?,
        ));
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
    let daemon_pid = parse_arg(args, "--daemon-pid").and_then(|s| s.parse::<u32>().ok());
    #[cfg(target_os = "macos")]
    if args.get(1).is_some_and(|arg| arg == "--macos-settings") {
        return Ok(LaunchMode::MacSettings {
            config: parse_arg(args, "--config"),
            daemon_pid,
        });
    }
    if should_open_gui(args, import.is_some()) {
        return Ok(LaunchMode::Gui {
            config: parse_arg(args, "--config"),
            import,
            daemon_pid,
        });
    }
    #[cfg(target_os = "macos")]
    if menu_launch(args) {
        return Ok(LaunchMode::MacMenu {
            config: parse_arg(args, "--config"),
        });
    }
    #[cfg(target_os = "linux")]
    if args.iter().any(|a| a == "--linux-x11-prototype") {
        return Ok(LaunchMode::LinuxX11Prototype {
            config: parse_arg(args, "--config"),
        });
    }
    #[cfg(target_os = "linux")]
    if args.iter().any(|a| a == "--linux-x11-runtime") {
        return Ok(LaunchMode::LinuxX11Runtime {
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
        LaunchMode::ApplyUpdate(update_args) => {
            logging::init();
            updater_apply::run_apply_update(update_args)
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
        LaunchMode::MacSettings { config, daemon_pid } => {
            macos_session::accept()?;
            logging::init();
            updater_apply::cleanup_stale_update_artifacts();
            let path = resolve_config_path(config);
            cursor_platform_desktop::prepare_gui_process()
                .map_err(|err| anyhow::anyhow!("could not activate settings GUI: {err}"))?;
            cursor_gui::run_gui_with_options(
                path,
                None,
                services,
                Some(Box::new(macos_session::settings_command)),
                daemon_pid,
            )
            .map_err(|err| anyhow::anyhow!("settings GUI failed: {err}"))
        }
        LaunchMode::Gui {
            config,
            import,
            daemon_pid,
        } => {
            #[cfg(windows)]
            {
                if cursor_platform_win::elevation::is_current_process_low_integrity() {
                    let exe = std::env::current_exe().unwrap_or_default();
                    cursor_platform_win::elevation::show_low_integrity_warning(&exe);
                    return Ok(());
                }
                cursor_platform_win::ipc::allow_elevated_drag_drop();
            }
            logging::init();
            updater_apply::cleanup_stale_update_artifacts();
            let path = resolve_config_path(config);
            #[cfg(target_os = "linux")]
            let commands: Option<cursor_gui::SettingsPoll> = {
                use cursor_platform_linux::single_instance::{
                    GuiInstanceOutcome, GuiIpcCommand, GuiSingleInstance,
                };
                match GuiSingleInstance::acquire_default(import.as_deref()) {
                    Ok(GuiInstanceOutcome::ForwardedToExisting) => {
                        tracing::info!(
                            "forwarded settings GUI request to already-running instance"
                        );
                        return Ok(());
                    }
                    Ok(GuiInstanceOutcome::Primary(instance)) => {
                        let signal_config = path.clone();
                        Some(Box::new(move || match instance.poll_command() {
                            Some(GuiIpcCommand::Focus) => Some(cursor_gui::SettingsCommand::Focus),
                            Some(GuiIpcCommand::Import(import_path)) => {
                                let signal = cursor_gui::pending_import_signal_path(&signal_config);
                                if let Some(parent) = signal.parent() {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                if let Err(err) = std::fs::write(
                                    &signal,
                                    import_path.to_string_lossy().as_bytes(),
                                ) {
                                    tracing::warn!(
                                        ?err,
                                        "failed to write pending import signal for GUI"
                                    );
                                }
                                Some(cursor_gui::SettingsCommand::Focus)
                            }
                            None => None,
                        }))
                    }
                    Err(err) => {
                        tracing::warn!(?err, "could not acquire Linux GUI single-instance lock");
                        None
                    }
                }
            };
            #[cfg(not(target_os = "linux"))]
            let commands: Option<cursor_gui::SettingsPoll> = None;
            cursor_platform_desktop::prepare_gui_process()
                .map_err(|err| anyhow::anyhow!("could not activate settings GUI: {err}"))?;
            cursor_gui::run_gui_with_options(path, import, services, commands, daemon_pid)
                .map_err(|err| anyhow::anyhow!("settings GUI failed: {err}"))
        }
        #[cfg(target_os = "macos")]
        LaunchMode::MacMenu { config } => {
            logging::init();
            updater_apply::cleanup_stale_update_artifacts();
            let path = resolve_config_path(config);
            macos_session::run(path)
        }
        #[cfg(target_os = "linux")]
        LaunchMode::LinuxX11Prototype { config } => {
            logging::init();
            let path = resolve_config_path(config);
            let seconds = linux_runtime::parse_seconds(&args)?;
            linux_runtime::run_x11(path, Some(seconds))
        }
        #[cfg(target_os = "linux")]
        LaunchMode::LinuxX11Runtime { config } => {
            logging::init();
            let path = resolve_config_path(config);
            linux_runtime::run_x11(path, None)
        }
        #[cfg(windows)]
        LaunchMode::Windows { import } => {
            updater_apply::cleanup_stale_update_artifacts();
            windows::run(&args, import)
        }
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
