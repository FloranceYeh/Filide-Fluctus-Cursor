use super::*;
use crate::CursorRenderer;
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

#[test]
fn context_priority_drag_latching_and_loop_reentry() -> Result<(), String> {
    let mut config = Config::default();
    let mut registry = MotionRegistry::with_builtin();
    for (i, slot) in cursor_core::context::CONTEXT_SLOTS.into_iter().enumerate() {
        let id = i + 1;
        registry.register_pack(MotionPack::from_json_str(&format!(r#"{{"name":"{slot}","motions":[{{
            "id":"{slot}","name":"{slot}","applies_to":["context"],
            "channels":{{"hue_shift_deg":{{"keys":[[0,{id}]]}},"opacity":{{"keys":[[0,1],[0.5,0.5],[1,1]]}}}}
        }}]}}"#))?);
        config.motion_bindings.insert(slot.into(), slot.into());
    }
    config.transition.enabled = false;
    config.context_idle_after_sec = 0.5;
    let renderer =
        RigVectorRenderer::new(96, 96, ThemeVariant::Light).map_err(|e| e.to_string())?;
    let mut scene = SceneAnimator::new(&config, &registry);
    let mut snap = CursorSnapshot::default();
    let mut step = |kind, down, x, dt: f32| {
        snap.timestamp_sec += f64::from(dt);
        snap.kind = kind;
        snap.buttons.left = down;
        snap.position.x = x;
        let frame = scene.step(&snap, dt, &config, &registry, &renderer);
        frame.transform.motion_sample
    };
    use CursorKind::*;
    assert_eq!(step(Normal, false, 0.0, 0.01).hue_shift_deg, 0.0);
    assert_eq!(step(Normal, false, 0.0, 0.55).hue_shift_deg, 1.0);
    assert!((step(Normal, false, 0.0, 1.8).opacity - 0.5).abs() < 1e-5);
    assert_eq!(step(Pointer, false, 0.0, 0.01).hue_shift_deg, 4.0);
    assert_eq!(step(Pointer, true, 0.0, 0.01).hue_shift_deg, 0.0);
    assert_eq!(step(Text, true, 1.0, 0.01).hue_shift_deg, 0.0);
    assert_eq!(step(Text, true, 40.0, 0.01).hue_shift_deg, 3.0);
    assert_eq!(step(VerticalText, true, 0.0, 0.01).hue_shift_deg, 3.0);
    assert_eq!(step(Normal, true, 0.0, 0.01).hue_shift_deg, 2.0);
    assert_eq!(step(Wait, true, 0.0, 0.01).hue_shift_deg, 5.0);
    assert_eq!(step(Progress, false, 0.0, 0.01).hue_shift_deg, 5.0);
    assert_eq!(step(Grabbing, false, 0.0, 0.01).hue_shift_deg, 2.0);
    assert_eq!(step(Normal, false, 0.0, 0.01).hue_shift_deg, 0.0);
    assert!(scene.idle_delay().is_some());
    config.motion_bindings.clear();
    scene.configure(&config, &registry);
    assert!(scene.idle_delay().is_none());
    // Flush the last release spring before the pacer returns to idle.
    snap.timestamp_sec += 3.0;
    assert!(scene.step(&snap, 3.0, &config, &registry, &renderer).active);
    snap.timestamp_sec += 0.01;
    assert!(
        !scene
            .step(&snap, 0.01, &config, &registry, &renderer)
            .active
    );
    Ok(())
}

