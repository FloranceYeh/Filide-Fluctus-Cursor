//! Community pack marketplace client backed by `Fluctus-Community-Packs`.
//!
//! Fetches `index.json`, lazily loads theme-aware PNG previews, verifies
//! downloaded packs with pure-Rust SHA-256 + schema validation, and installs
//! them atomically into the local `packs/` directory.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, SystemTime};

use cursor_core::{AttachmentPack, CursorPack, MotionPack, ThemeVariant};
use cursor_platform::PlatformServices;
use eframe::egui;
use serde::Deserialize;
use std::sync::Arc;

pub const DEFAULT_INDEX_URL: &str =
    "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/index.json";
pub const RAW_BASE_URL: &str =
    "https://raw.githubusercontent.com/FloranceYeh/Fluctus-Community-Packs/main/";
#[allow(dead_code)]
pub const RELEASE_DIST_TAG: &str = "packs-dist";
pub const RELEASE_DOWNLOAD_BASE_URL: &str =
    "https://github.com/FloranceYeh/Fluctus-Community-Packs/releases/download/packs-dist/";
pub const DEFAULT_STATS_URL: &str =
    "https://github.com/FloranceYeh/Fluctus-Community-Packs/releases/download/packs-dist/stats.json";
pub const REPO_URL: &str = "https://github.com/FloranceYeh/Fluctus-Community-Packs";
pub const SUBMIT_ISSUE_URL: &str =
    "https://github.com/FloranceYeh/Fluctus-Community-Packs/issues/new?template=submit-pack.yml";

const MAX_INDEX_BYTES: usize = 2 * 1024 * 1024;
const MAX_STATS_BYTES: usize = 1024 * 1024;
const MAX_PACK_BYTES: usize = 5 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 4 * 1024 * 1024;
pub const MARKET_PAGE_SIZE: usize = 10;
const MAX_CONCURRENT_PREVIEWS: usize = 3;
const MAX_CONCURRENT_INSTALLS: usize = 3;

/// Returns `(clamped_page, total_pages, start_idx, end_idx)` for 0-indexed paging.
pub fn paginate_range(total: usize, page: usize, page_size: usize) -> (usize, usize, usize, usize) {
    let size = page_size.max(1);
    let total_pages = total.div_ceil(size).max(1);
    let clamped = page.min(total_pages - 1);
    let start = (clamped * size).min(total);
    let end = (start + size).min(total);
    (clamped, total_pages, start, end)
}
const PREVIEW_CACHE_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommunityPackKind {
    Cursor,
    Motion,
    Attachment,
}

impl CommunityPackKind {
    pub fn expected_extension(self) -> &'static str {
        match self {
            Self::Cursor => "ffcpack",
            Self::Motion => "ffmpack",
            Self::Attachment => "ffapack",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cursor => crate::i18n::t_cur("common.pack_kind.cursor"),
            Self::Motion => crate::i18n::t_cur("common.pack_kind.motion"),
            Self::Attachment => crate::i18n::t_cur("common.pack_kind.attachment"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommunityIndex {
    #[allow(dead_code)]
    pub schema_version: u32,
    #[allow(dead_code)]
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub packs: Vec<CommunityPackEntry>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct CommunityStats {
    #[allow(dead_code)]
    #[serde(default)]
    pub schema_version: u32,
    #[allow(dead_code)]
    #[serde(default)]
    pub generated_at: String,
    #[allow(dead_code)]
    #[serde(default)]
    pub release_tag: String,
    #[serde(default)]
    pub app: Option<AppDownloadStats>,
    #[serde(default)]
    pub packs: HashMap<String, PackDownloadStats>,
}

impl CommunityStats {
    pub fn pack_downloads(&self, entry: &CommunityPackEntry) -> Option<u64> {
        let dir = entry.directory.trim();
        if dir.is_empty() {
            return None;
        }
        self.packs.get(dir).map(|p| p.downloads)
    }

    #[allow(dead_code)]
    pub fn app_total_downloads(&self) -> Option<u64> {
        self.app
            .as_ref()
            .map(|a| a.total_downloads)
            .filter(|&n| n > 0)
    }
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct AppDownloadStats {
    #[allow(dead_code)]
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub total_downloads: u64,
    #[serde(default)]
    pub latest_tag: Option<String>,
    #[serde(default)]
    pub latest_downloads: u64,
    #[allow(dead_code)]
    #[serde(default)]
    pub by_release: HashMap<String, u64>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct PackDownloadStats {
    #[serde(default)]
    pub downloads: u64,
    #[allow(dead_code)]
    #[serde(default)]
    pub archived_downloads: u64,
    #[serde(default)]
    pub current_version: Option<String>,
    #[serde(default)]
    pub current_asset: Option<String>,
    #[serde(default)]
    pub asset_sha256: Option<String>,
    #[allow(dead_code)]
    #[serde(default)]
    pub by_asset: HashMap<String, u64>,
}

/// Formats an integer download count with ASCII thousands separators.
pub fn format_download_count(count: u64) -> String {
    let digits = count.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Strips a single leading `v`/`V` only when immediately followed by an ASCII digit.
fn normalize_version_for_asset(raw: &str) -> &str {
    let stripped = raw.trim();
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'v' | b'V') && bytes[1].is_ascii_digit() {
        &stripped[1..]
    } else {
        stripped
    }
}

/// Sanitizes a Release asset filename token into ASCII `[A-Za-z0-9._-]`,
/// matching `scripts/sync_release_stats.py` in `Fluctus-Community-Packs`.
pub fn sanitize_release_asset_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_dash = false;
    let mut prev_dot = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            prev_dash = false;
            prev_dot = false;
        } else if ch == '.' {
            if !prev_dot {
                out.push('.');
                prev_dot = true;
                prev_dash = false;
            }
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
            prev_dot = false;
        }
    }
    let stripped = out.trim_matches(['.', '-']);
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_owned())
    }
}

fn is_safe_release_asset_filename(name: &str, expected_ext: &str) -> bool {
    if name.is_empty()
        || name.contains(['/', '\\'])
        || name.contains("..")
        || name.starts_with(['.', '-'])
        || name.ends_with(['.', '-'])
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return false;
    }
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(expected_ext))
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommunityPackEntry {
    #[serde(rename = "type")]
    pub kind: CommunityPackKind,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub directory: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub previews: Vec<String>,
    #[serde(default)]
    pub item_count: Option<usize>,
    #[serde(default)]
    pub light_count: Option<usize>,
    #[serde(default)]
    pub dark_count: Option<usize>,
    #[serde(default)]
    pub supports_seed: Option<bool>,
    #[serde(default)]
    pub supports_path_invert: Option<bool>,
    #[serde(default)]
    pub motion_count: Option<usize>,
    #[serde(default)]
    pub attachment_count: Option<usize>,
    #[serde(default)]
    pub preset_count: Option<usize>,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default)]
    pub uses_physical_inputs: Option<bool>,
    #[serde(default)]
    pub uses_declarative_waves: Option<bool>,
    #[serde(default)]
    pub uses_effects: Option<bool>,
    #[serde(default)]
    pub uses_operators: Option<bool>,
    #[serde(default)]
    pub motion_names: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub min_ffc_version: Option<String>,
    #[serde(default)]
    pub download_url: Option<String>,
}

