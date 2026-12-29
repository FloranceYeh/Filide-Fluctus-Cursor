use crate::CursorKind;

/// Environment flags evaluated by the platform shell guard.
#[derive(Debug, Clone, Copy, Default)]
pub struct VisibilityContext {
    pub animation_enabled: bool,
    pub secure_desktop: bool,
    pub protected_shell: bool,
    pub elevated_window: bool,
    pub fullscreen_app: bool,
    pub remote_static_fallback: bool,
    pub cursor_hidden: bool,
    pub cursor_kind: CursorKind,
}

/// How the overlay and system cursor should behave right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorDisplayMode {
    /// Hide standard OS cursor and render dynamic overlay.
    DynamicOverlay,
    /// Restore/use DPI-matched static fallback system cursor.
    StaticFallback,
    /// Yield completely so the app's own custom tool cursor remains visible.
    YieldToNative,
    /// The OS has hidden its cursor, so keep the overlay hidden without changing the cursor scheme.
    Hidden,
}

pub fn resolve_display_mode(ctx: VisibilityContext) -> CursorDisplayMode {
    if !ctx.animation_enabled {
        return CursorDisplayMode::StaticFallback;
    }
    if ctx.cursor_hidden {
        return CursorDisplayMode::Hidden;
    }
    if ctx.cursor_kind == CursorKind::UnknownCustom {
        return CursorDisplayMode::YieldToNative;
    }
    if ctx.secure_desktop
        || ctx.protected_shell
        || ctx.elevated_window
        || ctx.fullscreen_app
        || ctx.remote_static_fallback
    {
        return CursorDisplayMode::StaticFallback;
    }
    CursorDisplayMode::DynamicOverlay
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
