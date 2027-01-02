use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::marketplace;
use crate::md3_theme::{md3_card, semibold_family, Md3Tokens, PackBadgeColors};
use crate::pack_io::{
    apply_packs_to_renderer_gui, enable_attachment_pack, enable_motion_pack,
    load_motion_registry_paths_for_gui, scan_attachment_packs_dir, scan_motion_packs_dir,
    scan_packs_dir,
};
use crate::widgets::{
    chip_button, outlined_action_button, page_heading, primary_action_button, sub_tab_bar,
};
use crate::SettingsApp;

/// Build the marketplace card metadata for a cursor pack: light/dark counts,
/// seed-color / path-invert capabilities, and a version requirement only when the
/// running client is incompatible with `min_ffc_version`.
fn cursor_card_meta_parts(
    lang: cursor_core::Language,
    entry: &marketplace::CommunityPackEntry,
    installed_stats: Option<(usize, usize, cursor_core::PackCapabilities)>,
) -> Vec<String> {
    let mut parts = Vec::new();
    if entry.kind != marketplace::CommunityPackKind::Cursor {
        return parts;
    }
    let light = entry
        .light_count
        .or_else(|| installed_stats.map(|(l, _, _)| l));
    let dark = entry
        .dark_count
        .or_else(|| installed_stats.map(|(_, d, _)| d));
    match (light, dark) {
        (Some(l), Some(d)) => parts.push(crate::i18n::t_fmt(
            lang,
            "marketplace.light_and_dark_count",
            &[("light", &l.to_string()), ("dark", &d.to_string())],
        )),
        (Some(l), None) => parts.push(crate::i18n::t_fmt(
            lang,
            "marketplace.light_count",
            &[("count", &l.to_string())],
        )),
        (None, Some(d)) => parts.push(crate::i18n::t_fmt(
            lang,
            "marketplace.dark_count",
            &[("count", &d.to_string())],
        )),
        (None, None) => {
            if let Some(ic) = entry.item_count {
                parts.push(crate::i18n::t_fmt(
                    lang,
                    "common.theme_count",
                    &[("count", &ic.to_string())],
                ));
            }
        }
    }
    let supports_seed = entry
        .supports_seed
        .or_else(|| installed_stats.map(|(_, _, c)| c.supports_seed));
    let supports_invert = entry
        .supports_path_invert
        .or_else(|| installed_stats.map(|(_, _, c)| c.supports_path_invert));
    if supports_seed == Some(true) {
        parts.push(crate::i18n::t(lang, "common.supports_seed").to_owned());
    } else if supports_seed == Some(false) {
        parts.push(crate::i18n::t(lang, "common.fixed_palette").to_owned());
    }
    if supports_invert == Some(true) {
        parts.push(crate::i18n::t(lang, "common.supports_invert").to_owned());
    }
    if let Some(min_v) = entry
        .min_ffc_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !marketplace::is_version_compatible(env!("CARGO_PKG_VERSION"), min_v) {
            parts.push(crate::i18n::t_fmt(
                lang,
                "common.requires_min_version",
                &[("ver", min_v)],
            ));
        }
    }
    parts
}

fn motion_event_label(lang: cursor_core::Language, ev: &str) -> Option<&'static str> {
    let key = match ev {
        "move" => "marketplace.event.move",
        "switch" => "marketplace.event.switch",
        "click" => "marketplace.event.click",
        "double_click" => "marketplace.event.double_click",
        "long_press" => "marketplace.event.long_press",
        "scroll" => "marketplace.event.scroll",
        "finder" => "marketplace.event.finder",
        "context" => "marketplace.event.context",
        _ => return None,
    };
    Some(crate::i18n::t(lang, key))
}

/// Build the marketplace card metadata for a motion pack: event coverage,
/// capability tags, and a version requirement only when incompatible.
fn motion_card_meta_parts(
    lang: cursor_core::Language,
    entry: &marketplace::CommunityPackEntry,
) -> Vec<String> {
    let mut parts = Vec::new();
    if entry.kind != marketplace::CommunityPackKind::Motion {
        return parts;
    }
    let event_labels: Vec<&'static str> = entry
        .events
        .iter()
        .filter_map(|e| motion_event_label(lang, e.as_str()))
        .collect();
    if !event_labels.is_empty() {
        parts.push(crate::i18n::t_fmt(
            lang,
            "marketplace.events_covered",
            &[("events", &event_labels.join("/"))],
        ));
    }
    if entry.uses_declarative_waves == Some(true) {
        parts.push(crate::i18n::t(lang, "marketplace.cap.declarative_wave").to_owned());
    }
    if entry.uses_physical_inputs == Some(true) {
        parts.push(crate::i18n::t(lang, "marketplace.cap.physical_input").to_owned());
    }
    if entry.uses_effects == Some(true) {
        parts.push(crate::i18n::t(lang, "marketplace.cap.fx_channel").to_owned());
    }
    if entry.uses_operators == Some(true) {
        parts.push(crate::i18n::t(lang, "marketplace.cap.builtin_operator").to_owned());
    }
    if let Some(min_v) = entry
        .min_ffc_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !marketplace::is_version_compatible(env!("CARGO_PKG_VERSION"), min_v) {
            parts.push(crate::i18n::t_fmt(
                lang,
                "common.requires_min_version",
                &[("ver", min_v)],
            ));
        }
    }
    parts
}