impl CommunityPackEntry {
    pub fn unique_key(&self) -> String {
        if !self.directory.is_empty() {
            self.directory.clone()
        } else if !self.file.is_empty() {
            self.file.clone()
        } else {
            format!("{:?}:{}:{}", self.kind, self.name, self.version)
        }
    }

    pub fn resolved_download_url(&self) -> Result<String, String> {
        if let Some(custom) = self.download_url.as_deref().map(str::trim) {
            if !custom.is_empty() {
                if !custom.starts_with("https://") {
                    return Err(crate::i18n::t_cur("errors.marketplace.https_only").to_owned());
                }
                return Ok(custom.to_owned());
            }
        }
        resolve_repo_relative_url(&self.file)
    }

    /// Returns the deterministic rolling-Release asset filename for repo-hosted packs,
    /// or `None` when the pack uses a custom external `download_url`.
    pub fn release_asset_filename(&self) -> Option<String> {
        if self
            .download_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
        {
            return None;
        }
        let dir_basename = self.directory.trim().rsplit('/').next().unwrap_or("");
        let dir_token = sanitize_release_asset_token(dir_basename)?;
        let ver_token = sanitize_release_asset_token(normalize_version_for_asset(&self.version))?;
        let ext = self.kind.expected_extension();
        Some(format!("{dir_token}-{ver_token}.{ext}"))
    }

    /// Resolves the rolling-Release download URL for download counting, preferring a
    /// validated `stats.json` asset entry matching this pack's version and digest.
    pub fn resolved_release_download_url(&self, stats: Option<&CommunityStats>) -> Option<String> {
        if self
            .download_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
        {
            return None;
        }
        let expected_ext = self.kind.expected_extension();
        let entry_version = self.version.trim();
        let entry_sha = self.sha256.trim();
        let from_stats = stats
            .and_then(|s| {
                let dir = self.directory.trim();
                if dir.is_empty() {
                    None
                } else {
                    s.packs.get(dir)
                }
            })
            .filter(|pack_stats| {
                pack_stats
                    .current_version
                    .as_deref()
                    .is_some_and(|v| v.trim() == entry_version)
            })
            .filter(|pack_stats| {
                pack_stats
                    .asset_sha256
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map_or(true, |sha| {
                        entry_sha.is_empty() || sha.eq_ignore_ascii_case(entry_sha)
                    })
            })
            .and_then(|pack_stats| pack_stats.current_asset.as_deref())
            .map(str::trim)
            .filter(|name| is_safe_release_asset_filename(name, expected_ext))
            .map(ToOwned::to_owned);
        let asset_name = from_stats.or_else(|| self.release_asset_filename())?;
        Some(format!("{RELEASE_DOWNLOAD_BASE_URL}{asset_name}"))
    }

    pub fn local_filename(&self) -> Result<String, String> {
        let candidate = if !self.file.trim().is_empty() {
            self.file.trim()
        } else if let Some(url) = self.download_url.as_deref().map(str::trim) {
            url.split('?').next().unwrap_or(url)
        } else {
            return Err(crate::i18n::t_cur("errors.marketplace.missing_pack_path").to_owned());
        };
        let basename = candidate
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty() && *s != "." && *s != "..")
            .ok_or_else(|| {
                crate::i18n::t_cur("errors.marketplace.invalid_pack_filename").to_owned()
            })?;
        if basename.contains("..")
            || basename.starts_with('.')
            || basename.ends_with(['.', ' '])
            || basename
                .chars()
                .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        {
            return Err(crate::i18n::t_cur("errors.marketplace.illegal_pack_chars").to_owned());
        }
        let stem = basename.split('.').next().unwrap_or("");
        let upper_stem = stem.to_ascii_uppercase();
        if matches!(
            upper_stem.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        ) {
            return Err(crate::i18n::t_cur("errors.marketplace.reserved_device_name").to_owned());
        }
        let expected_ext = self.kind.expected_extension();
        let actual_ext = Path::new(basename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        if !actual_ext.eq_ignore_ascii_case(expected_ext) {
            return Err(crate::i18n::t_cur_fmt(
                "errors.marketplace.ext_mismatch",
                &[("expected", expected_ext), ("actual", basename)],
            ));
        }
        Ok(basename.to_owned())
    }

