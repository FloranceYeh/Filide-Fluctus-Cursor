use eframe::egui;

use super::*;

#[cfg(not(target_os = "macos"))]
fn detect_resize_direction(
    rect: egui::Rect,
    pos: egui::Pos2,
) -> Option<(egui::ResizeDirection, egui::CursorIcon)> {
    const EDGE: f32 = 6.0;
    const CORNER: f32 = 12.0;
    const NE_CORNER: f32 = 5.0; // Stay disjoint from the top-right Close button pill.

    let near_left = pos.x <= rect.left() + EDGE;
    let near_right = pos.x >= rect.right() - EDGE;
    let near_top = pos.y <= rect.top() + EDGE;
    let near_bottom = pos.y >= rect.bottom() - EDGE;

    let corner_left = pos.x <= rect.left() + CORNER;
    let corner_right = pos.x >= rect.right() - CORNER;
    let corner_top = pos.y <= rect.top() + CORNER;
    let corner_bottom = pos.y >= rect.bottom() - CORNER;

    if (near_top && corner_left) || (near_left && corner_top) {
        Some((
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        ))
    } else if (near_bottom && corner_right) || (near_right && corner_bottom) {
        Some((
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        ))
    } else if (near_bottom && corner_left) || (near_left && corner_bottom) {
        Some((
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        ))
    } else if pos.y <= rect.top() + NE_CORNER && pos.x >= rect.right() - NE_CORNER {
        Some((
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        ))
    } else if near_left {
        Some((
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeHorizontal,
        ))
    } else if near_right {
        Some((
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeHorizontal,
        ))
    } else if near_top {
        Some((
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeVertical,
        ))
    } else if near_bottom {
        Some((
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeVertical,
        ))
    } else {
        None
    }
}

