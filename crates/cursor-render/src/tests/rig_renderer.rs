use super::*;

#[test]
#[allow(clippy::expect_used)]
fn switch_returns_the_finished_shape_from_the_previous_center() -> Result<(), RenderError> {
    use cursor_core::{
        Config, MotionPack, MotionRegistry, TransitionAnimator, TransitionCenterMode,
    };
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    let mut registry = MotionRegistry::with_builtin();
    registry.register_pack(
        MotionPack::from_json_str(include_str!(
            "../../../../assets/packs/fluctus-extra.ffmpack"
        ))
        .expect("Extra pack"),
    );
    let mut config = Config::default();
    config.transition.duration_ms = 100;
    config.transition.hotspot_return_ms = 100;
    config.transition.center_mode = TransitionCenterMode::AfterMorph;
    let from = CursorKind::Normal;
    let to = CursorKind::Text;
    let angle = 0.45;
    let offset = renderer.center_offset(from, angle) - renderer.center_offset(to, angle);
    assert!(offset.length() > 4.0);
    let centroid = |pixels: &[u8]| {
        let mut sum = Vec2::ZERO;
        let mut weight = 0.0;
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let alpha = pixel[3] as f32;
            sum += Vec2::new((i % 128) as f32, (i / 128) as f32) * alpha;
            weight += alpha;
        }
        sum / weight
    };
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        let rest = FrameTransform {
            angle_rad: angle,
            scale: 1.5,
            ..Default::default()
        };
        renderer.render_frame(to, &rest)?;
        let aligned = renderer.frame_pixels().to_vec();
        for id in ["path-morph", "scale-pop", "extra-fan-open"] {
            config.motion_bindings.insert("switch".into(), id.into());
            let mut anim = TransitionAnimator::new(from);
            for tick in 1..=4 {
                let frame = anim.update_bound(to, 0.05, &config, &registry, |kind| {
                    renderer.center_offset(kind, angle)
                });
                let transform = rest.with_transition(frame);
                renderer.render_frame(frame.kind, &transform)?;
                if tick == 1 {
                    if id == "path-morph" {
                        assert_eq!(frame.morph_from, Some(from));
                    } else {
                        assert!(!transform.center_sample.is_neutral());
                    }
                } else {
                    assert!(frame.sample.is_neutral());
                    let displacement = centroid(renderer.frame_pixels()) - centroid(&aligned);
                    let expected = offset * rest.scale * (4 - tick) as f32 * 0.5;
                    assert!(
                        displacement.distance(expected) < 0.25,
                        "{id} tick {tick}: {displacement:?} vs {expected:?}"
                    );
                }
            }
            assert_eq!(renderer.frame_pixels(), aligned);
        }
        config.transition.center_mode = TransitionCenterMode::Synchronized;
        for id in ["path-morph", "scale-pop", "extra-fan-open"] {
            config.motion_bindings.insert("switch".into(), id.into());
            let mut anim = TransitionAnimator::new(from);
            let mid = anim.update_bound(to, 0.05, &config, &registry, |kind| {
                renderer.center_offset(kind, angle)
            });
            let center = renderer.center_offset(to, angle) + offset * 0.5;
            assert!(mid
                .center_offset
                .is_some_and(|value| value.distance(center) < 1e-5));
            let transform = rest.with_transition(mid);
            renderer.render_frame(mid.kind, &transform)?;
            let rig = renderer.cursor_rig(mid.kind);
            let center_point = RigVectorRenderer::deform_pt(
                rig.center,
                rig,
                &transform,
                renderer.cursor_is_radial(mid.kind),
            ) - rig.hotspot;
            assert!(center_point.distance(center) < 1e-5);
            let done = anim.update_bound(to, 0.05, &config, &registry, |kind| {
                renderer.center_offset(kind, angle)
            });
            assert!(!done.active);
            renderer.render_frame(done.kind, &rest.with_transition(done))?;
            assert_eq!(renderer.frame_pixels(), aligned);
        }
        config.transition.center_mode = TransitionCenterMode::AfterMorph;
    }
    Ok(())
}

#[test]
fn comet_dot_inherits_inversion_but_custom_trail_does_not() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    let trail = [Vec2::ZERO, Vec2::new(-32.0, 0.0)].map(|offset| cursor_core::TrailPoint {
        offset,
        radius: 3.0,
        opacity: 1.0,
    });
    let mut frame = FrameTransform {
        trail: &trail,
        trail_color: Some([222, 33, 77]),
        ..Default::default()
    };
    let dot = (64 * 128 + 64) * 4;
    let tail = (64 * 128 + 44) * 4;
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        frame.trail = &trail;
        frame.trail_color = Some([222, 33, 77]);
        for amount in [0.96, 1.0, 0.99, 1.0] {
            frame.motion_sample.dot_morph = amount;
            renderer.render_frame(CursorKind::Normal, &frame)?;
            let mask = renderer
                .invert_mask()
                .ok_or_else(|| RenderError::Backend("missing dot mask".into()))?;
            assert_eq!(mask[dot + 3], 255);
            assert_eq!(mask[tail + 3], 0);
            assert_eq!(
                &renderer.frame_pixels()[tail..tail + 4],
                &[222, 33, 77, 255]
            );
        }
        let origin = renderer.frame_pixels()[dot..dot + 4].to_vec();
        frame.trail_color = None;
        renderer.render_frame(CursorKind::Normal, &frame)?;
        assert_eq!(&renderer.frame_pixels()[dot..dot + 4], &origin);
        assert_eq!(&renderer.frame_pixels()[tail..tail + 4], &origin);
        renderer.render_frame(CursorKind::Wait, &frame)?;
        assert!(renderer.invert_mask().is_none());
        frame.trail = &[];
        for enabled in [true, false, true] {
            renderer.set_invert_mask_enabled(enabled);
            renderer.render_frame(CursorKind::Normal, &frame)?;
            assert_eq!(renderer.invert_mask().is_some(), enabled);
        }
    }
    Ok(())
}

