use super::*;

#[test]
fn topmost_requires_the_same_blocker_and_respects_global_cooldown() {
    use RecoveryAction::*;
    let mut recovery = TopmostRecovery::default();
    assert_eq!(recovery.update(0.0, Some(1)), Wait);
    assert_eq!(recovery.update(0.04, Some(2)), Wait);
    assert_eq!(recovery.update(0.08, Some(2)), Wait);
    assert_eq!(recovery.update(0.11, Some(2)), Raise);
    assert_eq!(recovery.update(0.12, None), Wait);
    assert_eq!(recovery.update(0.13, Some(3)), Wait);
    assert_eq!(recovery.update(0.21, Some(3)), Fallback);
    assert_eq!(recovery.update(0.62, Some(3)), Raise);
}

#[test]
fn persistent_or_reclaiming_peers_eventually_yield_to_static() {
    use RecoveryAction::*;
    for gap in [None, Some(1)] {
        let mut recovery = TopmostRecovery::default();
        assert_eq!(recovery.update(0.0, Some(1)), Wait);
        assert_eq!(recovery.update(0.07, Some(1)), Raise);
        assert_eq!(recovery.update(0.08, gap), Wait);
        recovery.update(0.10, Some(1));
        assert_eq!(recovery.update(0.60, Some(1)), Raise);
        assert_eq!(recovery.update(0.61, gap), Wait);
        recovery.update(0.62, Some(1));
        assert_eq!(recovery.update(0.70, Some(1)), Fallback);
        assert_eq!(recovery.update(2.00, Some(1)), Fallback);
        assert_eq!(recovery.update(2.01, None), Wait);
        assert_eq!(recovery.update(2.02, Some(1)), Wait);
        assert_eq!(recovery.update(2.10, Some(1)), Raise);
    }
}

#[test]
fn desktop_frame_failures_are_retried() {
    let err = anyhow::Error::from(PlatformError::Win32("GetCursorInfo failed".to_owned()))
        .context("sampling cursor");
    assert!(retryable_frame_error(&err));
    assert!(!retryable_frame_error(
        &PlatformError::UnsupportedPlatform.into()
    ));
    assert!(!retryable_frame_error(&anyhow::anyhow!(
        "invalid cursor geometry"
    )));
}

#[test]
fn drag_image_raise_lifts_immediately_and_bounds_retries() {
    let mut raise = DragImageRaise::default();
    assert!(!raise.should_raise(0.0, None));
    assert!(raise.should_raise(0.05, Some(10)));
    assert!(!raise.should_raise(0.20, Some(10)));
    assert!(raise.should_raise(0.56, Some(10)));
    assert!(!raise.should_raise(1.20, Some(10)));
    // Leaving drag image resets attempt count once cooldown expires.
    assert!(!raise.should_raise(1.25, None));
    assert!(raise.should_raise(1.60, Some(20)));
    assert!(!raise.should_raise(1.70, Some(10)));
    assert!(raise.should_raise(2.70, Some(10)));
}

#[test]
fn capture_affinity_retries_after_first_failure_and_recovers() {
    let mut sync = CaptureAffinitySync::new(false);
    let mut attempts = 0usize;

    let first = sync.sync(0.0, true, true, |_| {
        attempts += 1;
        Err::<(), &str>("transient error")
    });
    assert!(matches!(first, Some(Err(_))));
    assert!(!sync.applied());
    assert!(sync.should_warn(0.0));
    assert!(!sync.should_warn(1.0));

    // Inside initial 250ms backoff window -> no retry yet.
    assert!(sync
        .sync(0.10, true, false, |_| Ok::<(), &str>(()))
        .is_none());
    assert_eq!(attempts, 1);

    // After backoff expires -> retries and recovers automatically.
    let recovered = sync.sync(0.26, true, false, |_| {
        attempts += 1;
        Ok::<(), &str>(())
    });
    assert!(matches!(recovered, Some(Ok(()))));
    assert!(sync.applied());
    assert_eq!(attempts, 2);

    // Once applied matches desired, subsequent frames do zero syscalls.
    assert!(sync
        .sync(1.0, true, false, |_| {
            attempts += 1;
            Ok::<(), &str>(())
        })
        .is_none());
    assert_eq!(attempts, 2);
}

