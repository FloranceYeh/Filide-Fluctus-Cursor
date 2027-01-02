use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use cursor_core::{
    resolve_display_mode, Config, CursorDisplayMode, CursorKind, FramePacer, MotionRegistry,
    PaceMode, PresentationGate, RemoteControlCompat, ThemeVariant,
};
use cursor_platform::CursorInput;
use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
use cursor_platform_win::fingerprint_store::{
    custom_fingerprints_path, CustomFingerprintEntry, FingerprintConfigFile, FingerprintFileWatcher,
};
use cursor_platform_win::ipc::{focus_window_by_title, ImportPipeServer};
use cursor_platform_win::overlay_win::{pump_messages, OverlayWindow};
use cursor_platform_win::remote::{
    is_remote_desktop_session, RemoteInputDetector, RemoteSessionSource,
};
use cursor_platform_win::shell_guard::{is_input_desktop, ShellGuard};
use cursor_platform_win::system_cursor::{StaticCursorImage, SystemCursorHider, SystemCursorLease};
use cursor_platform_win::timer::HighResTimerGuard;
use cursor_platform_win::tracker::CursorTracker;
use cursor_platform_win::PlatformError;
use cursor_render::{
    CursorRenderer, FrameTransform, OverlaySurfacePolicy, RigVectorRenderer, SceneAnimator,
};

use crate::settings::{update_config, ConfigWatcher};
use crate::windows_tray::{
    open_or_focus_settings, spawn_settings_gui_with_import, TrayController, TrayEvent,
};

const OVERLAY_SIZE: u32 = 384;

fn retryable_frame_error(err: &anyhow::Error) -> bool {
    matches!(
        err.downcast_ref::<PlatformError>(),
        Some(PlatformError::Win32(_))
    )
}

/// Absolute deadlines avoid adding Windows wake-up lateness to every frame. Reset after a
/// missed period or monitor switch instead of issuing a burst of overdue frames.
#[derive(Default)]
struct ActiveClock {
    deadline: Option<(Instant, Duration)>,
}

impl ActiveClock {
    fn wait(&mut self, began: Instant, period: Duration) {
        let mut next = match self.deadline {
            Some((last, prev))
                if prev == period && began.saturating_duration_since(last) < period =>
            {
                last + period
            }
            _ => began + period,
        };
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now);
        } else {
            next = now;
        }
        self.deadline = Some((next, period));
    }
}

#[derive(Default)]
struct TopmostRecovery {
    blocker: Option<isize>,
    since: f64,
    last_raise: Option<(isize, f64)>,
    attempts: u8,
}

#[derive(Debug, PartialEq, Eq)]
enum RecoveryAction {
    Wait,
    Raise,
    Fallback,
}

impl TopmostRecovery {
    fn update(&mut self, now: f64, blocker: Option<isize>) -> RecoveryAction {
        const CONFIRM_SEC: f64 = 0.064;
        const COOLDOWN_SEC: f64 = 0.5;

        if self.blocker != blocker {
            self.blocker = blocker;
            self.since = now;
            // A competing window may briefly drop behind us after each raise.
            if let Some(id) = blocker {
                if !self
                    .last_raise
                    .is_some_and(|(last, at)| last == id && now - at < 2.0 * COOLDOWN_SEC)
                {
                    self.attempts = 0;
                }
            }
        }
        let Some(id) = blocker else {
            return RecoveryAction::Wait;
        };
        if now - self.since < CONFIRM_SEC {
            return RecoveryAction::Wait;
        }
        // Wait for a fresh scan after the last attempt. Yield for the rest of
        // this obstruction if the peer keeps reclaiming the topmost position.
        if self.attempts >= 2 {
            return RecoveryAction::Fallback;
        }
        if self
            .last_raise
            .is_some_and(|(_, at)| now - at < COOLDOWN_SEC)
        {
            return RecoveryAction::Fallback;
        }
        self.last_raise = Some((id, now));
        self.since = now;
        self.attempts += 1;
        RecoveryAction::Raise
    }
}

/// Raises the dynamic overlay above a click-through `SysDragImage` drag thumbnail
/// immediately when detected, with bounded retries and no `StaticFallback` degradation.
#[derive(Default)]
struct DragImageRaise {
    hwnd: Option<isize>,
    last_raise: Option<(isize, f64)>,
    attempts: u8,
}

impl DragImageRaise {
    fn should_raise(&mut self, now: f64, drag_image: Option<isize>) -> bool {
        const COOLDOWN_SEC: f64 = 0.5;

        if self.hwnd != drag_image {
            self.hwnd = drag_image;
            if let Some(id) = drag_image {
                if !self
                    .last_raise
                    .is_some_and(|(last, at)| last == id && now - at < 2.0 * COOLDOWN_SEC)
                {
                    self.attempts = 0;
                }
            }
        }
        let Some(id) = drag_image else {
            return false;
        };
        if self.attempts >= 2 {
            return false;
        }
        if self
            .last_raise
            .is_some_and(|(_, at)| now - at < COOLDOWN_SEC)
        {
            return false;
        }
        self.last_raise = Some((id, now));
        self.attempts += 1;
        true
    }
}

/// Coordinates `SetWindowDisplayAffinity` updates using the actual applied state,
/// exponential backoff retry on failure, immediate retry on target reversal, and
/// rate-limited warning logs.
#[derive(Debug)]
struct CaptureAffinitySync {
    applied: bool,
    pending_target: Option<bool>,
    next_retry_at: f64,
    backoff_sec: f64,
    last_warn_at: Option<f64>,
}

impl CaptureAffinitySync {
    const INITIAL_BACKOFF_SEC: f64 = 0.25;
    const MAX_BACKOFF_SEC: f64 = 10.0;
    const WARN_INTERVAL_SEC: f64 = 10.0;

    fn new(initial_applied: bool) -> Self {
        Self {
            applied: initial_applied,
            pending_target: None,
            next_retry_at: 0.0,
            backoff_sec: Self::INITIAL_BACKOFF_SEC,
            last_warn_at: None,
        }
    }

