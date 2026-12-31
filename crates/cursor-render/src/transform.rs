use cursor_core::{
    CursorKind, EmitterSpec, MotionPivot, MotionSample, MotionStyle, OverlayPathSpec, TrailPoint,
    TransitionFrame,
};
use glam::Vec2;

/// Per-frame animated local transform for one active attachment, produced by `SceneAnimator`
/// reusing `PointerAnimator` and `SecondaryRig`.
#[derive(Debug, Clone, PartialEq)]
pub struct AttachmentMotionFrame {
    pub instance_id: String,
    pub sample: MotionSample,
    pub center_sample: MotionSample,
    pub part_samples: Vec<(String, cursor_core::PartSample)>,
    pub rig_offsets: cursor_core::RigOffsets,
    pub clicks: Vec<ClickEffect>,
    pub overlays: Vec<ActiveOverlay>,
    pub emitters: Vec<ActiveEmitter>,
    pub drag_offset: Vec2,
    pub motion_style: MotionStyle,
    pub motion_pivot: cursor_core::MotionPivot,
    pub primary_press: f32,
    pub squeeze_press: f32,
    pub secondary_press: f32,
    pub rotate_tap_press: f32,
    pub angle_rad: f32,
    pub opacity: f32,
    pub active: bool,
}

/// A bounded press burst, positioned relative to this frame's pointer in logical units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClickEffect {
    pub offset: Vec2,
    pub progress: f32,
    pub ripple: f32,
    pub particles: f32,
}

/// Active declarative overlay path draw command for this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveOverlay {
    pub offset: Vec2,
    pub progress: f32,
    pub overlay_progress: f32,
    pub opacity: f32,
    pub sign: f32,
    pub spec: OverlayPathSpec,
}

/// Active declarative particle emitter draw command for this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveEmitter {
    pub offset: Vec2,
    pub progress: f32,
    pub opacity: f32,
    pub sign: f32,
    pub loop_time: Option<f32>,
    pub spec: EmitterSpec,
}

/// Per-frame visual transform computed from spring, inertia, and finder outputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameTransform<'a> {
    /// Screen-relative offsets in logical animation units. Radii use pack units.
    pub trail: &'a [TrailPoint],
    /// Optional trail-only tint. The hotspot keeps its normal palette and inversion.
    pub trail_color: Option<[u8; 3]>,
    pub clicks: &'a [ClickEffect],
    pub overlays: &'a [ActiveOverlay],
    pub emitters: &'a [ActiveEmitter],
    pub part_samples: &'a [(String, cursor_core::PartSample)],
    pub attachment_frames: &'a [AttachmentMotionFrame],
    pub rig_offsets: cursor_core::RigOffsets,
    pub source_offsets: cursor_core::RigOffsets,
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
    /// Pointer travel angle in radians (0 = -Y / up, +pi/2 = +X / right) for `OverlaySpace::Velocity`.
    pub velocity_angle: Option<f32>,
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
    /// Local geometry from all slots that pivot around the visual center.
    pub center_sample: MotionSample,
    /// Pivot for direct renderer callers. Scene composition keeps this at the hotspot.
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
    /// Hotspot geometry plus screen-space and appearance channels shared by both pivots.
    pub motion_sample: MotionSample,
    /// Monotonic time in seconds (drives continuous aurora sweeps on `Wait`/`Progress`).
    pub time_sec: f64,
    /// Optional system signal snapshot driving dynamic `.ffapack` attachments.
    pub signals: Option<cursor_core::SystemSignalSnapshot>,
}

