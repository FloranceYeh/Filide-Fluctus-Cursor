use glam::Vec2;

use crate::{CursorKind, MotionCurve, TransitionConfig, TransitionStyle};

/// Output of a cursor-switch morph evaluated for the current frame.
#[derive(Debug, Clone, Copy)]
pub struct TransitionFrame {
    pub kind: CursorKind,
    /// When `Some`, render a true contour morph from `morph_from` into `kind` at `morph_t in [0, 1]`.
    pub morph_from: Option<CursorKind>,
    pub morph_t: f32,
    pub scale_xy: Vec2,
    pub opacity: f32,
    pub active: bool,
}

/// Drives directional squash-and-grow transitions when `CursorKind` changes.
///
/// Tracks the live `(kind, scale_xy, opacity)` state so rapid re-triggers, reversals,
/// or disabling transitions mid-flight always blend seamlessly with zero hard snaps.
#[derive(Debug, Clone)]
pub struct TransitionAnimator {
    from_kind: CursorKind,
    to_kind: CursorKind,
    start_scale_xy: Vec2,
    start_opacity: f32,
    current_kind: CursorKind,
    current_scale_xy: Vec2,
    current_opacity: f32,
    elapsed_sec: f32,
    active: bool,
}

impl Default for TransitionAnimator {
    fn default() -> Self {
        Self::new(CursorKind::Normal)
    }
}

impl TransitionAnimator {
    pub fn new(initial: CursorKind) -> Self {
        Self {
            from_kind: initial,
            to_kind: initial,
            start_scale_xy: Vec2::ONE,
            start_opacity: 1.0,
            current_kind: initial,
            current_scale_xy: Vec2::ONE,
            current_opacity: 1.0,
            elapsed_sec: 0.0,
            active: false,
        }
    }

    /// Normalized transition progress in `0.0..=1.0` (`1.0` when settled).
    pub fn progress(&self, cfg: &TransitionConfig) -> f32 {
        if !self.active {
            return 1.0;
        }
        let duration = (cfg.duration_ms.max(40) as f32) / 1000.0;
        (self.elapsed_sec / duration).clamp(0.0, 1.0)
    }

    /// Triggers a seamless transition whenever `target` differs from the active target.
    pub fn update(
        &mut self,
        target: CursorKind,
        dt: f32,
        cfg: &TransitionConfig,
    ) -> TransitionFrame {
        let dt_c = dt.clamp(0.0, 0.05);

        // If disabled mid-flight, relax smoothly back to rest instead of hard-snapping.
        if !cfg.enabled || cfg.style == TransitionStyle::Off {
            self.to_kind = target;
            self.from_kind = target;
            self.current_kind = target;
            let k = 1.0 - (-18.0 * dt_c).exp();
            self.current_scale_xy = self.current_scale_xy.lerp(Vec2::ONE, k);
            self.current_opacity = self.current_opacity + (1.0 - self.current_opacity) * k;
            let settled = (self.current_scale_xy - Vec2::ONE).length_squared() < 1e-4
                && (1.0 - self.current_opacity).abs() < 0.01;
            if settled {
                self.current_scale_xy = Vec2::ONE;
                self.current_opacity = 1.0;
                self.active = false;
            } else {
                self.active = true;
            }
            return TransitionFrame {
                kind: target,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: self.current_scale_xy,
                opacity: self.current_opacity,
                active: self.active,
            };
        }

        // Capture live state on interruption so there is never a visual pop/jump.
        if target != self.to_kind {
            self.from_kind = self.current_kind;
            self.start_scale_xy = self.current_scale_xy;
            self.start_opacity = self.current_opacity;
            self.to_kind = target;
            self.elapsed_sec = 0.0;
            self.active = true;
        }

        if !self.active {
            return TransitionFrame {
                kind: self.to_kind,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            };
        }

        let dur = (cfg.duration_ms.clamp(60, 500) as f32) / 1000.0;
        self.elapsed_sec += dt_c;
        let t = (self.elapsed_sec / dur).clamp(0.0, 1.0);

        if t >= 1.0 {
            self.active = false;
            self.from_kind = self.to_kind;
            self.current_kind = self.to_kind;
            self.current_scale_xy = Vec2::ONE;
            self.current_opacity = 1.0;
            self.start_scale_xy = Vec2::ONE;
            self.start_opacity = 1.0;
            return TransitionFrame {
                kind: self.to_kind,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            };
        }

        let frame = if self.from_kind == self.to_kind {
            // Reversed back to the already-visible cursor: smoothly recover to rest.
            let k = cfg.curve.easing().sample(t).clamp(0.0, 1.2);
            TransitionFrame {
                kind: self.to_kind,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: self
                    .start_scale_xy
                    .lerp(Vec2::ONE, k)
                    .clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: (self.start_opacity + (1.0 - self.start_opacity) * t).clamp(0.25, 1.0),
                active: true,
            }
        } else {
            match cfg.style {
                TransitionStyle::Off => unreachable!("handled above"),
                TransitionStyle::PathMorph => TransitionFrame {
                    kind: self.to_kind,
                    morph_from: Some(self.from_kind),
                    morph_t: cfg.curve.easing().sample(t).clamp(0.0, 1.18),
                    scale_xy: Vec2::ONE,
                    opacity: 1.0,
                    active: true,
                },
                TransitionStyle::ScalePop => Self::eval_scale_pop(
                    self.from_kind,
                    self.to_kind,
                    self.start_scale_xy,
                    self.start_opacity,
                    t,
                    cfg.curve,
                ),
                TransitionStyle::AxialSquash => Self::eval_axis_squash(
                    self.from_kind,
                    self.to_kind,
                    self.start_scale_xy,
                    self.start_opacity,
                    t,
                    cfg.curve,
                    true,
                ),
                TransitionStyle::PerpSquash => Self::eval_axis_squash(
                    self.from_kind,
                    self.to_kind,
                    self.start_scale_xy,
                    self.start_opacity,
                    t,
                    cfg.curve,
                    false,
                ),
            }
        };

        self.current_kind = frame.kind;
        self.current_scale_xy = frame.scale_xy;
        self.current_opacity = frame.opacity;
        frame
    }