    fn sync<E, F>(
        &mut self,
        now_sec: f64,
        desired: bool,
        force: bool,
        mut apply: F,
    ) -> Option<Result<(), E>>
    where
        F: FnMut(bool) -> Result<(), E>,
    {
        if self.applied == desired {
            self.pending_target = None;
            self.backoff_sec = Self::INITIAL_BACKOFF_SEC;
            return None;
        }
        let target_changed = self.pending_target != Some(desired);
        if !force && !target_changed && now_sec < self.next_retry_at {
            return None;
        }
        if force || target_changed {
            self.backoff_sec = Self::INITIAL_BACKOFF_SEC;
        }
        match apply(desired) {
            Ok(()) => {
                self.applied = desired;
                self.pending_target = None;
                self.backoff_sec = Self::INITIAL_BACKOFF_SEC;
                self.last_warn_at = None;
                Some(Ok(()))
            }
            Err(err) => {
                self.pending_target = Some(desired);
                self.next_retry_at = now_sec + self.backoff_sec;
                self.backoff_sec = (self.backoff_sec * 2.0).min(Self::MAX_BACKOFF_SEC);
                Some(Err(err))
            }
        }
    }

    fn should_warn(&mut self, now_sec: f64) -> bool {
        let emit = self
            .last_warn_at
            .map_or(true, |last| now_sec - last >= Self::WARN_INTERVAL_SEC);
        if emit {
            self.last_warn_at = Some(now_sec);
        }
        emit
    }

    #[cfg(test)]
    fn applied(&self) -> bool {
        self.applied
    }
}

/// Detects when a standard OS cursor becomes visible again while the dynamic overlay
/// expects blank system cursors (e.g. partial `SetSystemCursor` failure or OS reload)
/// and triggers rate-limited re-hiding with exponential backoff.
#[derive(Debug)]
struct BlankCursorHealthGuard {
    last_checked_hcursor: isize,
    verified_blank: bool,
    last_check_at: Option<f64>,
    next_rehide_at: f64,
    backoff_sec: f64,
    last_warn_at: Option<f64>,
}

impl Default for BlankCursorHealthGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl BlankCursorHealthGuard {
    const PERIODIC_CHECK_SEC: f64 = 0.5;
    const INITIAL_BACKOFF_SEC: f64 = 0.25;
    const MAX_BACKOFF_SEC: f64 = 2.0;
    const WARN_INTERVAL_SEC: f64 = 10.0;

    fn new() -> Self {
        Self {
            last_checked_hcursor: 0,
            verified_blank: false,
            last_check_at: None,
            next_rehide_at: 0.0,
            backoff_sec: Self::INITIAL_BACKOFF_SEC,
            last_warn_at: None,
        }
    }

    fn invalidate_verification(&mut self) {
        self.last_checked_hcursor = 0;
        self.verified_blank = false;
        self.last_check_at = None;
    }

    fn should_check(&self, now_sec: f64, hcursor: isize, force: bool) -> bool {
        if hcursor == 0 {
            return false;
        }
        if force || hcursor != self.last_checked_hcursor {
            return true;
        }
        if !self.verified_blank {
            return now_sec >= self.next_rehide_at;
        }
        self.last_check_at
            .map_or(true, |at| now_sec - at >= Self::PERIODIC_CHECK_SEC)
    }

    fn record_blank(&mut self, now_sec: f64, hcursor: isize) {
        self.last_checked_hcursor = hcursor;
        self.verified_blank = true;
        self.last_check_at = Some(now_sec);
        self.next_rehide_at = 0.0;
        self.backoff_sec = Self::INITIAL_BACKOFF_SEC;
    }

    fn record_visible_and_should_rehide(&mut self, now_sec: f64, hcursor: isize) -> bool {
        self.last_checked_hcursor = hcursor;
        self.verified_blank = false;
        self.last_check_at = Some(now_sec);
        if now_sec < self.next_rehide_at {
            return false;
        }
        self.next_rehide_at = now_sec + self.backoff_sec;
        self.backoff_sec = (self.backoff_sec * 2.0).min(Self::MAX_BACKOFF_SEC);
        true
    }

    fn should_warn(&mut self, now_sec: f64) -> bool {
        let emit = self
            .last_warn_at
            .map_or(true, |last| now_sec - last >= Self::WARN_INTERVAL_SEC);
        if emit {
            self.last_warn_at = Some(now_sec);
        }
        emit
    }
}

/// Outcome of a user-initiated `exclude_from_capture` toggle (tray menu click or global hotkey).
///
/// Consistency policy: **persist-then-apply with full rollback on save failure**.
/// - Computes `desired = !current.exclude_from_capture` from the currently visible runtime state
///   so every user action reflects what is currently displayed (overlay + tray checkmark).
/// - Performs a locked read-modify-write via `persist`, changing only `exclude_from_capture` on
///   top of the latest on-disk config so concurrent external edits (e.g. from the GUI) are never
///   overwritten by a stale in-memory snapshot.
/// - On `Persisted(updated)`: caller applies `updated` and re-syncs tray + overlay.
/// - On `RolledBack { .. }`: caller leaves in-memory config unchanged, re-syncs overlay affinity
///   to the unchanged config, and explicitly restores the tray checkmark (reverting any automatic
///   Win32 `CheckMenuItem` flip triggered by clicking the tray menu).
#[derive(Debug)]
enum ExcludeToggleOutcome {
    Persisted(Box<Config>),
    RolledBack {
        desired: bool,
        kept: bool,
        error: anyhow::Error,
    },
}

