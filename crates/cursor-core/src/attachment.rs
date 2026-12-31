use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{CursorKind, CursorRig, PackCursor, PackPalette};

pub const ATTACHMENT_PACK_FORMAT_VERSION: u32 = 1;

fn default_schema_version() -> u32 {
    ATTACHMENT_PACK_FORMAT_VERSION
}

fn default_version() -> String {
    "1.0.0".to_owned()
}

fn default_canvas_size() -> f32 {
    32.0
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f32 {
    1.0
}

fn default_clock_format() -> String {
    "HH:MM".to_owned()
}

fn default_clock_font_size() -> f32 {
    10.0
}

/// Font weight used for dynamic attachment text rendered with built-in `FilideFontSC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentTextWeight {
    Regular,
    #[default]
    #[serde(rename = "semibold", alias = "semi_bold")]
    SemiBold,
}

/// Color selector for dynamic attachment text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentTextColor {
    #[default]
    Accent,
    Edge,
    White,
    Black,
    Hex(String),
}

impl AttachmentTextColor {
    /// Resolves to `[r, g, b, a]` using the attachment palette's `accent` and `edge` colors.
    pub fn resolve(&self, accent: [u8; 3], edge: [u8; 3]) -> [u8; 4] {
        match self {
            Self::Accent => [accent[0], accent[1], accent[2], 255],
            Self::Edge => [edge[0], edge[1], edge[2], 255],
            Self::White => [255, 255, 255, 255],
            Self::Black => [20, 20, 24, 255],
            Self::Hex(raw) => {
                parse_hex_color(raw).unwrap_or([accent[0], accent[1], accent[2], 255])
            }
        }
    }
}

fn parse_hex_color(raw: &str) -> Option<[u8; 4]> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some([r, g, b, 255])
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some([r, g, b, a])
        }
        _ => None,
    }
}

/// Optional declarative dynamic widget behavior attached to an [`AttachmentDef`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentDynamic {
    /// Rotates specified `PackShape::part` groups around `pivot` using local system time.
    AnalogClock {
        #[serde(default)]
        smooth_seconds: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hour_part: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minute_part: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second_part: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pivot: Option<[f32; 2]>,
    },
    /// Draws a formatted clock/date string using the built-in `FilideFontSC` typeface.
    DigitalClock {
        #[serde(default = "default_clock_format")]
        format: String,
        #[serde(default)]
        weight: AttachmentTextWeight,
        #[serde(default = "default_clock_font_size")]
        font_size: f32,
        #[serde(default)]
        position: [f32; 2],
        #[serde(default)]
        color: AttachmentTextColor,
        #[serde(default = "default_true")]
        use_24h: bool,
    },
}

