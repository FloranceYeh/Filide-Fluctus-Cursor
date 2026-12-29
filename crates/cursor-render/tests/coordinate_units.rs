//! Regression tests for logical animation units and backing raster density.
use cursor_core::{
    Config, CoordinateScale, CursorKind, CursorPack, CursorSnapshot, MotionCoordinates, MotionPack,
    MotionRegistry, MotionSample, ThemeVariant, TrailPoint,
};
use cursor_render::{CursorRenderer, FrameTransform, RigVectorRenderer, SceneAnimator};
use glam::Vec2;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[allow(clippy::expect_used)]
fn scale(factor: f32) -> CoordinateScale {
    CoordinateScale::new(factor).expect("test scale is positive and finite")
}

fn alpha_geometry(renderer: &RigVectorRenderer, factor: f32) -> (Vec2, f32) {
    let (width, _) = renderer.frame_size();
    let mut sum = Vec2::ZERO;
    let mut weight = 0.0;
    for (i, pixel) in renderer.frame_pixels().chunks_exact(4).enumerate() {
        let alpha = pixel[3] as f32 / 255.0;
        // Measure pixel centers in logical space.
        sum += Vec2::new(
            (i as u32 % width) as f32 + 0.5,
            (i as u32 / width) as f32 + 0.5,
        ) / factor
            * alpha;
        weight += alpha;
    }
    assert!(weight > 0.0);
    (sum / weight, weight / (factor * factor))
}

