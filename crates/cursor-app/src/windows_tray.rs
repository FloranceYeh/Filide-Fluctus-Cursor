use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use cursor_core::HotkeyConfig;

/// Events emitted by the system tray menu or global hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    TogglePause,
    CaptureFingerprint,
    ToggleExcludeFromCapture,
    ToggleAutostart,
    ToggleElevation,
    ToggleTheme,
    OpenSettings,
    Quit,
}

#[derive(Debug, Clone)]
#[allow(clippy::enum_variant_names)]
enum TrayCommand {
    SetPaused(bool),
    SetExcludeFromCapture(bool),
    SetAutostart(bool),
    SetElevated(bool),
    SetVisible(bool),
    SetHotkeys(HotkeyConfig),
    Shutdown,
}

/// System tray icon and configurable global hotkey controller.
/// Runs on a dedicated thread so Win32's modal `TrackPopupMenu` loop NEVER blocks
/// `AppRuntime::run_loop()` (preventing frozen overlays and invisible cursors when
/// right-clicking our own tray icon).
pub struct TrayController {
    paused: bool,
    rx: Receiver<TrayEvent>,
    command_tx: Option<mpsc::Sender<TrayCommand>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Default for TrayController {
    fn default() -> Self {
        Self::new(false, false, true, HotkeyConfig::default())
    }
}

#[cfg(any(windows, test))]
fn tray_retry_delay(attempt: u32) -> std::time::Duration {
    let secs = match attempt {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 8,
        _ => 15,
    };
    std::time::Duration::from_secs(secs)
}

fn pause_menu_label(paused: bool, hotkey: &str) -> String {
    let base = if paused {
        cursor_core::i18n::t_cur("tray.resume_animation")
    } else {
        cursor_core::i18n::t_cur("tray.pause_animation")
    };
    let trimmed = hotkey.trim();
    if trimmed.is_empty() {
        base.to_owned()
    } else {
        format!("{base} ({trimmed})")
    }
}

fn exclude_capture_menu_label(hotkey: &str) -> String {
    let base = cursor_core::i18n::t_cur("tray.exclude_capture");
    let trimmed = hotkey.trim();
    if trimmed.is_empty() {
        base.to_owned()
    } else {
        format!("{base} ({trimmed})")
    }
}

impl TrayController {
    #[cfg(windows)]
    pub fn new(
        autostart_enabled: bool,
        exclude_from_capture_enabled: bool,
        initial_visible: bool,
        initial_hotkeys: HotkeyConfig,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let (command_tx, command_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("ffc-tray".to_owned())
            .spawn(move || {
                use cursor_platform_win::overlay_win::pump_messages;
                use global_hotkey::hotkey::HotKey;
                use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
                use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
                use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

                let menu = Menu::new();
                let open_settings = MenuItem::new(cursor_core::i18n::t_cur("tray.open_settings"), true, None);
                let toggle_pause = MenuItem::new(
                    pause_menu_label(false, &initial_hotkeys.toggle_pause),
                    true,
                    None,
                );
                let toggle_exclude_capture = tray_icon::menu::CheckMenuItem::new(
                    exclude_capture_menu_label(&initial_hotkeys.toggle_exclude_from_capture),
                    true,
                    exclude_from_capture_enabled,
                    None,
                );
                let toggle_autostart = tray_icon::menu::CheckMenuItem::new(
                    cursor_core::i18n::t_cur("tray.autostart"),
                    true,
                    autostart_enabled,
                    None,
                );
                let toggle_elevation = tray_icon::menu::CheckMenuItem::new(
                    cursor_core::i18n::t_cur("tray.run_as_admin"),
                    true,
                    cursor_platform_win::elevation::is_current_process_elevated(),
                    None,
                );
                let toggle_theme = MenuItem::new(cursor_core::i18n::t_cur("tray.toggle_theme"), true, None);
                let quit = MenuItem::new(cursor_core::i18n::t_cur("tray.quit_and_restore"), true, None);

                let open_settings_id = open_settings.id().clone();
                let toggle_pause_id = toggle_pause.id().clone();
                let toggle_exclude_capture_id = toggle_exclude_capture.id().clone();
                let toggle_autostart_id = toggle_autostart.id().clone();
                let toggle_elevation_id = toggle_elevation.id().clone();
                let toggle_theme_id = toggle_theme.id().clone();
                let quit_id = quit.id().clone();

                let _ = menu.append(&open_settings);
                let _ = menu.append(&toggle_pause);
                let _ = menu.append(&toggle_exclude_capture);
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

                let mut current_visible = initial_visible;
                let build_tray_icon = |menu: &Menu, icon: Option<&Icon>, visible: bool| {
                    let mut builder = TrayIconBuilder::new()
                        .with_menu(Box::new(menu.clone()))
                        // Opening the menu on the first press would consume the double click.
                        .with_menu_on_left_click(false)
                        .with_tooltip("Filide Fluctus Cursor");
                    if let Some(ic) = icon {
                        builder = builder.with_icon(ic.clone());
                    }
                    builder.build().inspect(|t| {
                        let _ = t.set_visible(visible);
                    })
                };
                let mut retry_attempt: u32 = 0;
                let mut next_retry_at: Option<std::time::Instant> = None;
                let mut tray_icon = match build_tray_icon(&menu, icon.as_ref(), current_visible) {
                    Ok(t) => {
                        tracing::info!(visible = current_visible, "system tray icon created on dedicated thread");
                        Some(t)
                    }
                    Err(err) => {
                        let delay = tray_retry_delay(retry_attempt);
                        retry_attempt = retry_attempt.saturating_add(1);
                        next_retry_at = Some(std::time::Instant::now() + delay);
                        tracing::error!(
                            ?err,
                            retry_in_ms = delay.as_millis() as u64,
                            "failed to create system tray icon; will retry"
                        );
                        None
                    }
                };

                use std::sync::atomic::{AtomicU32, Ordering};
                use std::sync::Arc;

                let hotkey_manager = match GlobalHotKeyManager::new() {
                    Ok(manager) => Some(manager),
                    Err(err) => {
                        tracing::error!(?err, "failed to create global hotkey manager");
                        None
                    }
                };
                let pause_id_slot = Arc::new(AtomicU32::new(0));
                let capture_id_slot = Arc::new(AtomicU32::new(0));
                let exclude_capture_id_slot = Arc::new(AtomicU32::new(0));
                let open_gui_id_slot = Arc::new(AtomicU32::new(0));
                let mut registered_pause: Option<HotKey> = None;
                let mut registered_capture: Option<HotKey> = None;
                let mut registered_exclude_capture: Option<HotKey> = None;
                let mut registered_open_gui: Option<HotKey> = None;
                let mut current_pause_label = initial_hotkeys.toggle_pause.clone();
                let mut current_paused = false;

                let apply_hotkeys = |manager: Option<&GlobalHotKeyManager>,
                                     cfg: &HotkeyConfig,
                                     reg_pause: &mut Option<HotKey>,
                                     reg_capture: &mut Option<HotKey>,
                                     reg_exclude_capture: &mut Option<HotKey>,
                                     reg_open_gui: &mut Option<HotKey>| {
                    let Some(manager) = manager else {
                        return;
                    };
                    if let Some(old) = reg_pause.take() {
                        let _ = manager.unregister(old);
                    }
                    if let Some(old) = reg_capture.take() {
                        let _ = manager.unregister(old);
                    }
                    if let Some(old) = reg_exclude_capture.take() {
                        let _ = manager.unregister(old);
                    }
                    if let Some(old) = reg_open_gui.take() {
                        let _ = manager.unregister(old);
                    }
                    pause_id_slot.store(0, Ordering::Release);
                    capture_id_slot.store(0, Ordering::Release);
                    exclude_capture_id_slot.store(0, Ordering::Release);
                    open_gui_id_slot.store(0, Ordering::Release);

                    if let Some(hk) = parse_global_hotkey(&cfg.toggle_pause) {
                        match manager.register(hk) {
                            Ok(()) => {
                                pause_id_slot.store(hk.id(), Ordering::Release);
                                *reg_pause = Some(hk);
                                tracing::info!(hotkey = %cfg.toggle_pause, "registered global pause hotkey");
                            }
                            Err(err) => {
                                tracing::warn!(?err, hotkey = %cfg.toggle_pause, "failed to register pause hotkey");
                            }
                        }
                    }
                    if !cfg.capture_fingerprint.trim().is_empty() {
                        if let Some(hk) = parse_global_hotkey(&cfg.capture_fingerprint) {
                            if reg_pause.map(|p| p.id()) == Some(hk.id()) {
                                tracing::warn!(hotkey = %cfg.capture_fingerprint, "capture hotkey conflicts with pause hotkey");
                            } else {
                                match manager.register(hk) {
                                    Ok(()) => {
                                        capture_id_slot.store(hk.id(), Ordering::Release);
                                        *reg_capture = Some(hk);
                                        tracing::info!(hotkey = %cfg.capture_fingerprint, "registered global capture fingerprint hotkey");
                                    }
                                    Err(err) => {
                                        tracing::warn!(?err, hotkey = %cfg.capture_fingerprint, "failed to register capture fingerprint hotkey");
                                    }
                                }
                            }
                        } else {
                            tracing::warn!(hotkey = %cfg.capture_fingerprint, "could not parse capture fingerprint hotkey");
                        }
                    }
                    if !cfg.toggle_exclude_from_capture.trim().is_empty() {
                        if let Some(hk) = parse_global_hotkey(&cfg.toggle_exclude_from_capture) {
                            if reg_pause.map(|p| p.id()) == Some(hk.id())
                                || reg_capture.map(|p| p.id()) == Some(hk.id())
                            {
                                tracing::warn!(hotkey = %cfg.toggle_exclude_from_capture, "exclude-from-capture hotkey conflicts with another hotkey");
                            } else {
                                match manager.register(hk) {
                                    Ok(()) => {
                                        exclude_capture_id_slot.store(hk.id(), Ordering::Release);
                                        *reg_exclude_capture = Some(hk);
                                        tracing::info!(hotkey = %cfg.toggle_exclude_from_capture, "registered global exclude-from-capture hotkey");
                                    }
                                    Err(err) => {
                                        tracing::warn!(?err, hotkey = %cfg.toggle_exclude_from_capture, "failed to register exclude-from-capture hotkey");
                                    }
                                }
                            }
                        } else {
                            tracing::warn!(hotkey = %cfg.toggle_exclude_from_capture, "could not parse exclude-from-capture hotkey");
                        }
                    }
                    if !cfg.open_gui.trim().is_empty() {
                        if let Some(hk) = parse_global_hotkey(&cfg.open_gui) {
                            if reg_pause.map(|p| p.id()) == Some(hk.id())
                                || reg_capture.map(|p| p.id()) == Some(hk.id())
                                || reg_exclude_capture.map(|p| p.id()) == Some(hk.id())
                            {
                                tracing::warn!(hotkey = %cfg.open_gui, "open-gui hotkey conflicts with another hotkey");
                            } else {
                                match manager.register(hk) {
                                    Ok(()) => {
                                        open_gui_id_slot.store(hk.id(), Ordering::Release);
                                        *reg_open_gui = Some(hk);
                                        tracing::info!(hotkey = %cfg.open_gui, "registered global open-gui hotkey");
                                    }
                                    Err(err) => {
                                        tracing::warn!(?err, hotkey = %cfg.open_gui, "failed to register open-gui hotkey");
                                    }
                                }
                            }
                        } else {
                            tracing::warn!(hotkey = %cfg.open_gui, "could not parse open-gui hotkey");
                        }
                    }
                };

                apply_hotkeys(
                    hotkey_manager.as_ref(),
                    &initial_hotkeys,
                    &mut registered_pause,
                    &mut registered_capture,
                    &mut registered_exclude_capture,
                    &mut registered_open_gui,
                );

                {
                    let hotkey_tx = tx.clone();
                    let p_slot = Arc::clone(&pause_id_slot);
                    let c_slot = Arc::clone(&capture_id_slot);
                    let e_slot = Arc::clone(&exclude_capture_id_slot);
                    let g_slot = Arc::clone(&open_gui_id_slot);
                    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                        if event.state != HotKeyState::Pressed {
                            return;
                        }
                        let pid = p_slot.load(Ordering::Acquire);
                        let cid = c_slot.load(Ordering::Acquire);
                        let eid = e_slot.load(Ordering::Acquire);
                        let gid = g_slot.load(Ordering::Acquire);
                        if pid != 0 && event.id == pid {
                            let _ = hotkey_tx.send(TrayEvent::TogglePause);
                        } else if cid != 0 && event.id == cid {
                            let _ = hotkey_tx.send(TrayEvent::CaptureFingerprint);
                        } else if eid != 0 && event.id == eid {
                            let _ = hotkey_tx.send(TrayEvent::ToggleExcludeFromCapture);
                        } else if gid != 0 && event.id == gid {
                            let _ = hotkey_tx.send(TrayEvent::OpenSettings);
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
                            TrayCommand::SetPaused(paused) => {
                                current_paused = paused;
                                toggle_pause.set_text(pause_menu_label(
                                    current_paused,
                                    &current_pause_label,
                                ));
                            }
                            TrayCommand::SetExcludeFromCapture(enabled) => {
                                toggle_exclude_capture.set_checked(enabled);
                            }
                            TrayCommand::SetAutostart(enabled) => {
                                toggle_autostart.set_checked(enabled);
                            }
                            TrayCommand::SetElevated(enabled) => {
                                toggle_elevation.set_checked(enabled);
                            }
                            TrayCommand::SetVisible(visible) => {
                                current_visible = visible;
                                if let Some(ic) = tray_icon.as_ref() {
                                    let _ = ic.set_visible(visible);
                                }
                            }
                            TrayCommand::SetHotkeys(cfg) => {
                                current_pause_label = cfg.toggle_pause.clone();
                                toggle_pause.set_text(pause_menu_label(
                                    current_paused,
                                    &current_pause_label,
                                ));
                                toggle_exclude_capture.set_text(exclude_capture_menu_label(
                                    &cfg.toggle_exclude_from_capture,
                                ));
                                apply_hotkeys(
                                    hotkey_manager.as_ref(),
                                    &cfg,
                                    &mut registered_pause,
                                    &mut registered_capture,
                                    &mut registered_exclude_capture,
                                    &mut registered_open_gui,
                                );
                            }
                            TrayCommand::Shutdown => {
                                return;
                            }
                        }
                    }
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        if let Some(action) = tray_icon.as_ref().and_then(|icon| icon_action(icon.id(), &event)) {
                            let _ = tx.send(action);
                        }
                    }
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        let ev = if event.id == open_settings_id {
                            Some(TrayEvent::OpenSettings)
                        } else if event.id == toggle_pause_id {
                            Some(TrayEvent::TogglePause)
                        } else if event.id == toggle_exclude_capture_id {
                            Some(TrayEvent::ToggleExcludeFromCapture)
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
                    if tray_icon.is_none() {
                        if let Some(at) = next_retry_at {
                            if std::time::Instant::now() >= at {
                                match build_tray_icon(&menu, icon.as_ref(), current_visible) {
                                    Ok(t) => {
                                        tracing::info!(
                                            visible = current_visible,
                                            attempts = retry_attempt,
                                            "system tray icon created after retry"
                                        );
                                        tray_icon = Some(t);
                                        next_retry_at = None;
                                    }
                                    Err(err) => {
                                        let delay = tray_retry_delay(retry_attempt);
                                        if retry_attempt <= 5 || retry_attempt % 4 == 0 {
                                            tracing::warn!(
                                                ?err,
                                                attempt = retry_attempt,
                                                retry_in_ms = delay.as_millis() as u64,
                                                "retrying system tray icon creation failed"
                                            );
                                        }
                                        retry_attempt = retry_attempt.saturating_add(1);
                                        next_retry_at = Some(std::time::Instant::now() + delay);
                                    }
                                }
                            }
                        }
                    }
                    thread::sleep(std::time::Duration::from_millis(12));
                }
            })
            .ok();

        Self {
            paused: false,
            rx,
            command_tx: Some(command_tx),
            thread,
        }
    }

