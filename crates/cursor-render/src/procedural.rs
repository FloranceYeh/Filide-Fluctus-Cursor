use std::f32::consts::{PI, TAU};

use cursor_core::{CursorKind, CursorRig, ThemeVariant, VisualInertia};
use glam::Vec2;
use tiny_skia::{Color, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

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
                fill: Color::from_rgba8(255, 255, 255, 255),   // #FFFFFF
                stroke: Color::from_rgba8(15, 30, 50, 255),    // #0F1E32
                accent: Color::from_rgba8(5, 150, 105, 255),   // #059669
                danger: Color::from_rgba8(239, 68, 68, 255),   // #EF4444
                glow: Color::from_rgba8(52, 211, 153, 255),    // #34D399
            },
            ThemeVariant::Dark => Self {
                fill: Color::from_rgba8(15, 30, 50, 255),      // #0F1E32
                stroke: Color::from_rgba8(255, 255, 255, 255), // #FFFFFF
                accent: Color::from_rgba8(52, 211, 153, 255),  // #34D399
                danger: Color::from_rgba8(248, 113, 113, 255), // #F87171
                glow: Color::from_rgba8(110, 231, 183, 255),   // #6EE7B7
            },
        }
    }
}

/// Built-in zero-dependency procedural renderer using the exact Bézier control points
/// from `FIlide Cursor`'s `svg/{light,dark}/*.svg` assets.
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

    fn draw_shape(
        &mut self,
        path: &Path,
        fill: Option<Color>,
        stroke_color: Color,
        stroke_w: f32,
        xf: Transform,
    ) {
        if let Some(fc) = fill {
            let mut paint = Paint::default();
            paint.set_color(fc);
            paint.anti_alias = true;
            self.pixmap
                .fill_path(path, &paint, tiny_skia::FillRule::Winding, xf, None);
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

    /// Deforms a Bézier control point relative to the cursor's `CursorRig` (hotspot, center, axis).
    fn deform_pt(pt: Vec2, rig: CursorRig, t: &FrameTransform, lever: f32) -> Vec2 {
        // 1. Anchored anti-collapse inertia drag (hotspot strictly fixed).
        let p = VisualInertia::apply_anchored_drag(pt, rig.hotspot, t.drag_offset, lever);

        // 2. Rig-local coordinates decomposed along/across `rig.axis`.
        let local = p - rig.hotspot;
        let perp_axis = Vec2::new(-rig.axis.y, rig.axis.x);
        let mut along = local.dot(rig.axis);
        let mut across = local.dot(perp_axis);

        // Squeeze: isotropic pinch toward hotspot.
        let sq = 1.0 - t.squeeze_press.clamp(-0.3, 1.0) * 0.16;
        along *= sq;
        across *= sq;

        // Primary: axial squash along spine with slight perpendicular compensation.
        if t.primary_press.abs() > 1e-4 {
            let pr = t.primary_press.clamp(-0.35, 1.0);
            along *= 1.0 - pr * 0.14;
            across *= 1.0 + pr * 0.04;
        }

        // Secondary: subtle wing tuck on the positive perpendicular side.
        if t.secondary_press.abs() > 1e-4 {
            let sr = t.secondary_press.clamp(-0.35, 1.0);
            if across > 0.0 {
                across *= 1.0 - sr * 0.22;
            }
            along *= 1.0 - sr * 0.05;
        }

        rig.hotspot + rig.axis * along + perp_axis * across
    }

    /// Exact quadratic Bézier silhouette from `Filide-Cursor/svg/light/normal.svg`:
    /// `M9.57 9.62 Q9.57 7.02 11.75 8.43 L20.90 14.34 Q23.09 15.75 22.17 18.18
    ///  L20.47 22.68 Q19.55 25.11 16.97 24.79 L12.15 24.19 Q9.57 23.86 9.57 21.26 Z`
    fn render_base_arrow(&mut self, palette: Palette, rig: CursorRig, t: &FrameTransform, xf: Transform) {
        let d = |x: f32, y: f32| Self::deform_pt(Vec2::new(x, y), rig, t, 20.0);
        let mut pb = PathBuilder::new();
        let p0 = d(9.57, 9.62);
        pb.move_to(p0.x, p0.y);
        let q1c = d(9.57, 7.02);
        let q1e = d(11.75, 8.43);
        pb.quad_to(q1c.x, q1c.y, q1e.x, q1e.y);
        let l1 = d(20.90, 14.34);
        pb.line_to(l1.x, l1.y);
        let q2c = d(23.09, 15.75);
        let q2e = d(22.17, 18.18);
        pb.quad_to(q2c.x, q2c.y, q2e.x, q2e.y);
        let l2 = d(20.47, 22.68);
        pb.line_to(l2.x, l2.y);
        let q3c = d(19.55, 25.11);
        let q3e = d(16.97, 24.79);
        pb.quad_to(q3c.x, q3c.y, q3e.x, q3e.y);
        let l3 = d(12.15, 24.19);
        pb.line_to(l3.x, l3.y);
        let q4c = d(9.57, 23.86);
        let q4e = d(9.57, 21.26);
        pb.quad_to(q4c.x, q4c.y, q4e.x, q4e.y);
        pb.close();

        let accent_amt = t.primary_press.max(t.secondary_press).max(t.squeeze_press).clamp(0.0, 1.0);
        let stroke_col = Self::blend_color(palette.stroke, palette.accent, accent_amt * 0.65);
        if let Some(path) = pb.finish() {
            self.draw_shape(&path, Some(palette.fill), stroke_col, 2.35, xf);
        }
    }

    /// Exact cubic Bézier silhouette from `Filide-Cursor/svg/light/pointer.svg`:
    /// `M11.6 15.4 L11.6 8.2 C11.6 5.2 16.4 5.2 16.4 8.2 L16.4 13.0
    ///  C19.8 13.0 23.6 14.2 23.6 18.2 C23.6 23.4 20.2 26.2 15.8 26.2
    ///  C12.4 26.2 10.0 24.6 8.4 21.8 L6.8 19.0 C5.2 16.4 7.6 13.6 10.2 15.2 Z`
    fn render_pointer_hand(&mut self, palette: Palette, rig: CursorRig, t: &FrameTransform, xf: Transform) {
        let d = |x: f32, y: f32| Self::deform_pt(Vec2::new(x, y), rig, t, 22.0);
        let mut pb = PathBuilder::new();
        let p0 = d(11.6, 15.4);
        pb.move_to(p0.x, p0.y);
        let l1 = d(11.6, 8.2);
        pb.line_to(l1.x, l1.y);
        let c1a = d(11.6, 5.2);
        let c1b = d(16.4, 5.2);
        let c1e = d(16.4, 8.2);
        pb.cubic_to(c1a.x, c1a.y, c1b.x, c1b.y, c1e.x, c1e.y);
        let l2 = d(16.4, 13.0);
        pb.line_to(l2.x, l2.y);
        let c2a = d(19.8, 13.0);
        let c2b = d(23.6, 14.2);
        let c2e = d(23.6, 18.2);
        pb.cubic_to(c2a.x, c2a.y, c2b.x, c2b.y, c2e.x, c2e.y);
        let c3a = d(23.6, 23.4);
        let c3b = d(20.2, 26.2);
        let c3e = d(15.8, 26.2);
        pb.cubic_to(c3a.x, c3a.y, c3b.x, c3b.y, c3e.x, c3e.y);
        let c4a = d(12.4, 26.2);
        let c4b = d(10.0, 24.6);
        let c4e = d(8.4, 21.8);
        pb.cubic_to(c4a.x, c4a.y, c4b.x, c4b.y, c4e.x, c4e.y);
        let l3 = d(6.8, 19.0);
        pb.line_to(l3.x, l3.y);
        let c5a = d(5.2, 16.4);
        let c5b = d(7.6, 13.6);
        let c5e = d(10.2, 15.2);
        pb.cubic_to(c5a.x, c5a.y, c5b.x, c5b.y, c5e.x, c5e.y);
        pb.close();

        let accent_amt = t.primary_press.max(t.squeeze_press).clamp(0.0, 1.0);
        let stroke_col = Self::blend_color(palette.stroke, palette.accent, accent_amt * 0.55);
        if let Some(path) = pb.finish() {
            self.draw_shape(&path, Some(palette.fill), stroke_col, 2.35, xf);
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

    fn render_double_arrow(&mut self, palette: Palette, angle: f32, xf: Transform) {
        let c = Vec2::new(16.0, 16.0);
        let dir = Vec2::new(angle.cos(), angle.sin());
        let perp = Vec2::new(-dir.y, dir.x);
        let a = c - dir * 8.5;
        let b = c + dir * 8.5;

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
        let rig = CursorRig::for_kind(kind);

        let cx = self.pixmap.width() as f32 * 0.5;
        let cy = self.pixmap.height() as f32 * 0.5;
        let s = (transform.scale * self.base_scale).max(0.1);
        let xf = Transform::from_translate(-rig.hotspot.x, -rig.hotspot.y)
            .post_scale(s, s)
            .post_translate(cx, cy);

        match kind {
            CursorKind::Normal => {
                self.render_base_arrow(palette, rig, transform, xf);
            }
            CursorKind::Progress => {
                self.render_base_arrow(palette, rig, transform, xf);
                let spin = (transform.time_sec as f32 * 5.0) % TAU;
                self.render_arc(Vec2::new(23.2, 11.2), 4.6, 0.0, TAU, palette.fill, 4.4, xf);
                self.render_arc(
                    Vec2::new(23.2, 11.2),
                    4.6,
                    spin,
                    PI * 1.15,
                    palette.glow,
                    2.3,
                    xf,
                );
            }
            CursorKind::Wait => {
                let spin = (transform.time_sec as f32 * 5.5) % TAU;
                let c = Vec2::new(16.0, 16.0);
                self.render_circle(c, 9.0, None, palette.stroke, 2.2, xf);
                self.render_arc(c, 9.0, spin, PI * 1.1, palette.glow, 3.0, xf);
            }
            CursorKind::Pointer => {
                self.render_pointer_hand(palette, rig, transform, xf);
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
                self.render_base_arrow(palette, rig, transform, xf);
                let bc = Vec2::new(23.2, 11.2);
                self.render_circle(bc, 5.0, Some(palette.fill), palette.danger, 2.2, xf);
                self.render_line(
                    bc + Vec2::new(-3.2, -3.2),
                    bc + Vec2::new(3.2, 3.2),
                    palette.danger,
                    2.1,
                    xf,
                );
            }
            CursorKind::Help => {
                self.render_base_arrow(palette, rig, transform, xf);
                let bc = Vec2::new(23.2, 11.2);
                self.render_circle(bc, 5.0, Some(palette.fill), palette.stroke, 2.0, xf);
                self.render_arc(
                    bc + Vec2::new(0.0, -1.0),
                    1.9,
                    -PI * 0.85,
                    PI * 1.35,
                    palette.stroke,
                    1.8,
                    xf,
                );
                self.render_circle(
                    bc + Vec2::new(0.0, 2.7),
                    0.7,
                    Some(palette.stroke),
                    palette.stroke,
                    0.6,
                    xf,
                );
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
