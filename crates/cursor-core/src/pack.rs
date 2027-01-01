use std::collections::BTreeMap;
use std::sync::OnceLock;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{CursorKind, CursorRig, ThemeVariant};

/// Native self-contained vector cursor pack format (`*.ffcpack`).
/// Both the built-in Filide Cursor template and user-imported packs share this exact schema.
/// Optional per-language localized metadata at the top level of a `.ffcpack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorPackI18n {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorPack {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ffc_version: Option<String>,
    #[serde(default = "default_canvas_size")]
    pub canvas_size: f32,
    #[serde(default)]
    pub palette: PackPalette,
    #[serde(default)]
    pub cursors: PackThemes,
    /// Optional per-language localized pack name and description.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub i18n: std::collections::BTreeMap<String, CursorPackI18n>,
}

impl CursorPack {
    /// Returns the localized pack name for `lang`, falling back to `self.name`.
    pub fn localized_name(&self, lang: crate::Language) -> &str {
        self.i18n
            .get(lang.code())
            .and_then(|e| e.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }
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

/// Capabilities supported by a cursor pack (derived from its palette and shapes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackCapabilities {
    pub supports_seed: bool,
    pub supports_path_invert: bool,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
        let map = if primary.is_empty() {
            fallback
        } else {
            primary
        };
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rig_anchors: Vec<crate::RigAnchor>,
    /// Optional inline raster bitmap (takes precedence over `shapes`).
    /// Rendered directly at `hotspot` without vector deformation or recoloring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitmap: Option<PackBitmap>,
    #[serde(skip)]
    cached_rig: OnceLock<CursorRig>,
}

impl PackCursor {
    pub fn has_invert_shapes(&self) -> bool {
        self.bitmap.is_none() && self.shapes.iter().any(|shape| !shape.invert.is_none())
    }

    /// Computes the cursor's `CursorRig` with 3-tier axis resolution:
    /// 1. Explicit `axis` field when provided and non-zero.
    /// 2. `normalize(center - hotspot)` when the cursor is directional (`|delta| > 1.5`).
    /// 3. 2D PCA principal axis of sampled contour points for centered/symmetric shapes,
    ///    falling back to `Vec2::Y` when isotropic or degenerate.
    pub fn resolved_rig(&self) -> CursorRig {
        *self.cached_rig.get_or_init(|| self.compute_rig())
    }

