use super::*;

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
