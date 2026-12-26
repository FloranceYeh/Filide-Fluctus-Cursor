use std::collections::VecDeque;

use glam::Vec2;

/// Detects rapid back-and-forth pointer shaking to temporarily scale up the cursor.
#[derive(Debug, Clone)]
pub struct PointerFinder {
    window_sec: f64,
    required_reversals: usize,
    last_pos: Option<Vec2>,
    last_dir_x: i8,
    reversals: VecDeque<f64>,
    scale: f32,
}

impl Default for PointerFinder {
    fn default() -> Self {
        Self::new(0.56, 4)
    }
}

impl PointerFinder {
    pub fn new(window_sec: f64, required_reversals: usize) -> Self {
        Self {
            window_sec: window_sec.max(0.2),
            required_reversals: required_reversals.max(2),
            last_pos: None,
            last_dir_x: 0,
            reversals: VecDeque::new(),
            scale: 1.0,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn interrupt(&mut self) {
        self.reversals.clear();
        self.last_dir_x = 0;
        self.scale = 1.0;
    }

    pub fn is_triggered(&self) -> bool {
        self.reversals.len() >= self.required_reversals
    }

    pub fn update(&mut self, pos: Vec2, now_sec: f64, max_scale: f32, enabled: bool) -> f32 {
        self.update_with_sensitivity(pos, now_sec, max_scale, 1.0, enabled)
    }

    pub fn update_with_sensitivity(
        &mut self,
        pos: Vec2,
        now_sec: f64,
        max_scale: f32,
        sensitivity: f32,
        enabled: bool,
    ) -> f32 {
        if !enabled {
            self.interrupt();
            return 1.0;
        }

        while let Some(&ts) = self.reversals.front() {
            if now_sec - ts > self.window_sec {
                self.reversals.pop_front();
            } else {
                break;
            }
        }

        let min_dx = (8.0 / sensitivity.clamp(0.5, 2.0)).max(2.0);
        if let Some(prev) = self.last_pos {
            let delta = pos - prev;
            // Ignore mostly-circular or slow vertical drifts.
            if delta.x.abs() > min_dx && delta.x.abs() > delta.y.abs() * 1.1 {
                let dir_x = if delta.x > 0.0 { 1 } else { -1 };
                if self.last_dir_x != 0 && dir_x != self.last_dir_x {
                    self.reversals.push_back(now_sec);
                }
                self.last_dir_x = dir_x;
            }
        }
        self.last_pos = Some(pos);

        let target = if self.reversals.len() >= self.required_reversals {
            max_scale.clamp(1.0, 7.0)
        } else {
            1.0
        };
        self.scale += (target - self.scale) * 0.25;
        if (self.scale - 1.0).abs() < 0.01 && target == 1.0 {
            self.scale = 1.0;
        }
        self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shake_triggers_magnification() {
        let mut finder = PointerFinder::new(0.56, 4);
        let xs = [0.0, 100.0, 0.0, 100.0, 0.0, 100.0];
        for (i, x) in xs.into_iter().enumerate() {
            finder.update(Vec2::new(x, 0.0), i as f64 * 0.08, 4.0, true);
        }
        assert!(finder.scale() > 1.2);
    }

    #[test]
    fn sensitivity_scales_trigger_threshold() {
        let xs = [0.0, 10.0, 0.0, 10.0, 0.0, 10.0];
        let mut low = PointerFinder::new(0.56, 4);
        let mut high = PointerFinder::new(0.56, 4);
        for (i, x) in xs.into_iter().enumerate() {
            let t = i as f64 * 0.08;
            low.update_with_sensitivity(Vec2::new(x, 0.0), t, 4.0, 0.5, true);
            high.update_with_sensitivity(Vec2::new(x, 0.0), t, 4.0, 2.0, true);
        }
        assert!(!low.is_triggered());
        assert!(high.is_triggered());
    }
}
