mod md3_theme;

use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use std::time::Instant;

use cursor_core::{
    ButtonAction, Config, CursorKind, MotionCurve, MotionStyle, ScrollSpinner, ThemeVariant, TransitionAnimator,
    TransitionStyle,
};
use cursor_render::{CursorRenderer, FrameTransform, RigVectorRenderer};
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use md3_theme::{
    Md3Tokens, apply_md3_theme, curve_preview, install_filide_font, md3_card, md3_switch_row, semibold_family,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Preview,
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
    preview_kind: CursorKind,
    preview_renderer: RigVectorRenderer,
    preview_transition: TransitionAnimator,
    preview_scroll: ScrollSpinner,
    preview_texture: Option<egui::TextureHandle>,
    start_time: Instant,
    last_frame: Instant,
}

impl SettingsApp {
    fn new(config_path: PathBuf) -> Self {
        let config = load_config(&config_path).unwrap_or_default();
        let theme_for_preview = config.theme;
        Self {
            config,
            config_path,
            page: NavPage::Appearance,
            dirty: false,
            status_text: "已就绪".to_owned(),
            preview_kind: CursorKind::Normal,
            preview_renderer: {
                let mut r = RigVectorRenderer::new(160, 160, theme_for_preview)
                    .expect("failed to init preview renderer");
                r.set_base_scale(3.6);
                r
            },
            preview_transition: TransitionAnimator::new(CursorKind::Normal),
            preview_scroll: ScrollSpinner::default(),
            preview_texture: None,
            start_time: Instant::now(),
            last_frame: Instant::now(),
        }
    }

    fn save(&mut self) {
        match save_config(&self.config_path, &self.config) {
            Ok(()) => {
                self.dirty = false;
                self.status_text = "已自动保存并热重载".to_owned();
            }
            Err(err) => {
                self.status_text = format!("保存失败: {err}");
            }
        }
    }

    fn render_nav_rail(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Fluctus Dashboard")
                    .size(15.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
            );
            ui.add_space(16.0);

            let items = [
                (NavPage::Preview, "光标预览"),
                (NavPage::Appearance, "外观与光标包"),
                (NavPage::Motion, "移动与曲线"),
                (NavPage::Buttons, "按键动画"),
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
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(18))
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
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius::same(18))
                .min_size(egui::vec2(148.0, 34.0));
                if ui.add(reset_btn).clicked() {
                    let preserved_pack = self.config.pack_path.clone();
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

    fn render_preview(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "光标预览与切换动画", tokens);

        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let time_sec = now.duration_since(self.start_time).as_secs_f64();

        self.preview_renderer.set_theme(self.config.theme);
        let tr = self
            .preview_transition
            .update(self.preview_kind, dt, &self.config.transition);
        let scroll_angle = self.preview_scroll.step(dt, &self.config.scroll);

        let transform = FrameTransform {
            scale: 1.0,
            angle_rad: scroll_angle,
            scroll_angle,
            switch_scale: tr.scale_xy,
            morph_from: tr.morph_from,
            morph_t: tr.morph_t,
            opacity: tr.opacity,
            time_sec,
            ..Default::default()
        };
        let _ = self.preview_renderer.render_frame(tr.kind, &transform);
        let (w, h) = self.preview_renderer.frame_size();
        let color_image = egui::ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            self.preview_renderer.frame_pixels(),
        );
        let tex = match &mut self.preview_texture {
            Some(handle) => {
                handle.set(color_image, egui::TextureOptions::LINEAR);
                handle.clone()
            }
            None => {
                let handle = ui
                    .ctx()
                    .load_texture("cursor_preview", color_image, egui::TextureOptions::LINEAR);
                self.preview_texture = Some(handle.clone());
                handle
            }
        };

