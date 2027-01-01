use eframe::egui;

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{hotkey_row, section_caption};
use crate::{HotkeySlot, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_macos_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t(self.config.language, "performance_macos.menu_bar_icon"),
                "",
                tokens,
            );
            let mut hide_tray = self.config.hide_tray_icon;
            if md3_switch_row(
                ui,
                crate::i18n::t(self.config.language, "performance_macos.hide_menu_bar_icon"),
                crate::i18n::t(self.config.language, "performance_macos.hide_menubar_desc"),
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
                crate::i18n::t(
                    self.config.language,
                    "performance_macos.hotkey_open_gui_desc",
                ),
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
                crate::i18n::t(self.config.language, "performance_macos.hotkey_toggle_anim"),
                crate::i18n::t(
                    self.config.language,
                    "performance_macos.hotkey_toggle_anim_desc",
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
                crate::i18n::t(self.config.language, "performance_macos.hotkey_capture"),
                crate::i18n::t(
                    self.config.language,
                    "performance_macos.hotkey_capture_desc",
                ),
                HotkeySlot::CaptureCursor,
                &mut self.config.hotkeys.capture_cursor,
                "Ctrl+Alt+C",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            let all_hotkeys = [
                self.config.hotkeys.open_gui.trim(),
                self.config.hotkeys.toggle_pause.trim(),
                self.config.hotkeys.capture_cursor.trim(),
            ];
            let conflict = (0..all_hotkeys.len()).any(|i| {
                !all_hotkeys[i].is_empty()
                    && ((i + 1)..all_hotkeys.len())
                        .any(|j| all_hotkeys[i].eq_ignore_ascii_case(all_hotkeys[j]))
            });
            if conflict {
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
                            "performance_macos.hotkey_hint",
                        ))
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            }
        });
    }
}
