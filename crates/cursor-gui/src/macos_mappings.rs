use std::time::{Duration, Instant};

use cursor_core::CursorKind;
use eframe::egui;

use crate::md3_theme::{self, md3_card, semibold_family, Md3Tokens};
use crate::widgets::{
    chip_button, cursor_kind_label, cursor_kind_selector, page_heading, section_caption,
    sub_tab_bar,
};
use crate::{MacCaptureMode, MacFingerprintTab, SettingsApp};

const BUILTIN_CURSOR_TEMPLATES: &[(CursorKind, &str)] = &[
    (CursorKind::Normal, "arrowCursor"),
    (CursorKind::Pointer, "pointingHandCursor"),
    (CursorKind::Text, "IBeamCursor"),
    (CursorKind::VerticalText, "IBeamCursorForVerticalLayout"),
    (CursorKind::EwResize, "resizeLeftRightCursor"),
    (CursorKind::NsResize, "resizeUpDownCursor"),
    (CursorKind::ColResize, "columnResizeCursor"),
    (CursorKind::RowResize, "rowResizeCursor"),
    (CursorKind::Crosshair, "crosshairCursor"),
    (CursorKind::Grab, "openHandCursor"),
    (CursorKind::Grabbing, "closedHandCursor"),
    (CursorKind::NotAllowed, "operationNotAllowedCursor"),
    (CursorKind::ZoomIn, "zoomInCursor"),
    (CursorKind::ZoomOut, "zoomOutCursor"),
    (CursorKind::ContextMenu, "contextualMenuCursor"),
    (CursorKind::Copy, "dragCopyCursor"),
    (CursorKind::Alias, "dragLinkCursor"),
    (
        CursorKind::NwseResize,
        "frameResizeCursorFromPosition:topLeft inDirections:1|2|3",
    ),
    (
        CursorKind::NwseResize,
        "frameResizeCursorFromPosition:bottomRight inDirections:1|2|3",
    ),
    (
        CursorKind::NeswResize,
        "frameResizeCursorFromPosition:topRight inDirections:1|2|3",
    ),
    (
        CursorKind::NeswResize,
        "frameResizeCursorFromPosition:bottomLeft inDirections:1|2|3",
    ),
];

fn cursor_samples_match(
    a: &cursor_platform::CursorShapeSample,
    b: &cursor_platform::CursorShapeSample,
) -> bool {
    if a.width != b.width
        || a.height != b.height
        || a.rgba.len() != b.rgba.len()
        || a.hot_x.abs_diff(b.hot_x) > 1
        || a.hot_y.abs_diff(b.hot_y) > 1
    {
        return false;
    }
    let mut direct = 0u64;
    let mut swapped = 0u64;
    for (left, right) in a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)) {
        direct += u64::from(left[0].abs_diff(right[0]))
            + u64::from(left[1].abs_diff(right[1]))
            + u64::from(left[2].abs_diff(right[2]))
            + u64::from(left[3].abs_diff(right[3]));
        swapped += u64::from(left[0].abs_diff(right[2]))
            + u64::from(left[1].abs_diff(right[1]))
            + u64::from(left[2].abs_diff(right[0]))
            + u64::from(left[3].abs_diff(right[3]));
    }
    let channels = a.rgba.len() as u64;
    channels > 0 && direct.min(swapped) as f64 / channels as f64 <= 4.0
}

impl SettingsApp {
    fn add_macos_sample(&mut self, sample: cursor_platform::CursorShapeSample) {
        if let Ok(Some(kind)) = self.services.classify_cursor_shape(&sample) {
            self.status_text = crate::i18n::t_fmt(
                self.config.language,
                "fingerprints.mac_already_builtin",
                &[("label", cursor_kind_label(kind))],
            );
            return;
        }
        if self
            .mac_mappings
            .mappings
            .iter()
            .any(|mapping| cursor_samples_match(&mapping.sample, &sample))
        {
            self.status_text =
                crate::i18n::t(self.config.language, "fingerprints.mac_already_exists").to_owned();
            return;
        }
        if self.mac_mappings.mappings.len() >= 64 {
            self.status_text =
                crate::i18n::t(self.config.language, "fingerprints.mac_limit_reached").to_owned();
            return;
        }
        let ordinal = self.mac_mappings.mappings.len() + 1;
        self.mac_mappings
            .mappings
            .push(cursor_platform_macos::cursor_shape::MacCursorMapping {
                label: crate::i18n::t_fmt(
                    self.config.language,
                    "common.pending_indexed",
                    &[("idx", &ordinal.to_string())],
                ),
                target_kind: CursorKind::Normal.id().to_owned(),
                enabled: false,
                sample,
            });
        self.mac_mappings_dirty = true;
        self.status_text =
            crate::i18n::t(self.config.language, "fingerprints.mac_captured_new").to_owned();
    }