    #[cfg(not(windows))]
    pub fn new(
        _autostart_enabled: bool,
        _exclude_from_capture_enabled: bool,
        _initial_visible: bool,
        _initial_hotkeys: HotkeyConfig,
    ) -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            paused: false,
            rx,
            command_tx: None,
            thread: None,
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

    pub fn set_exclude_from_capture(&self, enabled: bool) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetExcludeFromCapture(enabled)) {
                tracing::warn!(?err, "failed to update tray capture-exclude check state");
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

    pub fn set_visible(&self, visible: bool) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetVisible(visible)) {
                tracing::warn!(?err, "failed to update tray icon visibility");
            }
        }
    }

    pub fn set_hotkeys(&self, hotkeys: HotkeyConfig) {
        if let Some(command_tx) = &self.command_tx {
            if let Err(err) = command_tx.send(TrayCommand::SetHotkeys(hotkeys)) {
                tracing::warn!(?err, "failed to update global hotkeys");
            }
        }
    }

    /// Non-blocking poll for events forwarded from the dedicated tray thread.
    pub fn poll_event(&self) -> Option<TrayEvent> {
        self.rx.try_recv().ok()
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        if let Some(tx) = self.command_tx.take() {
            let _ = tx.send(TrayCommand::Shutdown);
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

pub(crate) fn icon_action(
    own_id: &tray_icon::TrayIconId,
    event: &tray_icon::TrayIconEvent,
) -> Option<TrayEvent> {
    match event {
        tray_icon::TrayIconEvent::DoubleClick {
            id,
            button: tray_icon::MouseButton::Left,
            ..
        } if id == own_id => Some(TrayEvent::OpenSettings),
        _ => None,
    }
}

/// Called after pruning exited children. Reuse a minimized or obscured settings window.
pub fn open_or_focus_settings(
    config_path: &std::path::Path,
    children: &mut Vec<std::process::Child>,
) {
    if children.is_empty() {
        if let Some(child) = spawn_settings_gui_with_import(config_path, None) {
            children.push(child);
        }
    } else {
        cursor_platform_win::ipc::focus_window_by_title("Filide Fluctus Cursor");
    }
}

pub fn spawn_settings_gui_with_import(
    config_path: &std::path::Path,
    import_path: Option<&std::path::Path>,
) -> Option<std::process::Child> {
    let exe = std::env::current_exe().ok()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--gui")
        .arg("--config")
        .arg(config_path)
        .arg("--daemon-pid")
        .arg(std::process::id().to_string());
    if let Some(pack_path) = import_path {
        cmd.arg("--import").arg(pack_path);
    }
    cmd.spawn().ok()
}

#[cfg(windows)]
fn parse_global_hotkey(spec: &str) -> Option<global_hotkey::hotkey::HotKey> {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};

    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = Modifiers::empty();
    let mut code: Option<Code> = None;

    for part in trimmed.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods |= Modifiers::CONTROL,
            "ALT" => mods |= Modifiers::ALT,
            "SHIFT" => mods |= Modifiers::SHIFT,
            "WIN" | "SUPER" | "META" => mods |= Modifiers::SUPER,
            key => {
                code = Some(match key {
                    "A" => Code::KeyA,
                    "B" => Code::KeyB,
                    "C" => Code::KeyC,
                    "D" => Code::KeyD,
                    "E" => Code::KeyE,
                    "F" => Code::KeyF,
                    "G" => Code::KeyG,
                    "H" => Code::KeyH,
                    "I" => Code::KeyI,
                    "J" => Code::KeyJ,
                    "K" => Code::KeyK,
                    "L" => Code::KeyL,
                    "M" => Code::KeyM,
                    "N" => Code::KeyN,
                    "O" => Code::KeyO,
                    "P" => Code::KeyP,
                    "Q" => Code::KeyQ,
                    "R" => Code::KeyR,
                    "S" => Code::KeyS,
                    "T" => Code::KeyT,
                    "U" => Code::KeyU,
                    "V" => Code::KeyV,
                    "W" => Code::KeyW,
                    "X" => Code::KeyX,
                    "Y" => Code::KeyY,
                    "Z" => Code::KeyZ,
                    "0" => Code::Digit0,
                    "1" => Code::Digit1,
                    "2" => Code::Digit2,
                    "3" => Code::Digit3,
                    "4" => Code::Digit4,
                    "5" => Code::Digit5,
                    "6" => Code::Digit6,
                    "7" => Code::Digit7,
                    "8" => Code::Digit8,
                    "9" => Code::Digit9,
                    "F1" => Code::F1,
                    "F2" => Code::F2,
                    "F3" => Code::F3,
                    "F4" => Code::F4,
                    "F5" => Code::F5,
                    "F6" => Code::F6,
                    "F7" => Code::F7,
                    "F8" => Code::F8,
                    "F9" => Code::F9,
                    "F10" => Code::F10,
                    "F11" => Code::F11,
                    "F12" => Code::F12,
                    "SPACE" => Code::Space,
                    "TAB" => Code::Tab,
                    "INSERT" | "INS" => Code::Insert,
                    "DELETE" | "DEL" => Code::Delete,
                    "HOME" => Code::Home,
                    "END" => Code::End,
                    "PAGEUP" | "PGUP" => Code::PageUp,
                    "PAGEDOWN" | "PGDN" => Code::PageDown,
                    "UP" => Code::ArrowUp,
                    "DOWN" => Code::ArrowDown,
                    "LEFT" => Code::ArrowLeft,
                    "RIGHT" => Code::ArrowRight,
                    _ => return None,
                });
            }
        }
    }

    let key_code = code?;
    let opt_mods = if mods.is_empty() { None } else { Some(mods) };
    Some(HotKey::new(opt_mods, key_code))
}