impl FrameTransform<'_> {
    /// Screen-space history must be submitted at the input position it was sampled at.
    pub fn has_screen_effects(&self) -> bool {
        !self.trail.is_empty()
            || !self.clicks.is_empty()
            || !self.overlays.is_empty()
            || !self.emitters.is_empty()
    }

    /// True when rendered pixels are anchored in world/screen coordinates and must
    /// be presented at the sampled pointer position rather than late-latched.
    pub fn needs_sampled_anchor(&self) -> bool {
        !self.trail.is_empty()
            || !self.clicks.is_empty()
            || self
                .overlays
                .iter()
                .any(|o| o.spec.space == cursor_core::OverlaySpace::World)
            || self
                .emitters
                .iter()
                .any(|e| e.spec.space == cursor_core::OverlaySpace::World)
    }

    /// Fold in playback order. Each slot chooses its own pivot.
    pub(crate) fn apply_sample(&mut self, sample: MotionSample, pivot: MotionPivot) {
        if pivot == MotionPivot::VisualCenter {
            let center_part = MotionSample {
                scale_uniform: sample.scale_uniform,
                scale_along: sample.scale_along,
                scale_across: sample.scale_across,
                rotate_deg: sample.rotate_deg,
                rotate_x_deg: sample.rotate_x_deg,
                rotate_y_deg: sample.rotate_y_deg,
                shear: sample.shear,
                translate_along: sample.translate_along,
                translate_across: sample.translate_across,
                bend_tail: sample.bend_tail,
                wave_amplitude: sample.wave_amplitude,
                wave_frequency: sample.wave_frequency,
                twist_deg: sample.twist_deg,
                ..Default::default()
            };
            self.center_sample = self.center_sample.combine(&center_part);
            // Keep global opacity, screen translation, and dot/trail channels strictly once.
            let global_part = MotionSample {
                opacity: sample.opacity,
                stroke_scale: sample.stroke_scale,
                hue_shift_deg: sample.hue_shift_deg,
                ripple_opacity: sample.ripple_opacity,
                particle_opacity: sample.particle_opacity,
                overlay_progress: sample.overlay_progress,
                overlay_opacity: sample.overlay_opacity,
                translate_screen_x: sample.translate_screen_x,
                translate_screen_y: sample.translate_screen_y,
                dot_morph: sample.dot_morph,
                dot_radius: sample.dot_radius,
                trail_opacity: sample.trail_opacity,
                ..Default::default()
            };
            self.motion_sample = self.motion_sample.combine(&global_part);
        } else {
            self.motion_sample = self.motion_sample.combine(&sample);
        }
    }

    pub fn with_transition(mut self, frame: TransitionFrame) -> Self {
        self.switch_scale = frame.scale_xy;
        self.morph_from = frame.morph_from;
        self.morph_t = frame.morph_t;
        self.switch_center = frame.center_offset;
        self.opacity *= frame.opacity;
        let pivot = if self.switch_center.is_some() {
            MotionPivot::VisualCenter
        } else {
            frame.pivot
        };
        self.apply_sample(frame.sample, pivot);
        self
    }
}

impl FrameTransform<'_> {
    /// Combines all active [`cursor_core::PartSample`] deltas matching `part`.
    pub fn part_sample(&self, part: &str) -> cursor_core::PartSample {
        let mut combined = cursor_core::PartSample::default();
        for (name, sample) in self.part_samples {
            if name == part {
                combined.combine(*sample);
            }
        }
        combined
    }
}