pub(super) fn draw(app: &mut SettingsApp, ctx: &egui::Context, tokens: Md3Tokens) {
    crate::i18n::set_current_lang(app.config.language);
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let corner_radius = if is_maximized {
        0
    } else {
        LayoutTokens::WINDOW_CORNER_RADIUS
    };
    let screen_rect = ctx.screen_rect();
    let native_scale_factor = ctx.native_pixels_per_point();
    if let Some(scale_factor) =
        native_scale_factor.filter(|scale| scale.is_finite() && *scale > 0.0)
    {
        let scale_changed = app.min_window_size_scale_factor.map_or(true, |previous| {
            (previous - scale_factor).abs() > f32::EPSILON
        });
        if scale_changed {
            app.min_window_size_scale_factor = Some(scale_factor);
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(
                cursor_core::Config::MIN_GUI_WINDOW_SIZE[0],
                cursor_core::Config::MIN_GUI_WINDOW_SIZE[1],
            )));
        }
    }

    // Handle frameless 8-direction edge/corner resizing on non-macOS when not maximized.
    // macOS uses native decorations and handles resizing through AppKit.
    #[cfg(not(target_os = "macos"))]
    if !is_maximized {
        let (hover_pos, primary_pressed) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.button_pressed(egui::PointerButton::Primary),
            )
        });
        if let Some(pos) = hover_pos {
            if let Some((dir, icon)) = detect_resize_direction(screen_rect, pos) {
                ctx.set_cursor_icon(icon);
                if primary_pressed {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                }
            }
        }
    }

    // Track user drag-resized window size with debounce so it persists across restarts.
    app.track_window_resize(screen_rect.size(), is_maximized, ctx);

    // Seamless frameless MD3 shell: paint the rounded background once, and keep
    // individual panels transparent so square corners never poke past the window frame.
    ctx.layer_painter(egui::LayerId::background()).rect_filled(
        screen_rect,
        CornerRadius::same(corner_radius),
        tokens.surface_container,
    );

    egui::TopBottomPanel::top("md3_titlebar")
        .show_separator_line(false)
        .exact_height(LayoutTokens::TITLEBAR_HEIGHT)
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin {
                    left: if cfg!(target_os = "macos") { 80 } else { 16 },
                    right: 12,
                    top: 6,
                    bottom: 4,
                }),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // On Windows/Linux reserve room for custom close/maximize/minimize pills (108 px).
                // On macOS native traffic lights occupy the left margin instead.
                let right_reserve = if cfg!(target_os = "macos") {
                    0.0
                } else {
                    108.0
                };
                let drag_width = (ui.available_width() - right_reserve).max(60.0);
                let (drag_rect, drag_resp) = ui.allocate_exact_size(
                    egui::vec2(drag_width, 28.0),
                    egui::Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.painter().text(
                    egui::pos2(drag_rect.left() + 2.0, drag_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "Filide Fluctus Cursor",
                    egui::FontId::proportional(13.5),
                    tokens.on_surface,
                );

                let lang = app.config.language;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Zero horizontal button_padding so icon buttons stay exact 28x26 pills
                    // instead of inheriting the global 14px text-button padding.
                    ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                    if !cfg!(target_os = "macos") {
                        let close_btn = egui::Button::new(
                            egui::RichText::new("×").size(14.5).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), close_btn)
                            .on_hover_text(crate::i18n::t(lang, "common.close"))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let max_resp = ui
                            .add_sized(
                                egui::vec2(28.0, 26.0),
                                egui::Button::new("")
                                    .fill(tokens.surface_container_high)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(13)),
                            )
                            .on_hover_text(if is_maximized {
                                crate::i18n::t(lang, "shell.restore")
                            } else {
                                crate::i18n::t(lang, "shell.maximize")
                            });
                        let max_c = max_resp.rect.center();
                        let icon_stroke = Stroke::new(1.3_f32, tokens.on_surface);
                        if is_maximized {
                            let back = egui::Rect::from_center_size(
                                max_c + egui::vec2(1.5, -1.5),
                                egui::vec2(8.0, 8.0),
                            );
                            let front = egui::Rect::from_center_size(
                                max_c + egui::vec2(-1.5, 1.5),
                                egui::vec2(8.0, 8.0),
                            );
                            ui.painter().rect_stroke(
                                back,
                                CornerRadius::same(1),
                                icon_stroke,
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().rect_filled(
                                front,
                                CornerRadius::same(1),
                                tokens.surface_container_high,
                            );
                            ui.painter().rect_stroke(
                                front,
                                CornerRadius::same(1),
                                icon_stroke,
                                egui::StrokeKind::Inside,
                            );
                        } else {
                            let sq = egui::Rect::from_center_size(max_c, egui::vec2(9.0, 9.0));
                            ui.painter().rect_stroke(
                                sq,
                                CornerRadius::same(1),
                                icon_stroke,
                                egui::StrokeKind::Inside,
                            );
                        }
                        if max_resp.clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                        }

                        let min_btn = egui::Button::new(
                            egui::RichText::new("—").size(12.0).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), min_btn)
                            .on_hover_text(crate::i18n::t(lang, "shell.minimize"))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        ui.add_space(6.0);
                    }
                    let lang_btn = egui::Button::new(
                        egui::RichText::new(lang.short_label())
                            .size(11.5)
                            .color(tokens.on_surface),
                    )
                    .fill(tokens.surface_container_high)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(13));
                    if ui
                        .add_sized(egui::vec2(48.0, 26.0), lang_btn)
                        .on_hover_text(crate::i18n::t(lang, "shell.switch_language_english"))
                        .clicked()
                    {
                        app.config.language = lang.toggle();
                        app.dirty = true;
                        ctx.request_repaint();
                    }
                });
            });
        });

    egui::SidePanel::left("md3_nav_rail")
        .show_separator_line(false)
        .resizable(false)
        .exact_width(LayoutTokens::NAV_RAIL_WIDTH)
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin {
                    left: 14,
                    right: 12,
                    top: 8,
                    bottom: 14,
                }),
        )
        .show(ctx, |ui| {
            app.render_nav_rail(ui, tokens);
        });

    // Content area sits inside the shell with a rounded top-left corner and a
    // bottom-right corner matching the outer window frame.
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(egui::Color32::TRANSPARENT)
                .inner_margin(Margin::same(0)),
        )
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(tokens.surface)
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius {
                    nw: LayoutTokens::CONTENT_NW_RADIUS,
                    ne: 0,
                    sw: 0,
                    se: corner_radius,
                })
                // Keep the scrolling page content away from the bottom edge so the
                // rounded bottom-right corner of the shell stays visible.
                .inner_margin(Margin {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: i8::try_from(corner_radius).unwrap_or(i8::MAX),
                })
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    crate::md3_theme::show_with_accent_scrollbar(
                        ui,
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        tokens.primary,
                        |ui| {
                            egui::Frame::new()
                                .inner_margin(Margin {
                                    left: 22,
                                    right: 18,
                                    top: 22,
                                    bottom: 22,
                                })
                                .show(ui, |ui| {
                                    if !app.is_config_ready() {
                                        let (title, reason, button_label) = match &app
                                            .config_load_state
                                        {
                                            ConfigLoadState::PendingRetry { reason, .. } => (
                                                crate::i18n::t(app.config.language, "shell.waiting_for_configuration_to_load"),
                                                reason.clone(),
                                                crate::i18n::t(app.config.language, "shell.retry"),
                                            ),
                                            ConfigLoadState::LoadFailed { reason, .. } => (
                                                crate::i18n::t(app.config.language, "shell.failed_to_read_config_original_file_protected"),
                                                reason.clone(),
                                                crate::i18n::t(app.config.language, "shell.reload"),
                                            ),
                                            ConfigLoadState::Ready => ("", String::new(), ""),
                                        };
                                        md3_card(ui, tokens, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(title)
                                                        .family(semibold_family())
                                                        .size(13.5)
                                                        .color(tokens.primary),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if chip_button(
                                                            ui,
                                                            false,
                                                            button_label,
                                                            tokens,
                                                        )
                                                        .clicked()
                                                        {
                                                            app.retry_config_load_now();
                                                            ctx.request_repaint();
                                                        }
                                                    },
                                                );
                                            });
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(reason)
                                                        .size(12.0)
                                                        .color(tokens.on_surface_variant),
                                                )
                                                .wrap(),
                                            );
                                        });
                                        ui.add_space(10.0);
                                    }

                                    ui.add_enabled_ui(app.is_config_ready(), |ui| match app.page {
                                        NavPage::Preview => app.render_preview(ui, tokens),
                                        NavPage::Playground => app.render_playground(ui, tokens),
                                        NavPage::Appearance => app.render_appearance(ui, tokens),
                                        NavPage::Attachments => app.render_attachments(ui, tokens),
                                        NavPage::Marketplace => app.render_marketplace(ui, tokens),
                                        NavPage::Motion => app.render_motion(ui, tokens),
                                        NavPage::Buttons => app.render_buttons(ui, tokens),
                                        NavPage::Fingerprints => {
                                            #[cfg(windows)]
                                            app.render_fingerprints(ui, tokens);
                                            #[cfg(target_os = "macos")]
                                            app.render_macos_mappings(ui, tokens);
                                            #[cfg(not(windows))]
                                            #[cfg(not(target_os = "macos"))]
                                            ui.label(crate::i18n::t(app.config.language, "shell.system_cursor_fingerprint_mapping_is_not_impleme"));
                                        }
                                        NavPage::Performance => app.render_performance(ui, tokens),
                                    });
                                });
                        },
                    );
                });
        });

    app.render_import_confirm_modal(ctx, tokens);
    app.render_hide_tray_alert_modal(ctx, tokens);

    if app.is_config_ready() {
        app.detect_static_cursor_appearance_change();
    }

    if app.is_config_ready()
        && app.static_sync_prompt_visible
        && app.services.capabilities().static_cursor_install
    {
        egui::Area::new(egui::Id::new("static_sync_toast"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.0_f32, tokens.primary))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_max_width(290.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                app.config.language,
                                "shell.sync_static_prompt_title",
                            ))
                            .family(semibold_family())
                            .size(13.0)
                            .color(tokens.on_surface),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::t(
                                app.config.language,
                                "shell.sync_static_prompt_desc",
                            ))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(crate::i18n::t(
                                            app.config.language,
                                            "shell.sync_now",
                                        ))
                                        .size(12.0)
                                        .color(tokens.on_primary),
                                    )
                                    .fill(tokens.primary)
                                    .corner_radius(CornerRadius::same(14)),
                                )
                                .clicked()
                            {
                                app.config.static_sync_revision =
                                    app.config.static_sync_revision.wrapping_add(1);
                                app.last_synced_static = Some(app.current_static_key());
                                app.static_sync_prompt_visible = false;
                                app.dirty = true;
                                app.save();
                                app.set_status(crate::i18n::t(
                                    app.config.language,
                                    "appearance.static_synced_status",
                                ));
                            }
                            if chip_button(
                                ui,
                                false,
                                crate::i18n::t(app.config.language, "shell.not_now"),
                                tokens,
                            )
                            .clicked()
                            {
                                app.static_sync_prompt_visible = false;
                            }
                        });
                    });
            });
    }

    // Subtle outer border on the frameless window.
    let fg_painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("frameless_border"),
    ));
    fg_painter.rect_stroke(
        screen_rect,
        CornerRadius::same(corner_radius),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );
}