    pub fn preview_url_for_theme(&self, theme: ThemeVariant) -> Option<String> {
        let preferred = match theme {
            ThemeVariant::Light => "preview-light.png",
            ThemeVariant::Dark => "preview-dark.png",
        };
        let selected = self
            .previews
            .iter()
            .find(|p| is_png_path(p) && p.rsplit('/').next() == Some(preferred))
            .or_else(|| self.previews.iter().find(|p| is_png_path(p)))?;
        resolve_repo_relative_url(selected).ok()
    }

    pub fn preview_request_for_theme(&self, theme: ThemeVariant) -> Option<(String, String)> {
        let url = self.preview_url_for_theme(theme)?;
        let cache_key = preview_cache_key(&url, &self.version, &self.sha256);
        Some((url, cache_key))
    }
}

/// Builds a cache key tying a preview image URL to the pack's version and digest.
///
/// Falls back to `url` unchanged when both `version` and `sha256` are empty.
pub fn preview_cache_key(url: &str, version: &str, sha256: &str) -> String {
    let ver = version.trim();
    let sha = sha256.trim();
    if ver.is_empty() && sha.is_empty() {
        url.to_owned()
    } else {
        format!("{url}\0{ver}\0{sha}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketFilter {
    All,
    Cursor,
    Motion,
    Attachment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarketInstallFilter {
    #[default]
    All,
    NotInstalled,
    Installed,
    HasUpdate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MarketSort {
    #[default]
    Default,
    Downloads,
}

pub fn sort_entries(
    entries: &mut [CommunityPackEntry],
    sort: MarketSort,
    stats: Option<&CommunityStats>,
) {
    if sort == MarketSort::Default {
        return;
    }
    entries.sort_by(|a, b| {
        let da = stats.and_then(|s| s.pack_downloads(a)).unwrap_or(0);
        let db = stats.and_then(|s| s.pack_downloads(b)).unwrap_or(0);
        db.cmp(&da)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.directory.cmp(&b.directory))
    });
}

#[derive(Debug, Clone)]
pub struct InstalledPackOutcome {
    pub entry: CommunityPackEntry,
    pub path: PathBuf,
    pub preserve_activation: bool,
}

enum PreviewEntry {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

struct PreviewJob {
    url: String,
    cache_key: String,
    generation: u64,
    bypass_disk_cache: bool,
}

struct InstallJob {
    key: String,
    entry: CommunityPackEntry,
    packs_dir: PathBuf,
    preserve_activation: bool,
}

enum MarketMessage {
    IndexLoaded(Result<Box<CommunityIndex>, String>),
    StatsLoaded(Option<Box<CommunityStats>>),
    PreviewLoaded {
        cache_key: String,
        generation: u64,
        result: Result<(usize, usize, Vec<u8>), String>,
    },
    PackInstalled {
        key: String,
        entry: Box<CommunityPackEntry>,
        preserve_activation: bool,
        result: Result<PathBuf, String>,
    },
}

pub struct MarketplaceState {
    services: Arc<dyn PlatformServices>,
    started_initial_load: bool,
    loading_index: bool,
    started_stats_load: bool,
    loading_stats: bool,
    index: Option<CommunityIndex>,
    stats: Option<CommunityStats>,
    last_error: Option<String>,
    pub filter: MarketFilter,
    pub install_filter: MarketInstallFilter,
    pub filter_supports_seed: bool,
    pub filter_supports_invert: bool,
    pub sort: MarketSort,
    pub search: String,
    pub page: usize,
    pub lightbox_preview: Option<(String, String)>,
    previews: HashMap<String, PreviewEntry>,
    preview_queue: VecDeque<PreviewJob>,
    preview_generation: u64,
    pending_preview_refresh: bool,
    bypass_preview_disk_cache: bool,
    active_preview_downloads: usize,
    install_queue: VecDeque<InstallJob>,
    active_install_downloads: usize,
    installing: HashSet<String>,
    install_errors: HashMap<String, String>,
    tx: Sender<MarketMessage>,
    rx: Receiver<MarketMessage>,
}

impl std::fmt::Debug for MarketplaceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MarketplaceState")
            .field("started_initial_load", &self.started_initial_load)
            .field("loading_index", &self.loading_index)
            .field("started_stats_load", &self.started_stats_load)
            .field("loading_stats", &self.loading_stats)
            .field("pack_count", &self.index.as_ref().map(|i| i.packs.len()))
            .field(
                "stats_pack_count",
                &self.stats.as_ref().map(|s| s.packs.len()),
            )
            .field("last_error", &self.last_error)
            .field("filter", &self.filter)
            .field("install_filter", &self.install_filter)
            .field("filter_supports_seed", &self.filter_supports_seed)
            .field("filter_supports_invert", &self.filter_supports_invert)
            .field("sort", &self.sort)
            .field("installing_count", &self.installing.len())
            .field("install_queue_len", &self.install_queue.len())
            .finish()
    }
}

impl Default for MarketplaceState {
    fn default() -> Self {
        Self::new(cursor_platform_desktop::native_services())
    }
}

impl MarketplaceState {
    pub fn new(services: Arc<dyn PlatformServices>) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            services,
            started_initial_load: false,
            loading_index: false,
            started_stats_load: false,
            loading_stats: false,
            index: None,
            stats: None,
            last_error: None,
            filter: MarketFilter::All,
            install_filter: MarketInstallFilter::All,
            filter_supports_seed: false,
            filter_supports_invert: false,
            sort: MarketSort::Default,
            search: String::new(),
            page: 0,
            lightbox_preview: None,
            previews: HashMap::new(),
            preview_queue: VecDeque::new(),
            preview_generation: 0,
            pending_preview_refresh: false,
            bypass_preview_disk_cache: false,
            active_preview_downloads: 0,
            install_queue: VecDeque::new(),
            active_install_downloads: 0,
            installing: HashSet::new(),
            install_errors: HashMap::new(),
            tx,
            rx,
        }
    }
}

