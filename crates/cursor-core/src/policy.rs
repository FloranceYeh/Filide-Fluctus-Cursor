use crate::CursorKind;

/// Environment flags evaluated by the platform shell guard.
#[derive(Debug, Clone, Copy, Default)]
pub struct VisibilityContext {
    pub animation_enabled: bool,
    pub secure_desktop: bool,
    pub protected_shell: bool,
    pub elevated_window: bool,
    pub fullscreen_app: bool,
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
    /// OS cursor is currently hidden (`ShowCursor(FALSE)` or touch suppression);
    /// hide the dynamic overlay without churning the system cursor scheme.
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
    if ctx.secure_desktop || ctx.protected_shell || ctx.elevated_window || ctx.fullscreen_app {
        return CursorDisplayMode::StaticFallback;
    }
    CursorDisplayMode::DynamicOverlay
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_custom_cursor_yields() {
        let ctx = VisibilityContext {
            animation_enabled: true,
            cursor_kind: CursorKind::UnknownCustom,
            ..Default::default()
        };
        assert_eq!(resolve_display_mode(ctx), CursorDisplayMode::YieldToNative);
    }

    #[test]
    fn shell_surface_falls_back_to_static() {
        let ctx = VisibilityContext {
            animation_enabled: true,
            protected_shell: true,
            ..Default::default()
        };
        assert_eq!(resolve_display_mode(ctx), CursorDisplayMode::StaticFallback);
    }

    #[test]
    fn hidden_cursor_hides_overlay() {
        let ctx = VisibilityContext {
            animation_enabled: true,
            cursor_hidden: true,
            ..Default::default()
        };
        assert_eq!(resolve_display_mode(ctx), CursorDisplayMode::Hidden);
    }

    #[test]
    fn paused_overrides_hidden_cursor() {
        let ctx = VisibilityContext {
            animation_enabled: false,
            cursor_hidden: true,
            ..Default::default()
        };
        assert_eq!(resolve_display_mode(ctx), CursorDisplayMode::StaticFallback);
    }
}
