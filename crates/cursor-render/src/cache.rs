use std::collections::HashMap;

use cursor_core::CursorKind;

/// Tracks cached GPU/vector resources keyed by cursor role.
#[derive(Debug, Default)]
pub struct GeometryCache {
    loaded_roles: HashMap<CursorKind, u64>,
}

impl GeometryCache {
    pub fn mark_loaded(&mut self, kind: CursorKind, revision: u64) {
        self.loaded_roles.insert(kind, revision);
    }

    pub fn is_loaded(&self, kind: CursorKind) -> bool {
        self.loaded_roles.contains_key(&kind)
    }

    pub fn clear(&mut self) {
        self.loaded_roles.clear();
    }
}