impl MarketplaceState {
    pub fn has_started_initial_load(&self) -> bool {
        self.started_initial_load
    }

    pub fn is_loading_index(&self) -> bool {
        self.loading_index
    }

    pub fn has_extra_filters(&self) -> bool {
        self.install_filter != MarketInstallFilter::All
            || self.filter_supports_seed
            || self.filter_supports_invert
    }

    pub fn clear_extra_filters(&mut self) {
        self.install_filter = MarketInstallFilter::All;
        self.filter_supports_seed = false;
        self.filter_supports_invert = false;
    }

    pub fn has_started_stats_load(&self) -> bool {
        self.started_stats_load
    }

    pub fn is_loading_stats(&self) -> bool {
        self.loading_stats
    }

    pub fn index(&self) -> Option<&CommunityIndex> {
        self.index.as_ref()
    }

    pub fn stats(&self) -> Option<&CommunityStats> {
        self.stats.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn set_index_for_test(&mut self, index: CommunityIndex) {
        self.started_initial_load = true;
        self.index = Some(index);
    }

    #[cfg(test)]
    pub(crate) fn set_stats_for_test(&mut self, stats: CommunityStats) {
        self.started_stats_load = true;
        self.stats = Some(stats);
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn is_installing(&self, key: &str) -> bool {
        self.installing.contains(key)
    }

    #[cfg(test)]
    pub(crate) fn active_install_count(&self) -> usize {
        self.installing.len()
    }

    pub fn install_error(&self, key: &str) -> Option<&str> {
        self.install_errors.get(key).map(String::as_str)
    }

    pub fn preview_texture(&self, cache_key: &str) -> Option<&egui::TextureHandle> {
        match self.previews.get(cache_key) {
            Some(PreviewEntry::Ready(handle)) => Some(handle),
            _ => None,
        }
    }

    pub fn preview_failed(&self, cache_key: &str) -> bool {
        matches!(self.previews.get(cache_key), Some(PreviewEntry::Failed))
    }

    pub fn request_refresh(&mut self, ctx: &egui::Context) {
        self.start_refresh(ctx, false);
    }

    /// Refreshes the community index and invalidates cached previews once the index returns.
    /// Clears marketplace disk caches (`index.json`, `stats.json`, `previews/`)
    /// and resets in-memory state so the next visit reloads fresh data.
    pub fn clear_cache(&mut self) -> Result<u64, String> {
        let cache_dir = self.services.paths().cache_dir;
        let freed = clear_disk_cache(&cache_dir)?;
        self.index = None;
        self.stats = None;
        self.previews.clear();
        self.preview_queue.clear();
        self.preview_generation = self.preview_generation.wrapping_add(1);
        self.pending_preview_refresh = false;
        self.bypass_preview_disk_cache = false;
        self.started_initial_load = false;
        self.started_stats_load = false;
        self.last_error = None;
        Ok(freed)
    }

    pub fn request_force_refresh(&mut self, ctx: &egui::Context) {
        self.start_refresh(ctx, true);
    }

    /// Lazily fetches cumulative download statistics (`stats.json`) in the background.
    /// Failures are ignored silently so marketplace browsing is never disrupted.
    pub fn request_stats_refresh(&mut self, ctx: &egui::Context) {
        if self.loading_stats {
            return;
        }
        self.started_stats_load = true;
        self.loading_stats = true;
        let cache_dir = self.services.paths().cache_dir;
        if self.stats.is_none() {
            if let Some(cached) = read_cached_stats(&cache_dir) {
                self.stats = Some(cached);
            }
        }
        let tx = self.tx.clone();
        let repaint_ctx = ctx.clone();
        let services = Arc::clone(&self.services);
        thread::spawn(move || {
            let loaded = services
                .http_get_bytes(DEFAULT_STATS_URL, MAX_STATS_BYTES)
                .ok()
                .and_then(|bytes| {
                    let parsed = serde_json::from_slice::<CommunityStats>(&bytes)
                        .ok()
                        .map(Box::new)?;
                    let _ = write_cached_stats(&cache_dir, &bytes);
                    Some(parsed)
                });
            let _ = tx.send(MarketMessage::StatsLoaded(loaded));
            repaint_ctx.request_repaint();
        });
    }

    fn start_refresh(&mut self, ctx: &egui::Context, refresh_previews: bool) {
        if self.loading_index {
            if refresh_previews {
                self.pending_preview_refresh = true;
            }
            return;
        }
        if refresh_previews {
            self.pending_preview_refresh = true;
        }
        self.started_initial_load = true;
        self.loading_index = true;
        self.last_error = None;
        self.previews
            .retain(|_, v| !matches!(v, PreviewEntry::Failed));
        let cache_dir = self.services.paths().cache_dir;
        if self.index.is_none() {
            if let Some(cached) = read_cached_index(&cache_dir) {
                self.index = Some(cached);
            }
        }
        let tx = self.tx.clone();
        let repaint_ctx = ctx.clone();
        let services = Arc::clone(&self.services);
        thread::spawn(move || {
            let result = services
                .http_get_bytes(DEFAULT_INDEX_URL, MAX_INDEX_BYTES)
                .map_err(|e| {
                    crate::i18n::t_cur_fmt(
                        "errors.marketplace.network_failed",
                        &[("err", &e.to_string())],
                    )
                })
                .and_then(|bytes| {
                    let parsed = serde_json::from_slice::<CommunityIndex>(&bytes)
                        .map(Box::new)
                        .map_err(|e| {
                            crate::i18n::t_cur_fmt(
                                "errors.marketplace.index_parse_failed",
                                &[("err", &e.to_string())],
                            )
                        })?;
                    let _ = write_cached_index(&cache_dir, &bytes);
                    Ok(parsed)
                });
            let _ = tx.send(MarketMessage::IndexLoaded(result));
            repaint_ctx.request_repaint();
        });
    }

    pub fn request_preview_with_key(&mut self, url: &str, cache_key: &str, ctx: &egui::Context) {
        self.enqueue_preview(url, cache_key, self.bypass_preview_disk_cache, ctx);
    }

    pub fn retry_preview_with_key(&mut self, url: &str, cache_key: &str, ctx: &egui::Context) {
        if matches!(self.previews.get(cache_key), Some(PreviewEntry::Failed)) {
            self.previews.remove(cache_key);
        }
        self.enqueue_preview(url, cache_key, true, ctx);
    }

    fn enqueue_preview(
        &mut self,
        url: &str,
        cache_key: &str,
        bypass_disk_cache: bool,
        ctx: &egui::Context,
    ) {
        if self.previews.contains_key(cache_key) {
            return;
        }
        let owned_key = cache_key.to_owned();
        self.previews
            .insert(owned_key.clone(), PreviewEntry::Loading);
        self.preview_queue.push_back(PreviewJob {
            url: url.to_owned(),
            cache_key: owned_key,
            generation: self.preview_generation,
            bypass_disk_cache,
        });
        self.pump_preview_queue(ctx);
    }

    fn pump_preview_queue(&mut self, ctx: &egui::Context) {
        while self.active_preview_downloads < MAX_CONCURRENT_PREVIEWS {
            let Some(job) = self.preview_queue.pop_front() else {
                break;
            };
            self.active_preview_downloads += 1;
            let cache_dir = self.services.paths().cache_dir;
            let tx = self.tx.clone();
            let repaint_ctx = ctx.clone();
            let services = Arc::clone(&self.services);
            thread::spawn(move || {
                let decode_png = |bytes: &[u8]| -> Result<(usize, usize, Vec<u8>), String> {
                    let pixmap = tiny_skia::Pixmap::decode_png(bytes).map_err(|e| {
                        crate::i18n::t_cur_fmt(
                            "errors.marketplace.preview_decode_failed",
                            &[("err", &e.to_string())],
                        )
                    })?;
                    Ok((
                        pixmap.width() as usize,
                        pixmap.height() as usize,
                        pixmap.data().to_vec(),
                    ))
                };
                let load_from_disk = || {
                    read_cached_preview(&cache_dir, &job.cache_key, PREVIEW_CACHE_MAX_AGE)
                        .and_then(|bytes| decode_png(&bytes).ok())
                };
                let fetch_from_network = || {
                    services
                        .http_get_bytes(&job.url, MAX_PREVIEW_BYTES)
                        .map_err(|e| {
                            crate::i18n::t_cur_fmt(
                                "errors.marketplace.preview_download_failed",
                                &[("err", &e.to_string())],
                            )
                        })
                        .and_then(|bytes| {
                            let decoded = decode_png(&bytes)?;
                            let _ = write_cached_preview(&cache_dir, &job.cache_key, &bytes);
                            Ok(decoded)
                        })
                };
                let result = if job.bypass_disk_cache {
                    match fetch_from_network() {
                        Ok(decoded) => Ok(decoded),
                        Err(err) => load_from_disk().ok_or(err),
                    }
                } else {
                    load_from_disk().map(Ok).unwrap_or_else(fetch_from_network)
                };
                let _ = tx.send(MarketMessage::PreviewLoaded {
                    cache_key: job.cache_key,
                    generation: job.generation,
                    result,
                });
                repaint_ctx.request_repaint();
            });
        }
    }

    pub fn request_install(
        &mut self,
        entry: CommunityPackEntry,
        packs_dir: PathBuf,
        ctx: &egui::Context,
    ) {
        self.enqueue_install(entry, packs_dir, false, ctx);
    }

    /// Downloads and replaces an already-installed pack without enabling it or
    /// changing its layer order.
    pub fn request_update(
        &mut self,
        entry: CommunityPackEntry,
        packs_dir: PathBuf,
        ctx: &egui::Context,
    ) {
        self.enqueue_install(entry, packs_dir, true, ctx);
    }

    /// Queues in-place updates for all provided packs (deduplicating active/queued
    /// entries) and returns the number of newly enqueued jobs.
    pub fn request_update_all(
        &mut self,
        entries: Vec<CommunityPackEntry>,
        packs_dir: PathBuf,
        ctx: &egui::Context,
    ) -> usize {
        let mut added = 0usize;
        for entry in entries {
            if self.enqueue_install_deferred(entry, packs_dir.clone(), true) {
                added += 1;
            }
        }
        self.pump_install_queue(ctx);
        added
    }

    fn enqueue_install(
        &mut self,
        entry: CommunityPackEntry,
        packs_dir: PathBuf,
        preserve_activation: bool,
        ctx: &egui::Context,
    ) {
        if self.enqueue_install_deferred(entry, packs_dir, preserve_activation) {
            self.pump_install_queue(ctx);
        }
    }

    fn enqueue_install_deferred(
        &mut self,
        entry: CommunityPackEntry,
        packs_dir: PathBuf,
        preserve_activation: bool,
    ) -> bool {
        let key = entry.unique_key();
        if !self.installing.insert(key.clone()) {
            return false;
        }
        self.install_errors.remove(&key);
        self.install_queue.push_back(InstallJob {
            key,
            entry,
            packs_dir,
            preserve_activation,
        });
        true
    }

    fn pump_install_queue(&mut self, ctx: &egui::Context) {
        while self.active_install_downloads < MAX_CONCURRENT_INSTALLS {
            let Some(job) = self.install_queue.pop_front() else {
                break;
            };
            self.active_install_downloads += 1;
            let release_url = job.entry.resolved_release_download_url(self.stats.as_ref());
            let tx = self.tx.clone();
            let repaint_ctx = ctx.clone();
            let services = Arc::clone(&self.services);
            thread::spawn(move || {
                let result =
                    download_pack_bytes(services.as_ref(), &job.entry, release_url.as_deref())
                        .and_then(|bytes| install_pack_bytes(&job.entry, &bytes, &job.packs_dir));
                let _ = tx.send(MarketMessage::PackInstalled {
                    key: job.key,
                    entry: Box::new(job.entry),
                    preserve_activation: job.preserve_activation,
                    result,
                });
                repaint_ctx.request_repaint();
            });
        }
    }

    /// Drains completed background requests and returns newly installed packs.
    pub fn poll(&mut self, ctx: &egui::Context) -> Vec<InstalledPackOutcome> {
        let mut installed = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                MarketMessage::IndexLoaded(result) => {
                    self.loading_index = false;
                    match result {
                        Ok(index) => {
                            if self.pending_preview_refresh {
                                self.pending_preview_refresh = false;
                                self.preview_generation = self.preview_generation.wrapping_add(1);
                                self.previews.clear();
                                self.preview_queue.clear();
                                self.lightbox_preview = None;
                                self.bypass_preview_disk_cache = true;
                            } else {
                                let valid_keys: HashSet<String> = index
                                    .packs
                                    .iter()
                                    .flat_map(|entry| {
                                        [ThemeVariant::Light, ThemeVariant::Dark]
                                            .into_iter()
                                            .filter_map(|theme| {
                                                entry
                                                    .preview_request_for_theme(theme)
                                                    .map(|(_, key)| key)
                                            })
                                    })
                                    .collect();
                                self.previews.retain(|k, _| valid_keys.contains(k));
                                self.preview_queue
                                    .retain(|job| valid_keys.contains(&job.cache_key));
                                if self
                                    .lightbox_preview
                                    .as_ref()
                                    .is_some_and(|(_, key)| !valid_keys.contains(key))
                                {
                                    self.lightbox_preview = None;
                                }
                            }
                            self.index = Some(*index);
                            self.last_error = None;
                        }
                        Err(err) => {
                            self.pending_preview_refresh = false;
                            self.last_error = Some(err);
                        }
                    }
                }
                MarketMessage::StatsLoaded(stats) => {
                    self.loading_stats = false;
                    if let Some(parsed) = stats {
                        self.stats = Some(*parsed);
                    }
                }
                MarketMessage::PreviewLoaded {
                    cache_key,
                    generation,
                    result,
                } => {
                    self.active_preview_downloads = self.active_preview_downloads.saturating_sub(1);
                    if generation == self.preview_generation {
                        match result {
                            Ok((w, h, rgba)) => {
                                let image =
                                    egui::ColorImage::from_rgba_premultiplied([w, h], &rgba);
                                let handle = ctx.load_texture(
                                    format!("market_preview:{generation}:{cache_key}"),
                                    image,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.previews.insert(cache_key, PreviewEntry::Ready(handle));
                            }
                            Err(_) => {
                                self.previews.insert(cache_key, PreviewEntry::Failed);
                            }
                        }
                    }
                    self.pump_preview_queue(ctx);
                }
                MarketMessage::PackInstalled {
                    key,
                    entry,
                    preserve_activation,
                    result,
                } => {
                    self.active_install_downloads = self.active_install_downloads.saturating_sub(1);
                    self.installing.remove(&key);
                    match result {
                        Ok(path) => {
                            self.install_errors.remove(&key);
                            installed.push(InstalledPackOutcome {
                                entry: *entry,
                                path,
                                preserve_activation,
                            });
                        }
                        Err(err) => {
                            self.install_errors.insert(key, err);
                        }
                    }
                    self.pump_install_queue(ctx);
                }
            }
        }
        installed
    }
}

fn cached_index_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("index.json")
}