        if tr.active || !self.preview_scroll.is_settled() || matches!(tr.kind, CursorKind::Wait | CursorKind::Progress) {
            ui.ctx().request_repaint();
        }

        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let resp = ui.add(
                            egui::Image::new((tex.id(), egui::vec2(148.0, 148.0)))
                                .sense(egui::Sense::hover()),
                        );
                        if resp.hovered() {
                            let dy = ui.input(|i| i.raw_scroll_delta.y);
                            if dy.abs() > 0.1 {
                                let delta = (dy / 40.0 * 120.0).round() as i32;
                                self.preview_scroll.impulse(delta, &self.config.scroll);
                                ui.ctx().request_repaint();
                            }
                        }
                    });

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    field_label(ui, "点击切换测试形态", tokens);
                    ui.label(
                        egui::RichText::new("切换播形变动画；悬停预览框滚轮可测旋转")
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for kind in CursorKind::ALL_STANDARD {
                            if chip_button(ui, self.preview_kind == kind, cursor_kind_label(kind), tokens)
                                .clicked()
                                && self.preview_kind != kind
                            {
                                self.preview_kind = kind;
                                ui.ctx().request_repaint();
                            }
                        }
                    });
                });
            });
        });

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "启用光标切换动画",
                "支持 GSAP MorphSVG 式轮廓无缝变形，或压扁再长出箭头",
                &mut self.config.transition.enabled,
                tokens,
            ) {
                self.dirty = true;
            }

            ui.add_space(8.0);
            field_label(ui, "切换动画种类", tokens);
            ui.horizontal_wrapped(|ui| {
                for (style, label) in [
                    (TransitionStyle::PathMorph, "轮廓变形"),
                    (TransitionStyle::SquashMorph, "压扁形变"),
                    (TransitionStyle::ScalePop, "缩放弹跳"),
                    (TransitionStyle::Off, "关闭"),
                ] {
                    if chip_button(ui, self.config.transition.style == style, label, tokens)
                        .clicked()
                        && self.config.transition.style != style
                    {
                        self.config.transition.style = style;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            field_label(ui, "切换响应曲线", tokens);
            ui.horizontal(|ui| {
                self.dirty |= curve_selector(
                    ui,
                    "transition_curve",
                    &mut self.config.transition.curve,
                    tokens,
                );
                curve_preview(ui, self.config.transition.curve, tokens);
            });

            ui.add_space(6.0);
            slider_label(ui, "过渡时长 (ms)", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.transition.duration_ms, 60..=450)
                        .suffix(" ms"),
                )
                .changed()
            {
                self.dirty = true;
            }
        });
    }

    fn render_appearance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "外观与光标包", tokens);

        md3_card(ui, tokens, |ui| {
            field_label(ui, "主题模式", tokens);
            ui.horizontal(|ui| {
                for (variant, label) in [
                    (ThemeVariant::Light, "浅色 Light"),
                    (ThemeVariant::Dark, "深色 Dark"),
                ] {
                    if chip_button(ui, self.config.theme == variant, label, tokens).clicked()
                        && self.config.theme != variant
                    {
                        self.config.theme = variant;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            field_label(ui, "光标包路径 (Filide-Cursor)", tokens);
            let mut path_str = self.config.pack_path.clone().unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut path_str)
                        .desired_width(f32::INFINITY)
                        .text_color(tokens.on_surface)
                        .hint_text(
                            egui::RichText::new("留空使用内置原版矢量")
                                .color(tokens.on_surface_variant),
                        ),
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
        page_heading(ui, "移动与曲线", tokens);

        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "启用移动惯性动画",
                "热点锚定不变，尾部按选定动效和曲线跟随",
                &mut self.config.inertia.enabled,
                tokens,
            ) {
                self.dirty = true;
            }

            ui.add_space(10.0);
            field_label(ui, "移动动画种类", tokens);
            ui.horizontal_wrapped(|ui| {
                for (style, label) in [
                    (MotionStyle::AnchoredDrag, "锚定拖拽"),
                    (MotionStyle::ElasticBend, "弹性弯折"),
                    (MotionStyle::GlideTilt, "轻盈倾侧"),
                    (MotionStyle::FollowHeading, "转向跟随"),
                    (MotionStyle::Off, "关闭"),
                ] {
                    if chip_button(ui, self.config.inertia.style == style, label, tokens).clicked()
                        && self.config.inertia.style != style
                    {
                        self.config.inertia.style = style;
                        self.dirty = true;
                    }
                }
            });

            if self.config.inertia.style == MotionStyle::FollowHeading {
                ui.add_space(8.0);
                if md3_switch_row(
                    ui,
                    "转向跟随不自动回正",
                    "开启后停止移动时保持当前朝向，不再回转到正位",
                    &mut self.config.inertia.heading_hold,
                    tokens,
                ) {
                    self.dirty = true;
                }
            }

            ui.add_space(10.0);
            field_label(ui, "移动响应曲线", tokens);
            ui.horizontal(|ui| {
                self.dirty |= curve_selector(
                    ui,
                    "motion_curve",
                    &mut self.config.inertia.curve,
                    tokens,
                );
                curve_preview(ui, self.config.inertia.curve, tokens);
            });

            ui.add_space(10.0);
            slider_label(ui, "甩动强度 (0× ~ 5×)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "响应速度", tokens);
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "最大拖拽位移", tokens);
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
        page_heading(ui, "按键动画", tokens);

        self.dirty |= button_anim_card(
            ui,
            "left_anim",
            "左键点击",
            "主要点按与拖拽触发",
            &mut self.config.click_feedback.left,
            &mut self.config.click_feedback.left_curve,
            &mut self.config.click_feedback.left_strength,
            tokens,
        );
        ui.add_space(8.0);
        self.dirty |= button_anim_card(
            ui,
            "middle_anim",
            "中键点击",
            "滚轮按下与中键操作",
            &mut self.config.click_feedback.middle,
            &mut self.config.click_feedback.middle_curve,
            &mut self.config.click_feedback.middle_strength,
            tokens,
        );
        ui.add_space(8.0);
        self.dirty |= button_anim_card(
            ui,
            "right_anim",
            "右键点击",
            "菜单呼出与次要操作",
            &mut self.config.click_feedback.right,
            &mut self.config.click_feedback.right_curve,
            &mut self.config.click_feedback.right_strength,
            tokens,
        );
        ui.add_space(8.0);

        md3_card(ui, tokens, |ui| {
            slider_label(ui, "全局回弹势能（降低阻尼）", tokens);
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

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            if md3_switch_row(
                ui,
                "滚轮旋转动画",
                "滚轮上下滚动时让光标围绕热点顺/逆时针旋转并自动回正",
                &mut self.config.scroll.enabled,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("曲线")
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                );
                self.dirty |=
                    curve_selector(ui, "scroll_curve", &mut self.config.scroll.curve, tokens);
                curve_preview(ui, self.config.scroll.curve, tokens);
            });
            slider_label(ui, "每格旋转角度", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.scroll.step_deg, 5.0..=45.0).suffix("°"))
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "最大累计角度", tokens);
            if ui
                .add_enabled(
                    !self.config.scroll.unlimited,
                    egui::Slider::new(&mut self.config.scroll.max_deg, 15.0..=90.0).suffix("°"),
                )
                .changed()
            {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "反转旋转方向",
                "开启后上滚逆时针、下滚顺时针",
                &mut self.config.scroll.invert,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "停止滚动时自动回正",
                "关闭后保持当前旋转角度，不再自动回正",
                &mut self.config.scroll.auto_return,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "无限旋转度数",
                "开启后取消最大角度限制，可连续多圈旋转",
                &mut self.config.scroll.unlimited,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "回正时原路倒转卸圈",
                "开启后多圈旋转会倒转相同圈数归零；关闭则走最短弧直接回正",
                &mut self.config.scroll.unwind_turns,
                tokens,
            ) {
                self.dirty = true;
            }
        });
    }

    fn render_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "寻针与性能", tokens);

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
            ui.add_space(4.0);
            slider_label(ui, "最大放大倍率", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.finder.max_scale, 2.0..=7.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
        });

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            slider_label(ui, "刷新率上限 (FPS)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.max_fps, 30..=240).suffix(" Hz"))
                .changed()
            {
                self.dirty = true;
            }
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
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let tokens = apply_md3_theme(ctx, self.config.theme);

        // Seamless frameless MD3 shell: title bar and nav rail share `surface_container`
        // with no harsh panel separator lines.
        egui::TopBottomPanel::top("md3_titlebar")
            .show_separator_line(false)
            .exact_height(40.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .corner_radius(CornerRadius {
                        nw: 16,
                        ne: 16,
                        sw: 0,
                        se: 0,
                    })
                    .inner_margin(Margin {
                        left: 16,
                        right: 12,
                        top: 6,
                        bottom: 4,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Exact button widths: 28 + 8 (spacing) + 28 + 8 (gap) = 72 px.
                    let drag_width = (ui.available_width() - 72.0).max(60.0);
                    let (drag_rect, drag_resp) = ui.allocate_exact_size(
                        egui::vec2(drag_width, 28.0),
                        egui::Sense::drag(),
                    );
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    ui.painter().text(
                        egui::pos2(drag_rect.left() + 2.0, drag_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Filide Fluctus Cursor",
                        egui::FontId::proportional(13.5),
                        tokens.on_surface,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Zero horizontal button_padding so icon buttons stay exact 28x26 pills
                        // instead of inheriting the global 14px text-button padding.
                        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                        let close_btn = egui::Button::new(
                            egui::RichText::new("×").size(14.5).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), close_btn)
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let min_btn = egui::Button::new(
                            egui::RichText::new("—").size(12.0).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), min_btn)
                            .on_hover_text("最小化")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });

        egui::SidePanel::left("md3_nav_rail")
            .show_separator_line(false)
            .resizable(false)
            .exact_width(176.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 16,
                        se: 0,
                    })
                    .inner_margin(Margin {
                        left: 14,
                        right: 12,
                        top: 8,
                        bottom: 14,
                    }),
            )
            .show(ctx, |ui| {
                self.render_nav_rail(ui, tokens);
            });

        // Content area sits inside the shell with a single rounded top-left corner.
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 0,
                        se: 16,
                    })
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tokens.surface)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius {
                        nw: 18,
                        ne: 0,
                        sw: 0,
                        se: 16,
                    })
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                            NavPage::Preview => self.render_preview(ui, tokens),
                            NavPage::Appearance => self.render_appearance(ui, tokens),
                            NavPage::Motion => self.render_motion(ui, tokens),
                            NavPage::Buttons => self.render_buttons(ui, tokens),
                            NavPage::Performance => self.render_performance(ui, tokens),
                        });
                    });
            });

        // Subtle outer border around the frameless window so edges stay crisp on any wallpaper.
        let screen_rect = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("frameless_border"),
        ))
        .rect_stroke(
            screen_rect,
            CornerRadius::same(16),
            Stroke::new(1.0_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );

        if self.dirty {
            self.save();
        }
    }
}

