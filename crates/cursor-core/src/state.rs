use serde::{Deserialize, Serialize};

/// Semantic cursor roles mapped from OS cursor handles or cursor pack manifests.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum CursorKind {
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
    UnknownCustom,
}

impl CursorKind {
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

    /// Returns true for radially symmetric shapes that should stretch without rotating.
    #[inline]
    /// Returns `true` for the four directional window-resize arrows.
    pub fn is_resize(self) -> bool {
        matches!(
            self,
            Self::EwResize | Self::NsResize | Self::NwseResize | Self::NeswResize
        )
    }

    pub fn is_radial(self) -> bool {
        matches!(self, Self::Wait)
    }
}