#[test]
fn clicks_stay_at_press_location_without_touching_invert_mask() -> Result<(), crate::RenderError> {
    let mut config = Config::default();
    config
        .motion_bindings
        .insert("click_left".into(), "click-sparks".into());
    let registry = MotionRegistry::with_builtin();
    for ssaa in [false, true] {
        let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
        renderer.set_supersample_2x(ssaa);
        let mut scene = SceneAnimator::new(&config, &registry);
        let mut snap = CursorSnapshot::default();
        snap.buttons.left = true;
        let first = scene.step(&snap, 0.01, &config, &registry, &renderer);
        assert_eq!(first.transform.clicks[0].offset, Vec2::ZERO);
        snap.position.x = 30.0;
        snap.timestamp_sec = 0.04;
        let frame = scene.step(&snap, 0.04, &config, &registry, &renderer);
        assert!(frame.active && frame.transform.has_screen_effects());
        assert_eq!(frame.transform.hotspot, Vec2::ZERO);
        assert_eq!(frame.transform.clicks.len(), 1);
        let click = frame.transform.clicks[0];
        assert_eq!(click.offset, -snap.position);
        assert!(click.ripple > 0.0 && click.particles > 0.0);
        let base = FrameTransform {
            clicks: &[],
            ..frame.transform
        };
        renderer.render_frame(frame.kind, &base)?;
        let before = renderer.frame_pixels().to_vec();
        let mask = renderer.invert_mask().map(<[u8]>::to_vec);
        assert!(mask.is_some());
        for (ripple, particles) in [(0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
            let clicks = [crate::transform::ClickEffect {
                ripple,
                particles,
                ..click
            }];
            renderer.render_frame(
                frame.kind,
                &FrameTransform {
                    clicks: &clicks,
                    ..base
                },
            )?;
            assert_ne!(before.as_slice(), renderer.frame_pixels());
            assert_eq!(renderer.invert_mask(), mask.as_deref());
        }
        snap.timestamp_sec += 1.0;
        snap.buttons.left = false;
        let finished = scene.step(&snap, 1.0, &config, &registry, &renderer);
        assert!(!finished.transform.has_screen_effects());
        renderer.render_frame(finished.kind, &finished.transform)?;
        assert_eq!(renderer.frame_pixels(), before);
    }
    Ok(())
}

#[test]
fn outgoing_anchors_are_preserved_for_morph_and_cleared_on_reset() -> Result<(), crate::RenderError>
{
    let config = Config::default();
    let registry = MotionRegistry::with_builtin();
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Dark)?;
    let mut scene = SceneAnimator::new(&config, &registry);
    scene.reset_transition(CursorKind::Help);
    let mut snap = CursorSnapshot {
        kind: CursorKind::Help,
        velocity: Vec2::X * 900.0,
        ..Default::default()
    };
    let frame = scene.step(&snap, 0.04, &config, &registry, &renderer);
    let offset = frame.transform.rig_offsets;
    assert_ne!(offset, Default::default());
    renderer.render_frame(frame.kind, &frame.transform)?;
    let deformed = renderer.frame_pixels().to_vec();
    renderer.render_frame(
        frame.kind,
        &FrameTransform {
            rig_offsets: Default::default(),
            ..frame.transform
        },
    )?;
    assert_ne!(deformed, renderer.frame_pixels());
    snap.kind = CursorKind::Normal;
    let frame = scene.step(&snap, 0.01, &config, &registry, &renderer);
    assert_eq!(frame.transform.source_offsets, offset);
    assert_eq!(frame.transform.rig_offsets, Default::default());
    scene.reset_pointer();
    let frame = scene.step(&snap, 0.01, &config, &registry, &renderer);
    assert_eq!(frame.transform.source_offsets, Default::default());
    Ok(())
}

#[test]
fn idle_still_triggers_on_link_when_hover_link_is_unbound() {
    let mut cfg = Config {
        context_idle_after_sec: 0.5,
        ..Config::default()
    };
    cfg.motion_bindings
        .insert("idle".to_owned(), "context-breathe".to_owned());
    let mut player = cursor_core::ContextPlayer::default();
    player.configure(&cfg, &MotionRegistry::with_builtin());

    let mut snap = CursorSnapshot {
        kind: CursorKind::Pointer,
        timestamp_sec: 1.0,
        ..CursorSnapshot::default()
    };
    let idle_ms = cfg.context_idle_after_ms();
    assert!(player
        .step(&snap, cursor_core::ButtonMask::default(), idle_ms)
        .is_none());
    snap.timestamp_sec = 1.6;
    assert!(player
        .step(&snap, cursor_core::ButtonMask::default(), idle_ms)
        .is_some());
}

