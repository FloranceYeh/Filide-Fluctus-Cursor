use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use cursor_core::{Config, MotionPack, MotionRegistry, PackCapabilities, ThemeVariant};
use cursor_render::RigVectorRenderer;

#[derive(Debug, Clone)]
pub(crate) struct PackListEntry {
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) capabilities: PackCapabilities,
    pub(crate) light_count: usize,
    pub(crate) dark_count: usize,
    pub(crate) min_ffc_version: Option<String>,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct AttachmentPackListEntry {
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) attachment_count: usize,
    pub(crate) min_ffc_version: Option<String>,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct MotionPackListEntry {
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) motion_count: usize,
    pub(crate) preset_count: usize,
    pub(crate) min_ffc_version: Option<String>,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingPackKind {
    Cursor,
    Motion,
    Attachment,
}

#[derive(Debug, Clone)]
pub(crate) struct PendingPackImport {
    pub(crate) source: PathBuf,
    pub(crate) file_name: String,
    pub(crate) kind: PendingPackKind,
    pub(crate) pack_name: Option<String>,
    pub(crate) pack_version: Option<String>,
    pub(crate) error: Option<String>,
}

pub(crate) type StaticCursorKey = (ThemeVariant, [u8; 3], u32, Vec<String>);

pub(crate) use cursor_platform::{
    config_file_signature, merge_external_config, ConfigFileSignature, ConfigStoreError,
};

pub(crate) fn load_config(path: &Path) -> Result<Config> {
    Ok(cursor_platform::load_config(path)?)
}

pub(crate) fn load_config_with_signature(
    path: &Path,
) -> std::result::Result<(Config, Option<ConfigFileSignature>), ConfigStoreError> {
    cursor_platform::load_config_with_signature(path)
}

pub(crate) fn load_config_with_signature_timeout(
    path: &Path,
    timeout: std::time::Duration,
) -> std::result::Result<(Config, Option<ConfigFileSignature>), ConfigStoreError> {
    cursor_platform::load_config_with_signature_timeout(path, timeout)
}

#[cfg(test)]
pub(crate) fn save_config(path: &Path, config: &Config) -> Result<()> {
    Ok(cursor_platform::save_config_atomic(path, config)?)
}

#[cfg(test)]
pub(crate) fn update_config<F>(path: &Path, mutate: F) -> Result<Config>
where
    F: FnOnce(Option<Config>) -> Config,
{
    Ok(cursor_platform::update_config_atomic(path, mutate)?)
}

pub(crate) fn update_config_with_signature<F>(
    path: &Path,
    mutate: F,
) -> Result<(Config, Option<ConfigFileSignature>)>
where
    F: FnOnce(Option<Config>) -> Config,
{
    Ok(cursor_platform::update_config_atomic_with_signature(
        path, mutate,
    )?)
}

pub(crate) fn load_motion_registry_paths_for_gui(paths: &[String]) -> (MotionRegistry, String) {
    let (registry, errors) = MotionRegistry::with_pack_paths(paths);
    let msg = if !errors.is_empty() {
        crate::i18n::t_cur_fmt(
            "pack_io.motion_partial_failed",
            &[("errors", &errors.join("；"))],
        )
    } else if paths.is_empty() {
        crate::i18n::t_cur("pack_io.motion_using_builtin").to_owned()
    } else {
        crate::i18n::t_cur_fmt(
            "pack_io.motion_external_count",
            &[("count", &paths.len().to_string())],
        )
    };
    (registry, msg)
}

pub(crate) fn apply_packs_to_renderer_gui(
    renderer: &mut RigVectorRenderer,
    paths: &[String],
) -> String {
    let mut loaded = Vec::new();
    let mut errors = Vec::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        match cursor_core::CursorPack::from_file(Path::new(trimmed)) {
            Ok(pack) => loaded.push(pack),
            Err(err) => errors.push(err),
        }
    }
    if loaded.is_empty() {
        renderer.reset_default_pack();
    } else {
        renderer.set_packs(loaded);
    }
    if !errors.is_empty() {
        crate::i18n::t_cur_fmt(
            "pack_io.cursor_partial_failed",
            &[("errors", &errors.join("；"))],
        )
    } else if paths.is_empty() {
        crate::i18n::t_cur("pack_io.cursor_using_builtin").to_owned()
    } else {
        crate::i18n::t_cur_fmt(
            "pack_io.cursor_external_count",
            &[("count", &paths.len().to_string())],
        )
    }
}

pub(crate) fn scan_motion_packs_dir(dir: &Path) -> Vec<MotionPackListEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ffmpack"))
        })
        .collect();
    paths.sort();

    paths
        .into_iter()
        .map(|path| match MotionPack::from_file(&path) {
            Ok(pack) => MotionPackListEntry {
                path: Some(path),
                name: pack.name,
                version: pack.version,
                motion_count: pack.motions.len(),
                preset_count: pack.presets.len(),
                min_ffc_version: pack.min_ffc_version,
                error: None,
            },
            Err(err) => {
                let fallback_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_owned();
                MotionPackListEntry {
                    path: Some(path),
                    name: fallback_name,
                    version: String::new(),
                    motion_count: 0,
                    preset_count: 0,
                    min_ffc_version: None,
                    error: Some(err),
                }
            }
        })
        .collect()
}

