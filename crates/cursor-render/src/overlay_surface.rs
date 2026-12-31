//! DPI-aware overlay surface sizing policies for cursor and effect rendering.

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

#[cfg(test)]
#[path = "tests/overlay_surface.rs"]
mod tests;
