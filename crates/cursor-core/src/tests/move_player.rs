use super::*;
use crate::{MotionPack, ParamValue};
use std::collections::BTreeMap;

#[allow(clippy::expect_used)]
fn setup(id: &str) -> (Config, MotionRegistry, MovePlayer) {
    let mut registry = MotionRegistry::with_builtin();
    let extra = MotionPack::from_json_str(include_str!(
        "../../../../assets/packs/fluctus-extra.ffmpack"
    ))
    .expect("Extra pack must load");
    for motion in &extra.motions {
        assert!(registry.get(&motion.id).is_none());
    }
    registry.register_pack(extra);
    let mut config = Config::default();
    config.motion_bindings.insert("move".into(), id.into());
    let mut player = MovePlayer::default();
    player.configure(&config, &registry);
    (config, registry, player)
}

fn advance(
    player: &mut MovePlayer,
    snap: &mut CursorSnapshot,
    velocity: Vec2,
    dt: f32,
) -> MotionSample {
    snap.position += velocity * dt;
    snap.timestamp_sec += f64::from(dt);
    snap.velocity = velocity;
    player.step(snap, dt)
}

#[test]
fn fold_limits_frame_changes_and_recovers_after_stopping() {
    for fps in [30, 60, 144, 240] {
        let (_, _, mut player) = setup("extra-speed-fold");
        let dt = 1.0 / fps as f32;
        let mut snap = CursorSnapshot::default();
        let mut previous = 1.0;
        for speed in [500.0, 2200.0, 0.0] {
            for _ in 0..fps / 2 {
                let sample = advance(&mut player, &mut snap, Vec2::X * speed, dt);
                assert!((sample.scale_along - previous).abs() < 9.0 * dt);
                previous = sample.scale_along;
            }
            let expected = if speed > 1080.0 { 0.38 } else { 1.0 };
            assert!((previous - expected).abs() < 0.001);
        }
        assert!(!player.is_active());
    }
}

#[test]
fn intermittent_pointer_reports_do_not_pulse_the_scale() {
    let (_, _, mut player) = setup("extra-speed-fold");
    let mut snap = CursorSnapshot::default();
    let mut lo = 1.0_f32;
    let mut hi = 0.0_f32;
    for i in 0..150 {
        let speed = if i % 2 == 0 { 1800.0 } else { 0.0 };
        let sample = advance(&mut player, &mut snap, Vec2::X * speed, 1.0 / 144.0);
        if i > 75 {
            lo = lo.min(sample.scale_along);
            hi = hi.max(sample.scale_along);
        }
    }
    assert!(lo > 0.65 && hi < 0.73 && hi - lo < 0.04, "{lo}..{hi}");
}

#[test]
fn threshold_keeps_a_stable_dot_through_jitter_and_preserves_corners() {
    let (_, _, mut player) = setup("extra-comet");
    let mut snap = CursorSnapshot::default();
    let mut step = |v| advance(&mut player, &mut snap, v, 0.01);
    for _ in 0..20 {
        assert!(step(Vec2::X * 680.0).is_neutral());
    }
    for _ in 0..20 {
        step(Vec2::X * 1200.0);
    }
    for _ in 0..20 {
        assert_eq!(step(Vec2::X * 620.0).dot_morph, 1.0);
    }
    for _ in 0..4 {
        assert_eq!(step(Vec2::Y * 1000.0).dot_morph, 1.0);
    }
    let points = player.trail();
    assert_eq!(points[0].offset, Vec2::ZERO);
    assert_eq!(points[4].offset, Vec2::new(0.0, -40.0));
    assert!(points[5].offset.x < 0.0);
    assert!(points.windows(2).all(|p| p[0].opacity > p[1].opacity));
    let mut last = 1.0;
    for _ in 0..25 {
        let dot = advance(&mut player, &mut snap, Vec2::ZERO, 0.01).dot_morph;
        assert!((0.0..0.12).contains(&(last - dot)));
        last = dot;
    }
    assert_eq!(last, 0.0);
    assert!(player.trail().is_empty());
    assert!(!player.is_active());
}

