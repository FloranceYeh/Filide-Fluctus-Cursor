use glam::Vec2;

/// Per-frame visual transform computed from spring, inertia, and finder outputs.
#[derive(Debug, Clone, Copy)]
pub struct FrameTransform {
    pub hotspot: Vec2,
    pub drag_offset: Vec2,
    pub scale: f32,
    pub opacity: f32,
}

impl Default for FrameTransform {
    fn default() -> Self {
        Self {
            hotspot: Vec2::ZERO,
            drag_offset: Vec2::ZERO,
            scale: 1.0,
            opacity: 1.0,
        }
    }
}
