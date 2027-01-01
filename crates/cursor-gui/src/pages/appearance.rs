use std::path::Path;

use cursor_core::{MotionEventKind, ThemeVariant};
use eframe::egui::{self, CornerRadius};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens, PackBadgeColors};
use crate::pack_io::{
    apply_motion_pack_presets, apply_packs_to_renderer_gui, enable_attachment_pack,
    enable_motion_pack, import_attachment_pack_file, import_motion_pack_file,
    load_motion_registry_paths_for_gui, scan_attachment_packs_dir, scan_motion_packs_dir,
    scan_packs_dir,
};
use crate::seed_color_picker;
use crate::widgets::{
    chip_button, field_label, notice_box, pack_chip_button, page_heading, section_caption,
    NoticeSeverity,
};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn render_appearance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.theme_packs"),
            tokens,
        );
        let capabilities = self.services.capabilities();

        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "appearance.appearance_display"),
                "",
                tokens,
            );
            field_label(
                ui,
                crate::i18n::t(self.config.language, "appearance.theme_mode"),
                tokens,
            );
            ui.horizontal(|ui| {
                for (variant, label) in [
                    (
                        ThemeVariant::Light,
                        crate::i18n::t(self.config.language, "appearance.theme_light"),
                    ),
                    (
                        ThemeVariant::Dark,
                        crate::i18n::t(self.config.language, "appearance.theme_dark"),
                    ),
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
            field_label(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "appearance.ui_font_click_to_download_switch_right_click_to_",
                ),
                tokens,
            );
            let fonts_dir = crate::font_fetch::app_fonts_dir();
            let active_font = crate::font_fetch::read_active_variant_in(&fonts_dir);
            let mut clicked_font = None;
            let mut delete_font = None;
            ui.horizontal_wrapped(|ui| {
                for variant in crate::font_fetch::FontVariant::ALL {
                    let builtin = variant.is_builtin();
                    let installed =
                        builtin || crate::font_fetch::is_variant_installed_in(&fonts_dir, variant);
                    let is_active = if builtin {
                        active_font.is_none() || active_font == Some(variant)
                    } else {
                        active_font == Some(variant)
                    };
                    let is_downloading = self.font_downloading == Some(variant);
                    let label = if is_downloading {
                        format!(
                            "{} · {}",
                            variant.label(),
                            crate::i18n::t(self.config.language, "appearance.downloading")
                        )
                    } else if builtin {
                        format!(
                            "{} · {}",
                            variant.label(),
                            crate::i18n::t(self.config.language, "appearance.built_in")
                        )
                    } else if is_active {
                        variant.label().to_owned()
                    } else if installed {
                        format!(
                            "{} · {}",
                            variant.label(),
                            crate::i18n::t(self.config.language, "appearance.downloaded")
                        )
                    } else {
                        variant.label().to_owned()
                    };
                    let tip = if builtin {
                        crate::i18n::t(
                            self.config.language,
                            "appearance.built_in_basic_font_cannot_be_deleted_cjk_falls_",
                        )
                    } else if is_downloading {
                        crate::i18n::t(
                            self.config.language,
                            "appearance.downloading_font_will_switch_automatically",
                        )
                    } else if is_active {
                        crate::i18n::t(
                            self.config.language,
                            "appearance.active_right_click_to_delete",
                        )
                    } else if installed {
                        crate::i18n::t(
                            self.config.language,
                            "appearance.click_to_switch_right_click_to_delete",
                        )
                    } else {
                        crate::i18n::t(
                            self.config.language,
                            "appearance.click_to_download_and_enable",
                        )
                    };
                    let resp = chip_button(ui, is_active, &label, tokens).on_hover_text(tip);
                    if installed && !builtin {
                        resp.context_menu(|ui| {
                            if ui
                                .button(crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_menu",
                                    &[(
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.font",
                                        ),
                                    )],
                                ))
                                .clicked()
                            {
                                delete_font = Some(variant);
                                ui.close_menu();
                            }
                        });
                    }
                    if resp.clicked() {
                        clicked_font = Some(variant);
                    }
                }
            });
            if let Some(variant) = clicked_font {
                self.select_or_download_font_variant(variant, ui.ctx());
            } else if let Some(variant) = delete_font {
                self.delete_font_variant(variant, ui.ctx());
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "appearance.hide_native_cursor"),
                crate::i18n::t(
                    self.config.language,
                    "appearance.show_only_the_animated_overlay_on_normal_desktop",
                ),
                &mut self.config.hide_native_cursor,
                tokens,
            ) {
                self.dirty = true;
            }
            if capabilities.static_cursor_install {
                ui.add_space(6.0);
                if md3_switch_row(
                    ui,
                    crate::i18n::t(self.config.language, "appearance.system_ui_fallback"),
                    crate::i18n::t(
                        self.config.language,
                        "appearance.switch_back_to_static_cursor_on_start_menu_taskb",
                    ),
                    &mut self.config.shell_cursor_fallback,
                    tokens,
                ) {
                    self.dirty = true;
                }
                if self.config.shell_cursor_fallback
                    && self.system_cursor_base_size.is_some_and(|size| size > 32)
                {
                    ui.add_space(4.0);
                    notice_box(
                        ui,
                        crate::i18n::t(self.config.language, "appearance.win_pointer_size_warning"),
                        NoticeSeverity::Warning,
                        tokens,
                    );
                }
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(crate::i18n::t(
                    self.config.language,
                    "appearance.global_cursor_scale",
                ))
                .size(13.5)
                .family(semibold_family())
                .color(tokens.on_surface),
            );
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
                                egui::RichText::new(crate::i18n::t(
                                    self.config.language,
                                    "appearance.sync_static_fallback_cursor",
                                ))
                                .size(13.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "appearance.sync_static_hover",
                                    ))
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
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "appearance.sync_static_cursor",
                                    ))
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
                            self.status_text = crate::i18n::t(
                                self.config.language,
                                "appearance.static_synced_status",
                            )
                            .to_owned();
                        }
                        ui.add_space(4.0);
                        let (status_label, status_color) = if is_synced {
                            (
                                crate::i18n::t(
                                    self.config.language,
                                    "appearance.static_synced_badge",
                                ),
                                tokens.primary,
                            )
                        } else {
                            (
                                crate::i18n::t(
                                    self.config.language,
                                    "appearance.static_unsynced_badge",
                                ),
                                tokens.on_surface_variant,
                            )
                        };
                        ui.label(
                            egui::RichText::new(status_label)
                                .size(11.5)
                                .color(status_color),
                        );
                    });
                });
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "appearance.cursor_packs"),
                "",
                tokens,
            );
            ui.horizontal(|ui| {
                field_label(
                    ui,
                    crate::i18n::t(self.config.language, "appearance.cursor_packs_ffcpack"),
                    tokens,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.open_dir"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.open_packs_folder();
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.refresh"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.installed_packs = scan_packs_dir(&self.packs_dir);
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.packs_refreshed",
                            &[
                                (
                                    "kind",
                                    crate::i18n::t(self.config.language, "common.pack_kind.cursor"),
                                ),
                                ("count", &self.installed_packs.len().to_string()),
                            ],
                        );
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "appearance.import_cursor_pack"),
                        tokens,
                    )
                    .clicked()
                    {
                        if let Some(selected) =
                            self.pick_file(cursor_platform::FileDialogKind::CursorPack)
                        {
                            self.import_and_activate_pack(&selected);
                        } else {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.import_pack_cancelled",
                                &[("ext", ".ffcpack")],
                            )
                            .to_owned();
                        }
                    }
                });
            });

            // Built-in pack + scanned packs from packs_dir
            let coverage = self.preview_renderer.pack_coverage(self.config.theme);
            let loaded_ext_count = coverage.layers.iter().filter(|l| !l.is_builtin).count();
            let active_paths_snapshot = self.config.active_cursor_pack_paths();
            let loaded_to_cfg = resolve_loaded_pack_config_indices(
                &active_paths_snapshot,
                &self.installed_packs,
                loaded_ext_count,
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_selected = active_paths_snapshot.is_empty();
                if pack_chip_button(
                    ui,
                    true,
                    crate::i18n::t(self.config.language, "appearance.builtin_cursor_pack"),
                    PackBadgeColors::cursor(self.config.theme),
                )
                .on_hover_text(crate::i18n::t(
                    self.config.language,
                    "appearance.builtin_cursor_pack_hover",
                ))
                .clicked()
                    && !builtin_selected
                {
                    self.config.enabled_cursor_packs.clear();
                    self.config.pack_path = None;
                    self.status_text = apply_packs_to_renderer_gui(&mut self.preview_renderer, &[]);
                    self.static_sync_prompt_visible = true;
                    self.dirty = true;
                }

                let packs_snapshot = self.installed_packs.clone();
                let mut delete_cursor: Option<(std::path::PathBuf, String)> = None;
                let mut move_to_top: Option<String> = None;
                for entry in packs_snapshot {
                    let Some(entry_path) = entry.path else {
                        continue;
                    };
                    let entry_path_str = entry_path.to_string_lossy().into_owned();
                    let active_pos = active_paths_snapshot
                        .iter()
                        .position(|p| p == &entry_path_str);
                    let is_selected = active_pos.is_some();
                    let label = if entry.error.is_some() {
                        crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.pack_invalid",
                            &[("name", &entry.name)],
                        )
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = pack_chip_button(
                        ui,
                        is_selected,
                        &label,
                        PackBadgeColors::cursor(self.config.theme),
                    );
                    if let Some(err) = entry.error {
                        let resp = btn.on_hover_text(crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.pack_parse_error_hover",
                            &[("err", &err)],
                        ));
                        resp.context_menu(|ui| {
                            if ui
                                .button(crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_menu",
                                    &[(
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.cursor",
                                        ),
                                    )],
                                ))
                                .clicked()
                            {
                                delete_cursor = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                    } else {
                        let cap_tag =
                            format_pack_capabilities(self.config.language, entry.capabilities);
                        let effective_line = active_pos
                            .and_then(|cfg_idx| {
                                let extra_idx =
                                    loaded_to_cfg.iter().position(|&ci| ci == cfg_idx)?;
                                coverage
                                    .layers
                                    .iter()
                                    .find(|l| l.extra_index == Some(extra_idx))
                                    .map(|l| {
                                        if l.win_count == 0 {
                                            crate::i18n::t(
                                                self.config.language,
                                                "appearance.pack_effective_overridden",
                                            )
                                            .to_owned()
                                        } else {
                                            crate::i18n::t_fmt(
                                                self.config.language,
                                                "appearance.pack_effective_count",
                                                &[("count", &l.win_count.to_string())],
                                            )
                                        }
                                    })
                            })
                            .unwrap_or_default();
                        let can_promote =
                            active_pos.is_some_and(|pos| pos + 1 < active_paths_snapshot.len());
                        let resp = btn.on_hover_text(crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.cursor_pack_hover",
                            &[
                                ("cap_tag", &cap_tag),
                                ("effective_line", &effective_line),
                                (
                                    "desc",
                                    &crate::marketplace::min_version_warning(
                                        entry.min_ffc_version.as_deref(),
                                        env!("CARGO_PKG_VERSION"),
                                    )
                                    .map(|w| format!("\n⚠ {w}"))
                                    .unwrap_or_default(),
                                ),
                                ("path", &entry_path_str),
                            ],
                        ));
                        resp.context_menu(|ui| {
                            if can_promote
                                && ui
                                    .button(crate::i18n::t(
                                        self.config.language,
                                        "appearance.move_to_top",
                                    ))
                                    .clicked()
                            {
                                move_to_top = Some(entry_path_str.clone());
                                ui.close_menu();
                            }
                            if ui
                                .button(crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_menu",
                                    &[(
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.cursor",
                                        ),
                                    )],
                                ))
                                .clicked()
                            {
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
                            self.static_sync_prompt_visible = true;
                            self.dirty = true;
                        }
                    }
                }
                if let Some(promote_path) = move_to_top {
                    let mut list = self.config.active_cursor_pack_paths();
                    if let Some(pos) = list.iter().position(|p| p == &promote_path) {
                        let item = list.remove(pos);
                        list.push(item);
                        self.config.enabled_cursor_packs = list;
                        self.config.pack_path = self.config.enabled_cursor_packs.last().cloned();
                        let active = self.config.active_cursor_pack_paths();
                        self.status_text =
                            apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                        self.static_sync_prompt_visible = true;
                        self.dirty = true;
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
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.deleted_pack",
                                &[
                                    (
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.cursor",
                                        ),
                                    ),
                                    ("name", &del_name),
                                ],
                            );
                            self.static_sync_prompt_visible = true;
                            self.dirty = true;
                        }
                        Err(err) => {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.delete_pack_failed",
                                &[
                                    (
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.cursor",
                                        ),
                                    ),
                                    ("err", &err.to_string()),
                                ],
                            );
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let pack_caps = self.preview_renderer.pack_capabilities();
            let cap_hint = format_pack_capabilities(self.config.language, pack_caps);
            let (native_n, ext_n) = self
                .preview_renderer
                .effective_cursor_counts(self.config.theme);
            let active_pack = self.preview_renderer.active_pack();
            let pack_count = 1 + self.config.active_cursor_pack_paths().len();
            let loaded_label = if pack_count > 1 {
                crate::i18n::t_fmt(
                    self.config.language,
                    "appearance.cursor_loaded_multi",
                    &[
                        ("pack_count", &pack_count.to_string()),
                        ("name", &active_pack.name),
                        ("ver", &active_pack.version),
                        ("cap_hint", &cap_hint),
                        ("native_n", &native_n.to_string()),
                        ("ext_n", &ext_n.to_string()),
                    ],
                )
            } else {
                crate::i18n::t_fmt(
                    self.config.language,
                    "appearance.cursor_loaded_single",
                    &[
                        ("name", &active_pack.name),
                        ("ver", &active_pack.version),
                        ("cap_hint", &cap_hint),
                        ("native_n", &native_n.to_string()),
                        ("ext_n", &ext_n.to_string()),
                    ],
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
            ui.add_space(6.0);
            if let Some(raster_action) = crate::pack_raster::show_pack_coverage_raster(
                ui,
                &coverage,
                &mut self.pack_raster_expanded,
                self.config.theme,
                tokens,
            ) {
                let mut list = self.config.active_cursor_pack_paths();
                let mut changed = false;
                match raster_action {
                    crate::pack_raster::PackRasterAction::MoveUp(extra_idx) => {
                        if let (Some(&cfg_a), Some(&cfg_b)) = (
                            loaded_to_cfg.get(extra_idx),
                            loaded_to_cfg.get(extra_idx + 1),
                        ) {
                            if cfg_a < list.len() && cfg_b < list.len() {
                                list.swap(cfg_a, cfg_b);
                                changed = true;
                            }
                        }
                    }
                    crate::pack_raster::PackRasterAction::MoveDown(extra_idx) => {
                        if extra_idx > 0 {
                            if let (Some(&cfg_a), Some(&cfg_b)) = (
                                loaded_to_cfg.get(extra_idx),
                                loaded_to_cfg.get(extra_idx - 1),
                            ) {
                                if cfg_a < list.len() && cfg_b < list.len() {
                                    list.swap(cfg_a, cfg_b);
                                    changed = true;
                                }
                            }
                        }
                    }
                    crate::pack_raster::PackRasterAction::Disable(extra_idx) => {
                        if let Some(&cfg_idx) = loaded_to_cfg.get(extra_idx) {
                            if cfg_idx < list.len() {
                                list.remove(cfg_idx);
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    self.config.enabled_cursor_packs = list;
                    self.config.pack_path = self.config.enabled_cursor_packs.last().cloned();
                    let active = self.config.active_cursor_pack_paths();
                    self.status_text =
                        apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                    self.static_sync_prompt_visible = true;
                    self.dirty = true;
                }
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            field_label(
                ui,
                crate::i18n::t(self.config.language, "appearance.pack_capabilities"),
                tokens,
            );
            ui.add_space(4.0);
            let seed_desc = if pack_caps.supports_seed {
                crate::i18n::t(self.config.language, "appearance.seed_desc_supported")
            } else {
                crate::i18n::t(self.config.language, "appearance.seed_desc_unsupported")
            };
            ui.add_enabled_ui(pack_caps.supports_seed, |ui| {
                let text_max_w = (ui.available_width() - 210.0).max(120.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_max_w, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_max_width(text_max_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "appearance.cursor_seed_label",
                                    ))
                                    .size(13.5)
                                    .family(semibold_family())
                                    .color(tokens.on_surface),
                                )
                                .wrap(),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(seed_desc)
                                        .size(11.5)
                                        .color(tokens.on_surface_variant),
                                )
                                .wrap(),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chip_button(
                            ui,
                            false,
                            crate::i18n::t(self.config.language, "common.reset_default"),
                            tokens,
                        )
                        .clicked()
                        {
                            let default_seed = self.preview_renderer.pack_default_seed();
                            if self.config.cursor_seed_color != default_seed {
                                self.config.cursor_seed_color = default_seed;
                                self.dirty = true;
                                self.static_sync_prompt_visible = true;
                            }
                        }
                        let [red, green, blue] = self.config.cursor_seed_color;
                        ui.label(
                            egui::RichText::new(format!("#{red:02X}{green:02X}{blue:02X}"))
                                .monospace()
                                .color(tokens.on_surface_variant),
                        );
                        if seed_color_picker::show(ui, &mut self.config.cursor_seed_color) {
                            self.dirty = true;
                            self.static_sync_prompt_visible = true;
                        }
                    });
                });
            });
            #[cfg(target_os = "windows")]
            {
                ui.add_space(6.0);
                let invert_desc = if pack_caps.supports_path_invert {
                    crate::i18n::t(self.config.language, "appearance.invert_desc_supported")
                } else {
                    crate::i18n::t(self.config.language, "appearance.invert_desc_unsupported")
                };
                ui.add_enabled_ui(pack_caps.supports_path_invert, |ui| {
                    if md3_switch_row(
                        ui,
                        crate::i18n::t(
                            self.config.language,
                            "appearance.per_path_cursor_inversion",
                        ),
                        invert_desc,
                        &mut self.config.invert_cursor_paths,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    if self.config.invert_cursor_paths {
                        ui.add_space(4.0);
                        crate::widgets::slider_label(
                            ui,
                            crate::i18n::t(
                                self.config.language,
                                "appearance.invert_threshold_label",
                            ),
                            tokens,
                        );
                        if ui
                            .add(egui::Slider::new(
                                &mut self.config.invert_cursor_threshold,
                                0..=255,
                            ))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                self.config.language,
                                "appearance.invert_threshold_desc",
                            ))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        );
                    }
                });
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "appearance.motion_packs"),
                "",
                tokens,
            );
            let mut apply_preset_path: Option<std::path::PathBuf> = None;
            let top_preset_entry = self
                .config
                .active_motion_pack_paths()
                .last()
                .and_then(|top| {
                    self.installed_motion_packs.iter().find(|e| {
                        e.error.is_none()
                            && e.preset_count > 0
                            && e.path
                                .as_deref()
                                .is_some_and(|p| p.to_string_lossy() == top.as_str())
                    })
                })
                .and_then(|e| e.path.clone().map(|p| (p, e.preset_count)));
            ui.horizontal(|ui| {
                field_label(
                    ui,
                    crate::i18n::t(self.config.language, "appearance.motion_packs_ffmpack"),
                    tokens,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.open_dir"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.open_packs_folder();
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.refresh"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.packs_refreshed",
                            &[
                                (
                                    "kind",
                                    crate::i18n::t(self.config.language, "common.pack_kind.motion"),
                                ),
                                ("count", &self.installed_motion_packs.len().to_string()),
                            ],
                        );
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "appearance.import_motion_pack"),
                        tokens,
                    )
                    .clicked()
                    {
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
                                        crate::i18n::t_fmt(
                                            self.config.language,
                                            "appearance.import_pack_ok_warn",
                                            &[
                                                (
                                                    "kind",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.pack_kind.motion",
                                                    ),
                                                ),
                                                ("name", &pack.name),
                                                ("count", &pack.motions.len().to_string()),
                                                (
                                                    "unit",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.unit.motion",
                                                    ),
                                                ),
                                                ("warn", &warn),
                                            ],
                                        )
                                    } else {
                                        crate::i18n::t_fmt(
                                            self.config.language,
                                            "appearance.import_pack_ok",
                                            &[
                                                (
                                                    "kind",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.pack_kind.motion",
                                                    ),
                                                ),
                                                ("name", &pack.name),
                                                ("count", &pack.motions.len().to_string()),
                                                (
                                                    "unit",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.unit.motion",
                                                    ),
                                                ),
                                            ],
                                        )
                                    };
                                    self.dirty = true;
                                }
                                Err(err) => {
                                    self.status_text = crate::i18n::t_fmt(
                                        self.config.language,
                                        "appearance.import_pack_failed",
                                        &[
                                            (
                                                "kind",
                                                crate::i18n::t(
                                                    self.config.language,
                                                    "common.pack_kind.motion",
                                                ),
                                            ),
                                            ("err", &err.to_string()),
                                        ],
                                    );
                                }
                            }
                        } else {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.import_pack_cancelled",
                                &[("ext", ".ffmpack")],
                            )
                            .to_owned();
                        }
                    }
                });
            });

            // Built-in motion pack + scanned .ffmpack packs from packs_dir
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_motion_selected = self.config.active_motion_pack_paths().is_empty();
                if pack_chip_button(
                    ui,
                    true,
                    crate::i18n::t(self.config.language, "appearance.builtin_motion_pack"),
                    PackBadgeColors::motion(self.config.theme),
                )
                .on_hover_text(crate::i18n::t(
                    self.config.language,
                    "appearance.builtin_motion_pack_hover",
                ))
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
                        crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.pack_invalid",
                            &[("name", &entry.name)],
                        )
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = pack_chip_button(
                        ui,
                        is_selected,
                        &label,
                        PackBadgeColors::motion(self.config.theme),
                    );
                    if let Some(err) = entry.error {
                        let resp = btn.on_hover_text(crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.pack_parse_error_hover",
                            &[("err", &err)],
                        ));
                        resp.context_menu(|ui| {
                            if ui
                                .button(crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_menu",
                                    &[(
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.motion",
                                        ),
                                    )],
                                ))
                                .clicked()
                            {
                                delete_motion = Some((entry_path.clone(), entry.name.clone()));
                                ui.close_menu();
                            }
                        });
                    } else {
                        let preset_hint = if entry.preset_count > 0 {
                            crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.motion_preset_count_hint",
                                &[("count", &entry.preset_count.to_string())],
                            )
                        } else {
                            String::new()
                        };
                        let resp = btn.on_hover_text(crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.motion_pack_hover",
                            &[
                                ("count", &entry.motion_count.to_string()),
                                ("preset_hint", &preset_hint),
                                (
                                    "desc",
                                    &crate::marketplace::min_version_warning(
                                        entry.min_ffc_version.as_deref(),
                                        env!("CARGO_PKG_VERSION"),
                                    )
                                    .map(|w| format!("\n⚠ {w}"))
                                    .unwrap_or_default(),
                                ),
                                ("path", &entry_path_str),
                            ],
                        ));
                        let preset_count = entry.preset_count;
                        resp.context_menu(|ui| {
                            if preset_count > 0
                                && ui
                                    .button(crate::i18n::t(
                                        self.config.language,
                                        "appearance.apply_pack_presets",
                                    ))
                                    .clicked()
                            {
                                apply_preset_path = Some(entry_path.clone());
                                ui.close_menu();
                            }
                            if ui
                                .button(crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_menu",
                                    &[(
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.motion",
                                        ),
                                    )],
                                ))
                                .clicked()
                            {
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
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.deleted_pack",
                                &[
                                    (
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.motion",
                                        ),
                                    ),
                                    ("name", &del_name),
                                ],
                            );
                            self.dirty = true;
                        }
                        Err(err) => {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.delete_pack_failed",
                                &[
                                    (
                                        "kind",
                                        crate::i18n::t(
                                            self.config.language,
                                            "common.pack_kind.motion",
                                        ),
                                    ),
                                    ("err", &err.to_string()),
                                ],
                            );
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let mut reset_motions_clicked = false;
            ui.horizontal_wrapped(|ui| {
                if let Some((path, preset_n)) = top_preset_entry {
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "appearance.apply_all_presets"),
                        tokens,
                    )
                    .on_hover_text(crate::i18n::t_fmt(
                        self.config.language,
                        "appearance.apply_all_presets_hover",
                        &[("count", &preset_n.to_string())],
                    ))
                    .clicked()
                    {
                        apply_preset_path = Some(path);
                    }
                }
                if chip_button(
                    ui,
                    false,
                    crate::i18n::t(self.config.language, "appearance.reset_default_motions"),
                    tokens,
                )
                .on_hover_text(crate::i18n::t(
                    self.config.language,
                    "appearance.reset_default_motions_hover",
                ))
                .clicked()
                {
                    reset_motions_clicked = true;
                }
            });
            if let Some(preset_path) = apply_preset_path {
                match cursor_core::MotionPack::from_file(&preset_path) {
                    Ok(pack) => {
                        let path_str = preset_path.to_string_lossy().into_owned();
                        enable_motion_pack(&mut self.config, path_str);
                        let applied = apply_motion_pack_presets(&mut self.config, &pack);
                        let active = self.config.active_motion_pack_paths();
                        let (reg, _) = load_motion_registry_paths_for_gui(&active);
                        self.motion_registry = reg;
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.applied_presets_status",
                            &[("name", &pack.name), ("count", &applied.to_string())],
                        );
                        self.dirty = true;
                    }
                    Err(err) => {
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.apply_presets_failed",
                            &[("err", &err)],
                        );
                    }
                }
            }
            if reset_motions_clicked {
                self.apply_motion_default_reset();
            }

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
            let context_n = self
                .motion_registry
                .motions_for(MotionEventKind::Context)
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
                    egui::RichText::new(crate::i18n::t_fmt(
                        self.config.language,
                        "appearance.motion_loaded_summary",
                        &[
                            ("name", active_motion_label),
                            ("ver", active_motion_ver),
                            ("move_n", &move_n.to_string()),
                            ("switch_n", &switch_n.to_string()),
                            ("click_n", &click_n.to_string()),
                            ("scroll_n", &scroll_n.to_string()),
                            ("context_n", &context_n.to_string()),
                        ],
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "appearance.attachment_packs"),
                "",
                tokens,
            );
            ui.horizontal(|ui| {
                field_label(
                    ui,
                    crate::i18n::t(self.config.language, "appearance.attachment_packs_ffapack"),
                    tokens,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.open_dir"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.open_packs_folder();
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "common.refresh"),
                        tokens,
                    )
                    .clicked()
                    {
                        self.installed_attachment_packs =
                            scan_attachment_packs_dir(&self.packs_dir);
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "appearance.packs_refreshed",
                            &[
                                (
                                    "kind",
                                    crate::i18n::t(
                                        self.config.language,
                                        "common.pack_kind.attachment",
                                    ),
                                ),
                                ("count", &self.installed_attachment_packs.len().to_string()),
                            ],
                        );
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "appearance.import_attachment_pack"),
                        tokens,
                    )
                    .clicked()
                    {
                        if let Some(selected) =
                            self.pick_file(cursor_platform::FileDialogKind::AttachmentPack)
                        {
                            match import_attachment_pack_file(&selected, &self.packs_dir) {
                                Ok((dest, pack)) => {
                                    let dest_str = dest.to_string_lossy().into_owned();
                                    enable_attachment_pack(&mut self.config, dest_str);
                                    self.installed_attachment_packs =
                                        scan_attachment_packs_dir(&self.packs_dir);
                                    self.attachment_packs = cursor_core::load_raw_attachment_packs(
                                        &self.config.enabled_attachment_packs,
                                    );
                                    self.attachment_packs_dirty = true;
                                    self.status_text = if let Some(warn) =
                                        crate::marketplace::min_version_warning(
                                            pack.min_ffc_version.as_deref(),
                                            env!("CARGO_PKG_VERSION"),
                                        ) {
                                        crate::i18n::t_fmt(
                                            self.config.language,
                                            "appearance.import_pack_ok_warn",
                                            &[
                                                (
                                                    "kind",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.pack_kind.attachment",
                                                    ),
                                                ),
                                                ("name", &pack.name),
                                                ("count", &pack.attachments.len().to_string()),
                                                (
                                                    "unit",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.unit.attachment",
                                                    ),
                                                ),
                                                ("warn", &warn),
                                            ],
                                        )
                                    } else {
                                        crate::i18n::t_fmt(
                                            self.config.language,
                                            "appearance.import_pack_ok",
                                            &[
                                                (
                                                    "kind",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.pack_kind.attachment",
                                                    ),
                                                ),
                                                ("name", &pack.name),
                                                ("count", &pack.attachments.len().to_string()),
                                                (
                                                    "unit",
                                                    crate::i18n::t(
                                                        self.config.language,
                                                        "common.unit.attachment",
                                                    ),
                                                ),
                                            ],
                                        )
                                    };
                                    self.dirty = true;
                                }
                                Err(err) => {
                                    self.status_text = crate::i18n::t_fmt(
                                        self.config.language,
                                        "appearance.import_pack_failed",
                                        &[
                                            (
                                                "kind",
                                                crate::i18n::t(
                                                    self.config.language,
                                                    "common.pack_kind.attachment",
                                                ),
                                            ),
                                            ("err", &err.to_string()),
                                        ],
                                    );
                                }
                            }
                        } else {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.import_pack_cancelled",
                                &[("ext", ".ffapack")],
                            )
                            .to_owned();
                        }
                    }
                });
            });

            ui.add_space(4.0);
            let att_packs_snapshot = self.installed_attachment_packs.clone();
            if att_packs_snapshot.is_empty() {
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "appearance.no_attachment_packs",
                    ))
                    .size(12.0)
                    .color(tokens.on_surface_variant),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    let mut delete_att: Option<(std::path::PathBuf, String)> = None;
                    for entry in att_packs_snapshot {
                        let Some(entry_path) = entry.path else {
                            continue;
                        };
                        let entry_path_str = entry_path.to_string_lossy().into_owned();
                        let is_selected = self
                            .config
                            .enabled_attachment_packs
                            .iter()
                            .any(|p| p == &entry_path_str);
                        let label = if entry.error.is_some() {
                            crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.pack_invalid",
                                &[("name", &entry.name)],
                            )
                        } else {
                            format!("{} v{}", entry.name, entry.version)
                        };
                        let btn = pack_chip_button(
                            ui,
                            is_selected,
                            &label,
                            PackBadgeColors::attachment(self.config.theme),
                        );
                        if let Some(err) = entry.error {
                            let resp = btn.on_hover_text(crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.pack_parse_error_hover",
                                &[("err", &err)],
                            ));
                            resp.context_menu(|ui| {
                                if ui
                                    .button(crate::i18n::t_fmt(
                                        self.config.language,
                                        "appearance.delete_pack_menu",
                                        &[(
                                            "kind",
                                            crate::i18n::t(
                                                self.config.language,
                                                "common.pack_kind.attachment",
                                            ),
                                        )],
                                    ))
                                    .clicked()
                                {
                                    delete_att = Some((entry_path.clone(), entry.name.clone()));
                                    ui.close_menu();
                                }
                            });
                        } else {
                            let resp = btn.on_hover_text(crate::i18n::t_fmt(
                                self.config.language,
                                "appearance.attachment_pack_hover",
                                &[
                                    ("count", &entry.attachment_count.to_string()),
                                    (
                                        "desc",
                                        &crate::marketplace::min_version_warning(
                                            entry.min_ffc_version.as_deref(),
                                            env!("CARGO_PKG_VERSION"),
                                        )
                                        .map(|w| format!("\n⚠ {w}"))
                                        .unwrap_or_default(),
                                    ),
                                    ("path", &entry_path_str),
                                ],
                            ));
                            resp.context_menu(|ui| {
                                if ui
                                    .button(crate::i18n::t_fmt(
                                        self.config.language,
                                        "appearance.delete_pack_menu",
                                        &[(
                                            "kind",
                                            crate::i18n::t(
                                                self.config.language,
                                                "common.pack_kind.attachment",
                                            ),
                                        )],
                                    ))
                                    .clicked()
                                {
                                    delete_att = Some((entry_path.clone(), entry.name.clone()));
                                    ui.close_menu();
                                }
                            });
                            if resp.clicked() {
                                if let Some(pos) = self
                                    .config
                                    .enabled_attachment_packs
                                    .iter()
                                    .position(|p| p == &entry_path_str)
                                {
                                    self.config.enabled_attachment_packs.remove(pos);
                                } else {
                                    self.config
                                        .enabled_attachment_packs
                                        .push(entry_path_str.clone());
                                }
                                self.attachment_packs = cursor_core::load_raw_attachment_packs(
                                    &self.config.enabled_attachment_packs,
                                );
                                self.attachment_packs_dirty = true;
                                self.status_text = crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.updated_attachment_packs",
                                    &[(
                                        "count",
                                        &self.config.enabled_attachment_packs.len().to_string(),
                                    )],
                                );
                                self.dirty = true;
                            }
                        }
                    }
                    if let Some((del_path, del_name)) = delete_att {
                        let del_str = del_path.to_string_lossy().into_owned();
                        match std::fs::remove_file(&del_path) {
                            Ok(()) => {
                                self.config
                                    .enabled_attachment_packs
                                    .retain(|p| p != &del_str);
                                self.installed_attachment_packs =
                                    scan_attachment_packs_dir(&self.packs_dir);
                                self.attachment_packs = cursor_core::load_raw_attachment_packs(
                                    &self.config.enabled_attachment_packs,
                                );
                                self.attachment_packs_dirty = true;
                                self.status_text = crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.deleted_pack",
                                    &[
                                        (
                                            "kind",
                                            crate::i18n::t(
                                                self.config.language,
                                                "common.pack_kind.attachment",
                                            ),
                                        ),
                                        ("name", &del_name),
                                    ],
                                );
                                self.dirty = true;
                            }
                            Err(err) => {
                                self.status_text = crate::i18n::t_fmt(
                                    self.config.language,
                                    "appearance.delete_pack_failed",
                                    &[
                                        (
                                            "kind",
                                            crate::i18n::t(
                                                self.config.language,
                                                "common.pack_kind.attachment",
                                            ),
                                        ),
                                        ("err", &err.to_string()),
                                    ],
                                );
                            }
                        }
                    }
                });
            }

            ui.add_space(8.0);
            let enabled_pack_n = self.config.enabled_attachment_packs.len();
            let loaded_att_n: usize = self
                .attachment_packs
                .iter()
                .map(|p| p.attachments.len())
                .sum();
            let summary_text = if enabled_pack_n == 0 {
                crate::i18n::t(
                    self.config.language,
                    "appearance.no_attachment_packs_loaded",
                )
                .to_owned()
            } else {
                crate::i18n::t_fmt(
                    self.config.language,
                    "appearance.attachment_loaded_summary",
                    &[
                        ("pack_count", &enabled_pack_n.to_string()),
                        ("att_count", &loaded_att_n.to_string()),
                    ],
                )
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(summary_text)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });
    }
}

