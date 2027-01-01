use super::*;

const SAMPLE_PACK: &str = r#"{
    "format_version": 1,
    "name": "Demo Motion Pack",
    "motions": [
        {
            "id": "jelly-squash",
            "name": "果冻压扁",
            "applies_to": ["click", "switch"],
            "params": [
                { "key": "amplitude", "type": "float", "label": "压扁幅度", "default": 1.0, "min": 0.2, "max": 2.0, "step": 0.05, "unit": "×" },
                { "key": "preserve_area", "type": "bool", "label": "保持面积", "default": true },
                { "key": "curve", "type": "curve", "label": "响应曲线", "default": "spring-snappy" }
            ],
            "channels": {
                "scale_along": {
                    "keys": [[0.0, 1.0], [0.5, 0.8], [1.0, 1.0]],
                    "amount": "amplitude"
                },
                "scale_across": {
                    "keys": [[0.0, 1.0], [0.5, 1.15], [1.0, 1.0]],
                    "amount": "amplitude",
                    "when": "preserve_area"
                }
            }
        }
    ],
    "presets": {
        "click_left": {
            "motion": "jelly-squash",
            "duration_ms": 160,
            "params": { "amplitude": 1.4 }
        }
    }
}"#;

#[test]
#[allow(clippy::expect_used)]
fn parses_filters_and_resolves_params() {
    let pack = MotionPack::from_json_str(SAMPLE_PACK).expect("valid motion pack");
    assert_eq!(pack.motions_for(MotionEventKind::Click).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::Switch).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::Move).len(), 0);

    let motion = &pack.motions[0];
    let preset = pack.presets.get("click_left").expect("preset exists");
    let resolved = motion.resolve_params(&preset.params);
    assert_eq!(resolved.get("amplitude"), Some(&ParamValue::Float(1.4)));
    assert_eq!(resolved.get("preserve_area"), Some(&ParamValue::Bool(true)));
    assert_eq!(
        resolved.get("curve"),
        Some(&ParamValue::Curve(MotionCurve::SpringSnappy))
    );

    let track = motion
        .channels
        .get(&MotionChannel::ScaleAlong)
        .expect("scale_along track");
    assert!((track.sample_normalized(0.0) - 1.0).abs() < 1e-5);
    assert!((track.sample_normalized(0.25) - 0.9).abs() < 1e-5);
    assert!((track.sample_normalized(0.5) - 0.8).abs() < 1e-5);
    assert!((track.sample_normalized(1.0) - 1.0).abs() < 1e-5);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn clamps_float_override_and_rejects_invalid_bounds() {
    let mut overrides = BTreeMap::new();
    overrides.insert("amplitude".to_owned(), ParamValue::Float(9.0));
    let pack = MotionPack::from_json_str(SAMPLE_PACK).unwrap();
    let resolved = pack.motions[0].resolve_params(&overrides);
    assert_eq!(resolved.get("amplitude"), Some(&ParamValue::Float(2.0)));

    let bad = r#"{
        "format_version": 1,
        "name": "Bad",
        "motions": [{
            "id": "bad",
            "name": "Bad",
            "applies_to": ["click"],
            "params": [{ "key": "x", "type": "float", "label": "X", "default": 1.0, "min": 5.0, "max": 2.0 }]
        }]
    }"#;
    assert!(MotionPack::from_json_str(bad).is_err());
}

#[test]
fn builtin_fluctus_motion_pack_is_valid_and_complete() {
    let pack = MotionPack::builtin();
    assert_eq!(pack.name, "Fluctus Motion");
    assert_eq!(pack.motions_for(MotionEventKind::Move).len(), 5);
    assert_eq!(pack.motions_for(MotionEventKind::Switch).len(), 4);
    assert_eq!(pack.motions_for(MotionEventKind::Click).len(), 5);
    assert_eq!(pack.motions_for(MotionEventKind::Scroll).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::Finder).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::DoubleClick).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::LongPress).len(), 1);
    assert_eq!(pack.motions_for(MotionEventKind::Context).len(), 2);
    assert_eq!(pack.presets.len(), 13);
    for binding in pack.presets.values() {
        assert!(
            pack.motions.iter().any(|m| m.id == binding.motion),
            "preset references missing motion '{}'",
            binding.motion
        );
    }
}