#[test]
fn dot_and_trail_keep_hotspot_and_clear_old_pixels() -> Result<(), RenderError> {
    use cursor_core::{MotionSample, TrailPoint};
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    let trail =
        [Vec2::ZERO, Vec2::new(-32.0, 0.0), Vec2::new(-32.0, -24.0)].map(|offset| TrailPoint {
            offset,
            radius: 3.0,
            opacity: 0.7,
        });
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        let rest = FrameTransform::default();
        renderer.render_frame(CursorKind::Normal, &rest)?;
        let original = renderer.frame_pixels().to_vec();
        let mut frame = FrameTransform {
            motion_sample: MotionSample {
                dot_morph: 1.0,
                ..Default::default()
            },
            morph_from: Some(CursorKind::Pointer),
            morph_t: 0.5,
            ..Default::default()
        };
        renderer.render_frame(CursorKind::Normal, &frame)?;
        let dot = renderer.frame_pixels();
        let bounds = renderer
            .comet_bounds()
            .ok_or_else(|| RenderError::Backend("missing comet bounds".into()))?;
        assert_eq!(bounds.frame, bounds.dot);
        assert_eq!(dot[(64 * 128 + 64) * 4 + 3], 255);
        for (i, pixel) in dot.chunks_exact(4).enumerate() {
            let distance = Vec2::new((i % 128) as f32 - 63.5, (i / 128) as f32 - 63.5).length();
            if distance > 7.0 {
                assert_eq!(pixel[3], 0);
            }
            if distance < 4.0 {
                assert_eq!(pixel[3], 255);
            }
        }
        frame.trail = &trail;
        frame.hotspot = Vec2::new(24.0, -12.0);
        renderer.render_frame(CursorKind::Normal, &frame)?;
        let shifted = renderer.frame_pixels();
        let bounds = renderer
            .comet_bounds()
            .ok_or_else(|| RenderError::Backend("missing trail bounds".into()))?;
        assert!(bounds.frame[0] < bounds.dot[0]);
        assert!(bounds.frame[1] < bounds.dot[1]);
        let [left, top, right, bottom] = bounds.frame;
        for (i, _) in shifted
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| p[3] > 0)
        {
            assert!((left..right).contains(&(i as u32 % 128)));
            assert!((top..bottom).contains(&(i as u32 / 128)));
        }
        assert_eq!(shifted[(52 * 128 + 88) * 4 + 3], 255);
        assert!(shifted[(52 * 128 + 70) * 4 + 3] > 120);
        assert_eq!(shifted[(64 * 128 + 64) * 4 + 3], 0);
        frame.hotspot = Vec2::ZERO;
        frame.motion_sample.dot_morph = 0.55;
        renderer.render_frame(CursorKind::Normal, &frame)?;
        let px = renderer.frame_pixels();
        assert!(renderer.comet_bounds().is_none());
        assert!(px[(50 * 128 + 32) * 4 + 3] > 120);
        assert!(px[(64 * 128 + 45) * 4 + 3] > 120);
        assert_eq!(px[(52 * 128 + 48) * 4 + 3], 0);
        assert!(px
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|v| *v <= p[3])));
        renderer.render_frame(CursorKind::Normal, &rest)?;
        assert_eq!(renderer.frame_pixels(), original);
    }
    Ok(())
}

#[test]
fn visual_center_pivot_and_new_geometric_channels_change_the_shape() -> Result<(), RenderError> {
    use cursor_core::{MotionPivot, MotionSample};
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    renderer.set_base_scale(1.5);
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    let original = renderer.frame_pixels().to_vec();
    let transform = FrameTransform {
        motion_pivot: MotionPivot::VisualCenter,
        motion_sample: MotionSample {
            scale_uniform: 1.2,
            shear: 0.2,
            twist_deg: 8.0,
            wave_amplitude: 1.5,
            wave_frequency: 2.5,
            translate_screen_x: 5.0,
            ..Default::default()
        },
        ..Default::default()
    };
    renderer.render_frame(CursorKind::Normal, &transform)?;
    assert_ne!(renderer.frame_pixels(), original);
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    assert_eq!(renderer.frame_pixels(), original);
    Ok(())
}

#[test]
#[allow(clippy::expect_used)]
fn builtin_pack_uses_semantic_tokens_and_matching_dash_perimeters() {
    let pack = CursorPack::from_json_str(DEFAULT_PACK_JSON).expect("valid built-in .ffcpack");
    for (theme_name, map) in [("light", &pack.cursors.light), ("dark", &pack.cursors.dark)] {
        for (kind, cur) in map {
            for (i, sh) in cur.shapes.iter().enumerate() {
                if let Some(ColorRef::Rgb(rgb)) = &sh.fill {
                    panic!("{theme_name}.{kind:?}[{i}] fill uses raw RGB literal {rgb:?}");
                }
                if let Some(ColorRef::Rgb(rgb)) = &sh.stroke {
                    panic!("{theme_name}.{kind:?}[{i}] stroke uses raw RGB literal {rgb:?}");
                }
                if let Some(dash) = sh.dash {
                    let pts = flatten_shape_cmds(&sh.cmds);
                    let perim = polyline_length(&pts);
                    let total = dash.on + dash.off;
                    assert!(
                        (total - perim).abs() < 0.25,
                        "{theme_name}.{kind:?}[{i}] dash total {total:.3} != perimeter {perim:.3}"
                    );
                }
            }
        }
    }
}

#[test]
#[allow(clippy::expect_used)]
fn supersample_2x_renders_premultiplied_normal_and_morph_frames() {
    let mut renderer =
        RigVectorRenderer::new(128, 128, ThemeVariant::Light).expect("create renderer");
    renderer.set_base_scale(1.5);
    renderer.set_supersample_2x(true);

    let transform = FrameTransform::default();
    renderer
        .render_frame(CursorKind::Normal, &transform)
        .expect("render normal 2x");
    let px = renderer.frame_pixels();
    let non_zero = px.chunks_exact(4).filter(|p| p[3] > 0).count();
    assert!(non_zero > 50, "expected visible pixels, got {non_zero}");
    for p in px.chunks_exact(4) {
        assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    }

    let morph = FrameTransform {
        morph_from: Some(CursorKind::Normal),
        morph_t: 0.5,
        ..Default::default()
    };
    renderer
        .render_frame(CursorKind::Pointer, &morph)
        .expect("render morph 2x");
    let morph_non_zero = renderer
        .frame_pixels()
        .chunks_exact(4)
        .filter(|p| p[3] > 0)
        .count();
    assert!(morph_non_zero > 50, "expected visible morph pixels");

    renderer.set_supersample_2x(false);
    assert!(renderer.ssaa_pixmap.is_none());
    renderer
        .render_frame(CursorKind::Normal, &transform)
        .expect("render normal 1x after disable");
    let after_off = renderer
        .frame_pixels()
        .chunks_exact(4)
        .filter(|p| p[3] > 0)
        .count();
    assert!(after_off > 50);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn frame_cache_preserves_upstream_ssaa_morph_dot_and_trail_pixels() {
    let mut cached = RigVectorRenderer::new(96, 96, ThemeVariant::Light).unwrap();
    let mut ref_renderer = RigVectorRenderer::new(96, 96, ThemeVariant::Light).unwrap();
    let trail = [
        cursor_core::TrailPoint {
            offset: Vec2::new(-8.0, 4.0),
            opacity: 0.8,
            radius: 3.0,
        },
        cursor_core::TrailPoint {
            offset: Vec2::new(-16.0, 3.0),
            opacity: 0.4,
            radius: 3.0,
        },
    ];
    for aa in [false, true] {
        cached.set_supersample_2x(aa);
        ref_renderer.set_supersample_2x(aa);
        for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
            cached.set_theme(theme);
            ref_renderer.set_theme(theme);
            for i in 0..30 {
                let mut t = FrameTransform::default();
                let kind = match i % 5 {
                    0 => CursorKind::Normal,
                    1 => {
                        t.morph_from = Some(CursorKind::Normal);
                        t.morph_t = 0.35;
                        CursorKind::Text
                    }
                    2 => {
                        t.time_sec = i as f64 * 0.17;
                        CursorKind::Wait
                    }
                    3 => {
                        t.motion_sample.dot_morph = 0.5;
                        t.hotspot = Vec2::new(3., 2.);
                        CursorKind::Normal
                    }
                    _ => {
                        t.trail = &trail;
                        CursorKind::Normal
                    }
                };
                ref_renderer.invalidate_render_cache();
                cached.render_frame(kind, &t).unwrap();
                ref_renderer.render_frame(kind, &t).unwrap();
                assert_eq!(cached.frame_pixels(), ref_renderer.frame_pixels());
                cached.render_frame(kind, &t).unwrap();
                assert_eq!(cached.frame_pixels(), ref_renderer.frame_pixels());
            }
        }
    }
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn renders_inline_png_bitmap_directly() {
    let png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let json = format!(
        r#"{{
            "name": "Red Dot",
            "cursors": {{
                "light": {{
                    "normal": {{
                        "hotspot": [16.0, 16.0],
                        "bitmap": {{ "png_base64": "{png_b64}", "size": [16.0, 16.0], "pixelated": true }}
                    }}
                }},
                "dark": {{}}
            }}
        }}"#
    );
    let pack = CursorPack::from_json_str(&json).unwrap();
    let mut renderer = RigVectorRenderer::new(64, 64, ThemeVariant::Light).unwrap();
    renderer.set_pack(pack);
    renderer
        .render_frame(CursorKind::Normal, &FrameTransform::default())
        .unwrap();
    let px = renderer.frame_pixels();
    let has_red = px
        .chunks_exact(4)
        .any(|p| p[0] > 200 && p[1] < 20 && p[2] < 20 && p[3] > 200);
    assert!(has_red, "expected rendered red bitmap pixels");
    let original = px.to_vec();
    let effect = crate::transform::ClickEffect {
        offset: Vec2::ZERO,
        progress: 0.5,
        ripple: 1.0,
        particles: 1.0,
    };
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        let mut moving = FrameTransform::default();
        moving.motion_sample.dot_morph = 1.0;
        renderer.render_frame(CursorKind::Normal, &moving).unwrap();
        assert_eq!(original, renderer.frame_pixels());
        assert!(renderer.comet_bounds().is_none());
        renderer
            .render_frame(
                CursorKind::Normal,
                &FrameTransform {
                    clicks: &[effect],
                    ..Default::default()
                },
            )
            .unwrap();
        assert_ne!(original, renderer.frame_pixels());
        renderer
            .render_frame(CursorKind::Normal, &FrameTransform::default())
            .unwrap();
        assert_eq!(original, renderer.frame_pixels());
    }
}

