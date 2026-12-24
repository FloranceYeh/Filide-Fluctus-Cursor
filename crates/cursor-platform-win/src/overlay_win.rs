use crate::PlatformError;

/// Click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE`) topmost overlay window.
#[derive(Debug)]
pub struct OverlayWindow {
    width_px: u32,
    height_px: u32,
}

impl OverlayWindow {
    pub fn new(width_px: u32, height_px: u32) -> Result<Self, PlatformError> {
        Ok(Self { width_px, height_px })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    /// TODO(win32): Move window with `SetWindowPos(..., HWND_TOPMOST, ..., SWP_NOACTIVATE)`.
    pub fn reposition(&self, _x: i32, _y: i32) -> Result<(), PlatformError> {
        Ok(())
    }
}
