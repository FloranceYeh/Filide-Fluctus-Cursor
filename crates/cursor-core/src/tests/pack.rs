use super::*;

#[test]
#[allow(clippy::expect_used)]
fn pack_cursor_computes_center_and_axis_when_omitted() {
    let raw = r#"{
        "name": "Test Pack",
        "palette": {
            "supports_seed": true,
            "default_seed": [5, 150, 105],
            "tokens": {
                "accent": { "mode": "role", "role": "primary" },
                "danger": { "mode": "fixed", "color": [239, 68, 68] }
            }
        },
        "cursors": {
            "light": {
                "normal": {
                    "hotspot": [0.0, 0.0],
                    "shapes": [{
                        "fill": "accent",
                        "stroke": [15, 30, 50],
                        "cmds": [
                            {"op": "M", "p": [0.0, 0.0]},
                            {"op": "L", "p": [10.0, 0.0]},
                            {"op": "L", "p": [10.0, 20.0]},
                            {"op": "Z"}
                        ]
                    }]
                }
            }
        }
    }"#;
    let pack = CursorPack::from_json_str(raw).expect("valid pack json");
    let cur = pack
        .lookup(ThemeVariant::Light, CursorKind::Normal)
        .expect("normal cursor present");
    let rig = cur.resolved_rig();
    assert!((rig.center.x - 5.0).abs() < 1e-4);
    assert!((rig.center.y - 10.0).abs() < 1e-4);
    assert!(rig.axis.length() > 0.99);
    assert!(matches!(
        cur.shapes[0].fill,
        Some(ColorRef::Token(ref name)) if name == "accent"
    ));
}

fn rect_cursor(pts: [[f32; 2]; 4], explicit_axis: Option<[f32; 2]>) -> PackCursor {
    PackCursor {
        hotspot: [16.0, 16.0],
        center: Some([16.0, 16.0]),
        axis: explicit_axis,
        radial: None,
        rig_anchors: Vec::new(),
        bitmap: None,
        shapes: vec![PackShape {
            cmds: vec![
                PackCmd::MoveTo { p: pts[0] },
                PackCmd::LineTo { p: pts[1] },
                PackCmd::LineTo { p: pts[2] },
                PackCmd::LineTo { p: pts[3] },
                PackCmd::Close,
            ],
            fill: None,
            stroke: None,
            stroke_width: 0.0,
            opacity: 1.0,
            recolorable: true,
            dash: None,
            invert: InvertTarget::None,
            part: None,
            pivot: None,
        }],
        cached_rig: OnceLock::new(),
    }
}

#[test]
fn pca_resolves_diagonal_and_horizontal_symmetric_axes() {
    // NW-SE elongated bar centered at (16, 16)
    let nwse =
        rect_cursor([[8.0, 10.0], [10.0, 8.0], [24.0, 22.0], [22.0, 24.0]], None).resolved_rig();
    assert!(
        (nwse.axis.x - nwse.axis.y).abs() < 1e-2,
        "nwse={:?}",
        nwse.axis
    );

    // NE-SW elongated bar centered at (16, 16)
    let nesw =
        rect_cursor([[22.0, 8.0], [24.0, 10.0], [10.0, 24.0], [8.0, 22.0]], None).resolved_rig();
    assert!(
        (nesw.axis.x + nesw.axis.y).abs() < 1e-2,
        "nesw={:?}",
        nesw.axis
    );

    // EW horizontal bar centered at (16, 16)
    let ew =
        rect_cursor([[6.0, 14.0], [26.0, 14.0], [26.0, 18.0], [6.0, 18.0]], None).resolved_rig();
    assert!(
        ew.axis.x.abs() > 0.99 && ew.axis.y.abs() < 1e-2,
        "ew={:?}",
        ew.axis
    );

    // Isotropic square centered at (16, 16) falls back to vertical
    let iso = rect_cursor(
        [[10.0, 10.0], [22.0, 10.0], [22.0, 22.0], [10.0, 22.0]],
        None,
    )
    .resolved_rig();
    assert!(
        iso.axis.x.abs() < 1e-2 && iso.axis.y.abs() > 0.99,
        "iso={:?}",
        iso.axis
    );

    // Explicit axis overrides PCA
    let overridden = rect_cursor(
        [[6.0, 14.0], [26.0, 14.0], [26.0, 18.0], [6.0, 18.0]],
        Some([0.0, 1.0]),
    )
    .resolved_rig();
    assert!(overridden.axis.x.abs() < 1e-4 && overridden.axis.y > 0.99);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn cursor_pack_parses_optional_bitmap_and_frames() {
    let json = r#"{
        "name": "Bitmap Test",
        "cursors": {
            "light": {
                "normal": {
                    "hotspot": [4.0, 2.0],
                    "bitmap": {
                        "png_base64": "iVBORw0KGgo=",
                        "size": [32.0, 32.0],
                        "pixelated": true,
                        "frames": [
                            { "png_base64": "iVBORw0KGgo=", "duration_ms": 50 },
                            { "png_base64": "iVBORw0KGgo=", "duration_ms": 150 }
                        ]
                    }
                }
            },
            "dark": {}
        }
    }"#;
    let pack = CursorPack::from_json_str(json).expect("valid bitmap pack");
    let c = pack
        .cursors
        .light
        .get(&CursorKind::Normal)
        .expect("normal cursor");
    let bmp = c.bitmap.as_ref().expect("bitmap present");
    assert!(bmp.pixelated);
    assert_eq!(bmp.size, Some([32.0, 32.0]));
    assert_eq!(bmp.frames.len(), 2);
    assert_eq!(bmp.frames[0].duration_ms, 50);
    assert_eq!(bmp.frames[1].duration_ms, 150);
}

