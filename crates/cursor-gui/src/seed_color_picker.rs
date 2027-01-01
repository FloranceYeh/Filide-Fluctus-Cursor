use eframe::egui;

pub(super) fn show(ui: &mut egui::Ui, seed_color: &mut [u8; 3]) -> bool {
    let color = egui::Color32::from_rgb(seed_color[0], seed_color[1], seed_color[2]);
    let popup_id = ui.make_persistent_id("cursor_seed_color_picker");
    let button_response = ui
        .add(egui::Button::new("").fill(color).min_size(egui::vec2(
            ui.spacing().interact_size.y,
            ui.spacing().interact_size.y,
        )))
        .on_hover_text(crate::i18n::t_cur("widgets.seed_picker.edit_hover"));

    if button_response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
    }

    let mut changed = false;
    if ui.memory(|memory| memory.is_popup_open(popup_id)) {
        let area_response = egui::Area::new(popup_id)
            .kind(egui::UiKind::Picker)
            .order(egui::Order::Foreground)
            .fixed_pos(button_response.rect.max)
            .show(ui.ctx(), |ui| {
                ui.spacing_mut().slider_width = 275.0;
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let mut numeric_color_space = ui.style().visuals.numeric_color_space;
                    ui.horizontal(|ui| {
                        if numeric_color_space.toggle_button_ui(ui).changed() {
                            ui.ctx().all_styles_mut(|style| {
                                style.visuals.numeric_color_space = numeric_color_space;
                            });
                        }

                        if ui
                            .button(crate::i18n::t_cur("widgets.seed_picker.copy"))
                            .on_hover_text(crate::i18n::t_cur("widgets.seed_picker.copy_hover"))
                            .clicked()
                        {
                            let color = egui::Color32::from_rgb(
                                seed_color[0],
                                seed_color[1],
                                seed_color[2],
                            );
                            let values = match numeric_color_space {
                                egui::style::NumericColorSpace::GammaByte => {
                                    let [red, green, blue, _] = color.to_array();
                                    format!("{red}, {green}, {blue}")
                                }
                                egui::style::NumericColorSpace::Linear => {
                                    let [red, green, blue, _] =
                                        egui::ecolor::Hsva::from(color).to_rgba_unmultiplied();
                                    format!("{red:.03}, {green:.03}, {blue:.03}")
                                }
                            };
                            ui.ctx().copy_text(values);
                        }
                    });

                    let mut color =
                        egui::Color32::from_rgb(seed_color[0], seed_color[1], seed_color[2]);
                    ui.horizontal(|ui| match numeric_color_space {
                        egui::style::NumericColorSpace::GammaByte => {
                            let [mut red, mut green, mut blue, _] = color.to_array();
                            changed |= ui
                                .add(egui::DragValue::new(&mut red).speed(0.5).prefix("R "))
                                .changed();
                            changed |= ui
                                .add(egui::DragValue::new(&mut green).speed(0.5).prefix("G "))
                                .changed();
                            changed |= ui
                                .add(egui::DragValue::new(&mut blue).speed(0.5).prefix("B "))
                                .changed();
                            color = egui::Color32::from_rgb(red, green, blue);
                        }
                        egui::style::NumericColorSpace::Linear => {
                            let [mut red, mut green, mut blue, _] =
                                egui::ecolor::Hsva::from(color).to_rgba_unmultiplied();
                            for (channel, prefix) in
                                [(&mut red, "R "), (&mut green, "G "), (&mut blue, "B ")]
                            {
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(channel)
                                            .speed(0.003)
                                            .prefix(prefix)
                                            .range(0.0..=1.0)
                                            .custom_formatter(|value, _| format!("{value:.03}")),
                                    )
                                    .changed();
                            }
                            color = egui::Color32::from(
                                egui::ecolor::Hsva::from_rgba_unmultiplied(red, green, blue, 1.0),
                            );
                        }
                    });

                    egui::color_picker::show_color(
                        ui,
                        color,
                        egui::vec2(ui.spacing().slider_width, ui.spacing().interact_size.y),
                    )
                    .on_hover_text(crate::i18n::t_cur("widgets.seed_picker.selected_hover"));

                    let mut hsva = egui::ecolor::HsvaGamma::from(egui::ecolor::Hsva::from(color));
                    changed |= color_square(ui, &mut hsva);
                    changed |= hue_slider(ui, &mut hsva.h);
                    if changed {
                        let [red, green, blue, _] = egui::Color32::from(hsva).to_array();
                        *seed_color = [red, green, blue];
                    }
                });
            })
            .response;

        if !button_response.clicked()
            && (ui.input(|input| input.key_pressed(egui::Key::Escape))
                || area_response.clicked_elsewhere())
        {
            ui.memory_mut(|memory| memory.close_popup());
        }
    }

    changed
}

