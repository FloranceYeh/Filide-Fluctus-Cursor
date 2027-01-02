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

pub fn update_quit_signal_path(config_path: &Path, daemon_pid: u32) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(format!("update-quit-{daemon_pid}.signal"))
}

/// Optional commands sent by a desktop owner, independent of its event loop.
#[derive(Debug, Clone, Copy)]
pub enum SettingsCommand {
    Focus,
    ToggleTheme,
    CaptureCursor,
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
    run_gui_with_options(config_path, initial_import, services, commands, None)
}

pub fn run_gui_with_options(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
    services: Arc<dyn PlatformServices>,
    commands: Option<SettingsPoll>,
    daemon_pid: Option<u32>,
) -> eframe::Result<()> {
    #[cfg(target_os = "macos")]
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-macos.rgba");
    #[cfg(not(target_os = "macos"))]
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
    let icon = egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: if cfg!(target_os = "macos") { 128 } else { 32 },
        height: if cfg!(target_os = "macos") { 128 } else { 32 },
    };

    let initial_size = super::pack_io::load_config(&config_path)
        .ok()
        .map(|c| c.resolved_gui_window_size())
        .unwrap_or(cursor_core::Config::DEFAULT_GUI_WINDOW_SIZE);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(initial_size)
        .with_min_inner_size(cursor_core::Config::MIN_GUI_WINDOW_SIZE)
        .with_resizable(true)
        .with_icon(Arc::new(icon))
        .with_transparent(true)
        .with_title("Filide Fluctus Cursor");
    if cfg!(target_os = "macos") {
        // Keep native top-left macOS traffic lights while letting the egui shell
        // fill the full window with a transparent titlebar.
        viewport = viewport
            .with_decorations(true)
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_titlebar_buttons_shown(true);
    } else {
        viewport = viewport.with_decorations(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    #[cfg(windows)]
    let options = {
        let mut options = options;
        // VBoxGL can render egui white as #818181. Use DX12 (including WARP)
        // only on VirtualBox; enabling eframe's wgpu feature changes its default.
        options.renderer = eframe::Renderer::Glow;
        if cursor_platform_win::refresh::primary_display_is_virtualbox() {
            options.renderer = eframe::Renderer::Wgpu;
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) =
                &mut options.wgpu_options.wgpu_setup
            {
                setup.instance_descriptor.backends = wgpu::Backends::DX12;
            }
        }
        options
    };

    eframe::run_native(
        "Filide Fluctus Cursor",
        options,
        Box::new(move |cc| {
            apply_native_window_rounding(cc);
            #[cfg(target_os = "windows")]
            cursor_platform_win::ipc::install_elevated_drop_handler(
                "Filide Fluctus Cursor",
                pending_import_signal_path(&config_path),
            );
            install_filide_font(&cc.egui_ctx);
            let mut app = SettingsApp::with_services_and_daemon(config_path, services, daemon_pid)?;
            app.start_font_download_if_missing(cc.egui_ctx.clone());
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
