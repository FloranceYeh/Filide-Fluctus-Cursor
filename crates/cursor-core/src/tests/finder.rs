use super::*;

#[test]
fn shake_triggers_magnification() {
    let mut finder = PointerFinder::new(0.56, 4);
    let xs = [0.0, 100.0, 0.0, 100.0, 0.0, 100.0];
    for (i, x) in xs.into_iter().enumerate() {
        finder.update(Vec2::new(x, 0.0), i as f64 * 0.08, 4.0, true);
    }
    assert!(finder.scale() > 1.2);
}

#[test]
fn sensitivity_scales_trigger_threshold() {
    let xs = [0.0, 10.0, 0.0, 10.0, 0.0, 10.0];
    let mut low = PointerFinder::new(0.56, 4);
    let mut high = PointerFinder::new(0.56, 4);
    for (i, x) in xs.into_iter().enumerate() {
        let t = i as f64 * 0.08;
        low.update_with_sensitivity(Vec2::new(x, 0.0), t, 4.0, 0.5, true);
        high.update_with_sensitivity(Vec2::new(x, 0.0), t, 4.0, 2.0, true);
    }
    assert!(!low.is_triggered());
    assert!(high.is_triggered());
}
