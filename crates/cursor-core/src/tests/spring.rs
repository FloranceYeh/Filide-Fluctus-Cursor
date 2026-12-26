use super::*;

#[test]
fn spring_converges_to_target() {
    let mut s = Spring1D::new(0.0);
    for _ in 0..120 {
        s.step(1.0, 1.0 / 120.0, 24.0, 0.86);
    }
    assert!(s.is_settled(1.0, 0.01));
}
