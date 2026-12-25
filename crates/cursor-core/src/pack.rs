use std::collections::BTreeMap;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{CursorKind, CursorRig, ThemeVariant};

/// Native self-contained vector cursor pack format (`*.ffcpack`).
/// Both the built-in FIlide Cursor template and user-imported packs share this exact schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorPack {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_canvas_size")]
    pub canvas_size: f32,
    #[serde(default)]
    pub palette: PackPalette,
    #[serde(default)]
    pub cursors: PackThemes,
}

fn default_schema_version() -> u32 {
    1
}

fn default_version() -> String {
    "1.0.0".to_owned()
}

fn default_canvas_size() -> f32 {
    32.0
}

fn default_seed() -> [u8; 3] {
    [5, 150, 105]
}

fn default_true() -> bool {
    true
}

fn default_opacity() -> f32 {
    1.0
}

/// Semantic color palette declared by a `.ffcpack` cursor pack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackPalette {
    #[serde(default = "default_true")]
    pub supports_seed: bool,
    #[serde(default = "default_seed")]
    pub default_seed: [u8; 3],
    #[serde(default)]
    pub tokens: BTreeMap<String, PackColorToken>,
}

impl Default for PackPalette {
    fn default() -> Self {
        Self {
            supports_seed: true,
            default_seed: default_seed(),
            tokens: BTreeMap::new(),
        }
    }
}

/// How a named semantic token in a pack resolves under a Material Design 3 seed color.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PackColorToken {
    /// Always resolves to the fixed RGB literal (e.g., pure white surface or warning red).
    Fixed { color: [u8; 3] },
    /// Samples the Material HCT `primary` tonal palette at `tone` (`0..=100`).
    PrimaryTone { tone: u8 },
    /// Samples the Material HCT `secondary` tonal palette at `tone` (`0..=100`).
    SecondaryTone { tone: u8 },
    /// Samples the Material HCT `neutral` tonal palette at `tone` (`0..=100`).
    NeutralTone { tone: u8 },
    /// Resolves to a standard Material Design 3 semantic color role.
    Role { role: MaterialRole },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialRole {
    Primary,
    OnPrimary,
    PrimaryContainer,
    OnPrimaryContainer,
    Secondary,
    Outline,
    OutlineVariant,
    Error,
}

/// Either a named semantic token from `palette.tokens` or a raw `[r, g, b]` color literal.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColorRef {
    Token(String),
    Rgb([u8; 3]),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackThemes {
    #[serde(default)]
    pub light: BTreeMap<CursorKind, PackCursor>,
    #[serde(default)]
    pub dark: BTreeMap<CursorKind, PackCursor>,
}

impl PackThemes {
    pub fn get(&self, theme: ThemeVariant, kind: CursorKind) -> Option<&PackCursor> {
        let map = match theme {
            ThemeVariant::Light => &self.light,
            ThemeVariant::Dark => &self.dark,
        };
        map.get(&kind)
    }

    pub fn insert(&mut self, theme: ThemeVariant, kind: CursorKind, cursor: PackCursor) {
        let map = match theme {
            ThemeVariant::Light => &mut self.light,
            ThemeVariant::Dark => &mut self.dark,
        };
        map.insert(kind, cursor);
    }

