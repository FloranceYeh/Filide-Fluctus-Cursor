mod md3_theme;

use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use cursor_core::{ButtonAction, Config, ThemeVariant};
use eframe::egui;
use md3_theme::{Md3Tokens, apply_md3_theme, install_filide_font, md3_card, md3_switch_row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Appearance,
    Motion,
    Buttons,
    Performance,
}

struct SettingsApp {
    config: Config,
    config_path: PathBuf,
    page: NavPage,
    dirty: bool,
    status_text: String,
}

impl SettingsApp {
    fn new(config_path: PathBuf) -> Self {
        let config = load_config(&config_path).unwrap_or_default();
        Self {
            config,
            config_path,
            page: NavPage::Appearance,
            dirty: false,
            status_text: "已就绪".to_owned(),
        }
    }

    fn save(&mut self) {
        match save_config(&self.config_path, &self.config) {
            Ok(()) => {
                self.dirty = false;
                self.status_text = "已自动保存并触发热重载".to_owned();
            }
            Err(err) => {
                self.status_text = format!("保存失败: {err}");
            }
        }
    }

    fn render_nav_rail(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Filide Fluctus")
                    .size(16.0)
                    .strong()
                    .color(tokens.on_surface),
            );
            ui.label(
                egui::RichText::new("动态光标控制台")
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );
            ui.add_space(16.0);

            let items = [
                (NavPage::Appearance, "外观与光标包"),
                (NavPage::Motion, "动态与惯性"),
                (NavPage::Buttons, "按键反馈"),
                (NavPage::Performance, "寻针与性能"),
            ];
            for (page, label) in items {
                let selected = self.page == page;
                let fill = if selected {
                    tokens.primary_container
                } else {
                    egui::Color32::TRANSPARENT
                };
                let text_color = if selected {
                    tokens.on_primary_container
                } else {
                    tokens.on_surface_variant
                };
                let btn = egui::Button::new(egui::RichText::new(label).size(13.5).color(text_color))
                    .fill(fill)
                    .corner_radius(egui::CornerRadius::same(20))
                    .min_size(egui::vec2(148.0, 38.0));
                if ui.add(btn).clicked() {
                    self.page = page;
                }
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    egui::RichText::new(&self.status_text)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                );
                ui.add_space(6.0);
                let reset_btn = egui::Button::new(
                    egui::RichText::new("恢复默认设置")
                        .size(12.5)
                        .color(tokens.on_surface),
                )
                .fill(tokens.surface_container_high)
                .corner_radius(egui::CornerRadius::same(18))
                .min_size(egui::vec2(148.0, 34.0));
                if ui.add(reset_btn).clicked() {
                    let preserved_pack = self
                        .config
                        .pack_path
                        .clone()
                        .or_else(|| Some("assets/packs/Filide-Cursor".to_owned()));
                    self.config = Config {
                        pack_path: preserved_pack,
                        ..Config::default()
                    };
                    self.dirty = true;
                    self.status_text = "已恢复默认设置".to_owned();
                }
            });
        });
    }

    fn render_appearance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.label(egui::RichText::new("外观与光标包").size(22.0).strong());
        ui.add_space(6.0);

        md3_card(ui, tokens, |ui| {
            ui.label(egui::RichText::new("主题模式").size(14.0).strong());
            ui.horizontal(|ui| {
                for (variant, label) in [
                    (ThemeVariant::Light, "浅色 Light"),
                    (ThemeVariant::Dark, "深色 Dark"),
                ] {
                    let selected = self.config.theme == variant;
                    let fill = if selected {
                        tokens.primary
                    } else {
                        tokens.surface_container
                    };
                    let fg = if selected {
                        tokens.on_primary
                    } else {
                        tokens.on_surface
                    };
                    let btn = egui::Button::new(egui::RichText::new(label).color(fg))
                        .fill(fill)
                        .corner_radius(egui::CornerRadius::same(20));
                    if ui.add(btn).clicked() && !selected {
                        self.config.theme = variant;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            ui.label(egui::RichText::new("光标包路径 (Filide-Cursor)").size(14.0).strong());
            let mut path_str = self.config.pack_path.clone().unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut path_str)
                        .desired_width(f32::INFINITY)
                        .hint_text("assets/packs/Filide-Cursor"),
                )
                .changed()
            {
                self.config.pack_path = if path_str.trim().is_empty() {
                    None
                } else {
                    Some(path_str)
                };
                self.dirty = true;
            }
        });

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "隐藏 Windows 原生光标",
                "在普通桌面区域仅显示动态覆盖层",
                &mut self.config.hide_native_cursor,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "系统界面备用模式",
                "在开始菜单、任务栏与输入法候选框自动切回静态光标",
                &mut self.config.shell_cursor_fallback,
                tokens,
            ) {
                self.dirty = true;
            }
        });
    }

    fn render_motion(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.label(egui::RichText::new("动态与惯性").size(22.0).strong());
        ui.add_space(6.0);

        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "热点锚定惯性甩动",
                "热点绝对固定，尾部随移动速度产生阻尼滞后",
                &mut self.config.inertia.enabled,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(10.0);
            ui.label("甩动强度 (0× ~ 5×)");
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            ui.label("响应速度");
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            ui.label("最大拖拽位移");
            if ui
                .add(
                    egui::Slider::new(&mut self.config.inertia.max_drag_px, 2.0..=24.0)
                        .suffix(" px"),
                )
                .changed()
            {
                self.dirty = true;
            }
        });
    }

    fn render_buttons(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.label(egui::RichText::new("按键反馈").size(22.0).strong());
        ui.add_space(6.0);

        md3_card(ui, tokens, |ui| {
            self.dirty |= action_row(ui, "左键动效", &mut self.config.click_feedback.left, tokens);
            self.dirty |= action_row(ui, "中键动效", &mut self.config.click_feedback.middle, tokens);
            self.dirty |= action_row(ui, "右键动效", &mut self.config.click_feedback.right, tokens);
            ui.add_space(8.0);
            ui.label("回弹势能");
            if ui
                .add(
                    egui::Slider::new(&mut self.config.click_feedback.rebound_energy, 0.0..=4.0)
                        .suffix("×"),
                )
                .changed()
            {
                self.dirty = true;
            }
        });
    }

    fn render_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.label(egui::RichText::new("寻针与性能").size(22.0).strong());
        ui.add_space(6.0);

        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "晃动寻找指针",
                "快速往返晃动鼠标时临时放大光标",
                &mut self.config.finder.enabled,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.label("最大放大倍率");
            if ui
                .add(egui::Slider::new(&mut self.config.finder.max_scale, 2.0..=7.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
        });

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            ui.label("刷新率上限 (FPS)");
            if ui
                .add(egui::Slider::new(&mut self.config.max_fps, 30..=240).suffix(" Hz"))
                .changed()
            {
                self.dirty = true;
            }
            ui.label("静止休眠延迟");
            if ui
                .add(
                    egui::Slider::new(&mut self.config.idle_sleep_after_ms, 50..=500)
                        .suffix(" ms"),
                )
                .changed()
            {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "全屏游戏/视频自动避让",
                "检测到全屏窗口时自动恢复原生光标",
                &mut self.config.yield_on_fullscreen,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                "管理员窗口避让 (UIPI)",
                "在高权限窗口上方自动切回静态备用光标",
                &mut self.config.yield_on_elevated,
                tokens,
            ) {
                self.dirty = true;
            }
        });
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let tokens = apply_md3_theme(ctx, self.config.theme);

        // Custom frameless MD3 title bar (replaces OS native decorations).
        egui::TopBottomPanel::top("md3_titlebar")
            .exact_height(40.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let drag_width = (ui.available_width() - 72.0).max(60.0);
                    let (drag_rect, drag_resp) = ui.allocate_exact_size(
                        egui::vec2(drag_width, 28.0),
                        egui::Sense::drag(),
                    );
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    ui.painter().text(
                        egui::pos2(drag_rect.left() + 4.0, drag_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Filide Fluctus Cursor",
                        egui::FontId::proportional(13.5),
                        tokens.on_surface,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_btn = egui::Button::new(
                            egui::RichText::new("×").size(14.0).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .corner_radius(egui::CornerRadius::same(14))
                        .min_size(egui::vec2(28.0, 26.0));
                        if ui.add(close_btn).on_hover_text("关闭").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let min_btn = egui::Button::new(
                            egui::RichText::new("—").size(12.0).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .corner_radius(egui::CornerRadius::same(14))
                        .min_size(egui::vec2(28.0, 26.0));
                        if ui.add(min_btn).on_hover_text("最小化").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });

        egui::SidePanel::left("md3_nav_rail")
            .resizable(false)
            .exact_width(176.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ctx, |ui| {
                self.render_nav_rail(ui, tokens);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface)
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                    NavPage::Appearance => self.render_appearance(ui, tokens),
                    NavPage::Motion => self.render_motion(ui, tokens),
                    NavPage::Buttons => self.render_buttons(ui, tokens),
                    NavPage::Performance => self.render_performance(ui, tokens),
                });
            });

        if self.dirty {
            self.save();
        }
    }
}

