use cursor_core::{
    cursor_kind_assignment_key, load_raw_attachment_packs, AttachmentAnchor, AttachmentEntry,
    AttachmentLayer, AttachmentOffsetSpace, AttachmentProfile, MotionEventKind,
};
use eframe::egui;

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    chip_button, cursor_kind_label, dashed_collapsible_chip_box, dashed_collapsible_multi_chip_box,
    field_label, group_motions_by_source, outlined_action_button, page_heading,
    render_grouped_motion_chips, render_motion_params, section_caption, single_line_chip_button,
    slider_label, sub_tab_bar, sub_tab_bar_compact, MultiChipItem,
};
use crate::{
    AttachmentMotionTab, AttachmentPageTab, ButtonEventSubTab, ContextStateTab, SettingsApp,
};

fn slot_for_tabs(
    tab: AttachmentMotionTab,
    sub: ButtonEventSubTab,
    ctx: ContextStateTab,
) -> (&'static str, MotionEventKind, &'static str) {
    match tab {
        AttachmentMotionTab::Move => ("move", MotionEventKind::Move, "common.enable_move_anim"),
        AttachmentMotionTab::Left => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_left",
                MotionEventKind::DoubleClick,
                "common.enable_double_click_anim",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_left",
                MotionEventKind::LongPress,
                "common.enable_long_press_anim",
            ),
            _ => (
                "click_left",
                MotionEventKind::Click,
                "common.enable_click_anim",
            ),
        },
        AttachmentMotionTab::Right => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_right",
                MotionEventKind::DoubleClick,
                "common.enable_double_click_anim",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_right",
                MotionEventKind::LongPress,
                "common.enable_long_press_anim",
            ),
            _ => (
                "click_right",
                MotionEventKind::Click,
                "common.enable_click_anim",
            ),
        },
        AttachmentMotionTab::Middle => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_middle",
                MotionEventKind::DoubleClick,
                "common.enable_double_click_anim",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_middle",
                MotionEventKind::LongPress,
                "common.enable_long_press_anim",
            ),
            ButtonEventSubTab::Scroll => (
                "scroll",
                MotionEventKind::Scroll,
                "common.enable_scroll_anim",
            ),
            _ => (
                "click_middle",
                MotionEventKind::Click,
                "common.enable_click_anim",
            ),
        },
        AttachmentMotionTab::Context => {
            let slot = match ctx {
                ContextStateTab::Idle => "idle",
                ContextStateTab::Dragging => "dragging",
                ContextStateTab::TextSelecting => "text-selecting",
                ContextStateTab::HoverLink => "hover-link",
                ContextStateTab::Busy => "busy",
            };
            (slot, MotionEventKind::Context, "common.enable_context_anim")
        }
    }
}

impl SettingsApp {
    fn ensure_default_attachment_profile(&mut self) {
        if self.attachment_packs_dirty {
            self.attachment_packs =
                load_raw_attachment_packs(&self.config.enabled_attachment_packs);
        }
        if self.config.attachment_profiles.is_empty() {
            self.config
                .attachment_profiles
                .push(AttachmentProfile::empty_default());
        }
        // Repair any duplicate profile IDs already present in config.
        let mut seen_ids = std::collections::BTreeSet::new();
        for profile in &mut self.config.attachment_profiles {
            if profile.id.trim().is_empty() || !seen_ids.insert(profile.id.clone()) {
                let mut n = 1usize;
                let unique = loop {
                    let cand = format!("profile_{n}");
                    if !seen_ids.contains(&cand) {
                        break cand;
                    }
                    n += 1;
                };
                seen_ids.insert(unique.clone());
                profile.id = unique;
            }
        }
        if !self
            .config
            .attachment_profiles
            .iter()
            .any(|p| p.id == self.selected_attachment_profile_id)
        {
            self.selected_attachment_profile_id = self.config.attachment_profiles[0].id.clone();
            self.selected_attachment_entry_idx = 0;
        }
    }

    pub(crate) fn render_attachments(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.attachments"),
            tokens,
        );
        self.ensure_default_attachment_profile();