impl AttachmentDynamic {
    pub fn validate(&self, id: &str) -> Result<(), String> {
        match self {
            Self::AnalogClock { pivot, .. } => {
                if let Some(p) = pivot {
                    if !p.iter().all(|v| v.is_finite()) {
                        return Err(format!("attachment '{}' dynamic.pivot must be finite", id));
                    }
                }
            }
            Self::DigitalClock {
                format,
                font_size,
                position,
                color,
                ..
            } => {
                if format.trim().is_empty() {
                    return Err(format!(
                        "attachment '{}' dynamic.format must not be empty",
                        id
                    ));
                }
                if !font_size.is_finite() || *font_size < 3.0 || *font_size > 64.0 {
                    return Err(format!(
                        "attachment '{}' dynamic.font_size must be within [3.0, 64.0]",
                        id
                    ));
                }
                if !position.iter().all(|v| v.is_finite()) {
                    return Err(format!(
                        "attachment '{}' dynamic.position must be finite",
                        id
                    ));
                }
                if let AttachmentTextColor::Hex(raw) = color {
                    if parse_hex_color(raw).is_none() {
                        return Err(format!(
                            "attachment '{}' dynamic.color hex '{}' must be #RRGGBB or #RRGGBBAA",
                            id, raw
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Broken-down local wall-clock timestamp used to drive clock widgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalClockTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub subsec: f32,
}

/// Clock hand rotation angles in clockwise degrees from 12 o'clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalogClockAngles {
    pub hour_deg: f32,
    pub minute_deg: f32,
    pub second_deg: f32,
}

pub fn analog_clock_angles(time: LocalClockTime, smooth_seconds: bool) -> AnalogClockAngles {
    let sec = time.second as f32 + if smooth_seconds { time.subsec } else { 0.0 };
    let min = time.minute as f32 + sec / 60.0;
    let hour12 = (time.hour % 12) as f32 + min / 60.0;
    AnalogClockAngles {
        hour_deg: hour12 * 30.0,
        minute_deg: min * 6.0,
        second_deg: sec * 6.0,
    }
}

/// Formats a `DigitalClock` format template (supports `YYYY`, `HH`, `hh`, `MM`, `SS`, `DD`, `MO`, `AP`/`ap`).
/// Note: in `MM/DD` or `MM-DD`, `MM` is interpreted as month; otherwise `MM` is minute.
pub fn format_clock_text(format: &str, use_24h: bool, time: LocalClockTime) -> String {
    let display_hour = if use_24h {
        time.hour
    } else {
        match time.hour % 12 {
            0 => 12,
            h => h,
        }
    };
    let am_pm_upper = if time.hour < 12 { "AM" } else { "PM" };
    let am_pm_lower = if time.hour < 12 { "am" } else { "pm" };

    let mut out = format.to_owned();
    let date_like = out.contains("DD") || out.contains("YYYY") || out.contains("MO");
    out = out.replace("YYYY", &format!("{:04}", time.year));
    out = out.replace("MO", &format!("{:02}", time.month));
    out = out.replace("DD", &format!("{:02}", time.day));
    out = out.replace("HH", &format!("{display_hour:02}"));
    out = out.replace("hh", &format!("{display_hour:02}"));
    if date_like && !out.contains(':') {
        out = out.replace("MM", &format!("{:02}", time.month));
    } else {
        out = out.replace("MM", &format!("{:02}", time.minute));
    }
    out = out.replace("SS", &format!("{:02}", time.second));
    out = out.replace("AP", am_pm_upper);
    out = out.replace("ap", am_pm_lower);
    out
}

/// Pure static asset pack (`*.ffapack`) containing reusable vector attachments.
/// Assignment and motion bindings live in [`AttachmentProfile`] and `Config`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentPack {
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
    pub attachments: Vec<AttachmentDef>,
}

impl AttachmentPack {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|err| format!("failed to read attachment pack '{}': {err}", path.display()))?;
        Self::from_json_str(&raw)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let pack: Self = serde_json::from_str(raw)
            .map_err(|err| format!("invalid attachment pack JSON: {err}"))?;
        pack.validate()?;
        Ok(pack)
    }

    pub fn to_json_string_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("failed to serialize attachment pack: {err}"))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != ATTACHMENT_PACK_FORMAT_VERSION {
            return Err(format!(
                "unsupported attachment pack schema_version {} (expected {})",
                self.schema_version, ATTACHMENT_PACK_FORMAT_VERSION
            ));
        }
        if self.name.trim().is_empty() {
            return Err("attachment pack name must not be empty".to_owned());
        }
        if !self.canvas_size.is_finite() || self.canvas_size <= 0.0 {
            return Err(format!(
                "attachment pack '{}' canvas_size must be a positive finite number",
                self.name
            ));
        }
        if self.attachments.is_empty() {
            return Err(format!(
                "attachment pack '{}' must define at least one attachment",
                self.name
            ));
        }

        let mut seen_ids = BTreeSet::new();
        for def in &self.attachments {
            def.validate()?;
            if !seen_ids.insert(def.id.as_str()) {
                return Err(format!(
                    "attachment pack '{}' has duplicate attachment id '{}'",
                    self.name, def.id
                ));
            }
        }
        Ok(())
    }
}

/// Single vector attachment asset inside an [`AttachmentPack`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachmentDef {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub mount: AttachmentMount,
    /// Reuses `PackCursor` directly for vector shapes, hotspot, rig anchors, and palette tokens.
    pub cursor: PackCursor,
    /// Optional declarative dynamic widget behavior (e.g. analog/digital clock).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<AttachmentDynamic>,
}

impl AttachmentDef {
    pub fn display_name(&self) -> &str {
        if self.label.trim().is_empty() {
            &self.id
        } else {
            &self.label
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("attachment id must not be empty".to_owned());
        }
        self.mount.validate(&self.id)?;
        if let Some(dynamic) = &self.dynamic {
            dynamic.validate(&self.id)?;
        }
        if self.cursor.bitmap.is_none() && self.cursor.shapes.is_empty() && self.dynamic.is_none() {
            return Err(format!(
                "attachment '{}' must define at least one shape, a bitmap, or a dynamic widget",
                self.id
            ));
        }
        Ok(())
    }
}

