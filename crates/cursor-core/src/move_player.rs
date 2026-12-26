use std::collections::{BTreeMap, VecDeque};

use glam::Vec2;

use crate::{
    Config, CursorSnapshot, MotionChannel, MotionDef, MotionEventKind, MotionRegistry,
    MotionSample, MoveDriver, ParamValue,
};

/// A point on the path behind the hotspot, in screen pixels, newest first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailPoint {
    pub offset: Vec2,
    pub opacity: f32,
    /// Radius in cursor canvas units, scaled by the renderer.
    pub radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Binding {
    motion: MotionDef,
    params: BTreeMap<String, ParamValue>,
}

impl Binding {
    fn float(&self, key: &str, fallback: f32) -> f32 {
        match self.params.get(key) {
            Some(ParamValue::Float(v)) => *v,
            _ => fallback,
        }
    }
}

/// Stateful sampler for declarative move tracks. Coordinates themselves are never smoothed.
#[derive(Debug, Default)]
pub struct MovePlayer {
    binding: Option<Binding>,
    speed: f32,
    triggered: bool,
    progress: f32,
    history: VecDeque<(f64, Vec2)>,
    trail: Vec<TrailPoint>,
}

impl MovePlayer {
    /// Resolve once on config or catalog changes, outside the render loop.
    pub fn configure(&mut self, config: &Config, registry: &MotionRegistry) {
        let binding = config
            .effective_motion_id("move")
            .and_then(|id| registry.get(id))
            .filter(|m| {
                config.inertia.enabled
                    && m.applies_to_event(MotionEventKind::Move)
                    && m.operator.is_none()
                    && !m.channels.is_empty()
            })
            .map(|motion| Binding {
                params: config.effective_motion_params(motion),
                motion: motion.clone(),
            });
        if binding != self.binding {
            self.reset();
            self.binding = binding;
        }
    }

    pub fn reset(&mut self) {
        self.speed = 0.0;
        self.progress = 0.0;
        self.triggered = false;
        self.history.clear();
        self.trail.clear();
    }

    pub fn is_bound(&self) -> bool {
        self.binding.is_some()
    }

    pub fn is_active(&self) -> bool {
        self.progress > 0.0 || !self.trail.is_empty()
    }

    pub fn trail(&self) -> &[TrailPoint] {
        &self.trail
    }

    pub fn step(&mut self, snap: &CursorSnapshot, dt: f32) -> MotionSample {
        if dt > 0.2 || !snap.position.is_finite() || !snap.velocity.is_finite() {
            self.reset();
            return MotionSample::default();
        }
        let Some(binding) = &self.binding else {
            return MotionSample::default();
        };
        let dt_ms = dt.clamp(0.0, 0.05) * 1000.0;
        let filter = binding.float("smoothing_ms", 32.0).clamp(1.0, 500.0);
        let blend = 1.0 - (-dt_ms / filter).exp();
        self.speed += (snap.velocity.length() - self.speed) * blend;
        let target = match binding.motion.move_driver {
            MoveDriver::Speed => {
                let limit = binding.float("speed_max", 1200.0).max(1.0);
                let start = binding.float("speed_min", 0.0).clamp(0.0, limit - 1.0);
                ((self.speed - start) / (limit - start)).clamp(0.0, 1.0)
            }
            MoveDriver::Threshold => {
                let threshold = binding.float("speed_threshold", 720.0).max(1.0);
                let release = binding.float("release_ratio", 0.72).clamp(0.1, 1.0);
                if self.speed > threshold {
                    self.triggered = true;
                } else if self.speed < threshold * release {
                    self.triggered = false;
                }
                f32::from(self.triggered)
            }
        };
        // Limit the rate in normalized units per second, including sudden stops and reversals.
        let duration = if target > self.progress {
            binding.float("attack_ms", 85.0)
        } else {
            binding.float("release_ms", 130.0)
        };
        let max_step = dt_ms / duration.clamp(1.0, 2000.0);
        let mut delta = target - self.progress;
        if binding.motion.move_driver == MoveDriver::Speed {
            // Suppress alternating zero and high samples when the mouse reports
            // less often than the renderer. Smooth in normalized space, too.
            delta *= blend;
        }
        self.progress += delta.clamp(-max_step, max_step);
        if self.progress < 0.001 && target < 0.001 {
            self.progress = 0.0;
        }
        let sample = if self.progress > 0.0 {
            binding.motion.sample(self.progress, &binding.params)
        } else {
            MotionSample::default()
        };
        if binding
            .motion
            .channels
            .contains_key(&MotionChannel::TrailOpacity)
        {
            let lifetime = binding.float("trail_ms", 110.0).clamp(1.0, 500.0) as f64 / 1000.0;
            let radius = binding.float("trail_width", 7.0).clamp(1.0, 64.0) * 0.5;
            self.update_trail(snap, lifetime, radius, sample.trail_opacity);
        }
        sample
    }

    fn update_trail(&mut self, snap: &CursorSnapshot, lifetime: f64, radius: f32, opacity: f32) {
        let now = snap.timestamp_sec;
        let pos = snap.position;
        self.trail.clear();
        if let Some(&(time, prev)) = self.history.front() {
            let elapsed = now - time;
            // Discard discontinuities such as cursor warps and monitor changes.
            if elapsed < 0.0
                || elapsed > lifetime
                || pos.distance(prev) > 12000.0 * elapsed as f32 + 2.0
            {
                self.history.clear();
            }
        }
        while self
            .history
            .back()
            .is_some_and(|&(time, _)| now - time > lifetime)
        {
            self.history.pop_back();
        }
        if !self
            .history
            .front()
            .is_some_and(|&(_, previous)| previous == pos)
        {
            self.history.push_front((now, pos));
            self.history.truncate(128);
        }
        if opacity <= 0.001 || self.history.len() < 2 {
            return;
        }
        for &(time, point) in &self.history {
            let life = (1.0 - (now - time) / lifetime) as f32;
            self.trail.push(TrailPoint {
                offset: point - pos,
                opacity: opacity * life * life,
                radius: radius * life,
            });
        }
    }
}

#[cfg(test)]
#[path = "tests/move_player.rs"]
mod tests;
