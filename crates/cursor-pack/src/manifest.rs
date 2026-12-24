use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use cursor_core::{CursorKind, ThemeVariant};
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

/// Raw schema used directly by https://github.com/FloranceYeh/Filide-Cursor (`manifest.json`).
#[derive(Debug, Deserialize)]
struct FilideManifestRaw {
    name: String,
    version: String,
    cursors: Vec<FilideCursorItem>,
}

#[derive(Debug, Deserialize)]
struct FilideCursorItem {
    id: String,
    hotspot: [f32; 2],
}

fn map_filide_id(id: &str) -> Option<CursorKind> {
    match id {
        "normal" => Some(CursorKind::Normal),
        "pointer" => Some(CursorKind::Pointer),
        "text" => Some(CursorKind::Text),
        "progress" => Some(CursorKind::Progress),
        "wait" => Some(CursorKind::Wait),
        "help" => Some(CursorKind::Help),
        "not-allowed" => Some(CursorKind::NotAllowed),
        "crosshair" => Some(CursorKind::Crosshair),
        "move" => Some(CursorKind::Move),
        "ew-resize" => Some(CursorKind::EwResize),
        "ns-resize" => Some(CursorKind::NsResize),
        "nwse-resize" => Some(CursorKind::NwseResize),
        "nesw-resize" => Some(CursorKind::NeswResize),
        _ => None,
    }
}

impl PackManifest {
    /// Loads either the generic `PackManifest` format or the native `Filide-Cursor`
    /// `manifest.json` format (resolving SVG paths under `svg/{light|dark}/{id}.svg`).
    pub fn load_for_theme(path: impl AsRef<Path>, theme: ThemeVariant) -> Result<Self, PackError> {
        let raw = fs::read_to_string(path)?;
        let value: serde_json::Value = serde_json::from_str(&raw)?;

        if value.get("cursors").is_some_and(|v| v.is_array()) {
            let filide: FilideManifestRaw = serde_json::from_value(value)?;
            let theme_dir = match theme {
                ThemeVariant::Light => "light",
                ThemeVariant::Dark => "dark",
            };
            let mut cursors = BTreeMap::new();
            for item in filide.cursors {
                if let Some(kind) = map_filide_id(&item.id) {
                    cursors.insert(
                        kind,
                        CursorEntry {
                            file: format!("svg/{theme_dir}/{}.svg", item.id),
                            hotspot_x: item.hotspot[0],
                            hotspot_y: item.hotspot[1],
                            canvas_size: 32.0,
                        },
                    );
                }
            }
            return Ok(Self {
                name: filide.name,
                version: filide.version,
                cursors,
            });
        }

        Ok(serde_json::from_value(value)?)
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self, PackError> {
        Self::load_for_theme(path, ThemeVariant::Light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filide_cursor_manifest_schema() -> Result<(), PackError> {
        let raw = r#"{
            "name": "FIlide Cursor",
            "version": "1.0.0",
            "cursors": [
                { "id": "normal", "hotspot": [10, 7] },
                { "id": "pointer", "hotspot": [14, 6] },
                { "id": "text", "hotspot": [16, 16] }
            ]
        }"#;
        let dir = std::env::temp_dir().join("ffc_manifest_test.json");
        fs::write(&dir, raw)?;
        let manifest = PackManifest::load_for_theme(&dir, ThemeVariant::Dark)?;
        let _ = fs::remove_file(&dir);

        assert_eq!(manifest.name, "FIlide Cursor");
        if let Some(normal) = manifest.cursors.get(&CursorKind::Normal) {
            assert_eq!(normal.file, "svg/dark/normal.svg");
            assert_eq!(normal.hotspot_x, 10.0);
            assert_eq!(normal.hotspot_y, 7.0);
        } else {
            return Err(PackError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "normal cursor missing",
            )));
        }
        Ok(())
    }
}
