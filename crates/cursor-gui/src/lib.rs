use cursor_platform::{FileDialogKind, PlatformServices};
#[cfg(target_os = "macos")]
use cursor_platform_macos::cursor_shape::{macos_cursor_mappings_path, MacCursorMappings};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

mod font_fetch;
mod i18n;
mod launch;
#[cfg(target_os = "macos")]
mod macos_mappings;
mod markdown;
mod marketplace;
mod md3_theme;
mod native_window;
mod pack_io;
mod pack_raster;
mod pages;
mod preview;
mod seed_color_picker;
mod shell;
mod updater;
mod widgets;
#[cfg(windows)]
mod win_polling;
mod zip_extract;

pub use launch::{
    capture_status_signal_path, elevate_request_signal_path, pending_import_signal_path, run_gui,
    run_gui_with_commands, run_gui_with_import, run_gui_with_options, run_gui_with_services,
    update_quit_signal_path, SettingsCommand, SettingsPoll,
};

use pack_io::*;
use pages::about::*;
use widgets::*;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use std::time::Instant;

use cursor_core::{
    Config, CursorKind, MotionEventKind, MotionPack, MotionRegistry, ThemeVariant,
    TransitionCenterMode, TransitionConfig, TransitionStyle,
};
#[cfg(windows)]
use cursor_platform_win::fingerprint_store::{custom_fingerprints_path, FingerprintConfigFile};
#[cfg(windows)]
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{RenderError, RigVectorRenderer, SceneAnimator};
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use md3_theme::{
    apply_md3_theme, curve_preview, md3_card, md3_switch_row, semibold_family, LayoutTokens,
    Md3Tokens,
};

static DEBUG_MODE: AtomicBool = AtomicBool::new(false);

pub fn set_debug_mode(enabled: bool) {
    DEBUG_MODE.store(enabled, Ordering::Relaxed);
}

pub fn is_debug_mode() -> bool {
    DEBUG_MODE.load(Ordering::Relaxed)
        || std::env::var("FFC_DEBUG_MODE").is_ok_and(|value| value == "1")
}

fn version_label(debug: bool) -> String {
    if debug {
        env!("FFC_GIT_SHA").to_owned()
    } else {
        format!("v{}", env!("CARGO_PKG_VERSION"))
    }
}

#[cfg(test)]
mod version_label_tests {
    use super::version_label;

