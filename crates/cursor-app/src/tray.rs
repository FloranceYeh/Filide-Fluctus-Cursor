use std::process::Command;

/// Events emitted by the system tray menu or global hotkey (`Ctrl+Alt+M`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    TogglePause,
    ToggleTheme,
    OpenSettings,
    Quit,
}

/// System tray icon and global hotkey (`Ctrl+Alt+M`) controller.
pub struct TrayController {
    paused: bool,
    #[cfg(windows)]
    _tray: Option<tray_icon::TrayIcon>,
    #[cfg(windows)]
    open_settings_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    toggle_pause_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    toggle_theme_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    quit_id: Option<tray_icon::menu::MenuId>,
    #[cfg(windows)]
    _hotkey_manager: Option<global_hotkey::GlobalHotKeyManager>,
    #[cfg(windows)]
    pause_hotkey_id: Option<u32>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayController {
    #[cfg(windows)]
    pub fn new() -> Self {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        use global_hotkey::GlobalHotKeyManager;
        use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
        use tray_icon::{Icon, TrayIconBuilder};

        let menu = Menu::new();
        let open_settings = MenuItem::new("打开设置 (MD3)", true, None);
        let toggle_pause = MenuItem::new("暂停 / 恢复 (Ctrl+Alt+M)", true, None);
        let toggle_theme = MenuItem::new("切换明暗主题", true, None);
        let quit = MenuItem::new("退出并还原光标", true, None);

        let _ = menu.append(&open_settings);
        let _ = menu.append(&toggle_pause);
        let _ = menu.append(&toggle_theme);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit);

        // 16x16 aurora-green dot fallback icon so no external .ico file is required to start.
        let mut rgba = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16i32 {
            for x in 0..16i32 {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= 5.5 {
                    rgba.extend_from_slice(&[5, 150, 105, 255]); // #059669
                } else if dist <= 7.0 {
                    rgba.extend_from_slice(&[15, 30, 50, 255]); // #0F1E32 ring
                } else {
                    rgba.extend_from_slice(&[0, 0, 0, 0]);
                }
            }
        }
        let icon = Icon::from_rgba(rgba, 16, 16).ok();

        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Filide Fluctus Cursor");
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }
        let tray = builder.build().ok();

        let hotkey = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyM);
        let hotkey_id = hotkey.id();
        let manager = GlobalHotKeyManager::new().ok();
        let registered = manager
            .as_ref()
            .is_some_and(|m| m.register(hotkey).is_ok());

        Self {
            paused: false,
            _tray: tray,
            open_settings_id: Some(open_settings.id().clone()),
            toggle_pause_id: Some(toggle_pause.id().clone()),
            toggle_theme_id: Some(toggle_theme.id().clone()),
            quit_id: Some(quit.id().clone()),
            _hotkey_manager: manager,
            pause_hotkey_id: registered.then_some(hotkey_id),
        }
    }

    #[cfg(not(windows))]
    pub fn new() -> Self {
        Self { paused: false }
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn toggle_pause(&mut self) -> bool {
        self.paused = !self.paused;
        self.paused
    }

    /// Non-blocking poll for tray menu clicks and `Ctrl+Alt+M` hotkey presses.
    #[cfg(windows)]
    pub fn poll_event(&self) -> Option<TrayEvent> {
        if let Ok(event) = global_hotkey::GlobalHotKeyEvent::receiver().try_recv() {
            if Some(event.id) == self.pause_hotkey_id {
                return Some(TrayEvent::TogglePause);
            }
        }
        if let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
            if self.open_settings_id.as_ref() == Some(&event.id) {
                return Some(TrayEvent::OpenSettings);
            }
            if self.toggle_pause_id.as_ref() == Some(&event.id) {
                return Some(TrayEvent::TogglePause);
            }
            if self.toggle_theme_id.as_ref() == Some(&event.id) {
                return Some(TrayEvent::ToggleTheme);
            }
            if self.quit_id.as_ref() == Some(&event.id) {
                return Some(TrayEvent::Quit);
            }
        }
        None
    }

    #[cfg(not(windows))]
    pub fn poll_event(&self) -> Option<TrayEvent> {
        None
    }
}

/// Launches the companion `cursor-gui` MD3 settings window alongside the current executable.
pub fn spawn_settings_gui(config_path: &std::path::Path) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let gui_name = if cfg!(windows) {
        "cursor-gui.exe"
    } else {
        "cursor-gui"
    };
    let Some(gui_path) = exe.parent().map(|d| d.join(gui_name)) else {
        return;
    };
    if !gui_path.exists() {
        tracing::warn!(path = %gui_path.display(), "cursor-gui binary not found next to cursor-app");
        return;
    }
    let _ = Command::new(gui_path).arg(config_path).spawn();
}
