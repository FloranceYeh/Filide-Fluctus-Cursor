use super::*;

#[test]
fn enters_idle_after_threshold() {
    let mut p = FramePacer::new(120);
    assert_eq!(p.update(1.0, true, false), PaceMode::Active);
    assert_eq!(p.update(1.08, false, false), PaceMode::Active);
    assert_eq!(p.update(1.13, false, false), PaceMode::Idle);
    assert_eq!(p.update(1.20, false, true), PaceMode::Paused);
}
