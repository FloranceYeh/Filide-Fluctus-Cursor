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
        let accel = (target - self.value) * (w * w) - self.velocity * (2.0 * z * w);
        self.velocity += accel * clamped_dt;
        self.value += self.velocity * clamped_dt;
        self.value
    }

    pub fn is_settled(&self, target: f32, epsilon: f32) -> bool {
        (self.value - target).abs() <= epsilon && self.velocity.abs() <= epsilon * 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring1D::new(0.0);
        for _ in 0..120 {
            s.step(1.0, 1.0 / 120.0, 24.0, 0.86);
        }
        assert!(s.is_settled(1.0, 0.01));
    }
}
