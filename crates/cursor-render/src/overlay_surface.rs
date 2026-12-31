//! DPI-aware and dynamic tiered overlay surface sizing policies for cursor and effect rendering.

use crate::FrameTransform;
use cursor_core::OverlayShape;

/// Discrete logical square edge tiers used to resize the overlay surface without thrashing.
pub const SURFACE_TIERS_LOGICAL: [u32; 4] = [256, 512, 768, 1024];

/// Policy governing how a logical overlay edge maps to a physical pixel buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlaySurfacePolicy {
    /// Base logical edge length (in logical pixels / points) before DPI scaling.
    pub base_logical_edge: u32,
    /// Hard minimum physical pixel edge.
    pub min_physical_edge: u32,
    /// Hard maximum physical pixel edge (prevents runaway CPU rasterization/memory).
    pub max_physical_edge: u32,
}

impl Default for OverlaySurfacePolicy {
    fn default() -> Self {
        Self {
            base_logical_edge: 384,
            min_physical_edge: 128,
            max_physical_edge: 1024,
        }
    }
}

impl OverlaySurfacePolicy {
    /// Computes an even-aligned physical square edge length for `dpi_scale`.
    ///
    /// Non-finite or sub-1.0 DPI scales are safely treated as `1.0`.
    pub fn physical_edge_for_dpi(self, dpi_scale: f32) -> u32 {
        compute_dpi_overlay_edge(
            self.base_logical_edge,
            dpi_scale,
            self.min_physical_edge,
            self.max_physical_edge,
        )
    }
}

/// Computes an even-aligned physical overlay edge length from a logical base edge and DPI scale.
///
/// Even alignment avoids half-pixel hotspot drift when centering cursor shapes on the overlay.
pub fn compute_dpi_overlay_edge(
    base_logical_edge: u32,
    dpi_scale: f32,
    min_physical_edge: u32,
    max_physical_edge: u32,
) -> u32 {
    let scale = if dpi_scale.is_finite() {
        dpi_scale.clamp(1.0, 4.0)
    } else {
        1.0
    };
    let lo = min_physical_edge.max(2);
    let hi = max_physical_edge.max(lo);
    let raw = (base_logical_edge as f32 * scale).round() as u32;
    let clamped = raw.clamp(lo, hi);
    // Align down to an even pixel count (staying >= lo).
    let even = clamped & !1;
    if even < lo {
        (lo + 1) & !1
    } else {
        even
    }
}

/// Estimates the required logical half-extent (radius from center) to render `transform`
/// without clipping trails, clicks, overlays, or particle emitters.
pub fn estimate_frame_logical_radius(transform: &FrameTransform<'_>, cursor_margin: f32) -> f32 {
    let mut radius = cursor_margin.max(16.0);
    let base_shift = transform.hotspot.length()
        + transform.drag_offset.length()
        + transform
            .motion_sample
            .translate_along
            .hypot(transform.motion_sample.translate_across)
        + transform
            .motion_sample
            .translate_screen_x
            .hypot(transform.motion_sample.translate_screen_y);
    radius += base_shift;

    for tp in transform.trail {
        radius = radius.max(tp.offset.length() + 24.0);
    }
    for click in transform.clicks {
        // Click ripples expand modestly beyond their anchor.
        radius = radius.max(click.offset.length() + 48.0);
    }
    for ov in transform.overlays {
        let shape_extent = match ov.spec.shape {
            OverlayShape::Arc { radius, .. } => radius.abs(),
            OverlayShape::Line { from, to } => from[0].hypot(from[1]).max(to[0].hypot(to[1])),
        };
        let extent = shape_extent
            + ov.spec.stroke_width.abs()
            + ov.spec.offset[0].hypot(ov.spec.offset[1])
            + 16.0;
        radius = radius.max(ov.offset.length() + extent);
    }
    for em in transform.emitters {
        let max_travel = em.spec.speed_max.abs() * 0.65 + em.spec.gravity_y.abs() * 0.22;
        let extent = max_travel + em.spec.size_start.abs().max(em.spec.size_end.abs()) + 16.0;
        radius = radius.max(em.offset.length() + extent);
    }
    radius
}

/// Smooth radial fade factor over the outer `band_ratio` (e.g. `0.12`) of a half-edge
/// so effects that reach the surface cap attenuate gracefully instead of hard-clipping.
pub fn edge_feather_alpha(distance_from_center: f32, half_edge: f32, band_ratio: f32) -> f32 {
    if !distance_from_center.is_finite() || !half_edge.is_finite() || half_edge <= 0.0 {
        return 0.0;
    }
    let ratio = band_ratio.clamp(0.01, 0.5);
    let inner = half_edge * (1.0 - ratio);
    let d = distance_from_center.abs();
    if d <= inner {
        1.0
    } else if d >= half_edge {
        0.0
    } else {
        let t = ((half_edge - d) / (half_edge - inner)).clamp(0.0, 1.0);
        // Cubic smoothstep for a soft, banding-free falloff.
        t * t * (3.0 - 2.0 * t)
    }
}

/// Stateful tiered overlay sizer with immediate escalation and hysteresis cooldown shrink.
#[derive(Debug, Clone)]
pub struct AdaptiveSurfaceSizer {
    tiers_logical: [u32; 4],
    current_tier: usize,
    last_needed_at_tier_sec: f64,
    shrink_cooldown_sec: f64,
}

impl Default for AdaptiveSurfaceSizer {
    fn default() -> Self {
        Self::new(SURFACE_TIERS_LOGICAL, 2.5)
    }
}

impl AdaptiveSurfaceSizer {
    pub fn new(tiers_logical: [u32; 4], shrink_cooldown_sec: f64) -> Self {
        Self {
            tiers_logical,
            current_tier: 0,
            last_needed_at_tier_sec: 0.0,
            shrink_cooldown_sec: shrink_cooldown_sec.max(0.0),
        }
    }

    pub fn current_logical_edge(&self) -> u32 {
        self.tiers_logical[self.current_tier]
    }

    pub fn current_tier_index(&self) -> usize {
        self.current_tier
    }

    /// Updates the chosen logical edge for a frame at `now_sec` given `required_radius`.
    ///
    /// Escalates immediately when needed and waits `shrink_cooldown_sec` before stepping down
    /// so brief bursts never thrash window/surface reallocations.
    pub fn update(&mut self, now_sec: f64, required_radius: f32) -> u32 {
        let needed_edge = (required_radius.max(0.0) * 2.0).ceil() as u32;
        let target_tier = self
            .tiers_logical
            .iter()
            .position(|&edge| edge >= needed_edge)
            .unwrap_or(self.tiers_logical.len() - 1);

        if target_tier >= self.current_tier
            || now_sec < self.last_needed_at_tier_sec
            || now_sec - self.last_needed_at_tier_sec >= self.shrink_cooldown_sec
        {
            self.current_tier = target_tier;
            self.last_needed_at_tier_sec = now_sec;
        }

        self.current_logical_edge()
    }

    /// Convenience helper combining `estimate_frame_logical_radius` and `update`.
    pub fn update_for_frame(
        &mut self,
        now_sec: f64,
        transform: &FrameTransform<'_>,
        cursor_margin: f32,
    ) -> u32 {
        let radius = estimate_frame_logical_radius(transform, cursor_margin);
        self.update(now_sec, radius)
    }
}

#[cfg(test)]
#[path = "tests/overlay_surface.rs"]
mod tests;
