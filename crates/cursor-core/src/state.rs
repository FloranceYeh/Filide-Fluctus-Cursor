use serde::{Deserialize, Serialize};

/// Semantic cursor roles mapped from OS cursor handles, runtime fingerprints, or cursor pack manifests.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum CursorKind {
    // ── Windows standard / Control Panel slots (17) ─────────────────────────
    #[default]
    Normal,
    Pointer,
    Text,
    Progress,
    Wait,
    Help,
    NotAllowed,
    Crosshair,
    Move,
    EwResize,
    NsResize,
    NwseResize,
    NeswResize,
    Alternate,
    Pen,
    Location,
    Person,
    // ── Reserved extended / app-defined slots (13, recognized via fingerprint/pack) ─
    Grab,
    Grabbing,
    Copy,
    Alias,
    ContextMenu,
    VerticalText,
    Cell,
    ZoomIn,
    ZoomOut,
    ColResize,
    RowResize,
    AllScroll,
    RightPtr,
    /// Unrecognized custom cursor; the engine yields so the app's native cursor stays visible.
    UnknownCustom,
}

impl CursorKind {
    /// The 17 Windows standard / Control Panel cursor roles.
    pub const ALL_STANDARD: [Self; 17] = [
        Self::Normal,
        Self::Pointer,
        Self::Text,
        Self::Progress,
        Self::Wait,
        Self::Help,
        Self::NotAllowed,
        Self::Crosshair,
        Self::Move,
        Self::EwResize,
        Self::NsResize,
        Self::NwseResize,
        Self::NeswResize,
        Self::Alternate,
        Self::Pen,
        Self::Location,
        Self::Person,
    ];

    /// The 13 reserved extended cursor roles (CSS / browser / Explorer / editor cursors).
    pub const ALL_EXTENDED: [Self; 13] = [
        Self::Grab,
        Self::Grabbing,
        Self::Copy,
        Self::Alias,
        Self::ContextMenu,
        Self::VerticalText,
        Self::Cell,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ColResize,
        Self::RowResize,
        Self::AllScroll,
        Self::RightPtr,
    ];

    /// All 30 known semantic cursor roles (standard + extended), excluding `UnknownCustom`.
    pub const ALL_KNOWN: [Self; 30] = [
        Self::Normal,
        Self::Pointer,
        Self::Text,
        Self::Progress,
        Self::Wait,
        Self::Help,
        Self::NotAllowed,
        Self::Crosshair,
        Self::Move,
        Self::EwResize,
        Self::NsResize,
        Self::NwseResize,
        Self::NeswResize,
        Self::Alternate,
        Self::Pen,
        Self::Location,
        Self::Person,
        Self::Grab,
        Self::Grabbing,
        Self::Copy,
        Self::Alias,
        Self::ContextMenu,
        Self::VerticalText,
        Self::Cell,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ColResize,
        Self::RowResize,
        Self::AllScroll,
        Self::RightPtr,
    ];