#[test]
fn morph_cache_reuse_and_pair_changes_match_fresh_contours() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(96, 96, ThemeVariant::Light)?;
    for supersample in [false, true] {
        renderer.set_supersample_2x(supersample);
        for (from, to) in [
            (CursorKind::Normal, CursorKind::Text),
            (CursorKind::Normal, CursorKind::Text),
            (CursorKind::Text, CursorKind::Help),
            (CursorKind::Help, CursorKind::Normal),
            (CursorKind::Normal, CursorKind::Text),
        ] {
            for morph_t in [0.25, 0.7] {
                let transform = FrameTransform {
                    morph_from: Some(from),
                    morph_t,
                    ..FrameTransform::default()
                };
                renderer.render_frame(to, &transform)?;
                let reused = renderer.frame_pixels().to_vec();
                renderer.morph_cache.replace(None);
                renderer.invalidate_render_cache();
                renderer.render_frame(to, &transform)?;
                assert_eq!(renderer.frame_pixels(), reused);
            }
        }
    }
    Ok(())
}

#[test]
#[allow(clippy::unwrap_used)]
fn invert_mask_is_generated_for_annotated_builtin_cursors() {
    for use_ssaa in [false, true] {
        let mut r = RigVectorRenderer::new(128, 128, ThemeVariant::Light).unwrap();
        r.set_supersample_2x(use_ssaa);
        let xf = FrameTransform::default();
        for kind in [
            CursorKind::Normal,
            CursorKind::Pointer,
            CursorKind::Text,
            CursorKind::Crosshair,
            CursorKind::EwResize,
        ] {
            r.render_frame(kind, &xf).unwrap();
            let mask = r.invert_mask();
            assert!(
                mask.is_some(),
                "expected invert_mask for {kind:?} (ssaa={use_ssaa})"
            );
            let mask = mask.unwrap();
            assert_eq!(mask.len(), 128 * 128 * 4);
            let nonzero = mask.chunks_exact(4).filter(|px| px[3] > 0).count();
            assert!(
                nonzero > 10,
                "expected non-empty invert_mask for {kind:?} (ssaa={use_ssaa}), got {nonzero}"
            );
        }
        // Wait cursor has no invert tag -> mask must be None
        r.render_frame(CursorKind::Wait, &xf).unwrap();
        assert!(
            r.invert_mask().is_none(),
            "expected None invert_mask for Wait (ssaa={use_ssaa})"
        );
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn invert_mask_persists_during_path_morph() {
    for use_ssaa in [false, true] {
        let mut r = RigVectorRenderer::new(128, 128, ThemeVariant::Light).unwrap();
        r.set_supersample_2x(use_ssaa);
        for morph_t in [0.1, 0.5, 0.9] {
            let xf = FrameTransform {
                morph_from: Some(CursorKind::Normal),
                morph_t,
                ..Default::default()
            };
            r.render_frame(CursorKind::Text, &xf).unwrap();
            let mask = r.invert_mask();
            assert!(
                mask.is_some(),
                "expected invert_mask during morph t={morph_t} (ssaa={use_ssaa})"
            );
            let nonzero = mask.unwrap().chunks_exact(4).filter(|px| px[3] > 0).count();
            assert!(
                nonzero > 10,
                "expected non-empty invert_mask during morph t={morph_t} (ssaa={use_ssaa}), got {nonzero}"
            );
            r.set_invert_mask_enabled(false);
            r.render_frame(CursorKind::Text, &xf).unwrap();
            assert!(r.invert_mask().is_none());
            r.set_invert_mask_enabled(true);
            r.render_frame(CursorKind::Text, &xf).unwrap();
            assert!(r.invert_mask().is_some());
        }
    }
}

#[test]
fn morph_preserves_separate_strokes_and_interpolates_invert_coverage() -> Result<(), RenderError> {
    use cursor_core::InvertTarget;
    let mut renderer = RigVectorRenderer::new(96, 96, ThemeVariant::Light)?;
    let mut pack = renderer.default_pack.clone();
    let mut cursor = pack.cursors.light[&CursorKind::Normal].clone();
    cursor.hotspot = [16.0, 16.0];
    let shape = &mut cursor.shapes[0];
    shape.fill = None;
    shape.stroke = Some(ColorRef::Rgb([255, 0, 0]));
    shape.recolorable = false;
    shape.stroke_width = 3.0;
    shape.opacity = 0.5;
    shape.invert = InvertTarget::Stroke;
    shape.cmds = vec![
        PackCmd::MoveTo { p: [4.0, 8.0] },
        PackCmd::LineTo { p: [28.0, 8.0] },
        PackCmd::MoveTo { p: [4.0, 24.0] },
        PackCmd::LineTo { p: [28.0, 24.0] },
    ];
    pack.cursors
        .light
        .insert(CursorKind::Normal, cursor.clone());
    let shape = &mut cursor.shapes[0];
    shape.invert = InvertTarget::None;
    shape.stroke = Some(ColorRef::Rgb([0, 0, 255]));
    shape.cmds = vec![
        PackCmd::MoveTo { p: [28.0, 8.0] },
        PackCmd::LineTo { p: [4.0, 8.0] },
    ];
    pack.cursors.light.insert(CursorKind::Pointer, cursor);
    renderer.set_pack(pack);
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        for t in [0.0, 0.25, 0.49, 0.5, 0.51, 0.75, 1.0] {
            let pose = FrameTransform {
                morph_from: Some(CursorKind::Normal),
                morph_t: t,
                ..Default::default()
            };
            renderer.render_frame(CursorKind::Pointer, &pose)?;
            let alpha = |pixels: &[u8], y: usize| pixels[(y * 96 + 48) * 4 + 3];
            assert_eq!(alpha(renderer.frame_pixels(), 48), 0, "bridge at {t}");
            assert!(alpha(renderer.frame_pixels(), 40).abs_diff(128) <= 1);
            let fading = alpha(renderer.frame_pixels(), 56);
            assert!(fading.abs_diff(((1.0 - t) * 128.0).round() as u8) <= 1);
            let coverage = renderer.invert_mask().map_or(0, |mask| alpha(mask, 40));
            if let Some(mask) = renderer.invert_mask() {
                let index = (40 * 96 + 48) * 4;
                assert_eq!(&mask[index..index + 3], &[coverage, 0, 0]);
            }
            assert!(
                coverage.abs_diff(((1.0 - t) * 128.0).round() as u8) <= 1,
                "{t}: {coverage}"
            );
        }
    }
    Ok(())
}

#[test]
fn morph_endpoints_match_exact_beziers_and_masks() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Dark)?;
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        for (t, kind) in [(0.0, CursorKind::Normal), (1.0, CursorKind::Wait)] {
            let rest = FrameTransform {
                angle_rad: 0.5,
                scale: 2.0,
                ..Default::default()
            };
            renderer.render_frame(kind, &rest)?;
            let pixels = renderer.frame_pixels().to_vec();
            let mask = renderer.invert_mask().map(<[u8]>::to_vec);
            let pose = FrameTransform {
                morph_from: Some(CursorKind::Normal),
                morph_t: t,
                ..rest
            };
            renderer.render_frame(CursorKind::Wait, &pose)?;
            assert_eq!(renderer.frame_pixels(), pixels);
            assert_eq!(renderer.invert_mask(), mask.as_deref());
        }
    }
    Ok(())
}

