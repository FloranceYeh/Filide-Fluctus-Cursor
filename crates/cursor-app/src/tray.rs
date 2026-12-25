use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

/// Events emitted by the system tray menu or global hotkey (`Ctrl+Alt+M`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    TogglePause,
    ToggleAutostart,
    ToggleElevation,
    ToggleTheme,
    OpenSettings,
    Quit,
}

#[derive(Debug, Clone, Copy)]
#[allow(clippy::enum_variant_names)]
enum TrayCommand {
    SetPaused(bool),
    SetAutostart(bool),
    SetElevated(bool),
}

/// System tray icon and global hotkey (`Ctrl+Alt+M`) controller.
/// Runs on a dedicated thread so Win32's modal `TrackPopupMenu` loop NEVER blocks
/// `AppRuntime::run_loop()` (preventing frozen overlays and invisible cursors when
/// right-clicking our own tray icon).
pub struct TrayController {
    paused: bool,
    rx: Receiver<TrayEvent>,
    command_tx: Option<mpsc::Sender<TrayCommand>>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self::new(false)
    }
}

impl TrayController {
    #[cfg(windows)]
    pub fn new(autostart_enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("ffc-tray".to_owned())
            .spawn(move || {
                use cursor_platform_win::overlay_win::pump_messages;
                use global_hotkey::hotkey::{Code, HotKey, Modifiers};
                use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
                use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
                use tray_icon::{Icon, TrayIconBuilder};

                let menu = Menu::new();
                let open_settings = MenuItem::new("打开设置", true, None);
                let toggle_pause = MenuItem::new("暂停动画 (Ctrl+Alt+M)", true, None);
                let toggle_autostart = tray_icon::menu::CheckMenuItem::new(
                    "开机时启动",
                    true,
                    autostart_enabled,
                    None,
                );
                let toggle_elevation = tray_icon::menu::CheckMenuItem::new(
                    "以管理员权限运行",
                    true,
                    cursor_platform_win::elevation::is_current_process_elevated(),
                    None,
                );
                let toggle_theme = MenuItem::new("切换明暗主题", true, None);
                let quit = MenuItem::new("退出并还原光标", true, None);

                let open_settings_id = open_settings.id().clone();
                let toggle_pause_id = toggle_pause.id().clone();
                let toggle_autostart_id = toggle_autostart.id().clone();
                let toggle_elevation_id = toggle_elevation.id().clone();
                let toggle_theme_id = toggle_theme.id().clone();
                let quit_id = quit.id().clone();

                let _ = menu.append(&open_settings);
                let _ = menu.append(&toggle_pause);
                let _ = menu.append(&toggle_autostart);
                let _ = menu.append(&toggle_elevation);
                let _ = menu.append(&toggle_theme);
                let _ = menu.append(&PredefinedMenuItem::separator());
                let _ = menu.append(&quit);

                const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
                let icon = match Icon::from_rgba(APP_ICON_RGBA.to_vec(), 32, 32) {
                    Ok(ic) => Some(ic),
                    Err(err) => {
                        tracing::warn!(?err, "failed to load embedded tray icon rgba");
                        None
                    }
                };

                let mut builder = TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_tooltip("Filide Fluctus Cursor");
                if let Some(ic) = icon {
                    builder = builder.with_icon(ic);
                }
                let _tray = match builder.build() {
                    Ok(t) => {
                        tracing::info!("system tray icon created on dedicated thread");
                        Some(t)
                    }
                    Err(err) => {
                        tracing::error!(?err, "failed to create system tray icon");
                        None
                    }
                };

                let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyM);
                let hotkey_id = hotkey.id();
                let hotkey_manager = match GlobalHotKeyManager::new() {
                    Ok(manager) => Some(manager),
                    Err(err) => {
                        tracing::error!(?err, "failed to create global hotkey manager");
                        None
                    }
                };
                let pause_hotkey_id =
                    hotkey_manager
                        .as_ref()
                        .and_then(|manager| match manager.register(hotkey) {
                            Ok(()) => {
                                tracing::info!("registered global pause hotkey Ctrl+Alt+M");
                                Some(hotkey_id)
                            }
                            Err(err) => {
                                tracing::error!(
                                    ?err,
                                    "failed to register global pause hotkey Ctrl+Alt+M"
                                );
                                None
                            }
                        });

                if let Some(pause_hotkey_id) = pause_hotkey_id {
                    let hotkey_tx = tx.clone();
                    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                        if event.id == pause_hotkey_id && event.state == HotKeyState::Pressed {
                            let _ = hotkey_tx.send(TrayEvent::TogglePause);
                        }
                    }));
                }

                loop {
                    if !pump_messages() {
                        let _ = tx.send(TrayEvent::Quit);
                        break;
                    }
                    while let Ok(command) = command_rx.try_recv() {
                        match command {
                            TrayCommand::SetPaused(true) => {
                                toggle_pause.set_text("恢复动画 (Ctrl+Alt+M)");
                            }
                            TrayCommand::SetPaused(false) => {
                                toggle_pause.set_text("暂停动画 (Ctrl+Alt+M)");
                            }
                            TrayCommand::SetAutostart(enabled) => {
                                toggle_autostart.set_checked(enabled);
                            }
                            TrayCommand::SetElevated(enabled) => {
                                toggle_elevation.set_checked(enabled);
                            }
                        }
                    }
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        let ev = if event.id == open_settings_id {
                            Some(TrayEvent::OpenSettings)
                        } else if event.id == toggle_pause_id {
                            Some(TrayEvent::TogglePause)
                        } else if event.id == toggle_autostart_id {
                            Some(TrayEvent::ToggleAutostart)
                        } else if event.id == toggle_elevation_id {
                            Some(TrayEvent::ToggleElevation)
                        } else if event.id == toggle_theme_id {
                            Some(TrayEvent::ToggleTheme)
                        } else if event.id == quit_id {
                            Some(TrayEvent::Quit)
                        } else {
                            None
                        };
                        if let Some(e) = ev {
                            let is_quit = e == TrayEvent::Quit;
                            let _ = tx.send(e);
                            if is_quit {
                                return;
                            }
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(12));
                }
            });

        Self {
            paused: false,
            rx,
            command_tx: Some(command_tx),
        }
    }

    #[cfg(not(windows))]
    pub fn new(_autostart_enabled: bool) -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            paused: false,
            rx,
            command_tx: None,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn toggle_pause(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }

    pub fn set_paused(&self, paused: bool) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetPaused(paused)) {
                tracing::warn!(?err, "failed to update tray pause menu label");
            }
        }
    }

    pub fn set_autostart(&self, enabled: bool) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetAutostart(enabled)) {
                tracing::warn!(?err, "failed to update tray autostart check state");
            }
        }
    }

    pub fn set_elevated(&self, enabled: bool) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetElevated(enabled)) {
                tracing::warn!(?err, "failed to update tray elevation check state");
            }
        }
    }

    /// Non-blocking poll for events forwarded from the dedicated tray thread.
    pub fn poll_event(&self) -> Option<TrayEvent> {
        self.rx.try_recv().ok()
    }
}

/// Launches the companion MD3 settings GUI via the unified executable (`--gui`).
pub fn spawn_settings_gui(config_path: &std::path::Path) -> Option<std::process::Child> {
    spawn_settings_gui_with_import(config_path, None)
}

pub fn spawn_settings_gui_with_import(
    config_path: &std::path::Path,
    import_path: Option<&std::path::Path>,
) -> Option<std::process::Child> {
    let exe = std::env::current_exe().ok()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--gui").arg("--config").arg(config_path);
    if let Some(pack_path) = import_path {
        cmd.arg("--import").arg(pack_path);
    }
    cmd.spawn().ok()
}
