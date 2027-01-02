use std::path::Path;

use cursor_core::Config;
use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens};
use crate::updater::{format_bytes_human, UpdateStatus};
use crate::widgets::{
    outlined_action_button, page_heading, primary_action_button, sub_tab_bar_compact,
};
use crate::{IssueTemplate, SettingsApp};

pub(crate) const REPO_URL: &str = "https://github.com/AdrianoHG/Filide-Fluctus-Cursor";
const UPSTREAM_REPO_URL: &str = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor";
pub(crate) const RELEASES_URL: &str = "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases";
pub(crate) const ISSUES_NEW_URL: &str =
    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new";
pub(crate) const FILIDE_CURSOR_URL: &str = "https://github.com/FloranceYeh/Filide-Cursor";
pub(crate) const FILIDE_FONT_URL: &str = "https://github.com/FloranceYeh/Filide-Font";
pub(crate) const MAX_ISSUE_URL_LEN: usize = 6000;
const BUG_DESC_PLACEHOLDER_KEY: &str = "about.issue_template.bug_placeholder";
const FEATURE_DESC_PLACEHOLDER_KEY: &str = "about.issue_template.feature_placeholder";
const QUESTION_DESC_PLACEHOLDER_KEY: &str = "about.issue_template.question_placeholder";

/// Vector geometry for the rounded trapezoid cursor silhouette (matches `scripts/generate_pack_icons.py`).
pub(crate) fn rounded_polygon_points(
    points: &[(f32, f32)],
    radii: &[f32],
    steps: usize,
) -> Vec<egui::Pos2> {
    let mut out = Vec::with_capacity(points.len() * (steps + 1));
    let n = points.len();
    for i in 0..n {
        let p_prev = points[(i + n - 1) % n];
        let p_curr = points[i];
        let p_next = points[(i + 1) % n];
        let v1 = (p_prev.0 - p_curr.0, p_prev.1 - p_curr.1);
        let v2 = (p_next.0 - p_curr.0, p_next.1 - p_curr.1);
        let l1 = v1.0.hypot(v1.1);
        let l2 = v2.0.hypot(v2.1);
        let d = radii[i].min(l1 * 0.45).min(l2 * 0.45);
        let u1 = (v1.0 / l1, v1.1 / l1);
        let u2 = (v2.0 / l2, v2.1 / l2);
        let a = (p_curr.0 + u1.0 * d, p_curr.1 + u1.1 * d);
        let b = (p_curr.0 + u2.0 * d, p_curr.1 + u2.1 * d);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let mt = 1.0 - t;
            let x = mt * mt * a.0 + 2.0 * mt * t * p_curr.0 + t * t * b.0;
            let y = mt * mt * a.1 + 2.0 * mt * t * p_curr.1 + t * t * b.1;
            out.push(egui::pos2(x, y));
        }
    }
    out
}

pub(crate) fn draw_vector_app_icon(ui: &mut egui::Ui, size: f32, tokens: Md3Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), tokens.surface_container_high);
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );

    let raw = [
        (-0.34_f32, -0.45_f32),
        (0.36_f32, -0.02_f32),
        (0.20_f32, 0.41_f32),
        (-0.34_f32, 0.34_f32),
    ];
    let radii = [0.14_f32, 0.16_f32, 0.16_f32, 0.15_f32];
    let scale = size * 0.72;
    let center = rect.center();
    let pts: Vec<egui::Pos2> = rounded_polygon_points(&raw, &radii, 12)
        .into_iter()
        .map(|p| egui::pos2(center.x + p.x * scale, center.y + p.y * scale))
        .collect();
    painter.add(egui::Shape::closed_line(
        pts,
        Stroke::new((size * 0.068).max(2.2), tokens.on_surface),
    ));
}

pub(crate) fn pack_file_names(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            p.rsplit(['/', '\\'])
                .find(|seg| !seg.is_empty())
                .unwrap_or(p.as_str())
                .to_owned()
        })
        .collect()
}

pub(crate) fn format_pack_list(
    paths: &[String],
    builtin_name: &str,
    lang: cursor_core::Language,
) -> String {
    let names = pack_file_names(paths);
    if names.is_empty() {
        crate::i18n::t_fmt(
            lang,
            "about.issue_template.builtin_base",
            &[("name", builtin_name)],
        )
    } else {
        let joined = names.join(", ");
        crate::i18n::t_fmt(
            lang,
            "about.issue_template.builtin_base_plus",
            &[("name", builtin_name), ("names", &joined)],
        )
    }
}

