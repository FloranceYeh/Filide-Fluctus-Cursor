use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::marketplace;
use crate::md3_theme::{md3_card, semibold_family, Md3Tokens};
use crate::pack_io::{
    apply_packs_to_renderer_gui, enable_motion_pack, load_motion_registry_paths_for_gui,
    scan_motion_packs_dir, scan_packs_dir,
};
use crate::widgets::{chip_button, page_heading};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn apply_installed_marketplace_pack(&mut self, outcome: marketplace::InstalledPackOutcome) {
        let dest_str = outcome.path.to_string_lossy().into_owned();
        match outcome.entry.kind {
            marketplace::CommunityPackKind::Cursor => {
                self.installed_packs = scan_packs_dir(&self.packs_dir);
                let mut list = self.config.active_cursor_pack_paths();
                list.retain(|p| p != &dest_str);
                list.push(dest_str.clone());
                self.config.enabled_cursor_packs = list;
                self.config.pack_path = Some(dest_str);
                let active = self.config.active_cursor_pack_paths();
                let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                self.static_sync_prompt_visible = true;
                self.status_text = format!(
                    "已从社区市场安装并启用光标包：{} v{}",
                    outcome.entry.name, outcome.entry.version
                );
                self.dirty = true;
            }
            marketplace::CommunityPackKind::Motion => {
                self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                enable_motion_pack(&mut self.config, dest_str);
                let (reg, _) =
                    load_motion_registry_paths_for_gui(&self.config.active_motion_pack_paths());
                self.motion_registry = reg;
                self.status_text = format!(
                    "已从社区市场安装并启用动效包：{} v{}",
                    outcome.entry.name, outcome.entry.version
                );
                self.dirty = true;
            }
        }
    }

    pub(crate) fn toggle_local_marketplace_pack(
        &mut self,
        kind: marketplace::CommunityPackKind,
        path_str: String,
        name: &str,
        enable: bool,
    ) {
        match kind {
            marketplace::CommunityPackKind::Cursor => {
                let mut list = self.config.active_cursor_pack_paths();
                list.retain(|p| p != &path_str);
                if enable {
                    list.push(path_str);
                }
                self.config.enabled_cursor_packs = list;
                self.config.pack_path = self.config.enabled_cursor_packs.last().cloned();
                let active = self.config.active_cursor_pack_paths();
                let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                self.static_sync_prompt_visible = true;
                self.status_text = if enable {
                    format!("已启用光标包：{name}")
                } else {
                    format!("已停用光标包：{name}")
                };
                self.dirty = true;
            }
            marketplace::CommunityPackKind::Motion => {
                let mut list = self.config.active_motion_pack_paths();
                list.retain(|p| p != &path_str);
                if enable {
                    list.push(path_str);
                }
                self.config.enabled_motion_packs = list;
                self.config.motion_pack_path = self.config.enabled_motion_packs.last().cloned();
                let (reg, _) =
                    load_motion_registry_paths_for_gui(&self.config.active_motion_pack_paths());
                self.motion_registry = reg;
                self.status_text = if enable {
                    format!("已启用动效包：{name}")
                } else {
                    format!("已停用动效包：{name}")
                };
                self.dirty = true;
            }
        }
    }

    pub(crate) fn render_marketplace(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "社区市场", tokens);

        if !self.marketplace.has_started_initial_load() {
            self.marketplace.request_refresh(ui.ctx());
        }

        // Top toolbar card: filter chips, search, refresh, submit & repo links.
        md3_card(ui, tokens, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (filter, label) in [
                    (marketplace::MarketFilter::All, "全部"),
                    (marketplace::MarketFilter::Cursor, "光标包"),
                    (marketplace::MarketFilter::Motion, "动效包"),
                ] {
                    if chip_button(ui, self.marketplace.filter == filter, label, tokens).clicked() {
                        self.marketplace.filter = filter;
                    }
                }
                ui.add_space(6.0);
                let refresh_label = if self.marketplace.is_loading_index() {
                    "刷新中..."
                } else {
                    "刷新列表"
                };
                if ui
                    .add_enabled(
                        !self.marketplace.is_loading_index(),
                        egui::Button::new(
                            egui::RichText::new(refresh_label)
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(16))
                        .min_size(egui::vec2(0.0, 28.0)),
                    )
                    .clicked()
                {
                    self.marketplace.request_refresh(ui.ctx());
                }
                if chip_button(ui, false, "投稿拓展包 ↗", tokens).clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(marketplace::SUBMIT_ISSUE_URL));
                }
                if chip_button(ui, false, "打开仓库 ↗", tokens).clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(marketplace::REPO_URL));
                }
            });
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.marketplace.search)
                    .hint_text("搜索名称、作者或简介...")
                    .margin(egui::vec2(10.0, 7.0))
                    .desired_width(ui.available_width().max(180.0)),
            );
            ui.add_space(4.0);
            let source_hint = if let Some(index) = self.marketplace.index() {
                format!(
                    "来源：Fluctus-Community-Packs（共 {} 个拓展包 · 自动 SHA-256 校验）",
                    index.packs.len()
                )
            } else {
                "来源：Fluctus-Community-Packs（首次打开自动拉取索引，自动使用系统代理）".to_owned()
            };
            ui.label(
                egui::RichText::new(source_hint)
                    .size(11.0)
                    .color(tokens.on_surface_variant),
            );
        });

        ui.add_space(10.0);

        if let Some(err) = self.marketplace.last_error().map(str::to_owned) {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(format!("加载社区索引失败：{err}"))
                        .size(12.5)
                        .color(egui::Color32::from_rgb(217, 65, 65)),
                );
                ui.add_space(6.0);
                if chip_button(ui, false, "重试", tokens).clicked() {
                    self.marketplace.request_refresh(ui.ctx());
                }
            });
            if self.marketplace.index().is_none() {
                return;
            }
            ui.add_space(8.0);
        }

        let Some(entries) = self.marketplace.index().map(|idx| idx.packs.clone()) else {
            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("正在获取社区拓展包索引...")
                            .size(12.5)
                            .color(tokens.on_surface_variant),
                    );
                });
            });
            return;
        };

        let query = self.marketplace.search.trim().to_ascii_lowercase();
        let filtered: Vec<marketplace::CommunityPackEntry> = entries
            .into_iter()
            .filter(|entry| match self.marketplace.filter {
                marketplace::MarketFilter::All => true,
                marketplace::MarketFilter::Cursor => {
                    entry.kind == marketplace::CommunityPackKind::Cursor
                }
                marketplace::MarketFilter::Motion => {
                    entry.kind == marketplace::CommunityPackKind::Motion
                }
            })
            .filter(|entry| {
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    entry.name,
                    entry.author,
                    entry.description.as_deref().unwrap_or(""),
                    entry.directory
                )
                .to_ascii_lowercase();
                haystack.contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new("没有匹配的社区拓展包")
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                );
            });
            return;
        }

        let active_cursor_paths = self.config.active_cursor_pack_paths();
        let active_motion_paths = self.config.active_motion_pack_paths();
        let theme = self.config.theme;

        for entry in filtered {
            let key = entry.unique_key();
            let preview_url = entry.preview_url_for_theme(theme);
            if let Some(url) = preview_url.as_deref() {
                self.marketplace.request_preview(url, ui.ctx());
            }

            let local_filename = entry.local_filename().ok();
            let local_path = local_filename
                .as_ref()
                .map(|name| self.packs_dir.join(name));
            let local_path_str = local_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let installed_version: Option<String> = match (entry.kind, local_path.as_ref()) {
                (marketplace::CommunityPackKind::Cursor, Some(lp)) => self
                    .installed_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                (marketplace::CommunityPackKind::Motion, Some(lp)) => self
                    .installed_motion_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                _ => None,
            };
            let is_active = match (entry.kind, local_path_str.as_deref()) {
                (marketplace::CommunityPackKind::Cursor, Some(ps)) => {
                    active_cursor_paths.iter().any(|p| p == ps)
                }
                (marketplace::CommunityPackKind::Motion, Some(ps)) => {
                    active_motion_paths.iter().any(|p| p == ps)
                }
                _ => false,
            };
            let is_installing = self.marketplace.is_installing(&key);

            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&entry.name)
                            .size(14.5)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    );
                    egui::Frame::NONE
                        .fill(tokens.primary_container)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(entry.kind.label())
                                    .size(10.5)
                                    .color(tokens.on_primary_container),
                            );
                        });
                    ui.label(
                        egui::RichText::new(format!("v{}", entry.version))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_installing {
                            ui.add_enabled(
                                false,
                                egui::Button::new("下载中...")
                                    .corner_radius(CornerRadius::same(16))
                                    .min_size(egui::vec2(84.0, 28.0)),
                            );
                        } else if installed_version.as_deref() == Some(entry.version.as_str()) {
                            if let Some(ps) = local_path_str.clone() {
                                let (btn_text, enable) = if is_active {
                                    ("停用", false)
                                } else {
                                    ("立即启用", true)
                                };
                                if chip_button(ui, is_active, btn_text, tokens).clicked() {
                                    self.toggle_local_marketplace_pack(
                                        entry.kind,
                                        ps,
                                        &entry.name,
                                        enable,
                                    );
                                }
                            }
                        } else {
                            let label = if installed_version.is_some() {
                                "更新并启用"
                            } else {
                                "下载并启用"
                            };
                            let dl_btn = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(12.0)
                                    .family(semibold_family())
                                    .color(tokens.on_primary),
                            )
                            .fill(tokens.primary)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(egui::vec2(88.0, 28.0));
                            if ui.add(dl_btn).clicked() {
                                self.marketplace.request_install(
                                    entry.clone(),
                                    self.packs_dir.clone(),
                                    ui.ctx(),
                                );
                            }
                        }
                    });
                });

                let mut meta_parts: Vec<String> = Vec::new();
                if !entry.author.trim().is_empty() {
                    meta_parts.push(format!("作者：{}", entry.author.trim()));
                }
                if let Some(lic) = entry.license.as_deref().filter(|s| !s.trim().is_empty()) {
                    meta_parts.push(format!("协议：{lic}"));
                }
                if entry.size_bytes > 0 {
                    meta_parts.push(format!("{:.1} KB", entry.size_bytes as f64 / 1024.0));
                }
                if let Some(min_v) = entry
                    .min_ffc_version
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    meta_parts.push(format!("要求 ≥ v{min_v}"));
                }
                if let Some(mc) = entry.motion_count {
                    meta_parts.push(format!("{mc} 个动效"));
                }
                if !meta_parts.is_empty() {
                    ui.label(
                        egui::RichText::new(meta_parts.join(" · "))
                            .size(11.0)
                            .color(tokens.on_surface_variant),
                    );
                }

                if let Some(desc) = entry
                    .description
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(desc)
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .wrap(),
                    );
                }

                if let Some(url) = preview_url.as_deref() {
                    ui.add_space(6.0);
                    if let Some(handle) = self.marketplace.preview_texture(url) {
                        let size = handle.size_vec2();
                        let max_w = ui.available_width().max(120.0);
                        let max_h = 150.0_f32;
                        let scale = (max_w / size.x.max(1.0))
                            .min(max_h / size.y.max(1.0))
                            .min(1.0);
                        let display = size * scale;
                        ui.add(egui::Image::from_texture(handle).fit_to_exact_size(display));
                    } else if self.marketplace.preview_failed(url) {
                        ui.label(
                            egui::RichText::new("预览图加载失败")
                                .size(11.0)
                                .color(tokens.on_surface_variant),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("预览图加载中...")
                                .size(11.0)
                                .color(tokens.on_surface_variant),
                        );
                    }
                }

                if let Some(err) = self.marketplace.install_error(&key) {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(err)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(217, 65, 65)),
                    );
                }
            });
            ui.add_space(8.0);
        }
    }

}
