use super::*;

#[test]
fn alpha_dirty_rect_bounds_and_unions_previous_frame() {
    let w = 16u32;
    let h = 16u32;
    let mut buf = vec![0u8; (w * h * 4) as usize];
    assert_eq!(compute_alpha_dirty_rect(&buf, w, h, None), None);

    // Draw a 3x2 opaque region at (4, 5) ..= (6, 6).
    for y in 5..=6 {
        for x in 4..=6 {
            let idx = ((y * w + x) * 4 + 3) as usize;
            buf[idx] = 255;
        }
    }
    let cur = compute_alpha_dirty_rect(&buf, w, h, None);
    assert_eq!(
        cur,
        Some(DirtyRect {
            x: 4,
            y: 5,
            width: 3,
            height: 2,
        })
    );
    assert_eq!(cur.map(DirtyRect::area), Some(6));

    // Union with previous frame rect at (1, 1, 2x2) to ensure stale pixels clear.
    let prev = DirtyRect {
        x: 1,
        y: 1,
        width: 2,
        height: 2,
    };
    let unioned = compute_alpha_dirty_rect(&buf, w, h, Some(prev));
    assert_eq!(
        unioned,
        Some(DirtyRect {
            x: 1,
            y: 1,
            width: 6,
            height: 6,
        })
    );

    // Empty current frame keeps previous rect so old pixels get erased.
    let empty_buf = vec![0u8; (w * h * 4) as usize];
    assert_eq!(
        compute_alpha_dirty_rect(&empty_buf, w, h, Some(prev)),
        Some(prev)
    );
}

#[test]
fn frame_budget_tracker_flags_violations_per_scenario() {
    let mut tracker = FrameBudgetTracker::default();
    let idle_budget = BudgetScenario::Idle.default_budget();
    tracker.record_frame(FrameSample {
        cpu_us: 120,
        dirty_area_px: 0,
        idle_wakeups_per_sec: 1,
        cache_bytes: 2 * 1024 * 1024,
    });
    let ok = tracker.evaluate(BudgetScenario::Idle, idle_budget);
    assert!(ok.within_budget);
    assert!(ok.violations.is_empty());

    tracker.record_frame(FrameSample {
        cpu_us: 900,
        dirty_area_px: 64,
        idle_wakeups_per_sec: 3,
        cache_bytes: 2 * 1024 * 1024,
    });
    let bad = tracker.evaluate(BudgetScenario::Idle, idle_budget);
    assert!(!bad.within_budget);
    assert_eq!(bad.violations.len(), 3);
}

#[test]
fn degradation_policy_handles_remote_low_refresh_and_no_invert() {
    let desktop = PlatformDegradationPolicy::from_capabilities(PlatformCapabilitiesHint {
        supports_pixel_invert: true,
        display_refresh_hz: 144.0,
        is_remote_session: false,
    });
    assert!(desktop.allow_pixel_invert);
    assert!(desktop.allow_supersample_2x);
    assert!(desktop.allow_particle_effects);
    assert!(!desktop.static_fallback_recommended);
    assert_eq!(desktop.target_fps_cap, 144.0);

    let no_invert_low_hz = PlatformDegradationPolicy::from_capabilities(PlatformCapabilitiesHint {
        supports_pixel_invert: false,
        display_refresh_hz: 30.0,
        is_remote_session: false,
    });
    assert!(!no_invert_low_hz.allow_pixel_invert);
    assert!(!no_invert_low_hz.allow_supersample_2x);
    assert!(!no_invert_low_hz.allow_particle_effects);
    assert_eq!(no_invert_low_hz.target_fps_cap, 30.0);

    let remote = PlatformDegradationPolicy::from_capabilities(PlatformCapabilitiesHint {
        supports_pixel_invert: true,
        display_refresh_hz: 120.0,
        is_remote_session: true,
    });
    assert!(!remote.allow_pixel_invert);
    assert!(!remote.allow_supersample_2x);
    assert!(!remote.allow_particle_effects);
    assert!(remote.static_fallback_recommended);
    assert_eq!(remote.target_fps_cap, 30.0);
}