    /// Canonical kebab-case cursor ID used in `.ffcpack` manifests and fingerprint tables.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Pointer => "pointer",
            Self::Text => "text",
            Self::Progress => "progress",
            Self::Wait => "wait",
            Self::Help => "help",
            Self::NotAllowed => "not-allowed",
            Self::Crosshair => "crosshair",
            Self::Move => "move",
            Self::EwResize => "ew-resize",
            Self::NsResize => "ns-resize",
            Self::NwseResize => "nwse-resize",
            Self::NeswResize => "nesw-resize",
            Self::Alternate => "alternate",
            Self::Pen => "pen",
            Self::Location => "location",
            Self::Person => "person",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::Copy => "copy",
            Self::Alias => "alias",
            Self::ContextMenu => "context-menu",
            Self::VerticalText => "vertical-text",
            Self::Cell => "cell",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
            Self::ColResize => "col-resize",
            Self::RowResize => "row-resize",
            Self::AllScroll => "all-scroll",
            Self::RightPtr => "right-ptr",
            Self::UnknownCustom => "unknown-custom",
        }
    }

    /// Corresponding Windows Control Panel slot name (when one exists).
    pub const fn windows_slot(self) -> Option<&'static str> {
        match self {
            Self::Normal => Some("arrow"),
            Self::Pointer => Some("hand"),
            Self::Text => Some("ibeam"),
            Self::Progress => Some("appstarting"),
            Self::Wait => Some("wait"),
            Self::Help => Some("help"),
            Self::NotAllowed => Some("no"),
            Self::Crosshair => Some("crosshair"),
            Self::Move => Some("sizeall"),
            Self::EwResize => Some("sizewe"),
            Self::NsResize => Some("sizens"),
            Self::NwseResize => Some("sizenwse"),
            Self::NeswResize => Some("sizenesw"),
            Self::Alternate => Some("up"),
            Self::Pen => Some("nwpen"),
            Self::Location => Some("pin"),
            Self::Person => Some("person"),
            _ => None,
        }
    }

    /// Shared Chinese display name for UI labels and pack tooling.
    pub const fn display_name_zh(self) -> &'static str {
        match self {
            Self::Normal => "常规",
            Self::Pointer => "链接",
            Self::Text => "文本",
            Self::Progress => "后台",
            Self::Wait => "等待",
            Self::Help => "帮助",
            Self::NotAllowed => "禁止",
            Self::Crosshair => "十字",
            Self::Move => "移动",
            Self::EwResize => "横向调整",
            Self::NsResize => "纵向调整",
            Self::NwseResize => "左上右下",
            Self::NeswResize => "右上左下",
            Self::Alternate => "备用选择",
            Self::Pen => "笔",
            Self::Location => "位置选择",
            Self::Person => "个人选择",
            Self::Grab => "张开抓手",
            Self::Grabbing => "紧握抓手",
            Self::Copy => "复制",
            Self::Alias => "快捷方式",
            Self::ContextMenu => "右键菜单",
            Self::VerticalText => "竖排文本",
            Self::Cell => "单元格",
            Self::ZoomIn => "放大",
            Self::ZoomOut => "缩小",
            Self::ColResize => "列宽调整",
            Self::RowResize => "行高调整",
            Self::AllScroll => "全向滚动",
            Self::RightPtr => "右向指针",
            Self::UnknownCustom => "自定义",
        }
    }

    /// Parses a canonical `.ffcpack` ID, Windows Control Panel slot name, or common alias.
    pub fn from_id(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
        match normalized.as_str() {
            "normal" | "default" | "arrow" | "left-ptr" => Some(Self::Normal),
            "pointer" | "hand" | "link" => Some(Self::Pointer),
            "text" | "ibeam" => Some(Self::Text),
            "progress" | "appstarting" | "working" => Some(Self::Progress),
            "wait" | "busy" => Some(Self::Wait),
            "help" | "whats-this" => Some(Self::Help),
            "not-allowed" | "no" | "unavailable" | "no-drop" => Some(Self::NotAllowed),
            "crosshair" | "cross" => Some(Self::Crosshair),
            "move" | "sizeall" => Some(Self::Move),
            "ew-resize" | "sizewe" | "w-resize" | "e-resize" => Some(Self::EwResize),
            "ns-resize" | "sizens" | "n-resize" | "s-resize" => Some(Self::NsResize),
            "nwse-resize" | "sizenwse" | "nw-resize" | "se-resize" => Some(Self::NwseResize),
            "nesw-resize" | "sizenesw" | "ne-resize" | "sw-resize" => Some(Self::NeswResize),
            "alternate" | "up" | "uparrow" | "center-ptr" => Some(Self::Alternate),
            "pen" | "nwpen" | "handwriting" => Some(Self::Pen),
            "location" | "pin" => Some(Self::Location),
            "person" => Some(Self::Person),
            "grab" | "openhand" => Some(Self::Grab),
            "grabbing" | "closedhand" | "dnd-move" => Some(Self::Grabbing),
            "copy" | "dnd-copy" => Some(Self::Copy),
            "alias" | "dnd-link" => Some(Self::Alias),
            "context-menu" => Some(Self::ContextMenu),
            "vertical-text" => Some(Self::VerticalText),
            "cell" => Some(Self::Cell),
            "zoom-in" => Some(Self::ZoomIn),
            "zoom-out" => Some(Self::ZoomOut),
            "col-resize" => Some(Self::ColResize),
            "row-resize" => Some(Self::RowResize),
            "all-scroll" => Some(Self::AllScroll),
            "right-ptr" => Some(Self::RightPtr),
            "unknown-custom" => Some(Self::UnknownCustom),
            _ => None,
        }
    }

    /// Returns `true` for the 13 reserved extended (non-Control-Panel) cursor roles.
    #[inline]
    pub const fn is_extended(self) -> bool {
        matches!(
            self,
            Self::Grab
                | Self::Grabbing
                | Self::Copy
                | Self::Alias
                | Self::ContextMenu
                | Self::VerticalText
                | Self::Cell
                | Self::ZoomIn
                | Self::ZoomOut
                | Self::ColResize
                | Self::RowResize
                | Self::AllScroll
                | Self::RightPtr
        )
    }

    /// Returns `true` for window-border and split-pane resize arrows.
    #[inline]
    pub const fn is_resize(self) -> bool {
        matches!(
            self,
            Self::EwResize
                | Self::NsResize
                | Self::NwseResize
                | Self::NeswResize
                | Self::ColResize
                | Self::RowResize
        )
    }

    /// Returns true for radially symmetric shapes that should stretch without rotating.
    #[inline]
    pub const fn is_radial(self) -> bool {
        matches!(self, Self::Wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_ids_round_trip_for_all_known_kinds() {
        for kind in CursorKind::ALL_KNOWN {
            assert_eq!(CursorKind::from_id(kind.id()), Some(kind));
            if let Some(slot) = kind.windows_slot() {
                assert_eq!(CursorKind::from_id(slot), Some(kind));
            }
        }
        assert_eq!(CursorKind::from_id("openhand"), Some(CursorKind::Grab));
        assert_eq!(CursorKind::from_id("closedhand"), Some(CursorKind::Grabbing));
        assert_eq!(CursorKind::from_id("nwpen"), Some(CursorKind::Pen));
        assert_eq!(CursorKind::from_id("nonexistent-cursor"), None);
    }

    #[test]
    fn standard_and_extended_counts_match_all_known() {
        assert_eq!(
            CursorKind::ALL_STANDARD.len() + CursorKind::ALL_EXTENDED.len(),
            CursorKind::ALL_KNOWN.len()
        );
        assert!(CursorKind::ALL_EXTENDED.iter().all(|k| k.is_extended()));
        assert!(CursorKind::ALL_STANDARD.iter().all(|k| !k.is_extended()));
    }
}