fn cached_stats_path(cache_dir: &Path) -> PathBuf {
    cache_dir.join("stats.json")
}

pub fn read_cached_stats(cache_dir: &Path) -> Option<CommunityStats> {
    let path = cached_stats_path(cache_dir);
    let meta = fs::metadata(&path).ok()?;
    if meta.len() == 0 || meta.len() as usize > MAX_STATS_BYTES {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    serde_json::from_slice::<CommunityStats>(&bytes).ok()
}

pub fn write_cached_stats(cache_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX_STATS_BYTES {
        return Err(crate::i18n::t_cur("errors.marketplace.stats_cache_too_large").to_owned());
    }
    write_bytes_atomic(&cached_stats_path(cache_dir), bytes)
}

fn matches_expected_integrity(entry: &CommunityPackEntry, bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_PACK_BYTES {
        return false;
    }
    if entry.size_bytes > 0 && bytes.len() as u64 != entry.size_bytes {
        return false;
    }
    let expected_sha = entry.sha256.trim();
    if expected_sha.len() != 64 || !expected_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    sha256_hex(bytes).eq_ignore_ascii_case(expected_sha)
}

/// Downloads a pack, trying the rolling Release asset first when provided so
/// GitHub Releases records the download, and falling back to the raw/external URL
/// if the Release asset is unavailable or fails integrity verification.
pub fn download_pack_bytes(
    services: &dyn PlatformServices,
    entry: &CommunityPackEntry,
    release_url: Option<&str>,
) -> Result<Vec<u8>, String> {
    if let Some(url) = release_url.map(str::trim).filter(|u| !u.is_empty()) {
        if let Ok(bytes) = services.http_get_bytes(url, MAX_PACK_BYTES) {
            if matches_expected_integrity(entry, &bytes) {
                return Ok(bytes);
            }
        }
    }
    entry.resolved_download_url().and_then(|url| {
        services.http_get_bytes(&url, MAX_PACK_BYTES).map_err(|e| {
            crate::i18n::t_cur_fmt(
                "errors.marketplace.download_failed",
                &[("err", &e.to_string())],
            )
        })
    })
}

fn dir_file_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = fs::metadata(&path) {
            if meta.is_dir() {
                total = total.saturating_add(dir_file_bytes(&path));
            } else {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Removes marketplace index, stats, and preview cache files on disk and returns
/// the approximate number of bytes freed.
pub fn clear_disk_cache(cache_dir: &Path) -> Result<u64, String> {
    let mut freed = 0_u64;
    for file_path in [cached_index_path(cache_dir), cached_stats_path(cache_dir)] {
        if let Ok(meta) = fs::metadata(&file_path) {
            freed = freed.saturating_add(meta.len());
            fs::remove_file(&file_path).map_err(|e| {
                crate::i18n::t_cur_fmt(
                    "errors.marketplace.delete_cache_failed",
                    &[
                        ("path", &file_path.display().to_string()),
                        ("err", &e.to_string()),
                    ],
                )
            })?;
        }
    }
    let previews_dir = cache_dir.join("previews");
    if previews_dir.exists() {
        freed = freed.saturating_add(dir_file_bytes(&previews_dir));
        fs::remove_dir_all(&previews_dir).map_err(|e| {
            crate::i18n::t_cur_fmt(
                "errors.marketplace.clear_preview_dir_failed",
                &[
                    ("path", &previews_dir.display().to_string()),
                    ("err", &e.to_string()),
                ],
            )
        })?;
    }
    Ok(freed)
}

pub fn preview_cache_path(cache_dir: &Path, cache_key: &str) -> PathBuf {
    cache_dir
        .join("previews")
        .join(format!("{}.png", sha256_hex(cache_key.as_bytes())))
}

fn unique_temp_path(dest: &Path, label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    parent.join(format!(".{name}.{label}.{}.{seq}.tmp", std::process::id()))
}

fn write_bytes_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            crate::i18n::t_cur_fmt(
                "errors.marketplace.create_cache_dir_failed",
                &[("err", &e.to_string())],
            )
        })?;
    }
    let tmp = unique_temp_path(dest, "cache");
    fs::write(&tmp, bytes).map_err(|e| {
        crate::i18n::t_cur_fmt(
            "errors.marketplace.write_cache_tmp_failed",
            &[("err", &e.to_string())],
        )
    })?;
    if let Err(err) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(crate::i18n::t_cur_fmt(
            "errors.marketplace.commit_cache_failed",
            &[("err", &err.to_string())],
        ));
    }
    Ok(())
}

