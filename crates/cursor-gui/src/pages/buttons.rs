use cursor_core::MotionEventKind;
use eframe::egui::{self};

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    animation_header, button_anim_card, dashed_collapsible_chip_box, field_label,
    group_motions_by_source, page_heading, render_motion_params, render_param_schema_row,
    slider_label, sub_tab_bar, sub_tab_bar_compact,
};
use crate::{ButtonAnimTab, ButtonEventSubTab, ContextStateTab, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_buttons(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "事件动画", tokens);

        sub_tab_bar(
            ui,
            &mut self.button_tab,
            &[
                (ButtonAnimTab::Left, "左键"),
                (ButtonAnimTab::Right, "右键"),
                (ButtonAnimTab::Middle, "中键"),
                (ButtonAnimTab::Finder, "寻针动画"),
                (ButtonAnimTab::Context, "状态动画"),
            ],
            tokens,
        );
        ui.add_space(10.0);

        if self.button_tab != ButtonAnimTab::Middle
            && self.button_event_tab == ButtonEventSubTab::Scroll
        {
            self.button_event_tab = ButtonEventSubTab::Click;
        }

        let show_sub_tabs = !matches!(
            self.button_tab,
            ButtonAnimTab::Finder | ButtonAnimTab::Context
        );
        if show_sub_tabs {
            let sub_items: &[(ButtonEventSubTab, &str)] =
                if self.button_tab == ButtonAnimTab::Middle {
                    &[
                        (ButtonEventSubTab::Click, "单击"),
                        (ButtonEventSubTab::DoubleClick, "双击"),
                        (ButtonEventSubTab::LongPress, "长按"),
                        (ButtonEventSubTab::Scroll, "滚轮"),
                    ]
                } else {
                    &[
                        (ButtonEventSubTab::Click, "单击"),
                        (ButtonEventSubTab::DoubleClick, "双击"),
                        (ButtonEventSubTab::LongPress, "长按"),
                    ]
                };
            sub_tab_bar_compact(ui, &mut self.button_event_tab, sub_items, tokens);
            ui.add_space(10.0);

            // Global trigger parameters card positioned above the per-button sub-view.
            match self.button_event_tab {
                ButtonEventSubTab::Click => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局单击参数", "", tokens);
                        field_label(ui, "全局回弹势能", tokens);
                        slider_label(ui, "降低阻尼，作用于左/右/中键", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.click_feedback.rebound_energy,
                                    0.0..=4.0,
                                )
                                .suffix("×"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                ButtonEventSubTab::DoubleClick => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局双击触发参数", "", tokens);
                        if md3_switch_row(
                            ui,
                            "跟随系统双击时间",
                            "使用系统双击间隔（不可用时回退至下方自定义值）",
                            &mut self.config.gestures.double_click_follow_system,
                            tokens,
                        ) {
                            self.dirty = true;
                        }
                        ui.add_enabled_ui(!self.config.gestures.double_click_follow_system, |ui| {
                            field_label(ui, "自定义双击窗口", tokens);
                            let mut dc_ms = self.config.gestures.double_click_ms as f32;
                            if ui
                                .add(
                                    egui::Slider::new(&mut dc_ms, 150.0..=1000.0)
                                        .step_by(10.0)
                                        .suffix(" ms"),
                                )
                                .changed()
                            {
                                self.config.gestures.double_click_ms = dc_ms.round() as u32;
                                self.dirty = true;
                            }
                        });
                        ui.add_space(4.0);
                        field_label(ui, "双击位置容差", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.gestures.drag_cancel_px,
                                    2.0..=32.0,
                                )
                                .step_by(1.0)
                                .suffix(" px"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                ButtonEventSubTab::LongPress => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局长按触发参数", "", tokens);
                        field_label(ui, "长按触发阈值", tokens);
                        let mut lp_ms = self.config.gestures.long_press_ms as f32;
                        if ui
                            .add(
                                egui::Slider::new(&mut lp_ms, 200.0..=1500.0)
                                    .step_by(10.0)
                                    .suffix(" ms"),
                            )
                            .changed()
                        {
                            self.config.gestures.long_press_ms = lp_ms.round() as u32;
                            self.dirty = true;
                        }
                        ui.add_space(4.0);
                        field_label(ui, "拖拽取消容差", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.gestures.drag_cancel_px,
                                    2.0..=32.0,
                                )
                                .step_by(1.0)
                                .suffix(" px"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                _ => {}
            }
        }

        let render_gesture_card = |ui: &mut egui::Ui,
                                   app: &mut Self,
                                   event_kind: MotionEventKind,
                                   slot: &str,
                                   card_title: &str,
                                   card_subtitle: &str,
                                   enable_label: &str,
                                   btn_enabled: &mut bool,
                                   btn_hold: Option<&mut bool>,
                                   tokens: Md3Tokens| {
            let groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                group_motions_by_source(&app.motion_registry, event_kind)
                    .into_iter()
                    .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                    .collect();
            let mut selected_motion_id = app
                .config
                .bound_motion_id(slot)
                .map(str::to_owned)
                .filter(|id| groups.iter().any(|(_, ms)| ms.iter().any(|m| &m.id == id)))
                .or_else(|| {
                    groups
                        .first()
                        .and_then(|(_, ms)| ms.first())
                        .map(|m| m.id.clone())
                });

            md3_card(ui, tokens, |ui| {
                animation_header(ui, card_title, card_subtitle, tokens);
                if md3_switch_row(ui, enable_label, "", btn_enabled, tokens) {
                    app.dirty = true;
                }
                if !*btn_enabled {
                    return;
                }
                if let Some(hold_flag) = btn_hold {
                    ui.add_space(2.0);
                    if md3_switch_row(
                        ui,
                        "按住保持（松开回弹）",
                        "关闭后达到长按阈值仅触发一次脉冲动画",
                        hold_flag,
                        tokens,
                    ) {
                        app.dirty = true;
                    }
                }
                ui.add_space(4.0);

                for (group_idx, (pack_source, motions)) in groups.iter().enumerate() {
                    if group_idx > 0 {
                        ui.add_space(6.0);
                    }
                    let items: Vec<(usize, &str)> = motions
                        .iter()
                        .enumerate()
                        .map(|(i, m)| (i, m.name.as_str()))
                        .collect();
                    let selected_idx = selected_motion_id
                        .as_deref()
                        .and_then(|id| motions.iter().position(|m| m.id == id));
                    if let Some(clicked) = dashed_collapsible_chip_box(
                        ui,
                        &format!("{slot}_chips_{pack_source}"),
                        &items,
                        selected_idx,
                        pack_source,
                        tokens,
                    ) {
                        let new_id = motions[clicked].id.clone();
                        selected_motion_id = Some(new_id.clone());
                        app.config.motion_bindings.insert(slot.to_owned(), new_id);
                        app.dirty = true;
                    }
                }

                if let Some(sel_id) = selected_motion_id.as_deref() {
                    if let Some(motion) = groups
                        .iter()
                        .flat_map(|(_, ms)| ms.iter())
                        .find(|m| m.id == sel_id)
                    {
                        app.dirty |=
                            render_motion_params(ui, slot, motion, &mut app.config, tokens);
                    }
                }
            });
        };

        let click_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Click);
        match (self.button_tab, self.button_event_tab) {
            (ButtonAnimTab::Left, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "click_left",
                    "左键单击",
                    "主要点按与拖拽触发",
                    &click_groups,
                    &mut self.config,
                    tokens,
                );
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "click_right",
                    "右键单击",
                    "菜单呼出与次要操作",
                    &click_groups,
                    &mut self.config,
                    tokens,
                );
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "click_middle",
                    "中键单击",
                    "滚轮按下与中键操作",
                    &click_groups,
                    &mut self.config,
                    tokens,
                );
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_left;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_left",
                    "左键双击",
                    "连续两次左键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_left = enabled;
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_right;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_right",
                    "右键双击",
                    "连续两次右键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_right = enabled;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_middle;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_middle",
                    "中键双击",
                    "连续两次中键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_middle = enabled;
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_left;
                let mut hold = self.config.gestures.long_press_hold_left;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_left",
                    "左键长按",
                    "按住左键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_left = enabled;
                self.config.gestures.long_press_hold_left = hold;
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_right;
                let mut hold = self.config.gestures.long_press_hold_right;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_right",
                    "右键长按",
                    "按住右键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_right = enabled;
                self.config.gestures.long_press_hold_right = hold;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_middle;
                let mut hold = self.config.gestures.long_press_hold_middle;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_middle",
                    "中键长按",
                    "按住中键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_middle = enabled;
                self.config.gestures.long_press_hold_middle = hold;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::Scroll) => {
                let scroll_groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Scroll)
                        .into_iter()
                        .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                        .collect();
                let mut selected_motion_id = self
                    .config
                    .bound_motion_id("scroll")
                    .map(str::to_owned)
                    .filter(|id| {
                        scroll_groups
                            .iter()
                            .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
                    })
                    .or_else(|| {
                        scroll_groups
                            .first()
                            .and_then(|(_, ms)| ms.first())
                            .map(|m| m.id.clone())
                    });

                md3_card(ui, tokens, |ui| {
                    animation_header(ui, "滚轮动画", "", tokens);
                    if md3_switch_row(
                        ui,
                        "启用滚轮动画",
                        "滚轮滚动时保持当前动画状态，移动鼠标或切换光标后自动回正",
                        &mut self.config.scroll.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    if !self.config.scroll.enabled {
                        return;
                    }
                    for (group_idx, (pack_source, motions)) in scroll_groups.iter().enumerate() {
                        ui.add_space(if group_idx == 0 { 4.0 } else { 6.0 });
                        let items: Vec<(usize, &str)> = motions
                            .iter()
                            .enumerate()
                            .map(|(i, m)| (i, m.name.as_str()))
                            .collect();
                        let selected_idx = selected_motion_id
                            .as_deref()
                            .and_then(|id| motions.iter().position(|m| m.id == id));
                        if let Some(clicked) = dashed_collapsible_chip_box(
                            ui,
                            &format!("scroll_motion_chips_{pack_source}"),
                            &items,
                            selected_idx,
                            pack_source,
                            tokens,
                        ) {
                            let new_id = motions[clicked].id.clone();
                            selected_motion_id = Some(new_id.clone());
                            self.config
                                .motion_bindings
                                .insert("scroll".to_owned(), new_id);
                            self.dirty = true;
                        }
                    }

                    let active_motion = selected_motion_id.as_deref().and_then(|id| {
                        scroll_groups
                            .iter()
                            .flat_map(|(_, ms)| ms.iter())
                            .find(|m| m.id == id)
                    });
                    if let Some(motion) = active_motion {
                        let mut resolved = if motion.id == "scroll-spinner" {
                            let mut map = std::collections::BTreeMap::new();
                            map.insert(
                                "curve".to_owned(),
                                cursor_core::ParamValue::Curve(self.config.scroll.curve),
                            );
                            map.insert(
                                "step_deg".to_owned(),
                                cursor_core::ParamValue::Float(self.config.scroll.step_deg),
                            );
                            map.insert(
                                "max_deg".to_owned(),
                                cursor_core::ParamValue::Float(self.config.scroll.max_deg),
                            );
                            map.insert(
                                "invert".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.invert),
                            );
                            map.insert(
                                "auto_return".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.auto_return),
                            );
                            map.insert(
                                "unlimited".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.unlimited),
                            );
                            map.insert(
                                "unwind_turns".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.unwind_turns),
                            );
                            motion.resolve_params(&map)
                        } else {
                            let overrides = self
                                .config
                                .motion_param_overrides
                                .get(&motion.id)
                                .cloned()
                                .unwrap_or_default();
                            motion.resolve_params(&overrides)
                        };

                        if !motion.params.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }

                        let mut any_changed = false;
                        for (idx, schema) in motion.params.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            let enabled = schema.is_enabled(&resolved);
                            let Some(val) = resolved.get_mut(&schema.key) else {
                                continue;
                            };
                            if render_param_schema_row(
                                ui,
                                &format!("scroll_{}_{}", motion.id, schema.key),
                                schema,
                                val,
                                enabled,
                                tokens,
                            ) {
                                any_changed = true;
                            }
                        }

                        if any_changed {
                            if motion.id == "scroll-spinner" {
                                for (key, val) in &resolved {
                                    match (key.as_str(), val) {
                                        ("curve", cursor_core::ParamValue::Curve(c)) => {
                                            self.config.scroll.curve = *c;
                                        }
                                        ("step_deg", cursor_core::ParamValue::Float(v)) => {
                                            self.config.scroll.step_deg = *v;
                                        }
                                        ("max_deg", cursor_core::ParamValue::Float(v)) => {
                                            self.config.scroll.max_deg = *v;
                                        }
                                        ("invert", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.invert = *b;
                                        }
                                        ("auto_return", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.auto_return = *b;
                                        }
                                        ("unlimited", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.unlimited = *b;
                                        }
                                        ("unwind_turns", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.unwind_turns = *b;
                                        }
                                        _ => {}
                                    }
                                }
                            } else {
                                self.config
                                    .motion_param_overrides
                                    .insert(motion.id.clone(), resolved);
                            }
                            self.dirty = true;
                        }
                    }
                });
            }
            (ButtonAnimTab::Finder, _) => {
                let finder_groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Finder)
                        .into_iter()
                        .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                        .collect();
                let mut selected_motion_id = self
                    .config
                    .bound_motion_id("finder")
                    .map(str::to_owned)
                    .filter(|id| {
                        finder_groups
                            .iter()
                            .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
                    })
                    .or_else(|| {
                        finder_groups
                            .first()
                            .and_then(|(_, ms)| ms.first())
                            .map(|m| m.id.clone())
                    });

                md3_card(ui, tokens, |ui| {
                    animation_header(ui, "寻针动画", "", tokens);
                    if md3_switch_row(
                        ui,
                        "晃动寻找指针",
                        "快速往返晃动鼠标时临时放大光标",
                        &mut self.config.finder.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    if !self.config.finder.enabled {
                        return;
                    }
                    for (group_idx, (pack_source, motions)) in finder_groups.iter().enumerate() {
                        ui.add_space(if group_idx == 0 { 4.0 } else { 6.0 });
                        let items: Vec<(usize, &str)> = motions
                            .iter()
                            .enumerate()
                            .map(|(i, m)| (i, m.name.as_str()))
                            .collect();
                        let selected_idx = selected_motion_id
                            .as_deref()
                            .and_then(|id| motions.iter().position(|m| m.id == id));
                        if let Some(clicked) = dashed_collapsible_chip_box(
                            ui,
                            &format!("finder_motion_chips_{pack_source}"),
                            &items,
                            selected_idx,
                            pack_source,
                            tokens,
                        ) {
                            let new_id = motions[clicked].id.clone();
                            selected_motion_id = Some(new_id.clone());
                            self.config
                                .motion_bindings
                                .insert("finder".to_owned(), new_id);
                            self.dirty = true;
                        }
                    }

                    let active_motion = selected_motion_id.as_deref().and_then(|id| {
                        finder_groups
                            .iter()
                            .flat_map(|(_, ms)| ms.iter())
                            .find(|m| m.id == id)
                    });
                    if let Some(motion) = active_motion {
                        let mut resolved = self.config.effective_motion_params(motion);
                        if !motion.params.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }
                        let mut any_changed = false;
                        for (idx, schema) in motion.params.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            let enabled = schema.is_enabled(&resolved);
                            let Some(val) = resolved.get_mut(&schema.key) else {
                                continue;
                            };
                            if render_param_schema_row(
                                ui,
                                &format!("finder_{}_{}", motion.id, schema.key),
                                schema,
                                val,
                                enabled,
                                tokens,
                            ) {
                                any_changed = true;
                            }
                        }
                        if any_changed {
                            if motion.operator.as_deref() == Some("magnify_focus") {
                                if let Some(cursor_core::ParamValue::Float(v)) =
                                    resolved.get("max_scale")
                                {
                                    self.config.finder.max_scale = *v;
                                }
                                if let Some(cursor_core::ParamValue::Float(v)) =
                                    resolved.get("sensitivity")
                                {
                                    self.config.finder.sensitivity = *v;
                                }
                            }
                            self.config
                                .motion_param_overrides
                                .insert(motion.id.clone(), resolved);
                            self.dirty = true;
                        }
                    }
                });
            }
            (ButtonAnimTab::Context, _) => {
                let state_items = [
                    (ContextStateTab::Idle, ContextStateTab::Idle.label()),
                    (ContextStateTab::Dragging, ContextStateTab::Dragging.label()),
                    (
                        ContextStateTab::TextSelecting,
                        ContextStateTab::TextSelecting.label(),
                    ),
                    (
                        ContextStateTab::HoverLink,
                        ContextStateTab::HoverLink.label(),
                    ),
                    (ContextStateTab::Busy, ContextStateTab::Busy.label()),
                ];
                sub_tab_bar_compact(ui, &mut self.context_state_tab, &state_items, tokens);
                ui.add_space(10.0);

                let slot = self.context_state_tab.slot();
                let context_groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Context)
                        .into_iter()
                        .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                        .collect();
                let fallback_motion_id = context_groups
                    .first()
                    .and_then(|(_, ms)| ms.first())
                    .map(|m| m.id.clone());
                let bound_id = self
                    .config
                    .bound_motion_id(slot)
                    .map(str::to_owned)
                    .filter(|id| {
                        context_groups
                            .iter()
                            .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
                    });
                let mut enabled = bound_id.is_some();
                let mut selected_motion_id = bound_id.or_else(|| fallback_motion_id.clone());

                md3_card(ui, tokens, |ui| {
                    animation_header(
                        ui,
                        self.context_state_tab.label(),
                        "鼠标处于以下状态时持续循环播放",
                        tokens,
                    );
                    if md3_switch_row(
                        ui,
                        "启用状态动画",
                        self.context_state_tab.trigger_desc(),
                        &mut enabled,
                        tokens,
                    ) {
                        if enabled {
                            if let Some(id) = selected_motion_id.clone() {
                                self.config.motion_bindings.insert(slot.to_owned(), id);
                            }
                        } else {
                            self.config.motion_bindings.remove(slot);
                        }
                        self.dirty = true;
                    }
                    if enabled {
                        for (group_idx, (pack_source, motions)) in context_groups.iter().enumerate()
                        {
                            ui.add_space(if group_idx == 0 { 4.0 } else { 6.0 });
                            let items: Vec<(usize, &str)> = motions
                                .iter()
                                .enumerate()
                                .map(|(i, m)| (i, m.name.as_str()))
                                .collect();
                            let selected_idx = selected_motion_id
                                .as_deref()
                                .and_then(|id| motions.iter().position(|m| m.id == id));
                            if let Some(clicked) = dashed_collapsible_chip_box(
                                ui,
                                &format!("context_motion_chips_{slot}_{pack_source}"),
                                &items,
                                selected_idx,
                                pack_source,
                                tokens,
                            ) {
                                let new_id = motions[clicked].id.clone();
                                selected_motion_id = Some(new_id.clone());
                                self.config.motion_bindings.insert(slot.to_owned(), new_id);
                                self.dirty = true;
                            }
                        }

                        if let Some(motion) = selected_motion_id.as_deref().and_then(|id| {
                            context_groups
                                .iter()
                                .flat_map(|(_, ms)| ms.iter())
                                .find(|m| m.id == id)
                        }) {
                            let shared_elsewhere =
                                ["idle", "dragging", "text-selecting", "hover-link", "busy"]
                                    .into_iter()
                                    .any(|other| {
                                        other != slot
                                            && self.config.bound_motion_id(other)
                                                == Some(motion.id.as_str())
                                    });
                            if render_motion_params(ui, slot, motion, &mut self.config, tokens) {
                                self.dirty = true;
                            }
                            if shared_elsewhere && !motion.params.is_empty() {
                                ui.add_space(4.0);
                                slider_label(ui, "同一动效在多个状态间共用参数", tokens);
                            }
                        }
                    }
                });
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::Scroll)
            | (ButtonAnimTab::Right, ButtonEventSubTab::Scroll) => {}
        }
    }
}