    #[test]
    fn normal_version_label_keeps_semver_prefix() {
        assert_eq!(
            version_label(false),
            format!("v{}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn debug_version_label_starts_with_eight_hex_sha_characters() {
        let label = version_label(true);
        let sha = label.strip_suffix("-dirty").unwrap_or(&label);
        assert_eq!(sha.len(), 8);
        assert!(sha.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
}

pub(crate) fn display_version_label() -> String {
    version_label(is_debug_mode())
}

pub(crate) fn raw_version_for_diag() -> &'static str {
    if is_debug_mode() {
        env!("FFC_GIT_SHA")
    } else {
        env!("CARGO_PKG_VERSION")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IssueTemplate {
    BugReport,
    FeatureRequest,
    Question,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Preview,
    Playground,
    Appearance,
    Attachments,
    Marketplace,
    Motion,
    Buttons,
    Fingerprints,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(windows)]
enum FingerprintTab {
    Custom,
    Builtin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(target_os = "macos")]
enum MacFingerprintTab {
    Custom,
    Builtin,
}

#[derive(Debug, Clone, Copy)]
#[cfg(target_os = "macos")]
enum MacCaptureMode {
    Countdown {
        deadline: Instant,
    },
    Recording {
        deadline: Instant,
        captured: usize,
        last_seed: Option<i32>,
        fallback_sample_at: Instant,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(any(windows, target_os = "macos"))]
enum HotkeySlot {
    TogglePause,
    OpenGui,
    #[cfg(windows)]
    CaptureFingerprint,
    #[cfg(windows)]
    ToggleExcludeFromCapture,
    #[cfg(target_os = "macos")]
    CaptureCursor,
}

#[derive(Debug, Clone, Copy)]
#[cfg(windows)]
enum CaptureMode {
    Countdown {
        deadline: Instant,
    },
    Recording {
        deadline: Instant,
        last_raw: isize,
        captured: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttachmentPageTab {
    Configure,
    Apply,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttachmentMotionTab {
    Move,
    Left,
    Right,
    Middle,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonAnimTab {
    Left,
    Right,
    Middle,
    Finder,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextStateTab {
    Idle,
    Dragging,
    TextSelecting,
    HoverLink,
    Busy,
}

impl ContextStateTab {
    const fn slot(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Dragging => "dragging",
            Self::TextSelecting => "text-selecting",
            Self::HoverLink => "hover-link",
            Self::Busy => "busy",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Idle => crate::i18n::t_cur("context_state.idle"),
            Self::Dragging => crate::i18n::t_cur("context_state.dragging"),
            Self::TextSelecting => crate::i18n::t_cur("context_state.text_selecting"),
            Self::HoverLink => crate::i18n::t_cur("context_state.hover_link"),
            Self::Busy => crate::i18n::t_cur("context_state.busy"),
        }
    }

    fn trigger_desc(self) -> &'static str {
        match self {
            Self::Idle => crate::i18n::t_cur("context_state.idle_desc"),
            Self::Dragging => crate::i18n::t_cur("context_state.dragging_desc"),
            Self::TextSelecting => crate::i18n::t_cur("context_state.text_selecting_desc"),
            Self::HoverLink => crate::i18n::t_cur("context_state.hover_link_desc"),
            Self::Busy => crate::i18n::t_cur("context_state.busy_desc"),
        }
    }

    pub(crate) const fn needs_test_strip(self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub(crate) const fn preview_cursor_kind(self) -> CursorKind {
        match self {
            Self::Idle => CursorKind::Normal,
            Self::Dragging => CursorKind::Grabbing,
            Self::TextSelecting => CursorKind::Text,
            Self::HoverLink => CursorKind::Pointer,
            Self::Busy => CursorKind::Wait,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonEventSubTab {
    Click,
    DoubleClick,
    LongPress,
    Scroll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigLoadState {
    /// On-disk configuration has been loaded (or confirmed absent via `ErrorKind::NotFound`),
    /// so `last_saved_config` is a trustworthy 3-way merge baseline.
    Ready,
    /// Config file exists on disk, but initial load hit a transient lock timeout or sharing
    /// conflict. Editing and saving are blocked until the real snapshot is loaded.
    PendingRetry {
        reason: String,
        retry_after: Instant,
    },
    /// Config file exists on disk, but failed JSON parsing or hit a non-transient I/O error
    /// (e.g. persistent permission error). Editing and saving stay blocked to protect the
    /// original file while periodically re-checking for recovery.
    LoadFailed {
        reason: String,
        next_check_after: Instant,
    },
}

fn classify_config_load_error(err: &ConfigStoreError) -> (ConfigLoadState, String) {
    let now = Instant::now();
    if err.is_transient_contention() {
        let reason = crate::i18n::t_cur_fmt("app.config_busy_retry", &[("err", &err.to_string())]);
        (
            ConfigLoadState::PendingRetry {
                reason: reason.clone(),
                retry_after: now + std::time::Duration::from_millis(120),
            },
            reason,
        )
    } else {
        let reason = match err {
            ConfigStoreError::Json(jerr) => {
                crate::i18n::t_cur_fmt("app.config_corrupt_paused", &[("err", &jerr.to_string())])
            }
            ConfigStoreError::Io(ierr) => crate::i18n::t_cur_fmt(
                "app.config_read_failed_paused",
                &[("err", &ierr.to_string())],
            ),
        };
        (
            ConfigLoadState::LoadFailed {
                reason: reason.clone(),
                next_check_after: now + std::time::Duration::from_millis(800),
            },
            reason,
        )
    }
}

struct SettingsApp {
    commands: Option<SettingsPoll>,
    services: Arc<dyn PlatformServices>,
    theme_cache: Option<(ThemeVariant, [u8; 3], egui::Theme, Md3Tokens)>,
    config: Config,
    config_path: PathBuf,
    packs_dir: PathBuf,
    installed_packs: Vec<PackListEntry>,
    installed_motion_packs: Vec<MotionPackListEntry>,
    installed_attachment_packs: Vec<AttachmentPackListEntry>,
    page: NavPage,
    button_tab: ButtonAnimTab,
    button_event_tab: ButtonEventSubTab,
    context_state_tab: ContextStateTab,
    context_drag_test_pos: f32,
    #[cfg(windows)]
    fp_tab: FingerprintTab,
    #[cfg(target_os = "macos")]
    mac_mappings: MacCursorMappings,
    #[cfg(target_os = "macos")]
    mac_mappings_path: PathBuf,
    #[cfg(target_os = "macos")]
    mac_mappings_dirty: bool,
    #[cfg(target_os = "macos")]
    mac_capture_mode: Option<MacCaptureMode>,
    #[cfg(target_os = "macos")]
    mac_fp_tab: MacFingerprintTab,
    #[cfg(windows)]
    fp_path: PathBuf,
    #[cfg(windows)]
    fp_config: FingerprintConfigFile,
    #[cfg(windows)]
    std_tracker: CursorTracker,
    #[cfg(windows)]
    fp_dirty: bool,
    #[cfg(windows)]
    shell_class_input: String,
    #[cfg(windows)]
    fp_capture: Option<CaptureMode>,
    #[cfg(any(windows, target_os = "macos"))]
    recording_hotkey: Option<HotkeySlot>,
    dirty: bool,
    status_text: String,
    preview_kind: CursorKind,
    preview_renderer: RigVectorRenderer,
    motion_registry: MotionRegistry,
    preview_scene: SceneAnimator,
    preview_input: preview::PreviewInput,
    preview_texture: Option<egui::TextureHandle>,
    attachment_packs: Vec<cursor_core::AttachmentPack>,
    attachment_page_tab: AttachmentPageTab,
    attachment_motion_tab: AttachmentMotionTab,
    attachment_event_sub_tab: ButtonEventSubTab,
    attachment_context_tab: ContextStateTab,
    selected_attachment_profile_id: String,
    selected_attachment_entry_idx: usize,
    attachment_packs_dirty: bool,
    show_hotspot: bool,
    issue_template: IssueTemplate,
    issue_title: String,
    issue_draft: String,
    issue_feedback: Option<String>,
    static_sync_prompt_visible: bool,
    pack_raster_expanded: bool,
    /// Last observed Windows `CursorBaseSize` (None when unavailable on this platform).
    system_cursor_base_size: Option<u32>,
    last_synced_static: Option<StaticCursorKey>,
    last_seen_static: StaticCursorKey,
    pending_import: Option<PendingPackImport>,
    hide_tray_alert_open: bool,
    confirm_reset_all_config: bool,
    marketplace: marketplace::MarketplaceState,
    updater: updater::UpdaterState,
    last_saved_config: Config,
    last_config_sig: Option<ConfigFileSignature>,
    config_load_state: ConfigLoadState,
    last_config_poll: Instant,
    config_save_retry_after: Option<Instant>,
    last_import_poll: Instant,
    #[cfg(windows)]
    last_fp_poll: Instant,
    #[cfg(windows)]
    last_fp_mtime: Option<std::time::SystemTime>,
    #[cfg(windows)]
    fp_save_retry_after: Option<Instant>,
    status_updated_this_frame: bool,
    min_window_size_scale_factor: Option<f32>,
    last_known_window_size: [f32; 2],
    pending_window_size: Option<([f32; 2], Instant)>,
    font_fetch_rx: Option<std::sync::mpsc::Receiver<Result<font_fetch::DownloadedFonts, String>>>,
    font_downloading: Option<font_fetch::FontVariant>,
    start_time: Instant,
    last_frame: Instant,
}

impl SettingsApp {
    fn pick_file(&mut self, kind: FileDialogKind) -> Option<PathBuf> {
        match self.services.pick_file(kind) {
            Ok(path) => path,
            Err(err) => {
                self.status_text =
                    crate::i18n::t_cur_fmt("app.file_picker_failed", &[("err", &err.to_string())]);
                None
            }
        }
    }

    fn open_packs_folder(&mut self) {
        if let Err(err) = self.services.open_folder(&self.packs_dir) {
            self.status_text =
                crate::i18n::t_cur_fmt("app.open_dir_failed", &[("err", &err.to_string())]);
        }
    }

    fn start_font_download_if_missing(&mut self, ctx: egui::Context) {
        let base_dir = font_fetch::app_fonts_dir();
        if let Some(active) = font_fetch::read_active_variant_in(&base_dir) {
            if !active.is_builtin() {
                if let Some((reg, semi)) = font_fetch::load_variant_bytes_in(&base_dir, active) {
                    cursor_render::signal_text::set_external_fonts(Some(reg), Some(semi));
                    md3_theme::install_filide_font(&ctx);
                }
            }
        }
    }

    pub(crate) fn start_font_variant_download(
        &mut self,
        variant: font_fetch::FontVariant,
        ctx: egui::Context,
    ) {
        if self.font_downloading.is_some() {
            return;
        }
        let services = Arc::clone(&self.services);
        let base_dir = font_fetch::app_fonts_dir();
        let (tx, rx) = std::sync::mpsc::channel();
        self.font_downloading = Some(variant);
        self.status_text =
            crate::i18n::t_cur_fmt("app.font_downloading", &[("label", variant.label())]);
        std::thread::spawn(move || {
            let res = font_fetch::download_and_install_variant(&*services, &base_dir, variant);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        self.font_fetch_rx = Some(rx);
    }

    pub(crate) fn select_or_download_font_variant(
        &mut self,
        variant: font_fetch::FontVariant,
        ctx: &egui::Context,
    ) {
        let base_dir = font_fetch::app_fonts_dir();
        if variant.is_builtin() {
            font_fetch::write_active_variant_in(&base_dir, None);
            cursor_render::signal_text::clear_external_fonts();
            md3_theme::install_filide_font(ctx);
            self.status_text = crate::i18n::t_cur("app.font_switched_builtin").to_owned();
            ctx.request_repaint();
            return;
        }
        if let Some((reg, semi)) = font_fetch::load_variant_bytes_in(&base_dir, variant) {
            font_fetch::write_active_variant_in(&base_dir, Some(variant));
            cursor_render::signal_text::set_external_fonts(Some(reg), Some(semi));
            md3_theme::install_filide_font(ctx);
            self.status_text =
                crate::i18n::t_cur_fmt("app.font_switched", &[("label", variant.label())]);
            ctx.request_repaint();
            return;
        }
        self.start_font_variant_download(variant, ctx.clone());
    }

    pub(crate) fn delete_font_variant(
        &mut self,
        variant: font_fetch::FontVariant,
        ctx: &egui::Context,
    ) {
        let base_dir = font_fetch::app_fonts_dir();
        if variant.is_builtin() || !font_fetch::is_variant_installed_in(&base_dir, variant) {
            return;
        }
        let was_active = font_fetch::read_active_variant_in(&base_dir) == Some(variant);
        if let Err(err) = font_fetch::delete_variant_in(&base_dir, variant) {
            self.status_text = err;
            return;
        }
        if was_active {
            let fallback = font_fetch::FontVariant::ALL
                .into_iter()
                .find(|v| font_fetch::is_variant_installed_in(&base_dir, *v));
            if let Some(next) = fallback {
                if let Some((reg, semi)) = font_fetch::load_variant_bytes_in(&base_dir, next) {
                    font_fetch::write_active_variant_in(&base_dir, Some(next));
                    cursor_render::signal_text::set_external_fonts(Some(reg), Some(semi));
                }
            } else {
                font_fetch::write_active_variant_in(&base_dir, None);
                cursor_render::signal_text::clear_external_fonts();
            }
            md3_theme::install_filide_font(ctx);
            ctx.request_repaint();
        }
        self.status_text =
            crate::i18n::t_cur_fmt("app.font_deleted", &[("label", variant.label())]);
    }

    fn poll_font_download(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.font_fetch_rx.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(fonts)) => {
                cursor_render::signal_text::set_external_fonts(
                    Some(fonts.regular),
                    Some(fonts.semibold),
                );
                md3_theme::install_filide_font(ctx);
                let install_dir = fonts.install_dir.display().to_string();
                self.status_text = crate::i18n::t_cur_fmt(
                    "app.font_downloaded_enabled",
                    &[("label", fonts.variant.label()), ("size", &install_dir)],
                );
                self.font_fetch_rx = None;
                self.font_downloading = None;
                ctx.request_repaint();
            }
            Ok(Err(err)) => {
                eprintln!("[font_fetch] background download skipped/failed: {err}");
                self.status_text =
                    crate::i18n::t_cur_fmt("app.font_download_failed", &[("err", &err)]);
                self.font_fetch_rx = None;
                self.font_downloading = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.font_fetch_rx = None;
                self.font_downloading = None;
            }
        }
    }

    #[cfg(test)]
    fn new(config_path: PathBuf) -> Result<Self, RenderError> {
        Self::with_services(config_path, cursor_platform_desktop::native_services())
    }

    #[cfg(test)]
    fn with_services(
        config_path: PathBuf,
        services: Arc<dyn PlatformServices>,
    ) -> Result<Self, RenderError> {
        Self::with_services_and_daemon(config_path, services, None)
    }

    fn with_services_and_daemon(
        config_path: PathBuf,
        services: Arc<dyn PlatformServices>,
        daemon_pid: Option<u32>,
    ) -> Result<Self, RenderError> {
        let (config, last_config_sig, config_load_state, mut status_text) =
            match load_config_with_signature(&config_path) {
                Ok((cfg, sig)) => (
                    cfg,
                    sig,
                    ConfigLoadState::Ready,
                    crate::i18n::t_cur("app.ready").to_owned(),
                ),
                Err(err) if err.is_not_found() => (
                    Config::default(),
                    None,
                    ConfigLoadState::Ready,
                    crate::i18n::t_cur("app.ready").to_owned(),
                ),
                Err(err) => {
                    let (state, reason) = classify_config_load_error(&err);
                    (Config::default(), None, state, reason)
                }
            };
        let notice_path = updater::post_update_notice_path(&services.paths().cache_dir);
        if let Ok(raw_notice) = fs::read_to_string(&notice_path) {
            let _ = fs::remove_file(&notice_path);
            let trimmed = raw_notice.trim();
            if !trimmed.is_empty() {
                status_text = trimmed.to_owned();
            }
        }
        let last_saved_config = config.clone();
        #[cfg(windows)]
        let fp_path = custom_fingerprints_path(&config_path);
        #[cfg(windows)]
        let fp_config = FingerprintConfigFile::load(&fp_path);
        #[cfg(target_os = "macos")]
        let mac_mappings_path = macos_cursor_mappings_path(&config_path);
        #[cfg(target_os = "macos")]
        let mac_mappings = MacCursorMappings::load(&mac_mappings_path);
        let packs_dir = config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .join("packs");
        let installed_packs = scan_packs_dir(&packs_dir);
        let installed_motion_packs = scan_motion_packs_dir(&packs_dir);
        let installed_attachment_packs = scan_attachment_packs_dir(&packs_dir);
        let attachment_packs =
            cursor_core::load_raw_attachment_packs(&config.enabled_attachment_packs);
        let theme_for_preview = config.theme;
        let mut preview_renderer =
            RigVectorRenderer::new(preview::FRAME_SIZE, preview::FRAME_SIZE, theme_for_preview)?;
        let init_cursor_paths = config.active_cursor_pack_paths();
        apply_packs_to_renderer_gui(&mut preview_renderer, &init_cursor_paths);
        let init_motion_paths = config.active_motion_pack_paths();
        let (motion_registry, _) = load_motion_registry_paths_for_gui(&init_motion_paths);
        let preview_scene = SceneAnimator::new(&config, &motion_registry);
        preview_renderer.set_base_scale(4.16 * config.cursor_size_scale);
        preview_renderer.set_seed_color(config.cursor_seed_color);
        let initial_static_key = (
            config.theme,
            config.cursor_seed_color,
            (config.cursor_size_scale * 100.0).round() as u32,
            config.active_cursor_pack_paths(),
        );
        let initial_synced_static = if config.shell_cursor_fallback {
            Some(initial_static_key.clone())
        } else {
            None
        };
        let issue_template = IssueTemplate::BugReport;
        let issue_title = default_issue_title(issue_template).to_owned();
        let diagnostics = services.diagnostics();
        let issue_draft = build_issue_template(
            issue_template,
            &config,
            &diagnostics.os_version,
            diagnostics.elevated,
            diagnostics.system_dpi,
        );
        let resolved_win_size = config.resolved_gui_window_size();
        let system_cursor_base_size = services.system_cursor_base_size();
        #[cfg(windows)]
        let last_fp_mtime = fs::metadata(&fp_path).ok().and_then(|m| m.modified().ok());
        Ok(Self {
            commands: None,
            theme_cache: None,
            config,
            updater: updater::UpdaterState::new(
                Arc::clone(&services),
                config_path.clone(),
                daemon_pid,
            ),
            config_path,
            packs_dir,
            installed_packs,
            installed_motion_packs,
            installed_attachment_packs,
            page: NavPage::Appearance,
            button_tab: ButtonAnimTab::Left,
            button_event_tab: ButtonEventSubTab::Click,
            context_state_tab: ContextStateTab::Idle,
            context_drag_test_pos: 0.5,
            #[cfg(windows)]
            fp_tab: FingerprintTab::Custom,
            #[cfg(target_os = "macos")]
            mac_mappings,
            #[cfg(target_os = "macos")]
            mac_mappings_path,
            #[cfg(target_os = "macos")]
            mac_mappings_dirty: false,
            #[cfg(target_os = "macos")]
            mac_capture_mode: None,
            #[cfg(target_os = "macos")]
            mac_fp_tab: MacFingerprintTab::Custom,
            #[cfg(windows)]
            fp_path,
            #[cfg(windows)]
            fp_config,
            #[cfg(windows)]
            std_tracker: CursorTracker::new_without_hook(),
            #[cfg(windows)]
            fp_dirty: false,
            #[cfg(windows)]
            shell_class_input: String::new(),
            #[cfg(windows)]
            fp_capture: None,
            #[cfg(any(windows, target_os = "macos"))]
            recording_hotkey: None,
            dirty: false,
            status_text,
            preview_kind: CursorKind::Normal,
            preview_renderer,
            motion_registry,
            preview_scene,
            preview_input: preview::PreviewInput::default(),
            preview_texture: None,
            attachment_packs,
            attachment_page_tab: AttachmentPageTab::Configure,
            attachment_motion_tab: AttachmentMotionTab::Move,
            attachment_event_sub_tab: ButtonEventSubTab::Click,
            attachment_context_tab: ContextStateTab::Idle,
            selected_attachment_profile_id: String::new(),
            selected_attachment_entry_idx: 0,
            attachment_packs_dirty: true,
            show_hotspot: false,
            issue_template,
            issue_title,
            issue_draft,
            issue_feedback: None,
            static_sync_prompt_visible: false,
            pack_raster_expanded: false,
            system_cursor_base_size,
            last_synced_static: initial_synced_static,
            last_seen_static: initial_static_key,
            pending_import: None,
            hide_tray_alert_open: false,
            confirm_reset_all_config: false,
            marketplace: marketplace::MarketplaceState::new(Arc::clone(&services)),
            services,
            last_saved_config,
            last_config_sig,
            config_load_state,
            last_config_poll: Instant::now(),
            config_save_retry_after: None,
            last_import_poll: Instant::now(),
            #[cfg(windows)]
            last_fp_poll: Instant::now(),
            #[cfg(windows)]
            last_fp_mtime,
            #[cfg(windows)]
            fp_save_retry_after: None,
            status_updated_this_frame: false,
            min_window_size_scale_factor: None,
            last_known_window_size: resolved_win_size,
            pending_window_size: None,
            font_fetch_rx: None,
            font_downloading: None,
            start_time: Instant::now(),
            last_frame: Instant::now(),
        })
    }

    pub(crate) fn is_config_ready(&self) -> bool {
        matches!(self.config_load_state, ConfigLoadState::Ready)
    }

    pub(crate) fn retry_config_load_now(&mut self) {
        if self.is_config_ready() {
            return;
        }
        let now = Instant::now();
        match &mut self.config_load_state {
            ConfigLoadState::PendingRetry { retry_after, .. } => *retry_after = now,
            ConfigLoadState::LoadFailed {
                next_check_after, ..
            } => *next_check_after = now,
            ConfigLoadState::Ready => {}
        }
    }

    pub(crate) fn poll_config_load_recovery(&mut self, ctx: &egui::Context) {
        let deadline = match &self.config_load_state {
            ConfigLoadState::Ready => return,
            ConfigLoadState::PendingRetry { retry_after, .. } => *retry_after,
            ConfigLoadState::LoadFailed {
                next_check_after, ..
            } => *next_check_after,
        };
        let now = Instant::now();
        if now < deadline {
            let remaining = deadline
                .saturating_duration_since(now)
                .max(std::time::Duration::from_millis(25));
            ctx.request_repaint_after(remaining);
            return;
        }
        // Use a short lock timeout on UI-thread retries so a long-held external lock never
        // stalls window dragging, closing, or frame pacing while waiting to recover.
        match load_config_with_signature_timeout(
            &self.config_path,
            std::time::Duration::from_millis(20),
        ) {
            Ok((disk_cfg, locked_sig)) => {
                self.config_load_state = ConfigLoadState::Ready;
                self.dirty = false;
                self.config_save_retry_after = None;
                self.pending_window_size = None;
                self.last_config_sig = locked_sig;
                self.last_config_poll = Instant::now();
                self.apply_synced_external_config_inner(disk_cfg, true);
                self.set_status(crate::i18n::t_cur("app.config_recovered"));
            }
            Err(err) if err.is_not_found() => {
                self.config_load_state = ConfigLoadState::Ready;
                self.dirty = false;
                self.config_save_retry_after = None;
                self.pending_window_size = None;
                self.last_config_sig = None;
                self.last_config_poll = Instant::now();
                self.set_status(crate::i18n::t_cur("app.ready"));
            }
            Err(err) => {
                let (state, reason) = classify_config_load_error(&err);
                let next_wait = match &state {
                    ConfigLoadState::PendingRetry { retry_after, .. } => retry_after
                        .saturating_duration_since(Instant::now())
                        .max(std::time::Duration::from_millis(50)),
                    ConfigLoadState::LoadFailed {
                        next_check_after, ..
                    } => next_check_after
                        .saturating_duration_since(Instant::now())
                        .max(std::time::Duration::from_millis(100)),
                    ConfigLoadState::Ready => std::time::Duration::from_millis(100),
                };
                self.config_load_state = state;
                self.set_status(reason);
                ctx.request_repaint_after(next_wait);
            }
        }
    }

    pub(crate) fn set_status(&mut self, msg: impl Into<String>) {
        self.status_text = msg.into();
        self.status_updated_this_frame = true;
    }

    pub(crate) fn track_window_resize(
        &mut self,
        current: egui::Vec2,
        is_maximized: bool,
        ctx: &egui::Context,
    ) {
        if is_maximized || !current.x.is_finite() || !current.y.is_finite() {
            return;
        }
        let clamped = Config::clamp_gui_window_size([current.x.round(), current.y.round()]);
        if !self.is_config_ready() {
            // Keep tracking the live viewport size so recovering the real config does not
            // misinterpret the initial window size as a user-initiated drag resize.
            self.last_known_window_size = clamped;
            self.pending_window_size = None;
            return;
        }
        if (clamped[0] - self.last_known_window_size[0]).abs() >= 2.0
            || (clamped[1] - self.last_known_window_size[1]).abs() >= 2.0
        {
            self.last_known_window_size = clamped;
            self.pending_window_size = Some((clamped, Instant::now()));
        }
        if let Some((target, since)) = self.pending_window_size {
            let primary_down = ctx.input(|i| i.pointer.primary_down());
            if !primary_down && since.elapsed() >= std::time::Duration::from_millis(400) {
                self.pending_window_size = None;
                if self.config.gui_window_size != Some(target) && !self.save_window_size(target) {
                    // Re-arm with the standard debounce delay so transient lock/read errors retry cleanly.
                    self.pending_window_size = Some((target, Instant::now()));
                    ctx.request_repaint_after(std::time::Duration::from_millis(400));
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
    }

    pub(crate) fn poll_external_config_reload(&mut self) {
        if !self.is_config_ready()
            || self.dirty
            || self.last_config_poll.elapsed() < std::time::Duration::from_millis(500)
        {
            return;
        }
        self.last_config_poll = Instant::now();
        let Some(observed_sig) = config_file_signature(&self.config_path) else {
            return;
        };
        if Some(observed_sig) == self.last_config_sig {
            return;
        }
        let Ok((disk_cfg, locked_sig)) = load_config_with_signature(&self.config_path) else {
            return;
        };
        self.last_config_sig = locked_sig;
        self.apply_synced_external_config(disk_cfg);
    }

    fn apply_synced_external_config(&mut self, disk_cfg: Config) {
        self.apply_synced_external_config_inner(disk_cfg, false);
    }

    fn apply_synced_external_config_inner(&mut self, disk_cfg: Config, is_initial_recovery: bool) {
        let theme_changed = self.config.theme != disk_cfg.theme;
        let seed_changed = self.config.cursor_seed_color != disk_cfg.cursor_seed_color;
        let scale_changed =
            (self.config.cursor_size_scale - disk_cfg.cursor_size_scale).abs() > f32::EPSILON;
        let cursor_packs_changed =
            self.config.active_cursor_pack_paths() != disk_cfg.active_cursor_pack_paths();
        let motion_packs_changed =
            self.config.active_motion_pack_paths() != disk_cfg.active_motion_pack_paths();
        self.config = disk_cfg.clone();
        self.last_saved_config = disk_cfg;
        if theme_changed || is_initial_recovery {
            self.preview_renderer.set_theme(self.config.theme);
        }
        if seed_changed || is_initial_recovery {
            self.preview_renderer
                .set_seed_color(self.config.cursor_seed_color);
        }
        if scale_changed || is_initial_recovery {
            self.preview_renderer
                .set_base_scale(4.16 * self.config.cursor_size_scale);
        }
        if cursor_packs_changed || is_initial_recovery {
            let active_cursor = self.config.active_cursor_pack_paths();
            let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active_cursor);
        }
        if motion_packs_changed || is_initial_recovery {
            let active_motion = self.config.active_motion_pack_paths();
            let (motion_registry, _) = load_motion_registry_paths_for_gui(&active_motion);
            self.motion_registry = motion_registry;
        }
        self.preview_scene
            .configure(&self.config, &self.motion_registry);
        let static_key = self.current_static_key();
        self.last_seen_static = static_key.clone();
        if is_initial_recovery {
            self.installed_packs = scan_packs_dir(&self.packs_dir);
            self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
            self.last_synced_static = if self.config.shell_cursor_fallback {
                Some(static_key)
            } else {
                None
            };
            self.static_sync_prompt_visible = false;
            let diagnostics = self.services.diagnostics();
            self.issue_draft = build_issue_template(
                self.issue_template,
                &self.config,
                &diagnostics.os_version,
                diagnostics.elevated,
                diagnostics.system_dpi,
            );
        }
    }

    pub(crate) fn save_window_size(&mut self, target: [f32; 2]) -> bool {
        self.save_window_size_with_hook(target, || {})
    }

    fn save_window_size_with_hook(
        &mut self,
        target: [f32; 2],
        after_lock_release: impl FnOnce(),
    ) -> bool {
        if !self.is_config_ready() {
            return false;
        }
        let fallback = self.config.clone();
        match update_config_with_signature(&self.config_path, |disk| {
            let mut on_disk = disk.unwrap_or(fallback);
            on_disk.gui_window_size = Some(target);
            on_disk
        }) {
            Ok((saved, saved_sig)) => {
                after_lock_release();
                if self.dirty {
                    self.config.gui_window_size = Some(target);
                    self.last_saved_config.gui_window_size = Some(target);
                    // Unsaved edits remain pending; clear cached signature so subsequent
                    // reconciliation never skips external fields present in `saved`.
                    self.last_config_sig = None;
                } else {
                    self.last_config_sig = saved_sig;
                    self.apply_synced_external_config(saved);
                }
                true
            }
            Err(err) => {
                self.set_status(crate::i18n::t_cur_fmt(
                    "app.save_window_size_failed",
                    &[("err", &err.to_string())],
                ));
                false
            }
        }
    }

    fn import_and_activate_pack(&mut self, source: &Path) {
        if !self.is_config_ready() {
            self.set_status(crate::i18n::t_cur("app.config_not_ready_import"));
            return;
        }
        match import_pack_file(source, &self.packs_dir) {
            Ok((dest_path, pack)) => {
                let dest_str = dest_path.to_string_lossy().into_owned();
                let name = pack.name.clone();
                let version = pack.version.clone();
                enable_cursor_pack(&mut self.config, dest_str);
                let active = self.config.active_cursor_pack_paths();
                let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                self.installed_packs = scan_packs_dir(&self.packs_dir);
                let msg = if let Some(warn) = marketplace::min_version_warning(
                    self.preview_renderer
                        .active_pack()
                        .min_ffc_version
                        .as_deref(),
                    env!("CARGO_PKG_VERSION"),
                ) {
                    crate::i18n::t_cur_fmt(
                        "app.import_enabled_cursor_warn",
                        &[("name", &name), ("version", &version), ("warn", &warn)],
                    )
                } else {
                    crate::i18n::t_cur_fmt(
                        "app.import_enabled_cursor",
                        &[("name", &name), ("version", &version)],
                    )
                };
                self.set_status(msg);
                // The destination may replace an already active pack at the same path,
                // which the path-based appearance key cannot detect on its own.
                self.static_sync_prompt_visible = true;
                self.dirty = true;
            }
            Err(err) => {
                self.set_status(crate::i18n::t_cur_fmt(
                    "app.import_failed",
                    &[("err", &err)],
                ));
            }
        }
    }

    fn request_import_dialog(&mut self, source: PathBuf) {
        let file_name = source
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| source.to_string_lossy().into_owned());
        let is_ffcpack = source
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ffcpack"));
        let is_ffmpack = source
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ffmpack"));
        let is_ffapack = source
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("ffapack"));
        let kind = if is_ffmpack {
            PendingPackKind::Motion
        } else if is_ffapack {
            PendingPackKind::Attachment
        } else {
            PendingPackKind::Cursor
        };

        let pending = if !source.exists() {
            PendingPackImport {
                source,
                file_name,
                kind,
                pack_name: None,
                pack_version: None,
                error: Some(crate::i18n::t_cur("app.import_file_missing").to_owned()),
            }
        } else if is_ffmpack {
            match MotionPack::from_file(&source) {
                Ok(pack) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Motion,
                    pack_name: Some(pack.name),
                    pack_version: Some(pack.version),
                    error: None,
                },
                Err(err) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Motion,
                    pack_name: None,
                    pack_version: None,
                    error: Some(crate::i18n::t_cur_fmt(
                        "app.import_motion_invalid",
                        &[("err", &err)],
                    )),
                },
            }
        } else if is_ffapack {
            match cursor_core::AttachmentPack::from_file(&source) {
                Ok(pack) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Attachment,
                    pack_name: Some(pack.name),
                    pack_version: Some(pack.version),
                    error: None,
                },
                Err(err) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Attachment,
                    pack_name: None,
                    pack_version: None,
                    error: Some(crate::i18n::t_cur_fmt(
                        "app.import_attachment_invalid",
                        &[("err", &err)],
                    )),
                },
            }
        } else if !is_ffcpack {
            PendingPackImport {
                source,
                file_name,
                kind: PendingPackKind::Cursor,
                pack_name: None,
                pack_version: None,
                error: Some(crate::i18n::t_cur("app.import_unsupported_ext").to_owned()),
            }
        } else {
            match cursor_core::CursorPack::from_file(&source) {
                Ok(pack) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Cursor,
                    pack_name: Some(pack.name),
                    pack_version: Some(pack.version),
                    error: None,
                },
                Err(err) => PendingPackImport {
                    source,
                    file_name,
                    kind: PendingPackKind::Cursor,
                    pack_name: None,
                    pack_version: None,
                    error: Some(crate::i18n::t_cur_fmt(
                        "app.import_cursor_invalid",
                        &[("err", &err)],
                    )),
                },
            }
        };
        self.pending_import = Some(pending);
    }

    fn poll_pending_import(&mut self, ctx: &egui::Context) {
        if !self.is_config_ready() || self.last_import_poll.elapsed().as_millis() < 250 {
            return;
        }
        self.last_import_poll = Instant::now();
        let signal = pending_import_signal_path(&self.config_path);
        if !signal.exists() {
            return;
        }
        if let Ok(raw) = fs::read_to_string(&signal) {
            let _ = fs::remove_file(&signal);
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                self.request_import_dialog(PathBuf::from(trimmed));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
    }

    fn handle_file_drop(&mut self, ctx: &egui::Context, tokens: Md3Tokens) {
        let (hovered, dropped) = ctx.input(|i| {
            let is_hovering = !i.raw.hovered_files.is_empty();
            let paths: Vec<PathBuf> = i
                .raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect();
            (is_hovering, paths)
        });

        if !dropped.is_empty() {
            let chosen = dropped
                .iter()
                .find(|p| {
                    p.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("ffcpack")
                            || ext.eq_ignore_ascii_case("ffmpack")
                            || ext.eq_ignore_ascii_case("ffapack")
                    })
                })
                .cloned()
                .or_else(|| dropped.into_iter().next());
            if let Some(path) = chosen {
                self.request_import_dialog(path);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            return;
        }

        if hovered {
            egui::Area::new(egui::Id::new("pack_drop_overlay"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(0.0, 0.0))
                .interactable(false)
                .show(ctx, |ui| {
                    let screen = ctx.screen_rect();
                    let painter = ui.painter();
                    painter.rect_filled(
                        screen,
                        CornerRadius::ZERO,
                        tokens.surface_container_low.linear_multiply(0.86),
                    );
                    let inset = screen.shrink(18.0);
                    let r = 18.0_f32;
                    let mut pts = Vec::with_capacity(32);
                    let arc_steps = 6usize;
                    let corners = [
                        (
                            egui::pos2(inset.right() - r, inset.top() + r),
                            -std::f32::consts::FRAC_PI_2,
                            0.0_f32,
                        ),
                        (
                            egui::pos2(inset.right() - r, inset.bottom() - r),
                            0.0_f32,
                            std::f32::consts::FRAC_PI_2,
                        ),
                        (
                            egui::pos2(inset.left() + r, inset.bottom() - r),
                            std::f32::consts::FRAC_PI_2,
                            std::f32::consts::PI,
                        ),
                        (
                            egui::pos2(inset.left() + r, inset.top() + r),
                            std::f32::consts::PI,
                            std::f32::consts::PI * 1.5,
                        ),
                    ];
                    for (center, start_a, end_a) in corners {
                        for i in 0..=arc_steps {
                            let t = i as f32 / arc_steps as f32;
                            let a = start_a + (end_a - start_a) * t;
                            pts.push(egui::pos2(center.x + a.cos() * r, center.y + a.sin() * r));
                        }
                    }
                    if let Some(&first) = pts.first() {
                        pts.push(first);
                    }
                    painter.add(egui::Shape::dashed_line(
                        &pts,
                        Stroke::new(2.0_f32, tokens.primary),
                        8.0_f32,
                        6.0_f32,
                    ));
                    let title = painter.layout_no_wrap(
                        crate::i18n::t_cur("app.drop_to_import").to_owned(),
                        egui::FontId::new(18.0, semibold_family()),
                        tokens.primary,
                    );
                    let sub = painter.layout_no_wrap(
                        crate::i18n::t_cur("app.drop_supported_formats").to_owned(),
                        egui::FontId::proportional(13.0),
                        tokens.on_surface_variant,
                    );
                    let center = inset.center();
                    painter.galley(
                        egui::pos2(
                            center.x - title.size().x * 0.5,
                            center.y - title.size().y - 4.0,
                        ),
                        title,
                        tokens.primary,
                    );
                    painter.galley(
                        egui::pos2(center.x - sub.size().x * 0.5, center.y + 6.0),
                        sub,
                        tokens.on_surface_variant,
                    );
                });
        }
    }

    fn render_import_confirm_modal(&mut self, ctx: &egui::Context, tokens: Md3Tokens) {
        let Some(pending) = self.pending_import.clone() else {
            return;
        };

        // Dimmed backdrop covering the main GUI window while the confirmation modal is open.
        egui::Area::new(egui::Id::new("ffcpack_import_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    egui::Color32::from_black_alpha(110),
                );
            });

        egui::Area::new(egui::Id::new("ffcpack_import_modal"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let modal_w = (ctx.screen_rect().width() - 48.0).clamp(260.0, 380.0);
                egui::Frame::new()
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(modal_w);
                        let title = match (pending.kind, pending.error.is_some()) {
                            (PendingPackKind::Motion, true) => crate::i18n::t_cur("app.import_title_motion_err"),
                            (PendingPackKind::Motion, false) => crate::i18n::t_cur("app.import_title_motion"),
                            (PendingPackKind::Attachment, true) => crate::i18n::t_cur("app.import_title_attachment_err"),
                            (PendingPackKind::Attachment, false) => crate::i18n::t_cur("app.import_title_attachment"),
                            (PendingPackKind::Cursor, true) => crate::i18n::t_cur("app.import_title_cursor_err"),
                            (PendingPackKind::Cursor, false) => crate::i18n::t_cur("app.import_title_cursor"),
                        };
                        ui.label(
                            egui::RichText::new(title)
                                .family(semibold_family())
                                .size(17.0)
                                .color(tokens.on_surface),
                        );
                        ui.add_space(10.0);

                        if let Some(err) = &pending.error {
                            ui.label(
                                egui::RichText::new(crate::i18n::t_cur_fmt("app.import_file_label", &[("name", &pending.file_name)]))
                                    .size(13.0)
                                    .color(tokens.on_surface),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(err)
                                    .size(12.5)
                                    .color(tokens.on_surface_variant),
                            );
                        } else {
                            let display_name =
                                pending.pack_name.as_deref().unwrap_or(&pending.file_name);
                            let version_suffix = pending
                                .pack_version
                                .as_deref()
                                .map(|v| format!(" v{v}"))
                                .unwrap_or_default();
                            ui.label(
                                egui::RichText::new(crate::i18n::t_cur_fmt("app.import_confirm_prompt", &[("name", display_name), ("version_suffix", &version_suffix)]))
                                .size(13.5)
                                .color(tokens.on_surface),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(crate::i18n::t_cur_fmt("app.import_filename_label", &[("name", &pending.file_name)]))
                                    .size(12.0)
                                    .color(tokens.on_surface_variant),
                            );
                        }

                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if pending.error.is_none()
                                        && ui
                                            .add_enabled(
                                                self.is_config_ready(),
                                                egui::Button::new(
                                                    egui::RichText::new(crate::i18n::t_cur("app.import_confirm_btn"))
                                                        .size(13.0)
                                                        .color(tokens.on_primary),
                                                )
                                                .fill(tokens.primary)
                                                .corner_radius(CornerRadius::same(16))
                                                .min_size(egui::vec2(92.0, 34.0)),
                                            )
                                            .clicked()
                                    {
                                        match pending.kind {
                                            PendingPackKind::Motion => {
                                                match import_motion_pack_file(
                                                    &pending.source,
                                                    &self.packs_dir,
                                                ) {
                                                    Ok((dest, pack)) => {
                                                        let dest_str =
                                                            dest.to_string_lossy().into_owned();
                                                        enable_motion_pack(
                                                            &mut self.config,
                                                            dest_str,
                                                        );
                                                        self.installed_motion_packs =
                                                            scan_motion_packs_dir(&self.packs_dir);
                                                        let (reg, _) =
                                                            load_motion_registry_paths_for_gui(
                                                                &self
                                                                    .config
                                                                    .active_motion_pack_paths(),
                                                            );
                                                        self.motion_registry = reg;
                                                        let msg = if let Some(warn) =
                                                            marketplace::min_version_warning(
                                                                pack.min_ffc_version.as_deref(),
                                                                env!("CARGO_PKG_VERSION"),
                                                            )
                                                        {
                                                            crate::i18n::t_cur_fmt("app.import_enabled_motion_warn", &[("name", &pack.name), ("count", &pack.motions.len().to_string()), ("warn", &warn)])
                                                        } else {
                                                            crate::i18n::t_cur_fmt("app.import_enabled_motion", &[("name", &pack.name), ("count", &pack.motions.len().to_string())])
                                                        };
                                                        self.set_status(msg);
                                                        self.dirty = true;
                                                    }
                                                    Err(err) => {
                                                        self.set_status(crate::i18n::t_cur_fmt("app.import_motion_failed", &[("err", &err)]));
                                                    }
                                                }
                                            }
                                            PendingPackKind::Attachment => {
                                                match import_attachment_pack_file(
                                                    &pending.source,
                                                    &self.packs_dir,
                                                ) {
                                                    Ok((dest, pack)) => {
                                                        let dest_str =
                                                            dest.to_string_lossy().into_owned();
                                                        enable_attachment_pack(
                                                            &mut self.config,
                                                            dest_str,
                                                        );
                                                        self.installed_attachment_packs =
                                                            scan_attachment_packs_dir(
                                                                &self.packs_dir,
                                                            );
                                                        self.attachment_packs =
                                                            cursor_core::load_raw_attachment_packs(
                                                                &self
                                                                    .config
                                                                    .enabled_attachment_packs,
                                                            );
                                                        self.attachment_packs_dirty = true;
                                                        let msg = if let Some(warn) =
                                                            marketplace::min_version_warning(
                                                                pack.min_ffc_version.as_deref(),
                                                                env!("CARGO_PKG_VERSION"),
                                                            )
                                                        {
                                                            crate::i18n::t_cur_fmt("app.import_enabled_attachment_warn", &[("name", &pack.name), ("count", &pack.attachments.len().to_string()), ("warn", &warn)])
                                                        } else {
                                                            crate::i18n::t_cur_fmt("app.import_enabled_attachment", &[("name", &pack.name), ("count", &pack.attachments.len().to_string())])
                                                        };
                                                        self.set_status(msg);
                                                        self.dirty = true;
                                                    }
                                                    Err(err) => {
                                                        self.set_status(crate::i18n::t_cur_fmt("app.import_attachment_failed", &[("err", &err)]));
                                                    }
                                                }
                                            }
                                            PendingPackKind::Cursor => {
                                                self.import_and_activate_pack(&pending.source);
                                            }
                                        }
                                        self.save();
                                        self.pending_import = None;
                                    }

                                    let cancel_label = if pending.error.is_some() {
                                        crate::i18n::t_cur("common.close")
                                    } else {
                                        crate::i18n::t_cur("common.cancel")
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(cancel_label)
                                                    .size(13.0)
                                                    .color(tokens.on_surface),
                                            )
                                            .fill(tokens.surface_container_high)
                                            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                                            .corner_radius(CornerRadius::same(16))
                                            .min_size(egui::vec2(76.0, 34.0)),
                                        )
                                        .clicked()
                                    {
                                        self.pending_import = None;
                                        if pending.error.is_none() {
                                            self.status_text = match pending.kind {
                                                PendingPackKind::Motion => crate::i18n::t_cur("app.import_cancelled_motion"),
                                                PendingPackKind::Attachment => crate::i18n::t_cur("app.import_cancelled_attachment"),
                                                PendingPackKind::Cursor => crate::i18n::t_cur("app.import_cancelled_cursor"),
                                            }
                                            .to_owned();
                                        }
                                    }
                                },
                            );
                        });
                    });
            });
    }

    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    fn render_hide_tray_alert_modal(&mut self, ctx: &egui::Context, tokens: Md3Tokens) {
        if !self.hide_tray_alert_open {
            return;
        }

        egui::Area::new(egui::Id::new("hide_tray_alert_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(0.0, 0.0))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(
                    screen,
                    CornerRadius::ZERO,
                    egui::Color32::from_black_alpha(110),
                );
            });

        egui::Area::new(egui::Id::new("hide_tray_alert_modal"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let modal_w = (ctx.screen_rect().width() - 48.0).clamp(280.0, 420.0);
                egui::Frame::new()
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(modal_w);
                        let open_gui = self.config.hotkeys.open_gui.trim().to_owned();
                        let has_hotkey = !open_gui.is_empty();
                        let title = if has_hotkey {
                            crate::i18n::t_cur("app.hide_tray_title_with_hotkey")
                        } else {
                            crate::i18n::t_cur("app.hide_tray_title_no_hotkey")
                        };
                        ui.label(
                            egui::RichText::new(title)
                                .family(semibold_family())
                                .size(17.0)
                                .color(tokens.on_surface),
                        );
                        ui.add_space(10.0);
                        let body = if has_hotkey {
                            crate::i18n::t_cur_fmt(
                                "app.hide_tray_body_with_hotkey",
                                &[("hotkey", &open_gui)],
                            )
                        } else {
                            crate::i18n::t_cur("app.hide_tray_body_no_hotkey").to_owned()
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(body)
                                    .size(13.0)
                                    .color(tokens.on_surface_variant),
                            )
                            .wrap(),
                        );
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let confirm_label = if has_hotkey {
                                        crate::i18n::t_cur("app.hide_tray_confirm")
                                    } else {
                                        crate::i18n::t_cur("app.hide_tray_confirm_anyway")
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(confirm_label)
                                                    .family(semibold_family())
                                                    .size(13.0)
                                                    .color(tokens.on_primary),
                                            )
                                            .fill(tokens.primary)
                                            .corner_radius(CornerRadius::same(16))
                                            .min_size(egui::vec2(88.0, 34.0)),
                                        )
                                        .clicked()
                                    {
                                        self.config.hide_tray_icon = true;
                                        self.dirty = true;
                                        self.hide_tray_alert_open = false;
                                        self.status_text = if has_hotkey {
                                            crate::i18n::t_cur_fmt(
                                                "app.hide_tray_done_with_hotkey",
                                                &[("hotkey", &open_gui)],
                                            )
                                        } else {
                                            crate::i18n::t_cur("app.hide_tray_done_no_hotkey")
                                                .to_owned()
                                        };
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(crate::i18n::t_cur(
                                                    "common.cancel",
                                                ))
                                                .size(13.0)
                                                .color(tokens.on_surface),
                                            )
                                            .fill(tokens.surface_container_high)
                                            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                                            .corner_radius(CornerRadius::same(16))
                                            .min_size(egui::vec2(76.0, 34.0)),
                                        )
                                        .clicked()
                                    {
                                        self.hide_tray_alert_open = false;
                                    }
                                },
                            );
                        });
                    });
            });
    }

    fn current_static_key(&self) -> StaticCursorKey {
        (
            self.config.theme,
            self.config.cursor_seed_color,
            (self.config.cursor_size_scale * 100.0).round() as u32,
            self.config.active_cursor_pack_paths(),
        )
    }

    fn detect_static_cursor_appearance_change(&mut self) {
        let current = self.current_static_key();
        if current != self.last_seen_static {
            self.last_seen_static = current;
            self.static_sync_prompt_visible = true;
        }
    }

    fn persist_merged_config(&mut self) -> Result<()> {
        self.persist_merged_config_with_hook(|| {})
    }

    fn persist_merged_config_with_hook(&mut self, after_lock_release: impl FnOnce()) -> Result<()> {
        if !self.is_config_ready() {
            anyhow::bail!("{}", crate::i18n::t_cur("app.config_not_ready_write"));
        }
        let base = self.last_saved_config.clone();
        let local = self.config.clone();
        let (merged, saved_sig) =
            update_config_with_signature(&self.config_path, |disk| match disk {
                Some(ext) => merge_external_config(&base, &local, &ext),
                None => local,
            })?;
        after_lock_release();
        self.dirty = false;
        self.config_save_retry_after = None;
        self.last_config_sig = saved_sig;
        self.apply_synced_external_config(merged);
        Ok(())
    }

    pub(crate) fn apply_motion_default_reset(&mut self) {
        pack_io::reset_motion_settings_to_default(&mut self.config);
        self.preview_scene = SceneAnimator::new(&self.config, &self.motion_registry);
        self.dirty = true;
        self.save();
        if !self.dirty {
            self.set_status(crate::i18n::t_cur("app.reset_motion_done"));
        }
    }

    pub(crate) fn apply_full_default_reset(&mut self) {
        pack_io::reset_all_settings_to_default(&mut self.config);
        apply_packs_to_renderer_gui(&mut self.preview_renderer, &[]);
        self.preview_renderer.set_theme(self.config.theme);
        self.preview_renderer
            .set_base_scale(4.16 * self.config.cursor_size_scale);
        self.preview_renderer
            .set_seed_color(self.config.cursor_seed_color);
        let (reg, _) = load_motion_registry_paths_for_gui(&[]);
        self.motion_registry = reg;
        self.preview_scene = SceneAnimator::new(&self.config, &self.motion_registry);
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.recording_hotkey = None;
        }
        self.confirm_reset_all_config = false;
        self.static_sync_prompt_visible =
            self.last_synced_static != Some(self.current_static_key());
        self.dirty = true;
        self.save();
        if !self.dirty {
            self.set_status(crate::i18n::t_cur("app.reset_all_done"));
        }
    }

    fn save(&mut self) {
        match self.persist_merged_config() {
            Ok(()) => {
                self.preview_scene
                    .configure(&self.config, &self.motion_registry);
                if !self.status_updated_this_frame {
                    self.status_text = crate::i18n::t_cur("app.autosaved").to_owned();
                }
            }
            Err(err) => {
                self.config_save_retry_after =
                    Some(Instant::now() + std::time::Duration::from_millis(800));
                self.set_status(crate::i18n::t_cur_fmt(
                    "app.save_failed_retry",
                    &[("err", &err.to_string())],
                ));
            }
        }
    }

    fn save_quiet(&mut self) {
        if let Err(err) = self.persist_merged_config() {
            self.config_save_retry_after =
                Some(Instant::now() + std::time::Duration::from_millis(800));
            self.set_status(crate::i18n::t_cur_fmt(
                "app.save_settings_failed_retry",
                &[("err", &err.to_string())],
            ));
        }
    }

    pub(crate) fn flush_pending_config_saves(&mut self, ctx: &egui::Context) {
        if !self.is_config_ready() {
            self.dirty = false;
            self.config_save_retry_after = None;
            return;
        }
        if !self.dirty {
            return;
        }
        let now = Instant::now();
        let ready = self
            .config_save_retry_after
            .map_or(true, |deadline| now >= deadline);
        if ready {
            self.save();
        }
        if self.dirty {
            if let Some(deadline) = self.config_save_retry_after {
                let remaining = deadline
                    .saturating_duration_since(Instant::now())
                    .max(std::time::Duration::from_millis(50));
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn render_nav_rail(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Fluctus Dashboard")
                    .size(15.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
            );
            ui.label(
                egui::RichText::new(display_version_label())
                    .size(11.0)
                    .color(tokens.on_surface_variant),
            );
            ui.add_space(14.0);

            let lang = self.config.language;
            let items = [
                (NavPage::Preview, crate::i18n::t(lang, "nav.preview")),
                (NavPage::Appearance, crate::i18n::t(lang, "nav.theme_packs")),
                (
                    NavPage::Marketplace,
                    crate::i18n::t(lang, "nav.marketplace"),
                ),
                (NavPage::Motion, crate::i18n::t(lang, "nav.motion")),
                (NavPage::Buttons, crate::i18n::t(lang, "nav.events")),
                (
                    NavPage::Attachments,
                    crate::i18n::t(lang, "nav.attachments"),
                ),
                (
                    NavPage::Fingerprints,
                    crate::i18n::t(lang, "nav.fingerprints"),
                ),
                (
                    NavPage::Performance,
                    crate::i18n::t(lang, "nav.performance"),
                ),
                (NavPage::Playground, crate::i18n::t(lang, "nav.about")),
            ];
            for (page, label) in items {
                if page == NavPage::Fingerprints
                    && !self.services.capabilities().cursor_fingerprints
                {
                    continue;
                }
                let selected = self.page == page;
                let fill = if selected {
                    tokens.primary_container
                } else {
                    egui::Color32::TRANSPARENT
                };
                let text_color = if selected {
                    tokens.on_primary_container
                } else {
                    tokens.on_surface_variant
                };
                let btn =
                    egui::Button::new(egui::RichText::new(label).size(13.5).color(text_color))
                        .fill(fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(18))
                        .min_size(egui::vec2(148.0, 38.0));
                let resp = ui.add(btn);
                if page == NavPage::Playground
                    && self
                        .updater
                        .has_unignored_update(self.config.ignored_update_version.as_deref())
                {
                    let dot_center = egui::pos2(resp.rect.right() - 16.0, resp.rect.center().y);
                    ui.painter().circle_filled(dot_center, 3.8, tokens.primary);
                }
                if resp.clicked() {
                    self.page = page;
                }
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(
                    egui::RichText::new(&self.status_text)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                );
            });
        });
    }

    fn render_preview(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, crate::i18n::t_cur("preview.heading"), tokens);

        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                self.preview_canvas(ui, tokens);

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    field_label(
                        ui,
                        crate::i18n::t_cur("preview.click_to_switch_kind"),
                        tokens,
                    );
                    ui.label(
                        egui::RichText::new(crate::i18n::t_cur("preview.interaction_hint"))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );
                    ui.add_space(4.0);
                    md3_switch_row(
                        ui,
                        crate::i18n::t_cur("preview.show_hotspot"),
                        crate::i18n::t_cur("preview.show_hotspot_desc"),
                        &mut self.show_hotspot,
                        tokens,
                    );
                    ui.add_space(6.0);
                    let grouped_kinds = self
                        .preview_renderer
                        .grouped_cursor_kinds(self.config.theme);
                    for (group_idx, (pack_source, kinds)) in grouped_kinds.iter().enumerate() {
                        if group_idx > 0 {
                            ui.add_space(6.0);
                        }
                        let items: Vec<(CursorKind, &'static str)> = kinds
                            .iter()
                            .copied()
                            .map(|k| (k, cursor_kind_label(k)))
                            .collect();
                        if let Some(selected_kind) = dashed_collapsible_chip_box(
                            ui,
                            &format!("preview_cursor_chips_{pack_source}"),
                            &items,
                            Some(self.preview_kind),
                            pack_source,
                            tokens,
                        ) {
                            if self.preview_kind != selected_kind {
                                self.preview_kind = selected_kind;
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                });
            });
        });

        ui.add_space(8.0);
        md3_card(ui, tokens, |ui| {
            section_caption(
                ui,
                crate::i18n::t_cur("preview.transition_section"),
                "",
                tokens,
            );
            if md3_switch_row(
                ui,
                crate::i18n::t_cur("preview.enable_transition"),
                "",
                &mut self.config.transition.enabled,
                tokens,
            ) {
                if self.config.transition.enabled
                    && self.config.transition.style == TransitionStyle::Off
                {
                    self.config.transition.style = TransitionStyle::PathMorph;
                }
                self.dirty = true;
            }
            if !self.config.transition.enabled {
                return;
            }

            ui.add_space(8.0);
            field_label(ui, crate::i18n::t_cur("preview.transition_style"), tokens);
            let tr_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Switch);
            let mut tr_selected_id = self
                .config
                .bound_motion_id("switch")
                .map(str::to_owned)
                .filter(|id| self.motion_registry.get(id).is_some())
                .or_else(|| self.config.transition.style.motion_id().map(str::to_owned));
            for (group_idx, (pack_source, motions)) in tr_groups.iter().enumerate() {
                if group_idx > 0 {
                    ui.add_space(6.0);
                }
                let items: Vec<(usize, &str)> = motions
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, crate::widgets::localized_motion_name(m)))
                    .collect();
                let selected_idx = tr_selected_id
                    .as_deref()
                    .and_then(|id| motions.iter().position(|m| m.id == id));
                if let Some(clicked_idx) = dashed_collapsible_chip_box(
                    ui,
                    &format!("transition_style_chips_{pack_source}"),
                    &items,
                    selected_idx,
                    pack_source,
                    tokens,
                ) {
                    let chosen = motions[clicked_idx];
                    tr_selected_id = Some(chosen.id.clone());
                    self.config
                        .motion_bindings
                        .insert("switch".to_owned(), chosen.id.clone());
                    if let Some(builtin_style) = TransitionStyle::from_motion_id(&chosen.id) {
                        self.config.transition.style = builtin_style;
                    }
                    self.dirty = true;
                }
            }

            ui.add_space(8.0);
            let mut cfg = self.config.transition.clone();
            self.dirty |= curve_field(
                ui,
                crate::i18n::t_cur("preview.transition_curve"),
                "transition_curve",
                &mut self.config.transition.curve,
                tokens,
                |ui, curve, tokens| {
                    cfg.curve = curve;
                    if tr_selected_id.as_deref() == Some("path-morph") {
                        md3_theme::plot_curve(ui, tokens, |t| cfg.contour_progress(t));
                    } else {
                        curve_preview(ui, curve, tokens);
                    }
                },
            );
            ui.add_space(6.0);
            field_label(ui, crate::i18n::t_cur("preview.morph_duration_ms"), tokens);
            if ui
                .add(
                    egui::Slider::new(
                        &mut self.config.transition.duration_ms,
                        TransitionConfig::DURATION_RANGE,
                    )
                    .suffix(" ms"),
                )
                .changed()
            {
                self.dirty = true;
            }
            ui.add_space(6.0);
            field_label(ui, crate::i18n::t_cur("preview.center_mode"), tokens);
            let previous_mode = self.config.transition.center_mode;
            sub_tab_bar_compact(
                ui,
                &mut self.config.transition.center_mode,
                &[
                    (
                        TransitionCenterMode::Hotspot,
                        crate::i18n::t_cur("preview.center_hotspot"),
                    ),
                    (
                        TransitionCenterMode::Synchronized,
                        crate::i18n::t_cur("preview.center_synchronized"),
                    ),
                    (
                        TransitionCenterMode::AfterMorph,
                        crate::i18n::t_cur("preview.center_after_morph"),
                    ),
                ],
                tokens,
            );
            self.dirty |= self.config.transition.center_mode != previous_mode;
            let description = match self.config.transition.center_mode {
                TransitionCenterMode::Hotspot => crate::i18n::t_cur("preview.center_hotspot_desc"),
                TransitionCenterMode::Synchronized => {
                    crate::i18n::t_cur("preview.center_synchronized_desc")
                }
                TransitionCenterMode::AfterMorph => {
                    crate::i18n::t_cur("preview.center_after_morph_desc")
                }
            };
            slider_label(ui, description, tokens);
            if self.config.transition.center_mode == TransitionCenterMode::AfterMorph {
                ui.add_space(6.0);
                field_label(ui, crate::i18n::t_cur("preview.hotspot_return_ms"), tokens);
                slider_label(
                    ui,
                    crate::i18n::t_cur("preview.hotspot_return_zero_hint"),
                    tokens,
                );
                self.dirty |= ui
                    .add(
                        egui::Slider::new(
                            &mut self.config.transition.hotspot_return_ms,
                            TransitionConfig::RETURN_RANGE,
                        )
                        .suffix(" ms"),
                    )
                    .changed();
                let total = self.config.transition.shape_duration_ms()
                    + self.config.transition.return_duration_ms();
                slider_label(
                    ui,
                    &crate::i18n::t_cur_fmt(
                        "preview.total_duration_ms",
                        &[("total", &total.to_string())],
                    ),
                    tokens,
                );
            }
        });
    }
}

