use std::path::{Path, PathBuf};
use std::sync::Arc;

use cursor_platform::PlatformServices;
use eframe::egui;

use super::md3_theme::install_filide_font;
use super::native_window::apply_native_window_rounding;
use super::{NavPage, SettingsApp};

/// Shared signal file path used when the running daemon forwards a `.ffcpack`
/// double-click import path to an already-open settings GUI window.
pub fn pending_import_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("pending-import.txt")
}

pub fn capture_status_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("capture-status.signal")
}

pub fn elevate_request_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("request-elevate.signal")
}

/// Optional commands sent by a desktop owner, independent of its event loop.
#[derive(Debug, Clone, Copy)]
pub enum SettingsCommand {
    Focus,
    ToggleTheme,
    Close,
}

pub type SettingsPoll = Box<dyn FnMut() -> Option<SettingsCommand>>;

pub fn run_gui(config_path: PathBuf) -> eframe::Result<()> {
    run_gui_with_import(config_path, None)
}

pub fn run_gui_with_import(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
) -> eframe::Result<()> {
    run_gui_with_services(
        config_path,
        initial_import,
        cursor_platform_desktop::native_services(),
    )
}

/// Inject native services at the application composition boundary.
pub fn run_gui_with_services(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
    services: Arc<dyn PlatformServices>,
) -> eframe::Result<()> {
    run_gui_with_commands(config_path, initial_import, services, None)
}

pub fn run_gui_with_commands(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
    services: Arc<dyn PlatformServices>,
    commands: Option<SettingsPoll>,
) -> eframe::Result<()> {
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
    let icon = egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 32,
        height: 32,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([900.0, 640.0])
            .with_icon(Arc::new(icon))
            .with_decorations(false)
            .with_transparent(true)
            .with_title("Filide Fluctus Cursor"),
        ..Default::default()
    };

    eframe::run_native(
        "Filide Fluctus Cursor",
        options,
        Box::new(move |cc| {
            apply_native_window_rounding(cc);
            install_filide_font(&cc.egui_ctx);
            let mut app = SettingsApp::with_services(config_path, services)?;
            cursor_platform_desktop::configure_gui_window_chrome()
                .map_err(|err| anyhow::anyhow!("could not configure settings window: {err}"))?;
            app.commands = commands;
            if let Some(import_path) = initial_import {
                app.page = NavPage::Appearance;
                app.request_import_dialog(import_path);
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Ok(Box::new(app))
        }),
    )
}