#[test]
fn vector_hotspot_deformation_morph_and_ssaa_keep_logical_geometry() -> TestResult {
    for ssaa in [false, true] {
        for morph in [false, true] {
            let mut reference: Option<(Vec2, f32)> = None;
            for factor in [1.0, 1.25, 1.5, 2.0] {
                let edge = (128.0 * factor) as u32;
                let mut renderer = RigVectorRenderer::new(edge, edge, ThemeVariant::Light)?;
                renderer.set_output_scale(scale(factor));
                renderer.set_base_scale(1.5);
                renderer.set_supersample_2x(ssaa);
                let frame = FrameTransform {
                    hotspot: Vec2::new(7.0, -11.0),
                    drag_offset: Vec2::new(4.0, -3.0),
                    angle_rad: 0.45,
                    switch_scale: Vec2::new(0.9, 1.1),
                    switch_center: Some(Vec2::new(3.0, 5.0)),
                    morph_from: morph.then_some(CursorKind::Pointer),
                    morph_t: 0.4,
                    motion_sample: MotionSample {
                        translate_screen_x: 2.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                renderer.render_frame(CursorKind::Normal, &frame)?;
                let (center, area) = alpha_geometry(&renderer, factor);
                if let Some((expected_center, expected_area)) = reference {
                    assert!(
                        center.distance(expected_center) < 0.3,
                        "{ssaa} {morph} {factor}"
                    );
                    assert!((area / expected_area - 1.0_f32).abs() < 0.04);
                } else {
                    reference = Some((center, area));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn trail_offsets_scale_with_density_and_radii_with_user_size() -> TestResult {
    let trail = [Vec2::new(-40.0, -24.0), Vec2::new(-16.0, -24.0)].map(|offset| TrailPoint {
        offset,
        radius: 2.0,
        opacity: 1.0,
    });
    for ssaa in [false, true] {
        for factor in [1.0, 1.25, 1.5, 2.0] {
            let edge = (128.0 * factor) as u32;
            let mut renderer = RigVectorRenderer::new(edge, edge, ThemeVariant::Light)?;
            renderer.set_output_scale(scale(factor));
            renderer.set_supersample_2x(ssaa);
            let frame = FrameTransform {
                hotspot: Vec2::new(8.0, -8.0),
                trail: &trail,
                ..Default::default()
            };
            for user_size in [1.0, 2.0] {
                renderer.set_base_scale(user_size);
                renderer.render_frame(CursorKind::Normal, &frame)?;
                let alpha = |x: f32, y: f32| {
                    let x = ((64.0 + frame.hotspot.x + x) * factor).floor() as usize;
                    let y = ((64.0 + frame.hotspot.y + y) * factor).floor() as usize;
                    renderer.frame_pixels()[(y * edge as usize + x) * 4 + 3]
                };
                assert_eq!(alpha(-28.0, -24.0), 255, "trail center {factor} {ssaa}");
                assert_eq!(alpha(-28.0, -31.0), 0, "trail exterior {factor} {ssaa}");
                if user_size == 2.0 {
                    assert!(alpha(-28.0, -27.0) > 200, "trail radius {factor} {ssaa}");
                } else {
                    assert_eq!(alpha(-28.0, -27.0), 0);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn bitmap_hotspot_size_and_cache_follow_output_scale() -> TestResult {
    let pack = CursorPack::from_json_str(
        r#"{
        "name":"Unit test bitmap",
        "cursors":{"light":{"normal":{
            "hotspot":[4,8],
            "bitmap":{
                "png_base64":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==",
                "size":[16,16],"pixelated":true
            }
        }},"dark":{}}
    }"#,
    )?;
    for factor in [1.0, 1.25, 1.5, 2.0] {
        let edge = (128.0 * factor) as u32;
        let mut renderer = RigVectorRenderer::new(edge, edge, ThemeVariant::Light)?;
        renderer.set_pack(pack.clone());
        renderer.set_base_scale(1.5);
        renderer.set_output_scale(scale(factor));
        let frame = FrameTransform {
            hotspot: Vec2::new(8.0, -12.0),
            ..Default::default()
        };
        renderer.render_frame(CursorKind::Normal, &frame)?;
        let (center, area) = alpha_geometry(&renderer, factor);
        assert!(center.distance(Vec2::new(78.0, 52.0)) < 0.6);
        assert!((area - 576.0).abs() < 0.1);
        let original = renderer.frame_pixels().to_vec();
        // Same frame must be re-rasterized after changing density, even without a resize.
        renderer.set_output_scale(scale(factor * 0.5));
        renderer.render_frame(CursorKind::Normal, &frame)?;
        assert_ne!(renderer.frame_pixels(), original);
        renderer.set_output_scale(scale(factor));
        renderer.render_frame(CursorKind::Normal, &frame)?;
        assert_eq!(renderer.frame_pixels(), original);
    }
    Ok(())
}

#[test]
fn mac_points_and_windows_pixels_produce_identical_scene_transforms() -> TestResult {
    let mut config = Config::default();
    for (slot, id) in [
        ("move", "extra-comet"),
        ("click_left", "click-sparks"),
        ("text-selecting", "context-pulse"),
    ] {
        config.motion_bindings.insert(slot.into(), id.into());
    }
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(MotionPack::from_json_str(include_str!(
        "../../../assets/packs/fluctus-extra.ffmpack"
    ))?);
    let renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    for factor in [1.0, 1.25, 1.5, 2.0] {
        let mut mac = MotionCoordinates::default();
        let mut windows = MotionCoordinates::default();
        let mut mac_scene = SceneAnimator::new(&config, &registry);
        let mut windows_scene = SceneAnimator::new(&config, &registry);
        let mut trail_seen = false;
        let mut click_seen = false;
        let mut selection_seen = false;
        for tick in 0..60 {
            let input = CursorSnapshot {
                position: Vec2::new(-300.0 + tick as f32 * 8.0, -100.0),
                velocity: Vec2::new(960.0, 0.0),
                timestamp_sec: tick as f64 / 120.0,
                buttons: cursor_core::ButtonMask {
                    left: (20..55).contains(&tick),
                    ..Default::default()
                },
                kind: if tick < 30 {
                    CursorKind::Normal
                } else {
                    CursorKind::Text
                },
                ..Default::default()
            };
            let mac_input = mac.normalize(&input, CoordinateScale::ONE);
            let windows_input = windows.normalize(
                &CursorSnapshot {
                    position: input.position * factor,
                    velocity: input.velocity * factor,
                    ..input
                },
                scale(factor),
            );
            let mac_frame = mac_scene.step(&mac_input, 1.0 / 120.0, &config, &registry, &renderer);
            let windows_frame =
                windows_scene.step(&windows_input, 1.0 / 120.0, &config, &registry, &renderer);
            assert_eq!(mac_frame.kind, windows_frame.kind);
            assert_eq!(mac_frame.transform, windows_frame.transform);
            trail_seen |= !mac_frame.transform.trail.is_empty();
            click_seen |= mac_frame.transform.clicks.iter().any(|c| c.offset.x < 0.0);
            selection_seen |= mac_frame.transform.motion_sample.stroke_scale > 1.0;
        }
        assert!(trail_seen && click_seen && selection_seen);
    }
    Ok(())
}