pub(crate) fn build_diagnostics_text(
    config: &Config,
    os_version: &str,
    elevated: Option<bool>,
    dpi: Option<u32>,
) -> String {
    let lang = config.language;
    let dpi_text = dpi
        .map(|dpi| format!("{dpi} ({}%)", ((dpi as f32 / 96.0) * 100.0).round() as u32))
        .unwrap_or_else(|| crate::i18n::t(lang, "about.issue_template.na").into());
    let cursor_packs = config.active_cursor_pack_paths();
    let motion_packs = config.active_motion_pack_paths();
    let attachment_packs = config.enabled_attachment_packs.clone();
    let max_fps_s = config.max_fps.to_string();
    let yield_fs_s = config.yield_on_fullscreen.to_string();
    let yield_el_s = config.yield_on_elevated.to_string();
    let exclude_cap_s = config.exclude_from_capture.to_string();
    let ss2x_s = config.supersample_2x.to_string();
    let cursor_packs_s = format_pack_list(&cursor_packs, "Filide Cursor", lang);
    let motion_packs_s = format_pack_list(&motion_packs, "Fluctus Motion", lang);
    let attachment_packs_s = if attachment_packs.is_empty() {
        crate::i18n::t(lang, "about.issue_template.none").to_owned()
    } else {
        attachment_packs
            .iter()
            .map(|p| {
                std::path::Path::new(p)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(p.as_str())
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    crate::i18n::t_fmt(
        lang,
        "about.issue_template.diag_block",
        &[
            (
                "version_prefix",
                if crate::is_debug_mode() { "" } else { "v" },
            ),
            ("version", crate::raw_version_for_diag()),
            ("os_version", os_version),
            ("arch", std::env::consts::ARCH),
            (
                "elevated",
                match elevated {
                    Some(true) => crate::i18n::t(lang, "about.issue_template.yes"),
                    Some(false) => crate::i18n::t(lang, "about.issue_template.no"),
                    None => crate::i18n::t(lang, "about.issue_template.na"),
                },
            ),
            ("dpi_text", &dpi_text),
            ("max_fps", &max_fps_s),
            ("yield_fs", &yield_fs_s),
            ("yield_el", &yield_el_s),
            ("exclude_cap", &exclude_cap_s),
            (
                "remote_compat",
                config.resolved_remote_control_compat().as_str(),
            ),
            ("ss2x", &ss2x_s),
            ("cursor_packs", &cursor_packs_s),
            ("motion_packs", &motion_packs_s),
            ("attachment_packs", &attachment_packs_s),
        ],
    )
}

pub(crate) fn default_issue_title(template: IssueTemplate) -> &'static str {
    match template {
        IssueTemplate::BugReport => "[Bug] ",
        IssueTemplate::FeatureRequest => "[Feature] ",
        IssueTemplate::Question => "[Question] ",
    }
}

/// GitHub label that should be attached to the new issue for the given template.
/// The names must exist in the repository so GitHub pre-selects them on the new-issue page.
pub(crate) fn default_issue_label(template: IssueTemplate) -> &'static str {
    match template {
        IssueTemplate::BugReport => "bug",
        IssueTemplate::FeatureRequest => "enhancement",
        IssueTemplate::Question => "question",
    }
}

pub(crate) fn is_empty_or_default_issue_title(title: &str, template: IssueTemplate) -> bool {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return true;
    }
    trimmed.eq_ignore_ascii_case(default_issue_title(template).trim())
        || ["[Bug]", "[Feature]", "[Question]"]
            .iter()
            .any(|prefix| trimmed.eq_ignore_ascii_case(prefix))
}

/// True when the title carries actual user text beyond the template prefix
/// (e.g. `[Bug] 光标闪烁`). The issue title is a required field: a blank title
/// or a bare template prefix is not submittable.
pub(crate) fn has_issue_title(template: IssueTemplate, title: &str) -> bool {
    !is_empty_or_default_issue_title(title, template)
}

/// Returns the trimmed title to submit. The title is required: blank or
/// template-prefix-only titles are rejected by `has_issue_title` before submit
/// and are never auto-filled from the description.
pub(crate) fn resolve_issue_title(title: &str) -> String {
    title.trim().to_owned()
}

pub(crate) fn build_issue_title_only_url(title: &str, labels: &[&str]) -> String {
    let trimmed_title = title.trim();
    let labels_query = labels_query_suffix(labels);
    if trimmed_title.is_empty() {
        return match labels_query.strip_prefix('&') {
            Some(query) => format!("{ISSUES_NEW_URL}?{query}"),
            None => ISSUES_NEW_URL.to_owned(),
        };
    }
    let url = format!(
        "{ISSUES_NEW_URL}?title={}{labels_query}",
        percent_encode_query_value(trimmed_title)
    );
    if url.len() > MAX_ISSUE_URL_LEN {
        ISSUES_NEW_URL.to_owned()
    } else {
        url
    }
}

