use super::*;

#[test]
fn synchronized_center_uses_the_shape_clock_and_preserves_interrupted_position() {
    let registry = MotionRegistry::with_builtin();
    let mut config = Config::default();
    config.transition.center_mode = TransitionCenterMode::Synchronized;
    config.transition.duration_ms = 100;
    config.transition.hotspot_return_ms = 450;
    let source = Vec2::new(8.0, 12.0);
    let target = Vec2::new(-2.0, 4.0);
    let center = |kind| {
        if kind == CursorKind::Normal {
            source
        } else {
            target
        }
    };
    for id in ["path-morph", "axial-squash", "perp-squash", "scale-pop"] {
        config.motion_bindings.insert("switch".into(), id.into());
        for curve in MotionCurve::ALL {
            config.transition.curve = curve;
            let mut anim = TransitionAnimator::default();
            let start = anim.update_bound(CursorKind::Text, 0.0, &config, &registry, center);
            assert_eq!(start.center_offset, Some(source));
            let mid = anim.update_bound(CursorKind::Text, 0.05, &config, &registry, center);
            assert_eq!(mid.center_offset, Some(source.lerp(target, 0.5)));
            let mut interrupted = anim.clone();
            let next =
                interrupted.update_bound(CursorKind::Pointer, 0.0, &config, &registry, center);
            assert_eq!(next.center_offset, mid.center_offset);
            let done = anim.update_bound(CursorKind::Text, 0.05, &config, &registry, center);
            assert!(!done.active);
            assert_eq!(done.kind, CursorKind::Text);
            assert_eq!(done.center_offset, None);
            assert!(done.sample.is_neutral());
        }
    }
}

#[test]
fn center_modes_load_legacy_flags_and_round_trip() -> Result<(), serde_json::Error> {
    for (json, expected) in [
        (r#"{}"#, TransitionCenterMode::Hotspot),
        (
            r#"{"morph_by_center":false}"#,
            TransitionCenterMode::Hotspot,
        ),
        (
            r#"{"morph_by_center":true}"#,
            TransitionCenterMode::AfterMorph,
        ),
        (
            r#"{"center_mode":"hotspot"}"#,
            TransitionCenterMode::Hotspot,
        ),
        (
            r#"{"center_mode":"synchronized"}"#,
            TransitionCenterMode::Synchronized,
        ),
        (
            r#"{"center_mode":"after-morph"}"#,
            TransitionCenterMode::AfterMorph,
        ),
    ] {
        let config: TransitionConfig = serde_json::from_str(json)?;
        assert_eq!(config.center_mode, expected);
        let saved = serde_json::to_value(&config)?;
        assert!(saved.get("center_mode").is_some());
        assert!(saved.get("morph_by_center").is_none());
        let restored: TransitionConfig = serde_json::from_value(saved)?;
        assert_eq!(restored.center_mode, expected);
        assert_eq!(
            config.return_duration_ms(),
            if expected == TransitionCenterMode::AfterMorph {
                80
            } else {
                0
            }
        );
    }
    Ok(())
}

#[test]
fn bouncy_contour_rebounds_before_settling_at_the_end() {
    let cfg = TransitionConfig {
        curve: MotionCurve::SpringBouncy,
        ..Default::default()
    };
    assert_eq!(cfg.contour_progress(0.0), 0.0);
    assert!(cfg.contour_progress(1.0 / 3.0) > 1.0);
    assert!(cfg.contour_progress(2.0 / 3.0) < 1.0);
    assert_eq!(cfg.contour_progress(1.0), 1.0);
}

#[test]
fn contour_tracks_selected_duration_before_return() {
    let mut cfg = Config::default();
    cfg.transition.center_mode = TransitionCenterMode::AfterMorph;
    cfg.transition.hotspot_return_ms = 100;
    let registry = MotionRegistry::with_builtin();
    let source = Vec2::new(6.0, 10.0);
    let center = |kind| {
        if kind == CursorKind::Normal {
            source
        } else {
            Vec2::ZERO
        }
    };
    for duration in [60, 220, 500] {
        cfg.transition.duration_ms = duration;
        let mut anim = TransitionAnimator::default();
        let mut step = |dt| anim.update_bound(CursorKind::Text, dt, &cfg, &registry, center);
        for i in 1..=duration / 10 {
            let frame = step(0.01);
            assert_eq!(frame.center_offset, Some(source));
            if i * 10 == duration / 2 {
                assert!((0.7..0.9).contains(&frame.morph_t));
            }
            if i * 10 < duration {
                assert_eq!(frame.morph_from, Some(CursorKind::Normal));
            } else {
                assert_eq!(frame.morph_from, None);
                assert_eq!(frame.morph_t, 1.0);
            }
        }
        let half = step(0.05);
        assert_eq!(half.center_offset, Some(source * 0.5));
        assert!(half.active);
        let end = step(0.05);
        assert!(!end.active);
        assert_eq!(end.center_offset, None);
    }
}

#[test]
fn return_can_be_skipped_or_interrupted_without_losing_the_center() {
    let mut cfg = TransitionConfig {
        duration_ms: 60,
        center_mode: TransitionCenterMode::AfterMorph,
        hotspot_return_ms: 80,
        ..Default::default()
    };
    let mut anim = TransitionAnimator::default();
    let start = anim.update(CursorKind::Text, 0.05, &cfg);
    let mid = anim.update(CursorKind::Text, 0.05, &cfg);
    assert_eq!(mid.center_offset, start.center_offset.map(|v| v * 0.5));
    let next = anim.update(CursorKind::Pointer, 0.01, &cfg);
    assert_eq!(next.center_offset, mid.center_offset);
    cfg.hotspot_return_ms = 0;
    assert!(!anim.update(CursorKind::Pointer, 0.05, &cfg).active);
    cfg.center_mode = TransitionCenterMode::Hotspot;
    cfg.hotspot_return_ms = 450;
    assert_eq!(
        anim.update(CursorKind::Text, 0.01, &cfg).center_offset,
        None
    );
    assert!(!anim.update(CursorKind::Text, 0.05, &cfg).active);
}

#[test]
fn old_center_settings_gain_an_independent_return_duration() -> Result<(), serde_json::Error> {
    let old: TransitionConfig =
        serde_json::from_str(r#"{"duration_ms":310,"morph_by_center":true}"#)?;
    assert_eq!(old.shape_duration_ms(), 310);
    assert_eq!(old.return_duration_ms(), 80);
    let defaults: Config =
        serde_json::from_str(include_str!("../../../../assets/default-config.json"))?;
    assert_eq!(defaults.transition.hotspot_return_ms, old.hotspot_return_ms);
    assert_eq!(defaults.transition.return_duration_ms(), 0);
    Ok(())
}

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
