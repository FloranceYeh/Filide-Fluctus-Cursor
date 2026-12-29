use super::{Md3Tokens, SettingsApp};
use cursor_core::{ButtonMask, CursorSnapshot};
use cursor_render::CursorRenderer;
use eframe::egui::{self, PointerButton};
use glam::Vec2;
use std::collections::VecDeque;
use std::time::Instant;

const RESPONSE_HISTORY_CAP: usize = 120;

#[derive(Clone, Copy, Debug, Default)]
struct ResponseSample {
    target: f32,
    actual: f32,
}

const CANVAS_SIZE: f32 = 182.0;
const CORNER_RADIUS: f32 = 16.0;
const PIXELS_PER_POINT: f32 = 2.0;
pub(super) const FRAME_SIZE: u32 = (CANVAS_SIZE * PIXELS_PER_POINT) as u32;

fn preview_canvas_layout(ui: &mut egui::Ui) -> egui::Response {
    ui.allocate_response(
        egui::Vec2::splat(CANVAS_SIZE),
        egui::Sense::click_and_drag(),
    )
}

#[derive(Default)]
pub(super) struct PreviewInput {
    offset: Vec2,
    drag_pos: Option<egui::Pos2>,
    captured: ButtonMask,
    consume_scroll_tail: bool,
    history: VecDeque<ResponseSample>,
    last_active: bool,
}

impl PreviewInput {
    fn sample(&mut self, response: &egui::Response, elapsed: f32) -> CursorSnapshot {
        let inner = response.rect.shrink(CORNER_RADIUS);
        response.ctx.input_mut(|input| {
            let inside = response.contains_pointer()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| inner.distance_to_pos(pos) <= CORNER_RADIUS);
            // The parent ScrollArea consumes smooth deltas after its contents run.
            // A wheel notch can keep producing these after the pointer leaves.
            let raw = input.raw_scroll_delta;
            if raw != egui::Vec2::ZERO {
                self.consume_scroll_tail = inside;
            } else if input.smooth_scroll_delta == egui::Vec2::ZERO {
                self.consume_scroll_tail = false;
            }
            if inside || self.consume_scroll_tail {
                input.smooth_scroll_delta = egui::Vec2::ZERO;
            }
            let wheel_delta = if inside {
                input.raw_scroll_delta = egui::Vec2::ZERO;
                (raw.y * 120.0 / 40.0).round() as i32
            } else {
                0
            };

            let pointer = &input.pointer;
            let button = |key, captured: &mut bool| {
                let pressed = inside && pointer.button_pressed(key);
                *captured = input.focused && (*captured || pressed) && pointer.button_down(key);
                // A short click can press and release in the same egui frame.
                *captured || pressed
            };
            let buttons = ButtonMask {
                left: button(PointerButton::Primary, &mut self.captured.left),
                middle: button(PointerButton::Middle, &mut self.captured.middle),
                right: button(PointerButton::Secondary, &mut self.captured.right),
            };
            let previous = self.offset;
            let mut delta = egui::Vec2::ZERO;
            if let (Some(last), Some(pos)) = (self.drag_pos, pointer.interact_pos()) {
                if input.focused
                    && (buttons.left || pointer.button_released(PointerButton::Primary))
                {
                    delta = pos - last;
                }
            }
            self.drag_pos = if self.captured.left {
                pointer.interact_pos()
            } else {
                None
            };
            // The hotspot can reach the full rounded frame, regardless of cursor size or kind.
            let target = previous + Vec2::new(delta.x, delta.y);
            let half = Vec2::new(inner.width(), inner.height()) * 0.5;
            let nearest = target.clamp(-half, half);
            self.offset = nearest + (target - nearest).clamp_length_max(CORNER_RADIUS);
            let movement = self.offset - previous;
            CursorSnapshot {
                position: self.offset * PIXELS_PER_POINT,
                velocity: movement * input.pixels_per_point() / elapsed.max(0.001),
                buttons,
                wheel_delta,
                ..Default::default()
            }
        })
    }
}

