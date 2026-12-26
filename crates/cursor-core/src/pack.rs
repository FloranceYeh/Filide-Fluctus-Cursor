use std::sync::OnceLock;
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
    #[serde(skip)]
    cached_rig: OnceLock<CursorRig>,
}

impl PackCursor {
    /// Computes the cursor's `CursorRig` with 3-tier axis resolution:
    /// 1. Explicit `axis` field when provided and non-zero.
    /// 2. `normalize(center - hotspot)` when the cursor is directional (`|delta| > 1.5`).
    /// 3. 2D PCA principal axis of sampled contour points for centered/symmetric shapes,
    ///    falling back to `Vec2::Y` when isotropic or degenerate.
    pub fn resolved_rig(&self) -> CursorRig {
        *self.cached_rig.get_or_init(|| self.compute_rig())
    }

    fn compute_rig(&self) -> CursorRig {
        let hotspot = Vec2::new(self.hotspot[0], self.hotspot[1]);
        let center = match self.center {
            Some([x, y]) => Vec2::new(x, y),
            None => self.compute_bbox_center().unwrap_or(hotspot),
        };
        let axis = self
            .axis
            .map(|[ax, ay]| Vec2::new(ax, ay))
            .filter(|v| v.length_squared() > 1e-6)
            .map(Vec2::normalize)
            .unwrap_or_else(|| {
                let delta = center - hotspot;
                if delta.length_squared() > 1.5 * 1.5 {
                    delta.normalize()
                } else {
                    self.compute_pca_axis(center)
                        .unwrap_or_else(|| CursorRig::new(hotspot, center).axis)
                }
            });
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

    /// Computes the principal spine direction of the silhouette via 2D PCA on sampled
    /// contour points. Returns `None` when the shape is nearly isotropic (`lambda1 <= 1.15 * lambda2`)
    /// or has insufficient variance.
    fn compute_pca_axis(&self, center: Vec2) -> Option<Vec2> {
        let mut pts = Vec::new();
        for shape in &self.shapes {
            let mut cur = Vec2::ZERO;
            let mut start = Vec2::ZERO;
            fn push_line(pts: &mut Vec<Vec2>, a: Vec2, b: Vec2) {
                let steps = (a.distance(b) / 1.5).ceil().clamp(1.0, 16.0) as usize;
                for i in 0..steps {
                    let t = (i as f32 + 0.5) / steps as f32;
                    pts.push(a.lerp(b, t));
                }
            }
            for cmd in &shape.cmds {
                match *cmd {
                    PackCmd::MoveTo { p } => {
                        cur = Vec2::new(p[0], p[1]);
                        start = cur;
                    }
                    PackCmd::LineTo { p } => {
                        let next = Vec2::new(p[0], p[1]);
                        push_line(&mut pts, cur, next);
                        cur = next;
                    }
                    PackCmd::QuadTo { c, p } => {
                        let c = Vec2::new(c[0], c[1]);
                        let next = Vec2::new(p[0], p[1]);
                        const STEPS: usize = 8;
                        for i in 1..=STEPS {
                            let t = i as f32 / STEPS as f32;
                            let mt = 1.0 - t;
                            pts.push(cur * (mt * mt) + c * (2.0 * mt * t) + next * (t * t));
                        }
                        cur = next;
                    }
                    PackCmd::CubicTo { c1, c2, p } => {
                        let c1 = Vec2::new(c1[0], c1[1]);
                        let c2 = Vec2::new(c2[0], c2[1]);
                        let next = Vec2::new(p[0], p[1]);
                        const STEPS: usize = 8;
                        for i in 1..=STEPS {
                            let t = i as f32 / STEPS as f32;
                            let mt = 1.0 - t;
                            pts.push(
                                cur * (mt * mt * mt)
                                    + c1 * (3.0 * mt * mt * t)
                                    + c2 * (3.0 * mt * t * t)
                                    + next * (t * t * t),
                            );
                        }
                        cur = next;
                    }
                    PackCmd::Close => {
                        if cur.distance_squared(start) > 1e-4 {
                            push_line(&mut pts, cur, start);
                        }
                        cur = start;
                    }
                }
            }
        }
        if pts.len() < 3 {
            return None;
        }
        let n = pts.len() as f32;
        let mut sxx = 0.0f32;
        let mut syy = 0.0f32;
        let mut sxy = 0.0f32;
        for pt in &pts {
            let d = *pt - center;
            sxx += d.x * d.x;
            syy += d.y * d.y;
            sxy += d.x * d.y;
        }
        let cxx = sxx / n;
        let cyy = syy / n;
        let cxy = sxy / n;

        let trace = cxx + cyy;
        if trace < 1e-3 {
            return None;
        }
        let disc = ((cxx - cyy) * (cxx - cyy) + 4.0 * cxy * cxy).sqrt();
        let lambda1 = 0.5 * (trace + disc);
        let lambda2 = (0.5 * (trace - disc)).max(0.0);
        if lambda1 <= lambda2 * 1.15 {
            return None;
        }

        let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
        let mut axis = Vec2::new(theta.cos(), theta.sin());
        // Canonical sign so equivalent symmetric axes stay deterministic (+y preferred, then +x).
        if axis.y < -1e-4 || (axis.y.abs() <= 1e-4 && axis.x < 0.0) {
            axis = -axis;
        }
        Some(axis.normalize())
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

    fn rect_cursor(pts: [[f32; 2]; 4], explicit_axis: Option<[f32; 2]>) -> PackCursor {
        PackCursor {
            hotspot: [16.0, 16.0],
            center: Some([16.0, 16.0]),
            axis: explicit_axis,
            radial: None,
            shapes: vec![PackShape {
                cmds: vec![
                    PackCmd::MoveTo { p: pts[0] },
                    PackCmd::LineTo { p: pts[1] },
                    PackCmd::LineTo { p: pts[2] },
                    PackCmd::LineTo { p: pts[3] },
                    PackCmd::Close,
                ],
                fill: None,
                stroke: None,
                stroke_width: 0.0,
                opacity: 1.0,
                recolorable: true,
                dash: None,
            }],
            cached_rig: OnceLock::new(),
        }
    }

    #[test]
    fn pca_resolves_diagonal_and_horizontal_symmetric_axes() {
        // NW-SE elongated bar centered at (16, 16)
        let nwse = rect_cursor(
            [[8.0, 10.0], [10.0, 8.0], [24.0, 22.0], [22.0, 24.0]],
            None,
        )
        .resolved_rig();
        assert!((nwse.axis.x - nwse.axis.y).abs() < 1e-2, "nwse={:?}", nwse.axis);

        // NE-SW elongated bar centered at (16, 16)
        let nesw = rect_cursor(
            [[22.0, 8.0], [24.0, 10.0], [10.0, 24.0], [8.0, 22.0]],
            None,
        )
        .resolved_rig();
        assert!((nesw.axis.x + nesw.axis.y).abs() < 1e-2, "nesw={:?}", nesw.axis);

        // EW horizontal bar centered at (16, 16)
        let ew = rect_cursor(
            [[6.0, 14.0], [26.0, 14.0], [26.0, 18.0], [6.0, 18.0]],
            None,
        )
        .resolved_rig();
        assert!(ew.axis.x.abs() > 0.99 && ew.axis.y.abs() < 1e-2, "ew={:?}", ew.axis);

        // Isotropic square centered at (16, 16) falls back to vertical
        let iso = rect_cursor(
            [[10.0, 10.0], [22.0, 10.0], [22.0, 22.0], [10.0, 22.0]],
            None,
        )
        .resolved_rig();
        assert!(iso.axis.x.abs() < 1e-2 && iso.axis.y.abs() > 0.99, "iso={:?}", iso.axis);

        // Explicit axis overrides PCA
        let overridden = rect_cursor(
            [[6.0, 14.0], [26.0, 14.0], [26.0, 18.0], [6.0, 18.0]],
            Some([0.0, 1.0]),
        )
        .resolved_rig();
        assert!(overridden.axis.x.abs() < 1e-4 && overridden.axis.y > 0.99);
    }
}
