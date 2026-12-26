use super::*;

#[test]
fn ew_resize_transition_squashes_then_completes() {
    let cfg = TransitionConfig {
        style: TransitionStyle::PerpSquash,
        duration_ms: 180,
        ..TransitionConfig::default()
    };
    let mut anim = TransitionAnimator::new(CursorKind::Normal);
    let mid_out = anim.update(CursorKind::EwResize, 0.04, &cfg);
    assert!(mid_out.active);
    assert_eq!(mid_out.kind, CursorKind::Normal);
    assert!(mid_out.scale_xy.y < 0.9);
    assert!(mid_out.scale_xy.x > 1.0);

    let mid_in = anim.update(CursorKind::EwResize, 0.08, &cfg);
    assert!(mid_in.active);
    assert_eq!(mid_in.kind, CursorKind::EwResize);

    let _ = anim.update(CursorKind::EwResize, 0.05, &cfg);
    let _ = anim.update(CursorKind::EwResize, 0.05, &cfg);
    let done = anim.update(CursorKind::EwResize, 0.05, &cfg);
    assert!(!done.active);
    assert_eq!(done.kind, CursorKind::EwResize);
    assert!((done.scale_xy - Vec2::ONE).length() < 1e-5);
}

#[test]
fn interrupted_transition_blends_without_snapping() {
    let cfg = TransitionConfig {
        style: TransitionStyle::AxialSquash,
        ..TransitionConfig::default()
    };
    let mut anim = TransitionAnimator::new(CursorKind::Normal);
    let first = anim.update(CursorKind::EwResize, 0.05, &cfg);
    assert!(first.active);
    // Interrupt mid-flight toward Text — should NOT jump back to (1,1).
    let interrupted = anim.update(CursorKind::Text, 0.002, &cfg);
    assert!(interrupted.active);
    assert!(
        (interrupted.scale_xy - first.scale_xy).length() < 0.2,
        "unexpected jump from {:?} to {:?}",
        first.scale_xy,
        interrupted.scale_xy
    );
}

#[test]
fn path_morph_emits_from_and_progress_then_settles() {
    let cfg = TransitionConfig::default();
    assert_eq!(cfg.style, TransitionStyle::PathMorph);
    let mut anim = TransitionAnimator::new(CursorKind::Normal);
    let mid = anim.update(CursorKind::Pointer, 0.05, &cfg);
    assert!(mid.active);
    assert_eq!(mid.morph_from, Some(CursorKind::Normal));
    assert_eq!(mid.kind, CursorKind::Pointer);
    assert!(mid.morph_t > 0.0);
    for _ in 0..8 {
        anim.update(CursorKind::Pointer, 0.04, &cfg);
    }
    let done = anim.update(CursorKind::Pointer, 0.04, &cfg);
    assert!(!done.active);
    assert_eq!(done.morph_from, None);
}

#[test]
fn reversing_mid_flight_smoothly_returns_to_origin() {
    let cfg = TransitionConfig {
        style: TransitionStyle::AxialSquash,
        ..TransitionConfig::default()
    };
    let mut anim = TransitionAnimator::new(CursorKind::Normal);
    let mid = anim.update(CursorKind::EwResize, 0.04, &cfg);
    assert_eq!(mid.kind, CursorKind::Normal);
    let back = anim.update(CursorKind::Normal, 0.03, &cfg);
    assert_eq!(back.kind, CursorKind::Normal);
    assert!(back.active);
    for _ in 0..8 {
        anim.update(CursorKind::Normal, 0.04, &cfg);
    }
    let settled = anim.update(CursorKind::Normal, 0.04, &cfg);
    assert!(!settled.active);
    assert!((settled.scale_xy - Vec2::ONE).length() < 1e-5);
}

#[test]
fn axial_squash_compresses_along_spine_axis() {
    let cfg = TransitionConfig {
        style: TransitionStyle::AxialSquash,
        duration_ms: 180,
        ..TransitionConfig::default()
    };
    let mut anim = TransitionAnimator::new(CursorKind::Normal);
    let mid = anim.update(CursorKind::Pointer, 0.04, &cfg);
    assert!(
        mid.scale_xy.x < 0.9,
        "expected axial compression, got {:?}",
        mid.scale_xy
    );
    assert!(
        mid.scale_xy.y > 1.0,
        "expected perpendicular compensation, got {:?}",
        mid.scale_xy
    );
}
