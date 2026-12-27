use cursor_platform::{FileDialogKind, PlatformServices};
use std::sync::Arc;

mod marketplace;
mod md3_theme;
mod native_window;
mod pack_io;
mod pages;
mod preview;
mod seed_color_picker;
mod widgets;
use native_window::apply_native_window_rounding;

use pack_io::*;
use pages::about::*;
use widgets::*;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use std::time::Instant;

use cursor_core::{
    Config, CursorKind, MotionEventKind, MotionPack, MotionRegistry, ThemeVariant,
    TransitionAnimator, TransitionCenterMode, TransitionConfig, TransitionStyle,
};
#[cfg(windows)]
use cursor_platform_win::fingerprint_store::{custom_fingerprints_path, FingerprintConfigFile};
#[cfg(windows)]
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{PointerAnimator, RenderError, RigVectorRenderer};
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use md3_theme::{
    apply_md3_theme, curve_preview, install_filide_font, md3_card, md3_switch_row, semibold_family,
    LayoutTokens, Md3Tokens,
};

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
#[cfg(windows)]
enum HotkeySlot {
    TogglePause,
    CaptureFingerprint,
    ToggleExcludeFromCapture,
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
enum ButtonAnimTab {
    Left,
    Right,
    Middle,
    Finder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonEventSubTab {
    Click,
    DoubleClick,
    LongPress,
    Scroll,
}

/// Shared signal file path used when the running daemon forwards a `.ffcpack`
/// double-click import path to an already-open settings GUI window.
pub fn pending_import_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("pending-import.txt")
}

pub fn capture_status_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("capture-status.signal")
}

pub fn elevate_request_signal_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("request-elevate.signal")
}

/// Optional commands sent by a desktop owner, independent of its event loop.
#[derive(Debug, Clone, Copy)]
pub enum SettingsCommand {
    Focus,
    ToggleTheme,
    Close,
}

pub type SettingsPoll = Box<dyn FnMut() -> Option<SettingsCommand>>;

struct SettingsApp {
    commands: Option<SettingsPoll>,
    services: Arc<dyn PlatformServices>,
    theme_cache: Option<(ThemeVariant, [u8; 3], egui::Theme, Md3Tokens)>,
    config: Config,
    config_path: PathBuf,
    packs_dir: PathBuf,
    installed_packs: Vec<PackListEntry>,
    installed_motion_packs: Vec<MotionPackListEntry>,
    page: NavPage,
    button_tab: ButtonAnimTab,
    button_event_tab: ButtonEventSubTab,
    #[cfg(windows)]
    fp_tab: FingerprintTab,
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
    #[cfg(windows)]
    recording_hotkey: Option<HotkeySlot>,
    dirty: bool,
    status_text: String,
    preview_kind: CursorKind,
    preview_renderer: RigVectorRenderer,
    motion_registry: MotionRegistry,
    preview_transition: TransitionAnimator,
    preview_pointer: PointerAnimator,
    preview_input: preview::PreviewInput,
    preview_texture: Option<egui::TextureHandle>,
    show_hotspot: bool,
    issue_template: IssueTemplate,
    issue_title: String,
    issue_draft: String,
    issue_feedback: Option<String>,
    static_sync_prompt_visible: bool,
    last_synced_static: Option<StaticCursorKey>,
    last_seen_static: StaticCursorKey,
    pending_import: Option<PendingPackImport>,
    marketplace: marketplace::MarketplaceState,
    last_import_poll: Instant,
    #[cfg(windows)]
    last_fp_poll: Instant,
    start_time: Instant,
    last_frame: Instant,
}

impl SettingsApp {
    fn pick_file(&mut self, kind: FileDialogKind) -> Option<PathBuf> {
        match self.services.pick_file(kind) {
            Ok(path) => path,
            Err(err) => {
                self.status_text = format!("文件选择失败：{err}");
                None
            }
        }
    }

    fn open_packs_folder(&mut self) {
        if let Err(err) = self.services.open_folder(&self.packs_dir) {
            self.status_text = format!("打开目录失败：{err}");
        }
    }

    #[cfg(test)]
    fn new(config_path: PathBuf) -> Result<Self, RenderError> {
        Self::with_services(config_path, cursor_platform_desktop::native_services())
    }

