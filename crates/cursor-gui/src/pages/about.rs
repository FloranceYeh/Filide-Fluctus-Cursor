use std::path::Path;

use cursor_core::Config;
use eframe::egui::{self, CornerRadius, Margin, Stroke};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens};
use crate::updater::{format_bytes_human, UpdateStatus};
use crate::widgets::{
    outlined_action_button, page_heading, primary_action_button, sub_tab_bar_compact,
};
use crate::{IssueTemplate, SettingsApp};

pub(crate) const REPO_URL: &str = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor";
pub(crate) const RELEASES_URL: &str =
    "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases";
pub(crate) const ISSUES_NEW_URL: &str =
    "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues/new";
pub(crate) const FILIDE_CURSOR_URL: &str = "https://github.com/FloranceYeh/Filide-Cursor";
pub(crate) const FILIDE_FONT_URL: &str = "https://github.com/FloranceYeh/Filide-Font";
pub(crate) const MAX_ISSUE_URL_LEN: usize = 6000;
pub(crate) const MAX_AUTO_ISSUE_TITLE_CHARS: usize = 60;
const BUG_DESC_PLACEHOLDER: &str = "（请简要描述你遇到的漏洞或异常现象）";
const FEATURE_DESC_PLACEHOLDER: &str = "（请简要描述你希望新增或改进的功能）";
const QUESTION_DESC_PLACEHOLDER: &str = "（请简要描述你的疑问或配置问题）";
const TRAILING_PAUSE_PUNCT: &[char] = &['，', ',', '。', '.', '；', ';', '：', ':', '、'];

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

pub(crate) fn format_pack_list(paths: &[String], builtin_name: &str) -> String {
    let names = pack_file_names(paths);
    if names.is_empty() {
        format!("{builtin_name}（内置底包）")
    } else {
        format!("{builtin_name}（内置底包） + {}", names.join(", "))
    }
}

pub(crate) fn build_diagnostics_text(
    config: &Config,
    os_version: &str,
    elevated: Option<bool>,
    dpi: Option<u32>,
) -> String {
    let dpi_text = dpi
        .map(|dpi| format!("{dpi} ({}%)", ((dpi as f32 / 96.0) * 100.0).round() as u32))
        .unwrap_or_else(|| "不适用".into());
    let cursor_packs = config.active_cursor_pack_paths();
    let motion_packs = config.active_motion_pack_paths();
    format!(
        "- 版本: {version_prefix}{version}
- 系统版本: {os_version} ({arch})
- 管理员权限: {elevated}
- 系统 DPI: {dpi_text}
- 帧率上限 (max_fps): {max_fps}
- 全屏让位 (yield_on_fullscreen): {yield_fs}
- 提权窗口让位 (yield_on_elevated): {yield_el}
- 截图/录屏隐藏光标 (exclude_from_capture): {exclude_cap}
- 远程控制自动兼容 (remote_control_compat): {remote_compat}
- 局部 2x 超采样 (supersample_2x): {ss2x}
- 光标包 (.ffcpack): {cursor_packs}
- 动效包 (.ffmpack): {motion_packs}",
        version = crate::raw_version_for_diag(),
        version_prefix = if crate::is_debug_mode() { "" } else { "v" },
        os_version = os_version,
        arch = std::env::consts::ARCH,
        elevated = match elevated {
            Some(true) => "是",
            Some(false) => "否",
            None => "不适用",
        },
        dpi_text = dpi_text,
        max_fps = config.max_fps,
        yield_fs = config.yield_on_fullscreen,
        yield_el = config.yield_on_elevated,
        exclude_cap = config.exclude_from_capture,
        remote_compat = config.resolved_remote_control_compat().as_str(),
        ss2x = config.supersample_2x,
        cursor_packs = format_pack_list(&cursor_packs, "Filide Cursor"),
        motion_packs = format_pack_list(&motion_packs, "Fluctus Motion"),
    )
}