#[test]
fn opposite_winding_and_shifted_curve_start_preserve_a_hole() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(96, 96, ThemeVariant::Light)?;
    let mut pack = renderer.default_pack.clone();
    let mut cursor = pack.cursors.light[&CursorKind::Normal].clone();
    cursor.hotspot = [16.0, 16.0];
    cursor.shapes.truncate(1);
    let shape = &mut cursor.shapes[0];
    shape.fill = Some(ColorRef::Rgb([255; 3]));
    shape.stroke = None;
    // A lens with a rectangular hole. Both contours reverse in the second cursor.
    shape.cmds = vec![
        PackCmd::MoveTo { p: [4.0, 16.0] },
        PackCmd::CubicTo {
            c1: [4.0, 0.0],
            c2: [28.0, 0.0],
            p: [28.0, 16.0],
        },
        PackCmd::CubicTo {
            c1: [28.0, 32.0],
            c2: [4.0, 32.0],
            p: [4.0, 16.0],
        },
        PackCmd::Close,
        PackCmd::MoveTo { p: [12.0, 12.0] },
        PackCmd::LineTo { p: [12.0, 20.0] },
        PackCmd::LineTo { p: [20.0, 20.0] },
        PackCmd::LineTo { p: [20.0, 12.0] },
        PackCmd::Close,
    ];
    pack.cursors
        .light
        .insert(CursorKind::Normal, cursor.clone());
    let cmds = &mut cursor.shapes[0].cmds;
    cmds[0] = PackCmd::MoveTo { p: [28.0, 16.0] };
    cmds[1] = PackCmd::CubicTo {
        c1: [28.0, 0.0],
        c2: [4.0, 0.0],
        p: [4.0, 16.0],
    };
    cmds[2] = PackCmd::CubicTo {
        c1: [4.0, 32.0],
        c2: [28.0, 32.0],
        p: [28.0, 16.0],
    };
    cmds.swap(5, 7);
    pack.cursors.light.insert(CursorKind::Pointer, cursor);
    renderer.set_pack(pack);
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let pose = FrameTransform {
            morph_from: Some(CursorKind::Normal),
            morph_t: t,
            ..Default::default()
        };
        renderer.render_frame(CursorKind::Pointer, &pose)?;
        let alpha = |y: usize| renderer.frame_pixels()[(y * 96 + 48) * 4 + 3];
        assert_eq!(alpha(48), 0, "hole at {t}");
        assert_eq!(alpha(38), 255, "upper curve at {t}");
        assert_eq!(alpha(58), 255, "lower curve at {t}");
    }
    Ok(())
}

#[test]
fn mapped_ink_changes_stroke_coverage_and_hue_for_both_pivots() -> Result<(), RenderError> {
    use cursor_core::MotionSample;
    assert_eq!(shift_hue([200, 50, 50], -120.0), [50, 50, 200]);
    assert_eq!(shift_hue([127; 3], 45.0), [127; 3]);
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light)?;
    let mut pack = renderer.active_pack().clone();
    let normal = pack
        .cursors
        .light
        .get_mut(&CursorKind::Normal)
        .ok_or_else(|| RenderError::Backend("missing normal cursor".into()))?;
    normal.shapes.truncate(1);
    let shape = &mut normal.shapes[0];
    shape.stroke = Some(ColorRef::Rgb([255, 0, 0]));
    shape.fill = None;
    shape.recolorable = false;
    shape.invert = cursor_core::InvertTarget::Stroke;
    renderer.set_pack(pack);
    for ssaa in [false, true] {
        renderer.set_supersample_2x(ssaa);
        let mut pose = FrameTransform::default();
        let coverage = |pixels: &[u8]| pixels.chunks_exact(4).map(|p| u32::from(p[3])).sum::<u32>();
        renderer.render_frame(CursorKind::Normal, &pose)?;
        let original = coverage(renderer.frame_pixels());
        assert!(original > 0);
        for pivot in [MotionPivot::Hotspot, MotionPivot::VisualCenter] {
            pose.apply_sample(
                MotionSample {
                    stroke_scale: 1.25,
                    hue_shift_deg: 60.0,
                    ..Default::default()
                },
                pivot,
            );
        }
        renderer.render_frame(CursorKind::Normal, &pose)?;
        assert!(coverage(renderer.frame_pixels()) > original);
        assert!(renderer
            .frame_pixels()
            .chunks_exact(4)
            .any(|p| p == [0, 255, 0, 255]));
        assert_eq!(renderer.invert_mask(), Some(renderer.frame_pixels()));
    }
    Ok(())
}

