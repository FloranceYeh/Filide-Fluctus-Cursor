use std::collections::VecDeque;

use crate::motion_pack::{Kinematics, ResolvedMotion};
use glam::Vec2;

use crate::{
    Config, CursorSnapshot, MotionChannel, MotionEventKind, MotionRegistry, MotionSample,
    MoveDriver,
};

/// A point behind the hotspot in logical animation units, newest first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrailPoint {
    pub offset: Vec2,
    pub opacity: f32,
    /// Radius in cursor canvas units, scaled by the renderer.
    pub radius: f32,
}

/// Stateful sampler for declarative move tracks. Coordinates themselves are never smoothed.
#[derive(Debug, Default)]
pub struct MovePlayer {
    binding: Option<ResolvedMotion>,
    previous_velocity: Option<Vec2>,
    physical: bool,
    animated: bool,
    settling: bool,
    pending_ticks: f64,
    speed: f32,
    triggered: bool,
    progress: f32,
    cycle_time: f32,
    velocity_angle: Option<f32>,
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
                    && (!m.channels.is_empty()
                        || !m.overlay_paths.is_empty()
                        || !m.emitters.is_empty())
            })
            .map(|motion| ResolvedMotion {
                params: config.effective_motion_params(motion),
                motion: motion.clone(),
            });
        if binding != self.binding {
            self.reset();
            self.physical = binding.as_ref().is_some_and(|b| {
                b.motion
                    .channels
                    .values()
                    .any(|track| track.input.is_some())
            });
            self.animated = binding.as_ref().is_some_and(|b| {
                b.motion
                    .channels
                    .values()
                    .any(|track| track.input.is_none())
                    || !b.motion.overlay_paths.is_empty()
                    || !b.motion.emitters.is_empty()
            });
            self.binding = binding;
        }
    }

    pub fn reset(&mut self) {
        self.previous_velocity = None;
        self.settling = false;
        self.pending_ticks = 0.0;
        self.speed = 0.0;
        self.progress = 0.0;
        self.cycle_time = 0.0;
        self.velocity_angle = None;
        self.triggered = false;
        self.history.clear();
        self.trail.clear();
    }

    pub fn reset_velocity(&mut self) {
        self.previous_velocity = None;
    }

    pub fn is_bound(&self) -> bool {
        self.binding.is_some()
    }

    pub fn motion(&self) -> Option<&crate::MotionDef> {
        self.binding.as_ref().map(|b| &b.motion)
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    pub fn cycle_time(&self) -> f32 {
        self.cycle_time
    }

    pub fn velocity_angle(&self) -> Option<f32> {
        self.velocity_angle
    }

    pub fn pivot(&self) -> crate::MotionPivot {
        self.binding
            .as_ref()
            .map(|b| b.motion.pivot)
            .unwrap_or_default()
    }

    pub fn is_active(&self) -> bool {
        self.settling || self.progress > 0.0 || !self.trail.is_empty()
    }

    pub fn trail(&self) -> &[TrailPoint] {
        &self.trail
    }

    pub fn step(&mut self, snap: &CursorSnapshot, dt: f32) -> MotionSample {
        if !dt.is_finite()
            || dt > 0.2
            || !snap.timestamp_sec.is_finite()
            || !snap.position.is_finite()
            || !snap.velocity.is_finite()
        {
            self.reset();
            return MotionSample::default();
        }
        let Some(binding) = &self.binding else {
            return MotionSample::default();
        };
        let speed = snap.velocity.length();
        if speed > 24.0 {
            let target = snap.velocity.y.atan2(snap.velocity.x) + std::f32::consts::FRAC_PI_2;
            self.velocity_angle = Some(match self.velocity_angle {
                Some(prev) => {
                    let mut delta = target - prev;
                    let pi = std::f32::consts::PI;
                    while delta > pi {
                        delta -= 2.0 * pi;
                    }
                    while delta < -pi {
                        delta += 2.0 * pi;
                    }
                    let blend = 1.0 - (-22.0 * dt.max(0.0)).exp();
                    prev + delta * blend
                }
                None => target,
            });
        }
        if self.animated {
            // 720 Hz gives 12, 5 and 3 ticks per frame at 60, 144 and 240 Hz. Carry fractional ticks
            // at other rates. The discontinuity check above bounds catch-up to 144 ticks.
            const TICKS_PER_SEC: f64 = 720.0;
            const STEP_MS: f32 = 1000.0 / TICKS_PER_SEC as f32;
            self.pending_ticks += f64::from(dt.max(0.0)) * TICKS_PER_SEC;
            let ticks = (self.pending_ticks + 1e-6).floor() as u32;
            self.pending_ticks -= f64::from(ticks);
            let filter = binding.float("smoothing_ms", 32.0).clamp(1.0, 500.0);
            let blend = 1.0 - (-STEP_MS / filter).exp();
            let attack = STEP_MS / binding.float("attack_ms", 85.0).clamp(1.0, 2000.0);
            let release = STEP_MS / binding.float("release_ms", 130.0).clamp(1.0, 2000.0);
            let threshold = binding.motion.move_driver == MoveDriver::Threshold;
            let (low, high) = if threshold {
                let trigger = binding.float("speed_threshold", 720.0).max(1.0);
                let ratio = binding.float("release_ratio", 0.72).clamp(0.1, 1.0);
                (trigger * ratio, trigger)
            } else {
                let limit = binding.float("speed_max", 1200.0).max(1.0);
                (
                    binding.float("speed_min", 0.0).clamp(0.0, limit - 1.0),
                    limit,
                )
            };
            for _ in 0..ticks {
                self.speed += (speed - self.speed) * blend;
                let target = if threshold {
                    if self.speed > high {
                        self.triggered = true;
                    } else if self.speed < low {
                        self.triggered = false;
                    }
                    f32::from(self.triggered)
                } else {
                    ((self.speed - low) / (high - low)).clamp(0.0, 1.0)
                };
                // Speed tracks smooth the normalized value too, suppressing intermittent reports.
                let delta = (target - self.progress) * if threshold { 1.0 } else { blend };
                self.progress += delta.clamp(-release, attack);
                if self.progress < 0.001 && target < 0.001 {
                    self.progress = 0.0;
                }
            }
        }
        let sample = if self.physical {
            let mut values = Kinematics {
                speed,
                ..Default::default()
            };
            if let Some(prev) = self.previous_velocity.filter(|_| dt > 0.0 && dt <= 0.05) {
                values.acceleration = snap.velocity.distance(prev) / dt;
                if speed > 1.0 && prev.length_squared() > 1.0 {
                    values.angular_velocity = prev
                        .perp_dot(snap.velocity)
                        .atan2(prev.dot(snap.velocity))
                        .to_degrees()
                        / dt;
                }
            }
            self.previous_velocity = Some(snap.velocity);
            self.settling = speed > 0.0 || values.acceleration > 0.0;
            binding
                .motion
                .sample_tracks(self.progress, &binding.params, Some(values))
        } else if self.progress > 0.0 {
            binding.motion.sample(self.progress, &binding.params)
        } else {
            MotionSample::default()
        };
        if self.progress > 0.001 || speed > 20.0 {
            let dur_ms = binding
                .motion
                .resolve_playback(&binding.params, 900)
                .duration_ms
                .unwrap_or(900)
                .max(40);
            self.cycle_time += dt.max(0.0) / (dur_ms as f32 / 1000.0);
        } else if !self.settling {
            self.cycle_time = 0.0;
        }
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
