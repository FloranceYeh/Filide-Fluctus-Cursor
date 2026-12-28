use eframe::egui;

use crate::md3_theme::{md3_card, Md3Tokens};
use crate::widgets::{hotkey_row, section_caption};
use crate::{HotkeySlot, SettingsApp};

impl SettingsApp {
    pub(crate) fn render_macos_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "全局快捷键", tokens);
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
            let pause = self.config.hotkeys.toggle_pause.trim();
            let capture = self.config.hotkeys.capture_cursor.trim();
            let conflict = !pause.is_empty() && pause.eq_ignore_ascii_case(capture);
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
                            "点击按钮后按下组合键即可录制（Esc 取消）；支持 Ctrl / Alt / Shift + 字母 / 数字 / F1–F12。",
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
