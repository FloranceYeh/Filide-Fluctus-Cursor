use cursor_core::VisibilityContext;

/// Detects Start menu, taskbar, ShellHost quick settings, IME candidate windows,
/// elevated (UIPI) windows, and fullscreen apps so the overlay yields cleanly.
#[derive(Debug, Default)]
pub struct ShellGuard;

impl ShellGuard {
    pub fn new() -> Self {
        Self
    }

    /// TODO(win32): Implement lightweight root-window class + process integrity checks.
    pub fn inspect_under_pointer(&self, animation_enabled: bool) -> VisibilityContext {
        VisibilityContext {
            animation_enabled,
            ..Default::default()
        }
    }
}