const V31_UNIVERSAL_TEST_PACK: &str = r#"{
  "format_version": 3,
  "name": "v3.1 Universal Test Pack",
  "version": "3.1.0",
  "motions": [
    {
      "id": "test-move-velocity",
      "name": "Test Move Velocity",
      "applies_to": ["move"],
      "playback": { "duration_ms": 600, "repeat": "loop" },
      "channels": {
        "rotate_deg": { "keys": [[0.0, 0.0], [1.0, 6.0]] }
      },
      "overlay_paths": [
        {
          "shape": "arc",
          "layer": "behind",
          "space": "velocity",
          "anchor": "hotspot",
          "radius": 18.0,
          "start_deg": -140.0,
          "sweep_deg": 100.0,
          "stroke_width": 2.4,
          "color": [56, 189, 248]
        }
      ],
      "emitters": [
        {
          "count": 8,
          "shape": "star",
          "layer": "behind",
          "space": "velocity",
          "anchor": "hotspot",
          "angle_deg": 90.0,
          "spread_deg": 60.0,
          "speed_min": 12.0,
          "speed_max": 24.0,
          "size_start": 2.0,
          "size_end": 0.4,
          "seed": 11,
          "color": [250, 204, 21]
        }
      ]
    },
    {
      "id": "test-switch-fx",
      "name": "Test Switch FX",
      "applies_to": ["switch"],
      "playback": { "duration_ms": 240 },
      "channels": {
        "scale_uniform": { "keys": [[0.0, 0.7], [1.0, 1.0]] }
      },
      "overlay_paths": [
        {
          "shape": "arc",
          "layer": "front",
          "space": "cursor",
          "anchor": "visual-center",
          "radius": 16.0,
          "start_deg": 0.0,
          "sweep_deg": 360.0,
          "stroke_width": 2.0,
          "color": [168, 85, 247]
        }
      ],
      "emitters": [
        {
          "count": 6,
          "shape": "circle",
          "layer": "front",
          "space": "cursor",
          "anchor": "visual-center",
          "angle_deg": 0.0,
          "spread_deg": 360.0,
          "speed_min": 10.0,
          "speed_max": 20.0,
          "size_start": 1.8,
          "size_end": 0.3,
          "seed": 22,
          "color": [244, 114, 182]
        }
      ]
    },
    {
      "id": "test-scroll-whip",
      "name": "Test Scroll Whip",
      "applies_to": ["scroll"],
      "playback": { "duration_ms": 360 },
      "overlay_paths": [
        {
          "shape": "arc",
          "layer": "front",
          "space": "cursor",
          "anchor": "visual-center",
          "radius": 20.0,
          "start_deg": -90.0,
          "sweep_deg": 180.0,
          "stroke_width": 2.2,
          "color": [245, 158, 11]
        }
      ]
    },
    {
      "id": "test-finder-beacon",
      "name": "Test Finder Beacon",
      "applies_to": ["finder"],
      "overlay_paths": [
        {
          "shape": "arc",
          "layer": "behind",
          "space": "cursor",
          "anchor": "visual-center",
          "radius": 22.0,
          "start_deg": 0.0,
          "sweep_deg": 360.0,
          "stroke_width": 2.4,
          "color": [52, 211, 153]
        }
      ],
      "emitters": [
        {
          "count": 8,
          "shape": "star",
          "layer": "front",
          "space": "cursor",
          "anchor": "visual-center",
          "angle_deg": 0.0,
          "spread_deg": 360.0,
          "speed_min": 14.0,
          "speed_max": 28.0,
          "size_start": 2.0,
          "size_end": 0.4,
          "seed": 33,
          "color": [250, 204, 21]
        }
      ]
    },
    {
      "id": "test-context-orbit",
      "name": "Test Context Orbit",
      "applies_to": ["context"],
      "overlay_paths": [
        {
          "shape": "arc",
          "layer": "behind",
          "space": "cursor",
          "anchor": "visual-center",
          "radius": 18.0,
          "start_deg": 0.0,
          "sweep_deg": 240.0,
          "stroke_width": 1.8,
          "color": [56, 189, 248]
        }
      ],
      "emitters": [
        {
          "count": 6,
          "shape": "square",
          "layer": "front",
          "space": "cursor",
          "anchor": "visual-center",
          "angle_deg": -90.0,
          "spread_deg": 180.0,
          "speed_min": 8.0,
          "speed_max": 16.0,
          "size_start": 1.5,
          "size_end": 0.3,
          "seed": 44,
          "color": [52, 211, 153]
        }
      ]
    }
  ]
}"#;