    fn with_services(
        config_path: PathBuf,
        services: Arc<dyn PlatformServices>,
    ) -> Result<Self, RenderError> {
        let config = load_config(&config_path).unwrap_or_default();
        #[cfg(windows)]
        let fp_path = custom_fingerprints_path(&config_path);
        #[cfg(windows)]
        let fp_config = FingerprintConfigFile::load(&fp_path);
        let packs_dir = config_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .join("packs");
        let installed_packs = scan_packs_dir(&packs_dir);
        let installed_motion_packs = scan_motion_packs_dir(&packs_dir);
        let theme_for_preview = config.theme;
        let mut preview_renderer =
            RigVectorRenderer::new(preview::FRAME_SIZE, preview::FRAME_SIZE, theme_for_preview)?;
        let init_cursor_paths = config.active_cursor_pack_paths();
        apply_packs_to_renderer_gui(&mut preview_renderer, &init_cursor_paths);
        let init_motion_paths = config.active_motion_pack_paths();
        let (motion_registry, _) = load_motion_registry_paths_for_gui(&init_motion_paths);
        let mut preview_pointer = PointerAnimator::default();
        preview_pointer
            .movement
            .configure(&config, &motion_registry);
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
        Ok(Self {
            commands: None,
            theme_cache: None,
            config,
            config_path,
            packs_dir,
            installed_packs,
            installed_motion_packs,
            page: NavPage::Appearance,
            button_tab: ButtonAnimTab::Left,
            button_event_tab: ButtonEventSubTab::Click,
            #[cfg(windows)]
            fp_tab: FingerprintTab::Custom,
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
            #[cfg(windows)]
            recording_hotkey: None,
            dirty: false,
            status_text: "已就绪".to_owned(),
            preview_kind: CursorKind::Normal,
            preview_renderer,
            motion_registry,
            preview_transition: TransitionAnimator::new(CursorKind::Normal),
            preview_pointer,
            preview_input: preview::PreviewInput::default(),
            preview_texture: None,
            show_hotspot: false,
            issue_template,
            issue_title,
            issue_draft,
            issue_feedback: None,
            static_sync_prompt_visible: false,
            last_synced_static: initial_synced_static,
            last_seen_static: initial_static_key,
            pending_import: None,
            marketplace: marketplace::MarketplaceState::new(Arc::clone(&services)),
            services,
            last_import_poll: Instant::now(),
            #[cfg(windows)]
            last_fp_poll: Instant::now(),
            start_time: Instant::now(),
            last_frame: Instant::now(),
        })
    }

