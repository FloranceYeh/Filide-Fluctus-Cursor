use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use cursor_core::{
    resolve_display_mode, Config, CursorDisplayMode, CursorKind, FramePacer, MotionRegistry,
    PaceMode, PointerFinder, ThemeVariant, TransitionAnimator,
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
use cursor_render::{CursorRenderer, FrameTransform, PointerAnimator, RigVectorRenderer};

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
    pointer: PointerAnimator,
    finder: PointerFinder,
    transition: TransitionAnimator,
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
        let overlay = OverlayWindow::new(OVERLAY_SIZE, OVERLAY_SIZE)?;
        if let Err(err) = overlay.set_exclude_from_capture(config.exclude_from_capture) {
            tracing::warn!(
                ?err,
                exclude = config.exclude_from_capture,
                "failed to set initial overlay display affinity"
            );
        }
        let mut renderer = RigVectorRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE, config.theme)?;
        let cursor_paths = config.active_cursor_pack_paths();
        apply_packs_to_renderer(&mut renderer, &cursor_paths);
        let motion_paths = config.active_motion_pack_paths();
        let motion_registry = load_motion_registry_paths(&motion_paths);
        let mut pointer = PointerAnimator::default();
        pointer.movement.configure(&config, &motion_registry);
        renderer.set_seed_color(config.cursor_seed_color);
        renderer.set_supersample_2x(config.supersample_2x);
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
            pointer,
            finder,
            transition: TransitionAnimator::new(CursorKind::Normal),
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
        // An imported pack can replace a previous version at the same path.
        if !next_motion_paths.is_empty() || !self.config.active_motion_pack_paths().is_empty() {
            self.motion_registry = load_motion_registry_paths(&next_motion_paths);
        }
        self.pointer
            .movement
            .configure(&next, &self.motion_registry);
        self.renderer.set_theme(next.theme);
        self.renderer.set_seed_color(next.cursor_seed_color);
        self.renderer.set_supersample_2x(next.supersample_2x);
        self.renderer
            .set_base_scale(self.dpi_scale * next.cursor_size_scale);
        let sync_requested = next.static_sync_revision != self.applied_static_revision;
        if self.config.exclude_from_capture != next.exclude_from_capture {
            if let Err(err) = self
                .overlay
                .set_exclude_from_capture(next.exclude_from_capture)
            {
                tracing::warn!(
                    ?err,
                    exclude = next.exclude_from_capture,
                    "failed to update overlay display affinity"
                );
            }
        }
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
                    if captured.is_none()
                        && self.config.hide_native_cursor
                        && !self.tray.is_paused()
                    {
                        if self.cursor_lease.restore().is_ok() {
                            raw = CursorTracker::current_hcursor();
                            if raw != 0 && !self.tracker.is_known_standard_handle(raw) {
                                captured = capture_hcursor_fingerprint(raw);
                            }
                            if let Err(err) = self.cursor_lease.hide_native() {
                                tracing::warn!(
                                    ?err,
                                    "failed to re-hide native cursor after fingerprint capture"
                                );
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
                TrayEvent::ToggleExcludeFromCapture => {
                    let mut next = self.config.clone();
                    next.exclude_from_capture = !next.exclude_from_capture;
                    tracing::info!(
                        exclude_from_capture = next.exclude_from_capture,
                        "toggled screenshot/capture cursor exclusion"
                    );
                    if let Err(err) = save_config(self.config_watcher.path(), &next) {
                        tracing::error!(?err, "failed to save exclude_from_capture setting");
                        if let Err(aff_err) = self
                            .overlay
                            .set_exclude_from_capture(next.exclude_from_capture)
                        {
                            tracing::warn!(?aff_err, "failed to apply overlay display affinity");
                        }
                        self.config.exclude_from_capture = next.exclude_from_capture;
                    } else {
                        self.apply_config(next)?;
                    }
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
                    let _ = self.cursor_lease.restore();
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
                let _ = self.cursor_lease.restore();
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
        ctx.cursor_kind = snap.kind;
        let mode = resolve_display_mode(ctx);
        let hide_extended = mode == CursorDisplayMode::DynamicOverlay
            && self.config.hide_native_cursor
            && (snap.kind.is_extended() || self.tracker.last_source_is_custom());
        self.extended_hider.set_hidden(hide_extended);

        if self.last_mode != Some(mode) {
            let mut mode_applied = true;
            match mode {
                CursorDisplayMode::DynamicOverlay => {
                    if self.config.hide_native_cursor {
                        match self.cursor_lease.hide_native() {
                            Ok(()) => self.overlay.show(),
                            Err(err) => {
                                tracing::error!(?err, "failed to hide native cursor; keeping overlay hidden to avoid double cursors");
                                self.overlay.hide();
                                self.last_mode = Some(CursorDisplayMode::StaticFallback);
                                return Ok(self.pacer.mode());
                            }
                        }
                    } else {
                        self.overlay.show();
                    }
                }
                CursorDisplayMode::StaticFallback => {
                    self.overlay.hide();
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
                    if let Err(err) = self.cursor_lease.restore() {
                        tracing::error!(?err, "failed to restore native cursor; will retry");
                        mode_applied = false;
                    }
                }
            }
            self.last_mode = mode_applied.then_some(mode);
        }

        if self.tray.is_paused() {
            self.pointer.movement.reset();
            self.overlay.hide();
            if let Err(err) = self.cursor_lease.restore() {
                tracing::error!(
                    ?err,
                    "failed to restore native cursor while paused; will retry"
                );
                self.last_mode = None;
            }
            let pace = self.pacer.update(now_sec, false, true);
            self.timer.set_active(false);
            return Ok(pace);
        }

        let (mut transform, pointer_active) = self.pointer.step(
            &snap,
            dt,
            &self.config,
            &self.motion_registry,
            &self.renderer,
            mode == CursorDisplayMode::DynamicOverlay,
        );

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

        let tr = self.transition.update_bound(
            snap.kind,
            dt,
            &self.config,
            &self.motion_registry,
            |kind| self.renderer.center_offset(kind, transform.angle_rad),
        );
        let has_activity = pointer_active
            || tr.active
            || matches!(tr.kind, CursorKind::Wait | CursorKind::Progress)
            || finder_scale > 1.01;

        let pace = self
            .pacer
            .update(now_sec, has_activity, self.tray.is_paused());
        self.timer.set_active(pace == PaceMode::Active);

        if mode == CursorDisplayMode::DynamicOverlay && pace == PaceMode::Active {
            if let Some(motion) =
                finder_motion.filter(|_| finder_uses_decl && raw_finder_scale > 1.01)
            {
                let span = (finder_max_scale - 1.0).max(0.1);
                let u = ((raw_finder_scale - 1.0) / span).clamp(0.0, 1.0);
                let sample = motion.sample(u, &self.config.effective_motion_params(motion));
                transform.motion_sample = transform.motion_sample.combine(&sample);
            }
            transform.scale = finder_scale;
            self.renderer
                .render_frame(tr.kind, &transform.with_transition(tr))?;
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
                let _ = self.cursor_lease.restore();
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
    let elevated = cursor_platform_win::elevation::is_current_process_elevated();
    if let Err(err) =
        cursor_platform_win::autostart::set_enabled_with_elevation(enabled, config_path, elevated)
    {
        tracing::error!(
            ?err,
            enabled,
            elevated,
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