fn execute_exclude_from_capture_toggle<F>(current: &Config, persist: F) -> ExcludeToggleOutcome
where
    F: FnOnce(Box<dyn FnOnce(Option<Config>) -> Config>) -> Result<Config>,
{
    let kept = current.exclude_from_capture;
    let desired = !kept;
    let fallback = current.clone();
    let mutate: Box<dyn FnOnce(Option<Config>) -> Config> = Box::new(move |disk| {
        let mut next = disk.unwrap_or(fallback);
        next.exclude_from_capture = desired;
        next
    });
    match persist(mutate) {
        Ok(updated) => ExcludeToggleOutcome::Persisted(Box::new(updated)),
        Err(error) => ExcludeToggleOutcome::RolledBack {
            desired,
            kept,
            error,
        },
    }
}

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
    signal_poller:
        cursor_platform::LazySignalPoller<cursor_platform_win::signals::WinSystemSignalSource>,
    display_refresh: cursor_platform_win::refresh::DisplayRefresh,
    active_period: Duration,
    output_period: Duration,
    presentation_gate: PresentationGate,
    scene: SceneAnimator,
    motion_coordinates: cursor_core::MotionCoordinates,
    renderer: RigVectorRenderer,
    motion_registry: MotionRegistry,
    dpi_scale: f32,
    tray: TrayController,
    gui_children: Vec<std::process::Child>,
    import_ipc: ImportPipeServer,
    last_mode: Option<CursorDisplayMode>,
    last_config_poll_sec: f64,
    topmost_recovery: TopmostRecovery,
    drag_image_raise: DragImageRaise,
    applied_static_revision: u64,
    synced_static_cursors: Option<Vec<StaticCursorImage>>,
    cursor_pack_sigs: Vec<PackFileSignature>,
    motion_pack_sigs: Vec<PackFileSignature>,
    remote_input: RemoteInputDetector,
    rdp_session_active: bool,
    last_remote_source: RemoteSessionSource,
    capture_affinity: CaptureAffinitySync,
    blank_cursor_health: BlankCursorHealthGuard,
    last_now_sec: f64,
    desktop_suspended: bool,
    desktop_cursors_restored: bool,
}

type PackFileSignature = (String, Option<std::time::SystemTime>, Option<u64>);

fn pack_file_signatures(paths: &[String]) -> Vec<PackFileSignature> {
    paths
        .iter()
        .map(|p| {
            let meta = std::fs::metadata(p).ok();
            let mtime = meta.as_ref().and_then(|m| m.modified().ok());
            let len = meta.as_ref().map(|m| m.len());
            (p.clone(), mtime, len)
        })
        .collect()
}