    fn import_and_activate_pack(&mut self, source: &Path) {
        match import_pack_file(source, &self.packs_dir) {
            Ok((dest_path, pack)) => {
                let dest_str = dest_path.to_string_lossy().into_owned();
                let name = pack.name.clone();
                let version = pack.version.clone();
                self.preview_renderer.set_pack(pack);
                self.config.pack_path = Some(dest_str.clone());
                self.installed_packs = scan_packs_dir(&self.packs_dir);
                self.status_text = if let Some(warn) = marketplace::min_version_warning(
                    self.preview_renderer
                        .active_pack()
                        .min_ffc_version
                        .as_deref(),
                    env!("CARGO_PKG_VERSION"),
                ) {
                    format!("已导入并启用：{name} v{version}；⚠ {warn}")
                } else {
                    format!("已导入并启用：{name} v{version}")
                };
                // The destination may replace an already active pack at the same path,
                // which the path-based appearance key cannot detect on its own.
                self.static_sync_prompt_visible = true;
                self.dirty = true;
            }
            Err(err) => {
                self.status_text = format!("导入失败：{err}");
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

        let pending = if !source.exists() {
            PendingPackImport {
                source,
                file_name,
                is_motion_pack: is_ffmpack,
                pack_name: None,
                pack_version: None,
                error: Some("找不到该文件，可能已被移动或删除。".to_owned()),
            }
        } else if is_ffmpack {
            match MotionPack::from_file(&source) {
                Ok(pack) => PendingPackImport {
                    source,
                    file_name,
                    is_motion_pack: true,
                    pack_name: Some(pack.name),
                    pack_version: Some(pack.version),
                    error: None,
                },
                Err(err) => PendingPackImport {
                    source,
                    file_name,
                    is_motion_pack: true,
                    pack_name: None,
                    pack_version: None,
                    error: Some(format!("动效包格式校验失败：{err}")),
                },
            }
        } else if !is_ffcpack {
            PendingPackImport {
                source,
                file_name,
                is_motion_pack: false,
                pack_name: None,
                pack_version: None,
                error: Some("文件扩展名不是 .ffcpack 或 .ffmpack，无法导入。".to_owned()),
            }
        } else {
            match cursor_core::CursorPack::from_file(&source) {
                Ok(pack) => PendingPackImport {
                    source,
                    file_name,
                    is_motion_pack: false,
                    pack_name: Some(pack.name),
                    pack_version: Some(pack.version),
                    error: None,
                },
                Err(err) => PendingPackImport {
                    source,
                    file_name,
                    is_motion_pack: false,
                    pack_name: None,
                    pack_version: None,
                    error: Some(format!("光标包格式校验失败：{err}")),
                },
            }
        };
        self.pending_import = Some(pending);
    }

    fn poll_pending_import(&mut self, ctx: &egui::Context) {
        if self.last_import_poll.elapsed().as_millis() < 250 {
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
                        ext.eq_ignore_ascii_case("ffcpack") || ext.eq_ignore_ascii_case("ffmpack")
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
                        "松开以导入资源包".to_owned(),
                        egui::FontId::new(18.0, semibold_family()),
                        tokens.primary,
                    );
                    let sub = painter.layout_no_wrap(
                        "支持 .ffcpack 光标包 与 .ffmpack 动效包".to_owned(),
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
                egui::Frame::new()
                    .fill(tokens.surface_container_low)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(20))
                    .inner_margin(Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(360.0);
                        let title = match (pending.is_motion_pack, pending.error.is_some()) {
                            (true, true) => "无法导入动效包",
                            (true, false) => "导入动效包",
                            (false, true) => "无法导入光标包",
                            (false, false) => "导入光标包",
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
                                egui::RichText::new(format!("文件：{}", pending.file_name))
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
                                egui::RichText::new(format!(
                                    "是否导入并启用「{display_name}{version_suffix}」？"
                                ))
                                .size(13.5)
                                .color(tokens.on_surface),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("文件名：{}", pending.file_name))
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
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("确认导入")
                                                        .size(13.0)
                                                        .color(tokens.on_primary),
                                                )
                                                .fill(tokens.primary)
                                                .corner_radius(CornerRadius::same(16))
                                                .min_size(egui::vec2(92.0, 34.0)),
                                            )
                                            .clicked()
                                    {
                                        if pending.is_motion_pack {
                                            match import_motion_pack_file(
                                                &pending.source,
                                                &self.packs_dir,
                                            ) {
                                                Ok((dest, pack)) => {
                                                    let dest_str =
                                                        dest.to_string_lossy().into_owned();
                                                    enable_motion_pack(&mut self.config, dest_str);
                                                    self.installed_motion_packs =
                                                        scan_motion_packs_dir(&self.packs_dir);
                                                    let (reg, _) =
                                                        load_motion_registry_paths_for_gui(
                                                            &self.config.active_motion_pack_paths(),
                                                        );
                                                    self.motion_registry = reg;
                                                    self.status_text = if let Some(warn) =
                                                        marketplace::min_version_warning(
                                                            pack.min_ffc_version.as_deref(),
                                                            env!("CARGO_PKG_VERSION"),
                                                        )
                                                    {
                                                        format!(
                                                            "已导入并启用动效包：{}（{} 个动效）；⚠ {warn}",
                                                            pack.name,
                                                            pack.motions.len()
                                                        )
                                                    } else {
                                                        format!(
                                                            "已导入并启用动效包：{}（{} 个动效）",
                                                            pack.name,
                                                            pack.motions.len()
                                                        )
                                                    };
                                                    self.dirty = true;
                                                }
                                                Err(err) => {
                                                    self.status_text =
                                                        format!("动效包导入失败：{err}");
                                                }
                                            }
                                        } else {
                                            self.import_and_activate_pack(&pending.source);
                                        }
                                        self.save();
                                        self.pending_import = None;
                                    }

                                    let cancel_label = if pending.error.is_some() {
                                        "关闭"
                                    } else {
                                        "取消"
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
                                            self.status_text = "已取消导入光标包".to_owned();
                                        }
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

    fn save(&mut self) {
        self.preview_pointer
            .movement
            .configure(&self.config, &self.motion_registry);
        match save_config(&self.config_path, &self.config) {
            Ok(()) => {
                self.dirty = false;
                self.status_text = "已自动保存并热重载".to_owned();
            }
            Err(err) => {
                self.status_text = format!("保存失败: {err}");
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
                egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(tokens.on_surface_variant),
            );
            ui.add_space(14.0);

            let items = [
                (NavPage::Preview, "光标预览"),
                (NavPage::Appearance, "主题与拓展"),
                (NavPage::Marketplace, "社区市场"),
                (NavPage::Motion, "移动动画"),
                (NavPage::Buttons, "事件动画"),
                (NavPage::Fingerprints, "指纹映射"),
                (NavPage::Performance, "辅助与性能"),
                (NavPage::Playground, "关于"),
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
                if ui.add(btn).clicked() {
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
        page_heading(ui, "光标预览与切换动画", tokens);

        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                self.preview_canvas(ui, tokens);

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    field_label(ui, "点击切换测试形态", tokens);
                    ui.label(
                        egui::RichText::new(
                            "在预览框内点击左、中、右键，按住左键拖动或滚动滚轮来测试动效",
                        )
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    );
                    ui.add_space(4.0);
                    md3_switch_row(
                        ui,
                        "显示热点标记",
                        "在光标作用点叠加十字准星便于校准",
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
            animation_header(ui, "切换动画", "", tokens);
            if md3_switch_row(
                ui,
                "启用光标切换动画",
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

            ui.add_space(8.0);
            field_label(ui, "切换动画种类", tokens);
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
                    .map(|(i, m)| (i, m.name.as_str()))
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
                "切换响应曲线",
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
            field_label(ui, "形变过渡时长 (ms)", tokens);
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
            field_label(ui, "切换中心位置", tokens);
            let previous_mode = self.config.transition.center_mode;
            sub_tab_bar_compact(
                ui,
                &mut self.config.transition.center_mode,
                &[
                    (TransitionCenterMode::Hotspot, "热点固定"),
                    (TransitionCenterMode::Synchronized, "同步移动中心"),
                    (TransitionCenterMode::AfterMorph, "形变后归位"),
                ],
                tokens,
            );
            self.dirty |= self.config.transition.center_mode != previous_mode;
            let description = match self.config.transition.center_mode {
                TransitionCenterMode::Hotspot => "保持热点对齐鼠标位置，完成光标形变",
                TransitionCenterMode::Synchronized => {
                    "围绕视觉中心形变，同时将中心平滑移动到目标位置"
                }
                TransitionCenterMode::AfterMorph => {
                    "先在原光标的视觉中心完成形变，再将新光标的热点滑到鼠标位置"
                }
            };
            slider_label(ui, description, tokens);
            if self.config.transition.center_mode == TransitionCenterMode::AfterMorph {
                ui.add_space(6.0);
                field_label(ui, "热点归位时长 (ms)", tokens);
                slider_label(ui, "0 表示立即归位", tokens);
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
                slider_label(ui, &format!("切换总时长 {total} ms"), tokens);
            }
        });
    }
}

impl eframe::App for SettingsApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Color32::TRANSPARENT.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(poll) = &mut self.commands {
            match poll() {
                Some(SettingsCommand::Focus) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Some(SettingsCommand::ToggleTheme) => {
                    self.config.theme = match self.config.theme {
                        ThemeVariant::Light => ThemeVariant::Dark,
                        ThemeVariant::Dark => ThemeVariant::Light,
                    };
                    self.dirty = true;
                }
                Some(SettingsCommand::Close) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                None => {}
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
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
        for outcome in self.marketplace.poll(ctx) {
            self.apply_installed_marketplace_pack(outcome);
        }
        self.handle_file_drop(ctx, tokens);
        #[cfg(windows)]
        self.poll_fingerprint_capture(ctx);
        #[cfg(windows)]
        self.poll_hotkey_recording(ctx);
        #[cfg(windows)]
        if self.last_fp_poll.elapsed().as_millis() >= 250 {
            self.last_fp_poll = Instant::now();
            let status_signal = capture_status_signal_path(&self.config_path);
            let mut got_status_signal = false;
            if status_signal.exists() {
                if let Ok(msg) = fs::read_to_string(&status_signal) {
                    let trimmed = msg.trim();
                    if !trimmed.is_empty() {
                        self.status_text = trimmed.to_owned();
                        got_status_signal = true;
                    }
                }
                let _ = fs::remove_file(&status_signal);
            }
            if got_status_signal || self.page == NavPage::Fingerprints {
                let latest = FingerprintConfigFile::load(&self.fp_path);
                if latest != self.fp_config && !self.fp_dirty {
                    if !got_status_signal && latest.custom.len() > self.fp_config.custom.len() {
                        self.status_text = format!(
                            "已加载 {} 条新抓拍指纹，请在待处理列表中设置映射",
                            latest.custom.len() - self.fp_config.custom.len()
                        );
                    }
                    self.fp_config = latest;
                }
            }
        }
        if self.page == NavPage::Fingerprints {
            ctx.request_repaint_after(std::time::Duration::from_millis(400));
        }

        // Seamless frameless MD3 shell with fixed 14 px rounded corners: paint the
        // rounded background once, and keep individual panels transparent so square
        // corners never poke past the window frame.
        let screen_rect = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            screen_rect,
            CornerRadius::same(LayoutTokens::WINDOW_CORNER_RADIUS),
            tokens.surface_container,
        );

        egui::TopBottomPanel::top("md3_titlebar")
            .show_separator_line(false)
            .exact_height(LayoutTokens::TITLEBAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 16,
                        right: 12,
                        top: 6,
                        bottom: 4,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Exact button widths: 28 + 8 (spacing) + 28 + 8 (gap) = 72 px.
                    let drag_width = (ui.available_width() - 72.0).max(60.0);
                    let (drag_rect, drag_resp) =
                        ui.allocate_exact_size(egui::vec2(drag_width, 28.0), egui::Sense::drag());
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    ui.painter().text(
                        egui::pos2(drag_rect.left() + 2.0, drag_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Filide Fluctus Cursor",
                        egui::FontId::proportional(13.5),
                        tokens.on_surface,
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Zero horizontal button_padding so icon buttons stay exact 28x26 pills
                        // instead of inheriting the global 14px text-button padding.
                        ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                        let close_btn = egui::Button::new(
                            egui::RichText::new("×").size(14.5).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), close_btn)
                            .on_hover_text("关闭")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }

                        let min_btn = egui::Button::new(
                            egui::RichText::new("—").size(12.0).color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(13));
                        if ui
                            .add_sized(egui::vec2(28.0, 26.0), min_btn)
                            .on_hover_text("最小化")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    });
                });
            });

