use std::sync::Arc;
use std::time::Instant;

use cursor_core::CursorKind;
use cursor_platform_win::cursor_mappings::BUILTIN_FINGERPRINTS;
use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
use cursor_platform_win::fingerprint_store::{
    BuiltinFingerprintOverride, CustomFingerprintEntry, FingerprintConfigFile,
};
use cursor_platform_win::tracker::CursorTracker;
use eframe::egui::{self, CornerRadius, Stroke};

use crate::md3_theme::{self, md3_card, semibold_family, Md3Tokens};

use crate::widgets::{
    chip_button, cursor_kind_label, cursor_kind_selector, page_heading, section_caption,
    sub_tab_bar,
};
use crate::{CaptureMode, FingerprintTab, SettingsApp};

impl SettingsApp {
    pub(crate) fn poll_fingerprint_capture(&mut self, ctx: &egui::Context) {
        let Some(mode) = self.fp_capture else {
            return;
        };
        let now = Instant::now();
        match mode {
            CaptureMode::Countdown { deadline } => {
                if now >= deadline {
                    self.fp_capture = None;
                    let raw = CursorTracker::current_hcursor();
                    if raw == 0 {
                        self.status_text =
                            "未读取到当前系统光标句柄（需在 Windows 下运行）".to_owned();
                    } else if self.std_tracker.is_known_standard_handle(raw) {
                        self.status_text =
                            "当前光标是系统标准光标（已由软件接管），无需采集".to_owned();
                    } else if let Some(fp) = capture_hcursor_fingerprint(raw) {
                        if self.fp_config.contains_hash(fp.exact_hash) {
                            self.status_text =
                                format!("该光标轮廓已存在 (0x{:08x})", fp.exact_hash & 0xffff_ffff);
                        } else {
                            let idx = self.fp_config.custom.len() + 1;
                            self.fp_config.custom.push(
                                CustomFingerprintEntry::from_captured_pending(
                                    format!("待处理 #{idx}"),
                                    fp,
                                ),
                            );
                            self.fp_dirty = true;
                            self.status_text = format!(
                                "已捕获新光标指纹 (0x{:08x})，请在下方选择映射目标",
                                fp.exact_hash & 0xffff_ffff
                            );
                        }
                    } else {
                        self.status_text = "当前光标为空白或无法提取有效轮廓".to_owned();
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                }
            }
            CaptureMode::Recording {
                deadline,
                mut last_raw,
                mut captured,
            } => {
                if now >= deadline {
                    self.fp_capture = None;
                    self.status_text = format!("录制结束，共新增 {captured} 个光标指纹");
                } else {
                    let raw = CursorTracker::current_hcursor();
                    if raw != 0 && raw != last_raw {
                        last_raw = raw;
                        if self.std_tracker.is_known_standard_handle(raw) {
                            // Standard OS cursor is already handled natively by the engine.
                        } else if let Some(fp) = capture_hcursor_fingerprint(raw) {
                            if !self.fp_config.contains_hash(fp.exact_hash) {
                                let idx = self.fp_config.custom.len() + 1;
                                self.fp_config.custom.push(
                                    CustomFingerprintEntry::from_captured_pending(
                                        format!("待处理 #{idx}"),
                                        fp,
                                    ),
                                );
                                self.fp_dirty = true;
                                captured += 1;
                            }
                        }
                    }
                    self.fp_capture = Some(CaptureMode::Recording {
                        deadline,
                        last_raw,
                        captured,
                    });
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        }
    }

    pub(crate) fn render_fingerprints(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::tr(self.config.language, "指纹映射", "Fingerprints"),
            tokens,
        );

        sub_tab_bar(
            ui,
            &mut self.fp_tab,
            &[
                (FingerprintTab::Custom, "自定义规则"),
                (FingerprintTab::Builtin, "内置指纹"),
            ],
            tokens,
        );
        ui.add_space(10.0);

        match self.fp_tab {
            FingerprintTab::Custom => {
                md3_card(ui, tokens, |ui| {
                    section_caption(
                        ui,
                        crate::i18n::tr(
                            self.config.language,
                            "采集与导入导出",
                            "Capture & Import/Export",
                        ),
                        "",
                        tokens,
                    );
                    ui.horizontal_wrapped(|ui| {
                        let countdown_label = match self.fp_capture {
                            Some(CaptureMode::Countdown { deadline }) => {
                                let secs = deadline
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32()
                                    .ceil()
                                    .max(1.0) as u32;
                                format!("抓取倒计时 {secs}s…")
                            }
                            _ => "3 秒后抓取".to_owned(),
                        };
                        let counting =
                            matches!(self.fp_capture, Some(CaptureMode::Countdown { .. }));
                        if chip_button(ui, counting, &countdown_label, tokens).clicked() {
                            if counting {
                                self.fp_capture = None;
                                self.status_text = "已取消倒计时抓取".to_owned();
                            } else {
                                self.fp_capture = Some(CaptureMode::Countdown {
                                    deadline: Instant::now() + std::time::Duration::from_secs(3),
                                });
                                self.status_text =
                                    "请把鼠标移到目标光标上，3 秒后自动抓取…".to_owned();
                            }
                        }

                        let (rec_active, rec_label) = match self.fp_capture {
                            Some(CaptureMode::Recording {
                                deadline, captured, ..
                            }) => {
                                let secs = deadline
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32()
                                    .ceil()
                                    .max(1.0) as u32;
                                (true, format!("停止录制 ({secs}s · 已抓 {captured})"))
                            }
                            _ => (false, "录制 15s（自动去重）".to_owned()),
                        };
                        if chip_button(ui, rec_active, &rec_label, tokens).clicked() {
                            if rec_active {
                                self.fp_capture = None;
                                self.status_text = "已手动停止录制".to_owned();
                            } else {
                                self.fp_capture = Some(CaptureMode::Recording {
                                    deadline: Instant::now() + std::time::Duration::from_secs(15),
                                    last_raw: 0,
                                    captured: 0,
                                });
                                self.status_text =
                                    "正在录制新光标轮廓，请在 15 秒内悬停需要识别的目标光标…"
                                        .to_owned();
                            }
                        }

                        if chip_button(ui, false, "导入 JSON", tokens).clicked() {
                            if let Some(src) =
                                self.pick_file(cursor_platform::FileDialogKind::FingerprintImport)
                            {
                                let imported = FingerprintConfigFile::load(&src);
                                let added = self.fp_config.merge_from(imported);
                                if added > 0 {
                                    self.fp_dirty = true;
                                }
                                self.status_text = format!("已导入并合并 {added} 条指纹规则");
                            }
                        }
                        if chip_button(ui, false, "导出 JSON", tokens).clicked() {
                            if let Some(dst) =
                                self.pick_file(cursor_platform::FileDialogKind::FingerprintExport)
                            {
                                match self.fp_config.save(&dst) {
                                    Ok(()) => {
                                        self.status_text =
                                            format!("已导出指纹规则到 {}", dst.display());
                                    }
                                    Err(err) => {
                                        self.status_text = format!("导出失败：{err}");
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "自定义规则优先级高于内置指纹；保存后约 0.5 秒自动热重载生效（仅采集光标轮廓，不截屏）。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        )
                        .wrap(),
                    );
                });

                ui.add_space(10.0);
                if self.fp_config.custom.is_empty() {
                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("还没有自定义指纹规则")
                                .size(13.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.label(
                            egui::RichText::new(
                                "点击上方「3 秒后抓取」或「录制 15s（自动去重）」捕获第三方软件的特殊光标。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        );
                    });
                } else {
                    let mut remove_idx = None;
                    for (idx, entry) in self.fp_config.custom.iter_mut().enumerate() {
                        ui.push_id(("custom_fingerprint", entry.exact_hash), |ui| {
                            md3_card(ui, tokens, |ui| {
                                ui.horizontal(|ui| {
                                    paint_fingerprint_preview(
                                        ui,
                                        &entry.silhouette,
                                        &entry.luma_mask,
                                        40.0,
                                        tokens,
                                    );
                                    ui.add_space(4.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            let edit = egui::TextEdit::singleline(&mut entry.label)
                                                .desired_width(140.0)
                                                .text_color(tokens.on_surface);
                                            if ui.add(edit).changed() {
                                                self.fp_dirty = true;
                                            }
                                            if !entry.enabled {
                                                ui.label(
                                                    egui::RichText::new("待处理")
                                                        .size(11.0)
                                                        .family(semibold_family())
                                                        .color(tokens.primary),
                                                );
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "0x{:08x}",
                                                    entry.exact_hash & 0xffff_ffff
                                                ))
                                                .size(11.0)
                                                .monospace()
                                                .color(tokens.on_surface_variant),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if chip_button(ui, false, "删除", tokens)
                                                        .clicked()
                                                    {
                                                        remove_idx = Some(idx);
                                                    }
                                                    if md3_theme::md3_switch(
                                                        ui,
                                                        &mut entry.enabled,
                                                        tokens,
                                                    )
                                                    .changed()
                                                    {
                                                        self.fp_dirty = true;
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        let mut sim = entry.min_similarity.unwrap_or(0.86);
                                        ui.horizontal(|ui| {
                                            let current_kind =
                                                entry.parsed_kind().unwrap_or(CursorKind::Normal);
                                            let mut selected = current_kind;
                                            let fp_groups = self
                                                .preview_renderer
                                                .grouped_cursor_kinds(self.config.theme);
                                            if cursor_kind_selector(
                                                ui,
                                                &format!("custom_fp_kind_{idx}"),
                                                &mut selected,
                                                &fp_groups,
                                                tokens,
                                            ) {
                                                entry.target_kind = selected.id().to_owned();
                                                entry.enabled = true;
                                                self.fp_dirty = true;
                                            }
                                            ui.label(
                                                egui::RichText::new("阈值")
                                                    .size(11.5)
                                                    .color(tokens.on_surface_variant),
                                            );
                                            let slider = egui::Slider::new(&mut sim, 0.65..=1.0)
                                                .fixed_decimals(2);
                                            let response = ui.scope(|ui| {
                                                ui.spacing_mut().slider_width = 120.0;
                                                ui.add(slider)
                                            });
                                            if response.inner.changed() {
                                                entry.min_similarity = Some(sim);
                                                self.fp_dirty = true;
                                            }
                                        });
                                    });
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                    if let Some(idx) = remove_idx {
                        self.fp_config.custom.remove(idx);
                        self.fp_dirty = true;
                        self.status_text = "已删除自定义指纹规则".to_owned();
                    }
                }
            }
            FingerprintTab::Builtin => {
                md3_card(ui, tokens, |ui| {
                    section_caption(
                        ui,
                        crate::i18n::tr(
                            self.config.language,
                            "内置指纹覆盖",
                            "Built-in Fingerprint Overrides",
                        ),
                        "",
                        tokens,
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "修改只写入 custom-fingerprints.json 覆盖层，不会改动内置默认表；点击「恢复默认」可随时撤销。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(10.0);

                for (idx, def) in BUILTIN_FINGERPRINTS.iter().enumerate() {
                    let hash = def.fingerprint.exact_hash;
                    let existing = self.fp_config.override_for(hash).cloned();
                    let is_modified = existing.is_some();
                    let mut enabled = existing.as_ref().and_then(|o| o.enabled).unwrap_or(true);
                    let mut selected_kind = existing
                        .as_ref()
                        .and_then(|o| o.target_kind.as_deref())
                        .and_then(CursorKind::from_id)
                        .unwrap_or(def.kind);
                    let mut sim = existing
                        .as_ref()
                        .and_then(|o| o.min_similarity)
                        .unwrap_or(0.86);

                    let mut changed = false;
                    let mut reset = false;

                    ui.push_id(("builtin_fingerprint", hash), |ui| {
                        md3_card(ui, tokens, |ui| {
                            ui.horizontal(|ui| {
                                paint_fingerprint_preview(
                                    ui,
                                    &def.fingerprint.silhouette,
                                    &def.fingerprint.luma_mask,
                                    40.0,
                                    tokens,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(def.label)
                                                .size(13.0)
                                                .family(semibold_family())
                                                .color(tokens.on_surface),
                                        );
                                        if is_modified {
                                            ui.label(
                                                egui::RichText::new("已修改")
                                                    .size(11.0)
                                                    .family(semibold_family())
                                                    .color(tokens.primary),
                                            );
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "默认: {}",
                                                cursor_kind_label(def.kind)
                                            ))
                                            .size(11.0)
                                            .color(tokens.on_surface_variant),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if is_modified
                                                    && chip_button(ui, false, "恢复默认", tokens)
                                                        .clicked()
                                                {
                                                    reset = true;
                                                }
                                                if md3_theme::md3_switch(ui, &mut enabled, tokens)
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        let fp_groups = self
                                            .preview_renderer
                                            .grouped_cursor_kinds(self.config.theme);
                                        if cursor_kind_selector(
                                            ui,
                                            &format!("builtin_fp_kind_{idx}"),
                                            &mut selected_kind,
                                            &fp_groups,
                                            tokens,
                                        ) {
                                            changed = true;
                                        }
                                        ui.label(
                                            egui::RichText::new("阈值")
                                                .size(11.5)
                                                .color(tokens.on_surface_variant),
                                        );
                                        let slider = egui::Slider::new(&mut sim, 0.65..=1.0)
                                            .fixed_decimals(2);
                                        let response = ui.scope(|ui| {
                                            ui.spacing_mut().slider_width = 120.0;
                                            ui.add(slider)
                                        });
                                        if response.inner.changed() {
                                            changed = true;
                                        }
                                    });
                                });
                            });
                        });
                    });
                    ui.add_space(8.0);

                    if reset {
                        self.fp_config.remove_override(hash);
                        self.fp_dirty = true;
                        self.status_text = format!("已恢复内置指纹 {} 的默认映射", def.label);
                    } else if changed {
                        let target_ov = if selected_kind == def.kind {
                            None
                        } else {
                            Some(selected_kind.id().to_owned())
                        };
                        let enabled_ov = if enabled { None } else { Some(false) };
                        let sim_ov = if (sim - 0.86).abs() < 0.005 {
                            None
                        } else {
                            Some(sim)
                        };
                        if target_ov.is_none() && enabled_ov.is_none() && sim_ov.is_none() {
                            self.fp_config.remove_override(hash);
                        } else {
                            self.fp_config.upsert_override(BuiltinFingerprintOverride {
                                exact_hash: hash,
                                target_kind: target_ov,
                                enabled: enabled_ov,
                                min_similarity: sim_ov,
                            });
                        }
                        self.fp_dirty = true;
                    }
                }
            }
        }
    }
}

pub(crate) fn paint_fingerprint_preview(
    ui: &mut egui::Ui,
    silhouette: &[u64; cursor_platform_win::fingerprint::SILHOUETTE_WORDS],
    luma_mask: &[u64; cursor_platform_win::fingerprint::SILHOUETTE_WORDS],
    size: f32,
    tokens: Md3Tokens,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), tokens.surface_container);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );
    let dim = cursor_platform_win::fingerprint::FINGERPRINT_DIM;
    let pad = 4.0;
    let inner = (size - pad * 2.0).max(1.0);
    let cell = inner / dim as f32;
    let has_luma = luma_mask.iter().any(|&w| w != 0);
    let mut mesh = egui::Mesh::default();
    for gy in 0..dim {
        for gx in 0..dim {
            let bit = gy * dim + gx;
            if (silhouette[bit / 64] & (1u64 << (bit % 64))) != 0 {
                let is_dark = (luma_mask[bit / 64] & (1u64 << (bit % 64))) != 0;
                let color = if has_luma && !is_dark {
                    tokens.primary.linear_multiply(0.32)
                } else {
                    tokens.primary
                };
                let p0 = egui::pos2(
                    rect.left() + pad + gx as f32 * cell,
                    rect.top() + pad + gy as f32 * cell,
                );
                let px = egui::Rect::from_min_size(p0, egui::vec2(cell, cell));
                mesh.add_colored_rect(px, color);
            }
        }
    }
    if !mesh.is_empty() {
        painter.add(egui::Shape::Mesh(Arc::new(mesh)));
    }
}