impl AppRuntime {
    pub fn new(config: Config, config_path: PathBuf) -> Result<Self> {
        sync_startup_registration(config.launch_on_startup, &config_path);
        sync_file_association(config.associate_ffcpack);
        sync_motion_file_association(config.associate_ffmpack);
        sync_attachment_file_association(config.associate_ffapack);
        let pacer = FramePacer::new(config.idle_sleep_after_ms);
        let rdp_session_active = is_remote_desktop_session();
        let compat_mode = config.resolved_remote_control_compat();
        let initial_remote_source = if compat_mode != RemoteControlCompat::Off && rdp_session_active
        {
            RemoteSessionSource::RdpConfirmed
        } else {
            RemoteSessionSource::None
        };
        let initial_exclude = config.exclude_from_capture
            && !(initial_remote_source.is_active()
                && compat_mode == RemoteControlCompat::AllowCapture);
        let dpi_scale = (cursor_platform_win::dpi::system_dpi() as f32 / 96.0).clamp(1.0, 4.0);
        let overlay_edge = OverlaySurfacePolicy {
            base_logical_edge: OVERLAY_SIZE,
            min_physical_edge: OVERLAY_SIZE,
            max_physical_edge: 1024,
        }
        .physical_edge_for_dpi(dpi_scale);
        let mut overlay = OverlayWindow::new(overlay_edge, overlay_edge)?;
        overlay.set_invert_threshold(config.invert_cursor_threshold);
        let mut capture_affinity = CaptureAffinitySync::new(overlay.is_excluded_from_capture());
        if let Some(Err(err)) = capture_affinity.sync(0.0, initial_exclude, true, |exclude| {
            overlay.set_exclude_from_capture(exclude)
        }) {
            if capture_affinity.should_warn(0.0) {
                tracing::warn!(
                    ?err,
                    exclude = initial_exclude,
                    "failed to set initial overlay display affinity; will retry with backoff"
                );
            }
        }
        let mut renderer = RigVectorRenderer::new(overlay_edge, overlay_edge, config.theme)?;
        let cursor_paths = config.active_cursor_pack_paths();
        let cursor_pack_sigs = pack_file_signatures(&cursor_paths);
        apply_packs_to_renderer(&mut renderer, &cursor_paths);
        renderer.set_attachment_packs(cursor_core::load_raw_attachment_packs(
            &config.enabled_attachment_packs,
        ));
        let motion_paths = config.active_motion_pack_paths();
        let motion_pack_sigs = pack_file_signatures(&motion_paths);
        let motion_registry = load_motion_registry_paths(&motion_paths);
        let scene = SceneAnimator::new(&config, &motion_registry);
        renderer.set_seed_color(config.cursor_seed_color);
        renderer.set_supersample_2x(config.supersample_2x);
        renderer.set_base_scale(config.cursor_size_scale);
        renderer.set_output_scale(
            cursor_core::CoordinateScale::new(dpi_scale)
                .ok_or_else(|| anyhow::anyhow!("invalid DPI scale"))?,
        );
        tracing::info!(theme = ?config.theme, "initialized exact code-generated RigVectorRenderer");

        let backup_path = default_backup_path();
        let session_id = format!("pid-{}", std::process::id());
        spawn_recovery_guard(&backup_path, &session_id);
        let cursor_lease = SystemCursorLease::new(backup_path, session_id);
        let tray = TrayController::new(
            config.launch_on_startup,
            config.exclude_from_capture,
            !config.hide_tray_icon,
            config.hotkeys.clone(),
        );
        let _ = pump_messages();

        let fp_path = custom_fingerprints_path(&config_path);
        let fp_cfg = FingerprintConfigFile::load(&fp_path);
        let mut tracker = CursorTracker::new();
        tracker.set_fingerprint_registry(fp_cfg.build_registry());
        tracker.set_track_remote_pointer(compat_mode != RemoteControlCompat::Off);
        let fingerprint_watcher = FingerprintFileWatcher::new(fp_path);

        let mut shell_guard = ShellGuard::new();
        shell_guard.set_overlay_hwnd(overlay.hwnd_raw());
        shell_guard.set_cursor_scale(dpi_scale * config.cursor_size_scale);
        shell_guard.set_class_overrides(
            &config.extra_protected_shell_classes,
            &config.disabled_protected_shell_classes,
        );
        let applied_static_revision = config.static_sync_revision;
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
            signal_poller: cursor_platform::LazySignalPoller::new(
                cursor_platform_win::signals::WinSystemSignalSource::new(),
            ),
            display_refresh: Default::default(),
            active_period: Duration::from_secs_f64(1.0 / 60.0),
            output_period: Duration::from_secs_f64(1.0 / 60.0),
            presentation_gate: Default::default(),
            scene,
            motion_coordinates: Default::default(),
            renderer,
            motion_registry,
            dpi_scale,
            tray,
            gui_children: Vec::new(),
            import_ipc: ImportPipeServer::start(),
            last_mode: None,
            last_config_poll_sec: 0.0,
            topmost_recovery: TopmostRecovery::default(),
            drag_image_raise: DragImageRaise::default(),
            applied_static_revision,
            synced_static_cursors: None,
            cursor_pack_sigs,
            motion_pack_sigs,
            remote_input: RemoteInputDetector::default(),
            rdp_session_active,
            last_remote_source: initial_remote_source,
            capture_affinity,
            blank_cursor_health: BlankCursorHealthGuard::new(),
            last_now_sec: 0.0,
            desktop_suspended: false,
            desktop_cursors_restored: true,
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

    fn remote_session_source(&self) -> RemoteSessionSource {
        if self.config.resolved_remote_control_compat() == RemoteControlCompat::Off {
            return RemoteSessionSource::None;
        }
        if self.rdp_session_active {
            RemoteSessionSource::RdpConfirmed
        } else if self.remote_input.is_active() {
            RemoteSessionSource::InjectedHeuristic
        } else {
            RemoteSessionSource::None
        }
    }

    fn effective_exclude_from_capture(&self) -> bool {
        let compat = self.config.resolved_remote_control_compat();
        self.config.exclude_from_capture
            && !(self.remote_session_source().is_active()
                && compat == RemoteControlCompat::AllowCapture)
    }

    fn sync_overlay_capture_affinity(&mut self, now_sec: f64, force: bool) {
        let desired = self.effective_exclude_from_capture();
        let overlay = &mut self.overlay;
        if let Some(Err(err)) = self
            .capture_affinity
            .sync(now_sec, desired, force, |exclude| {
                overlay.set_exclude_from_capture(exclude)
            })
        {
            if self.capture_affinity.should_warn(now_sec) {
                tracing::warn!(
                    ?err,
                    exclude = desired,
                    "failed to update overlay display affinity; will retry with backoff"
                );
            }
        }
    }

    fn apply_config(&mut self, next: Config) -> Result<()> {
        self.pacer = FramePacer::new(next.idle_sleep_after_ms);
        self.shell_guard.set_class_overrides(
            &next.extra_protected_shell_classes,
            &next.disabled_protected_shell_classes,
        );
        let next_cursor_paths = next.active_cursor_pack_paths();
        let next_cursor_sigs = pack_file_signatures(&next_cursor_paths);
        if self.cursor_pack_sigs != next_cursor_sigs {
            apply_packs_to_renderer(&mut self.renderer, &next_cursor_paths);
            self.cursor_pack_sigs = next_cursor_sigs;
        }
        let next_motion_paths = next.active_motion_pack_paths();
        let next_motion_sigs = pack_file_signatures(&next_motion_paths);
        if self.motion_pack_sigs != next_motion_sigs {
            self.motion_registry = load_motion_registry_paths(&next_motion_paths);
            self.motion_pack_sigs = next_motion_sigs;
        }
        self.scene.configure(&next, &self.motion_registry);
        self.renderer.set_theme(next.theme);
        self.renderer.set_seed_color(next.cursor_seed_color);
        self.renderer.set_supersample_2x(next.supersample_2x);
        self.renderer.set_base_scale(next.cursor_size_scale);
        self.renderer
            .set_attachment_packs(cursor_core::load_raw_attachment_packs(
                &next.enabled_attachment_packs,
            ));
        self.shell_guard
            .set_cursor_scale(self.dpi_scale * next.cursor_size_scale);
        let was_fallback = self.config.shell_cursor_fallback;
        let startup_changed = self.config.launch_on_startup != next.launch_on_startup;
        let exclude_capture_changed = self.config.exclude_from_capture != next.exclude_from_capture;
        let hide_tray_changed = self.config.hide_tray_icon != next.hide_tray_icon;
        let ffc_assoc_changed = self.config.associate_ffcpack != next.associate_ffcpack;
        let ffm_assoc_changed = self.config.associate_ffmpack != next.associate_ffmpack;
        let ffa_assoc_changed = self.config.associate_ffapack != next.associate_ffapack;
        let hotkeys_changed = self.config.hotkeys != next.hotkeys;
        let sync_requested = next.shell_cursor_fallback
            && (!was_fallback || next.static_sync_revision != self.applied_static_revision);
        self.overlay
            .set_invert_threshold(next.invert_cursor_threshold);
        if self.config.hide_native_cursor != next.hide_native_cursor {
            self.last_mode = None;
            self.blank_cursor_health.invalidate_verification();
        }
        self.config = next;
        let track_remote = self.config.resolved_remote_control_compat() != RemoteControlCompat::Off;
        self.tracker.set_track_remote_pointer(track_remote);
        if !track_remote {
            self.remote_input.reset();
            self.tracker.set_watch_physical_pointer(false);
        }
        self.sync_overlay_capture_affinity(self.last_now_sec, exclude_capture_changed);
        if exclude_capture_changed {
            self.tray
                .set_exclude_from_capture(self.config.exclude_from_capture);
        }
        if !self.config.shell_cursor_fallback {
            self.synced_static_cursors = None;
            self.applied_static_revision = self.config.static_sync_revision;
            if was_fallback {
                self.last_mode = None;
            }
        } else if sync_requested {
            if let Err(err) = self.rebuild_synced_static_cursors() {
                tracing::error!(?err, "failed to rebuild synced static cursors");
            } else {
                self.applied_static_revision = self.config.static_sync_revision;
                self.last_mode = None;
            }
        }
        if startup_changed {
            self.tray.set_autostart(self.config.launch_on_startup);
            sync_startup_registration(self.config.launch_on_startup, self.config_watcher.path());
        }
        if hide_tray_changed {
            self.tray.set_visible(!self.config.hide_tray_icon);
        }
        if hotkeys_changed {
            self.tray.set_hotkeys(self.config.hotkeys.clone());
        }
        if ffc_assoc_changed {
            sync_file_association(self.config.associate_ffcpack);
        }
        if ffm_assoc_changed {
            sync_motion_file_association(self.config.associate_ffmpack);
        }
        if ffa_assoc_changed {
            sync_attachment_file_association(self.config.associate_ffapack);
        }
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
                            cursor_core::i18n::t_cur("capture.standard_cursor_skip"),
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
                    let was_blank = self.cursor_lease.is_blank();
                    if captured.is_none()
                        && was_blank
                        && self.config.hide_native_cursor
                        && !self.tray.is_paused()
                        && self.cursor_lease.restore().is_ok()
                    {
                        raw = CursorTracker::current_hcursor();
                        if raw != 0 && !self.tracker.is_known_standard_handle(raw) {
                            captured = capture_hcursor_fingerprint(raw);
                        }
                        if self.last_mode == Some(CursorDisplayMode::DynamicOverlay) {
                            if let Err(err) = self.cursor_lease.hide_native() {
                                tracing::warn!(
                                    ?err,
                                    "failed to re-hide native cursor after fingerprint capture"
                                );
                            }
                        }
                        self.last_mode = None;
                    }
                    let status_msg = if raw != 0 && self.tracker.is_known_standard_handle(raw) {
                        tracing::info!(
                            hcursor = format!("0x{raw:x}"),
                            "capture hotkey skipped known standard OS cursor"
                        );
                        cursor_core::i18n::t_cur("capture.standard_cursor_skip").to_owned()
                    } else if raw == 0 {
                        tracing::warn!("capture hotkey pressed but current HCURSOR is 0");
                        cursor_core::i18n::t_cur("capture.handle_missing").to_owned()
                    } else if let Some(fp) = captured {
                        let fp_path = self.fingerprint_watcher.path().to_path_buf();
                        let mut fp_cfg = FingerprintConfigFile::load(&fp_path);
                        if fp_cfg.contains_hash(fp.exact_hash) {
                            tracing::info!(
                                hash = format!("0x{:016x}", fp.exact_hash),
                                "captured cursor fingerprint already exists"
                            );
                            cursor_core::i18n::t_cur_fmt(
                                "capture.already_exists",
                                &[("hash", &format!("{:08x}", fp.exact_hash & 0xffff_ffff))],
                            )
                        } else {
                            let idx = fp_cfg.custom.len() + 1;
                            fp_cfg
                                .custom
                                .push(CustomFingerprintEntry::from_captured_pending(
                                    cursor_core::i18n::t_cur_fmt(
                                        "capture.pending_name",
                                        &[("idx", &idx.to_string())],
                                    ),
                                    fp,
                                ));
                            if let Err(err) = fp_cfg.save(&fp_path) {
                                tracing::warn!(?err, "failed to save captured fingerprint");
                                cursor_core::i18n::t_cur_fmt(
                                    "capture.save_failed",
                                    &[("err", &err.to_string())],
                                )
                            } else {
                                tracing::info!(
                                    hash = format!("0x{:016x}", fp.exact_hash),
                                    "queued new cursor fingerprint as pending in custom-fingerprints.json"
                                );
                                cursor_core::i18n::t_cur_fmt(
                                    "capture.captured_added",
                                    &[("hash", &format!("{:08x}", fp.exact_hash & 0xffff_ffff))],
                                )
                            }
                        }
                    } else {
                        tracing::warn!(
                            hcursor = format!("0x{raw:x}"),
                            "capture hotkey pressed but current cursor is blank or could not be extracted"
                        );
                        cursor_core::i18n::t_cur("capture.blank_or_unextractable").to_owned()
                    };
                    let signal = cursor_gui::capture_status_signal_path(self.config_watcher.path());
                    let _ = std::fs::write(&signal, status_msg);
                }
                TrayEvent::ToggleExcludeFromCapture => {
                    let config_path = self.config_watcher.path().to_path_buf();
                    match execute_exclude_from_capture_toggle(&self.config, |mutate| {
                        update_config(&config_path, mutate)
                    }) {
                        ExcludeToggleOutcome::Persisted(updated) => {
                            let updated = *updated;
                            tracing::info!(
                                exclude_from_capture = updated.exclude_from_capture,
                                "toggled screenshot/capture cursor exclusion"
                            );
                            self.apply_config(updated)?;
                            // Always sync the tray checkmark: clicking a Win32 CheckMenuItem
                            // flips it automatically before emitting MenuEvent, whereas a
                            // global hotkey leaves the menu item untouched.
                            self.tray
                                .set_exclude_from_capture(self.config.exclude_from_capture);
                        }
                        ExcludeToggleOutcome::RolledBack {
                            desired,
                            kept,
                            error,
                        } => {
                            tracing::error!(
                                ?error,
                                desired,
                                exclude_from_capture = kept,
                                "failed to save exclude_from_capture setting; rolled back toggle"
                            );
                            self.sync_overlay_capture_affinity(self.last_now_sec, true);
                            self.tray
                                .set_exclude_from_capture(self.config.exclude_from_capture);
                        }
                    }
                }
                TrayEvent::ToggleAutostart => {
                    let fallback = self.config.clone();
                    match update_config(self.config_watcher.path(), |disk| {
                        let mut next = disk.unwrap_or(fallback);
                        next.launch_on_startup = !next.launch_on_startup;
                        next
                    }) {
                        Ok(updated) => {
                            self.apply_config(updated)?;
                        }
                        Err(err) => {
                            tracing::error!(?err, "failed to save startup setting");
                            self.tray.set_autostart(self.config.launch_on_startup);
                        }
                    }
                }
                TrayEvent::ToggleElevation => {
                    if self.request_elevated_relaunch() {
                        return Ok(true);
                    }
                }
                TrayEvent::ToggleTheme => {
                    let fallback = self.config.clone();
                    match update_config(self.config_watcher.path(), |disk| {
                        let mut next = disk.unwrap_or(fallback);
                        next.theme = match next.theme {
                            ThemeVariant::Light => ThemeVariant::Dark,
                            ThemeVariant::Dark => ThemeVariant::Light,
                        };
                        next
                    }) {
                        Ok(updated) => {
                            self.apply_config(updated)?;
                        }
                        Err(err) => {
                            tracing::error!(?err, "failed to save theme setting");
                        }
                    }
                }
                TrayEvent::OpenSettings => {
                    self.prune_gui_children();
                    open_or_focus_settings(self.config_watcher.path(), &mut self.gui_children);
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

    fn poll_update_quit_signal(&mut self) -> bool {
        let signal =
            cursor_gui::update_quit_signal_path(self.config_watcher.path(), std::process::id());
        if !signal.exists() || std::fs::remove_file(&signal).is_err() {
            return false;
        }
        tracing::info!("graceful quit requested by in-app updater");
        self.terminate_gui_children();
        self.overlay.hide();
        self.extended_hider.set_hidden(false);
        let _ = self.cursor_lease.restore();
        true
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
        self.overlay.hide();
        self.extended_hider.set_hidden(false);
        if self.cursor_lease.is_blank() {
            let _ = self.restore_visible_cursors_for_fallback();
        }
        self.last_mode = None;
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
        self.last_now_sec = now_sec;
        if !is_input_desktop() {
            self.suspend_desktop();
            return Ok(PaceMode::Paused);
        }
        if now_sec - self.last_config_poll_sec >= 0.5 {
            self.last_config_poll_sec = now_sec;
            self.rdp_session_active = is_remote_desktop_session();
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

        if self.desktop_suspended {
            self.tracker.reset_input_history();
            self.motion_coordinates.reset_input_history();
            self.rdp_session_active = is_remote_desktop_session();
            self.desktop_suspended = false;
            self.desktop_cursors_restored = true;
        }
        let scheme_invalidated = self.overlay.take_cursor_scheme_invalidated();
        if scheme_invalidated {
            self.tracker.refresh_standard_cursors();
            self.blank_cursor_health.invalidate_verification();
        }
        let snap = self.tracker.sample_cursor(now_sec)?;
        let compat_mode = self.config.resolved_remote_control_compat();
        if compat_mode != RemoteControlCompat::Off {
            let activity = self.tracker.take_pointer_activity();
            self.remote_input.update(now_sec, activity);
            self.tracker
                .set_watch_physical_pointer(self.remote_input.needs_physical_tracking());
        } else {
            self.remote_input.reset();
            self.tracker.set_watch_physical_pointer(false);
        }
        let remote_source = self.remote_session_source();
        if remote_source != self.last_remote_source {
            self.last_remote_source = remote_source;
            tracing::info!(
                source = remote_source.as_str(),
                mode = compat_mode.as_str(),
                "remote control compatibility state changed"
            );
        }
        self.sync_overlay_capture_affinity(now_sec, false);
        let monitor_dpi = cursor_platform_win::dpi::dpi_for_point(
            snap.position.x.round() as i32,
            snap.position.y.round() as i32,
        );
        let new_dpi_scale = (monitor_dpi as f32 / 96.0).clamp(1.0, 4.0);
        if (new_dpi_scale - self.dpi_scale).abs() > 1e-3 {
            self.dpi_scale = new_dpi_scale;
            self.renderer.set_output_scale(
                cursor_core::CoordinateScale::new(self.dpi_scale)
                    .ok_or_else(|| anyhow::anyhow!("invalid DPI scale"))?,
            );
            self.shell_guard
                .set_cursor_scale(self.dpi_scale * self.config.cursor_size_scale);
            // Synced static cursors follow system DPI (not per-monitor DPI), so moving between
            // monitors with different scaling does not shrink them on the lower-DPI display.
        }
        let mut motion = self.motion_coordinates.normalize(
            &snap,
            cursor_core::CoordinateScale::new(self.dpi_scale)
                .ok_or_else(|| anyhow::anyhow!("invalid DPI scale"))?,
        );
        let inspection = self.shell_guard.inspect_detailed_at(
            !self.tray.is_paused(),
            snap.position.x as i32,
            snap.position.y as i32,
            snap.buttons.any(),
        );
        let mut ctx = inspection.visibility;
        ctx.fullscreen_app &= self.config.yield_on_fullscreen;
        ctx.elevated_window &= self.config.yield_on_elevated;
        ctx.remote_static_fallback =
            remote_source.is_active() && compat_mode == RemoteControlCompat::StaticCursor;
        ctx.cursor_hidden = !snap.visible;
        ctx.cursor_kind = snap.kind;
        let mode = resolve_display_mode(ctx);
        let blocker = inspection
            .topmost_blocker
            .filter(|_| mode == CursorDisplayMode::DynamicOverlay);
        let recovery = self.topmost_recovery.update(now_sec, blocker);
        let mode = if recovery == RecoveryAction::Fallback {
            CursorDisplayMode::StaticFallback
        } else {
            mode
        };
        let drag_image = inspection
            .drag_image_above
            .filter(|_| mode == CursorDisplayMode::DynamicOverlay);
        let raise_above_drag_image = self.drag_image_raise.should_raise(now_sec, drag_image);
        if mode == CursorDisplayMode::DynamicOverlay {
            motion.kind = self.shell_guard.overlay_cursor_kind(
                &inspection,
                &snap,
                self.tracker.last_source_is_custom(),
            );
        }
        let hide_extended = mode == CursorDisplayMode::DynamicOverlay
            && self.config.hide_native_cursor
            && (snap.kind.is_extended() || self.tracker.last_source_is_custom());
        self.extended_hider.set_hidden(hide_extended);

        if mode == CursorDisplayMode::StaticFallback
            && scheme_invalidated
            && self.config.shell_cursor_fallback
            && !self.tray.is_paused()
        {
            self.last_mode = None;
        }

        let mode_changed = self.last_mode != Some(mode);
        if mode_changed {
            self.presentation_gate = PresentationGate::default();
            let mut mode_applied = true;
            match mode {
                CursorDisplayMode::DynamicOverlay => {
                    let result = if self.config.hide_native_cursor {
                        self.cursor_lease.hide_native()
                    } else {
                        self.cursor_lease.restore()
                    };
                    if let Err(err) = result {
                        tracing::error!(
                            ?err,
                            "failed to prepare native cursors for overlay; will retry"
                        );
                        self.extended_hider.set_hidden(false);
                        self.overlay.hide();
                        self.last_mode = None;
                        return Ok(self.pacer.mode());
                    }
                    // The target may have changed while hidden. Start with its current pose.
                    self.scene.reset_transition(motion.kind);
                    self.overlay.show();
                }
                CursorDisplayMode::StaticFallback => {
                    self.overlay.hide();
                    mode_applied = self.restore_visible_cursors_for_fallback();
                }
                CursorDisplayMode::YieldToNative => {
                    self.overlay.hide();
                    if !self.config.hide_native_cursor && self.cursor_lease.is_hidden() {
                        if let Err(err) = self.cursor_lease.restore() {
                            tracing::error!(?err, "failed to restore native cursor; will retry");
                            mode_applied = false;
                        }
                    }
                }
                CursorDisplayMode::Hidden => self.overlay.hide(),
            }
            self.last_mode = mode_applied.then_some(mode);
            if mode != CursorDisplayMode::DynamicOverlay {
                self.blank_cursor_health.invalidate_verification();
                self.scene.reset_pointer();
            }
        }

        if mode != CursorDisplayMode::DynamicOverlay {
            self.presentation_gate = PresentationGate::default();
            let pace = self.pacer.update(now_sec, false, self.tray.is_paused());
            self.timer.set_active(pace == PaceMode::Active);
            return Ok(pace);
        }

        if self.config.hide_native_cursor && !self.tracker.last_source_is_custom() {
            let raw_hcursor = self.tracker.last_raw_hcursor();
            let force_check = mode_changed || scheme_invalidated;
            if self
                .blank_cursor_health
                .should_check(now_sec, raw_hcursor, force_check)
            {
                match cursor_platform_win::system_cursor::is_hcursor_blank(raw_hcursor) {
                    Some(true) => {
                        self.blank_cursor_health.record_blank(now_sec, raw_hcursor);
                    }
                    Some(false) => {
                        if self
                            .blank_cursor_health
                            .record_visible_and_should_rehide(now_sec, raw_hcursor)
                        {
                            if self.blank_cursor_health.should_warn(now_sec) {
                                tracing::warn!(
                                    hcursor = format!("0x{raw_hcursor:x}"),
                                    kind = ?snap.kind,
                                    scheme_invalidated,
                                    "standard OS cursor became visible while dynamic overlay was active; re-applying blank cursors"
                                );
                            }
                            match self.cursor_lease.rehide_native() {
                                Ok(()) => {
                                    if cursor_platform_win::system_cursor::is_hcursor_blank(
                                        raw_hcursor,
                                    ) == Some(true)
                                    {
                                        self.blank_cursor_health.record_blank(now_sec, raw_hcursor);
                                    }
                                }
                                Err(err) => {
                                    tracing::error!(
                                        ?err,
                                        "failed to re-hide reverted native cursors; will retry with backoff"
                                    );
                                }
                            }
                        }
                    }
                    None => {}
                }
            }
        }

        if recovery == RecoveryAction::Raise || raise_above_drag_image {
            if let Err(err) = self.overlay.ensure_topmost() {
                tracing::debug!(?err, "failed to re-assert overlay topmost z-order");
            }
            self.shell_guard.invalidate_z_order();
        }

        self.renderer
            .sync_active_attachments(&self.config, motion.kind, None);
        let sig_interest = self.renderer.required_attachment_signals();
        let (sig_snapshot, sig_changed) = self
            .signal_poller
            .poll_if_needed(sig_interest, Instant::now());
        let mut scene_frame = self.scene.step(
            &motion,
            dt,
            &self.config,
            &self.motion_registry,
            &self.renderer,
        );
        scene_frame.transform.signals = (!sig_interest.is_empty()).then_some(sig_snapshot);
        let has_activity = mode_changed || scene_frame.active || sig_changed;

        let pace = self
            .pacer
            .update(now_sec, has_activity, self.tray.is_paused());
        self.timer.set_active(pace == PaceMode::Active);

        if pace == PaceMode::Active {
            let hz = if self.config.follows_display_refresh() {
                self.display_refresh
                    .hz_at(snap.position.x as i32, snap.position.y as i32)
            } else {
                60.0
            };
            self.output_period = self.config.active_frame_period(hz);
            self.active_period = self.config.active_update_period(hz);
        }
        if self.presentation_gate.present(
            now_sec,
            self.output_period,
            self.active_period,
            pace == PaceMode::Active,
            true,
        ) {
            // Keep trails and clicks anchored to the position used when sampling them.
            let late_latch = !scene_frame.transform.needs_sampled_anchor();
            self.renderer
                .set_invert_mask_enabled(self.config.invert_cursor_paths);
            self.renderer
                .render_frame(scene_frame.kind, &scene_frame.transform)?;
            let (w, h) = self.renderer.frame_size();
            let sampled = (
                snap.position.x.round() as i32,
                snap.position.y.round() as i32,
            );
            let invert_mask = self
                .config
                .invert_cursor_paths
                .then(|| self.renderer.invert_mask())
                .flatten();
            self.overlay.present_cursor_region(
                (w, h),
                self.renderer.frame_pixels(),
                invert_mask,
                sampled,
                late_latch,
                self.renderer.comet_bounds(),
            )?;
        }

        Ok(pace)
    }

    fn restore_visible_cursors_for_fallback(&mut self) -> bool {
        if !self.tray.is_paused() {
            if let Some(images) = &self.synced_static_cursors {
                if let Err(err) = self.cursor_lease.apply_static_cursors(images) {
                    tracing::error!(
                        ?err,
                        "failed to apply synced static cursors; restoring native"
                    );
                    if let Err(rerr) = self.cursor_lease.restore() {
                        tracing::error!(?rerr, "failed to restore native cursor; will retry");
                        return false;
                    }
                }
                return true;
            }
        }
        if let Err(err) = self.cursor_lease.restore() {
            tracing::error!(?err, "failed to restore native cursor; will retry");
            return false;
        }
        true
    }

    fn suspend_desktop(&mut self) {
        if !self.desktop_suspended {
            tracing::info!("suspending cursor rendering until the input desktop is available");
            self.topmost_recovery = TopmostRecovery::default();
            self.drag_image_raise = DragImageRaise::default();
            self.shell_guard.invalidate_z_order();
            self.overlay.hide();
            self.extended_hider.set_hidden(false);
            self.desktop_cursors_restored =
                !self.cursor_lease.is_blank() || self.restore_visible_cursors_for_fallback();
            if !self.desktop_cursors_restored {
                tracing::warn!(
                    "failed to restore visible system cursors while suspending for inactive desktop; will retry"
                );
            }
            self.scene.reset_pointer();
            self.tracker.reset_input_history();
            self.motion_coordinates.reset_input_history();
            self.remote_input.reset();
            self.last_remote_source = RemoteSessionSource::None;
            self.blank_cursor_health.invalidate_verification();
            self.scene.reset_finder(&self.config);
            self.last_mode = None;
            self.presentation_gate = PresentationGate::default();
            self.desktop_suspended = true;
        } else if !self.desktop_cursors_restored || self.extended_hider.is_hidden() {
            self.extended_hider.set_hidden(false);
            if self.cursor_lease.is_blank() {
                self.desktop_cursors_restored = self.restore_visible_cursors_for_fallback();
            } else {
                self.desktop_cursors_restored = true;
            }
        }
        self.timer.set_active(false);
    }

    /// Runs the live sampling, message pump, tray polling, config hot-reload, and rendering loop.
    pub fn run_loop(&mut self) -> Result<()> {
        let start = Instant::now();
        let mut last = start;
        let mut clock = ActiveClock::default();
        let idle_poll = Duration::from_millis(4);
        let paused_poll = Duration::from_millis(16);
        let mut last_platform_error: Option<Instant> = None;

        loop {
            if !pump_messages() {
                self.terminate_gui_children();
                self.overlay.hide();
                let _ = self.cursor_lease.restore();
                break;
            }
            while let Some(import_path) = self.import_ipc.try_poll() {
                if import_path.as_os_str() == cursor_platform_win::ipc::OPEN_SETTINGS_COMMAND {
                    self.prune_gui_children();
                    open_or_focus_settings(self.config_watcher.path(), &mut self.gui_children);
                } else {
                    self.handle_import_request(&import_path);
                }
            }
            if self.handle_tray_events()?
                || self.poll_elevate_signal()
                || self.poll_update_quit_signal()
            {
                break;
            }

            let now = Instant::now();
            let now_sec = now.duration_since(start).as_secs_f64();
            let dt = now.duration_since(last).as_secs_f32();
            last = now;

            let pace = match self.step(now_sec, dt) {
                Ok(pace) => {
                    if self.desktop_suspended && is_input_desktop() {
                        self.desktop_suspended = false;
                        tracing::info!("input desktop available; resuming cursor rendering");
                    }
                    pace
                }
                // A desktop switch can happen after the preflight check. Sampling,
                // SetWindowPos and GDI submission may then fail for that frame.
                Err(err) if retryable_frame_error(&err) => {
                    if last_platform_error
                        .map_or(true, |t| now.duration_since(t) >= Duration::from_secs(5))
                    {
                        tracing::warn!(?err, "cursor frame unavailable; will retry");
                        last_platform_error = Some(now);
                    }
                    self.suspend_desktop();
                    clock = ActiveClock::default();
                    thread::sleep(Duration::from_millis(100));
                    continue;
                }
                Err(err) => return Err(err),
            };
            match pace {
                PaceMode::Active => clock.wait(now, self.active_period),
                PaceMode::Idle | PaceMode::Paused => {
                    clock = ActiveClock::default();
                    thread::sleep(if pace == PaceMode::Idle {
                        idle_poll
                    } else {
                        paused_poll
                    });
                }
            }
        }
        Ok(())
    }

    fn rebuild_synced_static_cursors(&mut self) -> Result<()> {
        let mut static_renderer =
            RigVectorRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE, self.config.theme)?;
        let cursor_paths = self.config.active_cursor_pack_paths();
        apply_packs_to_renderer(&mut static_renderer, &cursor_paths);
        static_renderer.set_seed_color(self.config.cursor_seed_color);
        static_renderer.set_supersample_2x(self.config.supersample_2x);
        static_renderer.set_base_scale(self.config.cursor_size_scale);
        // Multi-monitor static fallback sizing follows system DPI rather than shrinking to a
        // secondary monitor's lower DPI.
        let system_dpi_scale =
            (cursor_platform_win::dpi::system_dpi() as f32 / 96.0).clamp(1.0, 4.0);
        static_renderer.set_output_scale(
            cursor_core::CoordinateScale::new(system_dpi_scale)
                .ok_or_else(|| anyhow::anyhow!("invalid system DPI scale"))?,
        );
        let mut images = Vec::with_capacity(CursorKind::ALL_STANDARD.len());
        for kind in CursorKind::ALL_STANDARD {
            images.push(render_static_cursor_image(&mut static_renderer, kind)?);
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
        let deadline = Instant::now() + Duration::from_millis(600);
        for mut child in self.gui_children.drain(..) {
            while matches!(child.try_wait(), Ok(None)) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(25));
            }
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
    cursor_platform::AppPaths::discover()
        .config_dir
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

#[cfg(windows)]
fn sync_attachment_file_association(enabled: bool) {
    // Icon index 3 is our embedded `assets/ffapack-file-icon.ico` resource (id "4").
    if let Err(err) = cursor_platform_win::file_assoc::sync_attachment_pack_association(enabled, 3)
    {
        tracing::error!(
            ?err,
            enabled,
            "failed to sync HKCU .ffapack file association"
        );
    }
}

#[cfg(not(windows))]
fn sync_attachment_file_association(_enabled: bool) {}

fn render_static_cursor_image(
    renderer: &mut RigVectorRenderer,
    kind: CursorKind,
) -> Result<StaticCursorImage> {
    let rest = FrameTransform::default();
    renderer.render_frame(kind, &rest)?;
    let (w, h) = renderer.frame_size();
    Ok(StaticCursorImage::from_rendered_frame(
        kind,
        w,
        h,
        renderer.frame_pixels(),
        w / 2,
        h / 2,
    ))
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

#[cfg(test)]
#[path = "tests/runtime.rs"]
mod cadence_tests;
