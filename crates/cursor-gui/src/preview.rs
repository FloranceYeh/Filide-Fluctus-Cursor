use super::{Md3Tokens, SettingsApp};
use cursor_core::{ButtonMask, CursorSnapshot};
use cursor_render::CursorRenderer;
use eframe::egui::{self, PointerButton};
use glam::Vec2;
use std::time::Instant;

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
        if self.attachment_packs_dirty {
            let packs =
                cursor_core::load_raw_attachment_packs(&self.config.enabled_attachment_packs);
            self.preview_renderer.set_attachment_packs(packs);
            self.attachment_packs_dirty = false;
        }
        self.preview_renderer.set_base_scale(scale);
        let (w, h) = self.preview_renderer.frame_size();
        let mut snap = self.preview_input.sample(&response, elapsed);
        snap.kind = self.preview_kind;
        snap.timestamp_sec = now.duration_since(self.start_time).as_secs_f64();
        self.preview_renderer
            .sync_active_attachments(&self.config, snap.kind, None);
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
            self.status_text = crate::i18n::t_fmt(
                self.config.language,
                "widgets.preview.render_failed",
                &[("err", &err.to_string())],
            );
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
        if frame.active || snap.buttons.any() {
            ui.ctx().request_repaint();
        } else if let Some(delay) = self.preview_scene.idle_delay() {
            ui.ctx().request_repaint_after(delay);
        }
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
