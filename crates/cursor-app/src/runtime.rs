use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use cursor_core::{
    Config, CursorDisplayMode, FramePacer, PaceMode, PointerFinder, Spring1D, ThemeVariant,
    VisualInertia, resolve_display_mode,
};
use cursor_pack::PackManifest;
use cursor_platform_win::overlay_win::OverlayWindow;
use cursor_platform_win::shell_guard::ShellGuard;
use cursor_platform_win::system_cursor::SystemCursorLease;
use cursor_platform_win::timer::HighResTimerGuard;
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{CursorRenderer, FrameTransform, SwSvgRenderer};

use crate::settings::{ConfigWatcher, save_config};
use crate::tray::{TrayController, TrayEvent, spawn_settings_gui};

const OVERLAY_SIZE: u32 = 256;

pub struct AppRuntime {
    config: Config,
    config_watcher: ConfigWatcher,
    tracker: CursorTracker,
    shell_guard: ShellGuard,
    overlay: OverlayWindow,
    cursor_lease: SystemCursorLease,
    timer: HighResTimerGuard,
    pacer: FramePacer,
    inertia: VisualInertia,
    press_spring: Spring1D,
    finder: PointerFinder,
    renderer: SwSvgRenderer,
    tray: TrayController,
    last_mode: Option<CursorDisplayMode>,
    last_topmost_sec: f64,
    last_config_poll_sec: f64,
}

impl AppRuntime {
    pub fn new(config: Config, config_path: PathBuf) -> Result<Self> {
        let pacer = FramePacer::new(config.idle_sleep_after_ms);
        let finder = PointerFinder::new(
            config.finder.window_ms as f64 / 1000.0,
            config.finder.required_reversals,
        );
        let overlay = OverlayWindow::new(OVERLAY_SIZE, OVERLAY_SIZE)?;
        let mut renderer = SwSvgRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE)?;
        load_pack_into_renderer(&config, &config_path, &mut renderer)?;

        let backup_path = default_backup_path();
        let session_id = format!("pid-{}", std::process::id());
        spawn_recovery_guard(&backup_path, &session_id);
        let cursor_lease = SystemCursorLease::new(backup_path, session_id);

