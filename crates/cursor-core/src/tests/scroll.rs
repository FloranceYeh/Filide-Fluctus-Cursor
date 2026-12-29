use super::*;

#[test]
fn wheel_up_and_down_rotate_opposite_directions_and_return() {
    let cfg = ScrollAnimConfig::default();
    let mut s = ScrollSpinner::default();
    s.impulse(120, &cfg);
    let a_cw = s.step(0.04, &cfg);
    assert!(a_cw > 0.0, "expected clockwise positive angle, got {a_cw}");

    let mut s2 = ScrollSpinner::default();
    s2.impulse(-120, &cfg);
    let a_ccw = s2.step(0.04, &cfg);
    assert!(
        a_ccw < 0.0,
        "expected counter-clockwise negative angle, got {a_ccw}"
    );

    for _ in 0..80 {
        s.step(0.02, &cfg);
    }
    assert!(s.is_settled());
}

#[test]
fn wheel_holds_angle_when_auto_return_disabled() {
    let cfg = ScrollAnimConfig {
        auto_return: false,
        ..ScrollAnimConfig::default()
    };
    let mut s = ScrollSpinner::default();
    s.impulse(120, &cfg);
    for _ in 0..80 {
        s.step(0.02, &cfg);
    }
    assert!(
        (s.angle_rad().to_degrees() - cfg.step_deg).abs() < 0.5,
        "expected angle to hold at {}, got {}",
        cfg.step_deg,
        s.angle_rad().to_degrees()
    );
}

#[test]
fn unlimited_scroll_allows_multi_turn_and_syncs_start_angle() {
    let cfg = ScrollAnimConfig {
        auto_return: false,
        unlimited: true,
        step_deg: 45.0,
        ..ScrollAnimConfig::default()
    };
    let mut s = ScrollSpinner::default();
    s.sync_angle_rad(90.0_f32.to_radians());
    for _ in 0..8 {
        s.impulse(120, &cfg);
    }
    for _ in 0..100 {
        s.step(0.02, &cfg);
    }
    let deg = s.angle_rad().to_degrees();
    assert!((deg - 450.0).abs() < 2.0, "expected ~450 deg, got {deg}");
}

#[test]
fn shortest_arc_return_when_unwind_disabled() {
    let cfg = ScrollAnimConfig {
        auto_return: true,
        unlimited: true,
        unwind_turns: false,
        step_deg: 60.0,
        ..ScrollAnimConfig::default()
    };
    let mut s = ScrollSpinner::default();
    // Accumulate 7 notches = 420 deg -> wrapped shortest arc is +60 deg.
    for _ in 0..7 {
        s.impulse(120, &cfg);
    }
    let a = s.step(0.02, &cfg).to_degrees();
    assert!(
        a.abs() < 180.0,
        "expected shortest-arc wrap within 180 deg, got {a}"
    );
    for _ in 0..100 {
        s.step(0.02, &cfg);
    }
    assert!(s.is_settled());
}

#[test]
fn scroll_settles_after_low_rate_and_jitter() {
    for curve in crate::MotionCurve::ALL {
        let cfg = ScrollAnimConfig {
            curve,
            ..Default::default()
        };
        let mut s = ScrollSpinner::default();
        s.impulse(120, &cfg);
        for n in 0..200 {
            let dt = if n % 7 == 0 { 0.05 } else { 1.0 / 32.0 };
            assert!(s.step(dt, &cfg).is_finite());
        }
        assert!(s.is_settled());
    }
}

#[test]
fn shortest_arc_return_avoids_whip_across_180_degrees() {
    let cfg = ScrollAnimConfig {
        auto_return: true,
        unlimited: true,
        unwind_turns: false,
        ..ScrollAnimConfig::default()
    };
    let mut s = ScrollSpinner {
        angle_deg: 175.0,
        target_deg: 190.0,
        ..Default::default()
    };
    let a = s.step(0.016, &cfg).to_degrees();
    assert!(
        (a - 175.0).abs() < 20.0,
        "expected smooth motion near 175 deg without whip, got {a}"
    );
}

#[test]
fn return_crossing_half_turn_is_independent_of_frame_partition() {
    for curve in crate::MotionCurve::ALL {
        let cfg = ScrollAnimConfig {
            curve,
            unlimited: true,
            unwind_turns: false,
            auto_return: true,
            ..Default::default()
        };
        let mut whole = ScrollSpinner {
            angle_deg: 179.0,
            target_deg: 190.0,
            velocity_deg: 600.0,
            ..Default::default()
        };
        let mut split = whole;
        whole.step(0.125, &cfg);
        for _ in 0..30 {
            split.step(1.0 / 240.0, &cfg);
        }
        assert!(
            (whole.angle_rad() - split.angle_rad()).abs() < 1e-5,
            "{curve:?}"
        );
        assert!((whole.velocity_deg - split.velocity_deg).abs() < 0.01);
    }
}