#[test]
fn capture_affinity_backs_off_on_persistent_failure_and_handles_target_reversal() {
    let mut sync = CaptureAffinitySync::new(false);
    let mut attempts = 0usize;
    let mut warnings = 0usize;

    // Simulate 600 frames (10s at 60fps) of persistent failure.
    for frame in 0..600 {
        let t = frame as f64 / 60.0;
        if let Some(Err(())) = sync.sync(t, true, false, |_| {
            attempts += 1;
            Err::<(), ()>(())
        }) {
            if sync.should_warn(t) {
                warnings += 1;
            }
        }
    }
    // Exponential backoff (0, 0.25, 0.75, 1.75, 3.75, 7.75) keeps attempts bounded and logs rate-limited.
    assert!(attempts <= 7, "expected bounded retries, got {attempts}");
    assert_eq!(warnings, 1);
    assert!(!sync.applied());

    // Target reverses back to `false` (already matches actual applied state) -> clears pending immediately.
    assert!(sync
        .sync(10.01, false, false, |_| {
            attempts += 1;
            Ok::<(), ()>(())
        })
        .is_none());

    // Target switches to `true` again -> immediately attempts without waiting for stale backoff.
    let retry_now = sync.sync(10.02, true, false, |_| {
        attempts += 1;
        Ok::<(), ()>(())
    });
    assert!(matches!(retry_now, Some(Ok(()))));
    assert!(sync.applied());
}

struct SimulatedExcludeToggleHarness {
    config: Config,
    tray_checked: bool,
    overlay_excluded: bool,
    capture_affinity: CaptureAffinitySync,
    remote_active: bool,
    config_path: PathBuf,
    now_sec: f64,
}

impl SimulatedExcludeToggleHarness {
    fn new(config_path: PathBuf, initial: Config) -> Self {
        let initial_exclude = initial.exclude_from_capture;
        Self {
            config: initial,
            tray_checked: initial_exclude,
            overlay_excluded: initial_exclude,
            capture_affinity: CaptureAffinitySync::new(initial_exclude),
            remote_active: false,
            config_path,
            now_sec: 1.0,
        }
    }

    fn effective_exclude(&self) -> bool {
        let compat = self.config.resolved_remote_control_compat();
        self.config.exclude_from_capture
            && !(self.remote_active && compat == RemoteControlCompat::AllowCapture)
    }

    fn sync_overlay(&mut self, force: bool) {
        let desired = self.effective_exclude();
        let overlay = &mut self.overlay_excluded;
        let _ = self
            .capture_affinity
            .sync(self.now_sec, desired, force, |exclude| {
                *overlay = exclude;
                Ok::<(), ()>(())
            });
    }

    fn apply_external_reload(&mut self, updated: Config) {
        let changed = self.config.exclude_from_capture != updated.exclude_from_capture;
        self.config = updated;
        self.sync_overlay(changed);
        if changed {
            self.tray_checked = self.config.exclude_from_capture;
        }
    }

    /// Simulates either a global hotkey press (`from_tray_click = false`) or a Win32 tray
    /// `CheckMenuItem` click (`from_tray_click = true`, where Windows auto-flips the visual
    /// checkmark before dispatching `MenuEvent`).
    fn trigger_toggle(&mut self, from_tray_click: bool) -> bool {
        self.now_sec += 0.1;
        if from_tray_click {
            self.tray_checked = !self.tray_checked;
        }
        let path = self.config_path.clone();
        match execute_exclude_from_capture_toggle(&self.config, |mutate| {
            update_config(&path, mutate)
        }) {
            ExcludeToggleOutcome::Persisted(updated) => {
                let updated = *updated;
                let changed = self.config.exclude_from_capture != updated.exclude_from_capture;
                self.config = updated;
                self.sync_overlay(changed);
                self.tray_checked = self.config.exclude_from_capture;
                true
            }
            ExcludeToggleOutcome::RolledBack { .. } => {
                self.sync_overlay(true);
                self.tray_checked = self.config.exclude_from_capture;
                false
            }
        }
    }
}

