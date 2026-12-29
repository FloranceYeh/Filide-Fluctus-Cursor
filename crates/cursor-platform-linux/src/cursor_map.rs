//! Mapping from XCursor / CSS / Freedesktop cursor names to semantic `CursorKind`.

use cursor_core::CursorKind;

/// Maps an X11/XCursor atom name to its corresponding [`CursorKind`].
/// Unknown or app-custom names return [`CursorKind::UnknownCustom`] so the
/// runtime yields cleanly to the native cursor.
pub fn cursor_kind_from_x11_name(name: &str) -> CursorKind {
    match name.trim().to_ascii_lowercase().as_str() {
        "default" | "left_ptr" | "arrow" | "top_left_arrow" => CursorKind::Normal,
        "text" | "xterm" | "ibeam" => CursorKind::Text,
        "vertical-text" => CursorKind::VerticalText,
        "pointer" | "hand" | "hand1" | "hand2" | "pointing_hand" => CursorKind::Pointer,
        "wait" | "watch" => CursorKind::Wait,
        "progress" | "left_ptr_watch" | "half-busy" => CursorKind::Progress,
        "help" | "question_arrow" | "whats_this" | "left_ptr_help" => CursorKind::Help,
        "crosshair" | "cross" | "tcross" => CursorKind::Crosshair,
        "cell" | "plus" => CursorKind::Cell,
        "not-allowed" | "crossed_circle" | "forbidden" | "circle" | "no-drop" | "dnd-no-drop" => {
            CursorKind::NotAllowed
        }
        "all-scroll" => CursorKind::AllScroll,
        "move" | "fleur" | "size_all" => CursorKind::Move,
        "ew-resize" | "sb_h_double_arrow" | "h_double_arrow" | "size_hor" | "left_side"
        | "right_side" | "w-resize" | "e-resize" => CursorKind::EwResize,
        "col-resize" | "split_h" => CursorKind::ColResize,
        "ns-resize" | "sb_v_double_arrow" | "v_double_arrow" | "size_ver" | "top_side"
        | "bottom_side" | "n-resize" | "s-resize" => CursorKind::NsResize,
        "row-resize" | "split_v" => CursorKind::RowResize,
        "nwse-resize"
        | "nw-resize"
        | "se-resize"
        | "bd_double_arrow"
        | "size_fdiag"
        | "top_left_corner"
        | "bottom_right_corner" => CursorKind::NwseResize,
        "nesw-resize" | "ne-resize" | "sw-resize" | "fd_double_arrow" | "size_bdiag"
        | "top_right_corner" | "bottom_left_corner" => CursorKind::NeswResize,
        "grab" | "openhand" => CursorKind::Grab,
        "grabbing" | "closedhand" | "dnd-move" => CursorKind::Grabbing,
        "copy" | "dnd-copy" => CursorKind::Copy,
        "alias" | "dnd-link" | "link" => CursorKind::Alias,
        "context-menu" => CursorKind::ContextMenu,
        "zoom-in" | "zoom_in" => CursorKind::ZoomIn,
        "zoom-out" | "zoom_out" => CursorKind::ZoomOut,
        "pencil" => CursorKind::Pen,
        _ => CursorKind::UnknownCustom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_standard_xcursor_and_css_names() {
        assert_eq!(cursor_kind_from_x11_name("left_ptr"), CursorKind::Normal);
        assert_eq!(cursor_kind_from_x11_name("xterm"), CursorKind::Text);
        assert_eq!(cursor_kind_from_x11_name("hand2"), CursorKind::Pointer);
        assert_eq!(cursor_kind_from_x11_name("watch"), CursorKind::Wait);
        assert_eq!(
            cursor_kind_from_x11_name("left_ptr_watch"),
            CursorKind::Progress
        );
        assert_eq!(
            cursor_kind_from_x11_name("sb_h_double_arrow"),
            CursorKind::EwResize
        );
        assert_eq!(
            cursor_kind_from_x11_name("col-resize"),
            CursorKind::ColResize
        );
        assert_eq!(
            cursor_kind_from_x11_name("sb_v_double_arrow"),
            CursorKind::NsResize
        );
        assert_eq!(
            cursor_kind_from_x11_name("bd_double_arrow"),
            CursorKind::NwseResize
        );
        assert_eq!(
            cursor_kind_from_x11_name("fd_double_arrow"),
            CursorKind::NeswResize
        );
        assert_eq!(cursor_kind_from_x11_name("openhand"), CursorKind::Grab);
        assert_eq!(
            cursor_kind_from_x11_name("closedhand"),
            CursorKind::Grabbing
        );
        assert_eq!(
            cursor_kind_from_x11_name("my_app_custom_cursor"),
            CursorKind::UnknownCustom
        );
    }
}
