use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use cursor_core::{
    resolve_display_mode, ButtonAction, Config, CursorDisplayMode, CursorKind,
    FramePacer, GestureButton, MotionRegistry, MotionSample, MotionStyle, PaceMode, PointerFinder, PointerGestureDetector, ScrollSpinner, SlotPlayer, Spring1D,
    ThemeVariant,
    TransitionAnimator, VisualInertia,
};
use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
use cursor_platform_win::fingerprint_store::{
    custom_fingerprints_path, CustomFingerprintEntry, FingerprintConfigFile, FingerprintFileWatcher,
};
use cursor_platform_win::ipc::{focus_window_by_title, ImportPipeServer};
use cursor_platform_win::overlay_win::{pump_messages, OverlayWindow};
use cursor_platform_win::shell_guard::ShellGuard;
use cursor_platform_win::system_cursor::{StaticCursorImage, SystemCursorHider, SystemCursorLease};
use cursor_platform_win::timer::HighResTimerGuard;
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{CursorRenderer, FrameTransform, RigVectorRenderer};

use crate::settings::{save_config, ConfigWatcher};
use crate::tray::{spawn_settings_gui, spawn_settings_gui_with_import, TrayController, TrayEvent};

const OVERLAY_SIZE: u32 = 384;

pub struct AppRuntime {
    config: Config,
    config_watcher: ConfigWatcher,
    fingerprint_watcher: FingerprintFileWatcher,
    tracker: CursorTracker,
    shell_guard: ShellGuard,
    overlay: OverlayWindow,
    cursor_lease: SystemCursorLease,
    extended_hider: SystemCursorHider,
    timer: HighResTimerGuard,
    pacer: FramePacer,
    inertia: VisualInertia,
    heading_angle: f32,
    heading_vel: f32,
    left_spring: Spring1D,
    middle_spring: Spring1D,
    right_spring: Spring1D,
    finder: PointerFinder,
    transition: TransitionAnimator,
    scroll_spinner: ScrollSpinner,
    scroll_return_pending: bool,
    switch_player: SlotPlayer,
    click_left_player: SlotPlayer,
    click_middle_player: SlotPlayer,
    click_right_player: SlotPlayer,
    double_click_left_player: SlotPlayer,
    double_click_right_player: SlotPlayer,
    double_click_middle_player: SlotPlayer,
    long_press_left_player: SlotPlayer,
    long_press_right_player: SlotPlayer,
    long_press_middle_player: SlotPlayer,
    gesture_detector: PointerGestureDetector,
    scroll_player: SlotPlayer,
    prev_left_down: bool,
    prev_middle_down: bool,
    prev_right_down: bool,
    last_kind: CursorKind,
    renderer: RigVectorRenderer,
    motion_registry: MotionRegistry,
    dpi_scale: f32,
    tray: TrayController,
    gui_children: Vec<std::process::Child>,
    import_ipc: ImportPipeServer,
    last_mode: Option<CursorDisplayMode>,
    last_topmost_sec: f64,
    last_config_poll_sec: f64,
    applied_static_revision: u64,
    synced_static_cursors: Option<Vec<StaticCursorImage>>,
    native_cursors_blank: bool,
}

impl AppRuntime {
    pub fn new(config: Config, config_path: PathBuf) -> Result<Self> {
        sync_startup_registration(config.launch_on_startup, &config_path);
        sync_file_association(config.associate_ffcpack);
        sync_motion_file_association(config.associate_ffmpack);
        let pacer = FramePacer::new(config.idle_sleep_after_ms);
        let finder = PointerFinder::new(
            config.finder.window_ms as f64 / 1000.0,
            config.finder.required_reversals,
        );
        let mut overlay = OverlayWindow::new(OVERLAY_SIZE, OVERLAY_SIZE)?;
        if config.exclude_from_capture {
            if let Err(err) = overlay.set_exclude_from_capture(true) {
                tracing::warn!(
                    ?err,
                    "failed to exclude overlay window from screen capture"
                );
            }
        }
        let mut renderer = RigVectorRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE, config.theme)?;
        let cursor_paths = config.active_cursor_pack_paths();
        apply_packs_to_renderer(&mut renderer, &cursor_paths);
        let motion_paths = config.active_motion_pack_paths();
        let motion_registry = load_motion_registry_paths(&motion_paths);
        renderer.set_seed_color(config.cursor_seed_color);
        let dpi_scale = (cursor_platform_win::dpi::system_dpi() as f32 / 96.0).clamp(1.0, 4.0);
        renderer.set_base_scale(dpi_scale * config.cursor_size_scale);
        tracing::info!(theme = ?config.theme, "initialized exact code-generated RigVectorRenderer");

        let backup_path = default_backup_path();
        let session_id = format!("pid-{}", std::process::id());
        spawn_recovery_guard(&backup_path, &session_id);
        let cursor_lease = SystemCursorLease::new(backup_path, session_id);
        let tray = TrayController::new(config.launch_on_startup, config.hotkeys.clone());
        let _ = pump_messages();

        let fp_path = custom_fingerprints_path(&config_path);
        let fp_cfg = FingerprintConfigFile::load(&fp_path);
        let mut tracker = CursorTracker::new();
        tracker.set_fingerprint_registry(fp_cfg.build_registry());
        let fingerprint_watcher = FingerprintFileWatcher::new(fp_path);

