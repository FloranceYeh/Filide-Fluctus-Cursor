use eframe::egui::{self};

use crate::md3_theme::{md3_card, md3_switch_row, Md3Tokens};
use crate::widgets::{page_heading, section_caption, slider_label};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn render_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "辅助与性能", tokens);
        let capabilities = self.services.capabilities();
        let macos_runtime = self.services.backend().id == cursor_platform::BackendId::MacOs;
        if !capabilities.cursor_overlay {
            ui.label("系统光标后端尚未实现。当前支持光标包、动效包、配置编辑和窗口内实时预览，运行参数会保留供后端接入。");
            ui.add_space(10.0);
        } else if macos_runtime {
            ui.label("macOS 通过菜单栏 FFC 启用动态光标；关闭设置窗口不会停止常驻运行。");
            ui.add_space(10.0);
        }
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "性能与避让", tokens);
            let mut follow = self.config.follows_display_refresh();
            if !macos_runtime
                && md3_switch_row(
                    ui,
                    "跟随显示器刷新率",
                    "跟随鼠标所在屏幕；静止时仍会休眠",
                    &mut follow,
                    tokens,
                )
            {
                self.config.follow_display_refresh = Some(follow);
                self.dirty = true;
            }
            slider_label(ui, "刷新率上限 (FPS)", tokens);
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
                slider_label(ui, "静止休眠延迟", tokens);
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
                "局部 2× 超采样抗锯齿",
                "仅对光标包围盒做 2× 渲染并盒滤波下采样，平滑白底与非整数 DPI 边缘（略增内存与 CPU）",
                &mut self.config.supersample_2x,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        #[cfg(windows)]
        self.render_windows_performance(ui, tokens);
    }
}