pub fn read_cached_index(cache_dir: &Path) -> Option<CommunityIndex> {
    let path = cached_index_path(cache_dir);
    let meta = fs::metadata(&path).ok()?;
    if meta.len() == 0 || meta.len() as usize > MAX_INDEX_BYTES {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    serde_json::from_slice::<CommunityIndex>(&bytes).ok()
}

pub fn write_cached_index(cache_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX_INDEX_BYTES {
        return Err(crate::i18n::t_cur("errors.marketplace.index_cache_too_large").to_owned());
    }
    write_bytes_atomic(&cached_index_path(cache_dir), bytes)
}

pub fn read_cached_preview(
    cache_dir: &Path,
    cache_key: &str,
    max_age: Duration,
) -> Option<Vec<u8>> {
    let path = preview_cache_path(cache_dir, cache_key);
    let meta = fs::metadata(&path).ok()?;
    if meta.len() == 0 || meta.len() as usize > MAX_PREVIEW_BYTES {
        return None;
    }
    if let Ok(modified) = meta.modified() {
        if let Ok(age) = SystemTime::now().duration_since(modified) {
            if age > max_age {
                return None;
            }
        }
    }
    fs::read(&path).ok()
}

pub fn write_cached_preview(cache_dir: &Path, cache_key: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > MAX_PREVIEW_BYTES {
        return Err(crate::i18n::t_cur("errors.marketplace.preview_cache_too_large").to_owned());
    }
    write_bytes_atomic(&preview_cache_path(cache_dir, cache_key), bytes)
}

pub fn resolve_repo_relative_url(rel: &str) -> Result<String, String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err(crate::i18n::t_cur("errors.marketplace.rel_path_empty").to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.starts_with('/')
        || trimmed.ends_with('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.contains('?')
        || trimmed.contains('#')
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || trimmed
            .chars()
            .any(|c| c.is_ascii_control() || c.is_whitespace())
        || trimmed.split('/').any(str::is_empty)
    {
        return Err(crate::i18n::t_cur("errors.marketplace.rel_path_invalid").to_owned());
    }
    if trimmed.contains("://") {
        return Err(crate::i18n::t_cur("errors.marketplace.rel_path_scheme").to_owned());
    }
    Ok(format!("{RAW_BASE_URL}{trimmed}"))
}

fn is_png_path(path: &str) -> bool {
    path.trim().to_ascii_lowercase().ends_with(".png")
}

/// Validates SHA-256 (when declared), writes to a temp file, validates the pack
/// schema, and atomically replaces the destination inside `packs_dir`.
pub fn install_pack_bytes(
    entry: &CommunityPackEntry,
    bytes: &[u8],
    packs_dir: &Path,
) -> Result<PathBuf, String> {
    if bytes.is_empty() {
        return Err(crate::i18n::t_cur("errors.marketplace.empty_download").to_owned());
    }
    if bytes.len() > MAX_PACK_BYTES {
        return Err(crate::i18n::t_cur_fmt(
            "errors.marketplace.file_too_large",
            &[("limit", &MAX_PACK_BYTES.to_string())],
        ));
    }
    if let Some(required) = entry
        .min_ffc_version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let current = env!("CARGO_PKG_VERSION");
        if !is_version_compatible(current, required) {
            return Err(crate::i18n::t_cur_fmt(
                "errors.marketplace.version_required",
                &[("required", required), ("current", current)],
            ));
        }
    }
    if entry.size_bytes > 0 && bytes.len() as u64 != entry.size_bytes {
        return Err(crate::i18n::t_cur_fmt(
            "errors.marketplace.size_mismatch",
            &[
                ("expected", &entry.size_bytes.to_string()),
                ("actual", &bytes.len().to_string()),
            ],
        ));
    }
    let expected_sha = entry.sha256.trim();
    if expected_sha.is_empty() {
        return Err(crate::i18n::t_cur("errors.marketplace.missing_sha256").to_owned());
    }
    if expected_sha.len() != 64 || !expected_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(crate::i18n::t_cur("errors.marketplace.invalid_sha256").to_owned());
    }
    let actual_sha = sha256_hex(bytes);
    if !actual_sha.eq_ignore_ascii_case(expected_sha) {
        return Err(crate::i18n::t_cur("errors.marketplace.sha256_mismatch").to_owned());
    }

    let filename = entry.local_filename()?;
    fs::create_dir_all(packs_dir).map_err(|e| {
        crate::i18n::t_cur_fmt(
            "errors.marketplace.create_packs_dir_failed",
            &[("err", &e.to_string())],
        )
    })?;
    let dest = packs_dir.join(&filename);
    let tmp = unique_temp_path(&dest, "download");
    fs::write(&tmp, bytes).map_err(|e| {
        crate::i18n::t_cur_fmt(
            "errors.marketplace.write_tmp_failed",
            &[("err", &e.to_string())],
        )
    })?;

    let validation = match entry.kind {
        CommunityPackKind::Cursor => CursorPack::from_file(&tmp).map(|_| ()),
        CommunityPackKind::Motion => MotionPack::from_file(&tmp).map(|_| ()),
        CommunityPackKind::Attachment => AttachmentPack::from_file(&tmp).map(|_| ()),
    };
    if let Err(err) = validation {
        let _ = fs::remove_file(&tmp);
        return Err(crate::i18n::t_cur_fmt(
            "errors.marketplace.pack_validate_failed",
            &[("err", &err)],
        ));
    }

    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(crate::i18n::t_cur_fmt(
            "errors.marketplace.save_pack_failed",
            &[("err", &err.to_string())],
        ));
    }
    Ok(dest)
}

