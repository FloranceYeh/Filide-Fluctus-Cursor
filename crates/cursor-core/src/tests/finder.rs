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

#[test]
fn small_high_refresh_samples_accumulate_and_long_gaps_clear_history() {
    let mut finder = PointerFinder::new(0.56, 2);
    let mut x = 0.0;
    let mut time = 0.0;
    finder.update(Vec2::ZERO, time, 4.0, true);
    for dx in [3.0, -3.0, 3.0] {
        for _ in 0..12 {
            time += 1.0 / 240.0;
            x += dx;
            finder.update(Vec2::X * x, time, 4.0, true);
        }
    }
    assert!(finder.is_triggered());
    let mut split = finder.clone();
    for i in 1..=20 {
        split.update(Vec2::X * x, time + f64::from(i) / 240.0, 4.0, true);
    }
    finder.update(Vec2::X * x, time + 1.0 / 12.0, 4.0, true);
    assert!((finder.scale() - split.scale()).abs() < 1e-5);
    assert_eq!(finder.update(Vec2::ZERO, time + 1.0, 4.0, true), 1.0);
    assert!(!finder.is_triggered());
}