pub(crate) fn default_issue_title(template: IssueTemplate) -> &'static str {
    match template {
        IssueTemplate::BugReport => "[Bug] ",
        IssueTemplate::FeatureRequest => "[Feature] ",
        IssueTemplate::Question => "[Question] ",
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

fn primary_description_heading(template: IssueTemplate) -> &'static str {
    match template {
        IssueTemplate::BugReport => "问题描述",
        IssueTemplate::FeatureRequest => "功能描述",
        IssueTemplate::Question => "想咨询的问题",
    }
}

fn strip_leading_list_marker(line: &str) -> &str {
    let mut chars = line.char_indices();
    if let Some((_, '-' | '*' | '•')) = chars.next() {
        match chars.next() {
            None => return "",
            Some((idx, ch)) if ch.is_whitespace() => return line[idx..].trim_start(),
            _ => return line,
        }
    }

    let bytes = line.as_bytes();
    let mut digit_end = 0;
    while digit_end < bytes.len() && digit_end < 3 && bytes[digit_end].is_ascii_digit() {
        digit_end += 1;
    }
    if (1..=2).contains(&digit_end) {
        let rest = &line[digit_end..];
        let mut rest_chars = rest.char_indices();
        if let Some((_, marker)) = rest_chars.next() {
            match marker {
                '、' | ')' | '）' => return rest[marker.len_utf8()..].trim_start(),
                '.' => {
                    let after = &rest[1..];
                    if !after.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
                        return after.trim_start();
                    }
                }
                _ => {}
            }
        }
    }
    line
}

fn clean_summary_line(raw: &str) -> String {
    let without_placeholders = raw
        .replace(BUG_DESC_PLACEHOLDER, "")
        .replace(FEATURE_DESC_PLACEHOLDER, "")
        .replace(QUESTION_DESC_PLACEHOLDER, "");
    let trimmed = strip_leading_list_marker(without_placeholders.trim());
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = collapsed.trim_end_matches(TRAILING_PAUSE_PUNCT).trim_end();
    if cleaned.chars().count() > MAX_AUTO_ISSUE_TITLE_CHARS {
        let mut truncated: String = cleaned
            .chars()
            .take(MAX_AUTO_ISSUE_TITLE_CHARS.saturating_sub(1))
            .collect();
        let trimmed_len = truncated
            .trim_end()
            .trim_end_matches(TRAILING_PAUSE_PUNCT)
            .trim_end()
            .len();
        truncated.truncate(trimmed_len);
        truncated.push('…');
        truncated
    } else {
        cleaned.to_owned()
    }
}

pub(crate) fn extract_issue_summary(template: IssueTemplate, body: &str) -> Option<String> {
    let primary = primary_description_heading(template);
    let candidates = [primary, "问题描述", "功能描述", "想咨询的问题"];
    for (idx, &heading) in candidates.iter().enumerate() {
        if idx > 0 && heading == primary {
            continue;
        }
        let mut in_section = false;
        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                if in_section {
                    break;
                }
                let text = trimmed.trim_start_matches('#').trim();
                if text == heading {
                    in_section = true;
                }
                continue;
            }
            if in_section {
                let summary = clean_summary_line(line);
                if !summary.is_empty() {
                    return Some(summary);
                }
            }
        }
    }
    None
}

pub(crate) fn auto_fill_issue_title(template: IssueTemplate, body: &str) -> String {
    match extract_issue_summary(template, body) {
        Some(summary) => format!("{}{summary}", default_issue_title(template)),
        None => default_issue_title(template).to_owned(),
    }
}

pub(crate) fn resolve_issue_title(template: IssueTemplate, title: &str, body: &str) -> String {
    let trimmed = title.trim();
    if !is_empty_or_default_issue_title(trimmed, template) {
        return trimmed.to_owned();
    }
    match extract_issue_summary(template, body) {
        Some(summary) => format!("{}{summary}", default_issue_title(template)),
        None => trimmed.to_owned(),
    }
}