#[allow(clippy::expect_used)]
fn unique_runtime_test_dir(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ffc-runtime-toggle-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
#[allow(clippy::expect_used)]
fn exclude_toggle_first_save_failure_rolls_back_and_recovers_on_next_toggle() {
    let dir = unique_runtime_test_dir("first-fail");
    let cfg_path = dir.join("config.json");
    let initial = Config {
        exclude_from_capture: true,
        ..Config::default()
    };
    cursor_platform::save_config_atomic(&cfg_path, &initial).expect("write initial");

    let mut rt = SimulatedExcludeToggleHarness::new(cfg_path.clone(), initial.clone());

    // Simulate save failure (e.g. lock timeout or unreadable/corrupted file during toggle 1).
    let lock_path = dir.join(".config.json.lock");
    let lock_holder = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&lock_path)
            .expect("hold config lock")
    };

    // Toggle 1 (via hotkey) fails -> must roll back completely; no memory/disk divergence.
    assert!(!rt.trigger_toggle(false));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);
    assert!(rt.capture_affinity.applied());

    // Release lock so persistence recovers.
    drop(lock_holder);
    let on_disk_after_fail = cursor_platform::load_config(&cfg_path).expect("load after fail");
    assert!(on_disk_after_fail.exclude_from_capture);

    // Toggle 2 (storage recovered): visible state is `true`, so user toggles it cleanly to `false`.
    assert!(rt.trigger_toggle(false));
    assert!(!rt.config.exclude_from_capture);
    assert!(!rt.tray_checked);
    assert!(!rt.overlay_excluded);
    assert!(
        !cursor_platform::load_config(&cfg_path)
            .expect("load after toggle 2")
            .exclude_from_capture
    );

    // Toggle 3: visible state is `false`, user re-enables screenshot hiding -> `true` everywhere.
    assert!(rt.trigger_toggle(false));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);
    assert!(
        cursor_platform::load_config(&cfg_path)
            .expect("load after toggle 3")
            .exclude_from_capture
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn exclude_toggle_consecutive_save_failures_keep_runtime_tray_overlay_and_disk_consistent() {
    let dir = unique_runtime_test_dir("consecutive-fail");
    let cfg_path = dir.join("config.json");
    let initial = Config {
        exclude_from_capture: true,
        ..Config::default()
    };
    cursor_platform::save_config_atomic(&cfg_path, &initial).expect("write initial");

    let mut rt = SimulatedExcludeToggleHarness::new(cfg_path.clone(), initial);
    // Corrupt disk JSON to trigger immediate deterministic save failures without sleeping.
    std::fs::write(&cfg_path, "{corrupted").expect("corrupt config");

    // Tray click auto-flips Win32 checkmark; rollback must restore tray_checked to `true`.
    assert!(!rt.trigger_toggle(true));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);

    // Consecutive hotkey failure also keeps everything strictly `true`.
    assert!(!rt.trigger_toggle(false));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);

    // Second tray click failure still keeps everything strictly `true`.
    assert!(!rt.trigger_toggle(true));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);

    // Restore valid config -> next tray click cleanly toggles `true -> false`.
    cursor_platform::save_config_atomic(
        &cfg_path,
        &Config {
            exclude_from_capture: true,
            ..Config::default()
        },
    )
    .expect("restore valid config");
    assert!(rt.trigger_toggle(true));
    assert!(!rt.config.exclude_from_capture);
    assert!(!rt.tray_checked);
    assert!(!rt.overlay_excluded);
    assert!(
        !cursor_platform::load_config(&cfg_path)
            .expect("load recovered")
            .exclude_from_capture
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn exclude_toggle_after_failure_preserves_external_edits_and_respects_visible_state() {
    let dir = unique_runtime_test_dir("external-edit");
    let cfg_path = dir.join("config.json");
    let initial = Config {
        exclude_from_capture: true,
        max_fps: 144,
        ..Config::default()
    };
    cursor_platform::save_config_atomic(&cfg_path, &initial).expect("write initial");

    let mut rt = SimulatedExcludeToggleHarness::new(cfg_path.clone(), initial);

    // 1. Trigger a failed toggle first.
    std::fs::write(&cfg_path, "{invalid").expect("corrupt config");
    assert!(!rt.trigger_toggle(true));
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);

    // 2. External process (GUI) writes a valid config modifying another field (`max_fps = 120`)
    //    while keeping `exclude_from_capture = true`.
    let gui_edit_1 = Config {
        exclude_from_capture: true,
        max_fps: 120,
        ..Config::default()
    };
    cursor_platform::save_config_atomic(&cfg_path, &gui_edit_1).expect("gui write 1");

    // Runtime toggles before polling the GUI edit: must flip `true -> false` AND keep `max_fps = 120`.
    assert!(rt.trigger_toggle(false));
    assert!(!rt.config.exclude_from_capture);
    assert_eq!(rt.config.max_fps, 120);
    assert!(!rt.tray_checked);
    assert!(!rt.overlay_excluded);
    let disk_after_1 = cursor_platform::load_config(&cfg_path).expect("load disk 1");
    assert!(!disk_after_1.exclude_from_capture);
    assert_eq!(disk_after_1.max_fps, 120);

    // 3. External process (GUI) updates `exclude_from_capture = true` and `max_fps = 165`.
    //    Before Runtime polls, visible state is still `false`, so clicking tray (`false -> true`)
    //    must converge all four (Runtime, disk, tray, overlay) to `true` and preserve `max_fps = 165`.
    let gui_edit_2 = Config {
        exclude_from_capture: true,
        max_fps: 165,
        ..disk_after_1
    };
    cursor_platform::save_config_atomic(&cfg_path, &gui_edit_2).expect("gui write 2");
    assert!(rt.trigger_toggle(true));
    assert!(rt.config.exclude_from_capture);
    assert_eq!(rt.config.max_fps, 165);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);
    let disk_after_2 = cursor_platform::load_config(&cfg_path).expect("load disk 2");
    assert!(disk_after_2.exclude_from_capture);
    assert_eq!(disk_after_2.max_fps, 165);

    // 4. External process (GUI) updates `exclude_from_capture = false`, Runtime polls it first,
    //    then user toggles again -> must flip `false -> true`.
    let gui_edit_3 = Config {
        exclude_from_capture: false,
        max_fps: 90,
        ..disk_after_2
    };
    cursor_platform::save_config_atomic(&cfg_path, &gui_edit_3).expect("gui write 3");
    rt.apply_external_reload(cursor_platform::load_config(&cfg_path).expect("reload 3"));
    assert!(!rt.config.exclude_from_capture);
    assert!(!rt.tray_checked);
    assert!(!rt.overlay_excluded);

    assert!(rt.trigger_toggle(false));
    assert!(rt.config.exclude_from_capture);
    assert_eq!(rt.config.max_fps, 90);
    assert!(rt.tray_checked);
    assert!(rt.overlay_excluded);

    // 5. While remote control compat (`AllowCapture`) is active, overlay stays un-excluded
    //    while Runtime/tray/disk stay consistent with user's `exclude_from_capture` setting.
    rt.remote_active = true;
    rt.sync_overlay(true);
    assert!(!rt.overlay_excluded);
    assert!(rt.config.exclude_from_capture);
    assert!(rt.tray_checked);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn static_fallback_renders_off_center_pack_without_clipping() -> Result<()> {
    let pack_json = r##"{
        "schema_version": 1,
        "name": "OffCenterTest",
        "version": "1.0.0",
        "author": "Test",
        "canvas_size": 32.0,
        "palette": {
            "supports_seed": false,
            "default_seed": [5, 150, 105]
        },
        "cursors": {
            "light": {
                "normal": {
                    "hotspot": [2.0, 2.0],
                    "center": [16.0, 16.0],
                    "shapes": [
                        {
                            "fill": "#112233",
                            "cmds": [
                                { "op": "M", "p": [0.0, 0.0] },
                                { "op": "L", "p": [32.0, 0.0] },
                                { "op": "L", "p": [32.0, 32.0] },
                                { "op": "L", "p": [0.0, 32.0] },
                                { "op": "Z" }
                            ]
                        }
                    ]
                }
            },
            "dark": {}
        }
    }"##;
    let pack = cursor_core::CursorPack::from_json_str(pack_json)
        .map_err(|err| anyhow::anyhow!("failed to parse test pack: {err}"))?;

    for dpi_scale in [1.0f32, 2.0f32] {
        let mut renderer = RigVectorRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE, ThemeVariant::Light)?;
        renderer.set_pack(pack.clone());
        renderer.set_base_scale(1.0);
        // Static fallback frames are rendered in logical 32px units regardless of monitor DPI;
        // Windows magnifies the resulting HCURSOR itself.
        renderer.set_output_scale(cursor_core::CoordinateScale::ONE);

        let img = render_static_cursor_image(&mut renderer, CursorKind::Normal)?;
        assert_eq!(img.width, img.height);
        assert!(img.width <= 256);

        let stride = (img.width as usize) * 4;
        let max_offset = 29i32;
        let min_offset = -1i32;
        // All four corners relative to hotspot must be opaque (under the old 48x48 centered
        // canvas, +24..+30 at 1x DPI were clipped to transparent).
        for (dx, dy) in [
            (min_offset, min_offset),
            (max_offset, min_offset),
            (min_offset, max_offset),
            (max_offset, max_offset),
        ] {
            let px = img.hotspot_x as i32 + dx;
            let py = img.hotspot_y as i32 + dy;
            assert!(
                px >= 0 && py >= 0 && (px as u32) < img.width && (py as u32) < img.height,
                "dpi={dpi_scale} corner ({dx},{dy}) out of bounds ({px},{py}) for {}x{}",
                img.width,
                img.height
            );
            let alpha = img.rgba[(py as usize) * stride + (px as usize) * 4 + 3];
            assert!(
                alpha > 200,
                "dpi={dpi_scale} corner ({dx},{dy}) clipped (alpha={alpha})"
            );
        }
    }
    Ok(())
}