    fn eval_scale_pop(
        from: CursorKind,
        to: CursorKind,
        start_scale: Vec2,
        start_opacity: f32,
        t: f32,
        curve: MotionCurve,
    ) -> TransitionFrame {
        let split = 0.42;
        if t < split {
            let u = t / split;
            let k = curve.easing().sample(u).clamp(0.0, 1.2);
            let scale_xy = start_scale.lerp(Vec2::splat(0.35), k);
            let opacity = start_opacity + (0.3 - start_opacity) * u;
            TransitionFrame {
                kind: from,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: scale_xy.clamp(Vec2::splat(0.2), Vec2::splat(1.35)),
                opacity: opacity.clamp(0.25, 1.0),
                active: true,
            }
        } else {
            let u = (t - split) / (1.0 - split);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let scale_xy = Vec2::splat(0.32).lerp(Vec2::ONE, k);
            TransitionFrame {
                kind: to,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: scale_xy.clamp(Vec2::splat(0.25), Vec2::splat(1.28)),
                opacity: (0.3 + 0.7 * u).clamp(0.3, 1.0),
                active: true,
            }
        }
    }

    /// Evaluates cursor-switch squash strictly in `(along_axis, perp_axis)` local space.
    fn eval_axis_squash(
        from: CursorKind,
        _to: CursorKind,
        start_scale: Vec2,
        start_opacity: f32,
        t: f32,
        curve: MotionCurve,
        along_primary: bool,
    ) -> TransitionFrame {
        let to = _to;
        let split = 0.44;
        // `scale_xy.x` scales along `rig.axis`, `scale_xy.y` scales perpendicular to `rig.axis`.
        let (out_squash, in_from) = if along_primary {
            (Vec2::new(0.16, 1.26), Vec2::new(0.18, 1.22))
        } else {
            (Vec2::new(1.26, 0.16), Vec2::new(1.22, 0.18))
        };

        if t < split {
            let u = (t / split).clamp(0.0, 1.0);
            let k = curve.easing().sample(u).clamp(0.0, 1.15);
            let scale_xy = start_scale.lerp(out_squash, k);
            let opacity = start_opacity + (0.35 - start_opacity) * u;
            TransitionFrame {
                kind: from,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: scale_xy.clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: opacity.clamp(0.3, 1.0),
                active: true,
            }
        } else {
            let u = ((t - split) / (1.0 - split)).clamp(0.0, 1.0);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let scale_xy = in_from.lerp(Vec2::ONE, k);
            TransitionFrame {
                kind: to,
                morph_from: None,
                morph_t: 1.0,
                scale_xy: scale_xy.clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: (0.35 + 0.65 * u).clamp(0.35, 1.0),
                active: true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ew_resize_transition_squashes_then_completes() {
        let cfg = TransitionConfig {
            style: TransitionStyle::PerpSquash,
            duration_ms: 180,
            ..TransitionConfig::default()
        };
        let mut anim = TransitionAnimator::new(CursorKind::Normal);
        let mid_out = anim.update(CursorKind::EwResize, 0.04, &cfg);
        assert!(mid_out.active);
        assert_eq!(mid_out.kind, CursorKind::Normal);
        assert!(mid_out.scale_xy.y < 0.9);
        assert!(mid_out.scale_xy.x > 1.0);

        let mid_in = anim.update(CursorKind::EwResize, 0.08, &cfg);
        assert!(mid_in.active);
        assert_eq!(mid_in.kind, CursorKind::EwResize);

        let _ = anim.update(CursorKind::EwResize, 0.05, &cfg);
        let _ = anim.update(CursorKind::EwResize, 0.05, &cfg);
        let done = anim.update(CursorKind::EwResize, 0.05, &cfg);
        assert!(!done.active);
        assert_eq!(done.kind, CursorKind::EwResize);
        assert!((done.scale_xy - Vec2::ONE).length() < 1e-5);
    }

    #[test]
    fn interrupted_transition_blends_without_snapping() {
        let cfg = TransitionConfig {
            style: TransitionStyle::AxialSquash,
            ..TransitionConfig::default()
        };
        let mut anim = TransitionAnimator::new(CursorKind::Normal);
        let first = anim.update(CursorKind::EwResize, 0.05, &cfg);
        assert!(first.active);
        // Interrupt mid-flight toward Text — should NOT jump back to (1,1).
        let interrupted = anim.update(CursorKind::Text, 0.002, &cfg);
        assert!(interrupted.active);
        assert!(
            (interrupted.scale_xy - first.scale_xy).length() < 0.2,
            "unexpected jump from {:?} to {:?}",
            first.scale_xy,
            interrupted.scale_xy
        );
    }

    #[test]
    fn path_morph_emits_from_and_progress_then_settles() {
        let cfg = TransitionConfig::default();
        assert_eq!(cfg.style, TransitionStyle::PathMorph);
        let mut anim = TransitionAnimator::new(CursorKind::Normal);
        let mid = anim.update(CursorKind::Pointer, 0.05, &cfg);
        assert!(mid.active);
        assert_eq!(mid.morph_from, Some(CursorKind::Normal));
        assert_eq!(mid.kind, CursorKind::Pointer);
        assert!(mid.morph_t > 0.0);
        for _ in 0..8 {
            anim.update(CursorKind::Pointer, 0.04, &cfg);
        }
        let done = anim.update(CursorKind::Pointer, 0.04, &cfg);
        assert!(!done.active);
        assert_eq!(done.morph_from, None);
    }

    #[test]
    fn reversing_mid_flight_smoothly_returns_to_origin() {
        let cfg = TransitionConfig {
            style: TransitionStyle::AxialSquash,
            ..TransitionConfig::default()
        };
        let mut anim = TransitionAnimator::new(CursorKind::Normal);
        let mid = anim.update(CursorKind::EwResize, 0.04, &cfg);
        assert_eq!(mid.kind, CursorKind::Normal);
        let back = anim.update(CursorKind::Normal, 0.03, &cfg);
        assert_eq!(back.kind, CursorKind::Normal);
        assert!(back.active);
        for _ in 0..8 {
            anim.update(CursorKind::Normal, 0.04, &cfg);
        }
        let settled = anim.update(CursorKind::Normal, 0.04, &cfg);
        assert!(!settled.active);
        assert!((settled.scale_xy - Vec2::ONE).length() < 1e-5);
    }

    #[test]
    fn axial_squash_compresses_along_spine_axis() {
        let cfg = TransitionConfig {
            style: TransitionStyle::AxialSquash,
            duration_ms: 180,
            ..TransitionConfig::default()
        };
        let mut anim = TransitionAnimator::new(CursorKind::Normal);
        let mid = anim.update(CursorKind::Pointer, 0.04, &cfg);
        assert!(
            mid.scale_xy.x < 0.9,
            "expected axial compression, got {:?}",
            mid.scale_xy
        );
        assert!(
            mid.scale_xy.y > 1.0,
            "expected perpendicular compensation, got {:?}",
            mid.scale_xy
        );
    }
}