#[test]
fn extreme_and_non_finite_coords_never_produce_nan_rig() {
    let extreme = rect_cursor(
        [[1e25, 1e25], [-1e25, 1e25], [-1e25, -1e25], [1e25, -1e25]],
        None,
    )
    .resolved_rig();
    assert!(extreme.hotspot.is_finite());
    assert!(extreme.center.is_finite());
    assert!(extreme.axis.is_finite() && extreme.axis.length() > 0.99);

    let mut non_finite = rect_cursor([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], None);
    non_finite.hotspot = [f32::NAN, f32::INFINITY];
    non_finite.center = Some([f32::NEG_INFINITY, f32::NAN]);
    non_finite.axis = Some([f32::NAN, 0.0]);
    let rig = non_finite.resolved_rig();
    assert!(rig.hotspot.is_finite());
    assert!(rig.center.is_finite());
    assert!(rig.axis.is_finite() && rig.axis.length() > 0.99);
}

#[test]
#[allow(clippy::expect_used)]
fn pack_shape_parses_and_omits_default_invert_target() {
    let raw = r#"{
        "name": "Invert Test",
        "cursors": {
            "light": {
                "crosshair": {
                    "hotspot": [16.0, 16.0],
                    "shapes": [
                        { "cmds": [], "invert": "fill" },
                        { "cmds": [], "invert": "stroke" },
                        { "cmds": [], "invert": "both" },
                        { "cmds": [] }
                    ]
                }
            }
        }
    }"#;
    let pack = CursorPack::from_json_str(raw).expect("valid pack");
    let cur = pack
        .lookup(ThemeVariant::Light, CursorKind::Crosshair)
        .expect("crosshair present");
    assert_eq!(cur.shapes[0].invert, InvertTarget::Fill);
    assert_eq!(cur.shapes[1].invert, InvertTarget::Stroke);
    assert_eq!(cur.shapes[2].invert, InvertTarget::Both);
    assert_eq!(cur.shapes[3].invert, InvertTarget::None);

    let serialized = serde_json::to_string(&cur.shapes[3]).expect("serialize shape");
    assert!(
        !serialized.contains("invert"),
        "default none should be omitted: {serialized}"
    );
    let serialized_stroke = serde_json::to_string(&cur.shapes[1]).expect("serialize stroke shape");
    assert!(serialized_stroke.contains(r#""invert":"stroke""#));
}

#[test]
#[allow(clippy::expect_used)]
fn pack_capabilities_derive_seed_and_path_invert() {
    let fixed_raw = r#"{
        "name": "Fixed Static",
        "palette": { "supports_seed": false },
        "cursors": {
            "light": {
                "normal": { "hotspot": [0.0, 0.0], "shapes": [{ "cmds": [] }] }
            }
        }
    }"#;
    let fixed = CursorPack::from_json_str(fixed_raw).expect("valid pack");
    assert_eq!(
        fixed.capabilities(),
        PackCapabilities {
            supports_seed: false,
            supports_path_invert: false,
        }
    );

    let invert_raw = r#"{
        "name": "Adaptive Invert",
        "palette": { "supports_seed": true },
        "cursors": {
            "dark": {
                "text": { "hotspot": [8.0, 8.0], "shapes": [{ "cmds": [], "invert": "fill" }] }
            }
        }
    }"#;
    let invert = CursorPack::from_json_str(invert_raw).expect("valid pack");
    assert_eq!(
        invert.capabilities(),
        PackCapabilities {
            supports_seed: true,
            supports_path_invert: true,
        }
    );
}

#[test]
fn layered_rig_rejects_bad_parents_and_keeps_unbound_shapes_still() -> Result<(), String> {
    let mut pack = CursorPack::from_json_str(include_str!(
        "../../../../assets/packs/filide-cursor.ffcpack"
    ))
    .map_err(|e| e.to_string())?;
    pack.validate()?;
    let help = pack.cursors.light.get(&CursorKind::Help).ok_or("help")?;
    let anchors = &help.rig_anchors;
    let hotspot = Vec2::from_array(help.hotspot);
    let point = Vec2::from_array(anchors[1].position);
    let mut reference = None;
    for rate in [60, 144, 240] {
        let mut rig = crate::SecondaryRig::default();
        let mut pose = crate::RigOffsets::default();
        for _ in 0..rate / 6 {
            pose = rig.step(anchors, Vec2::X * 900.0, 1.0 / rate as f32);
        }
        assert_eq!(pose.offset(anchors, 2, hotspot, hotspot), Vec2::ZERO);
        assert_eq!(pose.offset(anchors, 0, point, hotspot), Vec2::ZERO);
        let child = pose.offset(anchors, 2, point, hotspot);
        assert!(child.x < -anchors[0].max_offset);
        assert!(child.distance(*reference.get_or_insert(child)) < 1e-5);
        assert_eq!(
            rig.step(anchors, Vec2::ZERO, 3.0),
            crate::RigOffsets::default()
        );
    }
    pack.cursors
        .light
        .get_mut(&CursorKind::Help)
        .ok_or("help")?
        .rig_anchors[0]
        .parent = Some(1);
    assert!(pack.validate().is_err());
    let anchor = &mut pack
        .cursors
        .light
        .get_mut(&CursorKind::Help)
        .ok_or("help")?
        .rig_anchors[0];
    anchor.parent = None;
    anchor.shapes = vec![99];
    assert!(pack.validate().is_err());
    Ok(())
}
