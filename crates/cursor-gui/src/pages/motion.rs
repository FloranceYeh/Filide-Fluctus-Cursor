use cursor_core::{MotionEventKind, MotionStyle};
use eframe::egui::{self};

use crate::md3_theme::{curve_preview, md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    curve_field, field_label, group_motions_by_source, motion_style_for_motion_id, page_heading,
    render_grouped_motion_chips, render_motion_params, section_caption,
};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn render_motion(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.motion"),
            tokens,
        );

        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "motion.move_inertia"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "motion.enable_move_inertia"),
                crate::i18n::t(self.config.language, "motion.hotspot_anchored_desc"),
                &mut self.config.inertia.enabled,
                tokens,
            ) {
                if self.config.inertia.enabled && self.config.inertia.style == MotionStyle::Off {
                    self.config.inertia.style = MotionStyle::AnchoredDrag;
                }
                self.dirty = true;
            }
            if !self.config.inertia.enabled {
                return;
            }

            ui.add_space(10.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "motion.motion_style"),
                tokens,
            );
            let move_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Move);
            let mut move_selected_id = self
                .config
                .bound_motion_id("move")
                .map(str::to_owned)
                .filter(|id| self.motion_registry.get(id).is_some())
                .or_else(|| self.config.inertia.style.motion_id().map(str::to_owned));
            if render_grouped_motion_chips(
                ui,
                "move_style_chips",
                &move_groups,
                &mut move_selected_id,
                None,
                tokens,
            ) {
                if let Some(chosen_id) = move_selected_id.as_deref() {
                    self.config
                        .motion_bindings
                        .insert("move".to_owned(), chosen_id.to_owned());
                    if let Some(builtin_style) = motion_style_for_motion_id(chosen_id) {
                        self.config.inertia.style = builtin_style;
                    }
                    self.dirty = true;
                }
            }

            if let Some(motion) = move_selected_id
                .as_deref()
                .and_then(|id| self.motion_registry.get(id))
            {
                if motion.operator.is_none() {
                    self.dirty |=
                        render_motion_params(ui, "move", motion, &mut self.config, tokens);
                    if motion.id == "extra-comet" {
                        let enabled = matches!(
                            self.config.effective_motion_params(motion).get("trail"),
                            Some(cursor_core::ParamValue::Bool(true))
                        );
                        ui.push_id("comet_trail_color", |ui| {
                            ui.add_enabled_ui(enabled, |ui| {
                                self.dirty |= md3_switch_row(
                                    ui,
                                    crate::i18n::t(
                                        self.config.language,
                                        "motion.custom_trail_color",
                                    ),
                                    crate::i18n::t(
                                        self.config.language,
                                        "motion.trail_color_follows_theme_desc",
                                    ),
                                    &mut self.config.custom_comet_trail,
                                    tokens,
                                );
                                if self.config.custom_comet_trail {
                                    ui.horizontal(|ui| {
                                        field_label(
                                            ui,
                                            crate::i18n::t(
                                                self.config.language,
                                                "motion.trail_color",
                                            ),
                                            tokens,
                                        );
                                        let rgb = &mut self.config.comet_trail_color;
                                        self.dirty |= crate::seed_color_picker::show(ui, rgb);
                                        let [r, g, b] = *rgb;
                                        ui.monospace(format!("#{r:02X}{g:02X}{b:02X}"));
                                    });
                                }
                            });
                        });
                    }
                }
            }

            if move_selected_id.as_deref() == Some("follow-heading") {
                ui.add_space(8.0);
                if md3_switch_row(
                    ui,
                    crate::i18n::t(
                        self.config.language,
                        "motion.keep_heading_without_auto_return",
                    ),
                    crate::i18n::t(self.config.language, "motion.keep_heading_on_stop_desc"),
                    &mut self.config.inertia.heading_hold,
                    tokens,
                ) {
                    self.dirty = true;
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "motion.return_response"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "motion.auto_straighten_resize_cursors",
                ),
                crate::i18n::t(self.config.language, "motion.auto_upright_resize_desc"),
                &mut self.config.resize_auto_upright,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "motion.auto_straighten_text_cursor"),
                crate::i18n::t(self.config.language, "motion.auto_upright_ibeam_desc"),
                &mut self.config.text_auto_upright,
                tokens,
            ) {
                self.dirty = true;
            }

            if !self.config.inertia.enabled {
                return;
            }

            if self
                .config
                .bound_motion_id("move")
                .and_then(|id| self.motion_registry.get(id))
                .is_some_and(|m| m.operator.is_none() && !m.channels.is_empty())
            {
                return;
            }
            ui.add_space(10.0);
            self.dirty |= curve_field(
                ui,
                crate::i18n::t(self.config.language, "motion.movement_response_curve"),
                "motion_curve",
                &mut self.config.inertia.curve,
                tokens,
                curve_preview,
            );
            ui.add_space(10.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "motion.swing_intensity_0_5"),
                tokens,
            );
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            field_label(
                ui,
                crate::i18n::t(self.config.language, "motion.responsiveness"),
                tokens,
            );
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            field_label(
                ui,
                crate::i18n::t(self.config.language, "motion.max_drag_offset"),
                tokens,
            );
            if ui
                .add(
                    egui::Slider::new(&mut self.config.inertia.max_drag_px, 2.0..=24.0)
                        .suffix(" px"),
                )
                .changed()
            {
                self.dirty = true;
            }
        });
    }
}
