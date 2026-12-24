use cursor_core::{MotionCurve, ThemeVariant};
use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, Visuals};

/// Material Design 3 (Material You) tonal tokens tailored to FIlide Cursor's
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
}

impl Md3Tokens {
    pub fn for_theme(theme: ThemeVariant, seed_color: [u8; 3]) -> Self {
        let seed = Color32::from_rgb(seed_color[0], seed_color[1], seed_color[2]);
        let seed_hsva = egui::ecolor::HsvaGamma::from(seed);
        let light_primary = with_hsv_tone(seed, 1.0, seed_hsva.v.clamp(0.38, 0.68));
        let dark_primary = with_hsv_tone(seed, 0.75, seed_hsva.v.clamp(0.82, 0.96));

        match theme {
            ThemeVariant::Light => Self {
                primary: light_primary,
                on_primary: contrasting_text(light_primary),
                primary_container: with_hsv_tone(seed, 0.20, 0.98),
                on_primary_container: with_hsv_tone(seed, 0.85, 0.34),
                surface: Color32::from_rgb(246, 250, 248), // tonal off-white
                surface_container_low: Color32::from_rgb(255, 255, 255),
                surface_container: Color32::from_rgb(233, 241, 237),
                surface_container_high: Color32::from_rgb(218, 231, 225),
                on_surface: Color32::from_rgb(15, 30, 50), // #0F1E32
                on_surface_variant: Color32::from_rgb(66, 82, 102), // crisp secondary text
                outline_variant: Color32::from_rgb(198, 211, 206),
            },
            ThemeVariant::Dark => Self {
                primary: dark_primary,
                on_primary: contrasting_text(dark_primary),
                primary_container: with_hsv_tone(seed, 0.75, 0.38),
                on_primary_container: with_hsv_tone(seed, 0.20, 0.98),
                surface: Color32::from_rgb(17, 25, 35),
                surface_container_low: Color32::from_rgb(24, 35, 48),
                surface_container: Color32::from_rgb(13, 20, 28),
                surface_container_high: Color32::from_rgb(35, 50, 67),
                on_surface: Color32::from_rgb(241, 245, 249),
                on_surface_variant: Color32::from_rgb(168, 184, 202),
                outline_variant: Color32::from_rgb(48, 63, 81),
            },
        }
    }
}

fn with_hsv_tone(seed: Color32, saturation_scale: f32, value: f32) -> Color32 {
    let mut hsva = egui::ecolor::HsvaGamma::from(seed);
    hsva.s = (hsva.s * saturation_scale).clamp(0.0, 1.0);
    hsva.v = value.clamp(0.0, 1.0);
    hsva.a = 1.0;
    hsva.into()
}

fn contrasting_text(color: Color32) -> Color32 {
    let linear_channel = |channel: u8| {
        let channel = channel as f32 / 255.0;
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear_channel(color.r())
        + 0.7152 * linear_channel(color.g())
        + 0.0722 * linear_channel(color.b());

    if luminance > 0.179 {
        Color32::BLACK
    } else {
        Color32::WHITE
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

/// Renders an MD3 tonal card container.
pub fn md3_card(ui: &mut egui::Ui, tokens: Md3Tokens, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(tokens.surface_container_low)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
        .show(ui, add_contents);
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
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .size(14.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
            );
            if !subtitle.is_empty() {
                ui.label(
                    egui::RichText::new(subtitle)
                        .size(12.0)
                        .color(tokens.on_surface_variant),
                );
            }
        });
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
    let easing = curve.easing();

    let steps = 20;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let u = i as f32 / steps as f32;
        let y = easing.sample(u).clamp(-0.2, 1.35);
        let px = rect.left() + pad_x + u * inner_w;
        let py = rect.bottom() - pad_y - y.clamp(0.0, 1.0) * inner_h * 0.88;
        pts.push(egui::pos2(px, py));
    }
    painter.add(egui::Shape::line(pts, Stroke::new(1.8_f32, tokens.primary)));
}

const FILIDE_SC_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/FilideFontSC-Regular.ttf");
const FILIDE_SC_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/FilideFontSC-SemiBold.ttf");

/// Font family backed by the real `FilideFontSC-SemiBold` static weight.
pub fn semibold_family() -> egui::FontFamily {
    egui::FontFamily::Name("filide_semibold".into())
}

/// Registers the full embedded FilideFontSC Regular & SemiBold weights.
pub fn install_filide_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "filide_sc_regular".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(FILIDE_SC_REGULAR)),
    );
    fonts.font_data.insert(
        "filide_sc_semibold".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(FILIDE_SC_SEMIBOLD)),
    );
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "filide_sc_regular".to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
        family.push("filide_sc_regular".to_owned());
    }
    let mut semibold_stack = vec!["filide_sc_semibold".to_owned()];
    if let Some(prop) = fonts.families.get(&egui::FontFamily::Proportional) {
        semibold_stack.extend(prop.iter().cloned());
    }
    fonts.families.insert(semibold_family(), semibold_stack);
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::Md3Tokens;
    use cursor_core::ThemeVariant;

    #[test]
    fn selected_seed_updates_light_and_dark_accents_without_recoloring_surfaces() {
        let default_seed = [5, 150, 105];
        let selected_seed = [210, 48, 112];

        for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
            let default = Md3Tokens::for_theme(theme, default_seed);
            let selected = Md3Tokens::for_theme(theme, selected_seed);

            assert_ne!(default.primary, selected.primary);
            assert_ne!(default.primary_container, selected.primary_container);
            assert_eq!(default.surface, selected.surface);
            assert_eq!(
                default.surface_container_low,
                selected.surface_container_low
            );
        }
    }
}
