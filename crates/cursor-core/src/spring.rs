/// Exact state transition for x'' + 2*z*w*x' + w^2*x = 0, relative to equilibrium.
/// Evaluate the coefficients once for both axes. Separate real roots avoid cosh overflow
/// when an overdamped spring resumes after a long sleep.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SpringStep {
    pub position: f32,
    pub cross: f32,
    pub acceleration: f32,
    pub velocity: f32,
}

impl SpringStep {
    pub fn new(dt: f32, omega: f32, damping: f32) -> Self {
        let t = f64::from(dt);
        let w = f64::from(omega);
        let decay = f64::from(damping) * w;
        let freq = (w * w - decay * decay).abs().sqrt();
        let (cos, cross) = if damping > 1.0 {
            let slow = ((-decay + freq) * t).exp();
            let fast = ((-decay - freq) * t).exp();
            ((slow + fast) * 0.5, (slow - fast) * 0.5 / freq)
        } else {
            let envelope = (-decay * t).exp();
            if damping == 1.0 {
                (envelope, envelope * t)
            } else {
                let (sin, cos) = (freq * t).sin_cos();
                (envelope * cos, envelope * sin / freq)
            }
        };
        Self {
            position: (cos + decay * cross) as f32,
            cross: cross as f32,
            acceleration: (-w * w * cross) as f32,
            velocity: (cos - decay * cross) as f32,
        }
    }

    pub fn advance(self, offset: f32, velocity: f32) -> (f32, f32) {
        (
            self.position * offset + self.cross * velocity,
            self.acceleration * offset + self.velocity * velocity,
        )
    }
}

/// Damped 1D spring for click compression and rebound animations.
#[derive(Debug, Clone, Copy)]
pub struct Spring1D {
    pub value: f32,
    pub velocity: f32,
}

impl Default for Spring1D {
    fn default() -> Self {
        Self {
            value: 0.0,
            velocity: 0.0,
        }
    }
}

impl Spring1D {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
        }
    }

    pub fn reset(&mut self, value: f32) {
        self.value = value;
        self.velocity = 0.0;
    }

    /// Advances the spring toward `target`.
    /// `omega` is angular frequency (rad/s); `damping` is the damping ratio (1.0 = critical).
    pub fn step(&mut self, target: f32, dt: f32, omega: f32, damping: f32) -> f32 {
        if dt <= 0.0 || !dt.is_finite() || (self.value == target && self.velocity == 0.0) {
            return self.value;
        }
        let step = SpringStep::new(dt, omega.clamp(1.0, 60.0), damping.clamp(0.1, 2.0));
        let (offset, velocity) = step.advance(self.value - target, self.velocity);
        self.value = target + offset;
        self.velocity = velocity;
        self.value
    }

    pub fn is_settled(&self, target: f32, epsilon: f32) -> bool {
        (self.value - target).abs() <= epsilon && self.velocity.abs() <= epsilon * 2.0
    }
}

#[cfg(test)]
#[path = "tests/spring.rs"]
mod tests;
