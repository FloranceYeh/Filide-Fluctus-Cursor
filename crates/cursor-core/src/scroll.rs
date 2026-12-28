use crate::ScrollAnimConfig;

/// Spring-driven CW/CCW cursor rotation triggered by mouse wheel notches.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScrollSpinner {
    angle_deg: f32,
    target_deg: f32,
    velocity_deg: f32,
}

impl ScrollSpinner {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn angle_rad(&self) -> f32 {
        self.angle_deg.to_radians()
    }

    /// Syncs the spinner's base angle to the cursor's current authoritative pose angle
    /// so subsequent wheel notches always start from the cursor's actual orientation.
    pub fn sync_angle_rad(&mut self, current_angle_rad: f32) {
        let deg = current_angle_rad.to_degrees();
        self.angle_deg = deg;
        self.target_deg = deg;
    }

    pub fn is_settled(&self) -> bool {
        self.angle_deg.abs() < 0.15 && self.target_deg.abs() < 0.15 && self.velocity_deg.abs() < 0.5
    }

    /// True while the scroll spring is actively chasing its target (even when holding a non-zero angle).
    pub fn is_moving(&self) -> bool {
        (self.target_deg - self.angle_deg).abs() >= 0.15 || self.velocity_deg.abs() >= 0.5
    }

    /// Accumulates a raw Windows `WM_MOUSEWHEEL` delta (`120` = one notch).
    pub fn impulse(&mut self, wheel_delta: i32, cfg: &ScrollAnimConfig) {
        if !cfg.enabled || wheel_delta == 0 {
            return;
        }
        let notches = wheel_delta as f32 / 120.0;
        let sign = if cfg.invert { -1.0 } else { 1.0 };
        let step = cfg.step_deg.clamp(4.0, 60.0);
        let next = self.target_deg + notches * step * sign;
        // Wheel up (+120) rotates clockwise (+deg) by default; down (-120) counterclockwise (-deg).
        self.target_deg = if cfg.unlimited {
            next
        } else {
            let max_deg = cfg.max_deg.clamp(10.0, 120.0);
            next.clamp(-max_deg, max_deg)
        };
    }

    /// Advances the spring and exponentially relaxes `target_deg` back to `0`.
    pub fn step(&mut self, dt: f32, cfg: &ScrollAnimConfig) -> f32 {
        self.step_with_return(dt, cfg, cfg.auto_return)
    }

    /// Same as `step`, but allows callers (e.g. `resize_auto_upright`) to force returning to `0°`.
    pub fn step_with_return(&mut self, dt: f32, cfg: &ScrollAnimConfig, auto_return: bool) -> f32 {
        let delta = dt.clamp(0.0, 0.05);
        if delta <= 0.0 {
            return self.angle_deg.to_radians();
        }

        if !cfg.enabled {
            // Smoothly return upright if disabled while mid-rotation.
            if !cfg.unwind_turns {
                self.angle_deg = wrap_deg_180(self.angle_deg);
            }
            self.target_deg = 0.0;
        } else if auto_return {
            // Return smoothly to upright after scrolling stops.
            if !cfg.unwind_turns {
                self.angle_deg = wrap_deg_180(self.angle_deg);
                let wrapped_target = wrap_deg_180(self.target_deg);
                // Keep target within 180 deg of current angle to avoid a ~345 deg whip across +-180 deg.
                self.target_deg = if (wrapped_target - self.angle_deg).abs() <= 180.0 {
                    wrapped_target
                } else {
                    self.angle_deg + wrap_deg_180(self.target_deg - self.angle_deg)
                };
            }
            let decay = (-7.5 * delta).exp();
            self.target_deg *= decay;
            if self.target_deg.abs() < 0.05 {
                self.target_deg = 0.0;
            }
        }

        let (omega_scale, damping) = cfg.curve.spring_tuning();
        let omega = (20.0 * omega_scale).clamp(6.0, 34.0);
        let (steps, h) = crate::spring::spring_substeps(delta, omega);
        for _ in 0..steps {
            let accel = (self.target_deg - self.angle_deg) * (omega * omega)
                - self.velocity_deg * (2.0 * damping * omega);
            self.velocity_deg += accel * h;
            self.angle_deg += self.velocity_deg * h;
        }

        if self.is_settled() {
            self.angle_deg = 0.0;
            self.velocity_deg = 0.0;
        }
        self.angle_deg.to_radians()
    }
}

fn wrap_deg_180(deg: f32) -> f32 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

#[cfg(test)]
#[path = "tests/scroll.rs"]
mod tests;