        Ok(Self {
            config,
            config_watcher: ConfigWatcher::new(config_path),
            tracker: CursorTracker::new(),
            shell_guard: ShellGuard::new(),
            overlay,
            cursor_lease,
            timer: HighResTimerGuard::default(),
            pacer,
            inertia: VisualInertia::default(),
            press_spring: Spring1D::new(1.0),
            finder,
            renderer,
            tray: TrayController::new(),
            last_mode: None,
            last_topmost_sec: 0.0,
            last_config_poll_sec: 0.0,
        })
    }

    fn apply_config(&mut self, next: Config) -> Result<()> {
        let pack_changed =
            next.pack_path != self.config.pack_path || next.theme != self.config.theme;
        self.pacer = FramePacer::new(next.idle_sleep_after_ms);
        self.finder = PointerFinder::new(
            next.finder.window_ms as f64 / 1000.0,
            next.finder.required_reversals,
        );
        self.config = next;
        if pack_changed {
            load_pack_into_renderer(&self.config, self.config_watcher.path(), &mut self.renderer)?;
        }
        tracing::info!(?self.config.theme, max_fps = self.config.max_fps, "reloaded configuration");
        Ok(())
    }

    fn handle_tray_events(&mut self) -> Result<bool> {
        while let Some(ev) = self.tray.poll_event() {
            match ev {
                TrayEvent::TogglePause => {
                    let paused = self.tray.toggle_pause();
                    tracing::info!(paused, "toggled animation pause state");
                    if paused {
                        self.overlay.hide();
                        let _ = self.cursor_lease.restore();
                        self.last_mode = Some(CursorDisplayMode::StaticFallback);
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
                    spawn_settings_gui(self.config_watcher.path());
                }
                TrayEvent::Quit => {
                    tracing::info!("quit requested from tray");
                    self.overlay.hide();
                    let _ = self.cursor_lease.restore();
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub fn step(&mut self, now_sec: f64, dt: f32) -> Result<PaceMode> {
        if now_sec - self.last_config_poll_sec >= 0.5 {
            self.last_config_poll_sec = now_sec;
            if let Some(updated) = self.config_watcher.poll_reload() {
                self.apply_config(updated)?;
            }
        }

        let snap = self.tracker.sample(now_sec)?;
        let mut ctx = self.shell_guard.inspect_under_pointer(!self.tray.is_paused());
        ctx.cursor_kind = snap.kind;
        let mode = resolve_display_mode(ctx);

        if self.last_mode != Some(mode) {
            match mode {
                CursorDisplayMode::DynamicOverlay => {
                    // Only hide the native cursor if we actually have SVG cursors loaded,
                    // otherwise the user would be left with an invisible cursor.
                    if self.config.hide_native_cursor
                        && self.renderer.cache().is_loaded(cursor_core::CursorKind::Normal)
                    {
                        if let Err(err) = self.cursor_lease.hide_native() {
                            tracing::error!(?err, "failed to hide native cursor");
                        }
                    }
                    self.overlay.show();
                }
                CursorDisplayMode::StaticFallback | CursorDisplayMode::YieldToNative => {
                    self.overlay.hide();
                    let _ = self.cursor_lease.restore();
                }
            }
            self.last_mode = Some(mode);
        }

        let lag = if self.config.inertia.enabled {
            self.inertia
                .step(snap.velocity, dt, self.config.inertia.response_speed)
        } else {
            self.inertia.reset();
            Default::default()
        };
        let drag_offset = self
            .inertia
            .resolve_drag_offset(self.config.inertia.strength, self.config.inertia.max_drag_px);

        let target_press = if snap.buttons.left { 0.92 } else { 1.0 };
        let press_scale = self.press_spring.step(target_press, dt, 30.0, 0.72);
        let finder_scale = self.finder.update(
            snap.position,
            now_sec,
            self.config.finder.max_scale,
            self.config.finder.enabled,
        );

        let has_activity = snap.velocity.length_squared() > 1.0
            || lag.length_squared() > 1e-5
            || !self.press_spring.is_settled(1.0, 0.005)
            || finder_scale > 1.01;

        let pace = self.pacer.update(now_sec, has_activity, self.tray.is_paused());
        self.timer.set_active(pace == PaceMode::Active);

        if mode == CursorDisplayMode::DynamicOverlay && pace == PaceMode::Active {
            let transform = FrameTransform {
                drag_offset,
                scale: press_scale * finder_scale,
                ..Default::default()
            };
            self.renderer.render_frame(snap.kind, &transform)?;
            let (w, h) = self.renderer.frame_size();
            let dst_x = snap.position.x as i32 - (w as i32 / 2);
            let dst_y = snap.position.y as i32 - (h as i32 / 2);
            self.overlay
                .present_rgba_premultiplied(w, h, self.renderer.frame_pixels(), dst_x, dst_y)?;

            if now_sec - self.last_topmost_sec >= 0.05 {
                let _ = self.overlay.ensure_topmost();
                self.last_topmost_sec = now_sec;
            }
        }

        Ok(pace)
    }

    /// Runs the live sampling, tray polling, config hot-reload, and rendering loop.
    pub fn run_loop(&mut self) -> Result<()> {
        let start = Instant::now();
        let mut last = start;
        let idle_poll = Duration::from_millis(16);

        loop {
            if self.handle_tray_events()? {
                break;
            }

            let now = Instant::now();
            let now_sec = now.duration_since(start).as_secs_f64();
            let dt = now.duration_since(last).as_secs_f32();
            last = now;

            let pace = self.step(now_sec, dt)?;
            let active_frame = Duration::from_secs_f64(1.0 / self.config.max_fps.max(30) as f64);
            match pace {
                PaceMode::Active => thread::sleep(active_frame),
                PaceMode::Idle => thread::sleep(idle_poll),
                PaceMode::Paused => thread::sleep(Duration::from_millis(100)),
            }
        }
        Ok(())
    }
}

/// Resolves a configured cursor pack path against CWD, the config file directory,
/// the executable directory, and ancestor directories (for `target/release` runs).
pub fn resolve_pack_dir(configured: &str, config_path: &Path) -> Option<PathBuf> {
    let raw = PathBuf::from(configured);
    if raw.join("manifest.json").exists() {
        return Some(raw);
    }

    // Check relative to config file directory and its parent (e.g. repo root above `assets/`).
    if let Some(cfg_dir) = config_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        for base in [Some(cfg_dir), cfg_dir.parent()].into_iter().flatten() {
            let p = base.join(&raw);
            if p.join("manifest.json").exists() {
                return Some(p);
            }
        }
    }

    // Check next to executable and walk up parent directories (`target/release/...` -> repo root).
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..5 {
            let Some(d) = dir else { break };
            for candidate in [
                d.join(&raw),
                d.join("Filide-Cursor"),
                d.join("assets/packs/Filide-Cursor"),
            ] {
                if candidate.join("manifest.json").exists() {
                    return Some(candidate);
                }
            }
            dir = d.parent();
        }
    }

    None
}

fn load_pack_into_renderer(
    config: &Config,
    config_path: &Path,
    renderer: &mut SwSvgRenderer,
) -> Result<()> {
    let Some(pack_dir_cfg) = &config.pack_path else {
        return Ok(());
    };
    let Some(pack_dir) = resolve_pack_dir(pack_dir_cfg, config_path) else {
        tracing::warn!(
            configured = %pack_dir_cfg,
            "cursor pack manifest not found; native cursor will remain visible for safety"
        );
        return Ok(());
    };

    let manifest_path = pack_dir.join("manifest.json");
    let manifest = PackManifest::load_for_theme(&manifest_path, config.theme)?;
    let loaded = renderer.load_pack_manifest(&pack_dir, &manifest)?;
    tracing::info!(
        pack = %manifest.name,
        path = %pack_dir.display(),
        theme = ?config.theme,
        loaded,
        "loaded cursor pack"
    );
    Ok(())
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
    let guard_name = if cfg!(windows) {
        "cursor-guard.exe"
    } else {
        "cursor-guard"
    };
    let Some(guard_path) = exe.parent().map(|d| d.join(guard_name)) else {
        return;
    };
    if !guard_path.exists() {
        tracing::warn!(
            path = %guard_path.display(),
            "cursor-guard binary not found; build with `cargo build --release --workspace` for crash recovery"
        );
        return;
    }

    let _ = Command::new(guard_path)
        .arg("--pid")
        .arg(std::process::id().to_string())
        .arg("--session")
        .arg(session_id)
        .arg("--backup")
        .arg(backup_path)
        .spawn();
}
