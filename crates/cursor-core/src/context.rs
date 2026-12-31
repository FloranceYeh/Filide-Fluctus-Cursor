//! Optional continuous slots derived from the same gesture and role information as clicks.
use crate::motion_pack::ResolvedMotion;
use crate::{
    ButtonMask, Config, CursorKind, CursorSnapshot, MotionEventKind, MotionPivot, MotionRegistry,
    MotionSample, PlaybackDirection, PlaybackHold, PlaybackRepeat,
};
use std::collections::BTreeMap;

pub const CONTEXT_SLOTS: [&str; 5] = ["idle", "dragging", "text-selecting", "hover-link", "busy"];

/// Detailed frame output from [`ContextPlayer::step_detailed`].
#[derive(Debug, Clone)]
pub struct ContextStep<'a> {
    pub sample: MotionSample,
    pub pivot: MotionPivot,
    pub progress: f32,
    pub loop_time: Option<f32>,
    pub motion: &'a crate::MotionDef,
}

#[derive(Debug, Default)]
pub struct ContextPlayer {
    bindings: BTreeMap<&'static str, ResolvedMotion>,
    previous: CursorSnapshot,
    last_activity: Option<f64>,
    playing: Option<&'static str>,
    entered: f64,
    idle_delay: Option<std::time::Duration>,
}

impl ContextPlayer {
    pub fn configure(&mut self, config: &Config, registry: &MotionRegistry) {
        let bindings = CONTEXT_SLOTS
            .into_iter()
            .filter_map(|slot| {
                let motion = registry.get(config.bound_motion_id(slot)?)?;
                (motion.applies_to_event(MotionEventKind::Context)
                    && motion.operator.is_none()
                    && (!motion.channels.is_empty()
                        || !motion.overlay_paths.is_empty()
                        || !motion.emitters.is_empty()
                        || !motion.part_tracks.is_empty()))
                .then(|| {
                    (
                        slot,
                        ResolvedMotion {
                            params: config.effective_motion_params(motion),
                            motion: motion.clone(),
                        },
                    )
                })
            })
            .collect();
        if self.bindings != bindings {
            self.reset();
            self.bindings = bindings;
        }
    }

    pub fn reset(&mut self) {
        self.idle_delay = None;
        self.last_activity = None;
        self.playing = None;
    }

    pub fn idle_delay(&self) -> Option<std::time::Duration> {
        self.idle_delay
    }

    pub fn step(
        &mut self,
        snap: &CursorSnapshot,
        drag: ButtonMask,
        idle_ms: u64,
    ) -> Option<(MotionSample, MotionPivot)> {
        self.step_detailed(snap, drag, idle_ms)
            .map(|step| (step.sample, step.pivot))
    }

    pub fn step_detailed(
        &mut self,
        snap: &CursorSnapshot,
        drag: ButtonMask,
        idle_ms: u64,
    ) -> Option<ContextStep<'_>> {
        self.idle_delay = None;
        let now = snap.timestamp_sec;
        if self.bindings.is_empty() || !now.is_finite() {
            return None;
        }
        let last = self.last_activity.get_or_insert(now);
        if snap.buttons != self.previous.buttons
            || snap.position != self.previous.position
            || snap.kind != self.previous.kind
            || snap.wheel_delta != 0
            || now < *last
        {
            *last = now;
        }
        self.previous = *snap;
        let slot = match snap.kind {
            CursorKind::Wait | CursorKind::Progress => Some("busy"),
            CursorKind::Text | CursorKind::VerticalText if drag.left => Some("text-selecting"),
            CursorKind::Grabbing => Some("dragging"),
            _ if drag.any() => Some("dragging"),
            _ if snap.buttons.any() => None,
            CursorKind::Pointer if self.bindings.contains_key("hover-link") => Some("hover-link"),
            _ if self.bindings.contains_key("idle") => {
                let remaining = idle_ms as f64 / 1000.0 - (now - *last);
                if remaining <= 0.0 {
                    Some("idle")
                } else {
                    self.idle_delay = Some(std::time::Duration::from_secs_f64(remaining));
                    None
                }
            }
            _ => None,
        };
        let slot = slot.filter(|key| self.bindings.contains_key(key));
        if self.playing != slot || now < self.entered {
            self.entered = now;
            self.playing = slot;
        }
        let binding = self.bindings.get(slot?)?;
        let fallback_ms = binding.float("period_ms", 1200.0).clamp(100.0, 60000.0) as u32;
        let pb = binding
            .motion
            .resolve_playback(&binding.params, fallback_ms);
        let period = f64::from(pb.duration_ms.unwrap_or(fallback_ms).clamp(40, 10000)) / 1000.0;
        let elapsed = (now - self.entered).max(0.0);
        let loop_mode = binding.motion.playback.is_none() || pb.repeat == PlaybackRepeat::Loop;
        let raw_cycles = (elapsed / period) as f32;
        let t = if loop_mode {
            (elapsed / period).rem_euclid(1.0) as f32
        } else if elapsed >= period {
            if pb.hold == PlaybackHold::End {
                1.0
            } else {
                return None;
            }
        } else {
            raw_cycles
        };
        let u = match pb.direction {
            PlaybackDirection::Normal => t,
            PlaybackDirection::Reverse => 1.0 - t,
            PlaybackDirection::Alternate => 1.0 - (2.0 * t - 1.0).abs(),
        };
        Some(ContextStep {
            sample: binding.motion.sample(u, &binding.params),
            pivot: binding.motion.pivot,
            progress: u,
            loop_time: loop_mode.then_some(raw_cycles),
            motion: &binding.motion,
        })
    }
}
