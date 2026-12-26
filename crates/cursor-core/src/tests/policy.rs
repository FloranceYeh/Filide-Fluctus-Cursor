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
