use super::*;
use cursor_core::{MotionPack, MotionPivot, ThemeVariant};
use glam::Vec2;

#[test]
fn simultaneous_slots_keep_their_own_pivots_and_one_global_opacity() -> Result<(), String> {
    let mut registry = MotionRegistry::with_builtin();
    let mut config = Config::default();
    config.finder.required_reversals = 2;
    for (slot, event, pivot, rotation) in [
        ("move", "move", "visual-center", 1),
        ("scroll", "scroll", "hotspot", 2),
        ("click_left", "click", "hotspot", 4),
        ("finder", "finder", "visual-center", 8),
        ("switch", "switch", "visual-center", 16),
    ] {
        let json = format!(
            r#"{{"name":"{slot}","motions":[{{
            "id":"{slot}","name":"{event}","applies_to":["{event}"],"pivot":"{pivot}",
            "channels":{{"rotate_deg":{{"keys":[[0,{rotation}]]}},
                "opacity":{{"keys":[[0,0.5]]}},"translate_screen_x":{{"keys":[[0,2]]}}}}
        }}]}}"#
        );
        registry.register_pack(MotionPack::from_json_str(&json).map_err(|e| e.to_string())?);
        config.motion_bindings.insert(slot.into(), slot.into());
    }
    let renderer =
        RigVectorRenderer::new(96, 96, ThemeVariant::Light).map_err(|e| e.to_string())?;
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut snap = CursorSnapshot::default();
    for x in [0.0, 80.0, 0.0] {
        snap.position.x = x;
        snap.timestamp_sec += 0.02;
        scene.step(&snap, 0.02, &config, &registry, &renderer);
    }
    snap.position.x = 80.0;
    snap.velocity = Vec2::X * 1000.0;
    snap.timestamp_sec += 0.02;
    snap.buttons.left = true;
    snap.kind = CursorKind::Pointer;
    snap.wheel_delta = 120;
    let pose = scene
        .step(&snap, 0.02, &config, &registry, &renderer)
        .transform;
    assert_eq!(pose.motion_pivot, MotionPivot::Hotspot);
    assert_eq!(pose.motion_sample.rotate_deg, 6.0);
    assert_eq!(pose.center_sample.rotate_deg, 25.0);
    assert_eq!(pose.motion_sample.translate_screen_x, 10.0);
    assert_eq!(pose.center_sample.translate_screen_x, 0.0);
    assert_eq!(pose.motion_sample.opacity, 1.0 / 32.0);
    assert_eq!(pose.center_sample.opacity, 1.0);
    Ok(())
}

#[test]
fn wake_preserves_new_input_and_finishes_old_playback() -> Result<(), crate::RenderError> {
    let config = Config::default();
    let registry = MotionRegistry::with_builtin();
    let renderer = RigVectorRenderer::new(96, 96, ThemeVariant::Light)?;
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut snap = CursorSnapshot {
        timestamp_sec: 3.0,
        kind: CursorKind::Pointer,
        wheel_delta: 120,
        ..Default::default()
    };
    snap.buttons.left = true;
    let pose = scene
        .step(&snap, 3.0, &config, &registry, &renderer)
        .transform;
    assert_eq!(pose.morph_from, Some(CursorKind::Normal));
    assert!(pose.motion_sample.scale_along < 1.0, "{pose:?}");
    assert!(pose.scroll_angle > 0.0);
    snap.timestamp_sec += 3.0;
    snap.wheel_delta = 0;
    let pose = scene
        .step(&snap, 3.0, &config, &registry, &renderer)
        .transform;
    assert!(pose.morph_from.is_none());
    assert!(pose.motion_sample.is_neutral(), "{pose:?}");
    Ok(())
}
