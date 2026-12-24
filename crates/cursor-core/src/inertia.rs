use glam::Vec2;

/// Anchored second-order lag inertia that keeps the hotspot fixed while trailing the body.
#[derive(Debug, Clone, Copy, Default)]
pub struct VisualInertia {
    amount: Vec2,
    velocity: Vec2,
}

impl VisualInertia {
    pub fn amount(&self) -> Vec2 {
        self.amount
    }

    pub fn reset(&mut self) {
        self.amount = Vec2::ZERO;
        self.velocity = Vec2::ZERO;
    }

    pub fn is_settled(&self, epsilon: f32) -> bool {
        self.amount.length_squared() < epsilon * epsilon && self.velocity.length_squared() < 0.002
    }

    pub fn step(&mut self, pointer_velocity: Vec2, dt: f32, response_speed: f32) -> Vec2 {
        self.step_tuned(pointer_velocity, dt, response_speed, 0.68)
    }

    pub fn step_tuned(
        &mut self,
        pointer_velocity: Vec2,
        dt: f32,
        response_speed: f32,
        damping_ratio: f32,
    ) -> Vec2 {
        let delta = dt.clamp(0.0, 0.05);
        if delta <= 0.0 {
            return self.amount;
        }

        let speed = pointer_velocity.length();
        let target = if speed < 1.0 {
            Vec2::ZERO
        } else {
            -pointer_velocity.normalize() * (speed / 900.0).clamp(0.0, 1.0)
        };

        let omega = response_speed.clamp(1.0, 38.0);
        let damping = damping_ratio.clamp(0.28, 1.2);
        let accel =
            (target - self.amount) * (omega * omega) - self.velocity * (2.0 * damping * omega);
        self.velocity += accel * delta;
        self.amount += self.velocity * delta;

        let len = self.amount.length();
        if len > 1.35 {
            self.amount = self.amount.normalize() * 1.35;
            self.velocity *= 0.7;
        }
        self.amount
    }

    /// Converts normalized lag vector into pixel drag offset anchored at the hotspot.
    pub fn resolve_drag_offset(&self, strength: f32, max_drag_px: f32) -> Vec2 {
        let amount = self.amount.length();
        let norm_strength = (strength / 1.5).clamp(0.0, 5.0 / 1.5);
        if amount < 1e-6 || norm_strength < 1e-6 {
            return Vec2::ZERO;
        }
        let px = amount.clamp(0.0, 1.0) * norm_strength.sqrt() * max_drag_px.clamp(0.0, 24.0);
        self.amount.normalize() * px
    }

    /// Applies anti-collapse vertex deformation keeping `anchor` strictly fixed.
    pub fn apply_anchored_drag(
        point: Vec2,
        anchor: Vec2,
        drag_offset: Vec2,
        lever_length: f32,
    ) -> Vec2 {
        let local = point - anchor;
        let distance = local.length();
        if distance < 1e-4 || drag_offset.length_squared() < 1e-6 {
            return point;
        }

        let norm_dist = (distance / lever_length.max(1.0)).clamp(0.0, 1.35);
        let leverage = norm_dist.powf(0.9);
        let displaced = local + drag_offset * leverage;

        // Prevent tail vertices from flipping past the hotspot or collapsing to zero thickness.
        let rest_dir = local / distance;
        let along = displaced.dot(rest_dir).max(distance * 0.48);
        let perp = displaced - displaced.dot(rest_dir) * rest_dir;

        anchor + rest_dir * along + perp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotspot_remains_fixed() {
        let anchor = Vec2::new(9.2, 5.4);
        let out = VisualInertia::apply_anchored_drag(anchor, anchor, Vec2::new(10.0, -5.0), 22.0);
        assert_eq!(out, anchor);
    }

    #[test]
    fn tail_cannot_collapse_past_hotspot() {
        let anchor = Vec2::ZERO;
        let tail = Vec2::new(0.0, 20.0);
        let out = VisualInertia::apply_anchored_drag(tail, anchor, Vec2::new(0.0, -40.0), 20.0);
        assert!(out.y >= 20.0 * 0.48 - 1e-4);
    }
}
