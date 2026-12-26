use super::*;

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
        frame.motion_sample.dot_morph = 0.55;
        renderer.render_frame(CursorKind::Normal, &frame)?;
        let px = renderer.frame_pixels();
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
