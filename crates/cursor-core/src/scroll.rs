use crate::ScrollAnimConfig;

/// Spring-driven CW/CCW cursor rotation triggered by mouse wheel notches.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollSpinner {
    angle_deg: f32,
    target_deg: f32,
    velocity_deg: f32,
    short_arc_active: bool,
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
        self.short_arc_active = false;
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
        self.short_arc_active = false;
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
        if dt <= 0.0 || !dt.is_finite() || *self == Self::default() {
            return self.angle_deg.to_radians();
        }

        // Pick a branch once per return. Re-wrapping an overshooting spring at each
        // display frame can change the resting turn when it crosses 180 degrees.
        let short_arc = (auto_return || !cfg.enabled) && !cfg.unwind_turns;
        if short_arc && !self.short_arc_active {
            self.angle_deg = wrap_deg_180(self.angle_deg);
            self.target_deg = self.angle_deg + wrap_deg_180(self.target_deg - self.angle_deg);
        }
        self.short_arc_active = short_arc;
        if !cfg.enabled {
            self.target_deg = 0.0;
        }

        let (omega_scale, damping) = cfg.curve.spring_tuning();
        let omega = (20.0 * omega_scale).clamp(6.0, 34.0);
        let step = crate::spring::SpringStep::new(dt, omega, damping);
        // The target decays throughout the interval. Subtract its particular solution
        // x_p = w^2 * target / (w^2 - 2*z*w*k + k^2), then advance the free spring.
        // All scroll presets have damping <= 1 and omega >= 17, above the return rate.
        let rate = if auto_return && cfg.enabled { 7.5 } else { 0.0 };
        let gain = omega * omega / (omega * omega - 2.0 * damping * omega * rate + rate * rate);
        let base = gain * self.target_deg;
        let (offset, velocity) =
            step.advance(self.angle_deg - base, self.velocity_deg + rate * base);
        self.target_deg *= (-rate * dt).exp();
        self.angle_deg = offset + gain * self.target_deg;
        self.velocity_deg = velocity - rate * gain * self.target_deg;

        if self.is_settled() && (auto_return || !cfg.enabled) {
            self.reset();
        }
        self.angle_deg.to_radians()
    }
}

fn wrap_deg_180(deg: f32) -> f32 {
    if (-180.0..180.0).contains(&deg) {
        deg
    } else {
        (deg + 180.0).rem_euclid(360.0) - 180.0
    }
}

#[cfg(test)]
#[path = "tests/scroll.rs"]
mod tests;
