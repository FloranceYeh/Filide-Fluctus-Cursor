use cursor_core::MotionEventKind;
use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens};
use crate::widgets::{
    button_anim_card, field_label, group_motions_by_source, outlined_action_button, page_heading,
    render_grouped_motion_chips, render_motion_params, render_param_schema_row, section_caption,
    slider_label, sub_tab_bar, sub_tab_bar_compact,
};
use crate::{ButtonAnimTab, ButtonEventSubTab, ContextStateTab, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_buttons(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::tr(self.config.language, "事件动画", "Events"),
            tokens,
        );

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
                        section_caption(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "全局单击参数",
                                "Global Click Settings",
                            ),
                            "",
                            tokens,
                        );
                        field_label(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "全局回弹势能",
                                "Global Bounce Energy",
                            ),
                            tokens,
                        );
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
                        section_caption(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "全局双击触发参数",
                                "Global Double-Click Settings",
                            ),
                            "",
                            tokens,
                        );
                        if md3_switch_row(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "跟随系统双击时间",
                                "Follow System Double-Click Time",
                            ),
                            "使用系统双击间隔（不可用时回退至下方自定义值）",
                            &mut self.config.gestures.double_click_follow_system,
                            tokens,
                        ) {
                            self.dirty = true;
                        }
                        ui.add_enabled_ui(!self.config.gestures.double_click_follow_system, |ui| {
                            field_label(
                                ui,
                                crate::i18n::tr(
                                    self.config.language,
                                    "自定义双击窗口",
                                    "Custom Double-Click Window",
                                ),
                                tokens,
                            );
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
                        field_label(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "双击位置容差",
                                "Double-Click Tolerance",
                            ),
                            tokens,
                        );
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
                        section_caption(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "全局长按触发参数",
                                "Global Long-Press Settings",
                            ),
                            "",
                            tokens,
                        );
                        field_label(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "长按触发阈值",
                                "Long-Press Threshold",
                            ),
                            tokens,
                        );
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
                        field_label(
                            ui,
                            crate::i18n::tr(
                                self.config.language,
                                "拖拽取消容差",
                                "Drag Cancel Tolerance",
                            ),
                            tokens,
                        );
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
                section_caption(ui, card_title, card_subtitle, tokens);
                if md3_switch_row(ui, enable_label, "", btn_enabled, tokens) {
                    app.dirty = true;
                }
                if !*btn_enabled {
                    return;
                }
                ui.add_space(4.0);

                let group_refs: Vec<(String, Vec<&cursor_core::MotionDef>)> = groups
                    .iter()
                    .map(|(src, ms)| (src.clone(), ms.iter().collect()))
                    .collect();
                if render_grouped_motion_chips(
                    ui,
                    &format!("{slot}_chips"),
                    &group_refs,
                    &mut selected_motion_id,
                    None,
                    tokens,
                ) {
                    if let Some(new_id) = selected_motion_id.clone() {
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
                    tokens,
                );
                self.config.gestures.double_click_enabled_middle = enabled;
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_left;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_left",
                    "左键长按",
                    "按住左键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    tokens,
                );
                self.config.gestures.long_press_enabled_left = enabled;
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_right;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_right",
                    "右键长按",
                    "按住右键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    tokens,
                );
                self.config.gestures.long_press_enabled_right = enabled;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_middle;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_middle",
                    "中键长按",
                    "按住中键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    tokens,
                );
                self.config.gestures.long_press_enabled_middle = enabled;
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
                    section_caption(
                        ui,
                        crate::i18n::tr(self.config.language, "滚轮动画", "Scroll Animation"),
                        "",
                        tokens,
                    );
                    if md3_switch_row(
                        ui,
                        crate::i18n::tr(
                            self.config.language,
                            "启用滚轮动画",
                            "Enable Scroll Animation",
                        ),
                        "滚轮滚动时保持当前动画状态，移动鼠标或切换光标后自动回正",
                        &mut self.config.scroll.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    if !self.config.scroll.enabled {
                        return;
                    }
                    ui.add_space(4.0);
                    let scroll_refs: Vec<(String, Vec<&cursor_core::MotionDef>)> = scroll_groups
                        .iter()
                        .map(|(src, ms)| (src.clone(), ms.iter().collect()))
                        .collect();
                    if render_grouped_motion_chips(
                        ui,
                        "scroll_motion_chips",
                        &scroll_refs,
                        &mut selected_motion_id,
                        None,
                        tokens,
                    ) {
                        if let Some(new_id) = selected_motion_id.clone() {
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
                        if motion.operator.is_none() && motion.id != "scroll-spinner" {
                            self.dirty |= render_motion_params(
                                ui,
                                "scroll",
                                motion,
                                &mut self.config,
                                tokens,
                            );
                        } else {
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
                    section_caption(
                        ui,
                        crate::i18n::tr(self.config.language, "寻针动画", "Pointer Finder"),
                        "",
                        tokens,
                    );
                    if md3_switch_row(
                        ui,
                        crate::i18n::tr(
                            self.config.language,
                            "晃动寻找指针",
                            "Shake to Find Pointer",
                        ),
                        "快速往返晃动鼠标时临时放大光标",
                        &mut self.config.finder.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    if !self.config.finder.enabled {
                        return;
                    }
                    ui.add_space(4.0);
                    let finder_refs: Vec<(String, Vec<&cursor_core::MotionDef>)> = finder_groups
                        .iter()
                        .map(|(src, ms)| (src.clone(), ms.iter().collect()))
                        .collect();
                    if render_grouped_motion_chips(
                        ui,
                        "finder_motion_chips",
                        &finder_refs,
                        &mut selected_motion_id,
                        None,
                        tokens,
                    ) {
                        if let Some(new_id) = selected_motion_id.clone() {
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
                        if motion.operator.is_none() {
                            self.dirty |= render_motion_params(
                                ui,
                                "finder",
                                motion,
                                &mut self.config,
                                tokens,
                            );
                        } else {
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
                    section_caption(
                        ui,
                        self.context_state_tab.label(),
                        "鼠标处于以下状态时持续循环播放",
                        tokens,
                    );
                    if md3_switch_row(
                        ui,
                        crate::i18n::tr(
                            self.config.language,
                            "启用状态动画",
                            "Enable State Animations",
                        ),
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
                        ui.add_space(4.0);
                        let context_refs: Vec<(String, Vec<&cursor_core::MotionDef>)> =
                            context_groups
                                .iter()
                                .map(|(src, ms)| (src.clone(), ms.iter().collect()))
                                .collect();
                        if render_grouped_motion_chips(
                            ui,
                            &format!("context_motion_chips_{slot}"),
                            &context_refs,
                            &mut selected_motion_id,
                            None,
                            tokens,
                        ) {
                            if let Some(new_id) = selected_motion_id.clone() {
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
                        self.render_context_test_strip(ui, tokens);
                    }
                });
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::Scroll)
            | (ButtonAnimTab::Right, ButtonEventSubTab::Scroll) => {}
        }
    }

    pub(crate) fn render_context_test_strip(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        self.render_context_test_strip_for(ui, self.context_state_tab, tokens);
    }

    pub(crate) fn render_context_test_strip_for(
        &mut self,
        ui: &mut egui::Ui,
        state_tab: ContextStateTab,
        tokens: Md3Tokens,
    ) {
        if !state_tab.needs_test_strip() {
            return;
        }
        const TEST_STRIP_ROW_HEIGHT: f32 = 28.0;

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);

        egui::Frame::new()
            .fill(tokens.surface_container)
            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                let total_w = ui.available_width().max(220.0);
                ui.set_min_width(total_w);
                let jump_btn_w = 96.0_f32;
                let gap = 8.0_f32;
                let left_w = (total_w - jump_btn_w - gap).max(120.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let left_resp = ui.allocate_ui_with_layout(
                        egui::vec2(left_w, TEST_STRIP_ROW_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                        |ui| {
                            ui.set_min_height(TEST_STRIP_ROW_HEIGHT);
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                            ui.label(
                                egui::RichText::new("快速测试")
                                    .size(11.5)
                                    .family(semibold_family())
                                    .color(tokens.on_surface_variant),
                            );
                            match state_tab {
                                ContextStateTab::Idle => {}
                                ContextStateTab::Busy => {
                                    hover_cursor_pill(
                                        ui,
                                        "等待 (Wait)",
                                        "悬停即可触发系统等待光标（Wait）",
                                        egui::CursorIcon::Wait,
                                        false,
                                        TEST_STRIP_ROW_HEIGHT,
                                        tokens,
                                    );
                                    hover_cursor_pill(
                                        ui,
                                        "后台处理 (Progress)",
                                        "悬停即可触发后台处理光标（Progress）",
                                        egui::CursorIcon::Progress,
                                        false,
                                        TEST_STRIP_ROW_HEIGHT,
                                        tokens,
                                    );
                                }
                                ContextStateTab::HoverLink => {
                                    hover_cursor_pill(
                                        ui,
                                        "悬停测试链接 ↗",
                                        "悬停即可触发手形链接光标（Pointer）",
                                        egui::CursorIcon::PointingHand,
                                        true,
                                        TEST_STRIP_ROW_HEIGHT,
                                        tokens,
                                    );
                                }
                                ContextStateTab::TextSelecting => {
                                    let mut sample: &str = "按住左键划选这段示例文字";
                                    let text_w = 200.0_f32.min((left_w - 64.0).max(100.0));
                                    let frame_resp = egui::Frame::new()
                                        .fill(tokens.surface_container_high)
                                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                                        .corner_radius(CornerRadius::same(14))
                                        .inner_margin(Margin::symmetric(8, 0))
                                        .show(ui, |ui| {
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(text_w, TEST_STRIP_ROW_HEIGHT),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(&mut sample)
                                                            .frame(false)
                                                            .desired_width(text_w)
                                                            .text_color(tokens.on_surface),
                                                    )
                                                    .on_hover_cursor(egui::CursorIcon::Text);
                                                },
                                            );
                                        });
                                    frame_resp
                                        .response
                                        .on_hover_cursor(egui::CursorIcon::Text)
                                        .on_hover_text("在文字上按住左键拖动即可触发选择文本动效");
                                }
                                ContextStateTab::Dragging => {
                                    drag_test_track(
                                        ui,
                                        &mut self.context_drag_test_pos,
                                        TEST_STRIP_ROW_HEIGHT,
                                        tokens,
                                    );
                                }
                            }
                        },
                    );
                    let right_h = left_resp.response.rect.height().max(TEST_STRIP_ROW_HEIGHT);
                    let trailing_gap = (ui.available_width() - jump_btn_w).max(gap);
                    ui.add_space(trailing_gap);
                    ui.allocate_ui_with_layout(
                        egui::vec2(jump_btn_w, right_h),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if outlined_action_button(
                                ui,
                                "放大预览 ↗",
                                egui::vec2(jump_btn_w, TEST_STRIP_ROW_HEIGHT),
                                14,
                                tokens,
                                true,
                            )
                            .on_hover_text("跳转到光标预览页并切换到对应光标形态")
                            .clicked()
                            {
                                self.preview_kind = state_tab.preview_cursor_kind();
                                self.page = crate::NavPage::Preview;
                            }
                        },
                    );
                });
            });
    }
}