#[test]
fn v31_universal_driver_emits_effects_for_move_switch_scroll_finder_and_context(
) -> Result<(), String> {
    let pack = MotionPack::from_json_str(V31_UNIVERSAL_TEST_PACK)?;
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(pack);
    let mut renderer =
        RigVectorRenderer::new(160, 160, ThemeVariant::Dark).map_err(|e| e.to_string())?;
    renderer.set_base_scale(2.8);

    // 1. Move with OverlaySpace::Velocity & continuous loop_time
    let mut cfg = Config::default();
    cfg.inertia.enabled = true;
    cfg.motion_bindings
        .insert("move".into(), "test-move-velocity".into());
    let mut scene = SceneAnimator::new(&cfg, &registry);
    let mut snap = CursorSnapshot {
        position: Vec2::ZERO,
        velocity: Vec2::new(1200.0, 0.0),
        timestamp_sec: 0.0,
        ..Default::default()
    };
    let mut saw_move_fx = false;
    for step in 0..15 {
        snap.position.x = step as f32 * 20.0;
        snap.timestamp_sec = step as f64 / 60.0;
        let frame = scene.step(&snap, 1.0 / 60.0, &cfg, &registry, &renderer);
        if !frame.transform.overlays.is_empty() && !frame.transform.emitters.is_empty() {
            assert!(frame.transform.velocity_angle.is_some());
            assert!(frame.transform.emitters[0].loop_time.is_some());
            assert!(frame
                .transform
                .overlays
                .iter()
                .all(|o| o.spec.space == cursor_core::OverlaySpace::Velocity));
            saw_move_fx = true;
        }
    }
    assert!(
        saw_move_fx,
        "move slot must emit velocity overlays/emitters"
    );

    // 2. Switch emits overlays & emitters
    cfg.transition.enabled = true;
    cfg.motion_bindings
        .insert("switch".into(), "test-switch-fx".into());
    let mut scene = SceneAnimator::new(&cfg, &registry);
    let _ = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            ..Default::default()
        },
        1.0 / 60.0,
        &cfg,
        &registry,
        &renderer,
    );
    let sw = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Pointer,
            timestamp_sec: 0.05,
            ..Default::default()
        },
        0.05,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(!sw.transform.overlays.is_empty());
    assert!(!sw.transform.emitters.is_empty());

    // 3. Scroll mirrors sign and still emits overlays on CursorKind::Text
    cfg.transition.enabled = false;
    cfg.scroll.enabled = true;
    cfg.motion_bindings
        .insert("scroll".into(), "test-scroll-whip".into());
    let mut scene = SceneAnimator::new(&cfg, &registry);
    scene.reset_transition(CursorKind::Text);
    let up = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Text,
            wheel_delta: 120,
            timestamp_sec: 0.02,
            ..Default::default()
        },
        0.02,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(!up.transform.overlays.is_empty());
    assert_eq!(up.transform.overlays[0].sign, 1.0);
    assert_eq!(up.transform.center_sample.rotate_deg, 0.0);
    let down = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Text,
            wheel_delta: -120,
            timestamp_sec: 0.04,
            ..Default::default()
        },
        0.02,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(!down.transform.overlays.is_empty());
    assert_eq!(down.transform.overlays[0].sign, -1.0);

    // 4. Finder emits overlays/emitters AND attenuates active dot_morph
    let extra = MotionPack::from_json_str(include_str!(
        "../../../../assets/packs/fluctus-extra.ffmpack"
    ))?;
    registry.register_pack(extra);
    cfg.motion_bindings
        .insert("move".into(), "extra-comet".into());
    cfg.finder.enabled = true;
    cfg.finder.required_reversals = 2;
    cfg.motion_bindings
        .insert("finder".into(), "test-finder-beacon".into());
    let mut scene = SceneAnimator::new(&cfg, &registry);
    let mut dot_peak = 0.0_f32;
    let mut finder_fx_seen = false;
    for step in 0..32 {
        let x = if step % 2 == 0 { -140.0 } else { 140.0 };
        let frame = scene.step(
            &CursorSnapshot {
                kind: CursorKind::Normal,
                position: Vec2::new(x, 0.0),
                velocity: Vec2::new(if step % 2 == 0 { -2200.0 } else { 2200.0 }, 0.0),
                timestamp_sec: step as f64 * 0.03,
                ..Default::default()
            },
            0.03,
            &cfg,
            &registry,
            &renderer,
        );
        dot_peak = dot_peak.max(frame.transform.motion_sample.dot_morph);
        if !frame.transform.overlays.is_empty()
            && frame
                .transform
                .overlays
                .iter()
                .any(|o| o.spec.space == cursor_core::OverlaySpace::Cursor)
            && !frame.transform.emitters.is_empty()
        {
            finder_fx_seen = true;
            assert!(
                frame.transform.motion_sample.dot_morph < 0.99,
                "finder must attenuate active dot_morph so magnified cursor stays visible"
            );
        }
    }
    assert!(finder_fx_seen, "finder slot must emit overlays/emitters");
    assert!(dot_peak > 0.0 || finder_fx_seen);

    // 5. Context emits looping overlays/emitters with loop_time
    cfg.motion_bindings
        .insert("hover-link".into(), "test-context-orbit".into());
    let mut scene = SceneAnimator::new(&cfg, &registry);
    let ctx_frame = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Pointer,
            timestamp_sec: 0.4,
            ..Default::default()
        },
        0.1,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(!ctx_frame.transform.overlays.is_empty());
    assert!(!ctx_frame.transform.emitters.is_empty());
    assert!(ctx_frame.transform.emitters[0].loop_time.is_some());
    Ok(())
}