#[test]
fn v3_overlay_arc_with_wave_renders_and_respects_progress() -> Result<(), RenderError> {
    use crate::transform::ActiveOverlay;
    use cursor_core::{
        OverlayCap, OverlayLayer, OverlayPathSpec, OverlayShape, WaveKind, WaveSpec,
    };

    let mut renderer = RigVectorRenderer::new(160, 160, ThemeVariant::Dark)?;
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    let base_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    let spec = OverlayPathSpec {
        shape: OverlayShape::Arc {
            radius: 26.0,
            start_deg: -90.0,
            sweep_deg: 360.0,
            squash_y: 0.75,
            tilt_deg: 15.0,
        },
        layer: OverlayLayer::Behind,
        space: cursor_core::OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        stroke_width: 2.5,
        track_opacity: 0.25,
        cap: OverlayCap::Round,
        trim_start: 0.0,
        trim_end: 1.0,
        wave: Some(WaveSpec {
            kind: WaveKind::Sine,
            base: 0.0,
            amplitude: 2.0,
            frequency: 6.0,
            phase: 0.0,
            decay: 0.0,
        }),
        color: None,
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: std::collections::BTreeMap::new(),
    };

    let half = [ActiveOverlay {
        offset: Vec2::ZERO,
        progress: 0.5,
        overlay_progress: 0.5,
        opacity: 1.0,
        sign: 1.0,
        spec: spec.clone(),
    }];
    let full = [ActiveOverlay {
        offset: Vec2::ZERO,
        progress: 1.0,
        overlay_progress: 1.0,
        opacity: 1.0,
        sign: 1.0,
        spec,
    }];

    let half_frame = FrameTransform {
        overlays: &half,
        ..Default::default()
    };
    renderer.render_frame(CursorKind::Normal, &half_frame)?;
    let half_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    let full_frame = FrameTransform {
        overlays: &full,
        ..Default::default()
    };
    renderer.render_frame(CursorKind::Normal, &full_frame)?;
    let full_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    assert!(half_cov > base_cov, "half progress ring should add pixels");
    assert!(
        full_cov > half_cov,
        "full progress ring should cover more pixels than half"
    );
    Ok(())
}

#[test]
fn v3_emitter_and_faux_3d_tilt_render_deterministically() -> Result<(), RenderError> {
    use crate::transform::ActiveEmitter;
    use cursor_core::{EmitterShape, EmitterSpec, OverlayLayer};

    let mut renderer = RigVectorRenderer::new(160, 160, ThemeVariant::Dark)?;
    let emitter = [ActiveEmitter {
        offset: Vec2::ZERO,
        progress: 0.65,
        opacity: 1.0,
        sign: 1.0,
        loop_time: None,
        spec: EmitterSpec {
            count: 10,
            shape: EmitterShape::Star,
            layer: OverlayLayer::Front,
            space: cursor_core::OverlaySpace::Local,
            anchor: MotionPivot::VisualCenter,
            offset: [0.0, 0.0],
            transform: Default::default(),
            angle_deg: -90.0,
            spread_deg: 45.0,
            speed_min: 18.0,
            speed_max: 34.0,
            size_start: 3.0,
            size_end: 1.5,
            gravity_y: 0.0,
            seed: 42,
            life_stagger: 0.0,
            color: None,
            blend_mode: Default::default(),
            window: None,
            window_outside: Default::default(),
            tracks: std::collections::BTreeMap::new(),
        },
    }];

    let em_frame = FrameTransform {
        emitters: &emitter,
        ..Default::default()
    };
    renderer.render_frame(CursorKind::Normal, &em_frame)?;
    let first = renderer.frame_pixels().to_vec();
    renderer.render_frame(CursorKind::Normal, &em_frame)?;
    let second = renderer.frame_pixels().to_vec();
    assert_eq!(first, second, "seeded emitter must be deterministic");

    let cov = |pixels: &[u8]| pixels.chunks_exact(4).map(|p| u32::from(p[3])).sum::<u32>();
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    let rest_cov = cov(renderer.frame_pixels());
    assert!(
        cov(&first) > rest_cov,
        "emitter stars must add visible coverage"
    );

    let mut tilted = FrameTransform::default();
    tilted.apply_sample(
        cursor_core::MotionSample {
            rotate_y_deg: 72.0,
            ..Default::default()
        },
        MotionPivot::VisualCenter,
    );
    renderer.render_frame(CursorKind::Normal, &tilted)?;
    let tilted_cov = cov(renderer.frame_pixels());
    assert!(
        tilted_cov < rest_cov,
        "faux-3D rotate_y_deg should foreshorten the cursor silhouette"
    );
    Ok(())
}

#[test]
fn layer_window_and_stroke_scale_channel_control_visibility_and_thickness(
) -> Result<(), RenderError> {
    use crate::transform::ActiveOverlay;
    use cursor_core::{
        window_progress, ChannelTrack, OverlayCap, OverlayChannel, OverlayLayer, OverlayPathSpec,
        OverlayShape,
    };
    use std::collections::BTreeMap;

    assert_eq!(window_progress(None, 0.4), Some(0.4));
    assert_eq!(window_progress(Some([0.2, 0.8]), 0.1), None);
    assert_eq!(window_progress(Some([0.2, 0.8]), 0.9), None);
    let mid = window_progress(Some([0.2, 0.8]), 0.5).unwrap_or(-1.0);
    assert!((mid - 0.5).abs() < 1e-5);

    let mut renderer = RigVectorRenderer::new(160, 160, ThemeVariant::Dark)?;
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    let base_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    let mut tracks = BTreeMap::new();
    tracks.insert(
        OverlayChannel::StrokeScale,
        ChannelTrack {
            keys: vec![[0.0, 1.0], [1.0, 3.0]],
            wave: None,
            input: None,
            range: None,
            interpolation: cursor_core::Interpolation::Linear,
            amount: None,
            when: None,
        },
    );
    let spec = OverlayPathSpec {
        shape: OverlayShape::Arc {
            radius: 26.0,
            start_deg: -90.0,
            sweep_deg: 360.0,
            squash_y: 1.0,
            tilt_deg: 0.0,
        },
        layer: OverlayLayer::Behind,
        space: cursor_core::OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        stroke_width: 2.0,
        track_opacity: 0.0,
        cap: OverlayCap::Round,
        trim_start: 0.0,
        trim_end: 1.0,
        wave: None,
        color: None,
        blend_mode: Default::default(),
        window: Some([0.2, 0.8]),
        window_outside: Default::default(),
        tracks,
    };
    assert!(spec.validate().is_ok());

    let outside = [ActiveOverlay {
        offset: Vec2::ZERO,
        progress: 0.1,
        overlay_progress: 1.0,
        opacity: 1.0,
        sign: 1.0,
        spec: spec.clone(),
    }];
    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            overlays: &outside,
            ..Default::default()
        },
    )?;
    let outside_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();
    assert_eq!(
        outside_cov, base_cov,
        "overlay must not render outside its window"
    );

    let start_win = [ActiveOverlay {
        offset: Vec2::ZERO,
        progress: 0.2,
        overlay_progress: 1.0,
        opacity: 1.0,
        sign: 1.0,
        spec: spec.clone(),
    }];
    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            overlays: &start_win,
            ..Default::default()
        },
    )?;
    let thin_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    let end_win = [ActiveOverlay {
        offset: Vec2::ZERO,
        progress: 0.8,
        overlay_progress: 1.0,
        opacity: 1.0,
        sign: 1.0,
        spec,
    }];
    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            overlays: &end_win,
            ..Default::default()
        },
    )?;
    let thick_cov: u32 = renderer
        .frame_pixels()
        .chunks_exact(4)
        .map(|px| u32::from(px[3]))
        .sum();

    assert!(
        thin_cov > base_cov,
        "overlay should render inside its window"
    );
    assert!(
        thick_cov > thin_cov,
        "stroke_scale=3.0 should cover more pixels than stroke_scale=1.0"
    );
    Ok(())
}