pub(crate) fn scan_packs_dir(dir: &Path) -> Vec<PackListEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ffcpack"))
        })
        .collect();
    paths.sort();

    paths
        .into_iter()
        .map(|path| match cursor_core::CursorPack::from_file(&path) {
            Ok(pack) => {
                let capabilities = pack.capabilities();
                let light_count = pack.cursors.light.len();
                let dark_count = pack.cursors.dark.len();
                PackListEntry {
                    path: Some(path),
                    name: pack.name,
                    version: pack.version,
                    capabilities,
                    light_count,
                    dark_count,
                    min_ffc_version: pack.min_ffc_version,
                    error: None,
                }
            }
            Err(err) => {
                let fallback_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_owned();
                PackListEntry {
                    path: Some(path),
                    name: fallback_name,
                    version: String::new(),
                    capabilities: PackCapabilities::default(),
                    light_count: 0,
                    dark_count: 0,
                    min_ffc_version: None,
                    error: Some(err),
                }
            }
        })
        .collect()
}

pub(crate) fn import_pack_file(
    source: &Path,
    packs_dir: &Path,
) -> Result<(PathBuf, cursor_core::CursorPack), String> {
    let is_ffcpack = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ffcpack"));
    if !is_ffcpack {
        return Err(crate::i18n::t_cur("pack_io.only_ffcpack").to_owned());
    }
    let pack = cursor_core::CursorPack::from_file(source)?;
    fs::create_dir_all(packs_dir).map_err(|err| {
        crate::i18n::t_cur_fmt(
            "pack_io.create_cursor_dir_failed",
            &[("err", &err.to_string())],
        )
    })?;
    let file_name = source
        .file_name()
        .ok_or_else(|| crate::i18n::t_cur("pack_io.invalid_filename").to_owned())?;
    let dest = packs_dir.join(file_name);
    let same_file =
        matches!((fs::canonicalize(source), fs::canonicalize(&dest)), (Ok(a), Ok(b)) if a == b);
    if !same_file {
        fs::copy(source, &dest).map_err(|err| {
            crate::i18n::t_cur_fmt("pack_io.copy_cursor_failed", &[("err", &err.to_string())])
        })?;
    }
    Ok((dest, pack))
}

pub(crate) fn enable_cursor_pack(config: &mut Config, path: String) {
    let mut paths = config.active_cursor_pack_paths();
    paths.retain(|p| p != &path);
    paths.push(path.clone());
    config.enabled_cursor_packs = paths;
    config.pack_path = Some(path);
}

pub(crate) fn enable_motion_pack(config: &mut Config, path: String) {
    let mut paths = config.active_motion_pack_paths();
    paths.retain(|p| p != &path);
    paths.push(path.clone());
    config.enabled_motion_packs = paths;
    config.motion_pack_path = Some(path);
}

/// Applies every slot preset declared by `pack` into `config` and enables the matching
/// top-level switches so the pack's full experience activates immediately.
pub(crate) fn apply_motion_pack_presets(config: &mut Config, pack: &MotionPack) -> usize {
    let mut count = 0usize;
    for (slot, binding) in &pack.presets {
        config
            .motion_bindings
            .insert(slot.clone(), binding.motion.clone());
        if !binding.params.is_empty() {
            let entry = config
                .motion_param_overrides
                .entry(binding.motion.clone())
                .or_default();
            for (k, v) in &binding.params {
                entry.insert(k.clone(), v.clone());
            }
        }
        match slot.as_str() {
            "move" => config.inertia.enabled = true,
            "switch" => config.transition.enabled = true,
            "scroll" => config.scroll.enabled = true,
            "finder" => config.finder.enabled = true,
            "click_left" => {
                if config.click_feedback.left == cursor_core::ButtonAction::None {
                    config.click_feedback.left = cursor_core::ButtonAction::Primary;
                }
            }
            "click_right" => {
                if config.click_feedback.right == cursor_core::ButtonAction::None {
                    config.click_feedback.right = cursor_core::ButtonAction::Secondary;
                }
            }
            "click_middle" => {
                if config.click_feedback.middle == cursor_core::ButtonAction::None {
                    config.click_feedback.middle = cursor_core::ButtonAction::Squeeze;
                }
            }
            "double_click_left" => config.gestures.double_click_enabled_left = true,
            "double_click_right" => config.gestures.double_click_enabled_right = true,
            "double_click_middle" => config.gestures.double_click_enabled_middle = true,
            "long_press_left" => config.gestures.long_press_enabled_left = true,
            "long_press_right" => config.gestures.long_press_enabled_right = true,
            "long_press_middle" => config.gestures.long_press_enabled_middle = true,
            _ => {}
        }
        count += 1;
    }
    count
}