impl Default for FrameTransform<'_> {
    fn default() -> Self {
        Self {
            trail: &[],
            trail_color: None,
            clicks: &[],
            overlays: &[],
            emitters: &[],
            part_samples: &[],
            attachment_frames: &[],
            rig_offsets: Default::default(),
            source_offsets: Default::default(),
            hotspot: Vec2::ZERO,
            drag_offset: Vec2::ZERO,
            angle_rad: 0.0,
            heading_angle: 0.0,
            scroll_angle: 0.0,
            velocity_angle: None,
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
            signals: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_transition_applies_opacity_and_screen_translation_once_and_preserves_state() {
        let base = FrameTransform {
            motion_pivot: MotionPivot::Hotspot,
            center_sample: MotionSample {
                rotate_deg: 15.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let frame = TransitionFrame {
            kind: CursorKind::Text,
            scale_xy: Vec2::ONE,
            morph_from: None,
            morph_t: 0.5,
            center_offset: Some(Vec2::new(4.0, 5.0)),
            opacity: 1.0,
            pivot: MotionPivot::VisualCenter,
            sample: MotionSample {
                opacity: 0.3,
                translate_screen_x: 6.0,
                translate_screen_y: -4.0,
                scale_uniform: 0.8,
                rotate_deg: 10.0,
                ..Default::default()
            },
            active: true,
        };
        let combined = base.with_transition(frame);
        assert!((combined.motion_sample.opacity - 0.3).abs() < 1e-5);
        assert!((combined.center_sample.opacity - 1.0).abs() < 1e-5);
        assert!((combined.motion_sample.translate_screen_x - 6.0).abs() < 1e-5);
        assert!((combined.center_sample.translate_screen_x - 0.0).abs() < 1e-5);
        assert!((combined.motion_sample.translate_screen_y + 4.0).abs() < 1e-5);
        assert!((combined.center_sample.translate_screen_y - 0.0).abs() < 1e-5);
        assert!((combined.center_sample.rotate_deg - 25.0).abs() < 1e-5);
        assert!((combined.center_sample.scale_uniform - 0.8).abs() < 1e-5);
        assert_eq!(combined.motion_pivot, MotionPivot::Hotspot);
    }

    #[test]
    fn needs_sampled_anchor_only_for_world_space_trail_or_clicks() {
        use cursor_core::{
            EmitterShape, EmitterSpec, OverlayCap, OverlayLayer, OverlayPathSpec, OverlayShape,
            OverlaySpace,
        };

        let empty = FrameTransform::default();
        assert!(!empty.has_screen_effects());
        assert!(!empty.needs_sampled_anchor());

        let make_overlay = |space| ActiveOverlay {
            offset: Vec2::ZERO,
            progress: 0.5,
            overlay_progress: 0.5,
            opacity: 1.0,
            sign: 1.0,
            spec: OverlayPathSpec {
                shape: OverlayShape::Arc {
                    radius: 12.0,
                    start_deg: 0.0,
                    sweep_deg: 180.0,
                    squash_y: 1.0,
                    tilt_deg: 0.0,
                },
                layer: OverlayLayer::Front,
                space,
                anchor: MotionPivot::Hotspot,
                offset: [0.0, 0.0],
                transform: Default::default(),
                stroke_width: 1.5,
                track_opacity: 0.0,
                cap: OverlayCap::Round,
                trim_start: 0.0,
                trim_end: 1.0,
                wave: None,
                color: Some([255, 255, 255]),
                blend_mode: Default::default(),
                window: None,
                window_outside: Default::default(),
                tracks: std::collections::BTreeMap::new(),
            },
        };
        let make_emitter = |space| ActiveEmitter {
            offset: Vec2::ZERO,
            progress: 0.5,
            opacity: 1.0,
            sign: 1.0,
            loop_time: None,
            spec: EmitterSpec {
                count: 4,
                shape: EmitterShape::Star,
                layer: OverlayLayer::Front,
                space,
                anchor: MotionPivot::Hotspot,
                offset: [0.0, 0.0],
                transform: Default::default(),
                angle_deg: 0.0,
                spread_deg: 90.0,
                speed_min: 10.0,
                speed_max: 20.0,
                size_start: 2.0,
                size_end: 0.5,
                gravity_y: 0.0,
                seed: 1,
                life_stagger: 0.0,
                color: Some([255, 255, 255]),
                blend_mode: Default::default(),
                window: None,
                window_outside: Default::default(),
                tracks: std::collections::BTreeMap::new(),
            },
        };

        for space in [
            OverlaySpace::Cursor,
            OverlaySpace::Local,
            OverlaySpace::Velocity,
        ] {
            let overlays = [make_overlay(space)];
            let emitters = [make_emitter(space)];
            let xf_overlay = FrameTransform {
                overlays: &overlays,
                ..Default::default()
            };
            let xf_emitter = FrameTransform {
                emitters: &emitters,
                ..Default::default()
            };
            assert!(xf_overlay.has_screen_effects());
            assert!(!xf_overlay.needs_sampled_anchor());
            assert!(xf_emitter.has_screen_effects());
            assert!(!xf_emitter.needs_sampled_anchor());
        }

        let world_overlays = [make_overlay(OverlaySpace::World)];
        assert!(FrameTransform {
            overlays: &world_overlays,
            ..Default::default()
        }
        .needs_sampled_anchor());

        let world_emitters = [make_emitter(OverlaySpace::World)];
        assert!(FrameTransform {
            emitters: &world_emitters,
            ..Default::default()
        }
        .needs_sampled_anchor());

        let trail = [TrailPoint {
            offset: Vec2::ZERO,
            radius: 4.0,
            opacity: 1.0,
        }];
        assert!(FrameTransform {
            trail: &trail,
            ..Default::default()
        }
        .needs_sampled_anchor());

        let clicks = [ClickEffect {
            offset: Vec2::ZERO,
            progress: 0.3,
            ripple: 1.0,
            particles: 0.5,
        }];
        assert!(FrameTransform {
            clicks: &clicks,
            ..Default::default()
        }
        .needs_sampled_anchor());
    }
}
