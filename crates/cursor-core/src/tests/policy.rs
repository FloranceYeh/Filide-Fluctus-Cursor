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
fn hidden_cursor_hides_overlay_and_pause_keeps_fallback_priority() {
    let hidden = VisibilityContext {
        animation_enabled: true,
        cursor_hidden: true,
        ..Default::default()
    };
    assert_eq!(resolve_display_mode(hidden), CursorDisplayMode::Hidden);

    let paused = VisibilityContext {
        animation_enabled: false,
        cursor_hidden: true,
        ..Default::default()
    };
    assert_eq!(
        resolve_display_mode(paused),
        CursorDisplayMode::StaticFallback
    );
}

#[test]
fn remote_static_fallback_yields_to_static_cursor() {
    let ctx = VisibilityContext {
        animation_enabled: true,
        remote_static_fallback: true,
        ..Default::default()
    };
    assert_eq!(resolve_display_mode(ctx), CursorDisplayMode::StaticFallback);
}
