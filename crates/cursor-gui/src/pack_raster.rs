//! Interactive coverage raster/fence diagram for layered cursor packs.

use cursor_core::{CursorKind, ThemeVariant};
use cursor_render::PackCoverageSnapshot;
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Stroke};

use crate::md3_theme::{semibold_family, Md3Tokens};

/// Priority-change action triggered from the expanded pack raster controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackRasterAction {
    /// Move external pack (by `extra_index` in `extra_packs`) toward topmost priority.
    MoveUp(usize),
    /// Move external pack (by `extra_index` in `extra_packs`) toward base fallback.
    MoveDown(usize),
    /// Disable external pack (by `extra_index` in `extra_packs`).
    Disable(usize),
}

pub(crate) fn layer_color(layer_idx: usize, is_builtin: bool, theme: ThemeVariant) -> Color32 {
    if is_builtin {
        return match theme {
            ThemeVariant::Light => Color32::from_rgb(205, 82, 74),
            ThemeVariant::Dark => Color32::from_rgb(238, 122, 116),
        };
    }
    match (layer_idx % 5, theme) {
        (0, ThemeVariant::Light) => Color32::from_rgb(202, 134, 24),
        (0, ThemeVariant::Dark) => Color32::from_rgb(238, 184, 68),
        (1, ThemeVariant::Light) => Color32::from_rgb(36, 122, 178),
        (1, ThemeVariant::Dark) => Color32::from_rgb(92, 178, 232),
        (2, ThemeVariant::Light) => Color32::from_rgb(34, 138, 108),
        (2, ThemeVariant::Dark) => Color32::from_rgb(82, 194, 158),
        (3, ThemeVariant::Light) => Color32::from_rgb(118, 92, 192),
        (3, ThemeVariant::Dark) => Color32::from_rgb(168, 146, 232),
        (_, ThemeVariant::Light) => Color32::from_rgb(186, 84, 134),
        (_, ThemeVariant::Dark) => Color32::from_rgb(226, 132, 178),
    }
}

fn warning_color(theme: ThemeVariant) -> Color32 {
    match theme {
        ThemeVariant::Light => Color32::from_rgb(180, 83, 9),
        ThemeVariant::Dark => Color32::from_rgb(251, 191, 36),
    }
}

/// Groups contiguous `true` column indices into `(start, end)` inclusive runs,
/// splitting cleanly at the boundary between `原生 17` (`0..=16`) and `拓展 13` (`17..=29`).
pub(crate) fn contiguous_runs(flags: &[bool; 30]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, &flag) in flags.iter().enumerate() {
        if idx == 17 {
            if let Some(s) = start.take() {
                runs.push((s, 16));
            }
        }
        if flag {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            runs.push((s, idx - 1));
        }
    }
    if let Some(s) = start {
        runs.push((s, 29));
    }
    runs
}

/// Returns the column index nearest to `pointer_x` if within half a step of a rail.
pub(crate) fn hovered_column(pointer_x: f32, col_xs: &[f32; 30]) -> Option<usize> {
    let step = (col_xs[1] - col_xs[0]).abs().max(1.0);
    let max_dist = step * 0.52;
    let mut best: Option<(usize, f32)> = None;
    for (idx, &x) in col_xs.iter().enumerate() {
        let dist = (pointer_x - x).abs();
        if dist <= max_dist && best.map_or(true, |(_, bd)| dist < bd) {
            best = Some((idx, dist));
        }
    }
    best.map(|(idx, _)| idx)
}

fn is_isolated_in_group(flags: &[bool; 30], col: usize) -> bool {
    if !flags[col] {
        return false;
    }
    let has_left = col > 0 && col != 17 && flags[col - 1];
    let has_right = col < 29 && col != 16 && flags[col + 1];
    !has_left && !has_right
}

fn truncate_with_ellipsis(ui: &egui::Ui, text: &str, font: &FontId, max_w: f32) -> String {
    let measure = |s: &str| {
        ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE))
            .size()
            .x
    };
    if measure(text) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut len = chars.len();
    while len > 0 {
        len -= 1;
        let mut candidate: String = chars[..len].iter().collect();
        candidate.push('…');
        if measure(&candidate) <= max_w {
            return candidate;
        }
    }
    "…".to_owned()
}