fn hover_cursor_pill(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: &str,
    icon: egui::CursorIcon,
    accent_text: bool,
    height: f32,
    tokens: Md3Tokens,
) {
    let font_id = egui::FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id.clone(), tokens.on_surface);
    let pad_x = 12.0_f32;
    let width = (galley.size().x + pad_x * 2.0).max(68.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let hovered = resp.hovered();
    let (fill, stroke_color, text_color) = if hovered {
        (
            tokens.primary_container,
            tokens.primary,
            tokens.on_primary_container,
        )
    } else {
        (
            tokens.surface_container_high,
            tokens.outline_variant,
            if accent_text {
                tokens.primary
            } else {
                tokens.on_surface
            },
        )
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(14),
        fill,
        Stroke::new(1.0_f32, stroke_color),
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap(label.to_owned(), font_id, text_color);
    let pos = egui::pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(pos, galley, text_color);
    resp.on_hover_cursor(icon).on_hover_text(tooltip);
}

fn drag_test_track(ui: &mut egui::Ui, pos: &mut f32, height: f32, tokens: Md3Tokens) {
    let track_size = egui::vec2(200.0, height);
    let (track_rect, resp) = ui.allocate_exact_size(track_size, egui::Sense::click_and_drag());
    let thumb_w = 54.0_f32;
    let thumb_h = 22.0_f32;
    let min_center_x = track_rect.left() + 3.0 + thumb_w * 0.5;
    let max_center_x = track_rect.right() - 3.0 - thumb_w * 0.5;
    let span = (max_center_x - min_center_x).max(1.0);

    let dragging = resp.dragged();
    if dragging {
        if let Some(pointer_pos) = resp.interact_pointer_pos() {
            *pos = ((pointer_pos.x - min_center_x) / span).clamp(0.0, 1.0);
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else {
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if (*pos - 0.5).abs() > 0.005 {
            *pos += (0.5 - *pos) * 0.18;
            ui.ctx().request_repaint();
        } else {
            *pos = 0.5;
        }
    }

    let center_x = min_center_x + (*pos).clamp(0.0, 1.0) * span;
    let thumb_rect = egui::Rect::from_center_size(
        egui::pos2(center_x, track_rect.center().y),
        egui::vec2(thumb_w, thumb_h),
    );
    let (thumb_fill, thumb_stroke, thumb_text, label) = if dragging {
        (tokens.primary, tokens.primary, tokens.on_primary, "拖动中")
    } else if resp.hovered() {
        (
            tokens.primary_container,
            tokens.primary,
            tokens.on_primary_container,
            "按住拖",
        )
    } else {
        (
            tokens.surface,
            tokens.outline_variant,
            tokens.on_surface,
            "按住拖",
        )
    };

    let painter = ui.painter();
    painter.rect(
        track_rect,
        CornerRadius::same(14),
        tokens.surface_container_high,
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );
    painter.rect(
        thumb_rect,
        CornerRadius::same(11),
        thumb_fill,
        Stroke::new(1.0_f32, thumb_stroke),
        egui::StrokeKind::Inside,
    );
    let galley = painter.layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(11.0),
        thumb_text,
    );
    let text_pos = egui::pos2(
        thumb_rect.center().x - galley.size().x * 0.5,
        thumb_rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, thumb_text);
    resp.on_hover_text("按住滑块左右拖动即可触发拖动状态动效，松手自动回中");
}
