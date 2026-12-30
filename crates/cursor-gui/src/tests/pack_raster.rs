use super::*;
use cursor_render::PackLayerCoverage;

fn make_snapshot_from_sets(
    specs: &[(&str, bool, Option<usize>, &[usize])],
) -> PackCoverageSnapshot {
    let mut layers: Vec<PackLayerCoverage> = specs
        .iter()
        .map(|&(name, is_builtin, extra_index, cols)| {
            let mut defines = [false; 30];
            for &c in cols {
                if c < 30 {
                    defines[c] = true;
                }
            }
            PackLayerCoverage {
                name: name.to_owned(),
                version: "1.0.0".to_owned(),
                is_builtin,
                extra_index,
                defines,
                wins: [false; 30],
                win_count: 0,
            }
        })
        .collect();

    let mut winner_layer = [None; 30];
    for (col, slot) in winner_layer.iter_mut().enumerate() {
        for (r, layer) in layers.iter_mut().enumerate() {
            if layer.defines[col] {
                layer.wins[col] = true;
                layer.win_count += 1;
                *slot = Some(r);
                break;
            }
        }
    }
    PackCoverageSnapshot {
        layers,
        winner_layer,
    }
}

#[test]
fn contiguous_runs_splits_at_standard_extended_boundary_and_preserves_singletons() {
    let mut flags = [false; 30];
    flags[0] = true;
    flags[1] = true;
    flags[4] = true; // isolated single point
    flags[15] = true;
    flags[16] = true;
    flags[17] = true;
    flags[18] = true;
    flags[29] = true; // isolated single point

    assert_eq!(
        contiguous_runs(&flags),
        vec![(0, 1), (4, 4), (15, 16), (17, 18), (29, 29)]
    );
    assert!(is_isolated_in_group(&flags, 4));
    assert!(is_isolated_in_group(&flags, 29));
    assert!(!is_isolated_in_group(&flags, 16));
    assert!(!is_isolated_in_group(&flags, 17));
}

#[test]
fn hovered_column_selects_nearest_rail_within_half_step() {
    let mut xs = [0.0_f32; 30];
    for (i, slot) in xs.iter_mut().enumerate() {
        *slot = 100.0 + i as f32 * 10.0 + if i >= 17 { 8.0 } else { 0.0 };
    }
    assert_eq!(hovered_column(100.0, &xs), Some(0));
    assert_eq!(hovered_column(104.9, &xs), Some(0));
    assert_eq!(hovered_column(105.1, &xs), Some(1));
    assert_eq!(hovered_column(90.0, &xs), None);
    assert_eq!(hovered_column(500.0, &xs), None);
}

#[test]
fn raster_widget_renders_all_scenarios_themes_and_sizes_without_panic() {
    let all_30: Vec<usize> = (0..30).collect();
    let std_17: Vec<usize> = (0..17).collect();
    let mixed = make_snapshot_from_sets(&[
        (
            "精简主题包",
            false,
            Some(1),
            &[0, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 17, 18],
        ),
        (
            "拓展补丁包",
            false,
            Some(0),
            &[0, 3, 4, 14, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28],
        ),
        ("Filide Cursor", true, None, &all_30),
    ]);
    let occluded = make_snapshot_from_sets(&[
        ("奶蛙 · 放空中", false, Some(1), &all_30),
        ("大肥鱼 · DeepSeek 娘", false, Some(0), &all_30),
        ("Filide Cursor", true, None, &all_30),
    ]);
    let native17 = make_snapshot_from_sets(&[
        ("Filide Bitmap", false, Some(0), &std_17),
        ("Filide Cursor", true, None, &all_30),
    ]);

    let ctx = egui::Context::default();
    crate::md3_theme::install_filide_font(&ctx);

    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let tokens = Md3Tokens::for_theme(theme, [5, 150, 105]);
        for snap in [&mixed, &occluded, &native17] {
            for expanded in [false, true] {
                for (w, h) in [(760.0, 560.0), (1280.0, 860.0)] {
                    let mut exp = expanded;
                    let raw = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(w, h))),
                        ..Default::default()
                    };
                    let _ = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let _ = show_pack_coverage_raster_inner(
                                ui,
                                snap,
                                &mut exp,
                                theme,
                                tokens,
                                Some(4),
                            );
                        });
                    });
                }
            }
        }
    }
}
