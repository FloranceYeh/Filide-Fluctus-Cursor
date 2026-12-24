use serde::{Deserialize, Serialize};

/// Optional rigging metadata controlling how a cursor icon deforms under motion or clicks.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MotionRig {
    /// Characteristic distance from hotspot to tail in canvas units.
    pub lever_length: f32,
    /// Strength multiplier for anchored inertia lag.
    pub inertia_weight: f32,
    /// Scale multiplier applied on left-button press.
    pub press_scale: f32,
}

impl Default for MotionRig {
    fn default() -> Self {
        Self {
            lever_length: 22.0,
            inertia_weight: 1.0,
            press_scale: 0.92,
        }
    }
}