        sub_tab_bar(
            ui,
            &mut self.attachment_page_tab,
            &[
                (
                    AttachmentPageTab::Configure,
                    crate::i18n::t(self.config.language, "attachments.tab_configure"),
                ),
                (
                    AttachmentPageTab::Apply,
                    crate::i18n::t(self.config.language, "attachments.tab_apply"),
                ),
            ],
            tokens,
        );
        ui.add_space(10.0);

        let changed = match self.attachment_page_tab {
            AttachmentPageTab::Configure => self.render_attachments_configure_tab(ui, tokens),
            AttachmentPageTab::Apply => self.render_attachments_apply_tab(ui, tokens),
        };

        if changed {
            self.attachment_packs_dirty = true;
            self.dirty = true;
        }
    }

    fn render_attachments_configure_tab(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) -> bool {
        let mut changed = false;
        let mut delete_profile_id: Option<String> = None;

        // Profile selector card — mirrors the 「应用」tab's "选择要应用的配置" card.
        let can_delete = self.config.attachment_profiles.len() > 1;
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "attachments.select_profile_title"),
                crate::i18n::t(self.config.language, "attachments.select_profile_desc"),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                for profile in &self.config.attachment_profiles {
                    let selected = profile.id == self.selected_attachment_profile_id;
                    let resp = single_line_chip_button(ui, selected, &profile.name, tokens);
                    if resp.clicked() {
                        self.selected_attachment_profile_id = profile.id.clone();
                        self.selected_attachment_entry_idx = 0;
                    }
                    if can_delete {
                        let pid = profile.id.clone();
                        resp.context_menu(|ui| {
                            if ui
                                .button(crate::i18n::t(
                                    self.config.language,
                                    "attachments.delete_profile",
                                ))
                                .clicked()
                            {
                                delete_profile_id = Some(pid.clone());
                                ui.close_menu();
                            }
                        });
                    }
                }
                let button_size = egui::vec2(78.0, 28.0);
                if ui.available_size_before_wrap().x < button_size.x {
                    ui.end_row();
                }
                if outlined_action_button(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.new_profile"),
                    button_size,
                    14,
                    tokens,
                    true,
                )
                .clicked()
                {
                    let mut next_num = 1usize;
                    let id = loop {
                        let cand = format!("profile_{next_num}");
                        if !self.config.attachment_profiles.iter().any(|p| p.id == cand) {
                            break cand;
                        }
                        next_num += 1;
                    };
                    let mut new_profile = AttachmentProfile::empty_default();
                    new_profile.id = id.clone();
                    new_profile.name = crate::i18n::t_fmt(
                        self.config.language,
                        "attachments.new_profile_name",
                        &[("num", &next_num.to_string())],
                    );
                    self.config.attachment_profiles.push(new_profile);
                    self.selected_attachment_profile_id = id;
                    self.selected_attachment_entry_idx = 0;
                    changed = true;
                }
            });
        });
        ui.add_space(10.0);

        if let Some(pid) = delete_profile_id {
            self.config.attachment_profiles.retain(|p| p.id != pid);
            self.config.attachment_assignments.retain(|_, v| v != &pid);
            self.selected_attachment_profile_id = self.config.attachment_profiles[0].id.clone();
            self.selected_attachment_entry_idx = 0;
            changed = true;
        }

        let lang = self.config.language;
        let available_defs: Vec<(String, String, cursor_core::AttachmentMount)> = self
            .attachment_packs
            .iter()
            .flat_map(|p| {
                p.attachments
                    .iter()
                    .filter(|a| a.cursor.bitmap.is_none())
                    .map(move |a| {
                        (
                            a.id.clone(),
                            p.localized_attachment_label(a, lang).to_owned(),
                            a.mount,
                        )
                    })
            })
            .collect();

        // Card 1: Mount & geometry settings (full width, no preview card)
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "attachments.props_title"),
                crate::i18n::t(self.config.language, "attachments.props_desc"),
                tokens,
            );
            let Some(profile) = self
                .config
                .attachment_profiles
                .iter_mut()
                .find(|p| p.id == self.selected_attachment_profile_id)
            else {
                return;
            };

            ui.horizontal(|ui| {
                field_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.profile_name"),
                    tokens,
                );
                if ui.text_edit_singleline(&mut profile.name).changed() {
                    changed = true;
                }
            });
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "attachments.enable_profile"),
                crate::i18n::t(self.config.language, "attachments.enable_profile_desc"),
                &mut profile.enabled,
                tokens,
            ) {
                changed = true;
            }

            ui.add_space(8.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "attachments.attachment_entries"),
                tokens,
            );
            let mut remove_entry_idx: Option<usize> = None;
            let can_remove_entry = profile.entries.len() > 1;
            ui.horizontal_wrapped(|ui| {
                for (idx, entry) in profile.entries.iter().enumerate() {
                    let label = available_defs
                        .iter()
                        .find(|(id, _, _)| id == &entry.attachment_id)
                        .map(|(_, l, _)| format!("#{} {}", idx + 1, l))
                        .unwrap_or_else(|| format!("#{} {}", idx + 1, entry.attachment_id));
                    let resp = chip_button(
                        ui,
                        self.selected_attachment_entry_idx == idx,
                        &label,
                        tokens,
                    );
                    if resp.clicked() {
                        self.selected_attachment_entry_idx = idx;
                    }
                    if can_remove_entry {
                        resp.context_menu(|ui| {
                            if ui
                                .button(crate::i18n::t(
                                    self.config.language,
                                    "attachments.remove_attachment",
                                ))
                                .clicked()
                            {
                                remove_entry_idx = Some(idx);
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
            ui.add_space(6.0);
            slider_label(
                ui,
                crate::i18n::t(self.config.language, "attachments.add_entry_hint"),
                tokens,
            );
            ui.add_space(2.0);
            for (pack_idx, pack) in self.attachment_packs.iter().enumerate() {
                let pack_items: Vec<(usize, &str)> = pack
                    .attachments
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.cursor.bitmap.is_none())
                    .map(|(idx, a)| {
                        (
                            idx,
                            pack.localized_attachment_label(a, self.config.language),
                        )
                    })
                    .collect();
                if pack_items.is_empty() {
                    continue;
                }
                if let Some(clicked_att_idx) = dashed_collapsible_chip_box(
                    ui,
                    &format!("att_add_pack_{pack_idx}_{}", pack.name),
                    &pack_items,
                    None,
                    &pack.name,
                    tokens,
                ) {
                    if let Some(def) = pack.attachments.get(clicked_att_idx) {
                        profile.entries.push(AttachmentEntry {
                            attachment_id: def.id.clone(),
                            enabled: true,
                            mount: def.mount,
                            motion_bindings: Default::default(),
                        });
                        self.selected_attachment_entry_idx = profile.entries.len() - 1;
                        changed = true;
                    }
                }
                ui.add_space(4.0);
            }
            if let Some(idx) = remove_entry_idx {
                profile.entries.remove(idx);
                self.selected_attachment_entry_idx = self
                    .selected_attachment_entry_idx
                    .min(profile.entries.len() - 1);
                changed = true;
            }
            if self.selected_attachment_entry_idx >= profile.entries.len() {
                self.selected_attachment_entry_idx = 0;
            }

            let Some(entry) = profile.entries.get_mut(self.selected_attachment_entry_idx) else {
                return;
            };
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "attachments.enable_entry"),
                crate::i18n::t(self.config.language, "attachments.enable_entry_desc"),
                &mut entry.enabled,
                tokens,
            ) {
                changed = true;
            }

            ui.add_space(10.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "attachments.anchor"),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                if chip_button(
                    ui,
                    matches!(entry.mount.anchor, AttachmentAnchor::Hotspot),
                    crate::i18n::t(self.config.language, "attachments.anchor_hotspot"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.anchor = AttachmentAnchor::Hotspot;
                    changed = true;
                }
                if chip_button(
                    ui,
                    matches!(entry.mount.anchor, AttachmentAnchor::Center),
                    crate::i18n::t(self.config.language, "attachments.anchor_center"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.anchor = AttachmentAnchor::Center;
                    changed = true;
                }
                if chip_button(
                    ui,
                    matches!(entry.mount.anchor, AttachmentAnchor::Axis { .. }),
                    crate::i18n::t(self.config.language, "attachments.anchor_axis"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.anchor = AttachmentAnchor::Axis { t: 0.5 };
                    changed = true;
                }
            });
            if let AttachmentAnchor::Axis { mut t } = entry.mount.anchor {
                ui.horizontal(|ui| {
                    slider_label(
                        ui,
                        crate::i18n::t(self.config.language, "attachments.axis_t"),
                        tokens,
                    );
                    if ui
                        .add(egui::Slider::new(&mut t, 0.0..=1.0).fixed_decimals(2))
                        .changed()
                    {
                        entry.mount.anchor = AttachmentAnchor::Axis { t };
                        changed = true;
                    }
                });
            }

            ui.add_space(8.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "attachments.offset_scale"),
                tokens,
            );
            ui.horizontal(|ui| {
                slider_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.offset_x"),
                    tokens,
                );
                if ui
                    .add(egui::Slider::new(&mut entry.mount.offset[0], -32.0..=32.0).suffix(" u"))
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                slider_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.offset_y"),
                    tokens,
                );
                if ui
                    .add(egui::Slider::new(&mut entry.mount.offset[1], -32.0..=32.0).suffix(" u"))
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                slider_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.rotation"),
                    tokens,
                );
                if ui
                    .add(
                        egui::Slider::new(&mut entry.mount.rotation_deg, -180.0..=180.0)
                            .suffix("°"),
                    )
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                slider_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.scale"),
                    tokens,
                );
                if ui
                    .add(
                        egui::Slider::new(&mut entry.mount.scale, 0.25..=2.5)
                            .fixed_decimals(2)
                            .suffix("x"),
                    )
                    .changed()
                {
                    changed = true;
                }
            });

            ui.add_space(6.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "attachments.space_layer"),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                if chip_button(
                    ui,
                    entry.mount.offset_space == AttachmentOffsetSpace::Cursor,
                    crate::i18n::t(self.config.language, "attachments.space_cursor"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.offset_space = AttachmentOffsetSpace::Cursor;
                    changed = true;
                }
                if chip_button(
                    ui,
                    entry.mount.offset_space == AttachmentOffsetSpace::Screen,
                    crate::i18n::t(self.config.language, "attachments.space_screen"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.offset_space = AttachmentOffsetSpace::Screen;
                    changed = true;
                }
                if chip_button(
                    ui,
                    entry.mount.layer == AttachmentLayer::Behind,
                    crate::i18n::t(self.config.language, "attachments.layer_behind"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.layer = AttachmentLayer::Behind;
                    changed = true;
                }
                if chip_button(
                    ui,
                    entry.mount.layer == AttachmentLayer::Front,
                    crate::i18n::t(self.config.language, "attachments.layer_front"),
                    tokens,
                )
                .clicked()
                {
                    entry.mount.layer = AttachmentLayer::Front;
                    changed = true;
                }
            });
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "attachments.rotate_with_cursor"),
                crate::i18n::t(self.config.language, "attachments.follow_rotation_desc"),
                &mut entry.mount.follow_rotation,
                tokens,
            ) {
                changed = true;
            }
        });

        ui.add_space(12.0);

        // Card 2: Event-driven motion bindings mirroring 事件动画 (buttons.rs)
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "attachments.motion_title"),
                crate::i18n::t(self.config.language, "attachments.motion_desc"),
                tokens,
            );
            sub_tab_bar(
                ui,
                &mut self.attachment_motion_tab,
                &[
                    (
                        AttachmentMotionTab::Move,
                        crate::i18n::t(self.config.language, "common.tab_move"),
                    ),
                    (
                        AttachmentMotionTab::Left,
                        crate::i18n::t(self.config.language, "common.tab_left"),
                    ),
                    (
                        AttachmentMotionTab::Right,
                        crate::i18n::t(self.config.language, "common.tab_right"),
                    ),
                    (
                        AttachmentMotionTab::Middle,
                        crate::i18n::t(self.config.language, "common.tab_middle"),
                    ),
                    (
                        AttachmentMotionTab::Context,
                        crate::i18n::t(self.config.language, "common.tab_context"),
                    ),
                ],
                tokens,
            );
            ui.add_space(8.0);

            if self.attachment_motion_tab != AttachmentMotionTab::Middle
                && self.attachment_event_sub_tab == ButtonEventSubTab::Scroll
            {
                self.attachment_event_sub_tab = ButtonEventSubTab::Click;
            }
            match self.attachment_motion_tab {
                AttachmentMotionTab::Move => {}
                AttachmentMotionTab::Context => {
                    sub_tab_bar_compact(
                        ui,
                        &mut self.attachment_context_tab,
                        &[
                            (
                                ContextStateTab::Idle,
                                crate::i18n::t(self.config.language, "attachments.state_idle"),
                            ),
                            (
                                ContextStateTab::Dragging,
                                crate::i18n::t(self.config.language, "attachments.state_dragging"),
                            ),
                            (
                                ContextStateTab::TextSelecting,
                                crate::i18n::t(
                                    self.config.language,
                                    "attachments.state_text_selecting",
                                ),
                            ),
                            (
                                ContextStateTab::HoverLink,
                                crate::i18n::t(
                                    self.config.language,
                                    "attachments.state_hover_link",
                                ),
                            ),
                            (
                                ContextStateTab::Busy,
                                crate::i18n::t(self.config.language, "attachments.state_busy"),
                            ),
                        ],
                        tokens,
                    );
                    ui.add_space(8.0);
                }
                _ => {
                    let sub_items: &[(ButtonEventSubTab, &str)] = if self.attachment_motion_tab
                        == AttachmentMotionTab::Middle
                    {
                        &[
                            (
                                ButtonEventSubTab::Click,
                                crate::i18n::t(self.config.language, "common.subtab_click"),
                            ),
                            (
                                ButtonEventSubTab::DoubleClick,
                                crate::i18n::t(self.config.language, "common.subtab_double_click"),
                            ),
                            (
                                ButtonEventSubTab::LongPress,
                                crate::i18n::t(self.config.language, "common.subtab_long_press"),
                            ),
                            (
                                ButtonEventSubTab::Scroll,
                                crate::i18n::t(self.config.language, "common.subtab_scroll"),
                            ),
                        ]
                    } else {
                        &[
                            (
                                ButtonEventSubTab::Click,
                                crate::i18n::t(self.config.language, "common.subtab_click"),
                            ),
                            (
                                ButtonEventSubTab::DoubleClick,
                                crate::i18n::t(self.config.language, "common.subtab_double_click"),
                            ),
                            (
                                ButtonEventSubTab::LongPress,
                                crate::i18n::t(self.config.language, "common.subtab_long_press"),
                            ),
                        ]
                    };
                    sub_tab_bar_compact(ui, &mut self.attachment_event_sub_tab, sub_items, tokens);
                    ui.add_space(8.0);
                }
            }

            let (slot, event_kind, enable_label) = slot_for_tabs(
                self.attachment_motion_tab,
                self.attachment_event_sub_tab,
                self.attachment_context_tab,
            );
            let grouped = group_motions_by_source(&self.motion_registry, event_kind);
            let profile_id = self.selected_attachment_profile_id.clone();
            let entry_idx = self.selected_attachment_entry_idx;

            let Some(mut selected_id) = self
                .config
                .attachment_profiles
                .iter()
                .find(|p| p.id == profile_id)
                .and_then(|p| p.entries.get(entry_idx))
                .map(|entry| {
                    entry
                        .motion_bindings
                        .get(slot)
                        .cloned()
                        .filter(|id| !id.trim().is_empty())
                })
            else {
                return;
            };

            let mut enabled = selected_id.is_some();
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, enable_label),
                "",
                &mut enabled,
                tokens,
            ) {
                if enabled {
                    let default_id = grouped
                        .first()
                        .and_then(|(_, ms)| ms.first())
                        .map(|m| m.id.clone());
                    selected_id = default_id;
                } else {
                    selected_id = None;
                }
                if let Some(entry) = self
                    .config
                    .attachment_profiles
                    .iter_mut()
                    .find(|p| p.id == profile_id)
                    .and_then(|p| p.entries.get_mut(entry_idx))
                {
                    if let Some(chosen_id) = selected_id.clone() {
                        entry.motion_bindings.insert(slot.to_owned(), chosen_id);
                    } else {
                        entry.motion_bindings.remove(slot);
                    }
                    changed = true;
                }
            }
            if !enabled {
                return;
            }
            ui.add_space(4.0);

            if render_grouped_motion_chips(
                ui,
                &format!("att_motion_chips_{profile_id}_{entry_idx}_{slot}"),
                &grouped,
                &mut selected_id,
                None,
                tokens,
            ) {
                if let Some(entry) = self
                    .config
                    .attachment_profiles
                    .iter_mut()
                    .find(|p| p.id == profile_id)
                    .and_then(|p| p.entries.get_mut(entry_idx))
                {
                    if let Some(chosen_id) = selected_id.clone() {
                        entry.motion_bindings.insert(slot.to_owned(), chosen_id);
                    } else {
                        entry.motion_bindings.remove(slot);
                    }
                    changed = true;
                }
            }

            if let Some(motion) = selected_id
                .as_deref()
                .and_then(|id| self.motion_registry.get(id))
            {
                if motion.operator.is_none()
                    || !motion.params.is_empty()
                    || !motion.presets.is_empty()
                {
                    changed |= render_motion_params(
                        ui,
                        &format!("att_{profile_id}_{entry_idx}_{slot}"),
                        motion,
                        &mut self.config,
                        tokens,
                    );
                }
            }
            if self.attachment_motion_tab == AttachmentMotionTab::Context {
                self.render_context_test_strip_for(ui, self.attachment_context_tab, tokens);
            }
        });

        changed
    }

    #[cfg(windows)]
    fn available_fingerprint_targets(&self) -> Vec<(String, String)> {
        self.fp_config
            .custom
            .iter()
            .map(|entry| {
                let key =
                    cursor_core::fingerprint_assignment_key(&format!("{:016x}", entry.exact_hash));
                let short_hash = format!("0x{:08x}", entry.exact_hash & 0xffff_ffff);
                let label = if entry.label.trim().is_empty() {
                    short_hash
                } else {
                    format!("{} ({short_hash})", entry.label.trim())
                };
                (key, label)
            })
            .collect()
    }

    #[cfg(not(windows))]
    fn available_fingerprint_targets(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn render_attachments_apply_tab(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) -> bool {
        let mut changed = false;

        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "attachments.apply_select_profile_title",
                ),
                crate::i18n::t(
                    self.config.language,
                    "attachments.apply_select_profile_desc",
                ),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                for profile in &self.config.attachment_profiles {
                    let selected = profile.id == self.selected_attachment_profile_id;
                    if single_line_chip_button(ui, selected, &profile.name, tokens).clicked() {
                        self.selected_attachment_profile_id = profile.id.clone();
                    }
                }
            });
        });

        ui.add_space(12.0);

        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "attachments.apply_targets_title"),
                crate::i18n::t(self.config.language, "attachments.apply_targets_desc"),
                tokens,
            );

            let current_pid = self.selected_attachment_profile_id.clone();
            let available_fps = self.available_fingerprint_targets();
            let fp_label_for = |key: &str| -> String {
                available_fps
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, l)| l.clone())
                    .unwrap_or_else(|| key.to_owned())
            };

            let grouped_kinds = self
                .preview_renderer
                .grouped_cursor_kinds(self.config.theme);
            let mut targets: Vec<(String, String)> = Vec::new();
            let mut seen_keys = std::collections::BTreeSet::new();
            let mut cursor_groups: Vec<(String, Vec<(String, String)>)> = Vec::new();
            for (source, kinds) in &grouped_kinds {
                let mut entries: Vec<(String, String)> = Vec::new();
                for &kind in kinds {
                    let key = cursor_kind_assignment_key(kind);
                    let label = cursor_kind_label(kind).to_owned();
                    if seen_keys.insert(key.clone()) {
                        targets.push((key.clone(), label.clone()));
                        entries.push((key, label));
                    }
                }
                if !entries.is_empty() {
                    cursor_groups.push((source.clone(), entries));
                }
            }
            let mut fp_entries: Vec<(String, String)> = Vec::new();
            for (fp_key, fp_label) in &available_fps {
                if seen_keys.insert(fp_key.clone()) {
                    targets.push((fp_key.clone(), fp_label.clone()));
                    fp_entries.push((fp_key.clone(), fp_label.clone()));
                }
            }
            for key in self.config.attachment_assignments.keys() {
                if key.starts_with("fp:") && seen_keys.insert(key.clone()) {
                    let label = fp_label_for(key);
                    targets.push((key.clone(), label.clone()));
                    fp_entries.push((key.clone(), label));
                }
            }

            let assignments = &self.config.attachment_assignments;
            let profiles = &self.config.attachment_profiles;
            let build_chip_items =
                |entries: &[(String, String)]| -> Vec<(String, bool, bool, Option<String>)> {
                    entries
                        .iter()
                        .map(|(key, _)| {
                            let owner_id = assignments
                                .get(key)
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty());
                            let is_mine = owner_id == Some(current_pid.as_str());
                            let other_owner_name = owner_id
                                .filter(|id| *id != current_pid.as_str())
                                .and_then(|id| {
                                    profiles
                                        .iter()
                                        .find(|p| p.id == id)
                                        .map(|p| p.name.as_str())
                                });
                            let occupied_by_other = other_owner_name.is_some();
                            let hint = other_owner_name.map(|n| {
                                crate::i18n::t_fmt(
                                    self.config.language,
                                    "attachments.owned_by_other",
                                    &[("name", n)],
                                )
                            });
                            (key.clone(), is_mine, !occupied_by_other, hint)
                        })
                        .collect()
                };

            let mut toggle_key: Option<(String, bool)> = None;
            let mut remove_fp: Option<String> = None;

            for (source, entries) in &cursor_groups {
                let meta = build_chip_items(entries);
                let items: Vec<MultiChipItem<'_>> = entries
                    .iter()
                    .zip(meta.iter())
                    .map(|((_, label), (_, selected, enabled, hint))| MultiChipItem {
                        label: label.as_str(),
                        selected: *selected,
                        enabled: *enabled,
                        disabled_hint: hint.clone(),
                    })
                    .collect();
                let (clicked, _) = dashed_collapsible_multi_chip_box(
                    ui,
                    &format!("att_apply_cursor_group_{source}"),
                    &items,
                    &crate::i18n::t_fmt(
                        self.config.language,
                        "common.source_label",
                        &[("source", source)],
                    ),
                    tokens,
                );
                if let Some(idx) = clicked {
                    toggle_key = Some((meta[idx].0.clone(), meta[idx].1));
                }
                ui.add_space(6.0);
            }

            if fp_entries.is_empty() {
                slider_label(
                    ui,
                    crate::i18n::t(self.config.language, "attachments.no_custom_fingerprints"),
                    tokens,
                );
            } else {
                let meta = build_chip_items(&fp_entries);
                let items: Vec<MultiChipItem<'_>> = fp_entries
                    .iter()
                    .zip(meta.iter())
                    .map(|((_, label), (_, selected, enabled, hint))| MultiChipItem {
                        label: label.as_str(),
                        selected: *selected,
                        enabled: *enabled,
                        disabled_hint: hint.clone(),
                    })
                    .collect();
                let (clicked, right_clicked) = dashed_collapsible_multi_chip_box(
                    ui,
                    "att_apply_custom_fingerprints",
                    &items,
                    crate::i18n::t(
                        self.config.language,
                        "attachments.custom_fingerprints_unbind_hint",
                    ),
                    tokens,
                );
                if let Some(idx) = clicked {
                    toggle_key = Some((meta[idx].0.clone(), meta[idx].1));
                }
                if let Some(idx) = right_clicked {
                    if meta[idx].2 {
                        remove_fp = Some(meta[idx].0.clone());
                    }
                }
            }

            if let Some((key, is_mine)) = toggle_key {
                if is_mine {
                    self.config.attachment_assignments.remove(&key);
                } else {
                    self.config
                        .attachment_assignments
                        .insert(key, current_pid.clone());
                }
                changed = true;
            }
            if let Some(fk) = remove_fp {
                self.config.attachment_assignments.remove(&fk);
                changed = true;
            }

            ui.add_space(10.0);
            let can_select_all = targets.iter().any(|(key, _)| {
                self.config
                    .attachment_assignments
                    .get(key)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .is_none()
            });
            let can_clear_current = targets.iter().any(|(key, _)| {
                self.config
                    .attachment_assignments
                    .get(key)
                    .map(|s| s.trim())
                    == Some(current_pid.as_str())
            });
            ui.horizontal_wrapped(|ui| {
                if outlined_action_button(
                    ui,
                    crate::i18n::t(self.config.language, "common.select_all"),
                    egui::vec2(72.0, 30.0),
                    15,
                    tokens,
                    can_select_all,
                )
                .clicked()
                {
                    for (key, _) in &targets {
                        let occupied = self
                            .config
                            .attachment_assignments
                            .get(key)
                            .map(|s| s.trim())
                            .is_some_and(|s| !s.is_empty());
                        if !occupied {
                            self.config
                                .attachment_assignments
                                .insert(key.clone(), current_pid.clone());
                            changed = true;
                        }
                    }
                }
                if outlined_action_button(
                    ui,
                    crate::i18n::t(self.config.language, "common.clear_current"),
                    egui::vec2(84.0, 30.0),
                    15,
                    tokens,
                    can_clear_current,
                )
                .clicked()
                {
                    let to_remove: Vec<String> = targets
                        .iter()
                        .filter_map(|(key, _)| {
                            let is_mine = self
                                .config
                                .attachment_assignments
                                .get(key)
                                .map(|s| s.trim())
                                == Some(current_pid.as_str());
                            is_mine.then(|| key.clone())
                        })
                        .collect();
                    for key in to_remove {
                        self.config.attachment_assignments.remove(&key);
                    }
                    changed = true;
                }
            });
        });

        ui.add_space(12.0);

        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "attachments.transition_title"),
                crate::i18n::t(self.config.language, "attachments.transition_desc"),
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "attachments.enable_attachment_transitions",
                ),
                crate::i18n::t(self.config.language, "attachments.transition_switch_desc"),
                &mut self.config.attachment_switch_enabled,
                tokens,
            ) {
                changed = true;
            }
            ui.add_enabled_ui(self.config.attachment_switch_enabled, |ui| {
                ui.add_space(6.0);
                let switch_groups =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Switch);
                let mut selected_switch = self.config.attachment_switch_motion.clone();
                if render_grouped_motion_chips(
                    ui,
                    "att_switch_motion_chips",
                    &switch_groups,
                    &mut selected_switch,
                    Some(crate::i18n::t(
                        self.config.language,
                        "attachments.default_transition",
                    )),
                    tokens,
                ) {
                    self.config.attachment_switch_motion = selected_switch.clone();
                    changed = true;
                }
                if let Some(motion) = selected_switch
                    .as_deref()
                    .and_then(|id| self.motion_registry.get(id))
                {
                    if motion.operator.is_none()
                        || !motion.params.is_empty()
                        || !motion.presets.is_empty()
                    {
                        changed |= render_motion_params(
                            ui,
                            "att_switch",
                            motion,
                            &mut self.config,
                            tokens,
                        );
                    }
                }
            });
        });

        changed
    }
}
