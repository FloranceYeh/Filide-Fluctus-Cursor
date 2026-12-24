use cursor_core::CursorSnapshot;

use crate::PlatformError;

/// Samples cursor position, OS cursor kind, and mouse buttons without installing global hooks.
#[derive(Debug, Default)]
pub struct CursorTracker {
    last: Option<CursorSnapshot>,
}

impl CursorTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// TODO(win32): Implement via `GetCursorInfo` + `GetAsyncKeyState`.
    pub fn sample(&mut self, now_sec: f64) -> Result<CursorSnapshot, PlatformError> {
        let mut snap = self.last.unwrap_or_default();
        snap.timestamp_sec = now_sec;
        self.last = Some(snap);
        Ok(snap)
    }
}
