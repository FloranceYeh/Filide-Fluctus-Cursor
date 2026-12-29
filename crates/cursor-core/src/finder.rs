use std::collections::VecDeque;

use glam::Vec2;

/// Detects rapid back-and-forth pointer shaking to temporarily scale up the cursor.
#[derive(Debug, Clone)]
pub struct PointerFinder {
    window_sec: f64,
    required_reversals: usize,
    last_pos: Option<Vec2>,
    last_time: Option<f64>,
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
            last_time: None,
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
        self.last_pos = None;
        self.last_time = None;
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

        let dt = now_sec - self.last_time.unwrap_or(now_sec);
        if dt < 0.0 || dt > self.window_sec {
            self.interrupt();
        }
        self.last_time = Some(now_sec);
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
            // Accumulate sub-threshold samples on high-refresh desktops.
            if delta.abs().max_element() > min_dx {
                self.last_pos = Some(pos);
            }
        } else {
            self.last_pos = Some(pos);
        }

        let target = if self.reversals.len() >= self.required_reversals {
            max_scale.clamp(1.0, 7.0)
        } else {
            1.0
        };
        // Preserve the original 25% response at 60 Hz.
        let blend = 1.0 - 0.75_f32.powf(dt.max(0.0) as f32 * 60.0);
        self.scale += (target - self.scale) * blend;
        if (self.scale - 1.0).abs() < 0.01 && target == 1.0 {
            self.scale = 1.0;
        }
        self.scale
    }
}

#[cfg(test)]
#[path = "tests/finder.rs"]
mod tests;
