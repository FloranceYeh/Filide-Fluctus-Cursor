use cursor_core::RemoteControlCompat;
use cursor_platform_win::shell_guard::BUILTIN_PROTECTED_SHELL_CLASSES;
use eframe::egui::{self};

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{
    chip_button, field_label, hotkey_row, notice_box, section_caption, NoticeSeverity,
};
use crate::{elevate_request_signal_path, HotkeySlot, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_windows_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "performance_win.yield_exclusion"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.auto_yield_on_fullscreen_games_video",
                ),
                crate::i18n::t(
                    self.config.language,
                    "performance_win.yield_fullscreen_desc",
                ),
                &mut self.config.yield_on_fullscreen,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.yield_on_elevated_windows_uipi",
                ),
                crate::i18n::t(self.config.language, "performance_win.yield_elevated_desc"),
                &mut self.config.yield_on_elevated,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                section_caption(
                    ui,
                    crate::i18n::t(
                        self.config.language,
                        "performance_win.native_fallback_classes",
                    ),
                    "",
                    tokens,
                );
                let has_overrides = !self.config.extra_protected_shell_classes.is_empty()
                    || !self.config.disabled_protected_shell_classes.is_empty();
                if has_overrides {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if chip_button(
                            ui,
                            false,
                            crate::i18n::t(self.config.language, "common.reset_default"),
                            tokens,
                        )
                        .clicked()
                        {
                            self.config.extra_protected_shell_classes.clear();
                            self.config.disabled_protected_shell_classes.clear();
                            self.dirty = true;
                        }
                    });
                }
            });
            ui.add(
                egui::Label::new(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "performance_win.native_fallback_classes_desc",
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let input_h = 34.0;
                let btn_w = 68.0;
                let input_w =
                    (ui.available_width() - btn_w - ui.spacing().item_spacing.x).max(160.0);
                let resp = ui
                    .scope(|ui| {
                        ui.style_mut().visuals.widgets.inactive.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.hovered.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.active.corner_radius =
                            egui::CornerRadius::same(10);
                        let edit = egui::TextEdit::singleline(&mut self.shell_class_input)
                            .hint_text(crate::i18n::t(
                                self.config.language,
                                "performance_win.window_class_hint",
                            ))
                            .margin(egui::vec2(10.0, 7.0))
                            .desired_width(input_w);
                        ui.add_sized([input_w, input_h], edit)
                    })
                    .inner;
                let pressed_enter =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add_btn = ui.add_sized(
                    [btn_w, input_h],
                    egui::Button::new(crate::i18n::t(self.config.language, "common.add"))
                        .corner_radius(egui::CornerRadius::same(10)),
                );
                if (add_btn.clicked() || pressed_enter) && !self.shell_class_input.trim().is_empty()
                {
                    let cls = self.shell_class_input.trim().to_owned();
                    let before_disabled = self.config.disabled_protected_shell_classes.len();
                    self.config
                        .disabled_protected_shell_classes
                        .retain(|c| c != &cls);
                    if self.config.disabled_protected_shell_classes.len() != before_disabled {
                        self.dirty = true;
                    }
                    if !BUILTIN_PROTECTED_SHELL_CLASSES.contains(&cls.as_str())
                        && !self.config.extra_protected_shell_classes.contains(&cls)
                    {
                        self.config.extra_protected_shell_classes.push(cls);
                        self.dirty = true;
                    }
                    self.shell_class_input.clear();
                }
            });

            if !self.config.extra_protected_shell_classes.is_empty() {
                ui.add_space(6.0);
                let mut remove_idx: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (idx, cls) in self.config.extra_protected_shell_classes.iter().enumerate() {
                        let label = egui::RichText::new(format!("{cls}  ×"))
                            .size(11.5)
                            .color(tokens.on_surface);
                        if ui
                            .selectable_label(true, label)
                            .on_hover_text(crate::i18n::t(
                                self.config.language,
                                "performance_win.remove_custom_class_hover",
                            ))
                            .clicked()
                        {
                            remove_idx = Some(idx);
                        }
                    }
                });
                if let Some(idx) = remove_idx {
                    self.config.extra_protected_shell_classes.remove(idx);
                    self.dirty = true;
                }
            }

            ui.add_space(4.0);
            egui::CollapsingHeader::new(crate::i18n::t_fmt(
                self.config.language,
                "performance_win.builtin_default_classes",
                &[("count", &BUILTIN_PROTECTED_SHELL_CLASSES.len().to_string())],
            ))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "performance_win.builtin_classes_legend",
                    ))
                    .size(11.0)
                    .color(tokens.on_surface_variant),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for &cls in BUILTIN_PROTECTED_SHELL_CLASSES {
                        let disabled = self
                            .config
                            .disabled_protected_shell_classes
                            .iter()
                            .any(|c| c == cls);
                        let label = egui::RichText::new(cls).size(11.5).color(if disabled {
                            tokens.on_surface_variant
                        } else {
                            tokens.on_surface
                        });
                        if ui.selectable_label(!disabled, label).clicked() {
                            if disabled {
                                self.config
                                    .disabled_protected_shell_classes
                                    .retain(|c| c != cls);
                            } else {
                                self.config
                                    .disabled_protected_shell_classes
                                    .push(cls.to_owned());
                            }
                            self.dirty = true;
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "performance_win.system_integration"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "performance_win.launch_on_startup"),
                crate::i18n::t(self.config.language, "performance_win.autostart_desc"),
                &mut self.config.launch_on_startup,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.associate_ffcpack_files_with_filide_fluctus_curs",
                ),
                crate::i18n::t(self.config.language, "performance_win.assoc_ffcpack_desc"),
                &mut self.config.associate_ffcpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.associate_ffmpack_files_with_filide_fluctus_curs",
                ),
                crate::i18n::t(self.config.language, "performance_win.assoc_ffmpack_desc"),
                &mut self.config.associate_ffmpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.associate_ffapack_files_with_filide_fluctus_curs",
                ),
                crate::i18n::t(self.config.language, "performance_win.assoc_ffapack_desc"),
                &mut self.config.associate_ffapack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.hide_cursor_in_screenshots_recordings",
                ),
                crate::i18n::t(self.config.language, "performance_win.exclude_capture_desc"),
                &mut self.config.exclude_from_capture,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            field_label(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.remote_control_compatibility",
                ),
                tokens,
            );
            let current_compat = self.config.resolved_remote_control_compat();
            ui.horizontal_wrapped(|ui| {
                for (mode, label) in [
                    (
                        RemoteControlCompat::AllowCapture,
                        crate::i18n::t(self.config.language, "performance_win.remote_compat_allow"),
                    ),
                    (
                        RemoteControlCompat::StaticCursor,
                        crate::i18n::t(
                            self.config.language,
                            "performance_win.remote_compat_static",
                        ),
                    ),
                    (
                        RemoteControlCompat::Off,
                        crate::i18n::t(self.config.language, "common.off"),
                    ),
                ] {
                    if chip_button(ui, current_compat == mode, label, tokens).clicked()
                        && (current_compat != mode
                            || self.config.remote_control_compat != Some(mode))
                    {
                        self.config.remote_control_compat = Some(mode);
                        self.dirty = true;
                    }
                }
            });
            ui.add_space(4.0);
            let compat_hint = match current_compat {
                RemoteControlCompat::AllowCapture => crate::i18n::t(
                    self.config.language,
                    "performance_win.remote_compat_allow_desc",
                ),
                RemoteControlCompat::StaticCursor => crate::i18n::t(
                    self.config.language,
                    "performance_win.remote_compat_static_desc",
                ),
                RemoteControlCompat::Off => crate::i18n::t(
                    self.config.language,
                    "performance_win.remote_compat_off_desc",
                ),
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(compat_hint)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            if self.config.hide_native_cursor && self.config.exclude_from_capture {
                ui.add_space(6.0);
                let is_off = current_compat == RemoteControlCompat::Off;
                let (severity, notice) = if is_off {
                    (
                        NoticeSeverity::Warning,
                        crate::i18n::t(
                            self.config.language,
                            "performance_win.remote_compat_warning",
                        ),
                    )
                } else {
                    (
                        NoticeSeverity::Hint,
                        crate::i18n::t(self.config.language, "performance_win.remote_compat_tip"),
                    )
                };
                notice_box(ui, notice, severity, tokens);
            }
            ui.add_space(4.0);
            let mut hide_tray = self.config.hide_tray_icon;
            if md3_switch_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.hide_system_tray_icon",
                ),
                crate::i18n::t(self.config.language, "performance_win.hide_tray_desc"),
                &mut hide_tray,
                tokens,
            ) {
                if hide_tray && !self.config.hide_tray_icon {
                    self.hide_tray_alert_open = true;
                } else {
                    self.config.hide_tray_icon = hide_tray;
                    self.dirty = true;
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "common.global_hotkeys"),
                "",
                tokens,
            );
            hotkey_row(
                ui,
                crate::i18n::t(self.config.language, "performance_macos.hotkey_open_gui"),
                crate::i18n::t(self.config.language, "performance_win.hotkey_open_gui_desc"),
                HotkeySlot::OpenGui,
                &mut self.config.hotkeys.open_gui,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                crate::i18n::t(self.config.language, "performance_win.hotkey_toggle_anim"),
                crate::i18n::t(
                    self.config.language,
                    "performance_win.hotkey_toggle_anim_desc",
                ),
                HotkeySlot::TogglePause,
                &mut self.config.hotkeys.toggle_pause,
                "Ctrl+Alt+M",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                crate::i18n::t(self.config.language, "performance_win.hotkey_capture"),
                crate::i18n::t(self.config.language, "performance_win.hotkey_capture_desc"),
                HotkeySlot::CaptureFingerprint,
                &mut self.config.hotkeys.capture_fingerprint,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                crate::i18n::t(
                    self.config.language,
                    "performance_win.hotkey_toggle_capture",
                ),
                crate::i18n::t(
                    self.config.language,
                    "performance_win.hotkey_toggle_capture_desc",
                ),
                HotkeySlot::ToggleExcludeFromCapture,
                &mut self.config.hotkeys.toggle_exclude_from_capture,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            let all_hotkeys = [
                self.config.hotkeys.open_gui.trim(),
                self.config.hotkeys.toggle_pause.trim(),
                self.config.hotkeys.capture_fingerprint.trim(),
                self.config.hotkeys.toggle_exclude_from_capture.trim(),
            ];
            let has_conflict = (0..all_hotkeys.len()).any(|i| {
                !all_hotkeys[i].is_empty()
                    && ((i + 1)..all_hotkeys.len())
                        .any(|j| all_hotkeys[i].eq_ignore_ascii_case(all_hotkeys[j]))
            });
            if has_conflict {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(crate::i18n::t(
                        self.config.language,
                        "common.hotkey_duplicate_warning",
                    ))
                    .size(11.5)
                    .color(egui::Color32::from_rgb(217, 65, 65)),
                );
            } else {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(crate::i18n::t(
                            self.config.language,
                            "performance_win.hotkey_hint",
                        ))
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "performance_win.permissions"),
                "",
                tokens,
            );
            let is_elevated = cursor_platform_win::elevation::is_current_process_elevated();
            let mut elevate_checked = is_elevated;
            let elevate_subtitle = if is_elevated {
                crate::i18n::t(self.config.language, "performance_win.elevated_desc_on")
            } else {
                crate::i18n::t(self.config.language, "performance_win.elevated_desc_off")
            };
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "performance_win.run_as_administrator"),
                elevate_subtitle,
                &mut elevate_checked,
                tokens,
            ) {
                if !is_elevated && elevate_checked {
                    let signal = elevate_request_signal_path(&self.config_path);
                    match std::fs::write(&signal, "1") {
                        Ok(()) => {
                            self.status_text = crate::i18n::t(
                                self.config.language,
                                "performance_win.elevation_requesting",
                            )
                            .to_owned();
                        }
                        Err(err) => {
                            self.status_text = crate::i18n::t_fmt(
                                self.config.language,
                                "performance_win.elevation_failed",
                                &[("err", &err.to_string())],
                            );
                        }
                    }
                } else if is_elevated {
                    self.status_text = crate::i18n::t(
                        self.config.language,
                        "performance_win.elevated_already_status",
                    )
                    .to_owned();
                }
            }
        });
    }
}
