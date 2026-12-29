//! Synthetic input snapshots. Each segment lasts 1/12 s, a shared frame boundary
//! at all three display rates. Edges occur once at the beginning of the segment.
use super::*;
use glam::Vec2;

const TRACK: [(f32, f32, bool, i32); 14] = [
    (1500.0, 0.0, true, 120),
    (0.0, 0.0, false, 120), // sudden stop
    (-1500.0, 0.0, true, 120),
    (1500.0, 0.0, false, -120), // reversal
    (900.0, 0.0, true, -120),
    (636.4, 636.4, false, -120),
    (0.0, 900.0, true, 0),
    (-636.4, 636.4, false, 0),
    (-900.0, 0.0, true, 0),
    (-636.4, -636.4, false, 0),
    (0.0, -900.0, true, 0),
    (636.4, -636.4, false, 0),
    (0.0, 0.0, false, 0),
    (0.0, 0.0, false, 0),
];

fn replay(hz: u32) -> Result<Vec<[f32; 6]>, String> {
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(
        MotionPack::from_json_str(include_str!(
            "../../../../assets/packs/fluctus-extra.ffmpack"
        ))
        .map_err(|e| e.to_string())?,
    );
    let config = Config::default();
    let [mut fold, mut comet] = ["extra-speed-fold", "extra-comet"].map(|id| {
        let mut binding = config.clone();
        binding.motion_bindings.insert("move".into(), id.into());
        let mut player = MovePlayer::default();
        player.configure(&binding, &registry);
        player
    });
    let mut inertia = VisualInertia::default();
    let mut click = Spring1D::default();
    let mut wheel = ScrollSpinner::default();
    let mut snap = CursorSnapshot::default();
    let mut frames = Vec::new();
    let dt = 1.0 / hz as f32;
    for (x, y, down, impulse) in TRACK {
        snap.velocity = Vec2::new(x, y);
        snap.buttons.left = down;
        for tick in 0..hz / 12 {
            snap.wheel_delta = if tick == 0 { impulse } else { 0 };
            wheel.impulse(snap.wheel_delta, &config.scroll);
            snap.position += snap.velocity * dt;
            snap.timestamp_sec += f64::from(dt);
            let lag = inertia.step_tuned(snap.velocity, dt, 24.0, 0.38);
            let pressure = click.step(f32::from(snap.buttons.left), dt, 30.0, 0.78);
            let angle = wheel.step(dt, &config.scroll);
            let frame = [
                lag.x,
                lag.y,
                pressure,
                angle,
                fold.step(&snap, dt).scale_along,
                comet.step(&snap, dt).dot_morph,
            ];
            assert!(frame.iter().all(|v| v.is_finite()));
            if tick == hz / 12 - 1 {
                frames.push(frame);
            }
        }
    }
    snap.timestamp_sec += 5.0;
    for mut player in [fold, comet] {
        assert!(player.step(&snap, 5.0).is_neutral());
        assert!(player.trail().is_empty());
    }
    assert_eq!(wheel.step(5.0, &config.scroll), 0.0);
    assert!(click.step(0.0, 5.0, 30.0, 0.78).abs() < 1e-6);
    assert!(inertia.step(Vec2::ZERO, 5.0, 24.0).length() < 1e-6);
    Ok(frames)
}

#[test]
fn matching_timestamps_have_matching_poses() -> Result<(), String> {
    let reference = replay(60)?;
    // Pin lag (x, y), press, scroll (rad), fold scale and comet progress to detect
    // simultaneous drift across all refresh rates.
    let checkpoints = [
        (0, [-0.94419, 0.0, 0.82176, 0.21008, 0.73497, 0.86347]),
        (1, [-0.28891, 0.0, 0.19816, 0.39032, 0.95317, 0.63133]),
        (2, [1.22516, 0.0, 0.80549, 0.46897, 0.60933, 1.0]),
        (7, [0.77481, -0.75788, 0.19420, -0.11558, 0.68365, 1.0]),
        (
            12,
            [-0.15362, -0.05369, -0.01596, -0.00506, 0.98166, 0.49383],
        ),
    ];
    for (index, expected) in checkpoints {
        for (a, b) in reference[index].iter().zip(expected) {
            assert!((a - b).abs() < 1e-4, "snapshot {index}: {a} vs {b}");
        }
    }
    for hz in [144, 240] {
        for (index, (a, b)) in reference.iter().zip(replay(hz)?).enumerate() {
            for (expected, actual) in a.iter().zip(b) {
                assert!(
                    (expected - actual).abs() < 1e-5,
                    "{hz} Hz snapshot {index}: {a:?} vs {b:?}"
                );
            }
        }
    }
    Ok(())
}