/// Anchor point on the parent cursor silhouette where the attachment is mounted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AttachmentAnchor {
    #[default]
    Hotspot,
    Center,
    /// Point along the parent spine `H + t * (C - H)`.
    Axis {
        t: f32,
    },
}

/// Coordinate space used to interpret `AttachmentMount::offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentOffsetSpace {
    #[default]
    Screen,
    Cursor,
}

/// Draw order of the attachment relative to the parent cursor silhouette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentLayer {
    Behind,
    #[default]
    Front,
}

/// Mount placement and transform parameters for an attachment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AttachmentMount {
    #[serde(default)]
    pub anchor: AttachmentAnchor,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default)]
    pub offset_space: AttachmentOffsetSpace,
    #[serde(default)]
    pub follow_rotation: bool,
    /// Additional local rotation angle in degrees.
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default)]
    pub layer: AttachmentLayer,
}

impl Default for AttachmentMount {
    fn default() -> Self {
        Self {
            anchor: AttachmentAnchor::Hotspot,
            offset: [0.0, 0.0],
            offset_space: AttachmentOffsetSpace::Screen,
            follow_rotation: false,
            rotation_deg: 0.0,
            scale: 1.0,
            layer: AttachmentLayer::Front,
        }
    }
}

impl AttachmentMount {
    pub fn validate(&self, id: &str) -> Result<(), String> {
        if let AttachmentAnchor::Axis { t } = self.anchor {
            if !t.is_finite() {
                return Err(format!("attachment '{}' mount.anchor.t must be finite", id));
            }
        }
        if !self.offset.iter().all(|v| v.is_finite()) {
            return Err(format!("attachment '{}' mount.offset must be finite", id));
        }
        if !self.rotation_deg.is_finite() {
            return Err(format!(
                "attachment '{}' mount.rotation_deg must be finite",
                id
            ));
        }
        if !self.scale.is_finite() || self.scale <= 0.0 || self.scale > 8.0 {
            return Err(format!(
                "attachment '{}' mount.scale must be within (0.0, 8.0]",
                id
            ));
        }
        Ok(())
    }
}

/// One attachment instance inside an [`AttachmentProfile`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttachmentEntry {
    /// References `AttachmentDef::id` in a loaded `.ffapack`.
    pub attachment_id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub mount: AttachmentMount,
    /// Event/context motion bindings matching `Config::motion_bindings` slot names.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub motion_bindings: BTreeMap<String, String>,
}

/// Reusable named configuration profile containing one or more attachments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttachmentProfile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub entries: Vec<AttachmentEntry>,
}

impl AttachmentProfile {
    pub fn empty_default() -> Self {
        Self {
            id: "default".to_owned(),
            name: "默认配置".to_owned(),
            enabled: true,
            entries: Vec::new(),
        }
    }
}

/// Materialized attachment ready for `SceneAnimator` and `RigVectorRenderer` (single source of truth).
#[derive(Debug, Clone)]
pub struct ResolvedAttachment {
    /// Stable instance key inside a profile (e.g. `"{profile_id}:{idx}:{attachment_id}"`).
    pub instance_id: String,
    pub mount: AttachmentMount,
    pub motion_bindings: BTreeMap<String, String>,
    pub cursor: PackCursor,
    pub palette: PackPalette,
    pub dynamic: Option<AttachmentDynamic>,
}

/// Canonical assignment key for a `CursorKind` inside `Config::attachment_assignments`.
pub fn cursor_kind_assignment_key(kind: CursorKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("{kind:?}").to_lowercase())
}

/// Canonical assignment key for a custom fingerprint hash inside `Config::attachment_assignments`.
pub fn fingerprint_assignment_key(fingerprint: &str) -> String {
    let trimmed = fingerprint.trim();
    if trimmed.starts_with("fp:") {
        trimmed.to_owned()
    } else {
        format!("fp:{trimmed}")
    }
}

/// Loads all enabled external `.ffapack` asset packs from configured file paths.
pub fn load_raw_attachment_packs(paths: &[String]) -> Vec<AttachmentPack> {
    let mut packs = Vec::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(pack) = AttachmentPack::from_file(Path::new(trimmed)) {
            packs.push(pack);
        }
    }
    packs
}

