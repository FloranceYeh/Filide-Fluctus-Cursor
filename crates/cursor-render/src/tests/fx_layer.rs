use super::{coalesce_damage_rects, FxFramePlan, FxLayerPlanner, FxLayerPolicy, ScreenRect};

#[test]
fn coalesce_merges_overlapping_and_caps_count() {
    let overlapping = [
        ScreenRect::new(10, 10, 40, 40),
        ScreenRect::new(50, 20, 30, 30), // touches right edge of first
        ScreenRect::new(300, 300, 20, 20),
    ];
    let merged = coalesce_damage_rects(&overlapping, 8);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0], ScreenRect::new(10, 10, 70, 40));

    let many: Vec<ScreenRect> = (0..12)
        .map(|i| ScreenRect::new(i * 100, 0, 20, 20))
        .collect();
    let capped = coalesce_damage_rects(&many, 4);
    assert_eq!(capped.len(), 4);
}

#[test]
fn planner_flushes_damage_then_hides_when_idle() {
    let monitor = ScreenRect::new(0, 0, 1920, 1080);
    let mut planner = FxLayerPlanner::new(FxLayerPolicy {
        idle_hide_after_sec: 0.3,
        pause_on_fullscreen: true,
        damage_padding_px: 2,
        max_damage_rects: 8,
    });

    assert_eq!(
        planner.plan_frame(0.0, monitor, &[], false),
        FxFramePlan::IdleHide
    );

    let active = planner.plan_frame(1.0, monitor, &[ScreenRect::new(-10, 50, 60, 60)], false);
    match active {
        FxFramePlan::Active { damage_rects, .. } => {
            assert_eq!(damage_rects.len(), 1);
            assert_eq!(damage_rects[0].x, 0, "clamped to monitor left edge");
        }
        other => panic!("expected Active, got {other:?}"),
    }

    // First quiet frame flushes the old damage rect so no stale pixels remain.
    match planner.plan_frame(1.05, monitor, &[], false) {
        FxFramePlan::Active { damage_rects, .. } => assert_eq!(damage_rects.len(), 1),
        other => panic!("expected Active flush, got {other:?}"),
    }

    // Past idle threshold, hides completely (zero compositor overhead).
    assert_eq!(
        planner.plan_frame(1.5, monitor, &[], false),
        FxFramePlan::IdleHide
    );
}

#[test]
fn planner_suspends_on_fullscreen_when_enabled() {
    let monitor = ScreenRect::new(0, 0, 3840, 2160);
    let mut planner = FxLayerPlanner::new(FxLayerPolicy::default());
    assert_eq!(
        planner.plan_frame(2.0, monitor, &[ScreenRect::new(100, 100, 80, 80)], true),
        FxFramePlan::SuspendedFullscreen
    );

    planner.set_policy(FxLayerPolicy {
        pause_on_fullscreen: false,
        ..FxLayerPolicy::default()
    });
    assert!(matches!(
        planner.plan_frame(2.1, monitor, &[ScreenRect::new(100, 100, 80, 80)], true),
        FxFramePlan::Active { .. }
    ));
}
