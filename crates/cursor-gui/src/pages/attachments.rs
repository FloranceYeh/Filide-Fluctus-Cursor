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
        AttachmentMotionTab::Move => ("move", MotionEventKind::Move, "启用移动动画"),
        AttachmentMotionTab::Left => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_left",
                MotionEventKind::DoubleClick,
                "启用双击动画",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_left",
                MotionEventKind::LongPress,
                "启用长按动画",
            ),
            _ => ("click_left", MotionEventKind::Click, "启用点击动画"),
        },
        AttachmentMotionTab::Right => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_right",
                MotionEventKind::DoubleClick,
                "启用双击动画",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_right",
                MotionEventKind::LongPress,
                "启用长按动画",
            ),
            _ => ("click_right", MotionEventKind::Click, "启用点击动画"),
        },
        AttachmentMotionTab::Middle => match sub {
            ButtonEventSubTab::DoubleClick => (
                "double_click_middle",
                MotionEventKind::DoubleClick,
                "启用双击动画",
            ),
            ButtonEventSubTab::LongPress => (
                "long_press_middle",
                MotionEventKind::LongPress,
                "启用长按动画",
            ),
            ButtonEventSubTab::Scroll => ("scroll", MotionEventKind::Scroll, "启用滚轮动画"),
            _ => ("click_middle", MotionEventKind::Click, "启用点击动画"),
        },
        AttachmentMotionTab::Context => {
            let slot = match ctx {
                ContextStateTab::Idle => "idle",
                ContextStateTab::Dragging => "dragging",
                ContextStateTab::TextSelecting => "text-selecting",
                ContextStateTab::HoverLink => "hover-link",
                ContextStateTab::Busy => "busy",
            };
            (slot, MotionEventKind::Context, "启用状态动画")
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
            crate::i18n::tr(self.config.language, "挂件设置", "Attachments"),
            tokens,
        );
        self.ensure_default_attachment_profile();

        sub_tab_bar(
            ui,
            &mut self.attachment_page_tab,
            &[
                (AttachmentPageTab::Configure, "配置"),
                (AttachmentPageTab::Apply, "应用"),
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
                "选择要修改的配置",
                "在本页直接修改选中配置的内容；右键标签可删除该配置",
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
                                .button(crate::i18n::tr(
                                    self.config.language,
                                    "删除此配置",
                                    "Delete Profile",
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
                if outlined_action_button(ui, "新建配置", button_size, 14, tokens, true).clicked()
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
                    new_profile.name = format!("挂件配置 {next_num}");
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

        let available_defs: Vec<(String, String, cursor_core::AttachmentMount)> = self
            .attachment_packs
            .iter()
            .flat_map(|p| p.attachments.iter())
            .filter(|a| a.cursor.bitmap.is_none())
            .map(|a| (a.id.clone(), a.display_name().to_owned(), a.mount))
            .collect();

        // Card 1: Mount & geometry settings (full width, no preview card)
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                "挂件位置与属性",
                "设置锚点、偏移、旋转、定位空间与层级",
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
                    crate::i18n::tr(self.config.language, "配置名称", "Profile Name"),
                    tokens,
                );
                if ui.text_edit_singleline(&mut profile.name).changed() {
                    changed = true;
                }
            });
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::tr(self.config.language, "启用此配置", "Enable Profile"),
                "关闭后所有应用此配置的光标不显示挂件",
                &mut profile.enabled,
                tokens,
            ) {
                changed = true;
            }

            ui.add_space(8.0);
            field_label(
                ui,
                crate::i18n::tr(self.config.language, "挂件条目", "Attachment Entries"),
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
                                .button(crate::i18n::tr(
                                    self.config.language,
                                    "移除此挂件",
                                    "Remove Attachment",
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
            slider_label(ui, "点击挂件添加到当前配置（按挂件包分组）", tokens);
            ui.add_space(2.0);
            for (pack_idx, pack) in self.attachment_packs.iter().enumerate() {
                let pack_items: Vec<(usize, &str)> = pack
                    .attachments
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.cursor.bitmap.is_none())
                    .map(|(idx, a)| (idx, a.display_name()))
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
                crate::i18n::tr(self.config.language, "启用此条目", "Enable Entry"),
                "可单独开关配置中的某一个挂件",
                &mut entry.enabled,
                tokens,
            ) {
                changed = true;
            }

            ui.add_space(10.0);
            field_label(
                ui,
                crate::i18n::tr(self.config.language, "锚点", "Anchor"),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                if chip_button(
                    ui,
                    matches!(entry.mount.anchor, AttachmentAnchor::Hotspot),
                    "热点",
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
                    "中心",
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
                    "中轴",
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
                    slider_label(ui, "中轴 t", tokens);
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
                crate::i18n::tr(self.config.language, "位置偏移与大小", "Offset & Scale"),
                tokens,
            );
            ui.horizontal(|ui| {
                slider_label(ui, "X 偏移", tokens);
                if ui
                    .add(egui::Slider::new(&mut entry.mount.offset[0], -32.0..=32.0).suffix(" u"))
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                slider_label(ui, "Y 偏移", tokens);
                if ui
                    .add(egui::Slider::new(&mut entry.mount.offset[1], -32.0..=32.0).suffix(" u"))
                    .changed()
                {
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                slider_label(ui, "旋转角度", tokens);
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
                slider_label(ui, "大小缩放", tokens);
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
                crate::i18n::tr(self.config.language, "定位空间与层级", "Space & Layer"),
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                if chip_button(
                    ui,
                    entry.mount.offset_space == AttachmentOffsetSpace::Cursor,
                    "光标空间",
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
                    "屏幕空间",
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
                    "后方",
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
                    "前方",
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
                crate::i18n::tr(self.config.language, "随光标一起旋转", "Rotate with Cursor"),
                "开启后跟随主光标旋转；关闭后保持正立（适合文字角标）",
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
                "挂件动效",
                "复用主光标动效系统（切换动画统一在「应用」标签页配置）",
                tokens,
            );
            sub_tab_bar(
                ui,
                &mut self.attachment_motion_tab,
                &[
                    (AttachmentMotionTab::Move, "移动"),
                    (AttachmentMotionTab::Left, "左键"),
                    (AttachmentMotionTab::Right, "右键"),
                    (AttachmentMotionTab::Middle, "中键"),
                    (AttachmentMotionTab::Context, "状态动画"),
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
                            (ContextStateTab::Idle, "闲置"),
                            (ContextStateTab::Dragging, "拖拽"),
                            (ContextStateTab::TextSelecting, "文本选择"),
                            (ContextStateTab::HoverLink, "悬停链接"),
                            (ContextStateTab::Busy, "忙碌"),
                        ],
                        tokens,
                    );
                    ui.add_space(8.0);
                }
                _ => {
                    let sub_items: &[(ButtonEventSubTab, &str)] =
                        if self.attachment_motion_tab == AttachmentMotionTab::Middle {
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
            if md3_switch_row(ui, enable_label, "", &mut enabled, tokens) {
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
                "选择要应用的配置",
                "先选中一套配置，再直接点击下方标签即可启用或取消；已被其他配置占用的标签会置灰",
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
                "应用到光标与指纹",
                "点击标签直接启用/取消当前配置；已被其他配置选中的标签无法重复选择",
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
                            let hint = other_owner_name.map(|n| format!("已被「{n}」占用"));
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
                    &format!("来源：{source}"),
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
                    "自定义指纹：暂无可绑定的指纹映射（请先在「指纹映射」页面添加）",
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
                    "自定义指纹（右键可解绑）",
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
                    "全选",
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
                    "清空当前",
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
                "挂件切换动画",
                "在不同挂件配置之间切换时统一使用此过渡动画，避免两边配置冲突",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::tr(
                    self.config.language,
                    "启用挂件切换过渡",
                    "Enable Attachment Transitions",
                ),
                "切换不同挂件配置时播放统一过渡动画",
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
                    Some("默认过渡"),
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