fn page_heading(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(21.0)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
    ui.add_space(6.0);
}

fn field_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(13.5)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
}

fn slider_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .color(tokens.on_surface_variant),
    );
}

fn chip_button(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    tokens: Md3Tokens,
) -> egui::Response {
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
    let stroke = if selected {
        Stroke::NONE
    } else {
        Stroke::new(1.0_f32, tokens.outline_variant)
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.5).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(16)),
    )
}

fn cursor_kind_label(kind: CursorKind) -> &'static str {
    match kind {
        CursorKind::Normal => "常规",
        CursorKind::Pointer => "链接",
        CursorKind::Text => "文本",
        CursorKind::Progress => "后台",
        CursorKind::Wait => "等待",
        CursorKind::Help => "帮助",
        CursorKind::NotAllowed => "禁止",
        CursorKind::Crosshair => "十字",
        CursorKind::Move => "移动",
        CursorKind::EwResize => "横向调整",
        CursorKind::NsResize => "纵向调整",
        CursorKind::NwseResize => "左上右下",
        CursorKind::NeswResize => "右上左下",
        CursorKind::UnknownCustom => "自定义",
    }
}

fn curve_label(curve: MotionCurve) -> &'static str {
    match curve {
        MotionCurve::Linear => "线性 Linear",
        MotionCurve::EaseOutCubic => "柔缓减速 EaseOut",
        MotionCurve::EaseInOutQuad => "平滑过渡 EaseInOut",
        MotionCurve::SpringSnappy => "清脆弹簧 Spring",
        MotionCurve::SpringBouncy => "Q 弹过冲 Bouncy",
    }
}