    pub(crate) fn poll_macos_cursor_capture(&mut self, ctx: &egui::Context) {
        let Some(mode) = self.mac_capture_mode else {
            return;
        };
        let now = Instant::now();
        match mode {
            MacCaptureMode::Countdown { deadline } if now >= deadline => {
                self.mac_capture_mode = None;
                match self.services.capture_cursor_shape() {
                    Ok(sample) => self.add_macos_sample(sample),
                    Err(err) => {
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "fingerprints.mac_capture_failed",
                            &[("err", &err.to_string())],
                        )
                    }
                }
            }
            MacCaptureMode::Countdown { deadline } => {
                ctx.request_repaint_after(deadline.saturating_duration_since(now));
            }
            MacCaptureMode::Recording {
                deadline, captured, ..
            } if now >= deadline => {
                self.mac_capture_mode = None;
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    "fingerprints.record_finished",
                    &[("count", &captured.to_string())],
                );
            }
            MacCaptureMode::Recording {
                deadline,
                mut captured,
                mut last_seed,
                mut fallback_sample_at,
            } => {
                let should_capture = match self.services.cursor_shape_seed() {
                    Ok(Some(seed)) => {
                        let changed = last_seed != Some(seed);
                        last_seed = Some(seed);
                        changed
                    }
                    Ok(None) | Err(_) if now >= fallback_sample_at => {
                        fallback_sample_at = now + Duration::from_millis(250);
                        true
                    }
                    Ok(None) | Err(_) => false,
                };
                if should_capture {
                    match self.services.capture_cursor_shape() {
                        Ok(sample) => {
                            let before = self.mac_mappings.mappings.len();
                            self.add_macos_sample(sample);
                            if self.mac_mappings.mappings.len() > before {
                                captured += 1;
                            }
                        }
                        Err(err) => {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "fingerprints.mac_record_failed",
                                &[("err", &err.to_string())],
                            )
                        }
                    }
                }
                self.mac_capture_mode = Some(MacCaptureMode::Recording {
                    deadline,
                    captured,
                    last_seed,
                    fallback_sample_at,
                });
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }
    }

    fn import_macos_mappings(&mut self) {
        let Some(src) = self.pick_file(cursor_platform::FileDialogKind::CursorMappingsImport)
        else {
            return;
        };
        let imported = match std::fs::read(&src)
            .ok()
            .filter(|bytes| bytes.len() <= 4 * 1024 * 1024)
            .and_then(|bytes| {
                serde_json::from_slice::<cursor_platform_macos::cursor_shape::MacCursorMappings>(
                    &bytes,
                )
                .ok()
            }) {
            Some(file)
                if file.mappings.len() <= 64
                    && file.mappings.iter().all(|mapping| {
                        mapping.sample.validate().is_ok()
                            && CursorKind::from_id(&mapping.target_kind)
                                .is_some_and(|kind| kind != CursorKind::UnknownCustom)
                    }) =>
            {
                file
            }
            _ => {
                self.status_text =
                    crate::i18n::t(self.config.language, "fingerprints.mac_import_invalid")
                        .to_owned();
                return;
            }
        };
        let mut added = 0;
        let mut builtins = 0;
        let mut duplicates = 0;
        for mapping in imported.mappings {
            if self.mac_mappings.mappings.len() >= 64 {
                break;
            }
            if self
                .services
                .classify_cursor_shape(&mapping.sample)
                .ok()
                .flatten()
                .is_some()
            {
                builtins += 1;
                continue;
            }
            if !self
                .mac_mappings
                .mappings
                .iter()
                .any(|existing| cursor_samples_match(&existing.sample, &mapping.sample))
            {
                self.mac_mappings.mappings.push(mapping);
                added += 1;
            } else {
                duplicates += 1;
            }
        }
        if added > 0 {
            self.mac_mappings_dirty = true;
        }
        self.status_text = crate::i18n::t_fmt(
            self.config.language,
            "fingerprints.mac_imported_summary",
            &[
                ("added", &added.to_string()),
                ("builtins", &builtins.to_string()),
                ("duplicates", &duplicates.to_string()),
            ],
        );
    }

    fn export_macos_mappings(&mut self) {
        let Some(dst) = self.pick_file(cursor_platform::FileDialogKind::CursorMappingsExport)
        else {
            return;
        };
        match self.mac_mappings.save(&dst) {
            Ok(()) => {
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    "fingerprints.exported_to",
                    &[("path", &dst.display().to_string())],
                )
            }
            Err(err) => {
                self.status_text = crate::i18n::t_fmt(
                    self.config.language,
                    "fingerprints.export_failed",
                    &[("err", &err.to_string())],
                )
            }
        }
    }

    pub(crate) fn render_macos_mappings(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::t(self.config.language, "nav.fingerprints"),
            tokens,
        );
        sub_tab_bar(
            ui,
            &mut self.mac_fp_tab,
            &[
                (
                    MacFingerprintTab::Custom,
                    crate::i18n::t(self.config.language, "fingerprints.tab_custom"),
                ),
                (
                    MacFingerprintTab::Builtin,
                    crate::i18n::t(self.config.language, "fingerprints.tab_builtin"),
                ),
            ],
            tokens,
        );
        ui.add_space(10.0);
        match self.mac_fp_tab {
            MacFingerprintTab::Custom => self.render_macos_custom_mappings(ui, tokens),
            MacFingerprintTab::Builtin => self.render_macos_builtin_mappings(ui, tokens),
        }
    }

    fn render_macos_custom_mappings(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "fingerprints.mac_capture_section"),
                "",
                tokens,
            );
            ui.horizontal_wrapped(|ui| {
                let countdown_label = match self.mac_capture_mode {
                    Some(MacCaptureMode::Countdown { deadline }) => crate::i18n::t_fmt(
                        self.config.language,
                        "fingerprints.capture_countdown",
                        &[(
                            "secs",
                            &(deadline
                                .saturating_duration_since(Instant::now())
                                .as_secs_f32()
                                .ceil()
                                .max(1.0) as u32)
                                .to_string(),
                        )],
                    ),
                    _ => crate::i18n::t(self.config.language, "fingerprints.capture_after_3s")
                        .to_owned(),
                };
                let counting = matches!(
                    self.mac_capture_mode,
                    Some(MacCaptureMode::Countdown { .. })
                );
                if chip_button(ui, counting, &countdown_label, tokens).clicked() {
                    if counting {
                        self.mac_capture_mode = None;
                        self.status_text =
                            crate::i18n::t(self.config.language, "fingerprints.capture_cancelled")
                                .to_owned();
                    } else {
                        self.mac_capture_mode = Some(MacCaptureMode::Countdown {
                            deadline: Instant::now() + Duration::from_secs(3),
                        });
                        self.status_text =
                            crate::i18n::t(self.config.language, "fingerprints.capture_prompt")
                                .to_owned();
                    }
                }

                let (recording, record_label) = match self.mac_capture_mode {
                    Some(MacCaptureMode::Recording {
                        deadline, captured, ..
                    }) => (
                        true,
                        crate::i18n::t_fmt(
                            self.config.language,
                            "fingerprints.stop_recording",
                            &[
                                (
                                    "secs",
                                    &(deadline
                                        .saturating_duration_since(Instant::now())
                                        .as_secs_f32()
                                        .ceil()
                                        .max(1.0) as u32)
                                        .to_string(),
                                ),
                                ("count", &captured.to_string()),
                            ],
                        ),
                    ),
                    _ => (
                        false,
                        crate::i18n::t(self.config.language, "fingerprints.record_15s").to_owned(),
                    ),
                };
                if chip_button(ui, recording, &record_label, tokens).clicked() {
                    if recording {
                        let captured = match self.mac_capture_mode {
                            Some(MacCaptureMode::Recording { captured, .. }) => captured,
                            _ => 0,
                        };
                        self.mac_capture_mode = None;
                        self.status_text = crate::i18n::t_fmt(
                            self.config.language,
                            "fingerprints.record_stopped_count",
                            &[("count", &captured.to_string())],
                        );
                    } else {
                        self.mac_capture_mode = Some(MacCaptureMode::Recording {
                            deadline: Instant::now() + Duration::from_secs(15),
                            captured: 0,
                            last_seed: None,
                            fallback_sample_at: Instant::now(),
                        });
                        self.status_text =
                            crate::i18n::t(self.config.language, "fingerprints.recording_prompt")
                                .to_owned();
                    }
                }
                if chip_button(
                    ui,
                    false,
                    crate::i18n::t(self.config.language, "fingerprints.import_json"),
                    tokens,
                )
                .clicked()
                {
                    self.import_macos_mappings();
                }
                if chip_button(
                    ui,
                    false,
                    crate::i18n::t(self.config.language, "fingerprints.export_json"),
                    tokens,
                )
                .clicked()
                {
                    self.export_macos_mappings();
                }
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "fingerprints.mac_custom_desc",
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });

        ui.add_space(10.0);
        if self.mac_mappings.mappings.is_empty() {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "fingerprints.empty_custom",
                    ))
                    .size(13.5)
                    .family(semibold_family())
                    .color(tokens.on_surface),
                );
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "fingerprints.empty_custom_hint",
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                );
            });
            return;
        }
        let mut remove_idx = None;
        for (idx, mapping) in self.mac_mappings.mappings.iter_mut().enumerate() {
            ui.push_id(("mac_custom_fingerprint", idx), |ui| {
                md3_card(ui, tokens, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut mapping.label)
                                            .desired_width(140.0)
                                            .text_color(tokens.on_surface),
                                    )
                                    .changed()
                                {
                                    self.mac_mappings_dirty = true;
                                }
                                if !mapping.enabled {
                                    ui.label(
                                        egui::RichText::new(crate::i18n::t(
                                            self.config.language,
                                            "common.pending",
                                        ))
                                        .size(11.0)
                                        .family(semibold_family())
                                        .color(tokens.primary),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(crate::i18n::t_fmt(
                                        self.config.language,
                                        "fingerprints.mac_meta",
                                        &[
                                            ("w", &mapping.sample.width.to_string()),
                                            ("h", &mapping.sample.height.to_string()),
                                            ("hx", &mapping.sample.hot_x.to_string()),
                                            ("hy", &mapping.sample.hot_y.to_string()),
                                        ],
                                    ))
                                    .size(11.0)
                                    .color(tokens.on_surface_variant),
                                );
                            });
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                let mut selected = CursorKind::from_id(&mapping.target_kind)
                                    .unwrap_or(CursorKind::Normal);
                                let groups = self
                                    .preview_renderer
                                    .grouped_cursor_kinds(self.config.theme);
                                if cursor_kind_selector(
                                    ui,
                                    &format!("mac_custom_fp_kind_{idx}"),
                                    &mut selected,
                                    &groups,
                                    tokens,
                                ) {
                                    mapping.target_kind = selected.id().to_owned();
                                    mapping.enabled = true;
                                    self.mac_mappings_dirty = true;
                                }
                            });
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if chip_button(
                                ui,
                                false,
                                crate::i18n::t(self.config.language, "common.delete"),
                                tokens,
                            )
                            .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                            if md3_theme::md3_switch(ui, &mut mapping.enabled, tokens).changed() {
                                self.mac_mappings_dirty = true;
                            }
                        });
                    });
                });
            });
            ui.add_space(8.0);
        }
        if let Some(idx) = remove_idx {
            self.mac_mappings.mappings.remove(idx);
            self.mac_mappings_dirty = true;
            self.status_text =
                crate::i18n::t(self.config.language, "fingerprints.deleted_custom").to_owned();
        }
    }

    fn render_macos_builtin_mappings(&self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "fingerprints.tab_builtin"),
                "",
                tokens,
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "fingerprints.mac_builtin_desc",
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });
        ui.add_space(10.0);
        for (kind, selector) in BUILTIN_CURSOR_TEMPLATES {
            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(cursor_kind_label(*kind))
                            .size(13.0)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(*selector)
                                .size(11.0)
                                .monospace()
                                .color(tokens.on_surface_variant),
                        );
                    });
                });
            });
            ui.add_space(6.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cursor_samples_match;
    use cursor_platform::CursorShapeSample;

    fn sample(pixel: [u8; 4]) -> CursorShapeSample {
        CursorShapeSample {
            width: 1,
            height: 1,
            hot_x: 0,
            hot_y: 0,
            rgba: pixel.to_vec(),
        }
    }

    #[test]
    fn cursor_capture_deduplicates_channel_order_and_small_raster_noise() {
        assert!(cursor_samples_match(
            &sample([20, 30, 40, 255]),
            &sample([40, 30, 20, 255])
        ));
        assert!(cursor_samples_match(
            &sample([20, 30, 40, 255]),
            &sample([22, 31, 40, 255])
        ));
        assert!(!cursor_samples_match(
            &sample([20, 30, 40, 255]),
            &sample([80, 30, 40, 255])
        ));
    }

    #[test]
    fn cursor_capture_requires_matching_geometry_and_hotspot() {
        let base = sample([20, 30, 40, 255]);
        let mut moved_hotspot = base.clone();
        moved_hotspot.hot_x = 2;
        let mut different_size = base.clone();
        different_size.width = 2;
        different_size.rgba.extend_from_slice(&[20, 30, 40, 255]);
        assert!(!cursor_samples_match(&base, &moved_hotspot));
        assert!(!cursor_samples_match(&base, &different_size));
    }
}