        egui::SidePanel::left("md3_nav_rail")
            .show_separator_line(false)
            .resizable(false)
            .exact_width(LayoutTokens::NAV_RAIL_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(Margin {
                        left: 14,
                        right: 12,
                        top: 8,
                        bottom: 14,
                    }),
            )
            .show(ctx, |ui| {
                self.render_nav_rail(ui, tokens);
            });

        // Content area sits inside the shell with a rounded top-left corner and a
        // bottom-right corner matching the outer 14 px window frame.
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tokens.surface)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius {
                        nw: LayoutTokens::CONTENT_NW_RADIUS,
                        ne: 0,
                        sw: 0,
                        se: LayoutTokens::WINDOW_CORNER_RADIUS,
                    })
                    .inner_margin(Margin::same(0))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Frame::new()
                                    .inner_margin(Margin {
                                        left: 22,
                                        right: 18,
                                        top: 22,
                                        bottom: 22,
                                    })
                                    .show(ui, |ui| match self.page {
                                        NavPage::Preview => self.render_preview(ui, tokens),
                                        NavPage::Playground => self.render_playground(ui, tokens),
                                        NavPage::Appearance => self.render_appearance(ui, tokens),
                                        NavPage::Marketplace => self.render_marketplace(ui, tokens),
                                        NavPage::Motion => self.render_motion(ui, tokens),
                                        NavPage::Buttons => self.render_buttons(ui, tokens),
                                        NavPage::Fingerprints => {
                                            #[cfg(windows)]
                                            self.render_fingerprints(ui, tokens);
                                            #[cfg(not(windows))]
                                            ui.label("此平台尚未实现系统光标指纹映射");
                                        }
                                        NavPage::Performance => self.render_performance(ui, tokens),
                                    });
                            });
                    });
            });

        self.render_import_confirm_modal(ctx, tokens);

        self.detect_static_cursor_appearance_change();

        if self.static_sync_prompt_visible && self.services.capabilities().static_cursor_install {
            egui::Area::new(egui::Id::new("static_sync_toast"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(tokens.surface_container_low)
                        .stroke(Stroke::new(1.0_f32, tokens.primary))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_max_width(290.0);
                            ui.label(
                                egui::RichText::new("同步到静态回退光标？")
                                    .family(semibold_family())
                                    .size(13.0)
                                    .color(tokens.on_surface),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(
                                    "已修改主题、光标包、种子色或光标大小，点击立即同步到静态回退光标。",
                                )
                                .size(11.5)
                                .color(tokens.on_surface_variant),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("立即同步")
                                                .size(12.0)
                                                .color(tokens.on_primary),
                                        )
                                        .fill(tokens.primary)
                                        .corner_radius(CornerRadius::same(14)),
                                    )
                                    .clicked()
                                {
                                    self.config.static_sync_revision =
                                        self.config.static_sync_revision.wrapping_add(1);
                                    self.last_synced_static = Some(self.current_static_key());
                                    self.static_sync_prompt_visible = false;
                                    self.dirty = true;
                                    self.save();
                                    self.status_text = "已同步静态回退光标".to_owned();
                                }
                                if chip_button(ui, false, "暂不", tokens).clicked() {
                                    self.static_sync_prompt_visible = false;
                                }
                            });
                        });
                });
        }

        // Subtle outer border around the frameless window so edges stay crisp on any wallpaper.
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("frameless_border"),
        ))
        .rect_stroke(
            screen_rect,
            CornerRadius::same(LayoutTokens::WINDOW_CORNER_RADIUS),
            Stroke::new(1.0_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );

        if self.dirty {
            self.save();
        }
        #[cfg(windows)]
        if self.fp_dirty {
            match self.fp_config.save(&self.fp_path) {
                Ok(()) => self.fp_dirty = false,
                Err(err) => {
                    self.status_text = format!("指纹配置保存失败：{err}");
                    self.fp_dirty = false;
                }
            }
        }
    }
}