/// Resolves the active [`AttachmentProfile`] for `(kind, fingerprint)`.
/// Precedence: `"fp:<hash>"` > `CursorKind` key > `"default"`.
/// An explicit empty string `""` disables attachments for that target.
pub fn resolve_attachment_profile<'a>(
    profiles: &'a [AttachmentProfile],
    assignments: &BTreeMap<String, String>,
    kind: CursorKind,
    fingerprint: Option<&str>,
) -> Option<&'a AttachmentProfile> {
    let lookup_id = |key: &str| assignments.get(key).map(|s| s.trim());
    let selected_id = fingerprint
        .map(fingerprint_assignment_key)
        .and_then(|k| lookup_id(&k))
        .or_else(|| {
            let k = cursor_kind_assignment_key(kind);
            lookup_id(&k)
        })
        .or_else(|| lookup_id("default"))?;
    if selected_id.is_empty() {
        return None;
    }
    profiles.iter().find(|p| p.id == selected_id && p.enabled)
}

/// Resolves all active vector attachments for `(kind, fingerprint)` from the single source of truth.
pub fn resolve_attachments_for_cursor(
    raw_packs: &[AttachmentPack],
    profiles: &[AttachmentProfile],
    assignments: &BTreeMap<String, String>,
    kind: CursorKind,
    fingerprint: Option<&str>,
) -> Vec<ResolvedAttachment> {
    let Some(profile) = resolve_attachment_profile(profiles, assignments, kind, fingerprint) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, entry) in profile.entries.iter().enumerate() {
        if !entry.enabled {
            continue;
        }
        for pack in raw_packs {
            if let Some(def) = pack
                .attachments
                .iter()
                .find(|a| a.id == entry.attachment_id)
            {
                if def.cursor.bitmap.is_some() {
                    continue;
                }
                let mut bindings = entry.motion_bindings.clone();
                bindings.retain(|_, v| !v.trim().is_empty());
                out.push(ResolvedAttachment {
                    instance_id: format!("{}:{idx}:{}", profile.id, entry.attachment_id),
                    mount: entry.mount,
                    motion_bindings: bindings,
                    cursor: def.cursor.clone(),
                    palette: pack.palette.clone(),
                    dynamic: def.dynamic.clone(),
                });
                break;
            }
        }
    }
    out
}

/// World/pixel placement resolved from a parent cursor's `CursorRig` and transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedAttachmentMount {
    pub position: Vec2,
    pub rotation_rad: f32,
    pub scale: f32,
}