pub(crate) fn build_issue_title_only_url(title: &str) -> String {
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        return ISSUES_NEW_URL.to_owned();
    }
    let url = format!(
        "{ISSUES_NEW_URL}?title={}",
        percent_encode_query_value(trimmed_title)
    );
    if url.len() > MAX_ISSUE_URL_LEN {
        ISSUES_NEW_URL.to_owned()
    } else {
        url
    }
}

pub(crate) fn build_issue_url(title: &str, body: &str) -> String {
    let encoded_body = percent_encode_query_value(body);
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        format!("{ISSUES_NEW_URL}?body={encoded_body}")
    } else {
        format!(
            "{ISSUES_NEW_URL}?title={}&body={encoded_body}",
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
    let diag = build_diagnostics_text(config, os_version, elevated, dpi);
    match template {
        IssueTemplate::BugReport => format!(
            "## 问题描述
{BUG_DESC_PLACEHOLDER}

## 复现步骤
1.
2.

## 预期行为
（你期望发生什么）

## 运行环境（自动填写）
{diag}
"
        ),
        IssueTemplate::FeatureRequest => format!(
            "## 功能描述
{FEATURE_DESC_PLACEHOLDER}

## 使用场景
（什么情况下会用到这个功能，当前有什么不便）

## 可选方案（可选）
（如果你有偏好的交互或实现方式，可以在这里补充）

## 运行环境（自动填写）
{diag}
"
        ),
        IssueTemplate::Question => format!(
            "## 想咨询的问题
{QUESTION_DESC_PLACEHOLDER}

## 已尝试的做法
（如果已经试过某些设置或排查步骤，可以在这里说明）

## 运行环境（自动填写）
{diag}
"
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
        page_heading(ui, "关于", tokens);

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
                        egui::RichText::new("多平台动态矢量光标引擎")
                            .size(12.0)
                            .color(tokens.on_surface_variant),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("开源协议：")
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
                            egui::RichText::new("· 作者：FloranceYeh")
                                .size(12.0)
                                .color(tokens.on_surface_variant),
                        );
                    });
                });
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if primary_action_button(
                    ui,
                    "★ 给仓库点个 Star",
                    egui::vec2(0.0, 32.0),
                    16,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("喜欢这个项目的话，欢迎在 GitHub 点个 Star 支持")
                .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
                }

                ui.add_space(6.0);

                if outlined_action_button(ui, "Releases ↗", egui::vec2(0.0, 32.0), 16, tokens, true)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("查看历史版本与更新日志")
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
                    egui::RichText::new("相关项目")
                        .size(14.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add_space(8.0);

                for (label, url, hint) in [
                    ("Filide-Fluctus-Cursor ↗", REPO_URL, "动态矢量光标引擎仓库"),
                    ("Filide Cursor ↗", FILIDE_CURSOR_URL, "静态矢量光标包仓库"),
                    ("Filide-Font ↗", FILIDE_FONT_URL, "开源圆体字体仓库"),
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
                    egui::RichText::new("快捷操作")
                        .size(14.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add_space(8.0);

                if outlined_action_button(
                    ui,
                    "打开配置目录",
                    egui::vec2(ui.available_width(), 32.0),
                    10,
                    tokens,
                    true,
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("在文件管理器中打开配置文件所在目录")
                .clicked()
                {
                    let dir = app
                        .config_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."));
                    match app.services.open_folder(dir) {
                        Ok(()) => {
                            app.issue_feedback = Some("已打开配置目录".to_owned());
                        }
                        Err(err) => {
                            app.issue_feedback = Some(format!("无法打开配置目录: {err}"));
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
                            (IssueTemplate::BugReport, "漏洞报告"),
                            (IssueTemplate::FeatureRequest, "功能请求"),
                            (IssueTemplate::Question, "使用咨询"),
                        ],
                        tokens,
                    );
                    if app.issue_template != prev_template {
                        let diagnostics = app.services.diagnostics();
                        app.issue_title = default_issue_title(app.issue_template).to_owned();
                        app.issue_title_manual = false;
                        app.issue_draft = build_issue_template(
                            app.issue_template,
                            &app.config,
                            &diagnostics.os_version,
                            diagnostics.elevated,
                            diagnostics.system_dpi,
                        );
                        app.issue_feedback = Some("已切换 Issue 模板".to_owned());
                    }

                    ui.add_space(8.0);

                    let title_w = (ui.available_width() - 2.0).max(120.0);
                    let title_resp = ui.add(
                        egui::TextEdit::singleline(&mut app.issue_title)
                            .desired_width(title_w)
                            .font(egui::FontId::proportional(12.5))
                            .margin(Margin {
                                left: 10,
                                right: 10,
                                top: 6,
                                bottom: 6,
                            })
                            .hint_text("Issue 标题（留空将自动使用下方描述）"),
                    );
                    if title_resp.changed() {
                        app.issue_title_manual =
                            !is_empty_or_default_issue_title(&app.issue_title, app.issue_template);
                    }

                    ui.add_space(6.0);

                    // Reserve space for spacing + submit row (8 + 32 + small margin).
                    // Disable auto-shrink so the feedback editor fills the remaining card
                    // height and resizes together with the window height.
                    let editor_h = (ui.available_height() - 46.0).max(160.0);
                    egui::ScrollArea::vertical()
                        .id_salt("about_issue_draft_scroll")
                        .auto_shrink([false, false])
                        .max_height(editor_h)
                        .min_scrolled_height(editor_h)
                        .show(ui, |ui| {
                            let editor_w = (ui.available_width() - 2.0).max(120.0);
                            let draft_resp = ui.add(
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
                                    .hint_text("在此填写问题内容、复现步骤与环境信息…"),
                            );
                            if draft_resp.changed() && !app.issue_title_manual {
                                app.issue_title =
                                    auto_fill_issue_title(app.issue_template, &app.issue_draft);
                            }
                        });

                    ui.add_space(8.0);

                    // Render right-aligned buttons first so feedback text uses only remaining width
                    // and truncates cleanly instead of overlapping buttons.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_action_button(
                            ui,
                            "提交 Issue ↗",
                            egui::vec2(104.0, 32.0),
                            16,
                            tokens,
                            true,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("将上方内容编码后打开 GitHub 新建 Issue 页面")
                        .clicked()
                        {
                            let resolved_title = resolve_issue_title(
                                app.issue_template,
                                &app.issue_title,
                                &app.issue_draft,
                            );
                            if !app.issue_title_manual
                                && !resolved_title.is_empty()
                                && resolved_title != app.issue_title.trim()
                            {
                                app.issue_title = resolved_title.clone();
                            }
                            let url = build_issue_url(&resolved_title, &app.issue_draft);
                            if url.len() > MAX_ISSUE_URL_LEN {
                                ui.ctx().copy_text(app.issue_draft.clone());
                                ui.ctx().open_url(egui::OpenUrl::new_tab(
                                    build_issue_title_only_url(&resolved_title),
                                ));
                                app.issue_feedback = Some(
                                    "内容较长，已复制到剪贴板并打开新建 Issue 页面".to_owned(),
                                );
                            } else {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                app.issue_feedback =
                                    Some("已在浏览器打开 GitHub Issue 页面".to_owned());
                            }
                        }

                        ui.add_space(6.0);

                        let reset_btn = egui::Button::new(
                            egui::RichText::new("重填模板")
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
                            .on_hover_text("用当前模板与最新环境信息重置文本框")
                            .clicked()
                        {
                            let diagnostics = app.services.diagnostics();
                            app.issue_title = default_issue_title(app.issue_template).to_owned();
                            app.issue_title_manual = false;
                            app.issue_draft = build_issue_template(
                                app.issue_template,
                                &app.config,
                                &diagnostics.os_version,
                                diagnostics.elevated,
                                diagnostics.system_dpi,
                            );
                            app.issue_feedback = Some("已用最新环境信息重填模板".to_owned());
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
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = orig_spacing_x;
                        render_left_cards(self, ui);
                    },
                );
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, remaining_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = orig_spacing_x;
                        render_issue_card(self, ui, right_w, remaining_h);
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
                    egui::RichText::new("应用更新")
                        .size(14.0)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add_space(6.0);

                let (badge_text, badge_bg, badge_fg) = match &status_snapshot {
                    UpdateStatus::Idle => (
                        format!("当前 v{}", env!("CARGO_PKG_VERSION")),
                        tokens.surface_container_high,
                        tokens.on_surface_variant,
                    ),
                    UpdateStatus::Checking { .. } => (
                        "检查中…".to_owned(),
                        tokens.surface_container_high,
                        tokens.on_surface,
                    ),
                    UpdateStatus::UpToDate { .. } => (
                        "已是最新版本".to_owned(),
                        tokens.primary_container,
                        tokens.on_primary_container,
                    ),
                    UpdateStatus::Available { release, manual } => {
                        if !manual && ignored_version.as_deref() == Some(release.tag.as_str()) {
                            (
                                format!("已忽略 {}", release.tag),
                                tokens.surface_container_high,
                                tokens.on_surface_variant,
                            )
                        } else {
                            (
                                format!("发现新版本 {}", release.tag),
                                tokens.primary_container,
                                tokens.on_primary_container,
                            )
                        }
                    }
                    UpdateStatus::Installing { .. } => (
                        "准备更新中…".to_owned(),
                        tokens.primary_container,
                        tokens.on_primary_container,
                    ),
                    UpdateStatus::ReadyManual { tag, .. } => (
                        format!("{tag} 待手动替换"),
                        tokens.surface_container_high,
                        tokens.on_surface,
                    ),
                    UpdateStatus::Error { .. } => (
                        "检查或更新失败".to_owned(),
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
                        "正在检查…"
                    } else {
                        "检查更新"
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
                    .on_hover_text("从 GitHub Releases 检查最新稳定版本")
                    .clicked()
                    {
                        self.updater.start_check(true, ui.ctx());
                    }
                });
            });

            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "打开设置时自动检查更新",
                "仅向 GitHub Releases 查询最新稳定版本，不上传任何本地信息",
                &mut self.config.auto_check_updates,
                tokens,
            ) {
                self.dirty = true;
            }

            if !caps.https {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "当前平台未启用 HTTPS 网络能力，请前往 Releases 手动检查。",
                    )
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
                            egui::RichText::new(format!(
                                "已忽略新版本 {}（点击「检查更新」可重新查看）",
                                release.tag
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
                                    egui::ScrollArea::vertical()
                                        .id_salt("update_release_notes")
                                        .max_height(130.0)
                                        .auto_shrink([false, true])
                                        .show(ui, |ui| {
                                            ui.set_max_width(notes_w);
                                            ui.label(
                                                egui::RichText::new(&release.notes)
                                                    .size(11.5)
                                                    .color(tokens.on_surface_variant),
                                            );
                                        });
                                }

                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if caps.in_app_update && release.asset.is_some() {
                                        if primary_action_button(
                                            ui,
                                            "下载并更新",
                                            egui::vec2(104.0, 32.0),
                                            16,
                                            tokens,
                                            true,
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(
                                            "下载官方 GitHub 发布包并执行 SHA-256 校验与自动替换重启",
                                        )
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
                                        "前往 Releases 下载 ↗",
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
                                        "查看更新日志 ↗",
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
                                        "忽略此版本",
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
                                        self.set_status(format!("已忽略版本 {}", release.tag));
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
                            "打开更新目录",
                            egui::vec2(0.0, 32.0),
                            16,
                            tokens,
                            true,
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                        {
                            if let Err(err) = self.services.open_folder(&folder) {
                                self.set_status(format!("打开更新目录失败：{err}"));
                            }
                        }
                        if outlined_action_button(
                            ui,
                            "前往 Releases ↗",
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
                                "重试",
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
                            "前往 Releases ↗",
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