    /// Returns the ordered list of cursor kinds defined in the active theme map
    /// (falling back to the opposite theme if the active one is empty).
    pub fn available_kinds(&self, theme: ThemeVariant) -> Vec<CursorKind> {
        let (primary, fallback) = match theme {
            ThemeVariant::Light => (&self.light, &self.dark),
            ThemeVariant::Dark => (&self.dark, &self.light),
        };
        let map = if primary.is_empty() { fallback } else { primary };
        map.keys().copied().collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackCursor {
    pub hotspot: [f32; 2],
    #[serde(default)]
    pub center: Option<[f32; 2]>,
    #[serde(default)]
    pub axis: Option<[f32; 2]>,
    #[serde(default)]
    pub radial: Option<bool>,
    #[serde(default)]
    pub shapes: Vec<PackShape>,
}

impl PackCursor {
    /// Computes the cursor's `CursorRig`, falling back to the path bounding-box centroid
    /// for `center` and `normalize(center - hotspot)` for `axis` when omitted.
    pub fn resolved_rig(&self) -> CursorRig {
        let hotspot = Vec2::new(self.hotspot[0], self.hotspot[1]);
        let center = match self.center {
            Some([x, y]) => Vec2::new(x, y),
            None => self.compute_bbox_center().unwrap_or(hotspot),
        };
        let axis = match self.axis {
            Some([ax, ay]) => {
                let v = Vec2::new(ax, ay);
                if v.length_squared() > 1e-6 {
                    v.normalize()
                } else {
                    CursorRig::new(hotspot, center).axis
                }
            }
            None => CursorRig::new(hotspot, center).axis,
        };
        CursorRig {
            hotspot,
            center,
            axis,
        }
    }

    pub fn is_radial(&self, kind: CursorKind) -> bool {
        self.radial.unwrap_or_else(|| kind.is_radial())
    }

    fn compute_bbox_center(&self) -> Option<Vec2> {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut found = false;
        let mut push = |p: [f32; 2]| {
            min_x = min_x.min(p[0]);
            min_y = min_y.min(p[1]);
            max_x = max_x.max(p[0]);
            max_y = max_y.max(p[1]);
            found = true;
        };
        for shape in &self.shapes {
            for cmd in &shape.cmds {
                match *cmd {
                    PackCmd::MoveTo { p } | PackCmd::LineTo { p } => push(p),
                    PackCmd::QuadTo { c, p } => {
                        push(c);
                        push(p);
                    }
                    PackCmd::CubicTo { c1, c2, p } => {
                        push(c1);
                        push(c2);
                        push(p);
                    }
                    PackCmd::Close => {}
                }
            }
        }
        found.then_some(Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackShape {
    pub cmds: Vec<PackCmd>,
    #[serde(default)]
    pub fill: Option<ColorRef>,
    #[serde(default)]
    pub stroke: Option<ColorRef>,
    #[serde(default)]
    pub stroke_width: f32,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    #[serde(default = "default_true")]
    pub recolorable: bool,
    #[serde(default)]
    pub dash: Option<PackDash>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PackDash {
    pub on: f32,
    pub off: f32,
    pub period_sec: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum PackCmd {
    #[serde(rename = "M")]
    MoveTo { p: [f32; 2] },
    #[serde(rename = "L")]
    LineTo { p: [f32; 2] },
    #[serde(rename = "Q")]
    QuadTo { c: [f32; 2], p: [f32; 2] },
    #[serde(rename = "C")]
    CubicTo {
        c1: [f32; 2],
        c2: [f32; 2],
        p: [f32; 2],
    },
    #[serde(rename = "Z")]
    Close,
}

impl CursorPack {
    pub fn from_json_str(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }

    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        Self::from_json_str(&raw).map_err(|err| err.to_string())
    }

    pub fn lookup(&self, theme: ThemeVariant, kind: CursorKind) -> Option<&PackCursor> {
        self.cursors.get(theme, kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::expect_used)]
    fn pack_cursor_computes_center_and_axis_when_omitted() {
        let raw = r#"{
            "name": "Test Pack",
            "palette": {
                "supports_seed": true,
                "default_seed": [5, 150, 105],
                "tokens": {
                    "accent": { "mode": "role", "role": "primary" },
                    "danger": { "mode": "fixed", "color": [239, 68, 68] }
                }
            },
            "cursors": {
                "light": {
                    "normal": {
                        "hotspot": [0.0, 0.0],
                        "shapes": [{
                            "fill": "accent",
                            "stroke": [15, 30, 50],
                            "cmds": [
                                {"op": "M", "p": [0.0, 0.0]},
                                {"op": "L", "p": [10.0, 0.0]},
                                {"op": "L", "p": [10.0, 20.0]},
                                {"op": "Z"}
                            ]
                        }]
                    }
                }
            }
        }"#;
        let pack = CursorPack::from_json_str(raw).expect("valid pack json");
        let cur = pack
            .lookup(ThemeVariant::Light, CursorKind::Normal)
            .expect("normal cursor present");
        let rig = cur.resolved_rig();
        assert!((rig.center.x - 5.0).abs() < 1e-4);
        assert!((rig.center.y - 10.0).abs() < 1e-4);
        assert!(rig.axis.length() > 0.99);
        assert!(matches!(
            cur.shapes[0].fill,
            Some(ColorRef::Token(ref name)) if name == "accent"
        ));
    }
}
