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

/// A user-captured silhouette rule mapped to a [`CursorKind::id`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CustomFingerprintEntry {
    pub label: String,
    pub target_kind: String,
    pub exact_hash: u64,
    pub silhouette: [u64; SILHOUETTE_WORDS],
    #[serde(default)]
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
    /// Loads `custom-fingerprints.json`, returning `Ok(None)` when missing and
    /// `Err` on transient I/O or JSON parse failures.
    pub fn try_load(path: &Path) -> Result<Option<Self>, String> {
        let raw = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.to_string()),
        };
        serde_json::from_str(&raw)
            .map(Some)
            .map_err(|err| err.to_string())
    }

    /// Loads `custom-fingerprints.json`, returning defaults when missing or invalid.
    pub fn load(path: &Path) -> Self {
        match Self::try_load(path) {
            Ok(Some(cfg)) => cfg,
            Ok(None) => Self::default(),
            Err(err) => {
                tracing::warn!(%err, path = %path.display(), "failed to parse custom-fingerprints.json, using defaults");
                Self::default()
            }
        }
    }

    /// Atomically saves `custom-fingerprints.json`, creating parent directories if needed.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(
            ".custom-fingerprints.{}.{seq}.tmp",
            std::process::id()
        ));
        fs::write(&tmp, json)?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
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

        // 3. Host OS `ole32.dll` drag-and-drop cursor variants, inheriting overrides from their
        //    corresponding built-in `win-ole-drag-*` definitions so Windows 10/11/Server all match.
        #[cfg(windows)]
        for host_def in crate::cursor_mappings::host_ole_drag_fingerprints() {
            let builtin = BUILTIN_FINGERPRINTS
                .iter()
                .find(|b| b.label == host_def.label);
            let ov = builtin.and_then(|b| self.override_for(b.fingerprint.exact_hash));
            if ov.and_then(|o| o.enabled) == Some(false) {
                continue;
            }
            if builtin.is_some_and(|b| b.fingerprint.exact_hash == host_def.fingerprint.exact_hash)
            {
                continue;
            }
            let kind = ov
                .and_then(|o| o.target_kind.as_deref())
                .and_then(CursorKind::from_id)
                .unwrap_or(host_def.kind);
            let min_sim = ov.and_then(|o| o.min_similarity);
            reg.register_with_similarity(kind, host_def.label, host_def.fingerprint, min_sim);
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
    /// Leaves `last_mtime` untouched on transient read/parse errors so the next poll retries.
    pub fn poll_reload(&mut self) -> Option<FingerprintConfigFile> {
        let current = fs::metadata(&self.path)
            .ok()
            .and_then(|m| m.modified().ok());
        if current == self.last_mtime {
            return None;
        }
        match FingerprintConfigFile::try_load(&self.path) {
            Ok(Some(cfg)) => {
                self.last_mtime = current;
                Some(cfg)
            }
            Ok(None) => {
                self.last_mtime = current;
                Some(FingerprintConfigFile::default())
            }
            Err(err) => {
                tracing::warn!(
                    %err,
                    path = %self.path.display(),
                    "failed to reload custom-fingerprints.json; keeping current rules and retrying"
                );
                None
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/fingerprint_store.rs"]
mod tests;
