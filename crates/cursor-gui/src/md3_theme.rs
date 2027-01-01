use cursor_core::{MotionCurve, ThemeVariant};
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, Visuals};

/// Material Design 3 (Material You) tonal tokens tailored to Filide Cursor's
/// selected seed color.
#[derive(Debug, Clone, Copy)]
pub struct Md3Tokens {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub surface: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline_variant: Color32,
    pub error: Color32,
}

/// Fixed dimensions for the frameless settings shell.
pub(crate) struct LayoutTokens;

impl LayoutTokens {
    pub(crate) const WINDOW_CORNER_RADIUS: u8 = 14;
    pub(crate) const CONTENT_NW_RADIUS: u8 = 18;
    pub(crate) const TITLEBAR_HEIGHT: f32 = 40.0;
    pub(crate) const NAV_RAIL_WIDTH: f32 = 176.0;
}

/// Semantic pack badge colors matching `assets/ffcpack-file-icon.ico` (emerald),
/// `assets/ffmpack-file-icon.ico` (sky blue), and `assets/ffapack-file-icon.ico` (violet).
/// Independent of the user's seed color.
#[derive(Debug, Clone, Copy)]
pub struct PackBadgeColors {
    pub bg: Color32,
    pub fg: Color32,
    pub border: Color32,
    pub bg_active: Color32,
    pub fg_active: Color32,
}

impl PackBadgeColors {
    pub fn cursor(theme: ThemeVariant) -> Self {
        match theme {
            ThemeVariant::Light => Self {
                bg: Color32::from_rgb(209, 250, 229),      // emerald-100
                fg: Color32::from_rgb(15, 46, 38),         // deep pine ink
                border: Color32::from_rgb(110, 231, 183),  // emerald-300
                bg_active: Color32::from_rgb(5, 150, 105), // emerald-600
                fg_active: Color32::WHITE,
            },
            ThemeVariant::Dark => Self {
                bg: Color32::from_rgb(6, 78, 59),           // emerald-900
                fg: Color32::from_rgb(167, 243, 208),       // emerald-200
                border: Color32::from_rgb(4, 120, 87),      // emerald-700
                bg_active: Color32::from_rgb(16, 185, 129), // emerald-500
                fg_active: Color32::from_rgb(6, 44, 34),
            },
        }
    }

    pub fn motion(theme: ThemeVariant) -> Self {
        match theme {
            ThemeVariant::Light => Self {
                bg: Color32::from_rgb(224, 242, 254),      // sky-100
                fg: Color32::from_rgb(12, 45, 72),         // deep slate-blue ink
                border: Color32::from_rgb(125, 211, 252),  // sky-300
                bg_active: Color32::from_rgb(2, 132, 199), // sky-600
                fg_active: Color32::WHITE,
            },
            ThemeVariant::Dark => Self {
                bg: Color32::from_rgb(12, 74, 110),         // sky-900
                fg: Color32::from_rgb(186, 230, 253),       // sky-200
                border: Color32::from_rgb(3, 105, 161),     // sky-700
                bg_active: Color32::from_rgb(56, 189, 248), // sky-400
                fg_active: Color32::from_rgb(8, 47, 73),
            },
        }
    }

    pub fn attachment(theme: ThemeVariant) -> Self {
        match theme {
            ThemeVariant::Light => Self {
                bg: Color32::from_rgb(237, 233, 254),       // violet-100
                fg: Color32::from_rgb(46, 16, 101),         // deep plum ink
                border: Color32::from_rgb(196, 181, 253),   // violet-300
                bg_active: Color32::from_rgb(124, 58, 237), // violet-600
                fg_active: Color32::WHITE,
            },
            ThemeVariant::Dark => Self {
                bg: Color32::from_rgb(76, 29, 149),          // violet-900
                fg: Color32::from_rgb(221, 214, 254),        // violet-200
                border: Color32::from_rgb(109, 40, 217),     // violet-700
                bg_active: Color32::from_rgb(167, 139, 250), // violet-400
                fg_active: Color32::from_rgb(46, 16, 101),
            },
        }
    }
}

impl Md3Tokens {
    pub fn for_theme(theme: ThemeVariant, seed_color: [u8; 3]) -> Self {
        let c = cursor_render::color_palette::resolve_md3_ui_colors(seed_color, theme);
        let to_c32 = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);

