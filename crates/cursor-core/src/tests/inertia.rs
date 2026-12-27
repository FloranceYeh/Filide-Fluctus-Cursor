use super::*;

#[test]
fn hotspot_remains_fixed() {
    let anchor = Vec2::new(9.2, 5.4);
    let out = VisualInertia::apply_anchored_drag(anchor, anchor, Vec2::new(10.0, -5.0), 22.0);
    assert_eq!(out, anchor);
}

#[test]
fn tail_cannot_collapse_past_hotspot() {
    let anchor = Vec2::ZERO;
    let tail = Vec2::new(0.0, 20.0);
    let out = VisualInertia::apply_anchored_drag(tail, anchor, Vec2::new(0.0, -40.0), 20.0);
    assert!(out.y >= 20.0 * 0.48 - 1e-4);
}

#[test]
fn inertia_settles_after_low_rate_and_jitter() {
    let mut i = VisualInertia::default();
    for n in 0..200 {
        let dt = if n % 7 == 0 { 0.05 } else { 1.0 / 32.0 };
        i.step_tuned(
            if n < 8 {
                Vec2::new(900.0, 0.0)
            } else {
                Vec2::ZERO
            },
            dt,
            38.0,
            1.2,
        );
        assert!(i.amount().is_finite());
    }
    assert!(i.is_settled(0.005));
}