fn labels_query_suffix(labels: &[&str]) -> String {
    let names: Vec<&str> = labels
        .iter()
        .map(|label| label.trim())
        .filter(|label| !label.is_empty())
        .collect();
    if names.is_empty() {
        return String::new();
    }
    let encoded = names
        .iter()
        .map(|label| percent_encode_query_value(label))
        .collect::<Vec<_>>()
        .join(",");
    format!("&labels={encoded}")
}

pub(crate) fn build_issue_url(title: &str, body: &str, labels: &[&str]) -> String {
    let encoded_body = percent_encode_query_value(body);
    let labels_query = labels_query_suffix(labels);
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        format!("{ISSUES_NEW_URL}?body={encoded_body}{labels_query}")
    } else {
        format!(
            "{ISSUES_NEW_URL}?title={}&body={encoded_body}{labels_query}",
            percent_encode_query_value(trimmed_title)
        )
    }
}

pub(crate) fn build_issue_template(
    template: IssueTemplate,
    config: &Config,
    os_version: &str,
    elevated: Option<bool>,
    dpi: Option<u32>,
) -> String {
    let lang = config.language;
    let diag = build_diagnostics_text(config, os_version, elevated, dpi);
    match template {
        IssueTemplate::BugReport => crate::i18n::t_fmt(
            lang,
            "about.issue_template.bug_body",
            &[
                ("desc", crate::i18n::t(lang, BUG_DESC_PLACEHOLDER_KEY)),
                ("diag", &diag),
            ],
        ),
        IssueTemplate::FeatureRequest => crate::i18n::t_fmt(
            lang,
            "about.issue_template.feature_body",
            &[
                ("desc", crate::i18n::t(lang, FEATURE_DESC_PLACEHOLDER_KEY)),
                ("diag", &diag),
            ],
        ),
        IssueTemplate::Question => crate::i18n::t_fmt(
            lang,
            "about.issue_template.question_body",
            &[
                ("desc", crate::i18n::t(lang, QUESTION_DESC_PLACEHOLDER_KEY)),
                ("diag", &diag),
            ],
        ),
    }
}

pub(crate) fn percent_encode_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 32);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

impl SettingsApp {
    pub(crate) fn render_playground(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.about"),
            tokens,
        );