#[test]
#[allow(clippy::expect_used)]
fn evaluator_scales_amounts_gates_when_and_registry_overrides() {
    let mut registry = MotionRegistry::with_builtin();
    assert_eq!(registry.motions_for(MotionEventKind::Click).len(), 5);

    let left = registry
        .preset("click_left")
        .expect("click_left preset")
        .clone();
    let s1 = registry.sample_binding(&left, 0.32).expect("sample ok");
    assert!((s1.scale_along - 0.86).abs() < 1e-4);
    assert!((s1.scale_across - 1.04).abs() < 1e-4);

    let mut doubled = left;
    doubled
        .params
        .insert("strength".to_owned(), ParamValue::Float(2.0));
    let s2 = registry.sample_binding(&doubled, 0.32).expect("sample ok");
    assert!((s2.scale_along - 0.72).abs() < 1e-4);
    assert!((s2.scale_across - 1.08).abs() < 1e-4);

    let rot_binding = EventBinding {
        motion: "rotate-tap".to_owned(),
        duration_ms: None,
        params: BTreeMap::new(),
    };
    let sr = registry
        .sample_binding(&rot_binding, 0.30)
        .expect("rotate sample");
    assert!((sr.rotate_deg - 13.75).abs() < 1e-3);
    assert!((sr.scale_along - 0.93).abs() < 1e-4);

    // `when` bool gate disables `scale_across`
    let sample_pack = MotionPack::from_json_str(SAMPLE_PACK).expect("sample pack");
    registry.register_pack(sample_pack);
    let mut gated = EventBinding {
        motion: "jelly-squash".to_owned(),
        duration_ms: None,
        params: BTreeMap::new(),
    };
    gated
        .params
        .insert("preserve_area".to_owned(), ParamValue::Bool(false));
    let sg = registry.sample_binding(&gated, 0.5).expect("gated sample");
    assert!((sg.scale_along - 0.8).abs() < 1e-4);
    assert!((sg.scale_across - 1.0).abs() < 1e-4);

    // External pack can override an existing motion ID
    let override_pack = MotionPack::from_json_str(
        r#"{
            "format_version": 1,
            "name": "Override",
            "motions": [{
                "id": "squeeze",
                "name": "强力收缩",
                "applies_to": ["click"],
                "channels": { "scale_along": { "keys": [[0.0, 1.0], [0.5, 0.5], [1.0, 1.0]] } }
            }]
        }"#,
    )
    .expect("override pack");
    registry.register_pack(override_pack);
    assert_eq!(registry.get("squeeze").expect("squeeze").name, "强力收缩");
    assert_eq!(registry.motions_for(MotionEventKind::Click).len(), 6);
}

