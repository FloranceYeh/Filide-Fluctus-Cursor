use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::CursorKind;

/// Physical mouse button states sampled in the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ButtonMask {
    pub left: bool,
    pub middle: bool,
    pub right: bool,
}

impl ButtonMask {
    #[inline]
    pub fn any(self) -> bool {
        self.left || self.middle || self.right
    }
}

/// Small immutable frame snapshot produced by the platform input tracker.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CursorSnapshot {
    /// Cursor position in DPI-independent pixels (DIPs).
    pub position: Vec2,
    /// Estimated velocity in DIPs/sec.
    pub velocity: Vec2,
    /// Active cursor role reported by the OS.
    pub kind: CursorKind,
    /// Current button press states.
    pub buttons: ButtonMask,
    /// Accumulated mouse wheel delta since the previous frame (`120` = one notch).
    pub wheel_delta: i32,
    /// Monotonic timestamp in seconds.
    pub timestamp_sec: f64,
}
