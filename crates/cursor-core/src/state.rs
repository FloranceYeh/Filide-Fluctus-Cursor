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

    /// i18n catalog key for this cursor kind's localized display name.
    pub const fn display_name_key(self) -> &'static str {
        match self {
            Self::Normal => "cursor_state.normal",
            Self::Pointer => "cursor_state.pointer",
            Self::Text => "cursor_state.text",
            Self::Progress => "cursor_state.progress",
            Self::Wait => "cursor_state.wait",
            Self::Help => "cursor_state.help",
            Self::NotAllowed => "cursor_state.not_allowed",
            Self::Crosshair => "cursor_state.crosshair",
            Self::Move => "cursor_state.move",
            Self::EwResize => "cursor_state.ew_resize",
            Self::NsResize => "cursor_state.ns_resize",
            Self::NwseResize => "cursor_state.nwse_resize",
            Self::NeswResize => "cursor_state.nesw_resize",
            Self::Alternate => "cursor_state.alternate",
            Self::Pen => "cursor_state.pen",
            Self::Location => "cursor_state.location",
            Self::Person => "cursor_state.person",
            Self::Grab => "cursor_state.grab",
            Self::Grabbing => "cursor_state.grabbing",
            Self::Copy => "cursor_state.copy",
            Self::Alias => "cursor_state.alias",
            Self::ContextMenu => "cursor_state.context_menu",
            Self::VerticalText => "cursor_state.vertical_text",
            Self::Cell => "cursor_state.cell",
            Self::ZoomIn => "cursor_state.zoom_in",
            Self::ZoomOut => "cursor_state.zoom_out",
            Self::ColResize => "cursor_state.col_resize",
            Self::RowResize => "cursor_state.row_resize",
            Self::AllScroll => "cursor_state.all_scroll",
            Self::RightPtr => "cursor_state.right_ptr",
            Self::UnknownCustom => "cursor_state.unknown_custom",
        }
    }

    /// Localized display name using the active UI language.
    pub fn display_name_cur(self) -> &'static str {
        crate::i18n::t(crate::i18n::current_lang(), self.display_name_key())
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
#[path = "tests/state.rs"]
mod tests;
