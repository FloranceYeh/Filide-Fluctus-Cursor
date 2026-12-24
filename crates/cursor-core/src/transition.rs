use glam::Vec2;

use crate::{CursorKind, MotionCurve, TransitionConfig, TransitionStyle};

/// Output of a cursor-switch morph evaluated for the current frame.
#[derive(Debug, Clone, Copy)]
pub struct TransitionFrame {
    pub kind: CursorKind,
    pub scale_xy: Vec2,
    pub opacity: f32,
    pub active: bool,
}

/// Drives directional squash-and-grow transitions when `CursorKind` changes
/// (e.g., flattening the outgoing cursor and expanding the incoming `EwResize` arrows).
#[derive(Debug, Clone)]
pub struct TransitionAnimator {
    from_kind: CursorKind,
    to_kind: CursorKind,
    elapsed_sec: f32,
    active: bool,
}

impl Default for TransitionAnimator {
    fn default() -> Self {
        Self {
            from_kind: CursorKind::Normal,
            to_kind: CursorKind::Normal,
            elapsed_sec: 0.0,
            active: false,
        }
    }
}

impl TransitionAnimator {
    pub fn new(initial: CursorKind) -> Self {
        Self {
            from_kind: initial,
            to_kind: initial,
            elapsed_sec: 0.0,
            active: false,
        }
    }

    /// Triggers a transition whenever `target` differs from the current active kind.
    pub fn update(&mut self, target: CursorKind, dt: f32, cfg: &TransitionConfig) -> TransitionFrame {
        if !cfg.enabled || cfg.style == TransitionStyle::Off {
            self.from_kind = target;
            self.to_kind = target;
            self.active = false;
            self.elapsed_sec = 0.0;
            return TransitionFrame {
                kind: target,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            };
        }

        if target != self.to_kind {
            self.from_kind = self.to_kind;
            self.to_kind = target;
            self.elapsed_sec = 0.0;
            self.active = true;
        }

        if !self.active {
            return TransitionFrame {
                kind: self.to_kind,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            };
        }

        let dur = (cfg.duration_ms.clamp(60, 500) as f32) / 1000.0;
        self.elapsed_sec += dt.clamp(0.0, 0.05);
        let t = (self.elapsed_sec / dur).clamp(0.0, 1.0);

        if t >= 1.0 {
            self.active = false;
            self.from_kind = self.to_kind;
            return TransitionFrame {
                kind: self.to_kind,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            };
        }

        match cfg.style {
            TransitionStyle::Off => TransitionFrame {
                kind: self.to_kind,
                scale_xy: Vec2::ONE,
                opacity: 1.0,
                active: false,
            },
            TransitionStyle::ScalePop => Self::eval_scale_pop(self.from_kind, self.to_kind, t, cfg.curve),
            TransitionStyle::SquashMorph => {
                Self::eval_squash_morph(self.from_kind, self.to_kind, t, cfg.curve)
            }
        }
    }

    fn eval_scale_pop(
        from: CursorKind,
        to: CursorKind,
        t: f32,
        curve: MotionCurve,
    ) -> TransitionFrame {
        let split = 0.42;
        if t < split {
            let u = t / split;
            let k = 1.0 - curve.easing().sample(u).clamp(0.0, 1.2);
            let s = (0.35 + 0.65 * k.max(0.0)).clamp(0.25, 1.15);
            TransitionFrame {
                kind: from,
                scale_xy: Vec2::splat(s),
                opacity: (1.0 - u * 0.7).clamp(0.25, 1.0),
                active: true,
            }
        } else {
            let u = (t - split) / (1.0 - split);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let s = (0.32 + 0.68 * k).clamp(0.25, 1.28);
            TransitionFrame {
                kind: to,
                scale_xy: Vec2::splat(s),
                opacity: (0.3 + 0.7 * u).clamp(0.3, 1.0),
                active: true,
            }
        }
    }

    fn eval_squash_morph(
        from: CursorKind,
        to: CursorKind,
        t: f32,
        curve: MotionCurve,
    ) -> TransitionFrame {
        let split = 0.44;
        // Pick the squash/grow axis based on the incoming cursor's shape!
        let (out_squash, in_from) = match to {
            CursorKind::EwResize => (Vec2::new(1.38, 0.14), Vec2::new(0.14, 1.28)),
            CursorKind::NsResize => (Vec2::new(0.14, 1.38), Vec2::new(1.28, 0.14)),
            CursorKind::NwseResize | CursorKind::NeswResize => {
                (Vec2::new(1.28, 0.24), Vec2::new(0.24, 1.28))
            }
            CursorKind::Text => (Vec2::new(0.22, 1.28), Vec2::new(0.2, 1.22)),
            CursorKind::Move | CursorKind::Crosshair => {
                (Vec2::new(0.45, 0.45), Vec2::new(0.28, 0.28))
            }
            _ => (Vec2::new(1.22, 0.28), Vec2::new(0.32, 1.18)),
        };

        if t < split {
            let u = (t / split).clamp(0.0, 1.0);
            let k = curve.easing().sample(u).clamp(0.0, 1.15);
            let scale_xy = Vec2::ONE.lerp(out_squash, k);
            TransitionFrame {
                kind: from,
                scale_xy: scale_xy.clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: (1.0 - u * 0.65).clamp(0.3, 1.0),
                active: true,
            }
        } else {
            let u = ((t - split) / (1.0 - split)).clamp(0.0, 1.0);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let scale_xy = in_from.lerp(Vec2::ONE, k);
            TransitionFrame {
                kind: to,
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
        let cfg = TransitionConfig::default();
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
}
