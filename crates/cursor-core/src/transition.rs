use glam::Vec2;

use crate::{
    Config, CursorKind, CursorRig, MotionCurve, MotionPivot, MotionRegistry, MotionSample,
    TransitionCenterMode, TransitionConfig, TransitionStyle,
};

/// Output of a cursor switch, including the optional placement of its visual center.
#[derive(Debug, Clone, Copy)]
pub struct TransitionFrame {
    pub kind: CursorKind,
    pub morph_from: Option<CursorKind>,
    pub morph_t: f32,
    pub scale_xy: Vec2,
    pub opacity: f32,
    pub active: bool,
    /// Visual center relative to the pointer in unscaled cursor units.
    pub center_offset: Option<Vec2>,
    pub sample: MotionSample,
    pub pivot: MotionPivot,
}

impl TransitionFrame {
    fn rest(kind: CursorKind) -> Self {
        Self {
            kind,
            morph_from: None,
            morph_t: 1.0,
            scale_xy: Vec2::ONE,
            opacity: 1.0,
            active: false,
            center_offset: None,
            sample: MotionSample::default(),
            pivot: MotionPivot::Hotspot,
        }
    }
}

/// The shape clock drives both contour interpolation and pack keyframes.
/// Center placement can follow the shape clock or use a subsequent hotspot return.
#[derive(Debug, Clone)]
pub struct TransitionAnimator {
    from_kind: CursorKind,
    to_kind: CursorKind,
    start_scale_xy: Vec2,
    start_opacity: f32,
    start_center: Vec2,
    current: TransitionFrame,
    elapsed_ms: f32,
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
            start_center: Vec2::ZERO,
            current: TransitionFrame::rest(initial),
            elapsed_ms: 0.0,
        }
    }

    /// Linear shape progress. Remains at one throughout hotspot return.
    pub fn progress(&self, cfg: &TransitionConfig) -> f32 {
        if !self.current.active {
            return 1.0;
        }
        (self.elapsed_ms / cfg.shape_duration_ms() as f32).min(1.0)
    }

    pub fn update(
        &mut self,
        target: CursorKind,
        dt: f32,
        cfg: &TransitionConfig,
    ) -> TransitionFrame {
        self.advance(target, dt, cfg, cfg.style, |kind| {
            let rig = CursorRig::for_kind(kind);
            rig.center - rig.hotspot
        })
    }

    /// Resolve the same switch binding and effective pack geometry for preview and desktop.
    pub fn update_bound(
        &mut self,
        target: CursorKind,
        dt: f32,
        config: &Config,
        registry: &MotionRegistry,
        center_of: impl Fn(CursorKind) -> Vec2,
    ) -> TransitionFrame {
        let motion = config
            .effective_motion_id("switch")
            .and_then(|id| registry.get(id));
        let channels = motion.filter(|m| {
            m.operator.is_none()
                && (!m.channels.is_empty() || !m.overlay_paths.is_empty() || !m.emitters.is_empty())
        });
        let style = match motion {
            Some(m) if m.operator.as_deref() == Some("path_morph") => TransitionStyle::PathMorph,
            Some(m) if channels.is_some() => {
                TransitionStyle::from_motion_id(&m.id).unwrap_or(TransitionStyle::PathMorph)
            }
            _ => config.transition.style,
        };
        let cfg = &config.transition;
        self.advance(target, dt, cfg, style, center_of);
        let u = self.progress(cfg);
        if let Some(motion) = channels.filter(|_| cfg.enabled && u < 1.0) {
            // Preserve the out/in kind split of built-in squash/pop animations.
            // The channels themselves use linear time, independent of the contour easing.
            self.current.morph_from = None;
            self.current.scale_xy = Vec2::ONE;
            self.current.opacity = 1.0;
            self.current.sample = motion.sample(u, &config.effective_motion_params(motion));
            self.current.pivot = motion.pivot;
        }
        self.current
    }

    fn advance(
        &mut self,
        target: CursorKind,
        dt: f32,
        cfg: &TransitionConfig,
        style: TransitionStyle,
        center_of: impl Fn(CursorKind) -> Vec2,
    ) -> TransitionFrame {
        let dt = dt.max(0.0);
        if !cfg.enabled || style == TransitionStyle::Off {
            self.to_kind = target;
            self.elapsed_ms = cfg.shape_duration_ms() as f32;
            let k = 1.0 - (-18.0 * dt).exp();
            let scale_xy = self.current.scale_xy.lerp(Vec2::ONE, k);
            let opacity = self.current.opacity + (1.0 - self.current.opacity) * k;
            self.current = TransitionFrame::rest(target);
            if (scale_xy - Vec2::ONE).length_squared() >= 1e-4 || (1.0 - opacity).abs() >= 0.01 {
                self.current.scale_xy = scale_xy;
                self.current.opacity = opacity;
                self.current.active = true;
            }
            return self.current;
        }

        if target != self.to_kind {
            self.from_kind = self.current.kind;
            self.start_scale_xy = self.current.scale_xy;
            self.start_opacity = self.current.opacity;
            // A switch interrupted during return starts at the last displayed center.
            self.start_center = self
                .current
                .center_offset
                .unwrap_or_else(|| center_of(self.from_kind));
            self.to_kind = target;
            self.elapsed_ms = 0.0;
            self.current.active = true;
        }
        if !self.current.active {
            return self.current;
        }

        self.elapsed_ms += dt * 1000.0;
        let return_elapsed = self.elapsed_ms - cfg.shape_duration_ms() as f32;
        let return_ms = cfg.return_duration_ms() as f32;
        if return_elapsed >= return_ms {
            self.current = TransitionFrame::rest(target);
        } else if return_elapsed >= 0.0 {
            let u = return_elapsed / return_ms;
            let slide = u * u * (3.0 - 2.0 * u);
            self.current = TransitionFrame {
                center_offset: Some(self.start_center.lerp(center_of(target), slide)),
                active: true,
                ..TransitionFrame::rest(target)
            };
        } else {
            let progress = self.progress(cfg);
            self.current = self.shape_frame(style, cfg, progress);
            self.current.center_offset = match cfg.center_mode {
                TransitionCenterMode::Hotspot => None,
                TransitionCenterMode::Synchronized => {
                    let slide = progress * progress * (3.0 - 2.0 * progress);
                    Some(self.start_center.lerp(center_of(target), slide))
                }
                TransitionCenterMode::AfterMorph => Some(self.start_center),
            };
        }
        self.current
    }

    fn shape_frame(
        &self,
        style: TransitionStyle,
        cfg: &TransitionConfig,
        t: f32,
    ) -> TransitionFrame {
        if self.from_kind == self.to_kind {
            // Reversed back to the already-visible cursor: smoothly recover to rest.
            let k = cfg.curve.easing().sample(t).clamp(0.0, 1.2);
            return TransitionFrame {
                scale_xy: self
                    .start_scale_xy
                    .lerp(Vec2::ONE, k)
                    .clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: (self.start_opacity + (1.0 - self.start_opacity) * t).clamp(0.25, 1.0),
                active: true,
                ..TransitionFrame::rest(self.to_kind)
            };
        }
        match style {
            TransitionStyle::Off => unreachable!("handled above"),
            TransitionStyle::PathMorph => TransitionFrame {
                morph_from: Some(self.from_kind),
                morph_t: cfg.contour_progress(t).clamp(0.0, 1.18),
                active: true,
                ..TransitionFrame::rest(self.to_kind)
            },
            TransitionStyle::ScalePop => Self::eval_scale_pop(
                self.from_kind,
                self.to_kind,
                self.start_scale_xy,
                self.start_opacity,
                t,
                cfg.curve,
            ),
            TransitionStyle::AxialSquash | TransitionStyle::PerpSquash => Self::eval_axis_squash(
                self.from_kind,
                self.to_kind,
                self.start_scale_xy,
                self.start_opacity,
                t,
                cfg.curve,
                style == TransitionStyle::AxialSquash,
            ),
        }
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
                scale_xy: scale_xy.clamp(Vec2::splat(0.2), Vec2::splat(1.35)),
                opacity: opacity.clamp(0.25, 1.0),
                active: true,
                ..TransitionFrame::rest(from)
            }
        } else {
            let u = (t - split) / (1.0 - split);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let scale_xy = Vec2::splat(0.32).lerp(Vec2::ONE, k);
            TransitionFrame {
                scale_xy: scale_xy.clamp(Vec2::splat(0.25), Vec2::splat(1.28)),
                opacity: (0.3 + 0.7 * u).clamp(0.3, 1.0),
                active: true,
                ..TransitionFrame::rest(to)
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
                scale_xy: scale_xy.clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: opacity.clamp(0.3, 1.0),
                active: true,
                ..TransitionFrame::rest(from)
            }
        } else {
            let u = ((t - split) / (1.0 - split)).clamp(0.0, 1.0);
            let k = curve.easing().sample(u).clamp(0.0, 1.35);
            let scale_xy = in_from.lerp(Vec2::ONE, k);
            TransitionFrame {
                scale_xy: scale_xy.clamp(Vec2::splat(0.1), Vec2::splat(1.5)),
                opacity: (0.35 + 0.65 * u).clamp(0.35, 1.0),
                active: true,
                ..TransitionFrame::rest(to)
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/transition.rs"]
mod tests;