#[test]
fn long_press_launch_latches_world_overlay_origin_at_release_position() -> Result<(), String> {
    let raw = r#"{
        "format_version": 3,
        "name": "Bow Launch Test",
        "motions": [
            {
                "id": "test-bow-launch",
                "name": "Test Bow Launch",
                "applies_to": ["long_press"],
                "playback": {
                    "duration_ms": 200,
                    "hold": "end",
                    "hold_at": 0.5,
                    "release": {
                        "mode": "launch",
                        "duration_ms": 200
                    }
                },
                "overlay_paths": [
                    {
                        "shape": "line",
                        "space": "world",
                        "from": [0.0, 0.0],
                        "to": [40.0, 0.0],
                        "window": [0.5, 1.0]
                    }
                ]
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(raw)?;
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(pack);
    let mut cfg = Config::default();
    cfg.gestures.long_press_enabled_left = true;
    cfg.gestures.long_press_ms = 100;
    cfg.gestures.drag_cancel_px = 500.0;
    cfg.motion_bindings
        .insert("long_press_left".into(), "test-bow-launch".into());
    let renderer = RigVectorRenderer::new(64, 64, ThemeVariant::Dark).map_err(|e| e.to_string())?;
    let mut scene = SceneAnimator::new(&cfg, &registry);

    let press_pos = Vec2::new(100.0, 100.0);
    let release_pos = Vec2::new(160.0, 120.0);
    let after_pos = Vec2::new(260.0, 150.0);

    // Press down at press_pos.
    let _ = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            position: press_pos,
            buttons: cursor_core::ButtonMask {
                left: true,
                ..Default::default()
            },
            timestamp_sec: 0.0,
            ..Default::default()
        },
        0.01,
        &cfg,
        &registry,
        &renderer,
    );
    // Hold past long_press_ms so long press triggers at press_pos.
    let _ = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            position: press_pos,
            buttons: cursor_core::ButtonMask {
                left: true,
                ..Default::default()
            },
            timestamp_sec: 0.12,
            ..Default::default()
        },
        0.02,
        &cfg,
        &registry,
        &renderer,
    );
    // Advance until pinned at hold_at = 0.5 while moving cursor to release_pos.
    let _ = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            position: release_pos,
            buttons: cursor_core::ButtonMask {
                left: true,
                ..Default::default()
            },
            timestamp_sec: 0.25,
            ..Default::default()
        },
        0.13,
        &cfg,
        &registry,
        &renderer,
    );
    // Release at release_pos — must latch long_origin = release_pos and enter post-hold phase.
    let rel_frame = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            position: release_pos,
            buttons: cursor_core::ButtonMask::default(),
            timestamp_sec: 0.30,
            ..Default::default()
        },
        0.05,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(
        !rel_frame.transform.overlays.is_empty(),
        "world projectile should spawn on launch release"
    );
    assert!(
        rel_frame.transform.overlays[0].offset.length() < 1e-3,
        "offset at release frame must be relative to release_pos, got {:?}",
        rel_frame.transform.overlays[0].offset
    );
    // Move cursor away during arrow flight; world offset must anchor to release_pos (NOT press_pos).
    let flight_frame = scene.step(
        &CursorSnapshot {
            kind: CursorKind::Normal,
            position: after_pos,
            buttons: cursor_core::ButtonMask::default(),
            timestamp_sec: 0.35,
            ..Default::default()
        },
        0.05,
        &cfg,
        &registry,
        &renderer,
    );
    assert!(!flight_frame.transform.overlays.is_empty());
    let expected_offset = release_pos - after_pos;
    assert!(
        (flight_frame.transform.overlays[0].offset - expected_offset).length() < 1e-3,
        "world offset must stay anchored at release_pos ({expected_offset:?}), got {:?}",
        flight_frame.transform.overlays[0].offset
    );
    Ok(())
}