        Self {
            primary: to_c32(c.primary),
            on_primary: to_c32(c.on_primary),
            primary_container: to_c32(c.primary_container),
            on_primary_container: to_c32(c.on_primary_container),
            surface: to_c32(c.surface),
            surface_container_low: to_c32(c.surface_container_low),
            surface_container: to_c32(c.surface_container),
            surface_container_high: to_c32(c.surface_container_high),
            on_surface: to_c32(c.on_surface),
            on_surface_variant: to_c32(c.on_surface_variant),
            outline_variant: to_c32(c.outline_variant),
            error: match theme {
                ThemeVariant::Light => Color32::from_rgb(179, 38, 30),
                ThemeVariant::Dark => Color32::from_rgb(242, 184, 181),
            },
        }
    }
}

/// Applies MD3 corner radii, spacing, and consistent foreground/background colors
/// for both light and dark modes without globally forcing `override_text_color`.
pub fn apply_md3_theme(ctx: &egui::Context, theme: ThemeVariant, seed_color: [u8; 3]) -> Md3Tokens {
    let t = Md3Tokens::for_theme(theme, seed_color);
    let mut visuals = match theme {
        ThemeVariant::Light => Visuals::light(),
        ThemeVariant::Dark => Visuals::dark(),
    };

    visuals.panel_fill = t.surface;
    visuals.window_fill = t.surface_container_low;
    visuals.window_stroke = Stroke::new(1.0_f32, t.outline_variant);
    visuals.extreme_bg_color = t.surface_container;
    visuals.faint_bg_color = t.surface_container;
    visuals.code_bg_color = t.surface_container;
    visuals.hyperlink_color = t.primary;
    visuals.override_text_color = None;
    visuals.selection.bg_fill = t.primary_container;
    visuals.selection.stroke = Stroke::new(1.0_f32, t.primary);

    visuals.widgets.noninteractive.bg_fill = t.surface_container_low;
    visuals.widgets.noninteractive.weak_bg_fill = t.surface_container_low;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.outline_variant);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.on_surface);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(14);

    visuals.widgets.inactive.bg_fill = t.surface_container;
    visuals.widgets.inactive.weak_bg_fill = t.surface_container;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.outline_variant);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.on_surface);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(18);

    visuals.widgets.hovered.bg_fill = t.surface_container_high;
    visuals.widgets.hovered.weak_bg_fill = t.surface_container_high;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.primary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.on_surface);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(18);

    visuals.widgets.active.bg_fill = t.primary;
    visuals.widgets.active.weak_bg_fill = t.primary;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, t.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.on_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(18);

    visuals.widgets.open.bg_fill = t.surface_container_high;
    visuals.widgets.open.weak_bg_fill = t.surface_container_high;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, t.primary);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, t.on_surface);
    visuals.widgets.open.corner_radius = CornerRadius::same(18);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 6.0);
    style.spacing.slider_width = 210.0;
    style.spacing.window_margin = Margin::same(0);
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 6.0;
    scroll.floating_width = 4.0;
    scroll.floating_allocated_width = 0.0;
    scroll.handle_min_length = 28.0;
    scroll.bar_inner_margin = 2.0;
    scroll.bar_outer_margin = 2.0;
    scroll.foreground_color = true;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.06;
    scroll.interact_background_opacity = 0.12;
    scroll.dormant_handle_opacity = 0.22;
    scroll.active_handle_opacity = 0.45;
    scroll.interact_handle_opacity = 0.68;
    style.spacing.scroll = scroll;
    ctx.set_style(style);

    t
}

/// Renders a `ScrollArea` whose active/dragged scrollbar handle uses `accent`
/// without altering `widgets.active.fg_stroke` for controls inside the scrolled content.
pub(crate) fn show_with_accent_scrollbar<R>(
    ui: &mut egui::Ui,
    scroll: egui::ScrollArea,
    accent: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let prev_active_fg = ui.style().visuals.widgets.active.fg_stroke;
    ui.style_mut().visuals.widgets.active.fg_stroke.color = accent;
    let output = scroll.show(ui, |ui| {
        ui.style_mut().visuals.widgets.active.fg_stroke = prev_active_fg;
        add_contents(ui)
    });
    ui.style_mut().visuals.widgets.active.fg_stroke = prev_active_fg;
    output
}

/// Renders an MD3 tonal card container constrained to the parent's available width
/// so long labels or horizontal rows never overflow the right margin.
pub fn md3_card(ui: &mut egui::Ui, tokens: Md3Tokens, add_contents: impl FnOnce(&mut egui::Ui)) {
    let outer_width = ui.available_width();
    egui::Frame::new()
        .fill(tokens.surface_container_low)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            let inner_width = (outer_width - 34.0).max(160.0);
            ui.set_min_width(inner_width);
            ui.set_max_width(inner_width);
            add_contents(ui);
        });
}

