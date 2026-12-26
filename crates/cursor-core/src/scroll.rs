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
                if self.target_deg.abs() > 180.0 {
                    self.target_deg = wrap_deg_180(self.target_deg);
                }
                if self.angle_deg.abs() > 180.0 {
                    self.angle_deg = wrap_deg_180(self.angle_deg);
                }
            }
            let decay = (-7.5 * delta).exp();
            self.target_deg *= decay;
            if self.target_deg.abs() < 0.05 {
                self.target_deg = 0.0;
            }
        }

        let (omega_scale, damping) = cfg.curve.spring_tuning();
        let omega = (20.0 * omega_scale).clamp(6.0, 34.0);
        let accel = (self.target_deg - self.angle_deg) * (omega * omega)
            - self.velocity_deg * (2.0 * damping * omega);
        self.velocity_deg += accel * delta;
        self.angle_deg += self.velocity_deg * delta;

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
mod tests {
    use super::*;

    #[test]
    fn wheel_up_and_down_rotate_opposite_directions_and_return() {
        let cfg = ScrollAnimConfig::default();
        let mut s = ScrollSpinner::default();
        s.impulse(120, &cfg);
        let a_cw = s.step(0.04, &cfg);
        assert!(a_cw > 0.0, "expected clockwise positive angle, got {a_cw}");

        let mut s2 = ScrollSpinner::default();
        s2.impulse(-120, &cfg);
        let a_ccw = s2.step(0.04, &cfg);
        assert!(
            a_ccw < 0.0,
            "expected counter-clockwise negative angle, got {a_ccw}"
        );

        for _ in 0..80 {
            s.step(0.02, &cfg);
        }
        assert!(s.is_settled());
    }

    #[test]
    fn wheel_holds_angle_when_auto_return_disabled() {
        let cfg = ScrollAnimConfig {
            auto_return: false,
            ..ScrollAnimConfig::default()
        };
        let mut s = ScrollSpinner::default();
        s.impulse(120, &cfg);
        for _ in 0..80 {
            s.step(0.02, &cfg);
        }
        assert!(
            (s.angle_rad().to_degrees() - cfg.step_deg).abs() < 0.5,
            "expected angle to hold at {}, got {}",
            cfg.step_deg,
            s.angle_rad().to_degrees()
        );
    }

    #[test]
    fn unlimited_scroll_allows_multi_turn_and_syncs_start_angle() {
        let cfg = ScrollAnimConfig {
            auto_return: false,
            unlimited: true,
            step_deg: 45.0,
            ..ScrollAnimConfig::default()
        };
        let mut s = ScrollSpinner::default();
        s.sync_angle_rad(90.0_f32.to_radians());
        for _ in 0..8 {
            s.impulse(120, &cfg);
        }
        for _ in 0..100 {
            s.step(0.02, &cfg);
        }
        let deg = s.angle_rad().to_degrees();
        assert!((deg - 450.0).abs() < 2.0, "expected ~450 deg, got {deg}");
    }

    #[test]
    fn shortest_arc_return_when_unwind_disabled() {
        let cfg = ScrollAnimConfig {
            auto_return: true,
            unlimited: true,
            unwind_turns: false,
            step_deg: 60.0,
            ..ScrollAnimConfig::default()
        };
        let mut s = ScrollSpinner::default();
        // Accumulate 7 notches = 420 deg -> wrapped shortest arc is +60 deg.
        for _ in 0..7 {
            s.impulse(120, &cfg);
        }
        let a = s.step(0.02, &cfg).to_degrees();
        assert!(
            a.abs() < 180.0,
            "expected shortest-arc wrap within 180 deg, got {a}"
        );
        for _ in 0..100 {
            s.step(0.02, &cfg);
        }
        assert!(s.is_settled());
    }
}
