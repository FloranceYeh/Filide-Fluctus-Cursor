use cursor_core::{MotionEventKind, MotionStyle};
use eframe::egui::{self};

use crate::md3_theme::{curve_preview, md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    animation_header, curve_field, dashed_collapsible_chip_box, field_label,
    group_motions_by_source, motion_style_for_motion_id, page_heading, render_motion_params,
};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn render_motion(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "移动动画", tokens);

        md3_card(ui, tokens, |ui| {
            animation_header(ui, "移动惯性", "", tokens);
            if md3_switch_row(
                ui,
                "启用移动惯性动画",
                "热点锚定不变，尾部按选定动效和曲线跟随",
                &mut self.config.inertia.enabled,
                tokens,
            ) {
                if self.config.inertia.enabled && self.config.inertia.style == MotionStyle::Off {
                    self.config.inertia.style = MotionStyle::AnchoredDrag;
                }
                self.dirty = true;
            }

            ui.add_space(10.0);
            field_label(ui, "移动动画种类", tokens);
            let move_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Move);
            let mut move_selected_id = self
                .config
                .bound_motion_id("move")
                .map(str::to_owned)
                .filter(|id| self.motion_registry.get(id).is_some())
                .or_else(|| self.config.inertia.style.motion_id().map(str::to_owned));
            for (group_idx, (pack_source, motions)) in move_groups.iter().enumerate() {
                if group_idx > 0 {
                    ui.add_space(6.0);
                }
                let items: Vec<(usize, &str)> = motions
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.name.as_str()))
                    .collect();
                let selected_idx = move_selected_id
                    .as_deref()
                    .and_then(|id| motions.iter().position(|m| m.id == id));
                if let Some(clicked_idx) = dashed_collapsible_chip_box(
                    ui,
                    &format!("move_style_chips_{pack_source}"),
                    &items,
                    selected_idx,
                    pack_source,
                    tokens,
                ) {
                    let chosen = motions[clicked_idx];
                    move_selected_id = Some(chosen.id.clone());
                    self.config
                        .motion_bindings
                        .insert("move".to_owned(), chosen.id.clone());
                    if let Some(builtin_style) = motion_style_for_motion_id(&chosen.id) {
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
                }
            }

            if move_selected_id.as_deref() == Some("follow-heading") {
                ui.add_space(8.0);
                if md3_switch_row(
                    ui,
                    "转向跟随不自动回正",
                    "开启后停止移动时保持当前朝向，不再回转到正位",
                    &mut self.config.inertia.heading_hold,
                    tokens,
                ) {
                    self.dirty = true;
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            animation_header(ui, "状态循环", "同一动效在各状态间共用参数", tokens);
            let motions = self.motion_registry.motions_for(MotionEventKind::Context);
            for (slot, label) in [
                ("idle", "静止"),
                ("dragging", "拖动"),
                ("text-selecting", "选择文本"),
                ("hover-link", "悬停链接"),
                ("busy", "忙碌或等待"),
            ] {
                ui.add_space(6.0);
                let current = self.config.bound_motion_id(slot);
                let mut selected = motions
                    .iter()
                    .copied()
                    .find(|m| Some(m.id.as_str()) == current);
                ui.horizontal(|ui| {
                    field_label(ui, label, tokens);
                    egui::ComboBox::from_id_salt(slot)
                        .selected_text(selected.map_or("关闭", |m| m.name.as_str()))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(selected.is_none(), "关闭").clicked() {
                                self.dirty |= self.config.motion_bindings.remove(slot).is_some();
                                selected = None;
                            }
                            for &motion in &motions {
                                if ui
                                    .selectable_label(
                                        selected.is_some_and(|m| m.id == motion.id),
                                        &motion.name,
                                    )
                                    .clicked()
                                {
                                    self.config
                                        .motion_bindings
                                        .insert(slot.to_owned(), motion.id.clone());
                                    selected = Some(motion);
                                    self.dirty = true;
                                }
                            }
                        });
                });
                if let Some(motion) = selected {
                    self.dirty |= render_motion_params(ui, slot, motion, &mut self.config, tokens);
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            animation_header(ui, "回正与响应参数", "", tokens);
            if md3_switch_row(
                ui,
                "调整光标自动回正",
                "切换到横向/纵向/斜向四个调整光标时，自动平滑回正到标准角度",
                &mut self.config.resize_auto_upright,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "文本光标自动回正",
                "切换到文本输入光标（I 型）时，自动平滑回正到竖直角度",
                &mut self.config.text_auto_upright,
                tokens,
            ) {
                self.dirty = true;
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
                "移动响应曲线",
                "motion_curve",
                &mut self.config.inertia.curve,
                tokens,
                curve_preview,
            );
            ui.add_space(10.0);
            field_label(ui, "甩动强度 (0× ~ 5×)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            field_label(ui, "响应速度", tokens);
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            field_label(ui, "最大拖拽位移", tokens);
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