#[test]
fn overlay_and_emitter_hue_geometry_and_dynamics_channels_render() -> Result<(), RenderError> {
    use crate::transform::{ActiveEmitter, ActiveOverlay};
    use cursor_core::{
        ChannelTrack, EmitterChannel, EmitterShape, EmitterSpec, Interpolation, OverlayCap,
        OverlayChannel, OverlayLayer, OverlayPathSpec, OverlayShape,
    };
    use std::collections::BTreeMap;

    let mut ov_tracks = BTreeMap::new();
    ov_tracks.insert(
        OverlayChannel::HueShiftDeg,
        ChannelTrack {
            keys: vec![[0.0, 0.0], [1.0, 180.0]],
            wave: None,
            input: None,
            range: None,
            interpolation: Interpolation::Linear,
            amount: None,
            when: None,
        },
    );
    ov_tracks.insert(
        OverlayChannel::Radius,
        ChannelTrack {
            keys: vec![[0.0, 18.0], [1.0, 34.0]],
            wave: None,
            input: None,
            range: None,
            interpolation: Interpolation::Linear,
            amount: None,
            when: None,
        },
    );
    let ov_spec = OverlayPathSpec {
        shape: OverlayShape::Arc {
            radius: 18.0,
            start_deg: 0.0,
            sweep_deg: 360.0,
            squash_y: 1.0,
            tilt_deg: 0.0,
        },
        layer: OverlayLayer::Front,
        space: cursor_core::OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        stroke_width: 2.5,
        track_opacity: 0.0,
        cap: OverlayCap::Round,
        trim_start: 0.0,
        trim_end: 1.0,
        wave: None,
        color: None,
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: ov_tracks,
    };
    assert!(ov_spec.validate().is_ok());

    let mut em_tracks = BTreeMap::new();
    em_tracks.insert(
        EmitterChannel::HueShiftDeg,
        ChannelTrack {
            keys: vec![[0.0, 0.0], [1.0, 120.0]],
            wave: None,
            input: None,
            range: None,
            interpolation: Interpolation::Linear,
            amount: None,
            when: None,
        },
    );
    em_tracks.insert(
        EmitterChannel::SizeScale,
        ChannelTrack {
            keys: vec![[0.0, 0.5], [1.0, 2.0]],
            wave: None,
            input: None,
            range: None,
            interpolation: Interpolation::Linear,
            amount: None,
            when: None,
        },
    );
    let em_spec = EmitterSpec {
        count: 8,
        shape: EmitterShape::Circle,
        layer: OverlayLayer::Front,
        space: cursor_core::OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        angle_deg: 0.0,
        spread_deg: 360.0,
        speed_min: 12.0,
        speed_max: 24.0,
        size_start: 2.0,
        size_end: 2.0,
        gravity_y: 0.0,
        seed: 7,
        life_stagger: 0.0,
        color: None,
        blend_mode: Default::default(),
        window: Some([0.2, 0.9]),
        window_outside: Default::default(),
        tracks: em_tracks,
    };
    assert!(em_spec.validate().is_ok());

    let mut renderer = RigVectorRenderer::new(160, 160, ThemeVariant::Dark)?;
    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            overlays: &[ActiveOverlay {
                offset: Vec2::ZERO,
                progress: 0.0,
                overlay_progress: 1.0,
                opacity: 1.0,
                sign: 1.0,
                spec: ov_spec.clone(),
            }],
            emitters: &[ActiveEmitter {
                offset: Vec2::ZERO,
                progress: 0.2,
                opacity: 1.0,
                sign: 1.0,
                loop_time: None,
                spec: em_spec.clone(),
            }],
            ..Default::default()
        },
    )?;
    let f0 = renderer.frame_pixels().to_vec();

    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            overlays: &[ActiveOverlay {
                offset: Vec2::ZERO,
                progress: 1.0,
                overlay_progress: 1.0,
                opacity: 1.0,
                sign: 1.0,
                spec: ov_spec,
            }],
            emitters: &[ActiveEmitter {
                offset: Vec2::ZERO,
                progress: 0.9,
                opacity: 1.0,
                sign: 1.0,
                loop_time: None,
                spec: em_spec,
            }],
            ..Default::default()
        },
    )?;
    let f1 = renderer.frame_pixels().to_vec();
    assert_ne!(
        f0, f1,
        "hue/radius/size channels must change rendered pixels"
    );
    Ok(())
}

