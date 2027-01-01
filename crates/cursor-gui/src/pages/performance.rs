use eframe::egui::{self, CornerRadius, Stroke};

use crate::md3_theme::{md3_card, md3_switch_row, semibold_family, Md3Tokens};
#[cfg(any(windows, target_os = "macos"))]
use crate::widgets::format_recorded_hotkey;
use crate::widgets::{
    chip_button, field_label, outlined_action_button, page_heading, section_caption,
};
#[cfg(any(windows, target_os = "macos"))]
use crate::HotkeySlot;
use crate::SettingsApp;

impl SettingsApp {
    #[cfg(any(windows, target_os = "macos"))]
    pub(crate) fn poll_hotkey_recording(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.recording_hotkey else {
            return;
        };
        for event in ctx.input(|input| input.events.clone()) {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if key == egui::Key::Escape {
                self.recording_hotkey = None;
                self.status_text = "已取消快捷键录制".to_owned();
                return;
            }
            let Some(spec) = format_recorded_hotkey(modifiers, key) else {
                continue;
            };
            let mut conflicts_with = Vec::new();
            match slot {
                HotkeySlot::TogglePause => {
                    conflicts_with.push(self.config.hotkeys.open_gui.as_str());
                    #[cfg(windows)]
                    conflicts_with.extend([
                        self.config.hotkeys.capture_fingerprint.as_str(),
                        self.config.hotkeys.toggle_exclude_from_capture.as_str(),
                    ]);
                    #[cfg(target_os = "macos")]
                    conflicts_with.push(self.config.hotkeys.capture_cursor.as_str());
                }
                HotkeySlot::OpenGui => {
                    conflicts_with.push(self.config.hotkeys.toggle_pause.as_str());
                    #[cfg(windows)]
                    conflicts_with.extend([
                        self.config.hotkeys.capture_fingerprint.as_str(),
                        self.config.hotkeys.toggle_exclude_from_capture.as_str(),
                    ]);
                    #[cfg(target_os = "macos")]
                    conflicts_with.push(self.config.hotkeys.capture_cursor.as_str());
                }
                #[cfg(windows)]
                HotkeySlot::CaptureFingerprint => conflicts_with.extend([
                    self.config.hotkeys.toggle_pause.as_str(),
                    self.config.hotkeys.open_gui.as_str(),
                    self.config.hotkeys.toggle_exclude_from_capture.as_str(),
                ]),
                #[cfg(windows)]
                HotkeySlot::ToggleExcludeFromCapture => conflicts_with.extend([
                    self.config.hotkeys.toggle_pause.as_str(),
                    self.config.hotkeys.open_gui.as_str(),
                    self.config.hotkeys.capture_fingerprint.as_str(),
                ]),
                #[cfg(target_os = "macos")]
                HotkeySlot::CaptureCursor => conflicts_with.extend([
                    self.config.hotkeys.toggle_pause.as_str(),
                    self.config.hotkeys.open_gui.as_str(),
                ]),
            }
            if conflicts_with
                .iter()
                .any(|other| !other.is_empty() && other.eq_ignore_ascii_case(&spec))
            {
                self.recording_hotkey = None;
                self.status_text = "该快捷键已分配给其他操作，请选择不同组合键".to_owned();
                return;
            }
            match slot {
                HotkeySlot::TogglePause => self.config.hotkeys.toggle_pause = spec.clone(),
                HotkeySlot::OpenGui => self.config.hotkeys.open_gui = spec.clone(),
                #[cfg(windows)]
                HotkeySlot::CaptureFingerprint => {
                    self.config.hotkeys.capture_fingerprint = spec.clone()
                }
                #[cfg(windows)]
                HotkeySlot::ToggleExcludeFromCapture => {
                    self.config.hotkeys.toggle_exclude_from_capture = spec.clone()
                }
                #[cfg(target_os = "macos")]
                HotkeySlot::CaptureCursor => self.config.hotkeys.capture_cursor = spec.clone(),
            }
            self.recording_hotkey = None;
            self.dirty = true;
            self.status_text = format!("已设置快捷键：{spec}");
            return;
        }
    }