fn color_square(ui: &mut egui::Ui, hsva: &mut egui::ecolor::HsvaGamma) -> bool {
    const STEPS: u32 = 36;

    let size = egui::Vec2::splat(ui.spacing().slider_width);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let mut changed = false;

    if let Some(position) = response.interact_pointer_pos() {
        let saturation = ((position.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        let value = ((rect.bottom() - position.y) / rect.height()).clamp(0.0, 1.0);
        changed = saturation != hsva.s || value != hsva.v;
        hsva.s = saturation;
        hsva.v = value;
    }

    if ui.is_rect_visible(rect) {
        let mut mesh = egui::Mesh::default();
        for y in 0..=STEPS {
            let y_fraction = y as f32 / STEPS as f32;
            for x in 0..=STEPS {
                let x_fraction = x as f32 / STEPS as f32;
                let color: egui::Color32 = egui::ecolor::HsvaGamma {
                    h: hsva.h,
                    s: x_fraction,
                    v: 1.0 - y_fraction,
                    a: 1.0,
                }
                .into();
                mesh.colored_vertex(
                    egui::pos2(
                        egui::lerp(rect.left()..=rect.right(), x_fraction),
                        egui::lerp(rect.top()..=rect.bottom(), y_fraction),
                    ),
                    color,
                );
            }
        }
        for y in 0..STEPS {
            for x in 0..STEPS {
                let top_left = y * (STEPS + 1) + x;
                mesh.add_triangle(top_left, top_left + 1, top_left + STEPS + 1);
                mesh.add_triangle(top_left + 1, top_left + STEPS + 2, top_left + STEPS + 1);
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().rect_stroke(
            rect,
            0.0,
            ui.style().interact(&response).bg_stroke,
            egui::StrokeKind::Inside,
        );

        let marker = egui::pos2(
            egui::lerp(rect.left()..=rect.right(), hsva.s),
            egui::lerp(rect.bottom()..=rect.top(), hsva.v),
        );
        ui.painter().circle_stroke(
            marker,
            rect.width() / 12.0,
            egui::Stroke::new(2.0_f32, egui::Color32::BLACK),
        );
        ui.painter().circle_stroke(
            marker,
            rect.width() / 12.0 - 1.0,
            egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
        );
    }

    changed
}

fn hue_slider(ui: &mut egui::Ui, hue: &mut f32) -> bool {
    const STEPS: u32 = 72;

    let size = egui::vec2(ui.spacing().slider_width, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let mut changed = false;

    if let Some(position) = response.interact_pointer_pos() {
        let new_hue = ((position.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        changed = new_hue != *hue;
        *hue = new_hue;
    }

    if ui.is_rect_visible(rect) {
        let mut mesh = egui::Mesh::default();
        for step in 0..=STEPS {
            let fraction = step as f32 / STEPS as f32;
            let color: egui::Color32 = egui::ecolor::HsvaGamma {
                h: fraction,
                s: 1.0,
                v: 1.0,
                a: 1.0,
            }
            .into();
            let x_position = egui::lerp(rect.left()..=rect.right(), fraction);
            mesh.colored_vertex(egui::pos2(x_position, rect.top()), color);
            mesh.colored_vertex(egui::pos2(x_position, rect.bottom()), color);
            if step < STEPS {
                let vertex = step * 2;
                mesh.add_triangle(vertex, vertex + 1, vertex + 2);
                mesh.add_triangle(vertex + 1, vertex + 2, vertex + 3);
            }
        }
        ui.painter().add(egui::Shape::mesh(mesh));
        ui.painter().rect_stroke(
            rect,
            0.0,
            ui.style().interact(&response).bg_stroke,
            egui::StrokeKind::Inside,
        );

        let x = egui::lerp(rect.left()..=rect.right(), *hue);
        ui.painter().line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(3.0_f32, egui::Color32::BLACK),
        );
        ui.painter().line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            egui::Stroke::new(1.0_f32, egui::Color32::WHITE),
        );
    }

    changed
}
