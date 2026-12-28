use std::path::Path;

use cursor_core::{MotionEventKind, ThemeVariant};
use eframe::egui::{self, CornerRadius};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens, PackBadgeColors};
use crate::pack_io::{
    apply_packs_to_renderer_gui, enable_motion_pack, import_motion_pack_file,
    load_motion_registry_paths_for_gui, scan_motion_packs_dir, scan_packs_dir,
};
use crate::seed_color_picker;
use crate::widgets::{
    chip_button, field_label, pack_chip_button, page_heading, section_caption, slider_label,
};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn render_appearance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "主题与拓展", tokens);
        let capabilities = self.services.capabilities();

        md3_card(ui, tokens, |ui| {
            section_caption(ui, "主题与拓展", tokens);
            field_label(ui, "主题模式", tokens);
            ui.horizontal(|ui| {
                for (variant, label) in [
                    (ThemeVariant::Light, "浅色 Light"),
                    (ThemeVariant::Dark, "深色 Dark"),
                ] {
                    if chip_button(ui, self.config.theme == variant, label, tokens).clicked()
                        && self.config.theme != variant
                    {
                        self.config.theme = variant;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("光标主题色种子");
                if seed_color_picker::show(ui, &mut self.config.cursor_seed_color) {
                    self.dirty = true;
                    self.static_sync_prompt_visible = true;
                }
                let [red, green, blue] = self.config.cursor_seed_color;
                ui.label(
                    egui::RichText::new(format!("#{red:02X}{green:02X}{blue:02X}"))
                        .monospace()
                        .color(tokens.on_surface_variant),
                );
                if chip_button(ui, false, "恢复默认", tokens).clicked() {
                    let default_seed = self.preview_renderer.pack_default_seed();
                    if self.config.cursor_seed_color != default_seed {
                        self.config.cursor_seed_color = default_seed;
                        self.dirty = true;
                        self.static_sync_prompt_visible = true;
                    }
                }
            });
            ui.label(
                egui::RichText::new("按种子色生成深浅色阶，红色警示色保持不变")
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field_label(ui, "光标包 (.ffcpack)", tokens);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(ui, false, "打开目录", tokens).clicked() {
                        self.open_packs_folder();
                    }
                    if chip_button(ui, false, "刷新", tokens).clicked() {
                        self.installed_packs = scan_packs_dir(&self.packs_dir);
                        self.status_text = format!(
                            "已刷新光标包列表（共 {} 个外部包）",
                            self.installed_packs.len()
                        );
                    }
                    if chip_button(ui, false, "导入光标包", tokens).clicked() {
                        if let Some(selected) =
                            self.pick_file(cursor_platform::FileDialogKind::CursorPack)
                        {
                            self.import_and_activate_pack(&selected);
                        } else {
                            self.status_text =
                                "已取消导入，也可直接将 .ffcpack 放入光标包目录后点击「刷新」"
                                    .to_owned();
                        }
                    }
                });
            });

            // Built-in pack + scanned packs from packs_dir
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_selected = self.config.active_cursor_pack_paths().is_empty();
                if pack_chip_button(ui, true, "Filide Cursor（内置底包）", PackBadgeColors::cursor(self.config.theme))
                    .on_hover_text("始终作为最底层兜底；点击可清空所有已启用的外部光标包")
                    .clicked()
                    && !builtin_selected
                {
                    self.config.enabled_cursor_packs.clear();
                    self.config.pack_path = None;
                    self.status_text = apply_packs_to_renderer_gui(&mut self.preview_renderer, &[]);
                    self.dirty = true;
                }

                let packs_snapshot = self.installed_packs.clone();
                let mut delete_cursor: Option<(std::path::PathBuf, String)> = None;
                for entry in packs_snapshot {
                    let Some(entry_path) = entry.path else {
                        continue;
                    };
                    let entry_path_str = entry_path.to_string_lossy().into_owned();
                    let is_selected = self
                        .config
                        .active_cursor_pack_paths()
                        .iter()
                        .any(|p| p == &entry_path_str);
                    let label = if entry.error.is_some() {
                        format!("{}（无效）", entry.name)
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = pack_chip_button(ui, is_selected, &label, PackBadgeColors::cursor(self.config.theme));
                    if let Some(err) = entry.error {
                        let resp = btn.on_hover_text(format!("解析失败：{err}\n右键可删除"));
                        resp.context_menu(|ui| {
                            if ui.button("删除此光标包").clicked() {
                                delete_cursor = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                    } else {
                        let seed_tag = if entry.supports_seed {
                            "支持种子色"
                        } else {
                            "固定配色"
                        };
                        let resp = btn.on_hover_text(format!(
                            "{seed_tag}{}\n点击启用/停用（靠后覆盖靠前）· 右键可删除\n{entry_path_str}",
                            crate::marketplace::min_version_warning(
                                entry.min_ffc_version.as_deref(),
                                env!("CARGO_PKG_VERSION"),
                            )
                            .map(|w| format!("\n⚠ {w}"))
                            .unwrap_or_default()
                        ));
                        resp.context_menu(|ui| {
                            if ui.button("删除此光标包").clicked() {
                                delete_cursor = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                        if resp.clicked() {
                            let mut list = self.config.active_cursor_pack_paths();
                            if let Some(pos) = list.iter().position(|p| p == &entry_path_str) {
                                list.remove(pos);
                            } else {
                                list.push(entry_path_str.clone());
                            }
                            self.config.enabled_cursor_packs = list;
                            self.config.pack_path =
                                self.config.enabled_cursor_packs.last().cloned();
                            let active = self.config.active_cursor_pack_paths();
                            self.status_text =
                                apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                            self.dirty = true;
                        }
                    }
                }
                if let Some((del_path, del_name)) = delete_cursor {
                    let del_str = del_path.to_string_lossy().into_owned();
                    match std::fs::remove_file(&del_path) {
                        Ok(()) => {
                            let mut list = self.config.active_cursor_pack_paths();
                            list.retain(|p| p != &del_str);
                            self.config.enabled_cursor_packs = list;
                            self.config.pack_path =
                                self.config.enabled_cursor_packs.last().cloned();
                            let active = self.config.active_cursor_pack_paths();
                            let _ =
                                apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                            self.installed_packs = scan_packs_dir(&self.packs_dir);
                            self.status_text = format!("已删除光标包：{del_name}");
                            self.dirty = true;
                        }
                        Err(err) => {
                            self.status_text = format!("删除光标包失败：{err}");
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let seed_hint = if self.preview_renderer.pack_supports_seed() {
                "支持种子色"
            } else {
                "固定配色"
            };
            let (native_n, ext_n) = self
                .preview_renderer
                .effective_cursor_counts(self.config.theme);
            let active_pack = self.preview_renderer.active_pack();
            let pack_count = 1 + self.config.active_cursor_pack_paths().len();
            let loaded_label = if pack_count > 1 {
                format!(
                    "当前加载：{pack_count} 个光标包（顶层：{} v{} · {seed_hint} · 原生 {native_n} · 拓展 {ext_n}）",
                    active_pack.name, active_pack.version
                )
            } else {
                format!(
                    "当前加载：{} v{}（{seed_hint} · 原生 {native_n} · 拓展 {ext_n}）",
                    active_pack.name, active_pack.version
                )
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(loaded_label)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field_label(ui, "动效包 (.ffmpack)", tokens);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(ui, false, "打开目录", tokens).clicked() {
                        self.open_packs_folder();
                    }
                    if chip_button(ui, false, "刷新", tokens).clicked() {
                        self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                        self.status_text = format!(
                            "已刷新动效包列表（共 {} 个外部包）",
                            self.installed_motion_packs.len()
                        );
                    }
                    if chip_button(ui, false, "导入动效包", tokens).clicked() {
                        if let Some(selected) =
                            self.pick_file(cursor_platform::FileDialogKind::MotionPack)
                        {
                            match import_motion_pack_file(&selected, &self.packs_dir) {
                                Ok((dest, pack)) => {
                                    let dest_str = dest.to_string_lossy().into_owned();
                                    enable_motion_pack(&mut self.config, dest_str);
                                    self.installed_motion_packs =
                                        scan_motion_packs_dir(&self.packs_dir);
                                    let (reg, _) = load_motion_registry_paths_for_gui(
                                        &self.config.active_motion_pack_paths(),
                                    );
                                    self.motion_registry = reg;
                                    self.status_text = if let Some(warn) =
                                        crate::marketplace::min_version_warning(
                                            pack.min_ffc_version.as_deref(),
                                            env!("CARGO_PKG_VERSION"),
                                        ) {
                                        format!(
                                            "已导入并启用动效包：{}（{} 个动效）；⚠ {warn}",
                                            pack.name,
                                            pack.motions.len()
                                        )
                                    } else {
                                        format!(
                                            "已导入并启用动效包：{}（{} 个动效）",
                                            pack.name,
                                            pack.motions.len()
                                        )
                                    };
                                    self.dirty = true;
                                }
                                Err(err) => {
                                    self.status_text = format!("动效包导入失败：{err}");
                                }
                            }
                        } else {
                            self.status_text =
                                "已取消导入，也可直接将 .ffmpack 放入光标包目录后点击「刷新」"
                                    .to_owned();
                        }
                    }
                });
            });

            // Built-in motion pack + scanned .ffmpack packs from packs_dir
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_motion_selected = self.config.active_motion_pack_paths().is_empty();
                if pack_chip_button(ui, true, "Fluctus Motion（内置底包）", PackBadgeColors::motion(self.config.theme))
                    .on_hover_text("始终作为最底层兜底；点击可清空所有已启用的外部动效包")
                    .clicked()
                    && !builtin_motion_selected
                {
                    self.config.enabled_motion_packs.clear();
                    self.config.motion_pack_path = None;
                    let (reg, msg) = load_motion_registry_paths_for_gui(&[]);
                    self.motion_registry = reg;
                    self.status_text = msg;
                    self.dirty = true;
                }

                let motion_packs_snapshot = self.installed_motion_packs.clone();
                let mut delete_motion: Option<(std::path::PathBuf, String)> = None;
                for entry in motion_packs_snapshot {
                    let Some(entry_path) = entry.path else {
                        continue;
                    };
                    let entry_path_str = entry_path.to_string_lossy().into_owned();
                    let is_selected = self
                        .config
                        .active_motion_pack_paths()
                        .iter()
                        .any(|p| p == &entry_path_str);
                    let label = if entry.error.is_some() {
                        format!("{}（无效）", entry.name)
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = pack_chip_button(ui, is_selected, &label, PackBadgeColors::motion(self.config.theme));
                    if let Some(err) = entry.error {
                        let resp = btn.on_hover_text(format!("解析失败：{err}\n右键可删除"));
                        resp.context_menu(|ui| {
                            if ui.button("删除此动效包").clicked() {
                                delete_motion = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                    } else {
                        let resp = btn.on_hover_text(format!(
                            "{} 个动效{}\n点击启用/停用（靠后覆盖靠前）· 右键可删除\n{entry_path_str}",
                            entry.motion_count,
                            crate::marketplace::min_version_warning(
                                entry.min_ffc_version.as_deref(),
                                env!("CARGO_PKG_VERSION"),
                            )
                            .map(|w| format!("\n⚠ {w}"))
                            .unwrap_or_default()
                        ));
                        resp.context_menu(|ui| {
                            if ui.button("删除此动效包").clicked() {
                                delete_motion = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                        if resp.clicked() {
                            let mut list = self.config.active_motion_pack_paths();
                            if let Some(pos) = list.iter().position(|p| p == &entry_path_str) {
                                list.remove(pos);
                            } else {
                                list.push(entry_path_str.clone());
                            }
                            self.config.enabled_motion_packs = list;
                            self.config.motion_pack_path =
                                self.config.enabled_motion_packs.last().cloned();
                            let active = self.config.active_motion_pack_paths();
                            let (reg, msg) = load_motion_registry_paths_for_gui(&active);
                            self.motion_registry = reg;
                            self.status_text = msg;
                            self.dirty = true;
                        }
                    }
                }
                if let Some((del_path, del_name)) = delete_motion {
                    let del_str = del_path.to_string_lossy().into_owned();
                    match std::fs::remove_file(&del_path) {
                        Ok(()) => {
                            let mut list = self.config.active_motion_pack_paths();
                            list.retain(|p| p != &del_str);
                            self.config.enabled_motion_packs = list;
                            self.config.motion_pack_path =
                                self.config.enabled_motion_packs.last().cloned();
                            let active = self.config.active_motion_pack_paths();
                            let (reg, _) = load_motion_registry_paths_for_gui(&active);
                            self.motion_registry = reg;
                            self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                            self.status_text = format!("已删除动效包：{del_name}");
                            self.dirty = true;
                        }
                        Err(err) => {
                            self.status_text = format!("删除动效包失败：{err}");
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let move_n = self
                .motion_registry
                .motions_for(MotionEventKind::Move)
                .len();
            let switch_n = self
                .motion_registry
                .motions_for(MotionEventKind::Switch)
                .len();
            let click_n = self
                .motion_registry
                .motions_for(MotionEventKind::Click)
                .len();
            let scroll_n = self
                .motion_registry
                .motions_for(MotionEventKind::Scroll)
                .len();
            let (active_motion_label, active_motion_ver) = self
                .config
                .motion_pack_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|p| {
                    self.installed_motion_packs
                        .iter()
                        .find(|e| {
                            e.path
                                .as_deref()
                                .is_some_and(|ep| ep.to_string_lossy() == p)
                        })
                        .map(|e| (e.name.as_str(), e.version.as_str()))
                        .or_else(|| {
                            Path::new(p)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .map(|s| (s, "1.0.0"))
                        })
                })
                .unwrap_or(("Fluctus Motion", "1.0.0"));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "当前加载：{active_motion_label} v{active_motion_ver}（移动 {move_n} · 切换 {switch_n} · 点击 {click_n} · 滚轮 {scroll_n}）"
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("扫描目录：{}", self.packs_dir.display()))
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "显示与静态回退", tokens);
            if md3_switch_row(
                ui,
                "隐藏系统原生光标",
                "在普通桌面区域仅显示动态覆盖层",
                &mut self.config.hide_native_cursor,
                tokens,
            ) {
                self.dirty = true;
            }
            if capabilities.static_cursor_install {
                ui.add_space(6.0);
                if md3_switch_row(
                    ui,
                    "系统界面备用模式",
                    "在开始菜单、任务栏与输入法候选框自动切回静态光标",
                    &mut self.config.shell_cursor_fallback,
                    tokens,
                ) {
                    self.dirty = true;
                }
            }
            ui.add_space(8.0);
            slider_label(ui, "全局光标大小", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.cursor_size_scale, 0.5..=2.0)
                        .suffix("×")
                        .fixed_decimals(2),
                )
                .changed()
            {
                self.dirty = true;
                self.static_sync_prompt_visible = true;
            }
            if capabilities.static_cursor_install {
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                let is_synced = self.last_synced_static == Some(self.current_static_key());
                let left_w = (ui.available_width() - 186.0).max(140.0);
                ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(left_w);
                        ui.label(
                            egui::RichText::new("同步静态回退光标")
                                .size(13.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "将当前光标样式同步到静态回退光标（暂停或退出仍还原系统原光标）",
                                )
                                .size(11.5)
                                .color(tokens.on_surface_variant),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("同步静态光标")
                                    .size(12.0)
                                    .color(tokens.on_primary),
                            )
                            .fill(tokens.primary)
                            .corner_radius(CornerRadius::same(16)),
                        )
                        .clicked()
                    {
                        self.config.static_sync_revision =
                            self.config.static_sync_revision.wrapping_add(1);
                        self.last_synced_static = Some(self.current_static_key());
                        self.static_sync_prompt_visible = false;
                        self.dirty = true;
                        self.save();
                        self.status_text = "已同步静态回退光标".to_owned();
                    }
                    ui.add_space(4.0);
                    let (status_label, status_color) = if is_synced {
                        ("● 已同步", tokens.primary)
                    } else {
                        ("● 未同步", tokens.on_surface_variant)
                    };
                    ui.label(egui::RichText::new(status_label).size(11.5).color(status_color));
                });
                    });
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "设置窗口尺寸", tokens);
            ui.label(
                egui::RichText::new(
                    "可拖拽窗口边缘与角落调整大小，双击顶部区域最大化，关闭后自动记忆尺寸。",
                )
                .size(11.5)
                .color(tokens.on_surface_variant),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let presets = [
                    ("紧凑 860×620", [860.0_f32, 620.0_f32]),
                    (
                        "默认 1000×720",
                        cursor_core::Config::DEFAULT_GUI_WINDOW_SIZE,
                    ),
                    ("宽屏 1200×800", [1200.0_f32, 800.0_f32]),
                ];
                for (label, size) in presets {
                    let is_current = (self.last_known_window_size[0] - size[0]).abs() < 4.0
                        && (self.last_known_window_size[1] - size[1]).abs() < 4.0;
                    if chip_button(ui, is_current, label, tokens).clicked() {
                        self.custom_window_w = size[0];
                        self.custom_window_h = size[1];
                        self.last_known_window_size = size;
                        self.pending_window_size = None;
                        self.config.gui_window_size = Some(size);
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                                size[0], size[1],
                            )));
                        self.set_status(format!("已调整窗口尺寸为 {:.0}×{:.0}", size[0], size[1]));
                        self.dirty = true;
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("宽")
                        .size(12.0)
                        .color(tokens.on_surface_variant),
                );
                ui.add(
                    egui::DragValue::new(&mut self.custom_window_w)
                        .range(
                            cursor_core::Config::MIN_GUI_WINDOW_SIZE[0]
                                ..=cursor_core::Config::MAX_GUI_WINDOW_SIZE[0],
                        )
                        .speed(4.0)
                        .suffix(" px"),
                );
                ui.label(
                    egui::RichText::new("× 高")
                        .size(12.0)
                        .color(tokens.on_surface_variant),
                );
                ui.add(
                    egui::DragValue::new(&mut self.custom_window_h)
                        .range(
                            cursor_core::Config::MIN_GUI_WINDOW_SIZE[1]
                                ..=cursor_core::Config::MAX_GUI_WINDOW_SIZE[1],
                        )
                        .speed(4.0)
                        .suffix(" px"),
                );
                if chip_button(ui, false, "应用尺寸", tokens).clicked() {
                    let target = cursor_core::Config::clamp_gui_window_size([
                        self.custom_window_w.round(),
                        self.custom_window_h.round(),
                    ]);
                    self.custom_window_w = target[0];
                    self.custom_window_h = target[1];
                    self.last_known_window_size = target;
                    self.pending_window_size = None;
                    self.config.gui_window_size = Some(target);
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                            target[0], target[1],
                        )));
                    self.set_status(format!(
                        "已应用自定义窗口尺寸 {:.0}×{:.0}",
                        target[0], target[1]
                    ));
                    self.dirty = true;
                }
            });
        });
    }
}