impl SettingsApp {
    pub(super) fn preview_canvas(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        let response = preview_canvas_layout(ui);
        let canvas = response.rect;
        let painter = ui.painter_at(canvas);
        painter.rect_filled(canvas, CORNER_RADIUS, tokens.surface_container);
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame).as_secs_f32();
        self.last_frame = now;
        let scale = (4.16 * self.config.cursor_size_scale).clamp(0.5, 8.0);
        self.preview_renderer.set_theme(self.config.theme);
        self.preview_renderer
            .set_supersample_2x(self.config.supersample_2x);
        self.preview_renderer
            .set_seed_color(self.config.cursor_seed_color);
        self.preview_renderer.set_base_scale(scale);
        let (w, h) = self.preview_renderer.frame_size();
        let mut snap = self.preview_input.sample(&response, elapsed);
        snap.kind = self.preview_kind;
        snap.timestamp_sec = now.duration_since(self.start_time).as_secs_f64();
        let mut frame = self.preview_scene.step(
            &snap,
            elapsed,
            &self.config,
            &self.motion_registry,
            &self.preview_renderer,
        );
        frame.transform.hotspot = snap.position;
        if let Err(err) = self
            .preview_renderer
            .render_frame(frame.kind, &frame.transform)
        {
            self.status_text = format!("预览渲染失败：{err}");
            return;
        }
        let mut color_image = egui::ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            self.preview_renderer.frame_pixels(),
        );
        if self.show_hotspot {
            paint_hotspot_marker(&mut color_image, snap.position);
        }
        let tex = match &mut self.preview_texture {
            Some(handle) => {
                handle.set(color_image, egui::TextureOptions::LINEAR);
                handle.clone()
            }
            None => {
                let handle = ui.ctx().load_texture(
                    "cursor_preview",
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.preview_texture = Some(handle.clone());
                handle
            }
        };

        egui::Image::new(&tex)
            .corner_radius(CORNER_RADIUS)
            .paint_at(ui, canvas);
        painter.rect_stroke(
            canvas,
            CORNER_RADIUS,
            egui::Stroke::new(1.0_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );
        let target_norm = (snap.velocity.length() / 1200.0).clamp(0.0, 1.0);
        let t = &frame.transform;
        let press_peak = t
            .primary_press
            .abs()
            .max(t.squeeze_press.abs())
            .max(t.secondary_press.abs())
            .max(t.rotate_tap_press.abs());
        let morph_active = if t.morph_from.is_some() {
            (1.0 - (t.morph_t - 0.5).abs() * 2.0).max(0.0)
        } else {
            0.0
        };
        let actual_disp = (t.drag_offset.length() / 24.0)
            .max((t.scale - 1.0).abs() * 3.0)
            .max((t.switch_scale.x - 1.0).abs() * 3.0)
            .max((t.switch_scale.y - 1.0).abs() * 3.0)
            .max(t.angle_rad.abs() / 0.8)
            .max(press_peak)
            .max(morph_active)
            .clamp(0.0, 1.0);
        let is_active =
            frame.active || snap.buttons.any() || target_norm > 0.01 || actual_disp > 0.01;
        if is_active || self.preview_input.last_active {
            if self.preview_input.history.len() >= RESPONSE_HISTORY_CAP {
                self.preview_input.history.pop_front();
            }
            self.preview_input.history.push_back(ResponseSample {
                target: target_norm,
                actual: actual_disp,
            });
        }
        self.preview_input.last_active = is_active;

        if frame.active || snap.buttons.any() {
            ui.ctx().request_repaint();
        } else if let Some(delay) = self.preview_scene.idle_delay() {
            ui.ctx().request_repaint_after(delay);
        }
    }

    pub(super) fn preview_response_graph(&self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("响应轨迹对比")
                    .size(12.0)
                    .color(tokens.on_surface),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new("● 实际响应")
                        .size(11.0)
                        .color(tokens.primary),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("● 目标输入")
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                );
            });
        });
        ui.add_space(4.0);
        let width = ui.available_width().max(120.0);
        let height = 56.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 10.0, tokens.surface_container);
        painter.rect_stroke(
            rect,
            10.0,
            egui::Stroke::new(1.0_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );

        let pad_x = 8.0;
        let pad_y = 7.0;
        let inner = rect.shrink2(egui::vec2(pad_x, pad_y));
        let grid_color = tokens.outline_variant.linear_multiply(0.5);
        for frac in [0.25_f32, 0.5, 0.75] {
            let y = inner.bottom() - inner.height() * frac;
            painter.line_segment(
                [egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)],
                egui::Stroke::new(1.0_f32, grid_color),
            );
        }

        let history = &self.preview_input.history;
        if history.len() < 2 {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "在上方预览框内拖动、点击或滚轮后显示实时响应曲线",
                egui::FontId::proportional(11.0),
                tokens.on_surface_variant,
            );
            return;
        }

        let n = (history.len() - 1) as f32;
        let to_pos = |idx: usize, val: f32| {
            let x = inner.left() + inner.width() * (idx as f32 / n);
            let y = inner.bottom() - inner.height() * val.clamp(0.0, 1.0);
            egui::pos2(x, y)
        };
        let target_pts: Vec<egui::Pos2> = history
            .iter()
            .enumerate()
            .map(|(i, s)| to_pos(i, s.target))
            .collect();
        let actual_pts: Vec<egui::Pos2> = history
            .iter()
            .enumerate()
            .map(|(i, s)| to_pos(i, s.actual))
            .collect();
        painter.add(egui::Shape::line(
            target_pts,
            egui::Stroke::new(1.5_f32, tokens.on_surface_variant.linear_multiply(0.75)),
        ));
        painter.add(egui::Shape::line(
            actual_pts,
            egui::Stroke::new(2.0_f32, tokens.primary),
        ));
    }
}

// Composite the crosshair into the texture so it shares the cursor's rounded clip.
fn paint_hotspot_marker(image: &mut egui::ColorImage, offset: Vec2) {
    let accent = egui::Color32::from_rgb(239, 68, 68);
    let halo = egui::Color32::from_white_alpha(220);
    let center = Vec2::new(image.width() as f32, image.height() as f32) * 0.5 + offset;
    let extent = Vec2::splat(10.0 * PIXELS_PER_POINT);
    let min = (center - extent).as_uvec2();
    let max = (center + extent).ceil().as_uvec2();
    for y in min.y as usize..image.height().min(max.y as usize) {
        for x in min.x as usize..image.width().min(max.x as usize) {
            let d = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - center).abs() / PIXELS_PER_POINT;
            let arm = d.max_element() <= 9.0;
            let pixel = &mut image[(x, y)];
            if d.length() <= 1.8 || (arm && d.min_element() <= 0.8) {
                *pixel = accent;
            } else if d.length() <= 2.8 || (arm && d.min_element() <= 1.5) {
                *pixel = pixel.blend(halo);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/preview.rs"]
mod tests;
