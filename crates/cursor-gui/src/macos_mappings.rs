use cursor_core::CursorKind;
use eframe::egui;

use crate::md3_theme::{self, md3_card, semibold_family, Md3Tokens};
use crate::widgets::{chip_button, cursor_kind_selector, page_heading, section_caption};
use crate::SettingsApp;

impl SettingsApp {
    pub(crate) fn poll_macos_cursor_capture(&mut self, ctx: &egui::Context) {
        let Some(deadline) = self.mac_capture_deadline else {
            return;
        };
        let now = std::time::Instant::now();
        if now < deadline {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
            return;
        }
        self.mac_capture_deadline = None;
        match self.services.capture_cursor_shape() {
            Ok(sample) => {
                if self
                    .mac_mappings
                    .mappings
                    .iter()
                    .any(|mapping| mapping.sample == sample)
                {
                    self.status_text = "该光标指纹已存在，没有重复添加".to_owned();
                    return;
                }
                let ordinal = self.mac_mappings.mappings.len() + 1;
                self.mac_mappings.mappings.push(
                    cursor_platform_macos::cursor_shape::MacCursorMapping {
                        label: format!("待处理 #{ordinal}"),
                        target_kind: CursorKind::Normal.id().to_owned(),
                        enabled: false,
                        sample,
                    },
                );
                self.mac_mappings_dirty = true;
                self.status_text = "已采集新光标指纹，请在下方选择映射目标".to_owned();
            }
            Err(err) => self.status_text = format!("采集系统光标失败：{err}"),
        }
    }

    pub(crate) fn render_macos_mappings(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "指纹映射", tokens);
        ui.add_space(10.0);

        md3_card(ui, tokens, |ui| {
            section_caption(ui, "采集与映射", tokens);
            ui.horizontal_wrapped(|ui| {
                let countdown_label = match self.mac_capture_deadline {
                    Some(deadline) => {
                        let secs = deadline
                            .saturating_duration_since(std::time::Instant::now())
                            .as_secs_f32()
                            .ceil()
                            .max(1.0) as u32;
                        format!("抓取倒计时 {secs}s…")
                    }
                    None => "3 秒后抓取".to_owned(),
                };
                let counting = self.mac_capture_deadline.is_some();
                if chip_button(ui, counting, &countdown_label, tokens).clicked() {
                    if counting {
                        self.mac_capture_deadline = None;
                        self.status_text = "已取消倒计时抓取".to_owned();
                    } else {
                        self.mac_capture_deadline =
                            Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
                        self.status_text = "请把鼠标移到目标光标上，3 秒后自动抓取…".to_owned();
                    }
                }
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "采集内容仅含光标图像和热点，不截屏。新规则会先保持停用；选择映射目标后再启用。保存后运行时自动热重载。",
                    )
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
                    egui::RichText::new("还没有自定义指纹规则")
                        .size(13.5)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.label(
                    egui::RichText::new(
                        "点击上方「3 秒后抓取」捕获第三方软件的特殊光标。系统已知形状仍由内置映射识别。",
                    )
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                );
            });
        } else {
            let mut remove_idx = None;
            for (idx, mapping) in self.mac_mappings.mappings.iter_mut().enumerate() {
                ui.push_id(("mac_custom_fingerprint", idx), |ui| {
                    md3_card(ui, tokens, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    let edit = egui::TextEdit::singleline(&mut mapping.label)
                                        .desired_width(140.0)
                                        .text_color(tokens.on_surface);
                                    if ui.add(edit).changed() {
                                        self.mac_mappings_dirty = true;
                                    }
                                    if !mapping.enabled {
                                        ui.label(
                                            egui::RichText::new("待处理")
                                                .size(11.0)
                                                .family(semibold_family())
                                                .color(tokens.primary),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}×{} · 热点 {},{}",
                                            mapping.sample.width,
                                            mapping.sample.height,
                                            mapping.sample.hot_x,
                                            mapping.sample.hot_y,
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
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if chip_button(ui, false, "删除", tokens).clicked() {
                                        remove_idx = Some(idx);
                                    }
                                    if md3_theme::md3_switch(ui, &mut mapping.enabled, tokens)
                                        .changed()
                                    {
                                        self.mac_mappings_dirty = true;
                                    }
                                },
                            );
                        });
                    });
                });
                ui.add_space(8.0);
            }
            if let Some(idx) = remove_idx {
                self.mac_mappings.mappings.remove(idx);
                self.mac_mappings_dirty = true;
                self.status_text = "已删除自定义指纹规则".to_owned();
            }
        }
    }
}
