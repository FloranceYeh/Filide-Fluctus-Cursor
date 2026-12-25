//! User-editable cursor silhouette fingerprint rules and built-in overrides.
//!
//! Stored separately from `config.json` in `custom-fingerprints.json` so rules
//! stay decoupled from `.ffcpack` appearance packs and can be exported or shared.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use cursor_core::CursorKind;
use serde::{Deserialize, Serialize};

use crate::cursor_mappings::BUILTIN_FINGERPRINTS;
use crate::fingerprint::{CursorFingerprint, FingerprintRegistry, SILHOUETTE_WORDS};

/// File name placed alongside `config.json`.
pub const CUSTOM_FINGERPRINTS_FILE: &str = "custom-fingerprints.json";

/// Resolves the `custom-fingerprints.json` path adjacent to `config_path`.
pub fn custom_fingerprints_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join(CUSTOM_FINGERPRINTS_FILE)
}

fn default_true() -> bool {
    true
}

fn default_luma_mask() -> [u64; SILHOUETTE_WORDS] {
    [0u64; SILHOUETTE_WORDS]
}

/// A user-captured silhouette rule mapped to a [`CursorKind::id`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomFingerprintEntry {
    pub label: String,
    pub target_kind: String,
    pub exact_hash: u64,
    pub silhouette: [u64; SILHOUETTE_WORDS],
    #[serde(default = "default_luma_mask")]
    pub luma_mask: [u64; SILHOUETTE_WORDS],
    pub active_bits: u32,
    pub aspect_ratio: f32,
    pub hotspot_norm: (f32, f32),
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub min_similarity: Option<f32>,
}

impl CustomFingerprintEntry {
    pub fn from_captured(
        label: impl Into<String>,
        target_kind: CursorKind,
        fp: CursorFingerprint,
    ) -> Self {
        Self {
            label: label.into(),
            target_kind: target_kind.id().to_owned(),
            exact_hash: fp.exact_hash,
            silhouette: fp.silhouette,
            luma_mask: fp.luma_mask,
            active_bits: fp.active_bits,
            aspect_ratio: fp.aspect_ratio,
            hotspot_norm: fp.hotspot_norm,
            enabled: true,
            min_similarity: None,
        }
    }

    /// Creates a newly captured entry in pending state (`enabled: false`) so it
    /// does not override the cursor as `Normal` before the user chooses a target.
    pub fn from_captured_pending(label: impl Into<String>, fp: CursorFingerprint) -> Self {
        let mut entry = Self::from_captured(label, CursorKind::Normal, fp);
        entry.enabled = false;
        entry
    }

    pub fn to_fingerprint(&self) -> CursorFingerprint {
        CursorFingerprint {
            exact_hash: self.exact_hash,
            silhouette: self.silhouette,
            luma_mask: self.luma_mask,
            active_bits: self.active_bits,
            aspect_ratio: self.aspect_ratio,
            hotspot_norm: self.hotspot_norm,
        }
    }

    pub fn parsed_kind(&self) -> Option<CursorKind> {
        CursorKind::from_id(&self.target_kind)
    }
}

/// Per-entry override applied on top of a read-only entry in [`BUILTIN_FINGERPRINTS`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BuiltinFingerprintOverride {
    pub exact_hash: u64,
    #[serde(default)]
    pub target_kind: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub min_similarity: Option<f32>,
}

/// Persistent JSON document holding user custom rules and built-in overrides.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct FingerprintConfigFile {
    #[serde(default)]
    pub custom: Vec<CustomFingerprintEntry>,
    #[serde(default)]
    pub builtin_overrides: Vec<BuiltinFingerprintOverride>,
}