    pub(crate) fn render_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(
            ui,
            crate::i18n::tr(self.config.language, "辅助与性能", "Performance"),
            tokens,
        );
        let capabilities = self.services.capabilities();
        let macos_runtime = self.services.backend().id == cursor_platform::BackendId::MacOs;
        if !capabilities.cursor_overlay {
            ui.label("系统光标后端尚未实现。当前支持光标包、动效包、配置编辑和窗口内实时预览，运行参数会保留供后端接入。");
            ui.add_space(10.0);
        }
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::tr(self.config.language, "性能", "Performance"),
                "",
                tokens,
            );
            let mut follow = self.config.follows_display_refresh();
            if !macos_runtime
                && md3_switch_row(
                    ui,
                    crate::i18n::tr(
                        self.config.language,
                        "跟随显示器刷新率",
                        "Follow Monitor Refresh Rate",
                    ),
                    "跟随鼠标所在屏幕；静止时仍会休眠",
                    &mut follow,
                    tokens,
                )
            {
                self.config.follow_display_refresh = Some(follow);
                self.dirty = true;
            }
            field_label(
                ui,
                crate::i18n::tr(self.config.language, "刷新率上限 (FPS)", "FPS Cap"),
                tokens,
            );
            if ui
                .add_enabled(
                    macos_runtime || !follow,
                    egui::Slider::new(&mut self.config.max_fps, 30..=240)
                        .suffix(" Hz")
                        .clamping(egui::SliderClamping::Edits),
                )
                .changed()
            {
                self.dirty = true;
            }
            if !macos_runtime {
                field_label(
                    ui,
                    crate::i18n::tr(self.config.language, "静止休眠延迟", "Idle Sleep Delay"),
                    tokens,
                );
                if ui
                    .add(
                        egui::Slider::new(&mut self.config.idle_sleep_after_ms, 50..=500)
                            .suffix(" ms"),
                    )
                    .changed()
                {
                    self.dirty = true;
                }
            }
            if md3_switch_row(
                ui,
                crate::i18n::tr(self.config.language, "局部 2× 超采样抗锯齿", "Local 2× Supersampling AA"),
                "仅对光标包围盒做 2× 渲染并盒滤波下采样，平滑白底与非整数 DPI 边缘（略增内存与 CPU）",
                &mut self.config.supersample_2x,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        #[cfg(windows)]
        self.render_windows_performance(ui, tokens);
        #[cfg(target_os = "macos")]
        self.render_macos_performance(ui, tokens);

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::tr(self.config.language, "配置管理", "Config Management"),
                "",
                tokens,
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "将主题、缩放、已启用的光标包与动效包、所有动效绑定、快捷键、避让和性能选项全部恢复为出厂默认（不会删除本地已导入的包文件或自定义指纹）。",
                    )
                    .size(12.0)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            if !self.confirm_reset_all_config {
                if outlined_action_button(
                    ui,
                    "恢复全部默认设置",
                    egui::vec2(160.0, 32.0),
                    16,
                    tokens,
                    true,
                )
                .clicked()
                {
                    self.confirm_reset_all_config = true;
                }
            } else {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "确认将所有设置恢复为出厂默认？当前自定义配置将被覆盖。",
                        )
                        .size(12.0)
                        .family(semibold_family())
                        .color(tokens.error),
                    )
                    .wrap(),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let confirm_btn = egui::Button::new(
                        egui::RichText::new("确认恢复默认")
                            .size(12.5)
                            .family(semibold_family())
                            .color(tokens.error),
                    )
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.2_f32, tokens.error))
                    .corner_radius(CornerRadius::same(16))
                    .min_size(egui::vec2(0.0, 32.0));
                    if ui.add(confirm_btn).clicked() {
                        self.apply_full_default_reset();
                    }
                    if chip_button(ui, false, "取消", tokens).clicked() {
                        self.confirm_reset_all_config = false;
                    }
                });
            }
        });
        // Keep the shared notice-box severity reachable on non-Windows builds where the
        // remote-control compatibility hint is not rendered.
        let _ = crate::widgets::NoticeSeverity::Hint;
    }
}
