use std::f32::consts::{PI, TAU};

use cursor_core::{CursorKind, ThemeVariant, VisualInertia};
use glam::Vec2;
use tiny_skia::{
    Color, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

use crate::{CursorRenderer, FrameTransform, RenderError};

/// Palette matching FIlide Cursor's Light and Dark themes.
#[derive(Debug, Clone, Copy)]
struct Palette {
    fill: Color,
    stroke: Color,
    accent: Color,
    danger: Color,
    glow: Color,
}

impl Palette {
    fn for_theme(theme: ThemeVariant) -> Self {
        match theme {
            ThemeVariant::Light => Self {
                fill: Color::from_rgba8(255, 255, 255, 255),     // #FFFFFF
                stroke: Color::from_rgba8(15, 30, 50, 255),      // #0F1E32
                accent: Color::from_rgba8(5, 150, 105, 255),     // #059669
                danger: Color::from_rgba8(239, 68, 68, 255),     // #EF4444
                glow: Color::from_rgba8(52, 211, 153, 255),      // #34D399
            },
            ThemeVariant::Dark => Self {
                fill: Color::from_rgba8(15, 30, 50, 255),        // #0F1E32
                stroke: Color::from_rgba8(255, 255, 255, 255),   // #FFFFFF
                accent: Color::from_rgba8(52, 211, 153, 255),    // #34D399
                danger: Color::from_rgba8(248, 113, 113, 255),   // #F87171
                glow: Color::from_rgba8(110, 231, 183, 255),     // #6EE7B7
            },
        }
    }
}

/// Built-in zero-dependency procedural renderer for FIlide Cursor geometry.
/// Supports vertex-level anchored inertia drag, distinct Primary/Squeeze/Secondary
/// click deformations, and continuous aurora-green sweeps on `Wait`/`Progress`.
#[derive(Debug)]
pub struct ProceduralCursorRenderer {
    pixmap: Pixmap,
    theme: ThemeVariant,
    base_scale: f32,
}

impl ProceduralCursorRenderer {
    pub fn new(width: u32, height: u32, theme: ThemeVariant) -> Result<Self, RenderError> {
        let pixmap = Pixmap::new(width.max(1), height.max(1))
            .ok_or_else(|| RenderError::Backend("failed to allocate pixmap".to_owned()))?;
        Ok(Self {
            pixmap,
            theme,
            base_scale: 1.0,
        })
    }

    pub fn set_theme(&mut self, theme: ThemeVariant) {
        self.theme = theme;
    }

    pub fn set_base_scale(&mut self, scale: f32) {
        self.base_scale = scale.clamp(0.5, 4.0);
    }

    pub fn frame_size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    /// Premultiplied RGBA pixels matching `frame_size()`.
    pub fn frame_pixels(&self) -> &[u8] {
        self.pixmap.data()
    }

    fn blend_color(a: Color, b: Color, t: f32) -> Color {
        let k = t.clamp(0.0, 1.0);
        Color::from_rgba(
            a.red() + (b.red() - a.red()) * k,
            a.green() + (b.green() - a.green()) * k,
            a.blue() + (b.blue() - a.blue()) * k,
            a.alpha() + (b.alpha() - a.alpha()) * k,
        )
        .unwrap_or(a)
    }

    fn draw_shape(&mut self, path: &Path, fill: Option<Color>, stroke_color: Color, stroke_w: f32, xf: Transform) {
        if let Some(fc) = fill {
            let mut paint = Paint::default();
            paint.set_color(fc);
            paint.anti_alias = true;
            self.pixmap.fill_path(path, &paint, tiny_skia::FillRule::Winding, xf, None);
        }
        let mut paint = Paint::default();
        paint.set_color(stroke_color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_w,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pixmap.stroke_path(path, &paint, &stroke, xf, None);
    }

    fn deform_vertex(pt: Vec2, anchor: Vec2, t: &FrameTransform, lever: f32) -> Vec2 {
        // 1. Anchored anti-collapse inertia drag (hotspot strictly fixed).
        let mut p = VisualInertia::apply_anchored_drag(pt, anchor, t.drag_offset, lever);

        // 2. Button-specific deformations:
        //    - Squeeze: isotropic pinch toward the hotspot.
        //    - Primary: tuck trailing left edge & compress forward along the pointer spine.
        //    - Secondary: tuck right wing inward toward the spine.
        let local = p - anchor;
        let squeeze = 1.0 - t.squeeze_press.clamp(-0.3, 1.0) * 0.16;
        let mut v = local * squeeze;

        if t.primary_press.abs() > 1e-4 {
            let pr = t.primary_press.clamp(-0.35, 1.0);
            // Slightly compress downward/inward on primary press, strongest away from tip.
            let weight = (local.length() / lever.max(1.0)).clamp(0.0, 1.2);
            v.x *= 1.0 - pr * 0.14 * weight;
            v.y *= 1.0 - pr * 0.08 * weight;
        }

        if t.secondary_press.abs() > 1e-4 {
            let sr = t.secondary_press.clamp(-0.35, 1.0);
            if v.x > 0.0 {
                v.x *= 1.0 - sr * 0.22;
            }
            v.y *= 1.0 - sr * 0.04;
        }

        p = anchor + v;
        p
    }

    fn build_rounded_poly(pts: &[Vec2], radius: f32) -> Option<Path> {
        let n = pts.len();
        if n < 3 {
            return None;
        }
        let mut pb = PathBuilder::new();
        for i in 0..n {
            let prev = pts[(i + n - 1) % n];
            let curr = pts[i];
            let next = pts[(i + 1) % n];
            let d1 = prev - curr;
            let d2 = next - curr;
            let l1 = d1.length().max(1e-3);
            let l2 = d2.length().max(1e-3);
            let r = radius.min(l1 * 0.4).min(l2 * 0.4);
            let p_start = curr + d1 / l1 * r;
            let p_end = curr + d2 / l2 * r;
            if i == 0 {
                pb.move_to(p_start.x, p_start.y);
            } else {
                pb.line_to(p_start.x, p_start.y);
            }
            pb.quad_to(curr.x, curr.y, p_end.x, p_end.y);
        }
        pb.close();
        pb.finish()
    }

    fn render_base_arrow(&mut self, palette: Palette, t: &FrameTransform, xf: Transform) {
        let anchor = Vec2::new(9.2, 5.4);
        let raw = [
            Vec2::new(9.2, 5.4),
            Vec2::new(22.2, 13.8),
            Vec2::new(18.8, 22.8),
            Vec2::new(9.2, 21.6),
        ];
        let deformed: Vec<Vec2> = raw
            .iter()
            .map(|&p| Self::deform_vertex(p, anchor, t, 20.0))
            .collect();

        let accent_amt = (t.primary_press.max(t.secondary_press).max(t.squeeze_press)).clamp(0.0, 1.0);
        let stroke_col = Self::blend_color(palette.stroke, palette.accent, accent_amt * 0.65);

        if let Some(path) = Self::build_rounded_poly(&deformed, 2.5) {
            self.draw_shape(&path, Some(palette.fill), stroke_col, 2.25, xf);
        }
    }

    fn render_arc(
        &mut self,
        center: Vec2,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        color: Color,
        width: f32,
        xf: Transform,
    ) {
        let steps = 28usize;
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let a = start_rad + sweep_rad * (i as f32 / steps as f32);
            let p = center + Vec2::new(a.cos(), a.sin()) * radius;
            if i == 0 {
                pb.move_to(p.x, p.y);
            } else {
                pb.line_to(p.x, p.y);
            }
        }
        if let Some(path) = pb.finish() {
            self.draw_shape(&path, None, color, width, xf);
        }
    }

    fn render_line(&mut self, a: Vec2, b: Vec2, color: Color, width: f32, xf: Transform) {
        let mut pb = PathBuilder::new();
        pb.move_to(a.x, a.y);
        pb.line_to(b.x, b.y);
        if let Some(path) = pb.finish() {
            self.draw_shape(&path, None, color, width, xf);
        }
    }

    fn render_circle(
        &mut self,
        center: Vec2,
        radius: f32,
        fill: Option<Color>,
        stroke_color: Color,
        stroke_w: f32,
        xf: Transform,
    ) {
        if let Some(path) = PathBuilder::from_circle(center.x, center.y, radius) {
            self.draw_shape(&path, fill, stroke_color, stroke_w, xf);
        }
    }

    fn render_pointer_hand(&mut self, palette: Palette, t: &FrameTransform, xf: Transform) {
        let anchor = Vec2::new(14.0, 6.0);
        let raw = [
            Vec2::new(14.0, 6.0),
            Vec2::new(16.6, 13.0),
            Vec2::new(22.4, 14.5),
            Vec2::new(22.6, 22.8),
            Vec2::new(15.2, 26.2),
            Vec2::new(8.6, 21.6),
            Vec2::new(10.8, 13.5),
        ];
        let deformed: Vec<Vec2> = raw
            .iter()
            .map(|&p| Self::deform_vertex(p, anchor, t, 22.0))
            .collect();
        let accent_amt = (t.primary_press.max(t.squeeze_press)).clamp(0.0, 1.0);
        let stroke_col = Self::blend_color(palette.stroke, palette.accent, accent_amt * 0.55);
        if let Some(path) = Self::build_rounded_poly(&deformed, 3.0) {
            self.draw_shape(&path, Some(palette.fill), stroke_col, 2.25, xf);
        }
    }

    fn render_double_arrow(&mut self, palette: Palette, angle: f32, xf: Transform) {
        let c = Vec2::new(16.0, 16.0);
        let dir = Vec2::new(angle.cos(), angle.sin());
        let perp = Vec2::new(-dir.y, dir.x);
        let a = c - dir * 8.5;
        let b = c + dir * 8.5;

        // White/theme halo line then crisp inner stroke
        self.render_line(a, b, palette.fill, 4.6, xf);
        self.render_line(a, b, palette.stroke, 2.2, xf);

        for (tip, sign) in [(a, 1.0f32), (b, -1.0f32)] {
            let p1 = tip + dir * sign * 3.8 + perp * 3.6;
            let p2 = tip + dir * sign * 3.8 - perp * 3.6;
            self.render_line(tip, p1, palette.stroke, 2.2, xf);
            self.render_line(tip, p2, palette.stroke, 2.2, xf);
        }
    }
}

impl CursorRenderer for ProceduralCursorRenderer {
    fn render_frame(
        &mut self,
        kind: CursorKind,
        transform: &FrameTransform,
    ) -> Result<(), RenderError> {
        self.pixmap.fill(Color::TRANSPARENT);
        let palette = Palette::for_theme(self.theme);

        let hotspot = match kind {
            CursorKind::Normal
            | CursorKind::Progress
            | CursorKind::Help
            | CursorKind::NotAllowed => Vec2::new(9.2, 5.4),
            CursorKind::Pointer => Vec2::new(14.0, 6.0),
            _ => Vec2::new(16.0, 16.0),
        };

        let cx = self.pixmap.width() as f32 * 0.5;
        let cy = self.pixmap.height() as f32 * 0.5;
        let s = (transform.scale * self.base_scale).max(0.1);
        let xf = Transform::from_translate(-hotspot.x, -hotspot.y)
            .post_scale(s, s)
            .post_translate(cx, cy);

        match kind {
            CursorKind::Normal => {
                self.render_base_arrow(palette, transform, xf);
            }
            CursorKind::Progress => {
                self.render_base_arrow(palette, transform, xf);
                let spin = (transform.time_sec as f32 * 5.0) % TAU;
                self.render_arc(Vec2::new(23.2, 11.2), 4.6, 0.0, TAU, palette.fill, 4.4, xf);
                self.render_arc(Vec2::new(23.2, 11.2), 4.6, spin, PI * 1.15, palette.glow, 2.3, xf);
            }
            CursorKind::Wait => {
                let spin = (transform.time_sec as f32 * 5.5) % TAU;
                let c = Vec2::new(16.0, 16.0);
                self.render_circle(c, 9.0, None, palette.stroke, 2.2, xf);
                self.render_arc(c, 9.0, spin, PI * 1.1, palette.glow, 3.0, xf);
            }
            CursorKind::Pointer => {
                self.render_pointer_hand(palette, transform, xf);
            }
            CursorKind::Text => {
                let c = Vec2::new(16.0, 16.0);
                self.render_line(c + Vec2::new(0.0, -9.0), c + Vec2::new(0.0, 9.0), palette.stroke, 2.25, xf);
                self.render_line(c + Vec2::new(-3.8, -9.0), c + Vec2::new(3.8, -9.0), palette.stroke, 2.25, xf);
                self.render_line(c + Vec2::new(-3.8, 9.0), c + Vec2::new(3.8, 9.0), palette.stroke, 2.25, xf);
            }
            CursorKind::Crosshair => {
                let c = Vec2::new(16.0, 16.0);
                self.render_line(c + Vec2::new(-9.0, 0.0), c + Vec2::new(9.0, 0.0), palette.stroke, 2.2, xf);
                self.render_line(c + Vec2::new(0.0, -9.0), c + Vec2::new(0.0, 9.0), palette.stroke, 2.2, xf);
            }
            CursorKind::NotAllowed => {
                self.render_base_arrow(palette, transform, xf);
                let bc = Vec2::new(23.2, 11.2);
                self.render_circle(bc, 5.0, Some(palette.fill), palette.danger, 2.2, xf);
                self.render_line(bc + Vec2::new(-3.2, -3.2), bc + Vec2::new(3.2, 3.2), palette.danger, 2.1, xf);
            }
            CursorKind::Help => {
                self.render_base_arrow(palette, transform, xf);
                let bc = Vec2::new(23.2, 11.2);
                self.render_circle(bc, 5.0, Some(palette.fill), palette.stroke, 2.0, xf);
                self.render_arc(bc + Vec2::new(0.0, -1.0), 1.9, -PI * 0.85, PI * 1.35, palette.stroke, 1.8, xf);
                self.render_circle(bc + Vec2::new(0.0, 2.7), 0.7, Some(palette.stroke), palette.stroke, 0.6, xf);
            }
            CursorKind::Move => {
                self.render_double_arrow(palette, 0.0, xf);
                self.render_double_arrow(palette, PI * 0.5, xf);
            }
            CursorKind::EwResize => self.render_double_arrow(palette, 0.0, xf),
            CursorKind::NsResize => self.render_double_arrow(palette, PI * 0.5, xf),
            CursorKind::NwseResize => self.render_double_arrow(palette, PI * 0.25, xf),
            CursorKind::NeswResize => self.render_double_arrow(palette, -PI * 0.25, xf),
            CursorKind::UnknownCustom => {}
        }

        Ok(())
    }
}