        // Top Hero card: vector icon + title + version badge + tagline, Star & Releases on next row.
        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                draw_vector_app_icon(ui, 64.0, tokens);
                ui.add_space(10.0);

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Filide Fluctus Cursor")
                                .size(17.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(4.0);
                        egui::Frame::NONE
                            .fill(tokens.primary_container)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(crate::display_version_label())
                                        .size(11.0)
                                        .family(semibold_family())
                                        .color(tokens.on_surface),
                                );
                            });
                    });
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(crate::i18n::t(self.config.language, "about.tagline"))
                            .size(12.0)
                            .color(tokens.on_surface_variant),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                self.config.language,
                                "about.license_label",
                            ))
                            .size(12.5)
                            .color(tokens.on_surface_variant),
                        );
                        ui.label(
                            egui::RichText::new("GPL-3.0-only")
                                .size(12.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                self.config.language,
                                "about.author_label",
                            ))
                            .size(12.0)
                            .color(tokens.on_surface_variant),
                        );
                        if let Some(app_stats) = self
                            .marketplace
                            .stats()
                            .and_then(|s| s.app.as_ref())
                            .filter(|a| a.total_downloads > 0)
                        {
                            let resp = ui.label(
                                egui::RichText::new(crate::i18n::t_fmt(
                                    self.config.language,
                                    "about.total_downloads",
                                    &[(
                                        "count",
                                        &crate::marketplace::format_download_count(
                                            app_stats.total_downloads,
                                        ),
                                    )],
                                ))
                                .size(12.0)
                                .color(tokens.on_surface_variant),
                            );
                            if let Some(tag) = app_stats
                                .latest_tag
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                            {
                                if app_stats.latest_downloads > 0 {
                                    resp.on_hover_text(crate::i18n::t_fmt(
                                        self.config.language,
                                        "about.releases_downloads_hover",
                                        &[
                                            ("tag", tag),
                                            (
                                                "count",
                                                &crate::marketplace::format_download_count(
                                                    app_stats.latest_downloads,
                                                ),
                                            ),
                                        ],
                                    ));
                                }
                            }
                        }
                    });
                });
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if primary_action_button(
                    ui,
                    crate::i18n::t(self.config.language, "about.star_repo"),
                    egui::vec2(0.0, 32.0),
                    16,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t(
                    self.config.language,
                    "about.star_repo_hover",
                ))
                .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
                }

                ui.add_space(6.0);

                if outlined_action_button(ui, "Releases ↗", egui::vec2(0.0, 32.0), 16, tokens, true)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(crate::i18n::t(self.config.language, "about.releases_hover"))
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(RELEASES_URL));
                }
            });
        });

        ui.add_space(10.0);
        self.render_update_card(ui, tokens);
        ui.add_space(10.0);

        let avail_w = ui.available_width().max(260.0);
        // Leave a small bottom margin so the Issue card fills the viewport without triggering outer scroll.
        let remaining_h = (ui.available_height() - 12.0).max(260.0);
        let two_column = avail_w >= 540.0;

        let render_left_cards = |app: &mut Self, ui: &mut egui::Ui| {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        app.config.language,
                        "about.related_projects",
                    ))
                    .size(14.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
                );
                ui.add_space(8.0);

                for (label, url, hint) in [
                    (
                        "Filide Fluctus Cursor ↗",
                        UPSTREAM_REPO_URL,
                        crate::i18n::t(app.config.language, "about.project_ffc_desc"),
                    ),
                    (
                        "Filide Cursor ↗",
                        FILIDE_CURSOR_URL,
                        crate::i18n::t(app.config.language, "about.project_fc_desc"),
                    ),
                    (
                        "Filide Font ↗",
                        FILIDE_FONT_URL,
                        crate::i18n::t(app.config.language, "about.project_ff_desc"),
                    ),
                ] {
                    if outlined_action_button(
                        ui,
                        label,
                        egui::vec2(ui.available_width(), 32.0),
                        10,
                        tokens,
                        true,
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(hint)
                    .clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                    ui.add_space(6.0);
                }
            });

            ui.add_space(10.0);

            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(app.config.language, "about.quick_actions"))
                        .size(14.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add_space(8.0);

                if outlined_action_button(
                    ui,
                    crate::i18n::t(app.config.language, "about.open_config_dir"),
                    egui::vec2(ui.available_width(), 32.0),
                    10,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t(
                    app.config.language,
                    "about.open_config_dir_hover",
                ))
                .clicked()
                {
                    let dir = app
                        .config_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."));
                    match app.services.open_folder(dir) {
                        Ok(()) => {
                            app.issue_feedback = Some(
                                crate::i18n::t(app.config.language, "about.opened_config_dir")
                                    .to_owned(),
                            );
                        }
                        Err(err) => {
                            app.issue_feedback = Some(crate::i18n::t_fmt(
                                app.config.language,
                                "about.open_config_dir_failed",
                                &[("err", &err.to_string())],
                            ));
                        }
                    }
                }

                ui.add_space(6.0);
                if outlined_action_button(
                    ui,
                    crate::i18n::t(app.config.language, "about.open_packs_dir"),
                    egui::vec2(ui.available_width(), 32.0),
                    10,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t(
                    app.config.language,
                    "about.open_packs_dir_hover",
                ))
                .clicked()
                {
                    let dir = app.packs_dir.clone();
                    if let Err(err) = std::fs::create_dir_all(&dir) {
                        app.issue_feedback = Some(crate::i18n::t_fmt(
                            app.config.language,
                            "about.create_packs_dir_failed",
                            &[("err", &err.to_string())],
                        ));
                    } else {
                        match app.services.open_folder(&dir) {
                            Ok(()) => {
                                app.issue_feedback = Some(
                                    crate::i18n::t(app.config.language, "about.opened_packs_dir")
                                        .to_owned(),
                                );
                            }
                            Err(err) => {
                                app.issue_feedback = Some(crate::i18n::t_fmt(
                                    app.config.language,
                                    "about.open_packs_dir_failed",
                                    &[("err", &err.to_string())],
                                ));
                            }
                        }
                    }
                }

                ui.add_space(6.0);
                if outlined_action_button(
                    ui,
                    crate::i18n::t(app.config.language, "about.clear_market_cache"),
                    egui::vec2(ui.available_width(), 32.0),
                    10,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(crate::i18n::t(
                    app.config.language,
                    "about.clear_market_cache_hover",
                ))
                .clicked()
                {
                    match app.marketplace.clear_cache() {
                        Ok(0) => {
                            app.issue_feedback = Some(
                                crate::i18n::t(app.config.language, "about.cleared_cache_empty")
                                    .to_owned(),
                            );
                        }
                        Ok(freed) => {
                            let size_label = if freed >= 1024 * 1024 {
                                format!("{:.2} MB", freed as f64 / (1024.0 * 1024.0))
                            } else {
                                format!("{:.1} KB", freed as f64 / 1024.0)
                            };
                            app.issue_feedback = Some(crate::i18n::t_fmt(
                                app.config.language,
                                "about.cleared_cache_size",
                                &[("size", &size_label)],
                            ));
                        }
                        Err(err) => {
                            app.issue_feedback = Some(crate::i18n::t_fmt(
                                app.config.language,
                                "about.clear_cache_failed",
                                &[("err", &err.to_string())],
                            ));
                        }
                    }
                }
            });
        };

        let render_issue_card = |app: &mut Self, ui: &mut egui::Ui, card_w: f32, card_h: f32| {
            let card_inner_w = (card_w - 30.0).max(180.0);
            let card_inner_h = (card_h - 30.0).max(200.0);
            egui::Frame::NONE
                .fill(tokens.surface_container_low)
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_min_width(card_inner_w);
                    ui.set_max_width(card_inner_w);
                    ui.set_min_height(card_inner_h);
                    ui.set_max_height(card_inner_h);

                    ui.add_space(8.0);

                    let prev_template = app.issue_template;
                    sub_tab_bar_compact(
                        ui,
                        &mut app.issue_template,
                        &[
                            (
                                IssueTemplate::BugReport,
                                crate::i18n::t(app.config.language, "about.issue_bug"),
                            ),
                            (
                                IssueTemplate::FeatureRequest,
                                crate::i18n::t(app.config.language, "about.issue_feature"),
                            ),
                            (
                                IssueTemplate::Question,
                                crate::i18n::t(app.config.language, "about.issue_question"),
                            ),
                        ],
                        tokens,
                    );
                    if app.issue_template != prev_template {
                        let diagnostics = app.services.diagnostics();
                        app.issue_title = default_issue_title(app.issue_template).to_owned();
                        app.issue_draft = build_issue_template(
                            app.issue_template,
                            &app.config,
                            &diagnostics.os_version,
                            diagnostics.elevated,
                            diagnostics.system_dpi,
                        );
                        app.issue_feedback = Some(
                            crate::i18n::t(app.config.language, "about.issue_template_switched")
                                .to_owned(),
                        );
                    }

                    ui.add_space(8.0);

                    let title_w = (ui.available_width() - 2.0).max(120.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.issue_title)
                            .desired_width(title_w)
                            .font(egui::FontId::proportional(12.5))
                            .margin(Margin {
                                left: 10,
                                right: 10,
                                top: 6,
                                bottom: 6,
                            })
                            .hint_text(crate::i18n::t(
                                app.config.language,
                                "about.issue_title_hint",
                            )),
                    );
                    let title_is_valid = has_issue_title(app.issue_template, &app.issue_title);

                    // Make the required state explicit: show a hint under the field until the
                    // user supplies real title text beyond the template prefix.
                    if !title_is_valid {
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                app.config.language,
                                "about.issue_title_required",
                            ))
                            .size(11.0)
                            .color(tokens.error),
                        );
                    }

                    ui.add_space(6.0);

                    // Reserve space for spacing + submit row (8 + 32 + small margin).
                    // Disable auto-shrink so the feedback editor fills the remaining card
                    // height and resizes together with the window height.
                    let editor_h = (ui.available_height() - 46.0).max(160.0);
                    crate::md3_theme::show_with_accent_scrollbar(
                        ui,
                        egui::ScrollArea::vertical()
                            .id_salt("about_issue_draft_scroll")
                            .auto_shrink([false, false])
                            .max_height(editor_h)
                            .min_scrolled_height(editor_h),
                        tokens.primary,
                        |ui| {
                            let editor_w = (ui.available_width() - 2.0).max(120.0);
                            let _draft_resp = ui.add(
                                egui::TextEdit::multiline(&mut app.issue_draft)
                                    .desired_width(editor_w)
                                    .min_size(egui::vec2(editor_w, (editor_h - 6.0).max(120.0)))
                                    .font(egui::FontId::proportional(12.0))
                                    .margin(Margin {
                                        left: 10,
                                        right: 10,
                                        top: 10,
                                        bottom: 10,
                                    })
                                    .hint_text(crate::i18n::t(
                                        app.config.language,
                                        "about.issue_body_hint",
                                    )),
                            );
                        },
                    );

                    ui.add_space(8.0);

                    // Render right-aligned buttons first so feedback text uses only remaining width
                    // and truncates cleanly instead of overlapping buttons.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_action_button(
                            ui,
                            crate::i18n::t(app.config.language, "about.submit_issue"),
                            egui::vec2(104.0, 32.0),
                            16,
                            tokens,
                            title_is_valid,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if title_is_valid {
                            crate::i18n::t(app.config.language, "about.submit_issue_hover")
                        } else {
                            crate::i18n::t(app.config.language, "about.submit_issue_title_missing")
                        })
                        .clicked()
                        {
                            let resolved_title = resolve_issue_title(&app.issue_title);
                            if resolved_title != app.issue_title {
                                app.issue_title = resolved_title.clone();
                            }
                            let labels = [default_issue_label(app.issue_template)];
                            let url = build_issue_url(&resolved_title, &app.issue_draft, &labels);
                            if url.len() > MAX_ISSUE_URL_LEN {
                                ui.ctx().copy_text(app.issue_draft.clone());
                                ui.ctx().open_url(egui::OpenUrl::new_tab(
                                    build_issue_title_only_url(&resolved_title, &labels),
                                ));
                                app.issue_feedback = Some(
                                    crate::i18n::t(
                                        app.config.language,
                                        "about.issue_copied_and_opened",
                                    )
                                    .to_owned(),
                                );
                            } else {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                app.issue_feedback = Some(
                                    crate::i18n::t(app.config.language, "about.issue_opened")
                                        .to_owned(),
                                );
                            }
                        }

                        ui.add_space(6.0);

                        let reset_btn = egui::Button::new(
                            egui::RichText::new(crate::i18n::t(
                                app.config.language,
                                "about.refill_template",
                            ))
                            .size(12.0)
                            .color(tokens.on_surface_variant),
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(16))
                        .min_size(egui::vec2(0.0, 32.0));
                        if ui
                            .add(reset_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(crate::i18n::t(
                                app.config.language,
                                "about.refill_template_hover",
                            ))
                            .clicked()
                        {
                            let diagnostics = app.services.diagnostics();
                            app.issue_title = default_issue_title(app.issue_template).to_owned();
                            app.issue_draft = build_issue_template(
                                app.issue_template,
                                &app.config,
                                &diagnostics.os_version,
                                diagnostics.elevated,
                                diagnostics.system_dpi,
                            );
                            app.issue_feedback = Some(
                                crate::i18n::t(app.config.language, "about.refilled_template")
                                    .to_owned(),
                            );
                        }

                        if let Some(msg) = app.issue_feedback.clone() {
                            let rem_w = (ui.available_width() - 8.0).max(0.0);
                            if rem_w >= 40.0 {
                                ui.with_layout(
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_max_width(rem_w);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&msg)
                                                    .size(11.5)
                                                    .color(tokens.on_surface_variant),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(&msg);
                                    },
                                );
                            }
                        }
                    });
                });
        };

        if two_column {
            let gap = 12.0_f32;
            let left_w = ((avail_w - gap) * 0.34).clamp(185.0, 240.0);
            let right_w = (avail_w - gap - left_w).max(240.0);
            ui.horizontal_top(|ui| {
                // Set horizontal spacing directly to `gap` with no extra `add_space(gap)` so
                // total width equals exactly `left_w + gap + right_w == avail_w`.
                let orig_spacing_x = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = gap;
                let left_resp = ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = orig_spacing_x;
                        render_left_cards(self, ui);
                    },
                );
                let issue_h = remaining_h.max(left_resp.response.rect.height());
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, issue_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = orig_spacing_x;
                        render_issue_card(self, ui, right_w, issue_h);
                    },
                );
            });
        } else {
            render_left_cards(self, ui);
            ui.add_space(10.0);
            render_issue_card(self, ui, avail_w, remaining_h.max(300.0));
        }
    }

    fn render_update_card(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        let caps = self.services.capabilities();
        let busy = self.updater.is_busy();
        let status_snapshot = self.updater.status.clone();
        let ignored_version = self.config.ignored_update_version.clone();

        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(self.config.language, "about.app_updates"))
                        .size(14.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add_space(6.0);

                let (badge_text, badge_bg, badge_fg) = match &status_snapshot {
                    UpdateStatus::Idle => (
                        crate::i18n::t_fmt(
                            self.config.language,
                            "about.current_version",
                            &[("ver", env!("CARGO_PKG_VERSION"))],
                        ),
                        tokens.surface_container_high,
                        tokens.on_surface_variant,
                    ),
                    UpdateStatus::Checking { .. } => (
                        crate::i18n::t(self.config.language, "common.checking").to_owned(),
                        tokens.surface_container_high,
                        tokens.on_surface,
                    ),
                    UpdateStatus::UpToDate { .. } => (
                        crate::i18n::t(self.config.language, "about.up_to_date").to_owned(),
                        tokens.primary_container,
                        tokens.on_primary_container,
                    ),
                    UpdateStatus::Available { release, manual } => {
                        if !manual && ignored_version.as_deref() == Some(release.tag.as_str()) {
                            (
                                crate::i18n::t_fmt(
                                    self.config.language,
                                    "about.ignored_release_badge",
                                    &[("tag", &release.tag)],
                                ),
                                tokens.surface_container_high,
                                tokens.on_surface_variant,
                            )
                        } else {
                            (
                                crate::i18n::t_fmt(
                                    self.config.language,
                                    "about.new_version_badge",
                                    &[("tag", &release.tag)],
                                ),
                                tokens.primary_container,
                                tokens.on_primary_container,
                            )
                        }
                    }
                    UpdateStatus::Installing { .. } => (
                        crate::i18n::t(self.config.language, "about.preparing_update").to_owned(),
                        tokens.primary_container,
                        tokens.on_primary_container,
                    ),
                    UpdateStatus::ReadyManual { tag, .. } => (
                        crate::i18n::t_fmt(
                            self.config.language,
                            "about.manual_replace_badge",
                            &[("tag", tag)],
                        ),
                        tokens.surface_container_high,
                        tokens.on_surface,
                    ),
                    UpdateStatus::Error { .. } => (
                        crate::i18n::t(self.config.language, "about.update_failed_badge")
                            .to_owned(),
                        tokens.surface_container_high,
                        tokens.error,
                    ),
                };

                egui::Frame::NONE
                    .fill(badge_bg)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(badge_text)
                                .size(11.0)
                                .family(semibold_family())
                                .color(badge_fg),
                        );
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let check_label = if matches!(status_snapshot, UpdateStatus::Checking { .. }) {
                        crate::i18n::t(self.config.language, "about.checking_btn")
                    } else {
                        crate::i18n::t(self.config.language, "about.check_updates_btn")
                    };
                    if outlined_action_button(
                        ui,
                        check_label,
                        egui::vec2(88.0, 30.0),
                        15,
                        tokens,
                        caps.https && !busy,
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(crate::i18n::t(
                        self.config.language,
                        "about.check_updates_hover",
                    ))
                    .clicked()
                    {
                        self.updater.start_check(true, ui.ctx());
                    }
                });
            });

            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "about.auto_check_for_updates_on_launch",
                ),
                crate::i18n::t(self.config.language, "about.check_updates_privacy"),
                &mut self.config.auto_check_updates,
                tokens,
            ) {
                self.dirty = true;
            }

            if !caps.https {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "about.https_disabled",
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                );
                return;
            }

            match status_snapshot {
                UpdateStatus::Available { release, manual } => {
                    let is_ignored =
                        !manual && ignored_version.as_deref() == Some(release.tag.as_str());
                    if is_ignored {
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::t_fmt(
                                self.config.language,
                                "about.ignored_release_notice",
                                &[("tag", &release.tag)],
                            ))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        );
                    } else {
                        ui.add_space(8.0);
                        let inner_w = (ui.available_width() - 24.0).max(200.0);
                        egui::Frame::NONE
                            .fill(tokens.surface_container_low)
                            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(&release.name)
                                            .size(13.0)
                                            .family(semibold_family())
                                            .color(tokens.on_surface),
                                    );
                                    if let Some(date) = release.published_at.as_deref() {
                                        ui.label(
                                            egui::RichText::new(format!("· {date}"))
                                                .size(11.5)
                                                .color(tokens.on_surface_variant),
                                        );
                                    }
                                    if let Some(size) = release
                                        .asset
                                        .as_ref()
                                        .map(|a| a.size_bytes)
                                        .filter(|&s| s > 0)
                                    {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "· {}",
                                                format_bytes_human(size)
                                            ))
                                            .size(11.5)
                                            .color(tokens.on_surface_variant),
                                        );
                                    }
                                });

                                if !release.notes.trim().is_empty() {
                                    ui.add_space(6.0);
                                    let notes_w = (inner_w - 8.0).max(160.0);
                                    crate::md3_theme::show_with_accent_scrollbar(
                                        ui,
                                        egui::ScrollArea::vertical()
                                            .id_salt("update_release_notes")
                                            .max_height(180.0)
                                            .auto_shrink([false, true]),
                                        tokens.primary,
                                        |ui| {
                                            ui.set_max_width(notes_w);
                                            crate::markdown::render_markdown(
                                                ui,
                                                crate::updater::localized_release_notes(
                                                    &release.notes,
                                                    self.config.language,
                                                ),
                                                notes_w,
                                                tokens,
                                            );
                                        },
                                    );
                                }

                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if caps.in_app_update && release.asset.is_some() {
                                        if primary_action_button(
                                            ui,
                                            crate::i18n::t(
                                                self.config.language,
                                                "about.download_and_update",
                                            ),
                                            egui::vec2(104.0, 32.0),
                                            16,
                                            tokens,
                                            true,
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(if cfg!(target_os = "linux") {
                                            crate::i18n::t(
                                                self.config.language,
                                                "about.download_update_arch_hover",
                                            )
                                        } else {
                                            crate::i18n::t(
                                                self.config.language,
                                                "about.download_update_hover",
                                            )
                                        })
                                        .clicked()
                                        {
                                            if self.config.ignored_update_version.as_deref()
                                                == Some(release.tag.as_str())
                                            {
                                                self.config.ignored_update_version = None;
                                                self.dirty = true;
                                            }
                                            self.updater.start_install(release.clone(), ui.ctx());
                                        }
                                    } else if primary_action_button(
                                        ui,
                                        crate::i18n::t(
                                            self.config.language,
                                            "about.go_to_releases",
                                        ),
                                        egui::vec2(0.0, 32.0),
                                        16,
                                        tokens,
                                        true,
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                    {
                                        ui.ctx()
                                            .open_url(egui::OpenUrl::new_tab(&release.html_url));
                                    }

                                    if outlined_action_button(
                                        ui,
                                        crate::i18n::t(
                                            self.config.language,
                                            "about.view_changelog",
                                        ),
                                        egui::vec2(0.0, 32.0),
                                        16,
                                        tokens,
                                        true,
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                    {
                                        ui.ctx()
                                            .open_url(egui::OpenUrl::new_tab(&release.html_url));
                                    }

                                    if outlined_action_button(
                                        ui,
                                        crate::i18n::t(
                                            self.config.language,
                                            "about.ignore_version",
                                        ),
                                        egui::vec2(0.0, 32.0),
                                        16,
                                        tokens,
                                        true,
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                    {
                                        self.config.ignored_update_version =
                                            Some(release.tag.clone());
                                        self.updater.status = UpdateStatus::Available {
                                            release: release.clone(),
                                            manual: false,
                                        };
                                        self.dirty = true;
                                        self.set_status(crate::i18n::t_fmt(
                                            self.config.language,
                                            "about.ignored_version_status",
                                            &[("tag", &release.tag)],
                                        ));
                                    }
                                });
                            });
                    }
                }
                UpdateStatus::Installing { tag, stage } => {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            egui::RichText::new(format!("{tag} · {stage}"))
                                .size(12.0)
                                .color(tokens.on_surface),
                        );
                    });
                }
                UpdateStatus::ReadyManual {
                    message,
                    folder,
                    html_url,
                    ..
                } => {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(message)
                            .size(12.0)
                            .color(tokens.on_surface_variant),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary_action_button(
                            ui,
                            crate::i18n::t(self.config.language, "about.open_update_dir"),
                            egui::vec2(0.0, 32.0),
                            16,
                            tokens,
                            true,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        {
                            if let Err(err) = self.services.open_folder(&folder) {
                                self.set_status(crate::i18n::t_fmt(
                                    self.config.language,
                                    "about.open_update_dir_failed",
                                    &[("err", &err.to_string())],
                                ));
                            }
                        }
                        if outlined_action_button(
                            ui,
                            crate::i18n::t(self.config.language, "about.go_to_releases_short"),
                            egui::vec2(0.0, 32.0),
                            16,
                            tokens,
                            true,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(&html_url));
                        }
                    });
                }
                UpdateStatus::Error { message, retryable } => {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(message).size(12.0).color(tokens.error));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if retryable
                            && outlined_action_button(
                                ui,
                                crate::i18n::t(self.config.language, "common.retry"),
                                egui::vec2(72.0, 30.0),
                                15,
                                tokens,
                                !busy,
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.updater.start_check(true, ui.ctx());
                        }
                        if outlined_action_button(
                            ui,
                            crate::i18n::t(self.config.language, "about.go_to_releases_short"),
                            egui::vec2(0.0, 30.0),
                            15,
                            tokens,
                            true,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(RELEASES_URL));
                        }
                    });
                }
                UpdateStatus::Idle
                | UpdateStatus::Checking { .. }
                | UpdateStatus::UpToDate { .. } => {}
            }
        });
    }
}
