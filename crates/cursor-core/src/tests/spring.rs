use super::*;

#[test]
fn spring_converges_to_target() {
    let mut s = Spring1D::new(0.0);
    for _ in 0..120 {
        s.step(1.0, 1.0 / 120.0, 24.0, 0.86);
    }
    assert!(s.is_settled(1.0, 0.01));
}

#[test]
fn click_presets_settle_at_low_and_jittered_update_rates() {
    for curve in crate::MotionCurve::ALL {
        let (omega, damping) = curve.spring_tuning();
        for hz in [30.0, 32.0, 59.94, 144.0] {
            for jitter in [false, true] {
                let mut s = Spring1D::default();
                let mut elapsed = 0.0;
                let mut i = 0;
                while elapsed < 5.0 {
                    let dt = if jitter && i % 7 == 0 { 0.05 } else { 1.0 / hz };
                    s.step(
                        if elapsed < 0.2 { 1.0 } else { 0.0 },
                        dt,
                        30.0 * omega,
                        (damping - 0.1).clamp(0.32, 1.0),
                    );
                    assert!(s.value.is_finite() && s.value.abs() < 2.0 && s.velocity.is_finite());
                    elapsed += dt;
                    i += 1;
                }
                assert!(
                    s.is_settled(0.0, 0.005),
                    "{curve:?} {hz}Hz jitter={jitter}: {s:?}"
                );
            }
        }
    }
}

#[test]
fn exact_step_matches_critical_solution_and_frame_partitions() {
    let mut critical = Spring1D::default();
    critical.step(1.0, 0.1, 10.0, 1.0);
    assert!((critical.value - (1.0 - 2.0 / std::f32::consts::E)).abs() < 1e-6);
    assert!((critical.velocity - 10.0 / std::f32::consts::E).abs() < 1e-6);

    for damping in [0.1, 0.78, 0.99999, 1.0, 1.00001, 2.0] {
        let mut whole = Spring1D {
            value: 0.2,
            velocity: 1.5,
        };
        let mut split = whole;
        whole.step(1.0, 0.125, 30.0, damping);
        for _ in 0..18 {
            split.step(1.0, 1.0 / 144.0, 30.0, damping);
        }
        assert!((whole.value - split.value).abs() < 1e-6);
        assert!((whole.velocity - split.velocity).abs() < 1e-5);
        whole.step(0.0, 3600.0, 30.0, damping);
        assert!(whole.is_settled(0.0, 1e-6));
    }
}
