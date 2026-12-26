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
