use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use cursor_core::CursorKind;
use serde::{Deserialize, Serialize};

use crate::PackError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorEntry {
    pub file: String,
    pub hotspot_x: f32,
    pub hotspot_y: f32,
    #[serde(default = "default_canvas_size")]
    pub canvas_size: f32,
}

fn default_canvas_size() -> f32 {
    32.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub cursors: BTreeMap<CursorKind, CursorEntry>,
}

impl PackManifest {
    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, PackError> {
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }
}
