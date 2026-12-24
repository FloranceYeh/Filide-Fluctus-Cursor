use cursor_core::{CursorKind, CursorRig, ThemeVariant, VisualInertia};
use glam::Vec2;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, StrokeDash, Transform,
};

use crate::generated_paths::{PathCmd, lookup_cursor};
use crate::{CursorRenderer, FrameTransform, RenderError};

/// Hybrid exact + dynamic renderer powered by code-generated Bézier control points
/// from `Filide-Cursor/svg/{light,dark}/*.svg`.
///
/// - At rest: 100% exact copy of every official curve, stroke width, color, and opacity.
/// - In motion: every Bézier control point deforms smoothly around `CursorRig`
///   (anchored anti-collapse inertia drag + axial Primary/Squeeze/Secondary feedback).
/// - On `Wait` / `Progress`: drives the original aurora-green `stroke-dasharray` sweep.
#[derive(Debug)]
pub struct RigVectorRenderer {
    pixmap: Pixmap,
    theme: ThemeVariant,
    base_scale: f32,
}

impl RigVectorRenderer {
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

    fn deform_pt(pt: Vec2, rig: CursorRig, t: &FrameTransform, is_radial: bool) -> Vec2 {
        // 1. Anchored anti-collapse inertia drag (hotspot strictly fixed).
        let p = if is_radial {
            pt + t.drag_offset * 0.22
        } else {
            VisualInertia::apply_anchored_drag(pt, rig.hotspot, t.drag_offset, 20.0)
        };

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
        if t.secondary_press.abs() > 1e-4 && !is_radial {
            let sr = t.secondary_press.clamp(-0.35, 1.0);
            if across > 0.0 {
                across *= 1.0 - sr * 0.22;
            }
            along *= 1.0 - sr * 0.05;
        }

        rig.hotspot + rig.axis * along + perp_axis * across
    }
}

impl CursorRenderer for RigVectorRenderer {
    fn render_frame(
        &mut self,
        kind: CursorKind,
        transform: &FrameTransform,
    ) -> Result<(), RenderError> {
        self.pixmap.fill(Color::TRANSPARENT);

        let Some(cursor) = lookup_cursor(self.theme, kind)
            .or_else(|| lookup_cursor(self.theme, CursorKind::Normal))
        else {
            return Ok(());
        };

        let rig = CursorRig::for_kind(kind);
        let is_radial = kind.is_radial();
        let (hx, hy) = cursor.hotspot;
        let cx = self.pixmap.width() as f32 * 0.5;
        let cy = self.pixmap.height() as f32 * 0.5;
        let s = (transform.scale * self.base_scale).max(0.05);
        let xf = Transform::from_translate(-hx, -hy)
            .post_scale(s, s)
            .post_translate(cx, cy);

        for shape in cursor.shapes {
            let mut pb = PathBuilder::new();
            for &cmd in shape.cmds {
                match cmd {
                    PathCmd::MoveTo(x, y) => {
                        let p = Self::deform_pt(Vec2::new(x, y), rig, transform, is_radial);
                        pb.move_to(p.x, p.y);
                    }
                    PathCmd::LineTo(x, y) => {
                        let p = Self::deform_pt(Vec2::new(x, y), rig, transform, is_radial);
                        pb.line_to(p.x, p.y);
                    }
                    PathCmd::QuadTo(qx, qy, x, y) => {
                        let qc = Self::deform_pt(Vec2::new(qx, qy), rig, transform, is_radial);
                        let p = Self::deform_pt(Vec2::new(x, y), rig, transform, is_radial);
                        pb.quad_to(qc.x, qc.y, p.x, p.y);
                    }
                    PathCmd::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                        let c1 = Self::deform_pt(Vec2::new(c1x, c1y), rig, transform, is_radial);
                        let c2 = Self::deform_pt(Vec2::new(c2x, c2y), rig, transform, is_radial);
                        let p = Self::deform_pt(Vec2::new(x, y), rig, transform, is_radial);
                        pb.cubic_to(c1.x, c1.y, c2.x, c2.y, p.x, p.y);
                    }
                    PathCmd::Close => pb.close(),
                }
            }

            let Some(path) = pb.finish() else {
                continue;
            };
            let alpha = (shape.opacity * transform.opacity).clamp(0.0, 1.0);
            let alpha_u8 = (alpha * 255.0).round() as u8;

            if let Some([r, g, b]) = shape.fill {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(r, g, b, alpha_u8));
                paint.anti_alias = true;
                self.pixmap
                    .fill_path(&path, &paint, FillRule::Winding, xf, None);
            }

            if let Some([r, g, b]) = shape.stroke {
                if shape.stroke_width > 0.0 {
                    let mut paint = Paint::default();
                    paint.set_color(Color::from_rgba8(r, g, b, alpha_u8));
                    paint.anti_alias = true;

                    let dash = shape.dash.and_then(|d| {
                        let total = d.on + d.off;
                        let phase = ((transform.time_sec as f32 / d.period_sec.max(0.1)) % 1.0)
                            * total;
                        StrokeDash::new(vec![d.on, d.off], phase)
                    });

                    let stroke = Stroke {
                        width: shape.stroke_width,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        dash,
                        ..Default::default()
                    };
                    self.pixmap.stroke_path(&path, &paint, &stroke, xf, None);
                }
            }
        }

        Ok(())
    }
}