        let mut shell_guard = ShellGuard::new();
        shell_guard.set_class_overrides(
            &config.extra_protected_shell_classes,
            &config.disabled_protected_shell_classes,
        );
        let mut runtime = Self {
            config,
            config_watcher: ConfigWatcher::new(config_path),
            fingerprint_watcher,
            tracker,
            shell_guard,
            overlay,
            cursor_lease,
            extended_hider: SystemCursorHider::new(),
            timer: HighResTimerGuard::default(),
            pacer,
            inertia: VisualInertia::default(),
            heading_angle: 0.0,
            heading_vel: 0.0,
            left_spring: Spring1D::new(0.0),
            middle_spring: Spring1D::new(0.0),
            right_spring: Spring1D::new(0.0),
            finder,
            transition: TransitionAnimator::new(CursorKind::Normal),
            scroll_spinner: ScrollSpinner::default(),
            scroll_return_pending: false,
            switch_player: SlotPlayer::default(),
            click_left_player: SlotPlayer::default(),
            click_middle_player: SlotPlayer::default(),
            click_right_player: SlotPlayer::default(),
            double_click_left_player: SlotPlayer::default(),
            double_click_right_player: SlotPlayer::default(),
            double_click_middle_player: SlotPlayer::default(),
            long_press_left_player: SlotPlayer::default(),
            long_press_right_player: SlotPlayer::default(),
            long_press_middle_player: SlotPlayer::default(),
            gesture_detector: PointerGestureDetector::default(),
            scroll_player: SlotPlayer::default(),
            prev_left_down: false,
            prev_middle_down: false,
            prev_right_down: false,
            last_kind: CursorKind::Normal,
            renderer,
            motion_registry,
            dpi_scale,
            tray,
            gui_children: Vec::new(),
            import_ipc: ImportPipeServer::start(),
            last_mode: None,
            last_topmost_sec: 0.0,
            last_config_poll_sec: 0.0,
            applied_static_revision: 0,
            synced_static_cursors: None,
            native_cursors_blank: false,
        };
        if runtime.config.shell_cursor_fallback {
            if let Err(err) = runtime.rebuild_synced_static_cursors() {
                tracing::error!(?err, "failed to sync static fallback cursors on startup");
            } else {
                runtime.applied_static_revision = runtime.config.static_sync_revision;
                tracing::info!("synced static fallback cursors on startup");
            }
        }
        Ok(runtime)
    }

    fn apply_config(&mut self, next: Config) -> Result<()> {
        self.pacer = FramePacer::new(next.idle_sleep_after_ms);
        self.shell_guard.set_class_overrides(
            &next.extra_protected_shell_classes,
            &next.disabled_protected_shell_classes,
        );
        self.finder = PointerFinder::new(
            next.finder.window_ms as f64 / 1000.0,
            next.finder.required_reversals,
        );
        let next_cursor_paths = next.active_cursor_pack_paths();
        if self.config.active_cursor_pack_paths() != next_cursor_paths {
            apply_packs_to_renderer(&mut self.renderer, &next_cursor_paths);
        }
        let next_motion_paths = next.active_motion_pack_paths();
        if self.config.active_motion_pack_paths() != next_motion_paths {
            self.motion_registry = load_motion_registry_paths(&next_motion_paths);
        }
        self.renderer.set_theme(next.theme);
        self.renderer.set_seed_color(next.cursor_seed_color);
        self.renderer
            .set_base_scale(self.dpi_scale * next.cursor_size_scale);
        if self.config.exclude_from_capture != next.exclude_from_capture {
            if let Err(err) = self
                .overlay
                .set_exclude_from_capture(next.exclude_from_capture)
            {
                tracing::warn!(
                    ?err,
                    exclude = next.exclude_from_capture,
                    "failed to update overlay capture exclusion"
                );
            }
        }
        let sync_requested = next.static_sync_revision != self.applied_static_revision;
        self.config = next;
        if sync_requested {
            if let Err(err) = self.rebuild_synced_static_cursors() {
                tracing::error!(?err, "failed to rebuild synced static cursors");
            } else {
                self.applied_static_revision = self.config.static_sync_revision;
                self.last_mode = None;
            }
        }
        self.tray.set_autostart(self.config.launch_on_startup);
        sync_startup_registration(self.config.launch_on_startup, self.config_watcher.path());
        self.tray.set_hotkeys(self.config.hotkeys.clone());
        sync_file_association(self.config.associate_ffcpack);
        sync_motion_file_association(self.config.associate_ffmpack);
        tracing::info!(?self.config.theme, max_fps = self.config.max_fps, "reloaded configuration");
        Ok(())
    }

    fn handle_tray_events(&mut self) -> Result<bool> {
        while let Some(ev) = self.tray.poll_event() {
            match ev {
                TrayEvent::TogglePause => {
                    let paused = self.tray.toggle_pause();
                    self.tray.set_paused(paused);
                    tracing::info!(paused, "toggled animation pause state");
                    if paused {
                        self.overlay.hide();
                    }
                    self.last_mode = None;
                }
                TrayEvent::CaptureFingerprint => {
                    let mut raw = CursorTracker::current_hcursor();
                    if raw != 0 && self.tracker.is_known_standard_handle(raw) {
                        tracing::info!(
                            hcursor = format!("0x{raw:x}"),
                            "capture hotkey skipped known standard OS cursor"
                        );
                        let signal =
                            cursor_gui::capture_status_signal_path(self.config_watcher.path());
                        let _ = std::fs::write(
                            &signal,
                            "当前光标是系统标准光标（已由软件接管），无需采集",
                        );
                        continue;
                    }
                    let mut captured = if raw != 0 {
                        capture_hcursor_fingerprint(raw)
                    } else {
                        None
                    };
                    // Standard system cursors are replaced with a blank 32x32 cursor while the
                    // dynamic overlay is hiding the native cursor. Temporarily restore native
                    // cursors to read the real silhouette, then re-hide immediately.
                    if captured.is_none() && self.config.hide_native_cursor && !self.tray.is_paused()
                    {
                        if self.cursor_lease.restore().is_ok() {
                            self.native_cursors_blank = false;
                            raw = CursorTracker::current_hcursor();
                            if raw != 0 && !self.tracker.is_known_standard_handle(raw) {
                                captured = capture_hcursor_fingerprint(raw);
                            }
                            match self.cursor_lease.hide_native() {
                                Ok(()) => self.native_cursors_blank = true,
                                Err(err) => {
                                    tracing::warn!(
                                        ?err,
                                        "failed to re-hide native cursor after fingerprint capture"
                                    );
                                }
                            }
                            self.last_mode = None;
                        }
                    }
                    let status_msg = if raw != 0 && self.tracker.is_known_standard_handle(raw) {
                        tracing::info!(
                            hcursor = format!("0x{raw:x}"),
                            "capture hotkey skipped known standard OS cursor"
                        );
                        "当前光标是系统标准光标（已由软件接管），无需采集".to_owned()
                    } else if raw == 0 {
                        tracing::warn!("capture hotkey pressed but current HCURSOR is 0");
                        "未读取到当前系统光标句柄".to_owned()
                    } else if let Some(fp) = captured {
                        let fp_path = self.fingerprint_watcher.path().to_path_buf();
                        let mut fp_cfg = FingerprintConfigFile::load(&fp_path);
                        if fp_cfg.contains_hash(fp.exact_hash) {
                            tracing::info!(
                                hash = format!("0x{:016x}", fp.exact_hash),
                                "captured cursor fingerprint already exists"
                            );
                            format!("该光标轮廓已存在 (0x{:08x})", fp.exact_hash & 0xffff_ffff)
                        } else {
                            let idx = fp_cfg.custom.len() + 1;
                            fp_cfg
                                .custom
                                .push(CustomFingerprintEntry::from_captured_pending(
                                    format!("待处理 #{idx}"),
                                    fp,
                                ));
                            if let Err(err) = fp_cfg.save(&fp_path) {
                                tracing::warn!(?err, "failed to save captured fingerprint");
                                format!("保存抓拍指纹失败：{err}")
                            } else {
                                tracing::info!(
                                    hash = format!("0x{:016x}", fp.exact_hash),
                                    "queued new cursor fingerprint as pending in custom-fingerprints.json"
                                );
                                format!(
                                    "已抓拍新光标指纹 (0x{:08x})，已加入待处理列表",
                                    fp.exact_hash & 0xffff_ffff
                                )
                            }
                        }
                    } else {
                        tracing::warn!(
                            hcursor = format!("0x{raw:x}"),
                            "capture hotkey pressed but current cursor is blank or could not be extracted"
                        );
                        "当前光标为空白或无法提取有效轮廓".to_owned()
                    };
                    let signal = cursor_gui::capture_status_signal_path(self.config_watcher.path());
                    let _ = std::fs::write(&signal, status_msg);
                }
                TrayEvent::ToggleAutostart => {
                    let mut next = self.config.clone();
                    next.launch_on_startup = !next.launch_on_startup;
                    if let Err(err) = save_config(self.config_watcher.path(), &next) {
                        tracing::error!(?err, "failed to save startup setting");
                        self.tray.set_autostart(self.config.launch_on_startup);
                    } else {
                        self.apply_config(next)?;
                    }
                }
                TrayEvent::ToggleElevation => {
                    if self.request_elevated_relaunch() {
                        return Ok(true);
                    }
                }
                TrayEvent::ToggleTheme => {
                    let mut next = self.config.clone();
                    next.theme = match next.theme {
                        ThemeVariant::Light => ThemeVariant::Dark,
                        ThemeVariant::Dark => ThemeVariant::Light,
                    };
                    let _ = save_config(self.config_watcher.path(), &next);
                    self.apply_config(next)?;
                }
                TrayEvent::OpenSettings => {
                    self.prune_gui_children();
                    if self.gui_children.is_empty() {
                        if let Some(child) = spawn_settings_gui(self.config_watcher.path()) {
                            self.gui_children.push(child);
                        }
                    }
                }
                TrayEvent::Quit => {
                    tracing::info!("quit requested from tray");
                    self.terminate_gui_children();
                    self.overlay.hide();
                    if self.cursor_lease.restore().is_ok() {
                        self.native_cursors_blank = false;
                    }
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn poll_elevate_signal(&mut self) -> bool {
        let signal = cursor_gui::elevate_request_signal_path(self.config_watcher.path());
        if !signal.exists() {
            return false;
        }
        let _ = std::fs::remove_file(&signal);
        self.request_elevated_relaunch()
    }

    fn request_elevated_relaunch(&mut self) -> bool {
        if cursor_platform_win::elevation::is_current_process_elevated() {
            tracing::info!(
                "already running elevated; user must exit and relaunch normally to de-elevate"
            );
            self.tray.set_elevated(true);
            return false;
        }
        let args = vec![
            "--config".to_owned(),
            self.config_watcher.path().display().to_string(),
            "--wait-pid".to_owned(),
            std::process::id().to_string(),
        ];
        match cursor_platform_win::elevation::relaunch_elevated(&args) {
            Ok(()) => {
                tracing::info!("relaunched elevated instance; shutting down current process");
                self.terminate_gui_children();
                self.overlay.hide();
                if self.cursor_lease.restore().is_ok() {
                    self.native_cursors_blank = false;
                }
                true
            }
            Err(err) => {
                tracing::warn!(
                    ?err,
                    "failed to relaunch elevated (UAC cancelled or unsupported)"
                );
                self.tray.set_elevated(false);
                false
            }
        }
    }

    pub fn step(&mut self, now_sec: f64, dt: f32) -> Result<PaceMode> {
        if now_sec - self.last_config_poll_sec >= 0.5 {
            self.last_config_poll_sec = now_sec;
            if let Some(updated) = self.config_watcher.poll_reload() {
                self.apply_config(updated)?;
            }
            if let Some(fp_updated) = self.fingerprint_watcher.poll_reload() {
                self.tracker
                    .set_fingerprint_registry(fp_updated.build_registry());
                tracing::info!(
                    custom = fp_updated.custom.len(),
                    overrides = fp_updated.builtin_overrides.len(),
                    "reloaded custom-fingerprints.json"
                );
            }
        }

        let snap = self.tracker.sample(now_sec)?;
        let monitor_dpi = cursor_platform_win::dpi::dpi_for_point(
            snap.position.x.round() as i32,
            snap.position.y.round() as i32,
        );
        let new_dpi_scale = (monitor_dpi as f32 / 96.0).clamp(1.0, 4.0);
        if (new_dpi_scale - self.dpi_scale).abs() > 1e-3 {
            self.dpi_scale = new_dpi_scale;
            self.renderer
                .set_base_scale(self.dpi_scale * self.config.cursor_size_scale);
        }
        let mut ctx = self
            .shell_guard
            .inspect_under_pointer(!self.tray.is_paused());
        ctx.fullscreen_app &= self.config.yield_on_fullscreen;
        ctx.elevated_window &= self.config.yield_on_elevated;
        ctx.cursor_hidden = !snap.visible;
        ctx.cursor_kind = snap.kind;
        let mode = resolve_display_mode(ctx);
        let hide_extended = mode == CursorDisplayMode::DynamicOverlay
            && self.config.hide_native_cursor
            && (snap.kind.is_extended() || self.tracker.last_source_is_custom());
        self.extended_hider.set_hidden(hide_extended);

        let mode_changed = self.last_mode != Some(mode);
        if mode_changed {
            let mut mode_applied = true;
            match mode {
                CursorDisplayMode::DynamicOverlay => {
                    if self.config.hide_native_cursor {
                        if self.native_cursors_blank && self.cursor_lease.is_hidden() {
                            self.overlay.show();
                        } else {
                            match self.cursor_lease.hide_native() {
                                Ok(()) => {
                                    self.native_cursors_blank = true;
                                    self.overlay.show();
                                }
                                Err(err) => {
                                    self.native_cursors_blank = false;
                                    tracing::error!(?err, "failed to hide native cursor; keeping overlay hidden to avoid double cursors");
                                    self.overlay.hide();
                                    self.last_mode = Some(CursorDisplayMode::StaticFallback);
                                    return Ok(self.pacer.mode());
                                }
                            }
                        }
                    } else {
                        self.overlay.show();
                    }
                }
                CursorDisplayMode::StaticFallback => {
                    self.overlay.hide();
                    self.native_cursors_blank = false;
                    if !self.tray.is_paused() {
                        if let Some(images) = &self.synced_static_cursors {
                            if let Err(err) = self.cursor_lease.apply_static_cursors(images) {
                                tracing::error!(
                                    ?err,
                                    "failed to apply synced static cursors; restoring native"
                                );
                                if let Err(rerr) = self.cursor_lease.restore() {
                                    tracing::error!(
                                        ?rerr,
                                        "failed to restore native cursor; will retry"
                                    );
                                    mode_applied = false;
                                }
                            }
                        } else if let Err(err) = self.cursor_lease.restore() {
                            tracing::error!(?err, "failed to restore native cursor; will retry");
                            mode_applied = false;
                        }
                    } else if let Err(err) = self.cursor_lease.restore() {
                        tracing::error!(?err, "failed to restore native cursor; will retry");
                        mode_applied = false;
                    }
                }
                CursorDisplayMode::YieldToNative => {
                    self.overlay.hide();
                    self.native_cursors_blank = false;
                    if let Err(err) = self.cursor_lease.restore() {
                        tracing::error!(?err, "failed to restore native cursor; will retry");
                        mode_applied = false;
                    }
                }
                CursorDisplayMode::Hidden => {
                    self.overlay.hide();
                }
            }
            self.last_mode = mode_applied.then_some(mode);
        }

        if self.tray.is_paused() {
            self.overlay.hide();
            match self.cursor_lease.restore() {
                Ok(()) => self.native_cursors_blank = false,
                Err(err) => {
                    tracing::error!(
                        ?err,
                        "failed to restore native cursor while paused; will retry"
                    );
                    self.last_mode = None;
                }
            }
            let pace = self.pacer.update(now_sec, false, true);
            self.timer.set_active(false);
            return Ok(pace);
        }

        if mode != CursorDisplayMode::DynamicOverlay {
            self.prev_left_down = snap.buttons.left;
            self.prev_middle_down = snap.buttons.middle;
            self.prev_right_down = snap.buttons.right;
            let pace = self.pacer.update(now_sec, false, false);
            self.timer.set_active(pace == PaceMode::Active);
            return Ok(pace);
        }

        let lag = {
            let (omega_scale, damping) = self.config.inertia.curve.spring_tuning();
            let vel =
                if self.config.inertia.enabled && self.config.inertia.style != MotionStyle::Off {
                    snap.velocity
                } else {
                    Default::default()
                };
            self.inertia.step_tuned(
                vel,
                dt,
                self.config.inertia.response_speed * omega_scale,
                damping,
            )
        };
        let drag_offset = self.inertia.resolve_drag_offset(
            self.config.inertia.strength,
            self.config.inertia.max_drag_px,
        );

        // Base pose (`self.heading_angle`): owned exclusively by `MotionStyle::FollowHeading`.
        let is_radial = self.renderer.cursor_is_radial(snap.kind);
        let force_upright = is_radial
            || (snap.kind.is_resize() && self.config.resize_auto_upright)
            || (snap.kind == CursorKind::Text && self.config.text_auto_upright);
        let kind_changed = snap.kind != self.last_kind;
        self.last_kind = snap.kind;
        let mouse_moved = snap.velocity.length() > 28.0;
        let move_motion = self
            .config
            .effective_motion_id("move")
            .and_then(|id| self.motion_registry.get(id));
        let move_operator = move_motion.and_then(|m| m.operator.as_deref());
        let effective_move_style = match move_operator {
            Some("anchored_drag") => MotionStyle::AnchoredDrag,
            Some("elastic_bend") => MotionStyle::ElasticBend,
            Some("glide_tilt") => MotionStyle::GlideTilt,
            Some("follow_heading") => MotionStyle::FollowHeading,
            _ => self.config.inertia.style,
        };
        let follow_enabled = self.config.inertia.enabled
            && move_operator == Some("follow_heading");
        if follow_enabled {
            let speed = snap.velocity.length();
            let target_angle = if force_upright {
                0.0
            } else if speed > 28.0 && !is_radial {
                let rig = self.renderer.cursor_rig(snap.kind);
                let front = -rig.axis;
                let rest_ang = front.y.atan2(front.x);
                let move_ang = snap.velocity.y.atan2(snap.velocity.x);
                wrap_angle(move_ang - rest_ang)
            } else if self.config.inertia.heading_hold {
                self.heading_angle
            } else {
                0.0
            };
            let delta_ang = wrap_angle(target_angle - self.heading_angle);
            let (omega_scale, damping) = self.config.inertia.curve.spring_tuning();
            let omega = (self.config.inertia.response_speed * omega_scale).clamp(4.0, 32.0);
            let dt_c = dt.clamp(0.0, 0.05);
            let accel = delta_ang * (omega * omega) - self.heading_vel * (2.0 * damping * omega);
            self.heading_vel += accel * dt_c;
            self.heading_angle = wrap_angle(self.heading_angle + self.heading_vel * dt_c);
        } else {
            self.heading_angle = 0.0;
            self.heading_vel = 0.0;
        }

        // Scroll slot dispatch: strictly exclusive between `scroll_spinner` operator and declarative motions.
        let scroll_motion_id = self.config.effective_motion_id("scroll").map(str::to_owned);
        let scroll_motion_def = scroll_motion_id
            .as_deref()
            .and_then(|id| self.motion_registry.get(id));
        let scroll_uses_spinner = self.config.scroll.enabled
            && scroll_motion_def.is_some_and(|m| m.operator.as_deref() == Some("scroll_spinner"));
        let scroll_uses_declarative = self.config.scroll.enabled
            && scroll_motion_def.is_some_and(|m| m.operator.is_none() && !m.channels.is_empty());

        let scroll_offset = if scroll_uses_spinner {
            self.scroll_player.cancel();
            if snap.wheel_delta != 0 && !force_upright && !is_radial {
                self.scroll_return_pending = false;
                self.scroll_spinner
                    .impulse(snap.wheel_delta, &self.config.scroll);
            } else if self.config.scroll.auto_return && (kind_changed || mouse_moved) {
                self.scroll_return_pending = true;
            }
            let offset = self.scroll_spinner.step_with_return(
                dt,
                &self.config.scroll,
                self.scroll_return_pending || force_upright,
            );
            if self.scroll_spinner.is_settled() {
                self.scroll_return_pending = false;
            }
            offset
        } else {
            self.scroll_return_pending = false;
            self.scroll_spinner.reset();
            if scroll_uses_declarative
                && snap.wheel_delta != 0
                && !force_upright
                && !is_radial
            {
                let sign = if snap.wheel_delta < 0 { -1.0 } else { 1.0 };
                self.scroll_player.trigger(360, sign);
            }
            0.0
        };
        let scroll_sample_state = if scroll_uses_declarative {
            self.scroll_player.step(dt)
        } else {
            None
        };
        let pose_angle = self.heading_angle + scroll_offset;

        // Declarative click slot edges (never borrow legacy Spring1D state).
        let pointer_pos = [snap.position.x, snap.position.y];
        let g_left = self.gesture_detector.update_button(
            GestureButton::Left,
            snap.buttons.left,
            pointer_pos,
            now_sec,
            &self.config.gestures,
            None,
        );
        let g_middle = self.gesture_detector.update_button(
            GestureButton::Middle,
            snap.buttons.middle,
            pointer_pos,
            now_sec,
            &self.config.gestures,
            None,
        );
        let g_right = self.gesture_detector.update_button(
            GestureButton::Right,
            snap.buttons.right,
            pointer_pos,
            now_sec,
            &self.config.gestures,
            None,
        );
        let left_edge = snap.buttons.left && !self.prev_left_down;
        let middle_edge = snap.buttons.middle && !self.prev_middle_down;
        let right_edge = snap.buttons.right && !self.prev_right_down;
        self.prev_left_down = snap.buttons.left;
        self.prev_middle_down = snap.buttons.middle;
        self.prev_right_down = snap.buttons.right;

        let slot_is_declarative = |slot: &str| -> bool {
            self.config
                .effective_motion_id(slot)
                .and_then(|id| self.motion_registry.get(id))
                .is_some_and(|m| m.operator.is_none() && !m.channels.is_empty())
        };
        let left_decl = self.config.click_feedback.left != ButtonAction::None
            && slot_is_declarative("click_left");
        let middle_decl = self.config.click_feedback.middle != ButtonAction::None
            && slot_is_declarative("click_middle");
        let right_decl = self.config.click_feedback.right != ButtonAction::None
            && slot_is_declarative("click_right");
        if left_decl && left_edge {
            self.click_left_player.trigger(180, 1.0);
        }
        if middle_decl && middle_edge {
            self.click_middle_player.trigger(180, 1.0);
        }
        if right_decl && right_edge {
            self.click_right_player.trigger(180, 1.0);
        }
        let left_decl_state = if left_decl {
            self.click_left_player.step(dt)
        } else {
            self.click_left_player.cancel();
            None
        };
        let middle_decl_state = if middle_decl {
            self.click_middle_player.step(dt)
        } else {
            self.click_middle_player.cancel();
            None
        };
        let right_decl_state = if right_decl {
            self.click_right_player.step(dt)
        } else {
            self.click_right_player.cancel();
            None
        };

        // Double-click and long-press slot dispatch (priority: double_click > long_press > click).
        let dbl_en_l = self.config.gestures.double_click_enabled_left;
        let dbl_en_r = self.config.gestures.double_click_enabled_right;
        let dbl_en_m = self.config.gestures.double_click_enabled_middle;
        let lp_en_l = self.config.gestures.long_press_enabled_left;
        let lp_en_r = self.config.gestures.long_press_enabled_right;
        let lp_en_m = self.config.gestures.long_press_enabled_middle;

        if dbl_en_l && g_left.double_clicked {
            self.click_left_player.cancel();
            self.long_press_left_player.cancel();
            self.double_click_left_player.trigger(220, 1.0);
        }
        if dbl_en_r && g_right.double_clicked {
            self.click_right_player.cancel();
            self.long_press_right_player.cancel();
            self.double_click_right_player.trigger(220, 1.0);
        }
        if dbl_en_m && g_middle.double_clicked {
            self.click_middle_player.cancel();
            self.long_press_middle_player.cancel();
            self.double_click_middle_player.trigger(220, 1.0);
        }
        if lp_en_l && g_left.long_press_triggered {
            self.long_press_left_player
                .trigger_with_hold(240, 1.0, self.config.gestures.long_press_hold_left);
        }
        if g_left.long_press_released {
            self.long_press_left_player.release_hold();
        }
        if lp_en_r && g_right.long_press_triggered {
            self.long_press_right_player
                .trigger_with_hold(240, 1.0, self.config.gestures.long_press_hold_right);
        }
        if g_right.long_press_released {
            self.long_press_right_player.release_hold();
        }
        if lp_en_m && g_middle.long_press_triggered {
            self.long_press_middle_player
                .trigger_with_hold(240, 1.0, self.config.gestures.long_press_hold_middle);
        }
        if g_middle.long_press_released {
            self.long_press_middle_player.release_hold();
        }

        let dbl_left_state = if dbl_en_l && slot_is_declarative("double_click_left") {
            self.double_click_left_player.step(dt)
        } else {
            self.double_click_left_player.cancel();
            None
        };
        let dbl_right_state = if dbl_en_r && slot_is_declarative("double_click_right") {
            self.double_click_right_player.step(dt)
        } else {
            self.double_click_right_player.cancel();
            None
        };
        let dbl_middle_state = if dbl_en_m && slot_is_declarative("double_click_middle") {
            self.double_click_middle_player.step(dt)
        } else {
            self.double_click_middle_player.cancel();
            None
        };
        let lp_left_state = if lp_en_l && slot_is_declarative("long_press_left") {
            self.long_press_left_player.step(dt)
        } else {
            self.long_press_left_player.cancel();
            None
        };
        let lp_right_state = if lp_en_r && slot_is_declarative("long_press_right") {
            self.long_press_right_player.step(dt)
        } else {
            self.long_press_right_player.cancel();
            None
        };
        let lp_middle_state = if lp_en_m && slot_is_declarative("long_press_middle") {
            self.long_press_middle_player.step(dt)
        } else {
            self.long_press_middle_player.cancel();
            None
        };

        // Declarative switch slot player (never borrows legacy TransitionAnimator morph_t).
        let switch_decl = self.config.transition.enabled && slot_is_declarative("switch");
        if switch_decl && kind_changed {
            self.switch_player
                .trigger(self.config.transition.duration_ms, 1.0);
        }
        let switch_decl_state = if switch_decl {
            self.switch_player.step(dt)
        } else {
            self.switch_player.cancel();
            None
        };

        let energy_offset = self.config.click_feedback.rebound_energy.clamp(0.0, 4.0) * 0.1;

        let (left_omega, left_base_damp) = self.config.click_feedback.left_curve.spring_tuning();
        let left_val = self.left_spring.step(
            f32::from(snap.buttons.left),
            dt,
            30.0 * left_omega,
            (left_base_damp - energy_offset).clamp(0.32, 1.0),
        ) * self.config.click_feedback.left_strength.clamp(0.0, 2.0);

        let (mid_omega, mid_base_damp) = self.config.click_feedback.middle_curve.spring_tuning();
        let middle_val = self.middle_spring.step(
            f32::from(snap.buttons.middle),
            dt,
            30.0 * mid_omega,
            (mid_base_damp - energy_offset).clamp(0.32, 1.0),
        ) * self.config.click_feedback.middle_strength.clamp(0.0, 2.0);

        let (right_omega, right_base_damp) = self.config.click_feedback.right_curve.spring_tuning();
        let right_val = self.right_spring.step(
            f32::from(snap.buttons.right),
            dt,
            30.0 * right_omega,
            (right_base_damp - energy_offset).clamp(0.32, 1.0),
        ) * self.config.click_feedback.right_strength.clamp(0.0, 2.0);

        let mut primary_press = 0.0f32;
        let mut squeeze_press = 0.0f32;
        let mut secondary_press = 0.0f32;
        let mut rotate_tap_press = 0.0f32;
        for (val, action) in [
            (left_val, self.config.click_feedback.left),
            (middle_val, self.config.click_feedback.middle),
            (right_val, self.config.click_feedback.right),
        ] {
            match action {
                ButtonAction::Primary => primary_press += val,
                ButtonAction::Squeeze => squeeze_press += val,
                ButtonAction::Secondary => secondary_press += val,
                ButtonAction::RotateTap => rotate_tap_press += val,
                ButtonAction::None => {}
            }
        }

        let finder_motion = self
            .config
            .effective_motion_id("finder")
            .and_then(|id| self.motion_registry.get(id));
        let finder_uses_decl = self.config.finder.enabled
            && finder_motion.is_some_and(|m| m.operator.is_none() && !m.channels.is_empty());
        let (finder_max_scale, finder_sensitivity) = if let Some(m) = finder_motion {
            if m.operator.as_deref() == Some("magnify_focus") {
                let params = self.config.effective_motion_params(m);
                let ms = match params.get("max_scale") {
                    Some(cursor_core::ParamValue::Float(v)) => *v,
                    _ => self.config.finder.max_scale,
                };
                let sv = match params.get("sensitivity") {
                    Some(cursor_core::ParamValue::Float(v)) => *v,
                    _ => self.config.finder.sensitivity,
                };
                (ms, sv)
            } else {
                (self.config.finder.max_scale, self.config.finder.sensitivity)
            }
        } else {
            (self.config.finder.max_scale, self.config.finder.sensitivity)
        };
        let raw_finder_scale = self.finder.update_with_sensitivity(
            snap.position,
            now_sec,
            finder_max_scale,
            finder_sensitivity,
            self.config.finder.enabled,
        );
        let finder_scale = if finder_uses_decl {
            1.0
        } else {
            raw_finder_scale
        };

        // Pose angle (`self.heading_angle`) already integrates wheel + heading above.

        let tr = self
            .transition
            .update(snap.kind, dt, &self.config.transition);

        let continuous_anim = matches!(tr.kind, CursorKind::Wait | CursorKind::Progress);
        let has_activity = mode_changed
            || continuous_anim
            || tr.active
            || self.scroll_spinner.is_moving()
            || self.scroll_player.is_active()
            || self.switch_player.is_active()
            || self.click_left_player.is_active()
            || self.click_middle_player.is_active()
            || self.click_right_player.is_active()
            || self.double_click_left_player.is_active()
            || self.double_click_right_player.is_active()
            || self.double_click_middle_player.is_active()
            || self.long_press_left_player.is_active()
            || self.long_press_right_player.is_active()
            || self.long_press_middle_player.is_active()
            || snap.velocity.length_squared() > 1.0
            || lag.length_squared() > 1e-5
            || (follow_enabled
                && !self.config.inertia.heading_hold
                && self.heading_angle.abs() > 0.008)
            || self.heading_vel.abs() > 0.02
            || !self.left_spring.is_settled(0.0, 0.005)
            || !self.middle_spring.is_settled(0.0, 0.005)
            || !self.right_spring.is_settled(0.0, 0.005)
            || finder_scale > 1.01;

        let pace = self
            .pacer
            .update(now_sec, has_activity, self.tray.is_paused());
        self.timer.set_active(pace == PaceMode::Active);

        if mode == CursorDisplayMode::DynamicOverlay && pace == PaceMode::Active {
            let mut motion_sample = MotionSample::default();
            let sample_slot = |slot: &str, u: f32| -> Option<MotionSample> {
                let id = self.config.effective_motion_id(slot)?;
                let motion = self.motion_registry.get(id)?;
                if motion.channels.is_empty() {
                    return None;
                }
                let params = self.config.effective_motion_params(motion);
                Some(motion.sample(u.clamp(0.0, 1.0), &params))
            };

            let out_primary = if left_decl || dbl_left_state.is_some() { 0.0 } else { primary_press };
            let out_squeeze = if middle_decl || dbl_middle_state.is_some() { 0.0 } else { squeeze_press };
            let out_secondary = if right_decl || dbl_right_state.is_some() { 0.0 } else { secondary_press };
            let out_rotate_tap = if right_decl || dbl_right_state.is_some() { 0.0 } else { rotate_tap_press };

            if let Some((u, _)) = left_decl_state {
                if let Some(s) = sample_slot("click_left", u) {
                    motion_sample = motion_sample.combine(&s);
                }
            }
            if let Some((u, _)) = middle_decl_state {
                if let Some(s) = sample_slot("click_middle", u) {
                    motion_sample = motion_sample.combine(&s);
                }
            }
            if let Some((u, _)) = right_decl_state {
                if let Some(s) = sample_slot("click_right", u) {
                    motion_sample = motion_sample.combine(&s);
                }
            }
            for (slot, state) in [
                ("double_click_left", dbl_left_state),
                ("double_click_right", dbl_right_state),
                ("double_click_middle", dbl_middle_state),
                ("long_press_left", lp_left_state),
                ("long_press_right", lp_right_state),
                ("long_press_middle", lp_middle_state),
            ] {
                if let Some((u, _)) = state {
                    if let Some(s) = sample_slot(slot, u) {
                        motion_sample = motion_sample.combine(&s);
                    }
                }
            }

            let (out_switch_scale, out_morph_from, out_opacity, out_switch_progress) =
                if switch_decl {
                    if let Some((u, _)) = switch_decl_state {
                        if let Some(s) = sample_slot("switch", u) {
                            motion_sample = motion_sample.combine(&s);
                        }
                        (
                            FrameTransform::default().switch_scale,
                            None,
                            1.0,
                            u,
                        )
                    } else {
                        (
                            FrameTransform::default().switch_scale,
                            None,
                            1.0,
                            1.0,
                        )
                    }
                } else {
                    (
                        tr.scale_xy,
                        tr.morph_from,
                        tr.opacity,
                        self.transition.progress(&self.config.transition),
                    )
                };

            if finder_uses_decl && raw_finder_scale > 1.01 {
                let span = (finder_max_scale - 1.0).max(0.1);
                let u = ((raw_finder_scale - 1.0) / span).clamp(0.0, 1.0);
                if let Some(s) = sample_slot("finder", u) {
                    motion_sample = motion_sample.combine(&s);
                }
            }
            if let Some((u, sign)) = scroll_sample_state {
                if let Some(mut s) = sample_slot("scroll", u) {
                    s.rotate_deg *= sign;
                    s.bend_tail *= sign;
                    motion_sample = motion_sample.combine(&s);
                }
            }

            let out_drag_offset = if move_motion.is_some_and(|m| m.operator.is_none() && !m.channels.is_empty()) {
                let u = (snap.velocity.length() / 1200.0).clamp(0.0, 1.0);
                if u > 0.01 {
                    if let Some(s) = sample_slot("move", u) {
                        motion_sample = motion_sample.combine(&s);
                    }
                }
                FrameTransform::default().drag_offset
            } else {
                drag_offset
            };

            let transform = FrameTransform {
                drag_offset: out_drag_offset,
                angle_rad: pose_angle,
                heading_angle: self.heading_angle,
                scroll_angle: scroll_offset,
                motion_style: effective_move_style,
                scale: finder_scale,
                switch_scale: out_switch_scale,
                morph_from: out_morph_from,
                morph_t: tr.morph_t,
                morph_by_center: self.config.transition.morph_by_center,
                switch_progress: out_switch_progress,
                opacity: out_opacity,
                primary_press: out_primary,
                squeeze_press: out_squeeze,
                secondary_press: out_secondary,
                rotate_tap_press: out_rotate_tap,
                motion_sample,
                time_sec: now_sec,
                ..Default::default()
            };
            self.renderer.render_frame(tr.kind, &transform)?;
            let (w, h) = self.renderer.frame_size();
            let dst_x = snap.position.x as i32 - (w as i32 / 2);
            let dst_y = snap.position.y as i32 - (h as i32 / 2);
            self.overlay.present_rgba_premultiplied(
                w,
                h,
                self.renderer.frame_pixels(),
                dst_x,
                dst_y,
            )?;

            if now_sec - self.last_topmost_sec >= 0.05 {
                let _ = self.overlay.ensure_topmost();
                self.last_topmost_sec = now_sec;
            }
        }

        Ok(pace)
    }

    /// Runs the live sampling, message pump, tray polling, config hot-reload, and rendering loop.
    pub fn run_loop(&mut self) -> Result<()> {
        let start = Instant::now();
        let mut last = start;
        let idle_poll = Duration::from_millis(4);
        let paused_poll = Duration::from_millis(16);

        loop {
            if !pump_messages() {
                self.terminate_gui_children();
                self.overlay.hide();
                if self.cursor_lease.restore().is_ok() {
                    self.native_cursors_blank = false;
                }
                break;
            }
            while let Some(import_path) = self.import_ipc.try_poll() {
                self.handle_import_request(&import_path);
            }
            if self.handle_tray_events()? || self.poll_elevate_signal() {
                break;
            }

            let now = Instant::now();
            let now_sec = now.duration_since(start).as_secs_f64();
            let dt = now.duration_since(last).as_secs_f32();
            last = now;

            let pace = self.step(now_sec, dt)?;
            let active_frame = Duration::from_secs_f64(1.0 / self.config.max_fps.max(30) as f64);
            let frame_elapsed = now.elapsed();
            match pace {
                PaceMode::Active => {
                    let remaining = active_frame.saturating_sub(frame_elapsed);
                    if !remaining.is_zero() {
                        thread::sleep(remaining);
                    }
                }
                PaceMode::Idle => thread::sleep(idle_poll),
                PaceMode::Paused => thread::sleep(paused_poll),
            }
        }
        Ok(())
    }

    fn rebuild_synced_static_cursors(&mut self) -> Result<()> {
        let scale = (self.dpi_scale * self.config.cursor_size_scale).clamp(0.5, 4.0);
        let size = ((48.0 * scale).round() as u32).clamp(32, 160);
        let mut static_renderer = RigVectorRenderer::new(size, size, self.config.theme)?;
        let cursor_paths = self.config.active_cursor_pack_paths();
        apply_packs_to_renderer(&mut static_renderer, &cursor_paths);
        static_renderer.set_seed_color(self.config.cursor_seed_color);
        static_renderer.set_base_scale(scale);
        let rest = FrameTransform::default();
        let mut images = Vec::with_capacity(CursorKind::ALL_STANDARD.len());
        for kind in CursorKind::ALL_STANDARD {
            static_renderer.render_frame(kind, &rest)?;
            images.push(StaticCursorImage {
                kind,
                width: size,
                height: size,
                hotspot_x: size / 2,
                hotspot_y: size / 2,
                rgba: static_renderer.frame_pixels().to_vec(),
            });
        }
        self.synced_static_cursors = Some(images);
        Ok(())
    }

    /// Opens or focuses the main settings GUI and asks it to show the in-GUI import confirmation modal.
    pub fn handle_import_request(&mut self, import_path: &Path) {
        self.prune_gui_children();
        if self.gui_children.is_empty() {
            if let Some(child) =
                spawn_settings_gui_with_import(self.config_watcher.path(), Some(import_path))
            {
                self.gui_children.push(child);
            }
        } else {
            let signal = cursor_gui::pending_import_signal_path(self.config_watcher.path());
            if let Some(parent) = signal.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(err) = std::fs::write(&signal, import_path.to_string_lossy().as_bytes()) {
                tracing::error!(?err, "failed to write pending .ffcpack import signal");
            }
            focus_window_by_title("Filide Fluctus Cursor");
        }
    }

    fn prune_gui_children(&mut self) {
        self.gui_children
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
    }

    fn terminate_gui_children(&mut self) {
        for mut child in self.gui_children.drain(..) {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

impl Drop for AppRuntime {
    fn drop(&mut self) {
        self.terminate_gui_children();
    }
}

pub fn default_backup_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("FilideFluctusCursor")
        .join("cursor-scheme-backup.json")
}

fn spawn_recovery_guard(backup_path: &Path, session_id: &str) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let _ = Command::new(exe)
        .arg("--guard")
        .arg("--pid")
        .arg(std::process::id().to_string())
        .arg("--session")
        .arg(session_id)
        .arg("--backup")
        .arg(backup_path)
        .spawn();
}

#[cfg(windows)]
fn sync_startup_registration(enabled: bool, config_path: &Path) {
    if let Err(err) = cursor_platform_win::autostart::set_enabled(enabled, config_path) {
        tracing::error!(
            ?err,
            enabled,
            "failed to update Windows startup registration"
        );
    }
}

#[cfg(not(windows))]
fn sync_startup_registration(_enabled: bool, _config_path: &Path) {}

#[cfg(windows)]
fn sync_file_association(enabled: bool) {
    // Icon index 1 is our embedded `assets/ffcpack-file-icon.ico` resource (id "2").
    if let Err(err) = cursor_platform_win::file_assoc::sync_association(enabled, 1) {
        tracing::error!(
            ?err,
            enabled,
            "failed to sync HKCU .ffcpack file association"
        );
    }
}

#[cfg(not(windows))]
fn sync_file_association(_enabled: bool) {}

#[cfg(windows)]
fn sync_motion_file_association(enabled: bool) {
    // Icon index 2 is our embedded `assets/ffmpack-file-icon.ico` resource (id "3").
    if let Err(err) = cursor_platform_win::file_assoc::sync_motion_pack_association(enabled, 2) {
        tracing::error!(
            ?err,
            enabled,
            "failed to sync HKCU .ffmpack file association"
        );
    }
}

#[cfg(not(windows))]
fn sync_motion_file_association(_enabled: bool) {}

fn wrap_angle(angle: f32) -> f32 {
    let pi = std::f32::consts::PI;
    let mut a = angle;
    while a > pi {
        a -= 2.0 * pi;
    }
    while a < -pi {
        a += 2.0 * pi;
    }
    a
}

fn load_motion_registry_paths(paths: &[String]) -> MotionRegistry {
    let (registry, errors) = MotionRegistry::with_pack_paths(paths);
    for err in errors {
        tracing::warn!(?err, "failed to load an external .ffmpack motion pack");
    }
    registry
}

fn apply_packs_to_renderer(renderer: &mut RigVectorRenderer, paths: &[String]) {
    let mut loaded = Vec::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match cursor_core::CursorPack::from_file(Path::new(trimmed)) {
            Ok(pack) => loaded.push(pack),
            Err(err) => {
                tracing::warn!(?err, path = %trimmed, "failed to load .ffcpack cursor pack");
            }
        }
    }
    if loaded.is_empty() {
        renderer.reset_default_pack();
    } else {
        renderer.set_packs(loaded);
    }
}