/// Resets all motion slot bindings, per-motion parameter overrides, and motion sub-configs
/// to their defaults while keeping theme, scaling, hotkeys, and installed/enabled packs.
pub(crate) fn reset_motion_settings_to_default(config: &mut Config) {
    let defaults = Config::default();
    config.motion_bindings.clear();
    config.motion_param_overrides.clear();
    config.inertia = defaults.inertia;
    config.click_feedback = defaults.click_feedback;
    config.gestures = defaults.gestures;
    config.finder = defaults.finder;
    config.transition = defaults.transition;
    config.scroll = defaults.scroll;
    config.custom_comet_trail = defaults.custom_comet_trail;
    config.comet_trail_color = defaults.comet_trail_color;
    config.resize_auto_upright = defaults.resize_auto_upright;
    config.text_auto_upright = defaults.text_auto_upright;
}

/// Resets the entire configuration back to factory defaults while preserving the window size
/// and static cursor sync revision.
pub(crate) fn reset_all_settings_to_default(config: &mut Config) {
    let gui_window_size = config.gui_window_size;
    let static_sync_revision = config.static_sync_revision;
    *config = Config {
        gui_window_size,
        static_sync_revision,
        ..Config::default()
    };
}

pub(crate) fn import_motion_pack_file(
    source: &Path,
    packs_dir: &Path,
) -> Result<(PathBuf, MotionPack), String> {
    let is_ffmpack = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ffmpack"));
    if !is_ffmpack {
        return Err(crate::i18n::t_cur("pack_io.only_ffmpack").to_owned());
    }
    let pack = MotionPack::from_file(source)?;
    fs::create_dir_all(packs_dir).map_err(|e| {
        crate::i18n::t_cur_fmt(
            "pack_io.create_motion_dir_failed",
            &[
                ("dir", &packs_dir.display().to_string()),
                ("err", &e.to_string()),
            ],
        )
    })?;
    let file_name = source
        .file_name()
        .ok_or_else(|| crate::i18n::t_cur("pack_io.invalid_motion_filename").to_owned())?;
    let dest = packs_dir.join(file_name);
    let same_file =
        matches!((fs::canonicalize(source), fs::canonicalize(&dest)), (Ok(a), Ok(b)) if a == b);
    if !same_file {
        fs::copy(source, &dest).map_err(|e| {
            crate::i18n::t_cur_fmt(
                "pack_io.copy_motion_failed",
                &[
                    ("dest", &dest.display().to_string()),
                    ("err", &e.to_string()),
                ],
            )
        })?;
    }
    Ok((dest, pack))
}

pub(crate) fn scan_attachment_packs_dir(dir: &Path) -> Vec<AttachmentPackListEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read_dir
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ffapack"))
        })
        .collect();
    paths.sort();

    paths
        .into_iter()
        .map(|path| match cursor_core::AttachmentPack::from_file(&path) {
            Ok(pack) => AttachmentPackListEntry {
                path: Some(path),
                name: pack.name,
                version: pack.version,
                attachment_count: pack.attachments.len(),
                min_ffc_version: pack.min_ffc_version,
                error: None,
            },
            Err(err) => {
                let fallback_name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("unknown")
                    .to_owned();
                AttachmentPackListEntry {
                    path: Some(path),
                    name: fallback_name,
                    version: String::new(),
                    attachment_count: 0,
                    min_ffc_version: None,
                    error: Some(err),
                }
            }
        })
        .collect()
}

pub(crate) fn enable_attachment_pack(config: &mut Config, path: String) {
    config.enabled_attachment_packs.retain(|p| p != &path);
    config.enabled_attachment_packs.push(path);
}

pub(crate) fn import_attachment_pack_file(
    source: &Path,
    packs_dir: &Path,
) -> Result<(PathBuf, cursor_core::AttachmentPack), String> {
    let is_ffapack = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ffapack"));
    if !is_ffapack {
        return Err(crate::i18n::t_cur("pack_io.only_ffapack").to_owned());
    }
    let pack = cursor_core::AttachmentPack::from_file(source)?;
    fs::create_dir_all(packs_dir).map_err(|e| {
        crate::i18n::t_cur_fmt(
            "pack_io.create_attachment_dir_failed",
            &[
                ("dir", &packs_dir.display().to_string()),
                ("err", &e.to_string()),
            ],
        )
    })?;
    let file_name = source
        .file_name()
        .ok_or_else(|| crate::i18n::t_cur("pack_io.invalid_attachment_filename").to_owned())?;
    let dest = packs_dir.join(file_name);
    let same_file =
        matches!((fs::canonicalize(source), fs::canonicalize(&dest)), (Ok(a), Ok(b)) if a == b);
    if !same_file {
        fs::copy(source, &dest).map_err(|e| {
            crate::i18n::t_cur_fmt(
                "pack_io.copy_attachment_failed",
                &[
                    ("dest", &dest.display().to_string()),
                    ("err", &e.to_string()),
                ],
            )
        })?;
    }
    Ok((dest, pack))
}