#[test]
fn motion_sample_combine_and_neutral_check() {
    let neutral = MotionSample::default();
    assert!(neutral.is_neutral());
    let a = MotionSample {
        scale_along: 0.9,
        rotate_deg: 10.0,
        translate_along: 2.0,
        opacity: 0.8,
        dot_morph: 0.75,
        dot_radius: 6.0,
        trail_opacity: 0.2,
        ..Default::default()
    };
    let b = MotionSample {
        scale_along: 0.8,
        rotate_deg: -3.0,
        translate_across: -1.5,
        opacity: 0.5,
        dot_morph: 0.75,
        dot_radius: 4.0,
        trail_opacity: 0.6,
        ..Default::default()
    };
    let combined = a.combine(&b);
    assert!(!combined.is_neutral());
    assert!((combined.scale_along - 0.72).abs() < 1e-4);
    assert!((combined.rotate_deg - 7.0).abs() < 1e-4);
    assert!((combined.translate_along - 2.0).abs() < 1e-4);
    assert!((combined.translate_across + 1.5).abs() < 1e-4);
    assert!((combined.opacity - 0.4).abs() < 1e-4);
    assert_eq!(combined.dot_radius, 6.0);
    assert_eq!(b.combine(&a).dot_radius, 4.0);
    assert_eq!(combined.trail_opacity, 0.6);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn expanded_tracks_sample_and_legacy_motions_default_to_hotspot() {
    let source = r#"{
      "format_version": 1,
      "name": "Expanded tracks",
      "motions": [{
        "id": "expanded", "name": "Expanded", "applies_to": ["click"],
        "channels": {
          "scale_uniform": {"keys": [[0, 1], [1, 1.2]]},
          "translate_screen_x": {"keys": [[0, 0], [1, 8]]},
          "shear": {"keys": [[0, 0], [1, 0.25]]},
          "twist_deg": {"keys": [[0, 0], [1, 6]]},
          "wave_amplitude": {"keys": [[0, 0], [1, 2]]},
          "wave_frequency": {"keys": [[0, 0.5], [1, 3]]}
        }
      }]
    }"#;
    let pack = MotionPack::from_json_str(source).unwrap();
    let motion = &pack.motions[0];
    assert_eq!(motion.pivot, MotionPivot::Hotspot);
    let sample = motion.sample(1.0, &BTreeMap::new());
    assert_eq!(sample.scale_uniform, 1.2);
    assert_eq!(sample.translate_screen_x, 8.0);
    assert_eq!(sample.shear, 0.25);
    assert_eq!(sample.twist_deg, 6.0);
    assert_eq!(sample.wave_amplitude, 2.0);
    assert_eq!(sample.wave_frequency, 3.0);

    let source = source.replace(r#""channels""#, r#""pivot": "visual-center", "channels""#);
    let pack = MotionPack::from_json_str(&source).unwrap();
    assert_eq!(pack.motions[0].pivot, MotionPivot::VisualCenter);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn enabled_when_gates_and_validates() {
    let pack = MotionPack::builtin();
    let spinner = pack
        .motions
        .iter()
        .find(|m| m.id == "scroll-spinner")
        .expect("scroll-spinner exists");
    let max_deg = spinner
        .params
        .iter()
        .find(|p| p.key == "max_deg")
        .expect("max_deg param");
    let unwind = spinner
        .params
        .iter()
        .find(|p| p.key == "unwind_turns")
        .expect("unwind_turns param");

    // Default: unlimited=false, auto_return=true -> max_deg enabled, unwind disabled
    let defaults = spinner.resolve_params(&BTreeMap::new());
    assert!(max_deg.is_enabled(&defaults));
    assert!(!unwind.is_enabled(&defaults));

    // unlimited=true, auto_return=true -> max_deg disabled, unwind enabled
    let mut overrides = BTreeMap::new();
    overrides.insert("unlimited".to_owned(), ParamValue::Bool(true));
    let resolved = spinner.resolve_params(&overrides);
    assert!(!max_deg.is_enabled(&resolved));
    assert!(unwind.is_enabled(&resolved));

    // unlimited=true, auto_return=false -> both disabled
    overrides.insert("auto_return".to_owned(), ParamValue::Bool(false));
    let resolved = spinner.resolve_params(&overrides);
    assert!(!max_deg.is_enabled(&resolved));
    assert!(!unwind.is_enabled(&resolved));

    // Reject missing target, non-bool target, and self-reference
    let missing = r#"{
        "format_version": 1, "name": "Bad",
        "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
            "params": [{ "key": "a", "type": "float", "label": "A", "default": 1.0, "min": 0.0, "max": 2.0, "enabled_when": ["nope"] }]
        }]
    }"#;
    assert!(MotionPack::from_json_str(missing).is_err());

    let non_bool = r#"{
        "format_version": 1, "name": "Bad",
        "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
            "params": [
                { "key": "a", "type": "float", "label": "A", "default": 1.0, "min": 0.0, "max": 2.0 },
                { "key": "b", "type": "float", "label": "B", "default": 1.0, "min": 0.0, "max": 2.0, "enabled_when": ["a"] }
            ]
        }]
    }"#;
    assert!(MotionPack::from_json_str(non_bool).is_err());

    let self_ref = r#"{
        "format_version": 1, "name": "Bad",
        "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
            "params": [{ "key": "flag", "type": "bool", "label": "F", "default": true, "enabled_when": ["flag"] }]
        }]
    }"#;
    assert!(MotionPack::from_json_str(self_ref).is_err());
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn slot_player_advances_signs_and_settles() {
    let mut p = SlotPlayer::default();
    assert!(!p.is_active());
    assert_eq!(p.step(0.016), None);

    p.trigger(200, -1.0);
    assert!(p.is_active());
    let (u1, s1) = p.step(0.05).expect("playing");
    assert!((u1 - 0.25).abs() < 1e-4);
    assert_eq!(s1, -1.0);

    p.step(0.05);
    p.step(0.05);
    // Reaches duration_sec (0.20) -> settles cleanly
    assert_eq!(p.step(0.05), None);
    assert!(!p.is_active());
}