fn action_row(
    ui: &mut egui::Ui,
    label: &str,
    current: &mut ButtonAction,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(14.0).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (action, text) in [
                (ButtonAction::None, "无"),
                (ButtonAction::Secondary, "次动效"),
                (ButtonAction::Squeeze, "收缩"),
                (ButtonAction::Primary, "主动效"),
            ] {
                let selected = *current == action;
                let fill = if selected {
                    tokens.primary
                } else {
                    tokens.surface_container
                };
                let fg = if selected {
                    tokens.on_primary
                } else {
                    tokens.on_surface
                };
                let btn = egui::Button::new(egui::RichText::new(text).size(12.5).color(fg))
                    .fill(fill)
                    .corner_radius(egui::CornerRadius::same(16));
                if ui.add(btn).clicked() && !selected {
                    *current = action;
                    changed = true;
                }
            }
        });
    });
    changed
}

fn load_config(path: &PathBuf) -> Result<Config> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

fn save_config(path: &PathBuf, config: &Config) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(config)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn run_gui(config_path: PathBuf) -> eframe::Result<()> {
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
    let icon = egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 32,
        height: 32,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 520.0])
            .with_min_inner_size([600.0, 440.0])
            .with_icon(std::sync::Arc::new(icon))
            .with_decorations(false)
            .with_title("Filide Fluctus Cursor"),
        ..Default::default()
    };

    eframe::run_native(
        "Filide Fluctus Cursor",
        options,
        Box::new(move |cc| {
            install_filide_font(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::new(config_path)))
        }),
    )
}