fn parse_semver_triple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_version_compatible(current: &str, required: &str) -> bool {
    match (parse_semver_triple(current), parse_semver_triple(required)) {
        (Some(cur), Some(req)) => cur >= req,
        // If a pack declares an unparseable minimum version string, fail closed.
        (_, None) => false,
        (None, Some(_)) => true,
    }
}

/// Returns `true` only when `remote` is strictly newer than `installed`.
/// Falls back to normalized inequality for non-semver version strings so local
/// pre-release/dev builds with a higher semver are never downgraded.
pub fn is_newer_version(remote: &str, installed: &str) -> bool {
    let remote = remote.trim();
    let installed = installed.trim();
    if remote.is_empty() || remote == installed {
        return false;
    }
    match (parse_semver_triple(remote), parse_semver_triple(installed)) {
        (Some(r), Some(i)) => r > i,
        _ => remote.trim_start_matches(['v', 'V']) != installed.trim_start_matches(['v', 'V']),
    }
}

/// Returns a non-blocking warning message if a pack declares a `min_ffc_version`
/// higher than (or unparseable relative to) `current`.
pub fn min_version_warning(min_ffc_version: Option<&str>, current: &str) -> Option<String> {
    let required = min_ffc_version.map(str::trim).filter(|s| !s.is_empty())?;
    if !is_version_compatible(current, required) {
        Some(crate::i18n::t_cur_fmt(
            "errors.marketplace.min_version_warning",
            &[("required", required), ("current", current)],
        ))
    } else {
        None
    }
}

/// Pure-Rust FIPS 180-4 SHA-256 digest returned as lowercase hexadecimal.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for block in padded.chunks_exact(64) {
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *slot =
                u32::from_be_bytes([block[off], block[off + 1], block[off + 2], block[off + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}

#[cfg(test)]
#[path = "tests/marketplace.rs"]
mod tests;