fn rotate_vec2(v: Vec2, angle_rad: f32) -> Vec2 {
    if angle_rad.abs() <= 1e-6 {
        return v;
    }
    let (s, c) = angle_rad.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Resolves an attachment's final pixel anchor position, rotation, and scale
/// relative to the transformed parent cursor.
pub fn resolve_attachment_mount(
    parent_rig: CursorRig,
    mount: &AttachmentMount,
    parent_scale: Vec2,
    parent_angle_rad: f32,
    parent_origin_px: Vec2,
    unit_scale: f32,
) -> ResolvedAttachmentMount {
    let anchor_local = match mount.anchor {
        AttachmentAnchor::Hotspot => parent_rig.hotspot,
        AttachmentAnchor::Center => parent_rig.center,
        AttachmentAnchor::Axis { t } => {
            parent_rig.hotspot + (parent_rig.center - parent_rig.hotspot) * t
        }
    };
    let rel_from_hotspot = (anchor_local - parent_rig.hotspot) * parent_scale;
    let rotated_rel = rotate_vec2(rel_from_hotspot, parent_angle_rad);

    let raw_offset = Vec2::from_array(mount.offset);
    let offset_px = match mount.offset_space {
        AttachmentOffsetSpace::Screen => raw_offset * unit_scale,
        AttachmentOffsetSpace::Cursor => {
            rotate_vec2(raw_offset * parent_scale, parent_angle_rad) * unit_scale
        }
    };

    ResolvedAttachmentMount {
        position: parent_origin_px + rotated_rel * unit_scale + offset_px,
        rotation_rad: (if mount.follow_rotation {
            parent_angle_rad
        } else {
            0.0
        }) + mount.rotation_deg.to_radians(),
        scale: mount.scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_cat_ears_pack_is_valid() -> Result<(), String> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs/cat-ears.ffapack");
        let pack = AttachmentPack::from_file(&path)?;
        assert_eq!(pack.name, "Cat Ears");
        assert_eq!(pack.attachments.len(), 1);
        assert_eq!(pack.attachments[0].id, "floating_cat_ears");
        assert_eq!(pack.attachments[0].cursor.shapes.len(), 4);
        Ok(())
    }

    #[test]
    fn assignment_precedence_respects_fingerprint_over_kind_and_default() {
        let p_default = AttachmentProfile {
            id: "def".to_owned(),
            name: "Default".to_owned(),
            enabled: true,
            entries: vec![],
        };
        let p_text = AttachmentProfile {
            id: "txt".to_owned(),
            name: "Text".to_owned(),
            enabled: true,
            entries: vec![],
        };
        let p_fp = AttachmentProfile {
            id: "fp_one".to_owned(),
            name: "FP".to_owned(),
            enabled: true,
            entries: vec![],
        };
        let profiles = [p_default, p_text, p_fp];
        let mut assignments = BTreeMap::new();
        assignments.insert("default".to_owned(), "def".to_owned());
        assignments.insert("text".to_owned(), "txt".to_owned());
        assignments.insert("fp:abc123".to_owned(), "fp_one".to_owned());

        assert_eq!(
            resolve_attachment_profile(&profiles, &assignments, CursorKind::Normal, None)
                .map(|p| p.id.as_str()),
            Some("def")
        );
        assert_eq!(
            resolve_attachment_profile(&profiles, &assignments, CursorKind::Text, None)
                .map(|p| p.id.as_str()),
            Some("txt")
        );
        assert_eq!(
            resolve_attachment_profile(&profiles, &assignments, CursorKind::Text, Some("abc123"))
                .map(|p| p.id.as_str()),
            Some("fp_one")
        );
    }

    #[test]
    fn resolves_axis_anchor_and_rotation_space() {
        let rig = CursorRig::new(Vec2::new(4.0, 4.0), Vec2::new(14.0, 24.0));
        let mount = AttachmentMount {
            anchor: AttachmentAnchor::Axis { t: 0.5 },
            offset: [10.0, 0.0],
            offset_space: AttachmentOffsetSpace::Cursor,
            follow_rotation: true,
            rotation_deg: 15.0,
            scale: 0.75,
            layer: AttachmentLayer::Behind,
        };
        let resolved = resolve_attachment_mount(
            rig,
            &mount,
            Vec2::ONE,
            std::f32::consts::FRAC_PI_2,
            Vec2::new(100.0, 100.0),
            2.0,
        );
        assert!((resolved.position.x - 80.0).abs() < 1e-3);
        assert!((resolved.position.y - 130.0).abs() < 1e-3);
        assert!(
            (resolved.rotation_rad - (std::f32::consts::FRAC_PI_2 + 15.0_f32.to_radians())).abs()
                < 1e-4
        );
    }

    #[test]
    fn computes_analog_clock_angles_and_formats_digital_clock() {
        let t = LocalClockTime {
            year: 2026,
            month: 12,
            day: 31,
            hour: 15,
            minute: 30,
            second: 45,
            subsec: 0.5,
        };
        let snapped = analog_clock_angles(t, false);
        assert!((snapped.second_deg - 270.0).abs() < 1e-3);
        assert!((snapped.minute_deg - 184.5).abs() < 1e-3);
        assert!((snapped.hour_deg - 105.375).abs() < 1e-3);

        let smooth = analog_clock_angles(t, true);
        assert!((smooth.second_deg - 273.0).abs() < 1e-3);

        assert_eq!(format_clock_text("HH:MM", true, t), "15:30");
        assert_eq!(format_clock_text("HH:MM:SS", true, t), "15:30:45");
        assert_eq!(format_clock_text("hh:MM AP", false, t), "03:30 PM");
        assert_eq!(format_clock_text("MM/DD", true, t), "12/31");
    }

    #[test]
    fn parses_dynamic_clock_attachment_pack_json() {
        let json = r#"{
            "schema_version": 1,
            "name": "Clock Widgets",
            "attachments": [
                {
                    "id": "digital",
                    "label": "数字时钟",
                    "cursor": { "hotspot": [16, 16], "shapes": [] },
                    "dynamic": {
                        "kind": "digital_clock",
                        "format": "HH:MM",
                        "weight": "semibold",
                        "font_size": 9.5,
                        "position": [16, 16],
                        "color": "accent"
                    }
                }
            ]
        }"#;
        let pack = AttachmentPack::from_json_str(json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pack.attachments.len(), 1);
        assert!(matches!(
            pack.attachments[0].dynamic,
            Some(AttachmentDynamic::DigitalClock { .. })
        ));

        let sample = include_str!("../../../assets/packs/clock-widgets.ffapack");
        let sample_pack = AttachmentPack::from_json_str(sample).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(sample_pack.attachments.len(), 2);
    }
}
