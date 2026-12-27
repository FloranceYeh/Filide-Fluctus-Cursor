use cursor_core::{
    CursorKind, MotionPivot, MotionSample, MotionStyle, TrailPoint, TransitionFrame,
};
use glam::Vec2;

/// Per-frame visual transform computed from spring, inertia, and finder outputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTransform<'a> {
    /// Screen-relative offsets in logical animation units. Radii use pack units.
    pub trail: &'a [TrailPoint],
    /// Hotspot displacement from the frame center, in logical animation units.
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
    /// Visual center relative to the pointer in unscaled viewBox units.
    pub switch_center: Option<Vec2>,
    /// Only switch channels pivot around the visual center.
    pub center_sample: MotionSample,
    /// Pivot selected by the event motion definition for its sample.
    pub motion_pivot: MotionPivot,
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

impl FrameTransform<'_> {
    pub fn with_transition(mut self, frame: TransitionFrame) -> Self {
        self.switch_scale = frame.scale_xy;
        self.morph_from = frame.morph_from;
        self.morph_t = frame.morph_t;
        self.switch_center = frame.center_offset;
        self.opacity *= frame.opacity;
        let mut sample = frame.sample;
        self.motion_pivot = frame.pivot;
        if self.switch_center.is_some() {
            self.center_sample = sample;
            // Keep opacity and dot/trail channels in the normal composite.
            sample = MotionSample {
                opacity: sample.opacity,
                translate_screen_x: sample.translate_screen_x,
                translate_screen_y: sample.translate_screen_y,
                dot_morph: sample.dot_morph,
                dot_radius: sample.dot_radius,
                trail_opacity: sample.trail_opacity,
                ..Default::default()
            };
        }
        self.motion_sample = self.motion_sample.combine(&sample);
        self
    }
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
            switch_center: None,
            center_sample: MotionSample::default(),
            motion_pivot: MotionPivot::Hotspot,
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