fn draw_dashed_vline(painter: &egui::Painter, x: f32, y_top: f32, y_bottom: f32, stroke: Stroke) {
    let mut y = y_top;
    while y < y_bottom {
        let seg_end = (y + 3.0).min(y_bottom);
        painter.line_segment([Pos2::new(x, y), Pos2::new(x, seg_end)], stroke);
        y += 6.0;
    }
}

pub(crate) fn show_pack_coverage_raster(
    ui: &mut egui::Ui,
    snapshot: &PackCoverageSnapshot,
    expanded: &mut bool,
    theme: ThemeVariant,
    tokens: Md3Tokens,
) -> Option<PackRasterAction> {
    show_pack_coverage_raster_inner(ui, snapshot, expanded, theme, tokens, None)
}

pub(crate) fn show_pack_coverage_raster_inner(
    ui: &mut egui::Ui,
    snapshot: &PackCoverageSnapshot,
    expanded: &mut bool,
    theme: ThemeVariant,
    tokens: Md3Tokens,
    forced_hover: Option<usize>,
) -> Option<PackRasterAction> {
    let mut action = None;
    let warn_fg = warning_color(theme);
    let has_occluded_external = snapshot
        .layers
        .iter()
        .any(|l| !l.is_builtin && l.win_count == 0);
    let external_count = snapshot.layers.iter().filter(|l| !l.is_builtin).count();

    egui::Frame::NONE
        .fill(tokens.surface_container)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            // Header row: title + compact legend counts + expand/collapse toggle.
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t_cur("widgets.raster.title"))
                        .size(12.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                for (r, layer) in snapshot.layers.iter().enumerate() {
                    let color = layer_color(r, layer.is_builtin, theme);
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 12.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.6, color);
                    let tag_color = if !layer.is_builtin && layer.win_count == 0 {
                        warn_fg
                    } else {
                        tokens.on_surface_variant
                    };
                    ui.label(
                        egui::RichText::new(format!("{}", layer.win_count))
                            .size(11.0)
                            .monospace()
                            .color(tag_color),
                    );
                }
                if has_occluded_external {
                    ui.label(
                        egui::RichText::new(crate::i18n::t_cur(
                            "widgets.raster.some_fully_overridden",
                        ))
                        .size(11.0)
                        .color(warn_fg),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if *expanded {
                        crate::i18n::t_cur("widgets.raster.collapse")
                    } else {
                        crate::i18n::t_cur("widgets.raster.expand")
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(11.5)
                            .color(tokens.on_surface),
                    )
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(12))
                    .min_size(egui::vec2(0.0, 22.0));
                    if ui.add(btn).clicked() {
                        *expanded = !*expanded;
                    }
                });
            });

            ui.add_space(2.0);

            // Unified 30-column raster canvas.
            let canvas_w = ui.available_width().max(260.0);
            let left_w = (canvas_w * 0.28).clamp(118.0, 178.0);
            let group_gap = 8.0_f32;
            let right_pad = 10.0_f32;
            let grid_start = left_w + 10.0;
            let grid_span = (canvas_w - grid_start - right_pad - group_gap).max(120.0);
            let col_step = grid_span / 29.0;

            let top_band_h = 38.0_f32;
            let row_h = 21.0_f32;
            let first_row_offset = top_band_h + 12.0;
            let total_h = if *expanded {
                top_band_h + snapshot.layers.len() as f32 * row_h + 4.0
            } else {
                top_band_h
            };

            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(canvas_w, total_h), egui::Sense::hover());
            let mut col_xs = [0.0_f32; 30];
            for (c, slot) in col_xs.iter_mut().enumerate() {
                let extra_gap = if c >= 17 { group_gap } else { 0.0 };
                *slot = rect.left() + grid_start + c as f32 * col_step + extra_gap;
            }
            let hovered_col = forced_hover.or_else(|| {
                response
                    .hover_pos()
                    .and_then(|pos| hovered_column(pos.x, &col_xs))
            });

            let painter = ui.painter();
            let top = rect.top();
            let sep_x = (col_xs[16] + col_xs[17]) * 0.5;
            let g1_x = (col_xs[0] + col_xs[16]) * 0.5;
            let g2_x = (col_xs[17] + col_xs[29]) * 0.5;
            let small_font = FontId::proportional(10.0);
            let label_font = FontId::new(11.5, semibold_family());
            let row_font = FontId::proportional(11.0);

            // Group captions (原生 17 / 拓展 13).
            painter.text(
                Pos2::new(g1_x, top + 6.0),
                Align2::CENTER_CENTER,
                crate::i18n::t_cur("widgets.raster.native_17"),
                small_font.clone(),
                tokens.on_surface_variant,
            );
            painter.text(
                Pos2::new(g2_x, top + 6.0),
                Align2::CENTER_CENTER,
                crate::i18n::t_cur("widgets.raster.extended_13"),
                small_font,
                tokens.on_surface_variant,
            );

            // Left label for the always-visible summary dot row.
            let dot_y = top + 24.0;
            painter.text(
                Pos2::new(rect.left() + 2.0, dot_y),
                Align2::LEFT_CENTER,
                crate::i18n::t_cur("widgets.raster.active_30"),
                label_font,
                tokens.on_surface,
            );

            // Dashed vertical divider between standard and extended roles.
            draw_dashed_vline(
                painter,
                sep_x,
                top + 14.0,
                if *expanded {
                    rect.bottom() - 3.0
                } else {
                    top + top_band_h - 3.0
                },
                Stroke::new(1.0_f32, tokens.outline_variant),
            );

            if *expanded {
                // Horizontal divider below the summary dots.
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + 2.0, top + top_band_h - 2.0),
                        Pos2::new(rect.right() - 2.0, top + top_band_h - 2.0),
                    ],
                    Stroke::new(1.0_f32, tokens.outline_variant),
                );

                // 30 vertical fence rails aligned directly under the summary dots.
                let rail_top = top + 31.0;
                let rail_bottom = rect.bottom() - 3.0;
                for (c, &x) in col_xs.iter().enumerate() {
                    let is_hov = hovered_col == Some(c);
                    let rail_stroke = if is_hov {
                        Stroke::new(1.8_f32, tokens.on_surface.gamma_multiply(0.55))
                    } else {
                        Stroke::new(1.0_f32, tokens.outline_variant.gamma_multiply(0.85))
                    };
                    painter.line_segment(
                        [Pos2::new(x, rail_top), Pos2::new(x, rail_bottom)],
                        rail_stroke,
                    );
                }

                // Vertical top-down lookup ray from hovered dot to its winning layer.
                if let Some(c) = hovered_col {
                    if let Some(win_r) = snapshot.winner_layer[c] {
                        let win_layer = &snapshot.layers[win_r];
                        let win_color = layer_color(win_r, win_layer.is_builtin, theme);
                        let win_y = top + first_row_offset + win_r as f32 * row_h;
                        painter.line_segment(
                            [
                                Pos2::new(col_xs[c], dot_y + 3.8),
                                Pos2::new(col_xs[c], win_y),
                            ],
                            Stroke::new(2.0_f32, win_color),
                        );
                    }
                }

                // Priority-ordered pack tracks (top priority down to built-in base).
                let label_max_w = (left_w - 10.0).max(40.0);
                let label_clip = Rect::from_min_max(
                    Pos2::new(rect.left(), top + top_band_h),
                    Pos2::new(rect.left() + left_w - 6.0, rect.bottom()),
                );
                let truncated_labels: Vec<String> = snapshot
                    .layers
                    .iter()
                    .enumerate()
                    .map(|(r, layer)| {
                        let prefix = if layer.is_builtin {
                            crate::i18n::t_cur("widgets.raster.base_pack").to_owned()
                        } else {
                            format!("#{}", r + 1)
                        };
                        let raw = format!("{prefix} {}", layer.name);
                        truncate_with_ellipsis(ui, &raw, &row_font, label_max_w)
                    })
                    .collect();
                let label_painter = ui.painter().with_clip_rect(label_clip);
                for (r, layer) in snapshot.layers.iter().enumerate() {
                    let y = top + first_row_offset + r as f32 * row_h;
                    let color = layer_color(r, layer.is_builtin, theme);
                    let dimmed = layer.win_count == 0;
                    let text_color = if dimmed {
                        tokens.on_surface_variant.gamma_multiply(0.8)
                    } else {
                        tokens.on_surface
                    };
                    label_painter.text(
                        Pos2::new(rect.left() + 2.0, y),
                        Align2::LEFT_CENTER,
                        &truncated_labels[r],
                        row_font.clone(),
                        text_color,
                    );

                    // Muted connecting line for contiguous covered runs spanning >= 2 columns.
                    // Single-column points intentionally skip horizontal stub lines.
                    let painter = ui.painter();
                    let muted_color = color.gamma_multiply(0.28);
                    for (start, end) in contiguous_runs(&layer.defines) {
                        if start < end {
                            painter.line_segment(
                                [Pos2::new(col_xs[start], y), Pos2::new(col_xs[end], y)],
                                Stroke::new(2.8_f32, muted_color),
                            );
                        }
                    }

                    // Vivid connecting line for contiguous winning runs spanning >= 2 columns.
                    // Single-column winning points render solely as a crisp circle.
                    for (start, end) in contiguous_runs(&layer.wins) {
                        if start < end {
                            painter.line_segment(
                                [Pos2::new(col_xs[start], y), Pos2::new(col_xs[end], y)],
                                Stroke::new(3.8_f32, color),
                            );
                        }
                    }

                    // Intersection dots: solid circle when winning, hollow ring when shadowed.
                    for (c, &x) in col_xs.iter().enumerate() {
                        if !layer.defines[c] {
                            continue;
                        }
                        let is_hov = hovered_col == Some(c);
                        if layer.wins[c] {
                            let radius = if is_hov {
                                4.5
                            } else if is_isolated_in_group(&layer.wins, c) {
                                3.4
                            } else {
                                2.8
                            };
                            painter.circle_filled(Pos2::new(x, y), radius, color);
                            if is_hov {
                                painter.circle_stroke(
                                    Pos2::new(x, y),
                                    radius,
                                    Stroke::new(1.4_f32, tokens.surface_container),
                                );
                            }
                        } else {
                            let radius = if is_hov { 3.4 } else { 2.4 };
                            let ring_alpha = if is_hov { 0.9 } else { 0.55 };
                            painter.circle_filled(
                                Pos2::new(x, y),
                                radius,
                                tokens.surface_container,
                            );
                            painter.circle_stroke(
                                Pos2::new(x, y),
                                radius,
                                Stroke::new(1.5_f32, color.gamma_multiply(ring_alpha)),
                            );
                        }
                    }
                }
            }

            // Always-visible top row: 30 takeover dots colored by winning pack.
            let painter = ui.painter();
            for (c, &x) in col_xs.iter().enumerate() {
                let is_hov = hovered_col == Some(c);
                let dot_color = snapshot.winner_layer[c]
                    .map(|r| layer_color(r, snapshot.layers[r].is_builtin, theme))
                    .unwrap_or(tokens.outline_variant);
                if is_hov {
                    painter.circle_filled(Pos2::new(x, dot_y), 7.8, dot_color.gamma_multiply(0.22));
                }
                painter.circle_filled(
                    Pos2::new(x, dot_y),
                    if is_hov { 5.0 } else { 3.8 },
                    dot_color,
                );
            }

            // Live inspector strip below the canvas.
            ui.add_space(4.0);
            let inspector_inner_w = (canvas_w - 18.0).max(120.0);
            egui::Frame::NONE
                .fill(tokens.surface_container_low)
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(inspector_inner_w);
                    ui.set_max_width(inspector_inner_w);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if let Some(c) = hovered_col {
                            let kind = CursorKind::ALL_KNOWN[c];
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} ({})",
                                    kind.display_name_cur(),
                                    kind.id()
                                ))
                                .size(11.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                            );
                            let group_text = if kind.is_extended() {
                                crate::i18n::t_cur("widgets.raster.group_extended")
                            } else {
                                crate::i18n::t_cur("widgets.raster.group_native")
                            };
                            ui.label(
                                egui::RichText::new(format!("[{group_text}]"))
                                    .size(10.5)
                                    .color(tokens.on_surface_variant),
                            );
                            ui.label(
                                egui::RichText::new("：")
                                    .size(11.0)
                                    .color(tokens.on_surface_variant),
                            );
                            for (r, layer) in snapshot.layers.iter().enumerate() {
                                if r > 0 {
                                    ui.label(
                                        egui::RichText::new("→")
                                            .size(10.5)
                                            .color(tokens.on_surface_variant),
                                    );
                                }
                                let color = layer_color(r, layer.is_builtin, theme);
                                let (dot_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 12.0),
                                    egui::Sense::hover(),
                                );
                                if layer.defines[c] {
                                    ui.painter().circle_filled(dot_rect.center(), 3.2, color);
                                } else {
                                    ui.painter().circle_stroke(
                                        dot_rect.center(),
                                        3.0,
                                        Stroke::new(1.0_f32, tokens.outline_variant),
                                    );
                                }
                                let status = if !layer.defines[c] {
                                    crate::i18n::t_cur("widgets.raster.state_missing")
                                } else if layer.wins[c] {
                                    crate::i18n::t_cur("widgets.raster.state_active")
                                } else {
                                    crate::i18n::t_cur("widgets.raster.state_overridden")
                                };
                                ui.label(
                                    egui::RichText::new(format!("{}（{status}）", layer.name))
                                        .size(11.0)
                                        .color(if layer.wins[c] {
                                            tokens.on_surface
                                        } else {
                                            tokens.on_surface_variant
                                        }),
                                );
                            }
                        } else {
                            let hint = if *expanded {
                                crate::i18n::t_cur("widgets.raster.hint_expanded")
                            } else {
                                crate::i18n::t_cur("widgets.raster.hint_collapsed")
                            };
                            ui.label(
                                egui::RichText::new(hint)
                                    .size(11.0)
                                    .color(tokens.on_surface_variant),
                            );
                        }
                    });
                });

            // Reorder & disable pills when expanded and external packs are enabled.
            if *expanded && external_count > 0 {
                ui.add_space(6.0);
                let pill_gap_x = 6.0_f32;
                let pill_gap_y = 4.0_f32;
                let max_row_w = canvas_w;
                let title_font = FontId::new(11.0, semibold_family());
                let stat_font = FontId::monospace(10.5);
                let btn_font = FontId::proportional(10.5);

                let measure = |ui: &egui::Ui, text: &str, font: &FontId| -> f32 {
                    ui.fonts(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE))
                        .size()
                        .x
                };

                // Pre-pack pills into rows explicitly so nested Frames never clip horizontally.
                let mut rows: Vec<Vec<usize>> = Vec::new();
                let mut cur_row: Vec<usize> = Vec::new();
                let mut cur_w = 0.0_f32;
                for (r, layer) in snapshot.layers.iter().enumerate() {
                    let occluded = !layer.is_builtin && layer.win_count == 0;
                    let title = if layer.is_builtin {
                        crate::i18n::t_cur_fmt(
                            "widgets.raster.base_pack_named",
                            &[("name", &layer.name)],
                        )
                    } else {
                        format!("#{} {}", r + 1, layer.name)
                    };
                    let stat = if occluded {
                        crate::i18n::t_cur("widgets.raster.fully_overridden_badge").to_owned()
                    } else {
                        format!("{}/30", layer.win_count)
                    };
                    // padding(16) + border(2) + dot(8) + gap(5) + title + gap(5) + stat + buttons
                    let btns_w = if layer.extra_index.is_some() {
                        6.0 + 18.0
                            + 2.0
                            + 18.0
                            + 2.0
                            + measure(ui, crate::i18n::t_cur("marketplace.disable"), &btn_font)
                            + 8.0
                    } else {
                        0.0
                    };
                    let est_w = 18.0
                        + 8.0
                        + 5.0
                        + measure(ui, &title, &title_font)
                        + 5.0
                        + measure(ui, &stat, &stat_font)
                        + btns_w;
                    let needed = if cur_row.is_empty() {
                        est_w
                    } else {
                        cur_w + pill_gap_x + est_w
                    };
                    if !cur_row.is_empty() && needed > max_row_w {
                        rows.push(cur_row);
                        cur_row = vec![r];
                        cur_w = est_w;
                    } else {
                        cur_row.push(r);
                        cur_w = needed;
                    }
                }
                if !cur_row.is_empty() {
                    rows.push(cur_row);
                }

                for (row_idx, row_layers) in rows.into_iter().enumerate() {
                    if row_idx > 0 {
                        ui.add_space(pill_gap_y);
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = pill_gap_x;
                        for r in row_layers {
                            let layer = &snapshot.layers[r];
                            let color = layer_color(r, layer.is_builtin, theme);
                            let occluded = !layer.is_builtin && layer.win_count == 0;
                            let border_color = if occluded {
                                warn_fg
                            } else {
                                tokens.outline_variant
                            };
                            egui::Frame::NONE
                                .fill(tokens.surface_container_low)
                                .stroke(Stroke::new(1.0_f32, border_color))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let sp = ui.spacing_mut();
                                        sp.item_spacing.x = 4.0;
                                        sp.button_padding = egui::vec2(3.0, 1.0);
                                        sp.interact_size = egui::vec2(16.0, 18.0);
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            egui::vec2(8.0, 12.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(dot_rect.center(), 3.6, color);
                                        let title = if layer.is_builtin {
                                            crate::i18n::t_cur_fmt(
                                                "widgets.raster.base_pack_named",
                                                &[("name", &layer.name)],
                                            )
                                        } else {
                                            format!("#{} {}", r + 1, layer.name)
                                        };
                                        ui.label(
                                            egui::RichText::new(title)
                                                .size(11.0)
                                                .family(semibold_family())
                                                .color(tokens.on_surface),
                                        );
                                        let stat = if occluded {
                                            crate::i18n::t_cur(
                                                "widgets.raster.fully_overridden_badge",
                                            )
                                            .to_owned()
                                        } else {
                                            format!("{}/30", layer.win_count)
                                        };
                                        ui.label(
                                            egui::RichText::new(stat).size(10.5).monospace().color(
                                                if occluded {
                                                    warn_fg
                                                } else {
                                                    tokens.on_surface_variant
                                                },
                                            ),
                                        );
                                        if let Some(extra_idx) = layer.extra_index {
                                            ui.add_space(2.0);
                                            ui.spacing_mut().item_spacing.x = 2.0;
                                            let mini =
                                                |ui: &mut egui::Ui, text: &str, enabled: bool| {
                                                    ui.add_enabled(
                                                        enabled,
                                                        egui::Button::new(
                                                            egui::RichText::new(text).size(10.5),
                                                        )
                                                        .fill(Color32::TRANSPARENT)
                                                        .stroke(Stroke::NONE)
                                                        .min_size(egui::vec2(16.0, 18.0)),
                                                    )
                                                };
                                            if mini(ui, "↑", r > 0)
                                                .on_hover_text(crate::i18n::t_cur(
                                                    "widgets.raster.move_up_hover",
                                                ))
                                                .clicked()
                                            {
                                                action = Some(PackRasterAction::MoveUp(extra_idx));
                                            }
                                            if mini(ui, "↓", r + 1 < external_count)
                                                .on_hover_text(crate::i18n::t_cur(
                                                    "widgets.raster.move_down_hover",
                                                ))
                                                .clicked()
                                            {
                                                action =
                                                    Some(PackRasterAction::MoveDown(extra_idx));
                                            }
                                            if mini(
                                                ui,
                                                crate::i18n::t_cur("marketplace.disable"),
                                                true,
                                            )
                                            .on_hover_text(crate::i18n::t_cur(
                                                "widgets.raster.disable_pack_hover",
                                            ))
                                            .clicked()
                                            {
                                                action = Some(PackRasterAction::Disable(extra_idx));
                                            }
                                        }
                                    });
                                });
                        }
                    });
                }
            }
        });

    action
}

#[cfg(test)]
#[path = "tests/pack_raster.rs"]
mod tests;