#[test]
fn gesture_detector_double_click_and_long_press() {
    let mut det = PointerGestureDetector::default();
    let cfg = crate::GestureConfig {
        double_click_follow_system: false,
        double_click_ms: 400,
        long_press_ms: 350,
        drag_cancel_px: 6.0,
        ..Default::default()
    };

    // 1st click fires immediately without delay.
    let e1 = det.update_button(GestureButton::Left, true, [10.0, 10.0], 0.0, &cfg, None);
    assert!(e1.clicked);
    assert!(!e1.double_clicked);
    det.update_button(GestureButton::Left, false, [10.0, 10.0], 0.08, &cfg, None);

    // 2nd click within window and tolerance fires double-click and consumes pair.
    let e2 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.25, &cfg, None);
    assert!(e2.clicked);
    assert!(e2.double_clicked);
    det.update_button(GestureButton::Left, false, [12.0, 11.0], 0.30, &cfg, None);

    // 3rd rapid click does NOT fire a second double-click.
    let e3 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.42, &cfg, None);
    assert!(e3.clicked);
    assert!(!e3.double_clicked);

    // Hold past long_press_ms without dragging triggers long press, holds until release.
    let lp1 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.80, &cfg, None);
    assert!(lp1.long_press_triggered);
    assert!(lp1.long_press_held);
    let lp_hold = det.update_button(GestureButton::Left, true, [13.0, 11.0], 1.10, &cfg, None);
    assert!(!lp_hold.long_press_triggered);
    assert!(lp_hold.long_press_held);
    let lp_rel = det.update_button(GestureButton::Left, false, [13.0, 11.0], 1.20, &cfg, None);
    assert!(lp_rel.long_press_released);

    // Dragging past tolerance cancels long press.
    det.update_button(GestureButton::Right, true, [0.0, 0.0], 2.0, &cfg, None);
    let drag = det.update_button(GestureButton::Right, true, [20.0, 0.0], 2.5, &cfg, None);
    assert!(!drag.long_press_triggered);
    assert!(!drag.long_press_held);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn slot_player_hold_stays_at_end_until_released() {
    let mut p = SlotPlayer::default();
    p.trigger_with_release(100, 80, 1.0, true);
    let _ = p.step(0.05);
    assert!(p.is_active());
    assert!(!p.is_holding());
    let held = p.step(0.05).expect("should hold at 1.0");
    assert_eq!(held.0, 1.0);
    assert!(p.is_holding());
    p.release_hold();
    assert!(p.is_active());
    assert!(!p.is_holding());
    assert!(p.is_reversing());
    let mid = p.step(0.04).expect("should rewind smoothly");
    assert!((mid.0 - 0.5).abs() < 0.05);
    assert!(p.step(0.05).is_none());
    assert!(!p.is_active());
    assert!(!p.is_reversing());
}

#[test]
fn slot_player_release_midway_rewinds_from_current_progress() -> Result<(), String> {
    let mut p = SlotPlayer::default();
    p.trigger_with_release(100, 100, 1.0, true);
    let forward = p.step(0.05).ok_or("forward halfway")?;
    assert!((forward.0 - 0.5).abs() < 0.02);
    p.release_hold();
    assert!(p.is_reversing());
    let back = p.step(0.025).ok_or("rewind halfway from 0.5")?;
    assert!((back.0 - 0.25).abs() < 0.03);
    assert!(p.step(0.03).is_none());
    Ok(())
}

#[test]
fn invalid_physical_ranges_and_incompatible_events_are_rejected() -> Result<(), String> {
    let registry = MotionRegistry::with_builtin();
    let mut motion = registry
        .get("kinetic-ink")
        .ok_or("missing kinetic motion")?
        .clone();
    for range in [
        None,
        Some([1.0, 1.0]),
        Some([9.0, 2.0]),
        Some([0.0, f32::INFINITY]),
    ] {
        motion
            .channels
            .get_mut(&MotionChannel::ScaleAlong)
            .ok_or("scale")?
            .range = range;
        assert!(motion.validate().is_err());
    }
    let mut kinetic = registry
        .get("kinetic-ink")
        .ok_or("missing built-in")?
        .clone();
    kinetic.applies_to = vec![MotionEventKind::Context];
    assert!(kinetic.validate().is_err());
    // Declarative click effects are now unlocked across slots in v3.
    let mut sparks = registry
        .get("click-sparks")
        .ok_or("missing built-in")?
        .clone();
    sparks.applies_to = vec![MotionEventKind::LongPress];
    assert!(sparks.validate().is_ok());
    Ok(())
}

