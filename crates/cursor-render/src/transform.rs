use cursor_core::{CursorKind, MotionSample, MotionStyle, TrailPoint};
use glam::Vec2;

/// Per-frame visual transform computed from spring, inertia, and finder outputs.
#[derive(Debug, Clone, Copy)]
pub struct FrameTransform<'a> {
    pub trail: &'a [TrailPoint],
    pub hotspot: Vec2,
    pub drag_offset: Vec2,
    /// Authoritative unified cursor rotation angle in radians around `hotspot`.
    /// Shared by `FollowHeading`, scroll-wheel rotation, and `PathMorph` so animation axes
    /// follow the cursor and switching never leaves an unrotated ghost.
    pub angle_rad: f32,
    /// Legacy/additive heading component (kept synced for compatibility).
    pub heading_angle: f32,
    /// Legacy/additive scroll component (kept synced for compatibility).
    pub scroll_angle: f32,
    pub motion_style: MotionStyle,
    pub scale: f32,
    /// Anisotropic squash/stretch applied during cursor-kind transitions.
    pub switch_scale: Vec2,
    /// Optional source cursor for GSAP MorphSVG-style path morphing.
    pub morph_from: Option<CursorKind>,
    /// Morph progress in [0..1] (may briefly overshoot on spring curves).
    pub morph_t: f32,
    /// Morph around visual centers first, then glide to the destination hotspot.
    pub morph_by_center: bool,
    /// Normalized active switch transition progress in `0.0..=1.0` (`1.0` when settled).
    pub switch_progress: f32,
    pub opacity: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Primary`.
    pub primary_press: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Squeeze`.
    pub squeeze_press: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::Secondary`.
    pub secondary_press: f32,
    /// Normalized [0..1+] press amount for `ButtonAction::RotateTap`.
    pub rotate_tap_press: f32,
    /// Composed declarative motion-pack channel deltas evaluated for the current frame.
    pub motion_sample: MotionSample,
    /// Monotonic time in seconds (drives continuous aurora sweeps on `Wait`/`Progress`).
    pub time_sec: f64,
}

impl Default for FrameTransform<'_> {
    fn default() -> Self {
        Self {
            trail: &[],
            hotspot: Vec2::ZERO,
            drag_offset: Vec2::ZERO,
            angle_rad: 0.0,
            heading_angle: 0.0,
            scroll_angle: 0.0,
            motion_style: MotionStyle::AnchoredDrag,
            scale: 1.0,
            switch_scale: Vec2::ONE,
            morph_from: None,
            morph_t: 1.0,
            morph_by_center: false,
            switch_progress: 1.0,
            opacity: 1.0,
            primary_press: 0.0,
            squeeze_press: 0.0,
            secondary_press: 0.0,
            rotate_tap_press: 0.0,
            motion_sample: MotionSample::default(),
            time_sec: 0.0,
        }
    }
}
