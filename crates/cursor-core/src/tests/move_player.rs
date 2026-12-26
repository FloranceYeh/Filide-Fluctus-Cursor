use super::*;
use crate::MotionPack;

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