#[test]
fn declarative_wave_tracks_sample_and_validate() -> Result<(), String> {
    let json = r#"{
        "format_version": 2,
        "id": "wave-test",
        "name": "Wave Test",
        "version": "1.0.0",
        "motions": [
            {
                "id": "wobble",
                "name": "Wobble",
                "applies_to": ["context"],
                "channels": {
                    "rotate_deg": {
                        "wave": {
                            "kind": "damped_sine",
                            "base": 0.0,
                            "amplitude": 10.0,
                            "frequency": 2.0,
                            "phase": 0.0,
                            "decay": 1.5
                        }
                    }
                }
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(json)?;
    let m = &pack.motions[0];
    let s0 = m.sample(0.0, &BTreeMap::new());
    let s1 = m.sample(0.125, &BTreeMap::new());
    assert!(s0.rotate_deg.abs() < 1e-4);
    assert!(s1.rotate_deg > 5.0);

    let caps = pack.capabilities();
    assert_eq!(caps.motion_count, 1);
    assert!(caps.uses_declarative_waves);
    assert!(!caps.uses_operators);
    assert_eq!(caps.events, vec![MotionEventKind::Context]);
    Ok(())
}

#[test]
fn motion_presets_and_param_groups_validate_and_reject_unknown_keys() {
    let valid_json = r#"{
        "format_version": 2,
        "id": "preset-test",
        "name": "Preset Test",
        "version": "1.0.0",
        "motions": [
            {
                "id": "pulse",
                "name": "Pulse",
                "applies_to": ["context"],
                "params": [
                    {
                        "key": "period_ms",
                        "label": "周期",
                        "group": "节奏",
                        "type": "float",
                        "default": 1200.0,
                        "min": 100.0,
                        "max": 5000.0
                    }
                ],
                "presets": [
                    {
                        "name": "轻快",
                        "values": { "period_ms": 600.0 }
                    }
                ],
                "channels": {
                    "scale_uniform": {
                        "keys": [[0.0, 1.0], [0.5, 1.1], [1.0, 1.0]]
                    }
                }
            }
        ]
    }"#;
    assert!(MotionPack::from_json_str(valid_json).is_ok());

    let bad_json = valid_json.replace(r#""period_ms": 600.0"#, r#""unknown_key": 1.0"#);
    assert!(MotionPack::from_json_str(&bad_json).is_err());
}

#[test]
fn v3_overlay_paths_emitters_and_faux_3d_channels_validate() -> Result<(), String> {
    let json = r#"{
        "format_version": 3,
        "id": "v3-showcase-test",
        "name": "V3 Showcase Test",
        "version": "1.0.0",
        "motions": [
            {
                "id": "charge-ring",
                "name": "蓄力波纹环",
                "applies_to": ["long_press"],
                "overlay_paths": [
                    {
                        "shape": "arc",
                        "layer": "behind",
                        "radius": 20.0,
                        "start_deg": -90.0,
                        "sweep_deg": 360.0,
                        "squash_y": 0.45,
                        "tilt_deg": -20.0,
                        "stroke_width": 2.6,
                        "track_opacity": 0.25,
                        "wave": {
                            "kind": "sine",
                            "base": 0.0,
                            "amplitude": 2.0,
                            "frequency": 6.0,
                            "phase": 0.0,
                            "decay": 0.0
                        }
                    },
                    {
                        "shape": "line",
                        "layer": "front",
                        "from": [-14.0, 18.0],
                        "to": [14.0, 18.0],
                        "stroke_width": 2.0
                    }
                ],
                "emitters": [
                    {
                        "count": 12,
                        "shape": "line",
                        "layer": "front",
                        "angle_deg": -90.0,
                        "spread_deg": 35.0,
                        "speed_min": 12.0,
                        "speed_max": 32.0,
                        "size_start": 2.5,
                        "size_end": 0.3,
                        "gravity_y": 0.0,
                        "seed": 42
                    }
                ],
                "channels": {
                    "overlay_progress": { "keys": [[0.0, 0.0], [1.0, 1.0]] },
                    "overlay_opacity": { "keys": [[0.0, 1.0], [1.0, 1.0]] },
                    "rotate_y_deg": { "keys": [[0.0, 0.0], [0.5, 72.0], [1.0, 0.0]] }
                }
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(json)?;
    assert_eq!(pack.format_version, 3);
    let m = &pack.motions[0];
    assert_eq!(m.overlay_paths.len(), 2);
    assert_eq!(m.emitters.len(), 1);
    let mid = m.sample(0.5, &BTreeMap::new());
    assert!((mid.overlay_progress - 0.5).abs() < 1e-4);
    assert!((mid.overlay_opacity - 1.0).abs() < 1e-4);
    assert!((mid.rotate_y_deg - 72.0).abs() < 1e-3);
    assert!(pack.capabilities().uses_effects);
    Ok(())
}

#[test]
fn slot_player_snap_release_stops_without_rewinding_and_motion_def_validates_release_ms(
) -> Result<(), String> {
    let mut p = SlotPlayer::default();
    p.trigger_with_hold(100, 1.0, true);
    let _ = p.step(0.05);
    assert!(p.is_active());
    p.release_hold();
    assert!(!p.is_active());
    assert!(!p.is_reversing());

    let valid_json = r#"{
        "format_version": 3,
        "name": "Release Mode Test",
        "version": "1.0.0",
        "author": "test",
        "motions": [
            {
                "id": "hold-rewind",
                "name": "Hold Rewind",
                "applies_to": ["long_press"],
                "release_mode": "rewind",
                "release_ms": 180,
                "channels": {
                    "scale_uniform": { "keys": [[0.0, 1.0], [1.0, 1.1]] }
                }
            },
            {
                "id": "hold-default-snap",
                "name": "Hold Default Snap",
                "applies_to": ["long_press"],
                "channels": {
                    "scale_uniform": { "keys": [[0.0, 1.0], [1.0, 1.1]] }
                }
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(valid_json)?;
    assert_eq!(pack.motions[0].release_mode, ReleaseMode::Rewind);
    assert_eq!(pack.motions[0].release_ms, Some(180));
    assert_eq!(pack.motions[1].release_mode, ReleaseMode::Snap);
    assert_eq!(pack.motions[1].release_ms, None);

    let invalid_json = valid_json.replace("180", "5");
    assert!(MotionPack::from_json_str(&invalid_json).is_err());
    Ok(())
}

#[test]
fn slot_player_unified_playback_supports_alternate_loop_finish_and_rewind_modes(
) -> Result<(), String> {
    // 1. Alternate round-trip: 0 -> 1 -> 0
    let mut alt = SlotPlayer::default();
    let alt_pb = PlaybackSpec {
        duration_ms: Some(100),
        direction: PlaybackDirection::Alternate,
        repeat: PlaybackRepeat::Once,
        hold: PlaybackHold::End,
        hold_at: None,
        release: ReleaseSpec {
            mode: ReleaseMode::Rewind,
            duration_ms: Some(80),
        },
    };
    alt.trigger_with_playback(100, 1.0, alt_pb);
    let peak = alt.step(0.05).ok_or("alternate peak")?;
    assert!((peak.0 - 1.0).abs() < 0.02);
    let held_end = alt.step(0.05).ok_or("alternate end")?;
    assert!((held_end.0 - 0.0).abs() < 0.02);
    // Visual progress is already 0, so Rewind must NOT redundantly replay backwards.
    alt.release_hold();
    assert!(!alt.is_active());

    // 2. Alternate mid-return with RewindTimeline reverses t -> 0 strictly (passes back through peak).
    let mut alt_tl = SlotPlayer::default();
    alt_tl.trigger_with_playback(
        100,
        1.0,
        PlaybackSpec {
            release: ReleaseSpec {
                mode: ReleaseMode::RewindTimeline,
                duration_ms: Some(100),
            },
            ..alt_pb
        },
    );
    let _ = alt_tl.step(0.075); // t = 0.75, u = 0.5
    alt_tl.release_hold();
    assert!(alt_tl.is_reversing());
    let back_peak = alt_tl.step(0.025).ok_or("rewind_timeline hits peak")?;
    assert!((back_peak.0 - 1.0).abs() < 0.03);

    // 3. Loop + Finish completes the current cycle cleanly on release.
    let mut looper = SlotPlayer::default();
    looper.trigger_with_playback(
        100,
        1.0,
        PlaybackSpec {
            duration_ms: Some(100),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Loop,
            hold: PlaybackHold::None,
            hold_at: None,
            release: ReleaseSpec {
                mode: ReleaseMode::Finish,
                duration_ms: None,
            },
        },
    );
    let wrapped = looper.step(0.12).ok_or("loop should wrap")?;
    assert!((wrapped.0 - 0.2).abs() < 0.03);
    looper.release_hold();
    assert!(looper.is_active());
    assert!(looper.step(0.09).is_none());
    Ok(())
}

#[test]
fn precheck_rejects_future_format_version_before_unknown_channel_variant() {
    let raw = r#"{
        "format_version": 99,
        "min_ffc_version": "9.0.0",
        "name": "Future Pack",
        "motions": [
            {
                "id": "future-motion",
                "name": "Future Motion",
                "applies_to": ["click"],
                "channels": {
                    "future_channel_xyz": { "keys": [[0.0, 0.0], [1.0, 1.0]] }
                }
            }
        ]
    }"#;
    let Err(err) = MotionPack::from_json_str(raw) else {
        panic!("future format_version must fail");
    };
    assert!(
        err.contains("unsupported motion pack format_version 99"),
        "got: {err}"
    );
    assert!(err.contains("9.0.0"), "got: {err}");
    assert!(!err.contains("unknown variant"), "got: {err}");
}

#[test]
fn velocity_space_and_overlay_only_context_motion_validate() -> Result<(), String> {
    let raw = r#"{
        "format_version": 3,
        "name": "v3.1 Driver Test",
        "motions": [
            {
                "id": "vel-wake",
                "name": "Velocity Wake",
                "applies_to": ["move"],
                "playback": { "duration_ms": 600, "repeat": "loop" },
                "overlay_paths": [
                    {
                        "shape": "arc",
                        "space": "velocity",
                        "radius": 18.0,
                        "start_deg": -140.0,
                        "sweep_deg": 100.0
                    }
                ]
            },
            {
                "id": "ctx-ring",
                "name": "Context Ring",
                "applies_to": ["context"],
                "overlay_paths": [
                    {
                        "shape": "arc",
                        "space": "cursor",
                        "radius": 20.0
                    }
                ]
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(raw)?;
    assert_eq!(
        pack.motions[0].overlay_paths[0].space,
        OverlaySpace::Velocity
    );
    assert!(pack.motions[1].channels.is_empty());
    assert_eq!(pack.motions[1].overlay_paths.len(), 1);
    Ok(())
}

#[test]
#[allow(clippy::expect_used)]
fn part_tracks_validate_and_sample() {
    let raw = r#"{
        "format_version": 3,
        "name": "Part Test",
        "version": "1.0.0",
        "motions": [
            {
                "id": "badge-hop",
                "name": "Badge Hop",
                "applies_to": ["click"],
                "part_tracks": {
                    "badge": {
                        "translate_screen_y": { "keys": [[0.0, 0.0], [1.0, -4.0]] },
                        "opacity": { "keys": [[0.0, 1.0], [1.0, 0.5]] },
                        "rotate_deg": { "keys": [[0.0, 0.0], [1.0, 90.0]] }
                    }
                }
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(raw).expect("valid pack with part_tracks");
    let m = &pack.motions[0];
    let ps = m.sample_part("badge", 1.0).expect("badge sample");
    assert!((ps.translate_y + 4.0).abs() < 1e-4);
    assert!((ps.opacity - 0.5).abs() < 1e-4);
    assert!((ps.rotate_deg - 90.0).abs() < 1e-4);
    assert!(m.sample_part("missing", 1.0).is_none());

    let rotated = ps.apply_point(glam::Vec2::new(11.0, 10.0), glam::Vec2::new(10.0, 10.0));
    assert!((rotated.x - 10.0).abs() < 1e-4);
    assert!((rotated.y - 7.0).abs() < 1e-4);

    let shape = crate::PackShape {
        cmds: vec![
            crate::PackCmd::MoveTo { p: [2.0, 4.0] },
            crate::PackCmd::LineTo { p: [6.0, 12.0] },
        ],
        fill: None,
        stroke: None,
        stroke_width: 1.0,
        opacity: 1.0,
        recolorable: true,
        dash: None,
        invert: crate::InvertTarget::None,
        part: Some("badge".to_owned()),
        pivot: None,
    };
    let pivot = shape.resolved_pivot();
    assert!((pivot.x - 4.0).abs() < 1e-4);
    assert!((pivot.y - 8.0).abs() < 1e-4);

    let bad = raw.replace(r#""badge""#, r#""  ""#);
    assert!(MotionPack::from_json_str(&bad).is_err());
}

#[test]
fn hold_at_and_launch_mode_parse_validate_and_resolve_overrides() -> Result<(), String> {
    let raw = r#"{
        "format_version": 3,
        "name": "Bow Test",
        "motions": [
            {
                "id": "bow-launch",
                "name": "Bow Launch",
                "applies_to": ["long_press"],
                "playback": {
                    "duration_ms": 500,
                    "hold": "end",
                    "hold_at": 0.55,
                    "release": {
                        "mode": "launch",
                        "duration_ms": 380
                    }
                },
                "channels": {
                    "scale_uniform": { "keys": [[0.0, 1.0], [0.55, 0.9], [1.0, 1.1]] }
                }
            }
        ]
    }"#;
    let pack = MotionPack::from_json_str(raw)?;
    let pb = pack.motions[0].effective_playback();
    assert_eq!(pb.hold, PlaybackHold::End);
    assert_eq!(pb.hold_at, Some(0.55));
    assert_eq!(pb.release.mode, ReleaseMode::Launch);
    assert_eq!(pb.release.duration_ms, Some(380));

    let mut overrides = BTreeMap::new();
    overrides.insert("hold_at".to_owned(), ParamValue::Float(0.7));
    overrides.insert(
        "release_mode".to_owned(),
        ParamValue::Enum("launch".to_owned()),
    );
    let resolved = pack.motions[0].resolve_playback(&overrides, 240);
    assert_eq!(resolved.hold_at, Some(0.7));
    assert_eq!(resolved.release.mode, ReleaseMode::Launch);

    for bad_hold in ["0.0", "1.0", "-0.2", "1.5"] {
        let bad = raw.replace("0.55", bad_hold);
        assert!(
            MotionPack::from_json_str(&bad).is_err(),
            "hold_at={bad_hold} should be rejected"
        );
    }
    let bad_nan = PlaybackSpec {
        hold_at: Some(f32::NAN),
        ..PlaybackSpec::default()
    };
    assert!(bad_nan.validate("bow-launch").is_err());
    Ok(())
}

#[test]
fn slot_player_launch_holds_at_mid_timeline_then_fires_forward_or_rewinds_early(
) -> Result<(), String> {
    // 1. Full charge with explicit release.duration_ms
    let mut p = SlotPlayer::default();
    p.trigger_with_playback(
        500,
        1.0,
        PlaybackSpec {
            duration_ms: Some(500),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::End,
            hold_at: Some(0.55),
            release: ReleaseSpec {
                mode: ReleaseMode::Launch,
                duration_ms: Some(400),
            },
        },
    );
    let charging = p.step(0.20).ok_or("should charge")?;
    assert!((charging.0 - 0.40).abs() < 0.01);
    assert!(!p.is_holding());
    let paused = p.step(0.15).ok_or("should pause at hold_at")?;
    assert!((paused.0 - 0.55).abs() < 0.01);
    assert!(p.is_holding());
    assert!(!p.is_post_hold_release());
    // Stays pinned while held.
    let still = p.step(0.50).ok_or("should remain held")?;
    assert!((still.0 - 0.55).abs() < 0.01);
    // Release launches [0.55 -> 1.0] over 400ms.
    p.release_hold();
    assert!(!p.is_holding());
    assert!(p.is_post_hold_release());
    let mid_flight = p.step(0.20).ok_or("mid-flight")?;
    assert!((mid_flight.0 - 0.775).abs() < 0.02);
    assert!(p.step(0.21).is_none());
    assert!(!p.is_active());
    assert!(!p.is_post_hold_release());

    // 2. Full charge without release.duration_ms continues at duration_ms pace.
    let mut p2 = SlotPlayer::default();
    p2.trigger_with_playback(
        500,
        1.0,
        PlaybackSpec {
            duration_ms: Some(500),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::End,
            hold_at: Some(0.55),
            release: ReleaseSpec {
                mode: ReleaseMode::Launch,
                duration_ms: None,
            },
        },
    );
    let _ = p2.step(0.30);
    assert!(p2.is_holding());
    p2.release_hold();
    assert!(p2.is_post_hold_release());
    let flight = p2.step(0.10).ok_or("flight without release_ms")?;
    assert!((flight.0 - 0.75).abs() < 0.02);
    assert!(p2.step(0.15).is_none());

    // 3. Early release before hold_at rewinds back to 0.0 without launching.
    let mut p3 = SlotPlayer::default();
    p3.trigger_with_playback(
        500,
        1.0,
        PlaybackSpec {
            duration_ms: Some(500),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::End,
            hold_at: Some(0.55),
            release: ReleaseSpec {
                mode: ReleaseMode::Launch,
                duration_ms: Some(300),
            },
        },
    );
    let early = p3.step(0.15).ok_or("early charge")?;
    assert!((early.0 - 0.30).abs() < 0.02);
    p3.release_hold();
    assert!(p3.is_reversing());
    assert!(!p3.is_post_hold_release());
    let back = p3.step(0.045).ok_or("rewinding")?;
    assert!(back.0 < early.0 && back.0 > 0.0);
    assert!(p3.step(0.10).is_none());
    Ok(())
}

#[test]
fn slot_player_finish_with_hold_at_handles_full_hold_and_early_release() -> Result<(), String> {
    // 1. Released from hold plays [hold_at, 1.0] forward using release.duration_ms.
    let mut p = SlotPlayer::default();
    p.trigger_with_playback(
        400,
        1.0,
        PlaybackSpec {
            duration_ms: Some(400),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::End,
            hold_at: Some(0.5),
            release: ReleaseSpec {
                mode: ReleaseMode::Finish,
                duration_ms: Some(200),
            },
        },
    );
    let _ = p.step(0.25);
    assert!(p.is_holding());
    p.release_hold();
    assert!(p.is_post_hold_release());
    let mid = p.step(0.10).ok_or("finish post-hold mid")?;
    assert!((mid.0 - 0.75).abs() < 0.02);
    assert!(p.step(0.12).is_none());

    // 2. Released early continues smoothly past hold_at at duration_ms pace.
    let mut p2 = SlotPlayer::default();
    p2.trigger_with_playback(
        400,
        1.0,
        PlaybackSpec {
            duration_ms: Some(400),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::End,
            hold_at: Some(0.5),
            release: ReleaseSpec {
                mode: ReleaseMode::Finish,
                duration_ms: Some(200),
            },
        },
    );
    let _ = p2.step(0.10); // t = 0.25
    assert!(!p2.is_holding());
    p2.release_hold();
    assert!(!p2.is_post_hold_release());
    let cont = p2.step(0.20).ok_or("finish early continuation")?;
    assert!((cont.0 - 0.75).abs() < 0.02);
    assert!(p2.step(0.12).is_none());
    Ok(())
}