fn is_entry_compatible(entry: &marketplace::CommunityPackEntry) -> bool {
    entry
        .min_ffc_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or(true, |min_v| {
            marketplace::is_version_compatible(env!("CARGO_PKG_VERSION"), min_v)
        })
}

impl SettingsApp {
    fn installed_version_for_entry(&self, entry: &marketplace::CommunityPackEntry) -> Option<&str> {
        let local_path = entry
            .local_filename()
            .ok()
            .map(|name| self.packs_dir.join(name));
        match (entry.kind, local_path.as_ref()) {
            (marketplace::CommunityPackKind::Cursor, Some(lp)) => self
                .installed_packs
                .iter()
                .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                .map(|p| p.version.as_str()),
            (marketplace::CommunityPackKind::Motion, Some(lp)) => self
                .installed_motion_packs
                .iter()
                .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                .map(|p| p.version.as_str()),
            (marketplace::CommunityPackKind::Attachment, Some(lp)) => self
                .installed_attachment_packs
                .iter()
                .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                .map(|p| p.version.as_str()),
            _ => None,
        }
    }

    pub(crate) fn apply_installed_marketplace_pack(
        &mut self,
        outcome: marketplace::InstalledPackOutcome,
    ) {
        if !self.is_config_ready() {
            self.set_status(crate::i18n::t(
                self.config.language,
                "marketplace.config_not_loaded_enable",
            ));
            return;
        }
        let dest_str = outcome.path.to_string_lossy().into_owned();
        let preserve = outcome.preserve_activation;
        match outcome.entry.kind {
            marketplace::CommunityPackKind::Cursor => {
                self.installed_packs = scan_packs_dir(&self.packs_dir);
                let was_active = self
                    .config
                    .active_cursor_pack_paths()
                    .iter()
                    .any(|p| p == &dest_str);
                if !preserve {
                    let mut list = self.config.active_cursor_pack_paths();
                    list.retain(|p| p != &dest_str);
                    list.push(dest_str.clone());
                    self.config.enabled_cursor_packs = list;
                    self.config.pack_path = Some(dest_str);
                }
                if !preserve || was_active {
                    let active = self.config.active_cursor_pack_paths();
                    let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                    self.static_sync_prompt_visible = true;
                    self.dirty = true;
                }
                let msg_key = if preserve {
                    "marketplace.updated_pack"
                } else {
                    "marketplace.installed_and_enabled"
                };
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    msg_key,
                    &[
                        (
                            "kind",
                            crate::i18n::t(self.config.language, "common.pack_kind.cursor"),
                        ),
                        ("name", &outcome.entry.name),
                        ("ver", &outcome.entry.version),
                    ],
                );
            }
            marketplace::CommunityPackKind::Motion => {
                self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                let was_active = self
                    .config
                    .active_motion_pack_paths()
                    .iter()
                    .any(|p| p == &dest_str);
                if !preserve {
                    enable_motion_pack(&mut self.config, dest_str);
                }
                if !preserve || was_active {
                    let (reg, _) =
                        load_motion_registry_paths_for_gui(&self.config.active_motion_pack_paths());
                    self.motion_registry = reg;
                    self.dirty = true;
                }
                let msg_key = if preserve {
                    "marketplace.updated_pack"
                } else {
                    "marketplace.installed_and_enabled"
                };
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    msg_key,
                    &[
                        (
                            "kind",
                            crate::i18n::t(self.config.language, "common.pack_kind.motion"),
                        ),
                        ("name", &outcome.entry.name),
                        ("ver", &outcome.entry.version),
                    ],
                );
            }
            marketplace::CommunityPackKind::Attachment => {
                self.installed_attachment_packs = scan_attachment_packs_dir(&self.packs_dir);
                let was_active = self
                    .config
                    .enabled_attachment_packs
                    .iter()
                    .any(|p| p == &dest_str);
                if !preserve {
                    enable_attachment_pack(&mut self.config, dest_str);
                }
                if !preserve || was_active {
                    self.attachment_packs = cursor_core::load_raw_attachment_packs(
                        &self.config.enabled_attachment_packs,
                    );
                    self.attachment_packs_dirty = true;
                    self.dirty = true;
                }
                let msg_key = if preserve {
                    "marketplace.updated_pack"
                } else {
                    "marketplace.installed_and_enabled"
                };
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    msg_key,
                    &[
                        (
                            "kind",
                            crate::i18n::t(self.config.language, "common.pack_kind.attachment"),
                        ),
                        ("name", &outcome.entry.name),
                        ("ver", &outcome.entry.version),
                    ],
                );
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
        if !self.is_config_ready() {
            self.set_status(crate::i18n::t(
                self.config.language,
                "marketplace.config_not_loaded_toggle",
            ));
            return;
        }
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
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.enabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.cursor"),
                            ),
                            ("name", name),
                        ],
                    )
                } else {
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.disabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.cursor"),
                            ),
                            ("name", name),
                        ],
                    )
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
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.enabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.motion"),
                            ),
                            ("name", name),
                        ],
                    )
                } else {
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.disabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.motion"),
                            ),
                            ("name", name),
                        ],
                    )
                };
                self.dirty = true;
            }
            marketplace::CommunityPackKind::Attachment => {
                self.config
                    .enabled_attachment_packs
                    .retain(|p| p != &path_str);
                if enable {
                    self.config.enabled_attachment_packs.push(path_str);
                }
                self.attachment_packs =
                    cursor_core::load_raw_attachment_packs(&self.config.enabled_attachment_packs);
                self.attachment_packs_dirty = true;
                self.status_text = if enable {
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.enabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.attachment"),
                            ),
                            ("name", name),
                        ],
                    )
                } else {
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.disabled_pack",
                        &[
                            (
                                "kind",
                                crate::i18n::t(self.config.language, "common.pack_kind.attachment"),
                            ),
                            ("name", name),
                        ],
                    )
                };
                self.dirty = true;
            }
        }
    }

    pub(crate) fn render_marketplace(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.marketplace"),
            tokens,
        );

        if !self.marketplace.has_started_initial_load() {
            self.marketplace.request_refresh(ui.ctx());
        }
        if !self.marketplace.has_started_stats_load() {
            self.marketplace.request_stats_refresh(ui.ctx());
        }

        // Top toolbar card: full-width segmented filter bar, rounded search row, and footer links.
        md3_card(ui, tokens, |ui| {
            let prev_filter = self.marketplace.filter;
            let prev_sort = self.marketplace.sort;
            let prev_search = self.marketplace.search.clone();
            sub_tab_bar(
                ui,
                &mut self.marketplace.filter,
                &[
                    (
                        marketplace::MarketFilter::All,
                        crate::i18n::t(self.config.language, "common.all"),
                    ),
                    (
                        marketplace::MarketFilter::Cursor,
                        crate::i18n::t(self.config.language, "appearance.cursor_packs"),
                    ),
                    (
                        marketplace::MarketFilter::Motion,
                        crate::i18n::t(self.config.language, "appearance.motion_packs"),
                    ),
                    (
                        marketplace::MarketFilter::Attachment,
                        crate::i18n::t(self.config.language, "appearance.attachment_packs"),
                    ),
                ],
                tokens,
            );
            if self.marketplace.filter != prev_filter {
                self.marketplace.page = 0;
                if matches!(
                    self.marketplace.filter,
                    marketplace::MarketFilter::Motion | marketplace::MarketFilter::Attachment
                ) {
                    self.marketplace.filter_supports_seed = false;
                    self.marketplace.filter_supports_invert = false;
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let refresh_label = if self.marketplace.is_loading_index() {
                    crate::i18n::t(self.config.language, "common.refreshing")
                } else {
                    crate::i18n::t(self.config.language, "common.refresh_list")
                };
                let refresh_w = 88.0_f32;
                let sort_w = 118.0_f32;
                let search_w = (ui.available_width() - refresh_w - sort_w - 30.0).max(120.0);
                egui::Frame::NONE
                    .fill(tokens.surface_container_high)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.marketplace.search)
                                    .frame(false)
                                    .hint_text(crate::i18n::t(
                                        self.config.language,
                                        "marketplace.search_hint",
                                    ))
                                    .desired_width((search_w - 24.0).max(120.0)),
                            )
                            .changed()
                            && self.marketplace.search != prev_search
                        {
                            self.marketplace.page = 0;
                        }
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if outlined_action_button(
                        ui,
                        refresh_label,
                        egui::vec2(refresh_w, 30.0),
                        14,
                        tokens,
                        !self.marketplace.is_loading_index(),
                    )
                    .on_hover_text(if self.marketplace.is_loading_index() {
                        crate::i18n::t(self.config.language, "marketplace.fetching_index")
                    } else {
                        crate::i18n::t(self.config.language, "marketplace.refresh_index_hover")
                    })
                    .clicked()
                        && !self.marketplace.is_loading_index()
                    {
                        self.marketplace.request_force_refresh(ui.ctx());
                        self.marketplace.request_stats_refresh(ui.ctx());
                    }
                    ui.add_space(6.0);
                    egui::Frame::NONE
                        .fill(tokens.surface_container)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(15))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let sort_hint = if self.marketplace.is_loading_stats() {
                                        crate::i18n::t(
                                            self.config.language,
                                            "marketplace.sort_popular_loading_hover",
                                        )
                                    } else {
                                        crate::i18n::t(
                                            self.config.language,
                                            "marketplace.sort_popular_hover",
                                        )
                                    };
                                    for (mode, label, width, hint) in [
                                        (
                                            marketplace::MarketSort::Default,
                                            crate::i18n::t(
                                                self.config.language,
                                                "marketplace.sort_default",
                                            ),
                                            44.0_f32,
                                            crate::i18n::t(
                                                self.config.language,
                                                "marketplace.sort_default_hover",
                                            ),
                                        ),
                                        (
                                            marketplace::MarketSort::Downloads,
                                            crate::i18n::t(
                                                self.config.language,
                                                "marketplace.sort_popular",
                                            ),
                                            52.0_f32,
                                            sort_hint,
                                        ),
                                    ] {
                                        let selected = self.marketplace.sort == mode;
                                        let fill = if selected {
                                            tokens.primary
                                        } else {
                                            egui::Color32::TRANSPARENT
                                        };
                                        let fg = if selected {
                                            tokens.on_primary
                                        } else {
                                            tokens.on_surface_variant
                                        };
                                        let btn = egui::Button::new(
                                            egui::RichText::new(label)
                                                .size(11.5)
                                                .family(semibold_family())
                                                .color(fg),
                                        )
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(12))
                                        .min_size(egui::vec2(width, 22.0));
                                        if ui.add(btn).on_hover_text(hint).clicked() && !selected {
                                            self.marketplace.sort = mode;
                                        }
                                    }
                                },
                            );
                        });
                    if self.marketplace.sort != prev_sort {
                        self.marketplace.page = 0;
                    }
                });
            });
            ui.add_space(6.0);
            let prev_install_filter = self.marketplace.install_filter;
            let prev_seed_filter = self.marketplace.filter_supports_seed;
            let prev_invert_filter = self.marketplace.filter_supports_invert;
            let (total_updates_count, updatable_entries): (
                usize,
                Vec<marketplace::CommunityPackEntry>,
            ) = if let Some(index) = self.marketplace.index() {
                let mut total = 0usize;
                let mut compat = Vec::new();
                for entry in &index.packs {
                    let has_update = self
                        .installed_version_for_entry(entry)
                        .is_some_and(|v| marketplace::is_newer_version(&entry.version, v));
                    if has_update {
                        total += 1;
                        if is_entry_compatible(entry) {
                            compat.push(entry.clone());
                        }
                    }
                }
                (total, compat)
            } else {
                (0, Vec::new())
            };
            let updates_chip_label = if total_updates_count > 0 {
                crate::i18n::t_fmt(
                    self.config.language,
                    "marketplace.filter_has_update_count",
                    &[("count", &total_updates_count.to_string())],
                )
            } else {
                crate::i18n::t(self.config.language, "marketplace.filter_has_update").to_owned()
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                for (mode, label) in [
                    (
                        marketplace::MarketInstallFilter::NotInstalled,
                        crate::i18n::t(self.config.language, "marketplace.filter_not_installed")
                            .to_owned(),
                    ),
                    (
                        marketplace::MarketInstallFilter::Installed,
                        crate::i18n::t(self.config.language, "marketplace.filter_installed")
                            .to_owned(),
                    ),
                    (
                        marketplace::MarketInstallFilter::HasUpdate,
                        updates_chip_label,
                    ),
                ] {
                    let selected = self.marketplace.install_filter == mode;
                    if chip_button(ui, selected, &label, tokens).clicked() {
                        self.marketplace.install_filter = if selected {
                            marketplace::MarketInstallFilter::All
                        } else {
                            mode
                        };
                    }
                }
                if !updatable_entries.is_empty() {
                    let pending_updates: Vec<marketplace::CommunityPackEntry> = updatable_entries
                        .iter()
                        .filter(|e| !self.marketplace.is_installing(&e.unique_key()))
                        .cloned()
                        .collect();
                    let active_updates = updatable_entries.len() - pending_updates.len();
                    if pending_updates.is_empty() {
                        let busy_label = crate::i18n::t_fmt(
                            self.config.language,
                            "marketplace.updating_all",
                            &[("count", &active_updates.to_string())],
                        );
                        ui.add_enabled(
                            false,
                            egui::Button::new(busy_label)
                                .corner_radius(CornerRadius::same(16))
                                .min_size(egui::vec2(96.0, 26.0)),
                        );
                    } else {
                        let btn_label = crate::i18n::t_fmt(
                            self.config.language,
                            "marketplace.update_all",
                            &[("count", &pending_updates.len().to_string())],
                        );
                        if primary_action_button(
                            ui,
                            &btn_label,
                            egui::vec2(96.0, 26.0),
                            13,
                            tokens,
                            true,
                        )
                        .on_hover_text(crate::i18n::t(
                            self.config.language,
                            "marketplace.update_all_hover",
                        ))
                        .clicked()
                        {
                            self.marketplace.request_update_all(
                                pending_updates,
                                self.packs_dir.clone(),
                                ui.ctx(),
                            );
                        }
                    }
                }
                if matches!(
                    self.marketplace.filter,
                    marketplace::MarketFilter::All | marketplace::MarketFilter::Cursor
                ) {
                    if chip_button(
                        ui,
                        self.marketplace.filter_supports_seed,
                        crate::i18n::t(self.config.language, "marketplace.filter_seed"),
                        tokens,
                    )
                    .on_hover_text(crate::i18n::t(
                        self.config.language,
                        "marketplace.filter_seed_hover",
                    ))
                    .clicked()
                    {
                        self.marketplace.filter_supports_seed =
                            !self.marketplace.filter_supports_seed;
                    }
                    if chip_button(
                        ui,
                        self.marketplace.filter_supports_invert,
                        crate::i18n::t(self.config.language, "common.supports_invert"),
                        tokens,
                    )
                    .on_hover_text(crate::i18n::t(
                        self.config.language,
                        "marketplace.filter_invert_hover",
                    ))
                    .clicked()
                    {
                        self.marketplace.filter_supports_invert =
                            !self.marketplace.filter_supports_invert;
                    }
                }
                if self.marketplace.has_extra_filters()
                    && chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "marketplace.clear_filters"),
                        tokens,
                    )
                    .clicked()
                {
                    self.marketplace.clear_extra_filters();
                }
            });
            if self.marketplace.install_filter != prev_install_filter
                || self.marketplace.filter_supports_seed != prev_seed_filter
                || self.marketplace.filter_supports_invert != prev_invert_filter
            {
                self.marketplace.page = 0;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let source_hint = if let Some(index) = self.marketplace.index() {
                    crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.index_count_label",
                        &[("count", &index.packs.len().to_string())],
                    )
                } else {
                    crate::i18n::t(self.config.language, "marketplace.index_auto_label").to_owned()
                };
                ui.label(
                    egui::RichText::new(source_hint)
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "marketplace.open_repo"),
                        tokens,
                    )
                    .clicked()
                    {
                        ui.ctx()
                            .open_url(egui::OpenUrl::new_tab(marketplace::REPO_URL));
                    }
                    if chip_button(
                        ui,
                        false,
                        crate::i18n::t(self.config.language, "marketplace.submit_pack"),
                        tokens,
                    )
                    .clicked()
                    {
                        ui.ctx()
                            .open_url(egui::OpenUrl::new_tab(marketplace::SUBMIT_ISSUE_URL));
                    }
                });
            });
        });

        ui.add_space(10.0);

        if let Some(err) = self.marketplace.last_error().map(str::to_owned) {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.load_index_failed",
                        &[("err", &err)],
                    ))
                    .size(12.5)
                    .color(tokens.error),
                );
                ui.add_space(6.0);
                if chip_button(
                    ui,
                    false,
                    crate::i18n::t(self.config.language, "common.retry"),
                    tokens,
                )
                .clicked()
                {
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
                        egui::RichText::new(crate::i18n::t(
                            self.config.language,
                            "marketplace.loading_index",
                        ))
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                    );
                });
            });
            return;
        };

        let query = self.marketplace.search.trim().to_ascii_lowercase();
        let install_filter = self.marketplace.install_filter;
        let require_seed = self.marketplace.filter_supports_seed;
        let require_invert = self.marketplace.filter_supports_invert;
        let mut filtered: Vec<marketplace::CommunityPackEntry> = entries
            .into_iter()
            .filter(|entry| match self.marketplace.filter {
                marketplace::MarketFilter::All => true,
                marketplace::MarketFilter::Cursor => {
                    entry.kind == marketplace::CommunityPackKind::Cursor
                }
                marketplace::MarketFilter::Motion => {
                    entry.kind == marketplace::CommunityPackKind::Motion
                }
                marketplace::MarketFilter::Attachment => {
                    entry.kind == marketplace::CommunityPackKind::Attachment
                }
            })
            .filter(|entry| {
                if require_seed && entry.supports_seed != Some(true) {
                    return false;
                }
                if require_invert && entry.supports_path_invert != Some(true) {
                    return false;
                }
                if install_filter != marketplace::MarketInstallFilter::All {
                    let installed_ver = self.installed_version_for_entry(entry);
                    let matches = match install_filter {
                        marketplace::MarketInstallFilter::All => true,
                        marketplace::MarketInstallFilter::NotInstalled => installed_ver.is_none(),
                        marketplace::MarketInstallFilter::Installed => installed_ver.is_some(),
                        marketplace::MarketInstallFilter::HasUpdate => installed_ver
                            .is_some_and(|v| marketplace::is_newer_version(&entry.version, v)),
                    };
                    if !matches {
                        return false;
                    }
                }
                true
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
        marketplace::sort_entries(
            &mut filtered,
            self.marketplace.sort,
            self.marketplace.stats(),
        );

        if filtered.is_empty() {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "marketplace.no_matching_packs",
                    ))
                    .size(12.5)
                    .color(tokens.on_surface_variant),
                );
            });
            return;
        }

        let total_filtered = filtered.len();
        let (current_page, total_pages, page_start, page_end) = marketplace::paginate_range(
            total_filtered,
            self.marketplace.page,
            marketplace::MARKET_PAGE_SIZE,
        );
        self.marketplace.page = current_page;

        let active_cursor_paths = self.config.active_cursor_pack_paths();
        let active_motion_paths = self.config.active_motion_pack_paths();
        let active_attachment_paths = self.config.enabled_attachment_packs.clone();
        let theme = self.config.theme;
        let stats_snapshot = self.marketplace.stats().cloned();

        for (page_offset, entry) in filtered
            .into_iter()
            .skip(page_start)
            .take(page_end - page_start)
            .enumerate()
        {
            let rank = page_start + page_offset + 1;
            let pack_downloads = stats_snapshot
                .as_ref()
                .and_then(|s| s.pack_downloads(&entry));
            let key = entry.unique_key();
            let preview_req = entry.preview_request_for_theme(theme);
            if let Some((url, cache_key)) = preview_req.as_ref() {
                self.marketplace
                    .request_preview_with_key(url, cache_key, ui.ctx());
            }

            let local_filename = entry.local_filename().ok();
            let local_path = local_filename
                .as_ref()
                .map(|name| self.packs_dir.join(name));
            let local_path_str = local_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let installed_cursor_meta = match (entry.kind, local_path.as_ref()) {
                (marketplace::CommunityPackKind::Cursor, Some(lp)) => self
                    .installed_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| {
                        (
                            p.version.clone(),
                            p.light_count,
                            p.dark_count,
                            p.capabilities,
                        )
                    }),
                _ => None,
            };
            let installed_version: Option<String> = match (entry.kind, local_path.as_ref()) {
                (marketplace::CommunityPackKind::Cursor, Some(_)) => {
                    installed_cursor_meta.as_ref().map(|(v, _, _, _)| v.clone())
                }
                (marketplace::CommunityPackKind::Motion, Some(lp)) => self
                    .installed_motion_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                (marketplace::CommunityPackKind::Attachment, Some(lp)) => self
                    .installed_attachment_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                _ => None,
            };
            let installed_cursor_stats = installed_cursor_meta.map(|(_, l, d, caps)| (l, d, caps));
            let is_active = match (entry.kind, local_path_str.as_deref()) {
                (marketplace::CommunityPackKind::Cursor, Some(ps)) => {
                    active_cursor_paths.iter().any(|p| p == ps)
                }
                (marketplace::CommunityPackKind::Motion, Some(ps)) => {
                    active_motion_paths.iter().any(|p| p == ps)
                }
                (marketplace::CommunityPackKind::Attachment, Some(ps)) => {
                    active_attachment_paths.iter().any(|p| p == ps)
                }
                _ => false,
            };
            let is_installing = self.marketplace.is_installing(&key);

            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    if self.marketplace.sort == marketplace::MarketSort::Downloads
                        && pack_downloads.is_some_and(|n| n > 0)
                    {
                        let (rank_bg, rank_fg) = if rank <= 3 {
                            (tokens.primary_container, tokens.on_primary_container)
                        } else {
                            (tokens.surface_container_high, tokens.on_surface_variant)
                        };
                        egui::Frame::NONE
                            .fill(rank_bg)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!("#{rank}"))
                                        .size(10.5)
                                        .family(semibold_family())
                                        .color(rank_fg),
                                );
                            });
                    }
                    ui.label(
                        egui::RichText::new(&entry.name)
                            .size(14.5)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    );
                    let badge_colors = match entry.kind {
                        marketplace::CommunityPackKind::Cursor => PackBadgeColors::cursor(theme),
                        marketplace::CommunityPackKind::Motion => PackBadgeColors::motion(theme),
                        marketplace::CommunityPackKind::Attachment => {
                            PackBadgeColors::attachment(theme)
                        }
                    };
                    egui::Frame::NONE
                        .fill(badge_colors.bg)
                        .stroke(Stroke::new(1.0_f32, badge_colors.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(entry.kind.label())
                                    .size(10.5)
                                    .family(semibold_family())
                                    .color(badge_colors.fg),
                            );
                        });
                    ui.label(
                        egui::RichText::new(format!("v{}", entry.version))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );
                    let has_update = installed_version
                        .as_deref()
                        .is_some_and(|v| marketplace::is_newer_version(&entry.version, v));
                    if has_update {
                        egui::Frame::NONE
                            .fill(tokens.primary_container)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "marketplace.filter_has_update",
                                    ))
                                    .size(10.0)
                                    .family(semibold_family())
                                    .color(tokens.on_primary_container),
                                );
                            });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_installing {
                            let busy_key = if installed_version.is_some() {
                                "marketplace.updating"
                            } else {
                                "appearance.downloading"
                            };
                            ui.add_enabled(
                                false,
                                egui::Button::new(crate::i18n::t(self.config.language, busy_key))
                                    .corner_radius(CornerRadius::same(16))
                                    .min_size(egui::vec2(84.0, 28.0)),
                            );
                        } else if has_update {
                            if primary_action_button(
                                ui,
                                crate::i18n::t(self.config.language, "marketplace.update_pack"),
                                egui::vec2(88.0, 28.0),
                                16,
                                tokens,
                                true,
                            )
                            .on_hover_text(crate::i18n::t(
                                self.config.language,
                                "marketplace.update_pack_hover",
                            ))
                            .clicked()
                            {
                                self.marketplace.request_update(
                                    entry.clone(),
                                    self.packs_dir.clone(),
                                    ui.ctx(),
                                );
                            }
                        } else if installed_version.is_some() {
                            if let Some(ps) = local_path_str.clone() {
                                let (btn_text, enable) = if is_active {
                                    (
                                        crate::i18n::t(self.config.language, "marketplace.disable"),
                                        false,
                                    )
                                } else {
                                    (
                                        crate::i18n::t(
                                            self.config.language,
                                            "marketplace.enable_now",
                                        ),
                                        true,
                                    )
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
                        } else if primary_action_button(
                            ui,
                            crate::i18n::t(self.config.language, "marketplace.download_and_enable"),
                            egui::vec2(88.0, 28.0),
                            16,
                            tokens,
                            true,
                        )
                        .clicked()
                        {
                            self.marketplace.request_install(
                                entry.clone(),
                                self.packs_dir.clone(),
                                ui.ctx(),
                            );
                        }
                    });
                });

                let mut meta_parts: Vec<String> = Vec::new();
                if !entry.author.trim().is_empty() {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.author_meta",
                        &[("author", entry.author.trim())],
                    ));
                }
                if let Some(lic) = entry.license.as_deref().filter(|s| !s.trim().is_empty()) {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.license_meta",
                        &[("lic", lic)],
                    ));
                }
                if entry.size_bytes > 0 {
                    meta_parts.push(format!("{:.1} KB", entry.size_bytes as f64 / 1024.0));
                }
                if let Some(downloads) = pack_downloads {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "common.downloads_count",
                        &[("count", &marketplace::format_download_count(downloads))],
                    ));
                }
                meta_parts.extend(cursor_card_meta_parts(
                    self.config.language,
                    &entry,
                    installed_cursor_stats,
                ));
                meta_parts.extend(motion_card_meta_parts(self.config.language, &entry));
                if entry.kind != marketplace::CommunityPackKind::Cursor {
                    if let Some(ic) = entry.item_count {
                        meta_parts.push(crate::i18n::t_fmt(
                            self.config.language,
                            "common.theme_count",
                            &[("count", &ic.to_string())],
                        ));
                    }
                }
                if let Some(mc) = entry.motion_count {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.motion_count_meta",
                        &[("count", &mc.to_string())],
                    ));
                }
                if let Some(ac) = entry.attachment_count {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.attachment_count_meta",
                        &[("count", &ac.to_string())],
                    ));
                }
                if let Some(pc) = entry.preset_count.filter(|&n| n > 0) {
                    meta_parts.push(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.preset_count_meta",
                        &[("count", &pc.to_string())],
                    ));
                }
                let homepage_url = entry
                    .homepage
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| u.starts_with("https://"));
                if !meta_parts.is_empty() || homepage_url.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        if !meta_parts.is_empty() {
                            ui.label(
                                egui::RichText::new(meta_parts.join(" · "))
                                    .size(11.0)
                                    .color(tokens.on_surface_variant),
                            );
                        }
                        if let Some(url) = homepage_url {
                            if ui
                                .link(
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "marketplace.homepage",
                                    ))
                                    .size(11.0),
                                )
                                .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        }
                    });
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

                if entry.kind == marketplace::CommunityPackKind::Motion
                    && !entry.motion_names.is_empty()
                {
                    ui.add_space(6.0);
                    let items: Vec<(usize, &str)> = entry
                        .motion_names
                        .iter()
                        .map(String::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .enumerate()
                        .collect();
                    if !items.is_empty() {
                        let box_id = format!("marketplace_motions_{key}");
                        let _ = crate::widgets::dashed_collapsible_chip_box_labeled(
                            ui, &box_id, &items, None, "", tokens,
                        );
                    }
                }

                if let Some((url, cache_key)) = preview_req.as_ref() {
                    ui.add_space(6.0);
                    const PREVIEW_HEIGHT: f32 = 150.0;
                    let container_w = ui.available_width().max(120.0);
                    egui::Frame::NONE
                        .fill(tokens.surface_container)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(10))
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(container_w, PREVIEW_HEIGHT));
                            ui.set_max_size(egui::vec2(container_w, PREVIEW_HEIGHT));
                            ui.centered_and_justified(|ui| {
                                if let Some(handle) = self.marketplace.preview_texture(cache_key) {
                                    let size = handle.size_vec2();
                                    let pad_w = (container_w - 16.0).max(80.0);
                                    let pad_h = PREVIEW_HEIGHT - 16.0;
                                    let scale = (pad_w / size.x.max(1.0))
                                        .min(pad_h / size.y.max(1.0))
                                        .min(1.0);
                                    let display = size * scale;
                                    let resp = ui
                                        .add(
                                            egui::Image::from_texture(handle)
                                                .sense(egui::Sense::click())
                                                .corner_radius(CornerRadius::same(8))
                                                .fit_to_exact_size(display),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(crate::i18n::t(
                                            self.config.language,
                                            "marketplace.click_zoom_preview",
                                        ));
                                    if resp.clicked() {
                                        self.marketplace.lightbox_preview =
                                            Some((entry.name.clone(), cache_key.clone()));
                                    }
                                } else if self.marketplace.preview_failed(cache_key) {
                                    if chip_button(
                                        ui,
                                        false,
                                        crate::i18n::t(
                                            self.config.language,
                                            "marketplace.preview_failed_retry",
                                        ),
                                        tokens,
                                    )
                                    .clicked()
                                    {
                                        self.marketplace.retry_preview_with_key(
                                            url,
                                            cache_key,
                                            ui.ctx(),
                                        );
                                    }
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(
                                            egui::RichText::new(crate::i18n::t(
                                                self.config.language,
                                                "marketplace.preview_loading",
                                            ))
                                            .size(11.0)
                                            .color(tokens.on_surface_variant),
                                        );
                                    });
                                }
                            });
                        });
                }

                if let Some(err) = self.marketplace.install_error(&key) {
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(err).size(11.5).color(tokens.error));
                }
            });
            ui.add_space(8.0);
        }

        if total_pages > 1 {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let prev_enabled = current_page > 0;
                if ui
                    .add_enabled(
                        prev_enabled,
                        egui::Button::new(crate::i18n::t(
                            self.config.language,
                            "marketplace.prev_page",
                        ))
                        .corner_radius(CornerRadius::same(12)),
                    )
                    .clicked()
                {
                    self.marketplace.page = current_page.saturating_sub(1);
                }
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t_fmt(
                        self.config.language,
                        "marketplace.page_indicator",
                        &[
                            ("page", &(current_page + 1).to_string()),
                            ("total_pages", &total_pages.to_string()),
                            ("total", &total_filtered.to_string()),
                        ],
                    ))
                    .size(12.0)
                    .color(tokens.on_surface_variant),
                );
                ui.add_space(8.0);
                let next_enabled = current_page + 1 < total_pages;
                if ui
                    .add_enabled(
                        next_enabled,
                        egui::Button::new(crate::i18n::t(
                            self.config.language,
                            "marketplace.next_page",
                        ))
                        .corner_radius(CornerRadius::same(12)),
                    )
                    .clicked()
                {
                    self.marketplace.page = current_page + 1;
                }
            });
            ui.add_space(6.0);
        }

        // Lightbox overlay when a preview image is clicked.
        if let Some((title, url)) = self.marketplace.lightbox_preview.clone() {
            let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let screen = ui.ctx().screen_rect();
            let card_max_w = (screen.width() * 0.88).max(240.0);
            let card_max_h = (screen.height() * 0.84).max(180.0);
            let header_h = 30.0_f32;
            let card_pad = 14.0_f32;
            let gap_h = 8.0_f32;

            egui::Area::new(egui::Id::new("marketplace_preview_lightbox_bg"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ui.ctx(), |ui| {
                    let (bg_rect, bg_resp) =
                        ui.allocate_exact_size(screen.size(), egui::Sense::click());
                    ui.painter().rect_filled(
                        bg_rect,
                        CornerRadius::ZERO,
                        egui::Color32::from_black_alpha(180),
                    );
                    if bg_resp.clicked() {
                        close = true;
                    }
                });

            egui::Area::new(egui::Id::new("marketplace_preview_lightbox_card"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::NONE
                        .fill(tokens.surface_container_low)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(card_pad as i8))
                        .show(ui, |ui| {
                            let inner_w = (card_max_w - card_pad * 2.0).max(180.0);
                            let max_img_h =
                                (card_max_h - card_pad * 2.0 - header_h - gap_h).max(100.0);
                            let img_size = self.marketplace.preview_texture(&url).map(|handle| {
                                let size = handle.size_vec2();
                                let scale =
                                    (inner_w / size.x.max(1.0)).min(max_img_h / size.y.max(1.0));
                                size * scale
                            });
                            let content_w = img_size.map(|s| s.x.max(200.0)).unwrap_or(240.0);
                            ui.set_width(content_w);

                            ui.allocate_ui_with_layout(
                                egui::vec2(content_w, header_h),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&title)
                                                .size(14.0)
                                                .family(semibold_family())
                                                .color(tokens.on_surface),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if chip_button(
                                                ui,
                                                false,
                                                crate::i18n::t(
                                                    self.config.language,
                                                    "common.close",
                                                ),
                                                tokens,
                                            )
                                            .clicked()
                                            {
                                                close = true;
                                            }
                                        },
                                    );
                                },
                            );
                            ui.add_space(gap_h);
                            if let (Some(handle), Some(display)) =
                                (self.marketplace.preview_texture(&url), img_size)
                            {
                                ui.add(
                                    egui::Image::from_texture(handle)
                                        .corner_radius(CornerRadius::same(10))
                                        .fit_to_exact_size(display),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(crate::i18n::t(
                                        self.config.language,
                                        "marketplace.preview_unavailable",
                                    ))
                                    .size(12.0)
                                    .color(tokens.on_surface_variant),
                                );
                            }
                        });
                });
            if close {
                self.marketplace.lightbox_preview = None;
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/pages_marketplace.rs"]
mod tests;
