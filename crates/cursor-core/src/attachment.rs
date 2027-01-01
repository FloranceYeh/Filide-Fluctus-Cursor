use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    AttachmentSignalConfig, CursorKind, CursorRig, MountSignalDelta, PackCursor, PackPalette,
    SignalInterest, SystemSignalSnapshot,
};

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

/// Pure static asset pack (`*.ffapack`) containing reusable vector attachments.
/// Assignment and motion bindings live in [`AttachmentProfile`] and `Config`.
/// Optional localized label for a single attachment entry inside a `.ffapack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentI18n {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Optional per-language localization table at the top level of a `.ffapack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentPackI18n {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub attachments: std::collections::BTreeMap<String, AttachmentI18n>,
}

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
    /// Optional per-language localized pack name and attachment labels.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub i18n: std::collections::BTreeMap<String, AttachmentPackI18n>,
}

impl AttachmentPack {
    /// Returns the localized pack name for `lang`, falling back to `self.name`.
    pub fn localized_name(&self, lang: crate::Language) -> &str {
        self.i18n
            .get(lang.code())
            .and_then(|e| e.name.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }

    /// Returns the localized label for `att` in `lang`, falling back to `att.display_name()`.
    pub fn localized_attachment_label<'a>(
        &'a self,
        att: &'a AttachmentDef,
        lang: crate::Language,
    ) -> &'a str {
        self.i18n
            .get(lang.code())
            .and_then(|e| e.attachments.get(&att.id))
            .and_then(|e| e.label.as_deref())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| att.display_name())
    }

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
            return Err(
                crate::i18n::t_cur("errors.validation.attachment.pack_name_empty").to_owned(),
            );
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
    /// Optional declarative system-signal visibility, bindings, and cached text badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signals: Option<AttachmentSignalConfig>,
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
            return Err(crate::i18n::t_cur("errors.validation.attachment.id_empty").to_owned());
        }
        self.mount.validate(&self.id)?;
        let has_signal_text = self
            .signals
            .as_ref()
            .is_some_and(AttachmentSignalConfig::has_text);
        if self.cursor.bitmap.is_none() && self.cursor.shapes.is_empty() && !has_signal_text {
            return Err(format!(
                "attachment '{}' must define at least one shape, a bitmap, or a signal text overlay",
                self.id
            ));
        }
        if let Some(signals) = &self.signals {
            signals.validate(&self.id)?;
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
                return Err(crate::i18n::t_cur_fmt(
                    "errors.validation.attachment.mount_anchor_t_not_finite",
                    &[("id", id)],
                ));
            }
        }
        if !self.offset.iter().all(|v| v.is_finite()) {
            return Err(crate::i18n::t_cur_fmt(
                "errors.validation.attachment.mount_offset_not_finite",
                &[("id", id)],
            ));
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
            name: crate::i18n::t_cur("common.default_profile").to_owned(),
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
    pub signals: Option<AttachmentSignalConfig>,
}

impl ResolvedAttachment {
    #[must_use]
    pub fn required_signals(&self) -> SignalInterest {
        self.signals
            .as_ref()
            .map_or(SignalInterest::NONE, AttachmentSignalConfig::interest)
    }

    #[must_use]
    pub fn is_visible_for(&self, snapshot: Option<&SystemSignalSnapshot>) -> bool {
        let Some(signals) = &self.signals else {
            return true;
        };
        if signals.when.is_none() {
            return true;
        }
        snapshot.is_some_and(|snap| signals.is_visible(snap))
    }

    #[must_use]
    pub fn evaluate_mount_delta(
        &self,
        snapshot: Option<&SystemSignalSnapshot>,
    ) -> MountSignalDelta {
        match (&self.signals, snapshot) {
            (Some(signals), Some(snap)) => signals.evaluate_mount_delta(snap),
            _ => MountSignalDelta::default(),
        }
    }

    #[must_use]
    pub fn evaluate_part_samples(
        &self,
        snapshot: Option<&SystemSignalSnapshot>,
    ) -> Vec<(String, crate::PartSample)> {
        match (&self.signals, snapshot) {
            (Some(signals), Some(snap)) => signals.evaluate_part_samples(snap),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn evaluate_motion_sample(
        &self,
        snapshot: Option<&SystemSignalSnapshot>,
    ) -> crate::MotionSample {
        match (&self.signals, snapshot) {
            (Some(signals), Some(snap)) => signals.evaluate_motion_sample(snap),
            _ => crate::MotionSample::default(),
        }
    }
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
                    signals: def.signals.clone(),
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
    fn sample_system_hud_pack_is_valid() -> Result<(), String> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs/system-hud.ffapack");
        let pack = AttachmentPack::from_file(&path)?;
        assert_eq!(pack.name, "System HUD");
        assert_eq!(pack.attachments.len(), 6);
        let ids: Vec<&str> = pack.attachments.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "analog_clock",
                "digital_clock",
                "ime_badge",
                "battery_hud",
                "perf_cpu",
                "perf_mem"
            ]
        );
        let interest = pack
            .attachments
            .iter()
            .filter_map(|a| a.signals.as_ref())
            .fold(SignalInterest::NONE, |acc, s| acc.union(s.interest()));
        assert_eq!(interest, SignalInterest::ALL);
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
}
