use glam::Vec2;

/// Per-frame visual transform computed from spring, inertia, and finder outputs.
#[derive(Debug, Clone, Copy)]
pub struct FrameTransform {
    pub hotspot: Vec2,
    pub drag_offset: Vec2,
    pub scale: f32,
    pub opacity: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Primary`.
    pub primary_press: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Squeeze`.
    pub squeeze_press: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Secondary`.
    pub secondary_press: f32,
    /// Monotonic time in seconds (drives continuous aurora sweeps on `Wait`/`Progress`).
    pub time_sec: f64,
}

impl Default for FrameTransform {
    fn default() -> Self {
        Self {
            hotspot: Vec2::ZERO,
            drag_offset: Vec2::ZERO,
            scale: 1.0,
            opacity: 1.0,
            primary_press: 0.0,
            squeeze_press: 0.0,
            secondary_press: 0.0,
            time_sec: 0.0,
        }
    }
}