#[test]
fn overrides_warps_and_disable_clear_trail_state() {
    let (mut config, registry, mut player) = setup("extra-comet");
    let mut snap = CursorSnapshot::default();
    for _ in 0..20 {
        advance(&mut player, &mut snap, Vec2::X * 1000.0, 0.01);
    }
    assert!(!player.trail().is_empty());
    snap.position.x += 2000.0;
    advance(&mut player, &mut snap, Vec2::ZERO, 0.01);
    assert!(player.trail().is_empty());
    config.motion_param_overrides.insert(
        "extra-comet".into(),
        BTreeMap::from([
            ("trail".into(), ParamValue::Bool(false)),
            ("dot_radius".into(), ParamValue::Float(9.0)),
        ]),
    );
    player.configure(&config, &registry);
    for _ in 0..20 {
        advance(&mut player, &mut snap, Vec2::X * 1000.0, 0.01);
    }
    let sample = advance(&mut player, &mut snap, Vec2::X * 1000.0, 0.01);
    assert_eq!(sample.dot_morph, 1.0);
    assert_eq!(sample.dot_radius, 9.0);
    assert!(player.trail().is_empty());
    config.inertia.enabled = false;
    player.configure(&config, &registry);
    assert!(!player.is_bound());
    assert!(!player.is_active());
    assert!(player.step(&snap, 0.01).is_neutral());
}

#[test]
fn direct_inputs_use_shortest_signed_turn_and_clear_after_stop() {
    let (_, _, mut player) = setup("kinetic-ink");
    let mut snap = CursorSnapshot::default();
    let v = |angle: f32| Vec2::from_angle(angle.to_radians()) * 800.0;
    let first = advance(&mut player, &mut snap, v(179.0), 0.01);
    assert!((first.scale_along - 1.08).abs() < 1e-5);
    assert_eq!(first.stroke_scale, 1.0);
    assert_eq!(first.hue_shift_deg, 0.0);
    let turn = advance(&mut player, &mut snap, v(-179.0), 0.01);
    assert!((turn.hue_shift_deg - 65.0 * 200.0 / 900.0).abs() < 0.001);
    assert!(turn.shear > 0.0 && turn.stroke_scale > 1.0);
    let reverse = advance(&mut player, &mut snap, v(179.0), 0.01);
    assert!((turn.shear + reverse.shear).abs() < 1e-5);
    let stop = advance(&mut player, &mut snap, Vec2::ZERO, 0.01);
    assert_eq!(stop.stroke_scale, 1.32);
    assert_eq!(stop.shear, 0.0);
    assert!(player.is_active());
    assert!(advance(&mut player, &mut snap, Vec2::ZERO, 0.01).is_neutral());
    assert!(!player.is_active());
    advance(&mut player, &mut snap, v(30.0), 0.3);
    assert_eq!(
        advance(&mut player, &mut snap, v(-90.0), 0.01).stroke_scale,
        1.0
    );
}

#[test]
fn physical_curve_runs_below_threshold_in_mixed_motion() -> Result<(), String> {
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(MotionPack::from_json_str(
        r#"{
        "name":"mixed", "motions":[{"name":"mixed", "id":"mixed", "applies_to":["move"],
        "move_driver":"threshold", "channels":{
            "opacity":{"input":"speed", "range":[0,400], "keys":[[0,1],[1,0.5]]},
            "rotate_deg":{"keys":[[0,10],[1,45]]}
        }}]}"#,
    )?);
    let mut config = Config::default();
    config.motion_bindings.insert("move".into(), "mixed".into());
    let mut player = MovePlayer::default();
    player.configure(&config, &registry);
    let sample = advance(
        &mut player,
        &mut CursorSnapshot::default(),
        Vec2::X * 200.0,
        0.01,
    );
    assert_eq!(sample.opacity, 0.75);
    assert_eq!(sample.rotate_deg, 0.0);
    Ok(())
}