pub fn run_gui(config_path: PathBuf) -> eframe::Result<()> {
    run_gui_with_import(config_path, None)
}

pub fn run_gui_with_import(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
) -> eframe::Result<()> {
    run_gui_with_services(
        config_path,
        initial_import,
        cursor_platform_desktop::native_services(),
    )
}

/// Inject native services at the application composition boundary.
pub fn run_gui_with_services(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
    services: Arc<dyn PlatformServices>,
) -> eframe::Result<()> {
    run_gui_with_commands(config_path, initial_import, services, None)
}

pub fn run_gui_with_commands(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
    services: Arc<dyn PlatformServices>,
    commands: Option<SettingsPoll>,
) -> eframe::Result<()> {
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
    let icon = egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 32,
        height: 32,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([900.0, 640.0])
            .with_icon(std::sync::Arc::new(icon))
            .with_decorations(false)
            .with_transparent(true)
            .with_title("Filide Fluctus Cursor"),
        ..Default::default()
    };

    eframe::run_native(
        "Filide Fluctus Cursor",
        options,
        Box::new(move |cc| {
            apply_native_window_rounding(cc);
            install_filide_font(&cc.egui_ctx);
            let mut app = SettingsApp::with_services(config_path, services)?;
            cursor_platform_desktop::configure_gui_window_chrome()
                .map_err(|err| anyhow::anyhow!("could not configure settings window: {err}"))?;
            app.commands = commands;
            if let Some(import_path) = initial_import {
                app.page = NavPage::Appearance;
                app.request_import_dialog(import_path);
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod pack_ui_tests;

#[cfg(test)]
mod test_services;
