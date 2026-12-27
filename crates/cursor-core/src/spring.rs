/// Bound the semi-implicit Euler step for slow or irregular frame intervals.
pub(crate) fn spring_substeps(dt: f32, omega: f32) -> (u32, f32) {
    let max_step = (1.0_f32 / 120.0).min(0.4 / omega);
    let steps = (dt / max_step).ceil().max(1.0) as u32;
    (steps, dt / steps as f32)
}

/// Critically- or under-damped 1D spring for click compression and rebound animations.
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
        let clamped_dt = dt.clamp(0.0, 0.05);
        if clamped_dt <= 0.0 {
            return self.value;
        }
        let w = omega.clamp(1.0, 60.0);
        let z = damping.clamp(0.1, 2.0);
        let (steps, h) = spring_substeps(clamped_dt, w);
        for _ in 0..steps {
            let accel = (target - self.value) * (w * w) - self.velocity * (2.0 * z * w);
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        self.value
    }

    pub fn is_settled(&self, target: f32, epsilon: f32) -> bool {
        (self.value - target).abs() <= epsilon && self.velocity.abs() <= epsilon * 2.0
    }
}

#[cfg(test)]
#[path = "tests/spring.rs"]
mod tests;