impl FingerprintConfigFile {
    /// Loads `custom-fingerprints.json`, returning defaults when missing or invalid.
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str(&raw) {
            Ok(cfg) => cfg,
            Err(err) => {
                tracing::warn!(?err, path = %path.display(), "failed to parse custom-fingerprints.json, using defaults");
                Self::default()
            }
        }
    }

    /// Saves `custom-fingerprints.json`, creating parent directories if needed.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        fs::write(path, json)
    }

    pub fn override_for(&self, exact_hash: u64) -> Option<&BuiltinFingerprintOverride> {
        self.builtin_overrides
            .iter()
            .find(|ov| ov.exact_hash == exact_hash)
    }

    pub fn upsert_override(&mut self, ov: BuiltinFingerprintOverride) {
        if let Some(existing) = self
            .builtin_overrides
            .iter_mut()
            .find(|item| item.exact_hash == ov.exact_hash)
        {
            *existing = ov;
        } else {
            self.builtin_overrides.push(ov);
        }
    }

    pub fn remove_override(&mut self, exact_hash: u64) {
        self.builtin_overrides
            .retain(|item| item.exact_hash != exact_hash);
    }

    /// Returns `true` if `exact_hash` is already present in custom rules or built-in templates.
    pub fn contains_hash(&self, exact_hash: u64) -> bool {
        self.custom.iter().any(|c| c.exact_hash == exact_hash)
            || BUILTIN_FINGERPRINTS
                .iter()
                .any(|b| b.fingerprint.exact_hash == exact_hash)
    }

    /// Builds a runtime [`FingerprintRegistry`] where enabled custom rules take
    /// precedence over built-in templates, with built-in overrides applied cleanly.
    pub fn build_registry(&self) -> FingerprintRegistry {
        let mut reg = FingerprintRegistry::new();

        // 1. User custom rules first so they always take precedence over built-ins.
        for entry in &self.custom {
            if !entry.enabled {
                continue;
            }
            if let Some(kind) = entry.parsed_kind() {
                reg.register_with_similarity(
                    kind,
                    entry.label.clone(),
                    entry.to_fingerprint(),
                    entry.min_similarity,
                );
            }
        }

        // 2. Built-in templates with optional user overrides applied.
        for def in BUILTIN_FINGERPRINTS {
            let ov = self.override_for(def.fingerprint.exact_hash);
            if ov.and_then(|o| o.enabled) == Some(false) {
                continue;
            }
            let kind = ov
                .and_then(|o| o.target_kind.as_deref())
                .and_then(CursorKind::from_id)
                .unwrap_or(def.kind);
            let min_sim = ov.and_then(|o| o.min_similarity);
            reg.register_with_similarity(kind, def.label, def.fingerprint, min_sim);
        }

        reg
    }

    /// Merges custom entries and overrides from another file, deduplicating by `exact_hash`.
    /// Returns the number of newly added/updated entries.
    pub fn merge_from(&mut self, other: Self) -> usize {
        let mut changed = 0usize;
        let mut existing_custom: HashSet<u64> = self.custom.iter().map(|c| c.exact_hash).collect();

        for entry in other.custom {
            if existing_custom.insert(entry.exact_hash) {
                self.custom.push(entry);
                changed += 1;
            }
        }

        for ov in other.builtin_overrides {
            if self.override_for(ov.exact_hash) != Some(&ov) {
                self.upsert_override(ov);
                changed += 1;
            }
        }

        changed
    }
}

/// Lightweight mtime-based watcher for `custom-fingerprints.json`.
#[derive(Debug)]
pub struct FingerprintFileWatcher {
    path: PathBuf,
    last_mtime: Option<SystemTime>,
}

impl FingerprintFileWatcher {
    pub fn new(path: PathBuf) -> Self {
        let last_mtime = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
        Self { path, last_mtime }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns a freshly loaded [`FingerprintConfigFile`] when the file's mtime changed.
    pub fn poll_reload(&mut self) -> Option<FingerprintConfigFile> {
        let current = fs::metadata(&self.path)
            .ok()
            .and_then(|m| m.modified().ok());
        if current == self.last_mtime {
            return None;
        }
        self.last_mtime = current;
        Some(FingerprintConfigFile::load(&self.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_rule_overrides_builtin_and_disable_works() {
        let Some(zoom_def) = BUILTIN_FINGERPRINTS.first() else {
            return;
        };
        let mut cfg = FingerprintConfigFile::default();

        // Default built-in matches ZoomIn.
        let reg = cfg.build_registry();
        assert_eq!(
            reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
            Some(zoom_def.kind)
        );

        // Override built-in target kind to Copy.
        cfg.upsert_override(BuiltinFingerprintOverride {
            exact_hash: zoom_def.fingerprint.exact_hash,
            target_kind: Some(CursorKind::Copy.id().to_owned()),
            enabled: Some(true),
            min_similarity: None,
        });
        let reg = cfg.build_registry();
        assert_eq!(
            reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
            Some(CursorKind::Copy)
        );

        // Disable built-in entirely.
        cfg.upsert_override(BuiltinFingerprintOverride {
            exact_hash: zoom_def.fingerprint.exact_hash,
            target_kind: None,
            enabled: Some(false),
            min_similarity: None,
        });
        let reg = cfg.build_registry();
        assert_eq!(reg.match_fingerprint(&zoom_def.fingerprint), None);

        // Custom rule takes precedence even over built-in.
        cfg.remove_override(zoom_def.fingerprint.exact_hash);
        cfg.custom.push(CustomFingerprintEntry::from_captured(
            "custom-test",
            CursorKind::ColResize,
            zoom_def.fingerprint,
        ));
        let reg = cfg.build_registry();
        assert_eq!(
            reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
            Some(CursorKind::ColResize)
        );
    }

    #[test]
    fn json_round_trip_preserves_custom_and_overrides() {
        let tmp =
            std::env::temp_dir().join(format!("ffc-fp-store-test-{}.json", std::process::id()));
        let _ = fs::remove_file(&tmp);

        let Some(zoom_def) = BUILTIN_FINGERPRINTS.first() else {
            return;
        };
        let mut cfg = FingerprintConfigFile::default();
        cfg.custom.push(CustomFingerprintEntry::from_captured(
            "figma-pen",
            CursorKind::Pen,
            zoom_def.fingerprint,
        ));
        cfg.upsert_override(BuiltinFingerprintOverride {
            exact_hash: zoom_def.fingerprint.exact_hash,
            target_kind: Some(CursorKind::Grab.id().to_owned()),
            enabled: Some(true),
            min_similarity: Some(0.92),
        });

        cfg.save(&tmp).expect("save should succeed");
        let loaded = FingerprintConfigFile::load(&tmp);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_file(&tmp);
    }
}