#[allow(clippy::expect_used)]
fn make_test_cursor_pack(
    name: &str,
    supports_seed: bool,
    kinds: &[CursorKind],
    as_bitmap: bool,
) -> CursorPack {
    let entry_json = if as_bitmap {
        r#"{"hotspot":[0.0,0.0],"bitmap":{"png_base64":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="}}"#
    } else {
        r#"{"hotspot":[0.0,0.0],"shapes":[]}"#
    };
    let entries: Vec<String> = kinds
        .iter()
        .map(|k| format!(r#""{}":{entry_json}"#, k.id()))
        .collect();
    let map_json = format!("{{{}}}", entries.join(","));
    let raw = format!(
        r#"{{"schema_version":1,"name":"{name}","version":"1.0.0","author":"test","canvas_size":32.0,"palette":{{"supports_seed":{supports_seed}}},"cursors":{{"light":{map_json},"dark":{map_json}}}}}"#
    );
    CursorPack::from_json_str(&raw).expect("test cursor pack")
}

#[test]
fn pack_capabilities_tracks_effective_winning_seed_support() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(64, 64, ThemeVariant::Light)?;
    assert!(renderer.pack_capabilities().supports_seed);

    // Full 30-cursor fixed-palette pack shadows the built-in seed-capable base completely.
    let fixed_full = make_test_cursor_pack("Fixed Full", false, &CursorKind::ALL_KNOWN, false);
    renderer.set_packs(vec![fixed_full]);
    assert!(!renderer.pack_capabilities().supports_seed);

    // Partial 17-standard fixed pack lets extended states fall back to the built-in seed base.
    let fixed_std = make_test_cursor_pack("Fixed Std", false, &CursorKind::ALL_STANDARD, false);
    renderer.set_packs(vec![fixed_std]);
    assert!(renderer.pack_capabilities().supports_seed);

    // Full 30-cursor bitmap pack ignores palette.supports_seed because bitmaps cannot recolor.
    let bitmap_full = make_test_cursor_pack("Bitmap Full", true, &CursorKind::ALL_KNOWN, true);
    renderer.set_packs(vec![bitmap_full]);
    assert!(!renderer.pack_capabilities().supports_seed);
    Ok(())
}

#[test]
fn v31_velocity_space_sign_mirror_and_loop_time_emitters_render() -> Result<(), RenderError> {
    use crate::transform::{ActiveEmitter, ActiveOverlay};
    use cursor_core::{
        EmitterShape, EmitterSpec, OverlayCap, OverlayLayer, OverlayPathSpec, OverlayShape,
        OverlaySpace,
    };

    let ov_spec = OverlayPathSpec {
        shape: OverlayShape::Arc {
            radius: 22.0,
            start_deg: -140.0,
            sweep_deg: 100.0,
            squash_y: 0.6,
            tilt_deg: 0.0,
        },
        layer: OverlayLayer::Front,
        space: OverlaySpace::Velocity,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, -4.0],
        transform: Default::default(),
        stroke_width: 3.0,
        track_opacity: 0.0,
        cap: OverlayCap::Round,
        trim_start: 0.0,
        trim_end: 1.0,
        wave: None,
        color: Some([14, 165, 233]),
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: std::collections::BTreeMap::new(),
    };
    let em_spec = EmitterSpec {
        count: 10,
        shape: EmitterShape::Star,
        layer: OverlayLayer::Front,
        space: OverlaySpace::Velocity,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 6.0],
        transform: Default::default(),
        angle_deg: 90.0,
        spread_deg: 60.0,
        speed_min: 12.0,
        speed_max: 24.0,
        size_start: 2.2,
        size_end: 0.6,
        gravity_y: 0.0,
        seed: 77,
        life_stagger: 0.0,
        color: Some([250, 204, 21]),
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: std::collections::BTreeMap::new(),
    };

    let mut renderer = RigVectorRenderer::new(160, 160, ThemeVariant::Dark)?;
    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            velocity_angle: Some(std::f32::consts::FRAC_PI_2),
            overlays: &[ActiveOverlay {
                offset: Vec2::ZERO,
                progress: 1.0,
                overlay_progress: 1.0,
                opacity: 1.0,
                sign: 1.0,
                spec: ov_spec.clone(),
            }],
            emitters: &[ActiveEmitter {
                offset: Vec2::ZERO,
                progress: 0.4,
                opacity: 1.0,
                sign: 1.0,
                loop_time: Some(1.35),
                spec: em_spec.clone(),
            }],
            ..Default::default()
        },
    )?;
    let pos_right = renderer.frame_pixels().to_vec();

    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            velocity_angle: Some(std::f32::consts::FRAC_PI_2),
            overlays: &[ActiveOverlay {
                offset: Vec2::ZERO,
                progress: 1.0,
                overlay_progress: 1.0,
                opacity: 1.0,
                sign: -1.0,
                spec: ov_spec.clone(),
            }],
            emitters: &[ActiveEmitter {
                offset: Vec2::ZERO,
                progress: 0.4,
                opacity: 1.0,
                sign: 1.0,
                loop_time: Some(1.35),
                spec: em_spec.clone(),
            }],
            ..Default::default()
        },
    )?;
    let neg_mirrored = renderer.frame_pixels().to_vec();
    assert_ne!(
        pos_right, neg_mirrored,
        "negative sign must mirror arc sweep"
    );

    renderer.render_frame(
        CursorKind::Normal,
        &FrameTransform {
            velocity_angle: Some(-std::f32::consts::FRAC_PI_2),
            overlays: &[ActiveOverlay {
                offset: Vec2::ZERO,
                progress: 1.0,
                overlay_progress: 1.0,
                opacity: 1.0,
                sign: 1.0,
                spec: ov_spec,
            }],
            emitters: &[ActiveEmitter {
                offset: Vec2::ZERO,
                progress: 0.4,
                opacity: 1.0,
                sign: 1.0,
                loop_time: Some(1.85),
                spec: em_spec,
            }],
            ..Default::default()
        },
    )?;
    let pos_left = renderer.frame_pixels().to_vec();
    assert_ne!(
        pos_right, pos_left,
        "velocity_angle must rotate overlay space"
    );
    Ok(())
}

#[test]
fn pack_coverage_reports_priority_wins_occlusion_and_fallback() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(64, 64, ThemeVariant::Light)?;

    // Mixed 3-layer stack: top partial, mid partial with overlap, built-in base fallback.
    let mid = make_test_cursor_pack(
        "Mid Patch",
        false,
        &[
            CursorKind::Normal,
            CursorKind::Progress,
            CursorKind::Wait,
            CursorKind::Grab,
        ],
        false,
    );
    let top = make_test_cursor_pack(
        "Top Theme",
        false,
        &[CursorKind::Normal, CursorKind::Pointer, CursorKind::Grab],
        false,
    );
    renderer.set_packs(vec![mid, top]);
    let snap = renderer.pack_coverage(ThemeVariant::Light);
    assert_eq!(snap.layers.len(), 3);
    assert_eq!(snap.layers[0].name, "Top Theme");
    assert_eq!(snap.layers[0].extra_index, Some(1));
    assert_eq!(snap.layers[0].win_count, 3);
    assert_eq!(snap.layers[1].name, "Mid Patch");
    assert_eq!(snap.layers[1].extra_index, Some(0));
    assert_eq!(snap.layers[1].win_count, 2);
    assert!(snap.layers[2].is_builtin);
    assert_eq!(snap.layers[2].extra_index, None);
    assert_eq!(snap.layers[2].win_count, 25);

    // `Normal` (index 0) is defined in both top and mid, won by top (layer 0).
    assert_eq!(snap.winner_layer[0], Some(0));
    assert!(snap.layers[0].wins[0]);
    assert!(snap.layers[1].defines[0] && !snap.layers[1].wins[0]);

    // `Progress` (index 3) is missing in top, won by mid (layer 1).
    assert_eq!(snap.winner_layer[3], Some(1));
    assert!(!snap.layers[0].defines[3]);
    assert!(snap.layers[1].wins[3]);

    // Full occlusion stack: 30/30 top shadows 0/30 mid and 0/30 base.
    let full_mid = make_test_cursor_pack("DeepSeek", false, &CursorKind::ALL_KNOWN, false);
    let full_top = make_test_cursor_pack("Naiwa", false, &CursorKind::ALL_KNOWN, false);
    renderer.set_packs(vec![full_mid, full_top]);
    let occ = renderer.pack_coverage(ThemeVariant::Light);
    assert_eq!(occ.layers[0].win_count, 30);
    assert_eq!(occ.layers[1].win_count, 0);
    assert_eq!(occ.layers[2].win_count, 0);
    assert!(occ.winner_layer.iter().all(|w| *w == Some(0)));
    Ok(())
}