    fn compute_rig(&self) -> CursorRig {
        let hotspot = {
            let v = Vec2::new(self.hotspot[0], self.hotspot[1]);
            if v.is_finite() {
                v
            } else {
                Vec2::ZERO
            }
        };
        let center = match self.center {
            Some([x, y]) => {
                let v = Vec2::new(x, y);
                if v.is_finite() {
                    v
                } else {
                    self.compute_bbox_center().unwrap_or(hotspot)
                }
            }
            None => self.compute_bbox_center().unwrap_or(hotspot),
        };
        let axis = self
            .axis
            .map(|[ax, ay]| Vec2::new(ax, ay))
            .filter(|v| v.is_finite() && v.length_squared() > 1e-6)
            .map(Vec2::normalize)
            .unwrap_or_else(|| {
                let delta = center - hotspot;
                if delta.is_finite() && delta.length_squared() > 1.5 * 1.5 {
                    let norm = delta.normalize();
                    if norm.is_finite() {
                        norm
                    } else {
                        Vec2::Y
                    }
                } else {
                    self.compute_pca_axis(center)
                        .unwrap_or_else(|| CursorRig::new(hotspot, center).axis)
                }
            });
        let axis = if axis.is_finite() && axis.length_squared() > 1e-6 {
            axis
        } else {
            Vec2::Y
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
            if !p[0].is_finite() || !p[1].is_finite() {
                return;
            }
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
        let mut found_center = None;
        if found {
            let c = Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
            if c.is_finite() {
                found_center = Some(c);
            }
        }
        found_center
    }

    /// Computes the principal spine direction of the silhouette via 2D PCA on sampled
    /// contour points. Returns `None` when the shape is nearly isotropic (`lambda1 <= 1.15 * lambda2`)
    /// or has insufficient variance.
    fn compute_pca_axis(&self, center: Vec2) -> Option<Vec2> {
        if !center.is_finite() {
            return None;
        }
        let mut pts = Vec::new();
        for shape in &self.shapes {
            let mut cur = Vec2::ZERO;
            let mut start = Vec2::ZERO;
            fn push_line(pts: &mut Vec<Vec2>, a: Vec2, b: Vec2) {
                if !a.is_finite() || !b.is_finite() {
                    return;
                }
                let dist = a.distance(b);
                if !dist.is_finite() {
                    return;
                }
                let steps = (dist / 1.5).ceil().clamp(1.0, 16.0) as usize;
                for i in 0..steps {
                    let t = (i as f32 + 0.5) / steps as f32;
                    let pt = a.lerp(b, t);
                    if pt.is_finite() {
                        pts.push(pt);
                    }
                }
            }
            for cmd in &shape.cmds {
                match *cmd {
                    PackCmd::MoveTo { p } => {
                        let next = Vec2::new(p[0], p[1]);
                        if next.is_finite() {
                            cur = next;
                            start = cur;
                        }
                    }
                    PackCmd::LineTo { p } => {
                        let next = Vec2::new(p[0], p[1]);
                        push_line(&mut pts, cur, next);
                        if next.is_finite() {
                            cur = next;
                        }
                    }
                    PackCmd::QuadTo { c, p } => {
                        let c = Vec2::new(c[0], c[1]);
                        let next = Vec2::new(p[0], p[1]);
                        if cur.is_finite() && c.is_finite() && next.is_finite() {
                            const STEPS: usize = 8;
                            for i in 1..=STEPS {
                                let t = i as f32 / STEPS as f32;
                                let mt = 1.0 - t;
                                let pt = cur * (mt * mt) + c * (2.0 * mt * t) + next * (t * t);
                                if pt.is_finite() {
                                    pts.push(pt);
                                }
                            }
                            cur = next;
                        }
                    }
                    PackCmd::CubicTo { c1, c2, p } => {
                        let c1 = Vec2::new(c1[0], c1[1]);
                        let c2 = Vec2::new(c2[0], c2[1]);
                        let next = Vec2::new(p[0], p[1]);
                        if cur.is_finite() && c1.is_finite() && c2.is_finite() && next.is_finite() {
                            const STEPS: usize = 8;
                            for i in 1..=STEPS {
                                let t = i as f32 / STEPS as f32;
                                let mt = 1.0 - t;
                                let pt = cur * (mt * mt * mt)
                                    + c1 * (3.0 * mt * mt * t)
                                    + c2 * (3.0 * mt * t * t)
                                    + next * (t * t * t);
                                if pt.is_finite() {
                                    pts.push(pt);
                                }
                            }
                            cur = next;
                        }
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
            if !d.is_finite() {
                return None;
            }
            sxx += d.x * d.x;
            syy += d.y * d.y;
            sxy += d.x * d.y;
        }
        let cxx = sxx / n;
        let cyy = syy / n;
        let cxy = sxy / n;

        let trace = cxx + cyy;
        if !trace.is_finite() || trace < 1e-3 {
            return None;
        }
        let diff = cxx - cyy;
        let disc_sq = diff * diff + 4.0 * cxy * cxy;
        if !disc_sq.is_finite() {
            return None;
        }
        let disc = disc_sq.sqrt();
        let lambda1 = 0.5 * (trace + disc);
        let lambda2 = (0.5 * (trace - disc)).max(0.0);
        if !lambda1.is_finite() || !lambda2.is_finite() || lambda1 <= lambda2 * 1.15 {
            return None;
        }

        let theta = 0.5 * (2.0 * cxy).atan2(diff);
        let mut axis = Vec2::new(theta.cos(), theta.sin());
        if !axis.is_finite() || axis.length_squared() <= 1e-6 {
            return None;
        }
        // Canonical sign so equivalent symmetric axes stay deterministic (+y preferred, then +x).
        if axis.y < -1e-4 || (axis.y.abs() <= 1e-4 && axis.x < 0.0) {
            axis = -axis;
        }
        let normalized = axis.normalize();
        normalized.is_finite().then_some(normalized)
    }
}

/// Which part of a `PackShape` opts into per-pixel background inversion
/// on supported backends (currently Windows).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvertTarget {
    #[default]
    None,
    Fill,
    Stroke,
    Both,
}

impl InvertTarget {
    pub fn is_none(&self) -> bool {
        *self == Self::None
    }

    pub fn inverts_fill(self) -> bool {
        matches!(self, Self::Fill | Self::Both)
    }

    pub fn inverts_stroke(self) -> bool {
        matches!(self, Self::Stroke | Self::Both)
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
    #[serde(default, skip_serializing_if = "InvertTarget::is_none")]
    pub invert: InvertTarget,
    /// Optional semantic part label (e.g. `body`, `badge`, `eye_left`, `charm`)
    /// targeted by `.ffmpack` `part_tracks` for localized animations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Optional local pivot `[x, y]` for rotating/scaling this shape as a part.
    /// Falls back to the shape's control-point bounding-box center when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
}

impl PackShape {
    /// Resolves the shape's local pivot, falling back to its control-point bounding-box center.
    pub fn resolved_pivot(&self) -> Vec2 {
        if let Some([x, y]) = self.pivot {
            if x.is_finite() && y.is_finite() {
                return Vec2::new(x, y);
            }
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut include = |x: f32, y: f32| {
            if x.is_finite() && y.is_finite() {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        };
        for &cmd in &self.cmds {
            match cmd {
                PackCmd::MoveTo { p: [x, y] } | PackCmd::LineTo { p: [x, y] } => include(x, y),
                PackCmd::QuadTo {
                    c: [cx, cy],
                    p: [x, y],
                } => {
                    include(cx, cy);
                    include(x, y);
                }
                PackCmd::CubicTo {
                    c1: [c1x, c1y],
                    c2: [c2x, c2y],
                    p: [x, y],
                } => {
                    include(c1x, c1y);
                    include(c2x, c2y);
                    include(x, y);
                }
                PackCmd::Close => {}
            }
        }
        if min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite() {
            Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
        } else {
            Vec2::ZERO
        }
    }
}

/// Optional inline PNG bitmap entry for static `.cur` or frame-based `.ani` compatibility.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackBitmap {
    pub png_base64: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
    #[serde(default)]
    pub pixelated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<PackBitmapFrame>,
}

/// A single frame inside an animated bitmap cursor entry (e.g. converted from `.ani`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackBitmapFrame {
    pub png_base64: String,
    #[serde(default = "default_frame_duration_ms")]
    pub duration_ms: u32,
}

fn default_frame_duration_ms() -> u32 {
    100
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
    pub fn validate(&self) -> Result<(), String> {
        if !self.canvas_size.is_finite() || self.canvas_size <= 0.0 {
            return Err(
                crate::i18n::t_cur("errors.validation.pack.invalid_canvas_size").to_owned(),
            );
        }
        for (theme_name, map) in [("light", &self.cursors.light), ("dark", &self.cursors.dark)] {
            for (kind, cursor) in map {
                if cursor.rig_anchors.len() > crate::rig::MAX_ANCHORS
                    || cursor
                        .rig_anchors
                        .iter()
                        .enumerate()
                        .any(|(i, a)| !a.valid(i, cursor.shapes.len()) || cursor.bitmap.is_some())
                {
                    return Err(crate::i18n::t_cur_fmt(
                        "errors.validation.pack.invalid_rig_anchors",
                        &[("theme", theme_name), ("kind", &format!("{kind:?}"))],
                    ));
                }
                if !cursor.hotspot[0].is_finite() || !cursor.hotspot[1].is_finite() {
                    return Err(format!(
                        "invalid hotspot for {theme_name}.{kind:?}: must be finite"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn from_json_str(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }

    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let pack = Self::from_json_str(&raw).map_err(|err| err.to_string())?;
        pack.validate()?;
        Ok(pack)
    }

    pub fn lookup(&self, theme: ThemeVariant, kind: CursorKind) -> Option<&PackCursor> {
        self.cursors.get(theme, kind)
    }

    pub fn has_invert_shapes(&self) -> bool {
        self.cursors
            .light
            .values()
            .chain(self.cursors.dark.values())
            .any(PackCursor::has_invert_shapes)
    }

    pub fn capabilities(&self) -> PackCapabilities {
        PackCapabilities {
            supports_seed: self.palette.supports_seed,
            supports_path_invert: self.has_invert_shapes(),
        }
    }
}

#[cfg(test)]
#[path = "tests/pack.rs"]
mod tests;
