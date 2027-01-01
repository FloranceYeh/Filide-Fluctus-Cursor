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
                "隐藏右上角菜单栏图标但保持后台运行；建议先在下方设置一键打开设置快捷键",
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
            section_caption(ui, "全局快捷键", "", tokens);
            hotkey_row(
                ui,
                "打开设置界面 (GUI)",
                "一键打开或唤起设置窗口（隐藏菜单栏图标时建议设置）",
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
                "开始 / 暂停动态光标",
                "触发现有菜单栏开始 / 暂停动作",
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
                "立即采集当前光标",
                "采集当前系统光标并按现有规则去重",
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
                    egui::RichText::new("不同操作不能使用相同快捷键，请修改其中重复项。")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(217, 65, 65)),
                );
            } else {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "点击按钮后按下组合键即可录制（Esc 取消）；支持 ⌘ ⌃ ⌥ ⇧ 与字母、数字或 F1–F12 组合。",
                        )
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            }
        });
    }
}