impl eframe::App for SettingsApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.status_updated_this_frame = false;
        self.poll_font_download(ctx);
        if let Some(poll) = &mut self.commands {
            match poll() {
                Some(SettingsCommand::Focus) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    #[cfg(target_os = "linux")]
                    if !ctx.input(|i| i.focused) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                            egui::UserAttentionType::Informational,
                        ));
                    }
                }
                Some(SettingsCommand::ToggleTheme) => {
                    if self.is_config_ready() {
                        self.config.theme = match self.config.theme {
                            ThemeVariant::Light => ThemeVariant::Dark,
                            ThemeVariant::Dark => ThemeVariant::Light,
                        };
                        self.dirty = true;
                    }
                }
                Some(SettingsCommand::CaptureCursor) => {
                    #[cfg(target_os = "macos")]
                    {
                        self.mac_capture_mode = Some(MacCaptureMode::Countdown {
                            deadline: Instant::now(),
                        });
                        self.status_text = crate::i18n::t_cur("app.capturing_cursor").to_owned();
                    }
                }
                Some(SettingsCommand::Close) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                None => {}
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        self.poll_config_load_recovery(ctx);
        self.poll_external_config_reload();
        let theme = self.config.theme;
        let seed = self.config.cursor_seed_color;
        let os_theme = ctx.theme();
        let tokens = match self.theme_cache {
            Some((old_theme, old_seed, old_os, tokens))
                if old_theme == theme && old_seed == seed && old_os == os_theme =>
            {
                tokens
            }
            _ => {
                let tokens = apply_md3_theme(ctx, theme, seed);
                self.theme_cache = Some((theme, seed, ctx.theme(), tokens));
                tokens
            }
        };
        self.poll_pending_import(ctx);
        if self.is_config_ready() {
            for outcome in self.marketplace.poll(ctx) {
                self.apply_installed_marketplace_pack(outcome);
            }
        }
        if self.is_config_ready()
            && self.page == NavPage::Playground
            && !self.marketplace.has_started_stats_load()
            && self.services.capabilities().https
        {
            self.marketplace.request_stats_refresh(ctx);
        }
        if self.is_config_ready()
            && !self.updater.auto_check_triggered
            && self.config.auto_check_updates
            && self.services.capabilities().https
        {
            self.updater.auto_check_triggered = true;
            self.updater.start_check(false, ctx);
        }
        let mut restart_for_update = false;
        for event in self.updater.poll(ctx) {
            match event {
                updater::UpdateEvent::StatusMessage(msg) => self.set_status(msg),
                updater::UpdateEvent::RestartForUpdate => restart_for_update = true,
            }
        }
        if restart_for_update {
            if self.is_config_ready() {
                if let Some((target, _)) = self.pending_window_size.take() {
                    let _ = self.save_window_size(target);
                }
                if self.dirty {
                    self.save_quiet();
                }
            }
            if let Err(err) = self.updater.request_daemon_exit() {
                let message = crate::i18n::t_cur_fmt(
                    "app.update_quit_notify_failed",
                    &[("err", &err.to_string())],
                );
                self.set_status(message.clone());
                self.updater.status = updater::UpdateStatus::Error {
                    message,
                    retryable: true,
                };
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.handle_file_drop(ctx, tokens);
        #[cfg(windows)]
        self.poll_fingerprint_capture(ctx);
        #[cfg(target_os = "macos")]
        self.poll_macos_cursor_capture(ctx);
        #[cfg(any(windows, target_os = "macos"))]
        self.poll_hotkey_recording(ctx);
        #[cfg(windows)]
        win_polling::poll_capture_status(self);
        if self.page == NavPage::Fingerprints {
            ctx.request_repaint_after(std::time::Duration::from_millis(400));
        }

        #[cfg(windows)]
        native_window::sync_window_region(ctx, _frame);
        shell::draw(self, ctx, tokens);

        self.flush_pending_config_saves(ctx);
        #[cfg(windows)]
        if self.fp_dirty
            && self
                .fp_save_retry_after
                .map_or(true, |deadline| Instant::now() >= deadline)
        {
            match self.fp_config.save(&self.fp_path) {
                Ok(()) => {
                    self.fp_dirty = false;
                    self.fp_save_retry_after = None;
                    self.last_fp_mtime = fs::metadata(&self.fp_path)
                        .ok()
                        .and_then(|m| m.modified().ok());
                }
                Err(err) => {
                    self.set_status(crate::i18n::t_cur_fmt(
                        "app.save_fingerprint_failed_retry",
                        &[("err", &err.to_string())],
                    ));
                    self.fp_save_retry_after =
                        Some(Instant::now() + std::time::Duration::from_millis(800));
                }
            }
        }
        #[cfg(target_os = "macos")]
        if self.mac_mappings_dirty {
            match self.mac_mappings.save(&self.mac_mappings_path) {
                Ok(()) => {
                    self.mac_mappings_dirty = false;
                    self.set_status(crate::i18n::t_cur("app.macos_mappings_saved"));
                }
                Err(err) => {
                    self.set_status(crate::i18n::t_cur_fmt(
                        "app.macos_mappings_save_failed",
                        &[("err", &err.to_string())],
                    ));
                    self.mac_mappings_dirty = false;
                }
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.is_config_ready() {
            return;
        }
        if let Some((target, _)) = self.pending_window_size.take() {
            let _ = self.save_window_size(target);
        }
        if self.dirty {
            self.save_quiet();
        }
    }
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod pack_ui_tests;

#[cfg(test)]
mod test_services;