/// Renders an MD3 pill-shaped toggle switch.
pub fn md3_switch(ui: &mut egui::Ui, value: &mut bool, tokens: Md3Tokens) -> egui::Response {
    let desired_size = egui::vec2(46.0, 26.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let t = ui.ctx().animate_bool(response.id, *value);
    let track_color = if *value {
        tokens.primary
    } else {
        tokens.surface_container_high
    };
    let thumb_color = if *value {
        tokens.on_primary
    } else {
        tokens.on_surface_variant
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(13), track_color);
    if !*value {
        painter.rect_stroke(
            rect,
            CornerRadius::same(13),
            Stroke::new(1.2_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );
    }

    let thumb_radius = egui::lerp(7.5..=9.5, t);
    let thumb_x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
    painter.circle_filled(
        egui::pos2(thumb_x, rect.center().y),
        thumb_radius,
        thumb_color,
    );

    response
}

/// Renders a single labeled row with an MD3 switch aligned to the right.
pub fn md3_switch_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    let text_max_w = (ui.available_width() - 62.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(text_max_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(text_max_w);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(title)
                            .size(13.5)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    )
                    .wrap(),
                );
                if !subtitle.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(subtitle)
                                .size(11.5)
                                .color(tokens.on_surface_variant),
                        )
                        .wrap(),
                    );
                }
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if md3_switch(ui, value, tokens).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Compact live curve plot previewing how a `MotionCurve` responds over time.
pub fn curve_preview(ui: &mut egui::Ui, curve: MotionCurve, tokens: Md3Tokens) {
    let easing = curve.easing();
    plot_curve(ui, tokens, |t| easing.sample(t));
}

pub fn plot_curve(ui: &mut egui::Ui, tokens: Md3Tokens, sample: impl Fn(f32) -> f32) {
    let size = egui::vec2(64.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(8), tokens.surface_container);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );

    let pad_x = 6.0;
    let pad_y = 6.0;
    let inner_w = (rect.width() - pad_x * 2.0).max(1.0);
    let inner_h = (rect.height() - pad_y * 2.0).max(1.0);
    let steps = 20;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let y = sample(u).clamp(-0.2, 1.35);
        let px = rect.left() + pad_x + u * inner_w;
        let py = rect.bottom() - pad_y - y * inner_h * 0.88;
        pts.push(egui::pos2(px, py));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(1.8_f32, tokens.primary)));
}

/// Font family backed by an external `FilideFont` SemiBold weight when installed,
/// falling back cleanly to Proportional + system CJK fonts.
pub fn semibold_family() -> egui::FontFamily {
    egui::FontFamily::Name("filide_semibold".into())
}

/// Registers externally discovered `FilideFont` Regular/SemiBold weights and a
/// system CJK fallback font without embedding multi-megabyte TTF files.
pub fn install_filide_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let discovered = cursor_render::signal_text::discovered_font_bytes();

    let has_regular = if let Some(bytes) = discovered.regular.as_ref() {
        fonts.font_data.insert(
            "filide_sc_regular".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes.to_vec())),
        );
        true
    } else {
        false
    };
    let has_semibold = if let Some(bytes) = discovered.semibold.as_ref() {
        fonts.font_data.insert(
            "filide_sc_semibold".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes.to_vec())),
        );
        true
    } else {
        false
    };
    let has_cjk_fallback = if let Some(bytes) = discovered.cjk_fallback.as_ref() {
        fonts.font_data.insert(
            "system_cjk_fallback".to_owned(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes.to_vec())),
        );
        true
    } else {
        false
    };

    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        if has_regular {
            family.insert(0, "filide_sc_regular".to_owned());
        }
        if has_cjk_fallback {
            let idx = usize::from(has_regular).min(family.len());
            family.insert(idx, "system_cjk_fallback".to_owned());
        }
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        if has_regular {
            family.push("filide_sc_regular".to_owned());
        }
        if has_cjk_fallback {
            family.push("system_cjk_fallback".to_owned());
        }
    }

    let mut semibold_stack = Vec::new();
    if has_semibold {
        semibold_stack.push("filide_sc_semibold".to_owned());
    }
    if let Some(prop) = fonts.families.get(&egui::FontFamily::Proportional) {
        semibold_stack.extend(prop.iter().cloned());
    }
    fonts.families.insert(semibold_family(), semibold_stack);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
#[path = "tests/md3_theme.rs"]
mod tests;