fn action_label(action: ButtonAction) -> &'static str {
    match action {
        ButtonAction::Primary => "轴向按压",
        ButtonAction::Squeeze => "中心收缩",
        ButtonAction::Secondary => "侧翼内收",
        ButtonAction::RotateTap => "轻旋点按",
        ButtonAction::None => "无",
    }
}

fn curve_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut MotionCurve,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(curve_label(*current)).color(tokens.on_surface))
        .width(176.0)
        .show_ui(ui, |ui| {
            for curve in MotionCurve::ALL {
                let selected = *current == curve;
                let color = if selected {
                    tokens.primary
                } else {
                    tokens.on_surface
                };
                if ui
                    .selectable_label(selected, egui::RichText::new(curve_label(curve)).color(color))
                    .clicked()
                    && !selected
                {
                    *current = curve;
                    changed = true;
                }
            }
        });
    changed
}

#[allow(clippy::too_many_arguments)]
fn button_anim_card(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    subtitle: &str,
    action: &mut ButtonAction,
    curve: &mut MotionCurve,
    strength: &mut f32,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    md3_card(ui, tokens, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .size(14.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
            );
            ui.label(
                egui::RichText::new(subtitle)
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for item in ButtonAction::ALL {
                if chip_button(ui, *action == item, action_label(item), tokens).clicked()
                    && *action != item
                {
                    *action = item;
                    changed = true;
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("曲线")
                    .size(12.5)
                    .color(tokens.on_surface_variant),
            );
            changed |= curve_selector(ui, id_salt, curve, tokens);
            curve_preview(ui, *curve, tokens);
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("强度")
                    .size(12.5)
                    .color(tokens.on_surface_variant),
            );
            if ui
                .add(egui::Slider::new(strength, 0.0..=2.0).suffix("×"))
                .changed()
            {
                changed = true;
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
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([640.0, 480.0])
            .with_icon(std::sync::Arc::new(icon))
            .with_decorations(false)
            .with_transparent(true)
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