#[test]
fn dirty_rect_clear_leaves_no_stale_pixels_after_large_effects() -> Result<(), RenderError> {
    use crate::transform::{ActiveEmitter, ActiveOverlay};
    use cursor_core::{
        EmitterShape, EmitterSpec, OverlayCap, OverlayLayer, OverlayPathSpec, OverlayShape,
        OverlaySpace,
    };

    let ov_spec = OverlayPathSpec {
        shape: OverlayShape::Arc {
            radius: 56.0,
            start_deg: 0.0,
            sweep_deg: 360.0,
            squash_y: 1.0,
            tilt_deg: 0.0,
        },
        layer: OverlayLayer::Front,
        space: OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        stroke_width: 4.0,
        track_opacity: 0.0,
        cap: OverlayCap::Round,
        trim_start: 0.0,
        trim_end: 1.0,
        wave: None,
        color: Some([56, 189, 248]),
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: std::collections::BTreeMap::new(),
    };
    let em_spec = EmitterSpec {
        count: 16,
        shape: EmitterShape::Star,
        layer: OverlayLayer::Front,
        space: OverlaySpace::Cursor,
        anchor: MotionPivot::Hotspot,
        offset: [0.0, 0.0],
        transform: Default::default(),
        angle_deg: 0.0,
        spread_deg: 360.0,
        speed_min: 50.0,
        speed_max: 70.0,
        size_start: 4.0,
        size_end: 2.0,
        gravity_y: 0.0,
        seed: 9,
        life_stagger: 0.0,
        color: Some([250, 204, 21]),
        blend_mode: Default::default(),
        window: None,
        window_outside: Default::default(),
        tracks: std::collections::BTreeMap::new(),
    };

    for use_ssaa in [false, true] {
        let mut renderer = RigVectorRenderer::new(256, 256, ThemeVariant::Dark)?;
        renderer.set_supersample_2x(use_ssaa);
        renderer.render_frame(
            CursorKind::Normal,
            &FrameTransform {
                overlays: &[ActiveOverlay {
                    offset: Vec2::ZERO,
                    progress: 1.0,
                    overlay_progress: 1.0,
                    opacity: 1.0,
                    sign: 1.0,
                    spec: ov_spec.clone(),
                }],
                emitters: &[ActiveEmitter {
                    offset: Vec2::ZERO,
                    progress: 0.6,
                    opacity: 1.0,
                    sign: 1.0,
                    loop_time: None,
                    spec: em_spec.clone(),
                }],
                ..Default::default()
            },
        )?;
        let large = renderer.frame_pixels().to_vec();

        // Render plain cursor right after the large overlay/emitter frame.
        renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
        let after = renderer.frame_pixels().to_vec();

        // Compare pixel-for-pixel against a fresh renderer.
        let mut fresh = RigVectorRenderer::new(256, 256, ThemeVariant::Dark)?;
        fresh.set_supersample_2x(use_ssaa);
        fresh.render_frame(CursorKind::Normal, &FrameTransform::default())?;
        assert_ne!(large, after);
        assert_eq!(
            after,
            fresh.frame_pixels(),
            "stale pixels remained after dirty-rect clear (ssaa={use_ssaa})"
        );
    }
    Ok(())
}

#[test]
#[allow(clippy::expect_used)]
fn part_sample_moves_only_tagged_shape() {
    let raw = r#"{
        "schema_version": 1,
        "name": "Part Test Pack",
        "version": "1.0.0",
        "canvas_size": 32.0,
        "palette": {
            "supports_seed": false,
            "default_seed": [5, 150, 105],
            "tokens": {
                "body": { "mode": "fixed", "color": [20, 220, 40] },
                "badge": { "mode": "fixed", "color": [240, 40, 40] }
            }
        },
        "cursors": {
            "light": {
                "normal": {
                    "hotspot": [16.0, 16.0],
                    "center": [16.0, 16.0],
                    "radial": false,
                    "shapes": [
                        {
                            "part": "body",
                            "fill": "body",
                            "stroke_width": 0.0,
                            "recolorable": false,
                            "cmds": [
                                { "op": "M", "p": [4.0, 4.0] },
                                { "op": "L", "p": [10.0, 4.0] },
                                { "op": "L", "p": [10.0, 10.0] },
                                { "op": "L", "p": [4.0, 10.0] },
                                { "op": "Z" }
                            ]
                        },
                        {
                            "part": "badge",
                            "fill": "badge",
                            "stroke_width": 0.0,
                            "recolorable": false,
                            "cmds": [
                                { "op": "M", "p": [18.0, 18.0] },
                                { "op": "L", "p": [24.0, 18.0] },
                                { "op": "L", "p": [24.0, 24.0] },
                                { "op": "L", "p": [18.0, 24.0] },
                                { "op": "Z" }
                            ]
                        }
                    ]
                }
            },
            "dark": {}
        }
    }"#;
    let pack = cursor_core::CursorPack::from_json_str(raw).expect("valid pack");
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Light).expect("renderer");
    renderer.set_pack(pack);
    renderer
        .render_frame(CursorKind::Normal, &FrameTransform::default())
        .expect("render base");
    let base = renderer.frame_pixels().to_vec();
    let shifted_parts = [(
        "badge".to_owned(),
        cursor_core::PartSample {
            translate_x: 0.0,
            translate_y: -8.0,
            ..Default::default()
        },
    )];
    renderer
        .render_frame(
            CursorKind::Normal,
            &FrameTransform {
                part_samples: &shifted_parts,
                ..Default::default()
            },
        )
        .expect("render moved");
    let moved = renderer.frame_pixels().to_vec();

    let count_red = |buf: &[u8]| {
        buf.chunks_exact(4)
            .filter(|px| px[3] > 200 && px[0] > 180 && px[1] < 80)
            .count()
    };
    let count_green = |buf: &[u8]| {
        buf.chunks_exact(4)
            .filter(|px| px[3] > 200 && px[1] > 180 && px[0] < 80)
            .count()
    };
    assert_eq!(count_green(&base), count_green(&moved));
    assert!(count_red(&base) > 0 && count_red(&moved) > 0);
    assert_ne!(base, moved);
    let body_diff = base
        .chunks_exact(4)
        .zip(moved.chunks_exact(4))
        .enumerate()
        .filter(|(i, (a, b))| {
            let x = i % 128;
            let y = i / 128;
            x < 64 && y < 64 && a != b
        })
        .count();
    assert_eq!(body_diff, 0);
}

#[test]
fn resize_reallocates_and_clears_previous_bounds() -> Result<(), RenderError> {
    let mut renderer = RigVectorRenderer::new(128, 128, ThemeVariant::Dark)?;
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    assert!(!renderer.resize(128, 128)?);
    assert!(renderer.resize(256, 256)?);
    assert_eq!(renderer.dimensions(), (256, 256));
    renderer.render_frame(CursorKind::Normal, &FrameTransform::default())?;
    assert!(renderer.frame_pixels().chunks_exact(4).any(|px| px[3] > 0));
    Ok(())
}