fn resolve_loaded_pack_config_indices(
    active_paths: &[String],
    installed_packs: &[crate::pack_io::PackListEntry],
    loaded_count: usize,
) -> Vec<usize> {
    if active_paths.len() == loaded_count {
        return (0..loaded_count).collect();
    }
    let valid: Vec<usize> = active_paths
        .iter()
        .enumerate()
        .filter_map(|(idx, raw)| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            let known_err = installed_packs.iter().any(|p| {
                p.error.is_some()
                    && p.path
                        .as_deref()
                        .is_some_and(|pp| pp.to_string_lossy() == trimmed)
            });
            if known_err {
                None
            } else {
                Some(idx)
            }
        })
        .collect();
    if valid.len() == loaded_count {
        valid
    } else {
        (0..loaded_count.min(active_paths.len())).collect()
    }
}

fn format_pack_capabilities(
    lang: cursor_core::Language,
    caps: cursor_core::PackCapabilities,
) -> String {
    let mut parts = Vec::new();
    if caps.supports_seed {
        parts.push(crate::i18n::t(lang, "common.supports_seed"));
    }
    if caps.supports_path_invert {
        parts.push(crate::i18n::t(lang, "common.supports_invert"));
    }
    if parts.is_empty() {
        crate::i18n::t(lang, "common.fixed_palette").to_owned()
    } else {
        parts.join(" · ")
    }
}