#[test]
fn only_own_left_double_click_opens_settings() {
    use tray_icon::{MouseButton, TrayIconEvent, TrayIconId};
    let id = TrayIconId::new("cursor");
    let double = |button| TrayIconEvent::DoubleClick {
        id: id.clone(),
        position: Default::default(),
        rect: Default::default(),
        button,
    };
    let single = TrayIconEvent::Click {
        id: id.clone(),
        position: Default::default(),
        rect: Default::default(),
        button: MouseButton::Left,
        button_state: tray_icon::MouseButtonState::Up,
    };
    assert_eq!(icon_action(&id, &single), None);
    assert_eq!(icon_action(&id, &double(MouseButton::Right)), None);
    assert_eq!(
        icon_action(&TrayIconId::new("other"), &double(MouseButton::Left)),
        None
    );
    assert_eq!(
        icon_action(&id, &double(MouseButton::Left)),
        Some(TrayEvent::OpenSettings)
    );
}

#[test]
fn tray_retry_delay_backs_off_and_caps() {
    assert_eq!(tray_retry_delay(0).as_secs(), 1);
    assert_eq!(tray_retry_delay(1).as_secs(), 2);
    assert_eq!(tray_retry_delay(2).as_secs(), 4);
    assert_eq!(tray_retry_delay(3).as_secs(), 8);
    assert_eq!(tray_retry_delay(4).as_secs(), 15);
    assert_eq!(tray_retry_delay(10).as_secs(), 15);
}