#[test]
fn static_fallback_cursor_size_is_independent_of_dpi_and_tracks_cursor_scale() -> Result<()> {
    // 32x32 filled box with a top-left hotspot, matching the off-center test pack.
    let pack_json = r##"{
        "schema_version": 1,
        "name": "LogicalSizeTest",
        "version": "1.0.0",
        "author": "Test",
        "canvas_size": 32.0,
        "palette": {
            "supports_seed": false,
            "default_seed": [5, 150, 105]
        },
        "cursors": {
            "light": {
                "normal": {
                    "hotspot": [2.0, 2.0],
                    "center": [16.0, 16.0],
                    "shapes": [
                        {
                            "fill": "#112233",
                            "cmds": [
                                { "op": "M", "p": [0.0, 0.0] },
                                { "op": "L", "p": [32.0, 0.0] },
                                { "op": "L", "p": [32.0, 32.0] },
                                { "op": "L", "p": [0.0, 32.0] },
                                { "op": "Z" }
                            ]
                        }
                    ]
                }
            },
            "dark": {}
        }
    }"##;
    let pack = cursor_core::CursorPack::from_json_str(pack_json)
        .map_err(|err| anyhow::anyhow!("failed to parse test pack: {err}"))?;

    let base_scale = static_cursor_base_scale(pack.canvas_size);
    let sizes: Vec<(f32, u32)> = [1.0f32, 1.5f32]
        .into_iter()
        .map(|cursor_size_scale| {
            let mut renderer =
                RigVectorRenderer::new(OVERLAY_SIZE, OVERLAY_SIZE, ThemeVariant::Light)?;
            renderer.set_pack(pack.clone());
            renderer.set_base_scale(base_scale * cursor_size_scale);
            // Static fallback frames are rendered in logical 32px units; Windows magnifies
            // the resulting HCURSOR itself by DPI and `CursorBaseSize`.
            renderer.set_output_scale(cursor_core::CoordinateScale::ONE);
            let img = render_static_cursor_image(&mut renderer, CursorKind::Normal)?;
            Ok((cursor_size_scale, img.width))
        })
        .collect::<Result<_>>()?;

    // A 32px cursor renders at 32px (1.0x), independent of the monitor DPI ...
    let (_, size_at_1x) = sizes[0];
    assert!(
        (32..=36).contains(&size_at_1x),
        "1.0x static cursor width {size_at_1x} should be ~32px (logical box plus padding)"
    );
    // ... and grows proportionally with the user's cursor size scale.
    let (_, size_at_15x) = sizes[1];
    assert!(
        size_at_15x > size_at_1x + 8,
        "1.5x static cursor width {size_at_15x} should be clearly larger than {size_at_1x}"
    );
    Ok(())
}
