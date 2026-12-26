mod curve_animation;
mod marketplace;
mod md3_theme;
mod preview;
mod seed_color_picker;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use std::time::Instant;

use cursor_core::{
    ButtonAction, Config, CursorKind, MotionCurve, MotionEventKind, MotionPack, MotionRegistry,
    MotionStyle, ThemeVariant, TransitionAnimator, TransitionCenterMode, TransitionConfig,
    TransitionStyle,
};
use cursor_platform_win::cursor_mappings::BUILTIN_FINGERPRINTS;
use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
use cursor_platform_win::fingerprint_store::{
    custom_fingerprints_path, BuiltinFingerprintOverride, CustomFingerprintEntry,
    FingerprintConfigFile,
};
use cursor_platform_win::shell_guard::BUILTIN_PROTECTED_SHELL_CLASSES;
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{PointerAnimator, RenderError, RigVectorRenderer};
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use md3_theme::{
    apply_md3_theme, curve_preview, install_filide_font, md3_card, md3_switch_row, semibold_family,
    Md3Tokens,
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
enum FingerprintTab {
    Custom,
    Builtin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotkeySlot {
    TogglePause,
    CaptureFingerprint,
    ToggleExcludeFromCapture,
}

#[derive(Debug, Clone, Copy)]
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

#[derive(Debug, Clone)]
struct PackListEntry {
    path: Option<PathBuf>,
    name: String,
    version: String,
    supports_seed: bool,
    error: Option<String>,
}

#[derive(Debug, Clone)]
struct MotionPackListEntry {
    path: Option<PathBuf>,
    name: String,
    version: String,
    motion_count: usize,
    error: Option<String>,
}

#[derive(Debug, Clone)]
struct PendingPackImport {
    source: PathBuf,
    file_name: String,
    is_motion_pack: bool,
    pack_name: Option<String>,
    pack_version: Option<String>,
    error: Option<String>,
}

type StaticCursorKey = (ThemeVariant, [u8; 3], u32, Vec<String>);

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

struct SettingsApp {
    theme_cache: Option<(ThemeVariant, [u8;3], egui::Theme, Md3Tokens)>,
    config: Config,
    config_path: PathBuf,
    packs_dir: PathBuf,
    installed_packs: Vec<PackListEntry>,
    installed_motion_packs: Vec<MotionPackListEntry>,
    page: NavPage,
    button_tab: ButtonAnimTab,
    button_event_tab: ButtonEventSubTab,
    fp_tab: FingerprintTab,
    fp_path: PathBuf,
    fp_config: FingerprintConfigFile,
    std_tracker: CursorTracker,
    fp_dirty: bool,
    shell_class_input: String,
    fp_capture: Option<CaptureMode>,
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
    last_fp_poll: Instant,
    start_time: Instant,
    last_frame: Instant,
}

impl SettingsApp {
    fn new(config_path: PathBuf) -> Result<Self, RenderError> {
        let config = load_config(&config_path).unwrap_or_default();
        let fp_path = custom_fingerprints_path(&config_path);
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
        let issue_draft = build_issue_template(
            issue_template,
            &config,
            &cursor_platform_win::elevation::os_version_string(),
            cursor_platform_win::elevation::is_current_process_elevated(),
            cursor_platform_win::dpi::system_dpi(),
        );
        Ok(Self {
            theme_cache: None,
            config,
            config_path,
            packs_dir,
            installed_packs,
            installed_motion_packs,
            page: NavPage::Appearance,
            button_tab: ButtonAnimTab::Left,
            button_event_tab: ButtonEventSubTab::Click,
            fp_tab: FingerprintTab::Custom,
            fp_path,
            fp_config,
            std_tracker: CursorTracker::new_without_hook(),
            fp_dirty: false,
            shell_class_input: String::new(),
            fp_capture: None,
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
            marketplace: marketplace::MarketplaceState::default(),
            last_import_poll: Instant::now(),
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
                self.status_text = format!("已导入并启用：{name} v{version}");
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
                                                    self.status_text = format!(
                                                        "已导入并启用动效包：{}（{} 个动效）",
                                                        pack.name,
                                                        pack.motions.len()
                                                    );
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
            let motion=self.config.effective_motion_id("switch").and_then(|id|self.motion_registry.get(id));
            let custom=motion.is_some_and(|m|m.operator.is_none() && !m.channels.is_empty());
            if motion.is_some_and(|m|m.operator.as_deref()==Some("path_morph")) {
                cfg.style=TransitionStyle::PathMorph;
            }
            let demo=if custom {curve_animation::Demo::Response(cfg.curve)}
                else {curve_animation::Demo::Switch(cfg)};
            curve_animation::show(ui,"transition",demo,
                &mut self.preview_renderer,self.config.theme,self.config.cursor_seed_color,tokens);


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

    fn render_appearance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "主题与拓展", tokens);

        md3_card(ui, tokens, |ui| {
            section_caption(ui, "主题与拓展", tokens);
            field_label(ui, "主题模式", tokens);
            ui.horizontal(|ui| {
                for (variant, label) in [
                    (ThemeVariant::Light, "浅色 Light"),
                    (ThemeVariant::Dark, "深色 Dark"),
                ] {
                    if chip_button(ui, self.config.theme == variant, label, tokens).clicked()
                        && self.config.theme != variant
                    {
                        self.config.theme = variant;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("光标主题色种子");
                if seed_color_picker::show(ui, &mut self.config.cursor_seed_color) {
                    self.dirty = true;
                    self.static_sync_prompt_visible = true;
                }
                let [red, green, blue] = self.config.cursor_seed_color;
                ui.label(
                    egui::RichText::new(format!("#{red:02X}{green:02X}{blue:02X}"))
                        .monospace()
                        .color(tokens.on_surface_variant),
                );
                if chip_button(ui, false, "恢复默认", tokens).clicked() {
                    let default_seed = self.preview_renderer.pack_default_seed();
                    if self.config.cursor_seed_color != default_seed {
                        self.config.cursor_seed_color = default_seed;
                        self.dirty = true;
                        self.static_sync_prompt_visible = true;
                    }
                }
            });
            ui.label(
                egui::RichText::new("按种子色生成深浅色阶，红色警示色保持不变")
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field_label(ui, "光标包 (.ffcpack)", tokens);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(ui, false, "打开目录", tokens).clicked() {
                        open_folder(&self.packs_dir);
                    }
                    if chip_button(ui, false, "刷新", tokens).clicked() {
                        self.installed_packs = scan_packs_dir(&self.packs_dir);
                        self.status_text = format!(
                            "已刷新光标包列表（共 {} 个外部包）",
                            self.installed_packs.len()
                        );
                    }
                    if chip_button(ui, false, "导入光标包", tokens).clicked() {
                        if let Some(selected) = pick_ffcpack_dialog() {
                            self.import_and_activate_pack(&selected);
                        } else {
                            self.status_text =
                                "已取消导入，也可直接将 .ffcpack 放入光标包目录后点击「刷新」"
                                    .to_owned();
                        }
                    }
                });
            });

            // Built-in pack + scanned packs from packs_dir
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_selected = self.config.active_cursor_pack_paths().is_empty();
                if chip_button(ui, true, "FIlide Cursor（内置底包）", tokens)
                    .on_hover_text("始终作为最底层兜底；点击可清空所有已启用的外部光标包")
                    .clicked()
                    && !builtin_selected
                {
                    self.config.enabled_cursor_packs.clear();
                    self.config.pack_path = None;
                    self.status_text = apply_packs_to_renderer_gui(&mut self.preview_renderer, &[]);
                    self.dirty = true;
                }

                let packs_snapshot = self.installed_packs.clone();
                for entry in packs_snapshot {
                    let Some(entry_path) = entry.path else {
                        continue;
                    };
                    let entry_path_str = entry_path.to_string_lossy().into_owned();
                    let is_selected = self
                        .config
                        .active_cursor_pack_paths()
                        .iter()
                        .any(|p| p == &entry_path_str);
                    let label = if entry.error.is_some() {
                        format!("{}（无效）", entry.name)
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = chip_button(ui, is_selected, &label, tokens);
                    if let Some(err) = entry.error {
                        btn.on_hover_text(format!("解析失败：{err}"));
                    } else {
                        let seed_tag = if entry.supports_seed {
                            "支持种子色"
                        } else {
                            "固定配色"
                        };
                        if btn
                            .on_hover_text(format!(
                                "{seed_tag}\n点击启用/停用（靠后覆盖靠前）\n{entry_path_str}"
                            ))
                            .clicked()
                        {
                            let mut list = self.config.active_cursor_pack_paths();
                            if let Some(pos) = list.iter().position(|p| p == &entry_path_str) {
                                list.remove(pos);
                            } else {
                                list.push(entry_path_str.clone());
                            }
                            self.config.enabled_cursor_packs = list;
                            self.config.pack_path =
                                self.config.enabled_cursor_packs.last().cloned();
                            let active = self.config.active_cursor_pack_paths();
                            self.status_text =
                                apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                            self.dirty = true;
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let seed_hint = if self.preview_renderer.pack_supports_seed() {
                "支持种子色"
            } else {
                "固定配色"
            };
            let (native_n, ext_n) = self
                .preview_renderer
                .effective_cursor_counts(self.config.theme);
            let active_pack = self.preview_renderer.active_pack();
            let pack_count = 1 + self.config.active_cursor_pack_paths().len();
            let loaded_label = if pack_count > 1 {
                format!(
                    "当前加载：{pack_count} 个光标包（顶层：{} v{} · {seed_hint} · 原生 {native_n} · 拓展 {ext_n}）",
                    active_pack.name, active_pack.version
                )
            } else {
                format!(
                    "当前加载：{} v{}（{seed_hint} · 原生 {native_n} · 拓展 {ext_n}）",
                    active_pack.name, active_pack.version
                )
            };
            ui.add(
                egui::Label::new(
                    egui::RichText::new(loaded_label)
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                field_label(ui, "动效包 (.ffmpack)", tokens);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if chip_button(ui, false, "打开目录", tokens).clicked() {
                        open_folder(&self.packs_dir);
                    }
                    if chip_button(ui, false, "刷新", tokens).clicked() {
                        self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                        self.status_text = format!(
                            "已刷新动效包列表（共 {} 个外部包）",
                            self.installed_motion_packs.len()
                        );
                    }
                    if chip_button(ui, false, "导入动效包", tokens).clicked() {
                        if let Some(selected) = pick_ffmpack_dialog() {
                            match import_motion_pack_file(&selected, &self.packs_dir) {
                                Ok((dest, pack)) => {
                                    let dest_str = dest.to_string_lossy().into_owned();
                                    enable_motion_pack(&mut self.config, dest_str);
                                    self.installed_motion_packs =
                                        scan_motion_packs_dir(&self.packs_dir);
                                    let (reg, _) = load_motion_registry_paths_for_gui(
                                        &self.config.active_motion_pack_paths(),
                                    );
                                    self.motion_registry = reg;
                                    self.status_text = format!(
                                        "已导入并启用动效包：{}（{} 个动效）",
                                        pack.name,
                                        pack.motions.len()
                                    );
                                    self.dirty = true;
                                }
                                Err(err) => {
                                    self.status_text = format!("动效包导入失败：{err}");
                                }
                            }
                        } else {
                            self.status_text =
                                "已取消导入，也可直接将 .ffmpack 放入光标包目录后点击「刷新」"
                                    .to_owned();
                        }
                    }
                });
            });

            // Built-in motion pack + scanned .ffmpack packs from packs_dir
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let builtin_motion_selected = self.config.active_motion_pack_paths().is_empty();
                if chip_button(ui, true, "Fluctus Motion（内置底包）", tokens)
                    .on_hover_text("始终作为最底层兜底；点击可清空所有已启用的外部动效包")
                    .clicked()
                    && !builtin_motion_selected
                {
                    self.config.enabled_motion_packs.clear();
                    self.config.motion_pack_path = None;
                    let (reg, msg) = load_motion_registry_paths_for_gui(&[]);
                    self.motion_registry = reg;
                    self.status_text = msg;
                    self.dirty = true;
                }

                let motion_packs_snapshot = self.installed_motion_packs.clone();
                for entry in motion_packs_snapshot {
                    let Some(entry_path) = entry.path else {
                        continue;
                    };
                    let entry_path_str = entry_path.to_string_lossy().into_owned();
                    let is_selected = self
                        .config
                        .active_motion_pack_paths()
                        .iter()
                        .any(|p| p == &entry_path_str);
                    let label = if entry.error.is_some() {
                        format!("{}（无效）", entry.name)
                    } else {
                        format!("{} v{}", entry.name, entry.version)
                    };
                    let btn = chip_button(ui, is_selected, &label, tokens);
                    if let Some(err) = entry.error {
                        btn.on_hover_text(format!("解析失败：{err}"));
                    } else if btn
                        .on_hover_text(format!(
                            "{} 个动效\n点击启用/停用（靠后覆盖靠前）\n{entry_path_str}",
                            entry.motion_count
                        ))
                        .clicked()
                    {
                        let mut list = self.config.active_motion_pack_paths();
                        if let Some(pos) = list.iter().position(|p| p == &entry_path_str) {
                            list.remove(pos);
                        } else {
                            list.push(entry_path_str.clone());
                        }
                        self.config.enabled_motion_packs = list;
                        self.config.motion_pack_path =
                            self.config.enabled_motion_packs.last().cloned();
                        let active = self.config.active_motion_pack_paths();
                        let (reg, msg) = load_motion_registry_paths_for_gui(&active);
                        self.motion_registry = reg;
                        self.status_text = msg;
                        self.dirty = true;
                    }
                }
            });

            ui.add_space(8.0);
            let move_n = self
                .motion_registry
                .motions_for(MotionEventKind::Move)
                .len();
            let switch_n = self
                .motion_registry
                .motions_for(MotionEventKind::Switch)
                .len();
            let click_n = self
                .motion_registry
                .motions_for(MotionEventKind::Click)
                .len();
            let scroll_n = self
                .motion_registry
                .motions_for(MotionEventKind::Scroll)
                .len();
            let (active_motion_label, active_motion_ver) = self
                .config
                .motion_pack_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .and_then(|p| {
                    self.installed_motion_packs
                        .iter()
                        .find(|e| {
                            e.path
                                .as_deref()
                                .is_some_and(|ep| ep.to_string_lossy() == p)
                        })
                        .map(|e| (e.name.as_str(), e.version.as_str()))
                        .or_else(|| {
                            Path::new(p)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .map(|s| (s, "1.0.0"))
                        })
                })
                .unwrap_or(("Fluctus Motion", "1.0.0"));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!(
                        "当前加载：{active_motion_label} v{active_motion_ver}（移动 {move_n} · 切换 {switch_n} · 点击 {click_n} · 滚轮 {scroll_n}）"
                    ))
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("扫描目录：{}", self.packs_dir.display()))
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "显示与静态回退", tokens);
            if md3_switch_row(
                ui,
                "隐藏 Windows 原生光标",
                "在普通桌面区域仅显示动态覆盖层",
                &mut self.config.hide_native_cursor,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "系统界面备用模式",
                "在开始菜单、任务栏与输入法候选框自动切回静态光标",
                &mut self.config.shell_cursor_fallback,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(8.0);
            slider_label(ui, "全局光标大小", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.cursor_size_scale, 0.5..=2.0)
                        .suffix("×")
                        .fixed_decimals(2),
                )
                .changed()
            {
                self.dirty = true;
                self.static_sync_prompt_visible = true;
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            let is_synced = self.last_synced_static == Some(self.current_static_key());
            let left_w = (ui.available_width() - 186.0).max(140.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(left_w);
                        ui.label(
                            egui::RichText::new("同步静态回退光标")
                                .size(13.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "将当前光标样式同步到静态回退光标（暂停或退出仍还原系统原光标）",
                                )
                                .size(11.5)
                                .color(tokens.on_surface_variant),
                            )
                            .wrap(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("同步静态光标")
                                    .size(12.0)
                                    .color(tokens.on_primary),
                            )
                            .fill(tokens.primary)
                            .corner_radius(CornerRadius::same(16)),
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
                    ui.add_space(4.0);
                    let (status_label, status_color) = if is_synced {
                        ("● 已同步", tokens.primary)
                    } else {
                        ("● 未同步", tokens.on_surface_variant)
                    };
                    ui.label(egui::RichText::new(status_label).size(11.5).color(status_color));
                });
            });
        });
    }

    fn render_motion(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "移动动画", tokens);

        md3_card(ui, tokens, |ui| {
            animation_header(ui, "移动惯性", "", tokens);
            if md3_switch_row(
                ui,
                "启用移动惯性动画",
                "热点锚定不变，尾部按选定动效和曲线跟随",
                &mut self.config.inertia.enabled,
                tokens,
            ) {
                if self.config.inertia.enabled && self.config.inertia.style == MotionStyle::Off {
                    self.config.inertia.style = MotionStyle::AnchoredDrag;
                }
                self.dirty = true;
            }

            ui.add_space(10.0);
            field_label(ui, "移动动画种类", tokens);
            let move_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Move);
            let mut move_selected_id = self
                .config
                .bound_motion_id("move")
                .map(str::to_owned)
                .filter(|id| self.motion_registry.get(id).is_some())
                .or_else(|| self.config.inertia.style.motion_id().map(str::to_owned));
            for (group_idx, (pack_source, motions)) in move_groups.iter().enumerate() {
                if group_idx > 0 {
                    ui.add_space(6.0);
                }
                let items: Vec<(usize, &str)> = motions
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.name.as_str()))
                    .collect();
                let selected_idx = move_selected_id
                    .as_deref()
                    .and_then(|id| motions.iter().position(|m| m.id == id));
                if let Some(clicked_idx) = dashed_collapsible_chip_box(
                    ui,
                    &format!("move_style_chips_{pack_source}"),
                    &items,
                    selected_idx,
                    pack_source,
                    tokens,
                ) {
                    let chosen = motions[clicked_idx];
                    move_selected_id = Some(chosen.id.clone());
                    self.config
                        .motion_bindings
                        .insert("move".to_owned(), chosen.id.clone());
                    if let Some(builtin_style) = motion_style_for_motion_id(&chosen.id) {
                        self.config.inertia.style = builtin_style;
                    }
                    self.dirty = true;
                }
            }

            if let Some(motion) = move_selected_id
                .as_deref()
                .and_then(|id| self.motion_registry.get(id))
            {
                if motion.operator.is_none() {
                    self.dirty |=
                        render_motion_params(ui, "move", motion, &mut self.config, &mut self.preview_renderer, tokens);
                }
            }

            if move_selected_id.as_deref() == Some("follow-heading") {
                ui.add_space(8.0);
                if md3_switch_row(
                    ui,
                    "转向跟随不自动回正",
                    "开启后停止移动时保持当前朝向，不再回转到正位",
                    &mut self.config.inertia.heading_hold,
                    tokens,
                ) {
                    self.dirty = true;
                }
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            animation_header(ui, "回正与响应参数", "", tokens);
            if md3_switch_row(
                ui,
                "调整光标自动回正",
                "切换到横向/纵向/斜向四个调整光标时，自动平滑回正到标准角度",
                &mut self.config.resize_auto_upright,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "文本光标自动回正",
                "切换到文本输入光标（I 型）时，自动平滑回正到竖直角度",
                &mut self.config.text_auto_upright,
                tokens,
            ) {
                self.dirty = true;
            }

            if self
                .config
                .bound_motion_id("move")
                .and_then(|id| self.motion_registry.get(id))
                .is_some_and(|m| m.operator.is_none() && !m.channels.is_empty())
            {
                return;
            }
            ui.add_space(10.0);
            self.dirty |= curve_field(
                ui,
                "移动响应曲线",
                "motion_curve",
                &mut self.config.inertia.curve,
                tokens,
                curve_preview,
            );
            let motion=self.config.effective_motion_id("move").and_then(|id|self.motion_registry.get(id));
            let custom=motion.is_some_and(|m|m.operator.is_none() && !m.channels.is_empty());
            let mut cfg=self.config.inertia.clone();
            cfg.style=match motion.and_then(|m|m.operator.as_deref()) {
                Some("anchored_drag")=>MotionStyle::AnchoredDrag,Some("elastic_bend")=>MotionStyle::ElasticBend,
                Some("glide_tilt")=>MotionStyle::GlideTilt,Some("follow_heading")=>MotionStyle::FollowHeading,_=>cfg.style
            };
            let demo=if custom {curve_animation::Demo::Response(cfg.curve)} else {curve_animation::Demo::Move(cfg)};
            curve_animation::show(ui,"inertia",demo,&mut self.preview_renderer,self.config.theme,self.config.cursor_seed_color,tokens);


            ui.add_space(10.0);
            field_label(ui, "甩动强度 (0× ~ 5×)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            field_label(ui, "响应速度", tokens);
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            field_label(ui, "最大拖拽位移", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.inertia.max_drag_px, 2.0..=24.0)
                        .suffix(" px"),
                )
                .changed()
            {
                self.dirty = true;
            }
        });
    }

    fn render_buttons(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "事件动画", tokens);

        sub_tab_bar(
            ui,
            &mut self.button_tab,
            &[
                (ButtonAnimTab::Left, "左键"),
                (ButtonAnimTab::Right, "右键"),
                (ButtonAnimTab::Middle, "中键"),
                (ButtonAnimTab::Finder, "寻针动画"),
            ],
            tokens,
        );
        ui.add_space(10.0);

        if self.button_tab != ButtonAnimTab::Middle
            && self.button_event_tab == ButtonEventSubTab::Scroll
        {
            self.button_event_tab = ButtonEventSubTab::Click;
        }

        let show_sub_tabs = !matches!(self.button_tab, ButtonAnimTab::Finder);
        if show_sub_tabs {
            let sub_items: &[(ButtonEventSubTab, &str)] =
                if self.button_tab == ButtonAnimTab::Middle {
                    &[
                        (ButtonEventSubTab::Click, "单击"),
                        (ButtonEventSubTab::DoubleClick, "双击"),
                        (ButtonEventSubTab::LongPress, "长按"),
                        (ButtonEventSubTab::Scroll, "滚轮"),
                    ]
                } else {
                    &[
                        (ButtonEventSubTab::Click, "单击"),
                        (ButtonEventSubTab::DoubleClick, "双击"),
                        (ButtonEventSubTab::LongPress, "长按"),
                    ]
                };
            sub_tab_bar_compact(ui, &mut self.button_event_tab, sub_items, tokens);
            ui.add_space(10.0);

            // Global trigger parameters card positioned above the per-button sub-view.
            match self.button_event_tab {
                ButtonEventSubTab::Click => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局单击参数", "", tokens);
                        field_label(ui, "全局回弹势能", tokens);
                        slider_label(ui, "降低阻尼，作用于左/右/中键", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.click_feedback.rebound_energy,
                                    0.0..=4.0,
                                )
                                .suffix("×"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                ButtonEventSubTab::DoubleClick => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局双击触发参数", "", tokens);
                        if md3_switch_row(
                            ui,
                            "跟随系统双击时间",
                            "使用系统双击间隔（不可用时回退至下方自定义值）",
                            &mut self.config.gestures.double_click_follow_system,
                            tokens,
                        ) {
                            self.dirty = true;
                        }
                        ui.add_enabled_ui(!self.config.gestures.double_click_follow_system, |ui| {
                            field_label(ui, "自定义双击窗口", tokens);
                            let mut dc_ms = self.config.gestures.double_click_ms as f32;
                            if ui
                                .add(
                                    egui::Slider::new(&mut dc_ms, 150.0..=1000.0)
                                        .step_by(10.0)
                                        .suffix(" ms"),
                                )
                                .changed()
                            {
                                self.config.gestures.double_click_ms = dc_ms.round() as u32;
                                self.dirty = true;
                            }
                        });
                        ui.add_space(4.0);
                        field_label(ui, "双击位置容差", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.gestures.drag_cancel_px,
                                    2.0..=32.0,
                                )
                                .step_by(1.0)
                                .suffix(" px"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                ButtonEventSubTab::LongPress => {
                    md3_card(ui, tokens, |ui| {
                        animation_header(ui, "全局长按触发参数", "", tokens);
                        field_label(ui, "长按触发阈值", tokens);
                        let mut lp_ms = self.config.gestures.long_press_ms as f32;
                        if ui
                            .add(
                                egui::Slider::new(&mut lp_ms, 200.0..=1500.0)
                                    .step_by(10.0)
                                    .suffix(" ms"),
                            )
                            .changed()
                        {
                            self.config.gestures.long_press_ms = lp_ms.round() as u32;
                            self.dirty = true;
                        }
                        ui.add_space(4.0);
                        field_label(ui, "拖拽取消容差", tokens);
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.gestures.drag_cancel_px,
                                    2.0..=32.0,
                                )
                                .step_by(1.0)
                                .suffix(" px"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    ui.add_space(10.0);
                }
                _ => {}
            }
        }

        let render_gesture_card = |ui: &mut egui::Ui,
                                   app: &mut Self,
                                   event_kind: MotionEventKind,
                                   slot: &str,
                                   card_title: &str,
                                   card_subtitle: &str,
                                   enable_label: &str,
                                   btn_enabled: &mut bool,
                                   btn_hold: Option<&mut bool>,
                                   tokens: Md3Tokens| {
            let groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                group_motions_by_source(&app.motion_registry, event_kind)
                    .into_iter()
                    .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                    .collect();
            let mut selected_motion_id = app
                .config
                .bound_motion_id(slot)
                .map(str::to_owned)
                .filter(|id| groups.iter().any(|(_, ms)| ms.iter().any(|m| &m.id == id)))
                .or_else(|| {
                    groups
                        .first()
                        .and_then(|(_, ms)| ms.first())
                        .map(|m| m.id.clone())
                });

            md3_card(ui, tokens, |ui| {
                animation_header(ui, card_title, card_subtitle, tokens);
                if md3_switch_row(ui, enable_label, "", btn_enabled, tokens) {
                    app.dirty = true;
                }
                if let Some(hold_flag) = btn_hold {
                    ui.add_space(2.0);
                    if md3_switch_row(
                        ui,
                        "按住保持（松开回弹）",
                        "关闭后达到长按阈值仅触发一次脉冲动画",
                        hold_flag,
                        tokens,
                    ) {
                        app.dirty = true;
                    }
                }
                ui.add_space(4.0);

                for (group_idx, (pack_source, motions)) in groups.iter().enumerate() {
                    if group_idx > 0 {
                        ui.add_space(6.0);
                    }
                    let items: Vec<(usize, &str)> = motions
                        .iter()
                        .enumerate()
                        .map(|(i, m)| (i, m.name.as_str()))
                        .collect();
                    let selected_idx = selected_motion_id
                        .as_deref()
                        .and_then(|id| motions.iter().position(|m| m.id == id));
                    if let Some(clicked) = dashed_collapsible_chip_box(
                        ui,
                        &format!("{slot}_chips_{pack_source}"),
                        &items,
                        selected_idx,
                        pack_source,
                        tokens,
                    ) {
                        let new_id = motions[clicked].id.clone();
                        selected_motion_id = Some(new_id.clone());
                        app.config.motion_bindings.insert(slot.to_owned(), new_id);
                        app.dirty = true;
                    }
                }

                if let Some(sel_id) = selected_motion_id.as_deref() {
                    if let Some(motion) = groups
                        .iter()
                        .flat_map(|(_, ms)| ms.iter())
                        .find(|m| m.id == sel_id)
                    {
                        app.dirty |=
                            render_motion_params(ui, slot, motion, &mut app.config, &mut app.preview_renderer, tokens);
                    }
                }
            });
        };

        let click_groups = group_motions_by_source(&self.motion_registry, MotionEventKind::Click);
        match (self.button_tab, self.button_event_tab) {
            (ButtonAnimTab::Left, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "left_anim",
                    "click_left",
                    "左键单击",
                    "主要点按与拖拽触发",
                    &click_groups,
                    &mut self.config.motion_bindings,
                    &mut self.config.click_feedback.left,
                    &mut self.config.click_feedback.left_curve,
                    &mut self.config.click_feedback.left_strength,
                    self.config.click_feedback.rebound_energy,
                    &mut self.preview_renderer,
                    self.config.theme,self.config.cursor_seed_color,
                    tokens,
                );
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "right_anim",
                    "click_right",
                    "右键单击",
                    "菜单呼出与次要操作",
                    &click_groups,
                    &mut self.config.motion_bindings,
                    &mut self.config.click_feedback.right,
                    &mut self.config.click_feedback.right_curve,
                    &mut self.config.click_feedback.right_strength,
                    self.config.click_feedback.rebound_energy,
                    &mut self.preview_renderer,
                    self.config.theme,self.config.cursor_seed_color,
                    tokens,
                );
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::Click) => {
                self.dirty |= button_anim_card(
                    ui,
                    "middle_anim",
                    "click_middle",
                    "中键单击",
                    "滚轮按下与中键操作",
                    &click_groups,
                    &mut self.config.motion_bindings,
                    &mut self.config.click_feedback.middle,
                    &mut self.config.click_feedback.middle_curve,
                    &mut self.config.click_feedback.middle_strength,
                    self.config.click_feedback.rebound_energy,
                    &mut self.preview_renderer,
                    self.config.theme,self.config.cursor_seed_color,
                    tokens,
                );
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_left;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_left",
                    "左键双击",
                    "连续两次左键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_left = enabled;
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_right;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_right",
                    "右键双击",
                    "连续两次右键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_right = enabled;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::DoubleClick) => {
                let mut enabled = self.config.gestures.double_click_enabled_middle;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::DoubleClick,
                    "double_click_middle",
                    "中键双击",
                    "连续两次中键按下触发",
                    "启用双击动画",
                    &mut enabled,
                    None,
                    tokens,
                );
                self.config.gestures.double_click_enabled_middle = enabled;
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_left;
                let mut hold = self.config.gestures.long_press_hold_left;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_left",
                    "左键长按",
                    "按住左键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_left = enabled;
                self.config.gestures.long_press_hold_left = hold;
            }
            (ButtonAnimTab::Right, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_right;
                let mut hold = self.config.gestures.long_press_hold_right;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_right",
                    "右键长按",
                    "按住右键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_right = enabled;
                self.config.gestures.long_press_hold_right = hold;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::LongPress) => {
                let mut enabled = self.config.gestures.long_press_enabled_middle;
                let mut hold = self.config.gestures.long_press_hold_middle;
                render_gesture_card(
                    ui,
                    self,
                    MotionEventKind::LongPress,
                    "long_press_middle",
                    "中键长按",
                    "按住中键超过阈值触发",
                    "启用长按动画",
                    &mut enabled,
                    Some(&mut hold),
                    tokens,
                );
                self.config.gestures.long_press_enabled_middle = enabled;
                self.config.gestures.long_press_hold_middle = hold;
            }
            (ButtonAnimTab::Middle, ButtonEventSubTab::Scroll) => {
                let scroll_groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Scroll)
                        .into_iter()
                        .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                        .collect();
                let mut selected_motion_id = self
                    .config
                    .bound_motion_id("scroll")
                    .map(str::to_owned)
                    .filter(|id| {
                        scroll_groups
                            .iter()
                            .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
                    })
                    .or_else(|| {
                        scroll_groups
                            .first()
                            .and_then(|(_, ms)| ms.first())
                            .map(|m| m.id.clone())
                    });

                md3_card(ui, tokens, |ui| {
                    animation_header(ui, "滚轮动画", "", tokens);
                    if md3_switch_row(
                        ui,
                        "启用滚轮动画",
                        "滚轮滚动时保持当前动画状态，移动鼠标或切换光标后自动回正",
                        &mut self.config.scroll.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    for (group_idx, (pack_source, motions)) in scroll_groups.iter().enumerate() {
                        ui.add_space(if group_idx == 0 { 4.0 } else { 6.0 });
                        let items: Vec<(usize, &str)> = motions
                            .iter()
                            .enumerate()
                            .map(|(i, m)| (i, m.name.as_str()))
                            .collect();
                        let selected_idx = selected_motion_id
                            .as_deref()
                            .and_then(|id| motions.iter().position(|m| m.id == id));
                        if let Some(clicked) = dashed_collapsible_chip_box(
                            ui,
                            &format!("scroll_motion_chips_{pack_source}"),
                            &items,
                            selected_idx,
                            pack_source,
                            tokens,
                        ) {
                            let new_id = motions[clicked].id.clone();
                            selected_motion_id = Some(new_id.clone());
                            self.config
                                .motion_bindings
                                .insert("scroll".to_owned(), new_id);
                            self.dirty = true;
                        }
                    }

                    let active_motion = selected_motion_id.as_deref().and_then(|id| {
                        scroll_groups
                            .iter()
                            .flat_map(|(_, ms)| ms.iter())
                            .find(|m| m.id == id)
                    });
                    if let Some(motion) = active_motion {
                        let mut resolved = if motion.id == "scroll-spinner" {
                            let mut map = std::collections::BTreeMap::new();
                            map.insert(
                                "curve".to_owned(),
                                cursor_core::ParamValue::Curve(self.config.scroll.curve),
                            );
                            map.insert(
                                "step_deg".to_owned(),
                                cursor_core::ParamValue::Float(self.config.scroll.step_deg),
                            );
                            map.insert(
                                "max_deg".to_owned(),
                                cursor_core::ParamValue::Float(self.config.scroll.max_deg),
                            );
                            map.insert(
                                "invert".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.invert),
                            );
                            map.insert(
                                "auto_return".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.auto_return),
                            );
                            map.insert(
                                "unlimited".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.unlimited),
                            );
                            map.insert(
                                "unwind_turns".to_owned(),
                                cursor_core::ParamValue::Bool(self.config.scroll.unwind_turns),
                            );
                            motion.resolve_params(&map)
                        } else {
                            let overrides = self
                                .config
                                .motion_param_overrides
                                .get(&motion.id)
                                .cloned()
                                .unwrap_or_default();
                            motion.resolve_params(&overrides)
                        };

                        if !motion.params.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }

                        let mut any_changed = false;
                        for (idx, schema) in motion.params.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            let enabled = schema.is_enabled(&resolved);
                            let Some(val) = resolved.get_mut(&schema.key) else {
                                continue;
                            };
                            if render_param_schema_row(
                                ui,
                                &format!("scroll_{}_{}", motion.id, schema.key),
                                schema,
                                val,
                                enabled,
                                &mut self.preview_renderer,self.config.theme,self.config.cursor_seed_color,
                                (motion.operator.as_deref()==Some("scroll_spinner")).then_some(&self.config.scroll),
                                tokens,
                            ) {
                                any_changed = true;
                            }
                        }

                        if any_changed {
                            if motion.id == "scroll-spinner" {
                                for (key, val) in &resolved {
                                    match (key.as_str(), val) {
                                        ("curve", cursor_core::ParamValue::Curve(c)) => {
                                            self.config.scroll.curve = *c;
                                        }
                                        ("step_deg", cursor_core::ParamValue::Float(v)) => {
                                            self.config.scroll.step_deg = *v;
                                        }
                                        ("max_deg", cursor_core::ParamValue::Float(v)) => {
                                            self.config.scroll.max_deg = *v;
                                        }
                                        ("invert", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.invert = *b;
                                        }
                                        ("auto_return", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.auto_return = *b;
                                        }
                                        ("unlimited", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.unlimited = *b;
                                        }
                                        ("unwind_turns", cursor_core::ParamValue::Bool(b)) => {
                                            self.config.scroll.unwind_turns = *b;
                                        }
                                        _ => {}
                                    }
                                }
                            } else {
                                self.config
                                    .motion_param_overrides
                                    .insert(motion.id.clone(), resolved);
                            }
                            self.dirty = true;
                        }
                    }
                });
            }
            (ButtonAnimTab::Finder, _) => {
                let finder_groups: Vec<(String, Vec<cursor_core::MotionDef>)> =
                    group_motions_by_source(&self.motion_registry, MotionEventKind::Finder)
                        .into_iter()
                        .map(|(src, ms)| (src, ms.into_iter().cloned().collect()))
                        .collect();
                let mut selected_motion_id = self
                    .config
                    .bound_motion_id("finder")
                    .map(str::to_owned)
                    .filter(|id| {
                        finder_groups
                            .iter()
                            .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
                    })
                    .or_else(|| {
                        finder_groups
                            .first()
                            .and_then(|(_, ms)| ms.first())
                            .map(|m| m.id.clone())
                    });

                md3_card(ui, tokens, |ui| {
                    animation_header(ui, "寻针动画", "", tokens);
                    if md3_switch_row(
                        ui,
                        "晃动寻找指针",
                        "快速往返晃动鼠标时临时放大光标",
                        &mut self.config.finder.enabled,
                        tokens,
                    ) {
                        self.dirty = true;
                    }
                    for (group_idx, (pack_source, motions)) in finder_groups.iter().enumerate() {
                        ui.add_space(if group_idx == 0 { 4.0 } else { 6.0 });
                        let items: Vec<(usize, &str)> = motions
                            .iter()
                            .enumerate()
                            .map(|(i, m)| (i, m.name.as_str()))
                            .collect();
                        let selected_idx = selected_motion_id
                            .as_deref()
                            .and_then(|id| motions.iter().position(|m| m.id == id));
                        if let Some(clicked) = dashed_collapsible_chip_box(
                            ui,
                            &format!("finder_motion_chips_{pack_source}"),
                            &items,
                            selected_idx,
                            pack_source,
                            tokens,
                        ) {
                            let new_id = motions[clicked].id.clone();
                            selected_motion_id = Some(new_id.clone());
                            self.config
                                .motion_bindings
                                .insert("finder".to_owned(), new_id);
                            self.dirty = true;
                        }
                    }

                    let active_motion = selected_motion_id.as_deref().and_then(|id| {
                        finder_groups
                            .iter()
                            .flat_map(|(_, ms)| ms.iter())
                            .find(|m| m.id == id)
                    });
                    if let Some(motion) = active_motion {
                        let mut resolved = self.config.effective_motion_params(motion);
                        if !motion.params.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);
                        }
                        let mut any_changed = false;
                        for (idx, schema) in motion.params.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                            }
                            let enabled = schema.is_enabled(&resolved);
                            let Some(val) = resolved.get_mut(&schema.key) else {
                                continue;
                            };
                            if render_param_schema_row(
                                ui,
                                &format!("finder_{}_{}", motion.id, schema.key),
                                schema,
                                val,
                                enabled,
                                &mut self.preview_renderer,self.config.theme,self.config.cursor_seed_color,None,
                                tokens,
                            ) {
                                any_changed = true;
                            }
                        }
                        if any_changed {
                            if motion.operator.as_deref() == Some("magnify_focus") {
                                if let Some(cursor_core::ParamValue::Float(v)) =
                                    resolved.get("max_scale")
                                {
                                    self.config.finder.max_scale = *v;
                                }
                                if let Some(cursor_core::ParamValue::Float(v)) =
                                    resolved.get("sensitivity")
                                {
                                    self.config.finder.sensitivity = *v;
                                }
                            }
                            self.config
                                .motion_param_overrides
                                .insert(motion.id.clone(), resolved);
                            self.dirty = true;
                        }
                    }
                });
            }
            (ButtonAnimTab::Left, ButtonEventSubTab::Scroll)
            | (ButtonAnimTab::Right, ButtonEventSubTab::Scroll) => {}
        }
    }

    fn poll_fingerprint_capture(&mut self, ctx: &egui::Context) {
        let Some(mode) = self.fp_capture else {
            return;
        };
        let now = Instant::now();
        match mode {
            CaptureMode::Countdown { deadline } => {
                if now >= deadline {
                    self.fp_capture = None;
                    let raw = CursorTracker::current_hcursor();
                    if raw == 0 {
                        self.status_text =
                            "未读取到当前系统光标句柄（需在 Windows 下运行）".to_owned();
                    } else if self.std_tracker.is_known_standard_handle(raw) {
                        self.status_text =
                            "当前光标是系统标准光标（已由软件接管），无需采集".to_owned();
                    } else if let Some(fp) = capture_hcursor_fingerprint(raw) {
                        if self.fp_config.contains_hash(fp.exact_hash) {
                            self.status_text =
                                format!("该光标轮廓已存在 (0x{:08x})", fp.exact_hash & 0xffff_ffff);
                        } else {
                            let idx = self.fp_config.custom.len() + 1;
                            self.fp_config.custom.push(
                                CustomFingerprintEntry::from_captured_pending(
                                    format!("待处理 #{idx}"),
                                    fp,
                                ),
                            );
                            self.fp_dirty = true;
                            self.status_text = format!(
                                "已捕获新光标指纹 (0x{:08x})，请在下方选择映射目标",
                                fp.exact_hash & 0xffff_ffff
                            );
                        }
                    } else {
                        self.status_text = "当前光标为空白或无法提取有效轮廓".to_owned();
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(80));
                }
            }
            CaptureMode::Recording {
                deadline,
                mut last_raw,
                mut captured,
            } => {
                if now >= deadline {
                    self.fp_capture = None;
                    self.status_text = format!("录制结束，共新增 {captured} 个光标指纹");
                } else {
                    let raw = CursorTracker::current_hcursor();
                    if raw != 0 && raw != last_raw {
                        last_raw = raw;
                        if self.std_tracker.is_known_standard_handle(raw) {
                            // Standard OS cursor is already handled natively by the engine.
                        } else if let Some(fp) = capture_hcursor_fingerprint(raw) {
                            if !self.fp_config.contains_hash(fp.exact_hash) {
                                let idx = self.fp_config.custom.len() + 1;
                                self.fp_config.custom.push(
                                    CustomFingerprintEntry::from_captured_pending(
                                        format!("待处理 #{idx}"),
                                        fp,
                                    ),
                                );
                                self.fp_dirty = true;
                                captured += 1;
                            }
                        }
                    }
                    self.fp_capture = Some(CaptureMode::Recording {
                        deadline,
                        last_raw,
                        captured,
                    });
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        }
    }

    fn render_fingerprints(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "指纹映射", tokens);

        sub_tab_bar(
            ui,
            &mut self.fp_tab,
            &[
                (FingerprintTab::Custom, "自定义规则"),
                (FingerprintTab::Builtin, "内置指纹"),
            ],
            tokens,
        );
        ui.add_space(10.0);

        match self.fp_tab {
            FingerprintTab::Custom => {
                md3_card(ui, tokens, |ui| {
                    section_caption(ui, "采集与导入导出", tokens);
                    ui.horizontal_wrapped(|ui| {
                        let countdown_label = match self.fp_capture {
                            Some(CaptureMode::Countdown { deadline }) => {
                                let secs = deadline
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32()
                                    .ceil()
                                    .max(1.0) as u32;
                                format!("抓取倒计时 {secs}s…")
                            }
                            _ => "3 秒后抓取".to_owned(),
                        };
                        let counting =
                            matches!(self.fp_capture, Some(CaptureMode::Countdown { .. }));
                        if chip_button(ui, counting, &countdown_label, tokens).clicked() {
                            if counting {
                                self.fp_capture = None;
                                self.status_text = "已取消倒计时抓取".to_owned();
                            } else {
                                self.fp_capture = Some(CaptureMode::Countdown {
                                    deadline: Instant::now() + std::time::Duration::from_secs(3),
                                });
                                self.status_text =
                                    "请把鼠标移到目标光标上，3 秒后自动抓取…".to_owned();
                            }
                        }

                        let (rec_active, rec_label) = match self.fp_capture {
                            Some(CaptureMode::Recording {
                                deadline, captured, ..
                            }) => {
                                let secs = deadline
                                    .saturating_duration_since(Instant::now())
                                    .as_secs_f32()
                                    .ceil()
                                    .max(1.0) as u32;
                                (true, format!("停止录制 ({secs}s · 已抓 {captured})"))
                            }
                            _ => (false, "录制 15s（自动去重）".to_owned()),
                        };
                        if chip_button(ui, rec_active, &rec_label, tokens).clicked() {
                            if rec_active {
                                self.fp_capture = None;
                                self.status_text = "已手动停止录制".to_owned();
                            } else {
                                self.fp_capture = Some(CaptureMode::Recording {
                                    deadline: Instant::now() + std::time::Duration::from_secs(15),
                                    last_raw: 0,
                                    captured: 0,
                                });
                                self.status_text =
                                    "正在录制新光标轮廓，请在 15 秒内悬停需要识别的目标光标…"
                                        .to_owned();
                            }
                        }

                        if chip_button(ui, false, "导入 JSON", tokens).clicked() {
                            if let Some(src) = pick_json_open_dialog() {
                                let imported = FingerprintConfigFile::load(&src);
                                let added = self.fp_config.merge_from(imported);
                                if added > 0 {
                                    self.fp_dirty = true;
                                }
                                self.status_text = format!("已导入并合并 {added} 条指纹规则");
                            }
                        }
                        if chip_button(ui, false, "导出 JSON", tokens).clicked() {
                            if let Some(dst) = pick_json_save_dialog() {
                                match self.fp_config.save(&dst) {
                                    Ok(()) => {
                                        self.status_text =
                                            format!("已导出指纹规则到 {}", dst.display());
                                    }
                                    Err(err) => {
                                        self.status_text = format!("导出失败：{err}");
                                    }
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "自定义规则优先级高于内置指纹；保存后约 0.5 秒自动热重载生效（仅采集光标轮廓，不截屏）。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        )
                        .wrap(),
                    );
                });

                ui.add_space(10.0);
                if self.fp_config.custom.is_empty() {
                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("还没有自定义指纹规则")
                                .size(13.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.label(
                            egui::RichText::new(
                                "点击上方「3 秒后抓取」或「录制 15s（自动去重）」捕获第三方软件的特殊光标。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        );
                    });
                } else {
                    let mut remove_idx = None;
                    for (idx, entry) in self.fp_config.custom.iter_mut().enumerate() {
                        ui.push_id(("custom_fingerprint", entry.exact_hash), |ui| {
                            md3_card(ui, tokens, |ui| {
                                ui.horizontal(|ui| {
                                paint_fingerprint_preview(
                                    ui,
                                    &entry.silhouette,
                                    &entry.luma_mask,
                                    40.0,
                                    tokens,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let edit = egui::TextEdit::singleline(&mut entry.label)
                                            .desired_width(140.0)
                                            .text_color(tokens.on_surface);
                                        if ui.add(edit).changed() {
                                            self.fp_dirty = true;
                                        }
                                        if !entry.enabled {
                                            ui.label(
                                                egui::RichText::new("待处理")
                                                    .size(11.0)
                                                    .family(semibold_family())
                                                    .color(tokens.primary),
                                            );
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "0x{:08x}",
                                                entry.exact_hash & 0xffff_ffff
                                            ))
                                            .size(11.0)
                                            .monospace()
                                            .color(tokens.on_surface_variant),
                                        );
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let current_kind =
                                            entry.parsed_kind().unwrap_or(CursorKind::Normal);
                                        let mut selected = current_kind;
                                        let fp_groups = self
                                            .preview_renderer
                                            .grouped_cursor_kinds(self.config.theme);
                                        if cursor_kind_selector(
                                            ui,
                                            &format!("custom_fp_kind_{idx}"),
                                            &mut selected,
                                            &fp_groups,
                                            tokens,
                                        ) {
                                            entry.target_kind = selected.id().to_owned();
                                            entry.enabled = true;
                                            self.fp_dirty = true;
                                        }
                                        let mut sim = entry.min_similarity.unwrap_or(0.86);
                                        ui.label(
                                            egui::RichText::new("阈值")
                                                .size(11.5)
                                                .color(tokens.on_surface_variant),
                                        );
                                        if ui
                                            .add(
                                                egui::Slider::new(&mut sim, 0.65..=1.0)
                                                    .fixed_decimals(2),
                                            )
                                            .changed()
                                        {
                                            entry.min_similarity = Some(sim);
                                            self.fp_dirty = true;
                                        }
                                    });
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if chip_button(ui, false, "删除", tokens).clicked() {
                                            remove_idx = Some(idx);
                                        }
                                        if md3_theme::md3_switch(ui, &mut entry.enabled, tokens)
                                            .changed()
                                        {
                                            self.fp_dirty = true;
                                        }
                                    },
                                );
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                    if let Some(idx) = remove_idx {
                        self.fp_config.custom.remove(idx);
                        self.fp_dirty = true;
                        self.status_text = "已删除自定义指纹规则".to_owned();
                    }
                }
            }
            FingerprintTab::Builtin => {
                md3_card(ui, tokens, |ui| {
                    section_caption(ui, "内置指纹覆盖", tokens);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "修改只写入 custom-fingerprints.json 覆盖层，不会改动内置默认表；点击「恢复默认」可随时撤销。",
                            )
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(10.0);

                for (idx, def) in BUILTIN_FINGERPRINTS.iter().enumerate() {
                    let hash = def.fingerprint.exact_hash;
                    let existing = self.fp_config.override_for(hash).cloned();
                    let is_modified = existing.is_some();
                    let mut enabled = existing.as_ref().and_then(|o| o.enabled).unwrap_or(true);
                    let mut selected_kind = existing
                        .as_ref()
                        .and_then(|o| o.target_kind.as_deref())
                        .and_then(CursorKind::from_id)
                        .unwrap_or(def.kind);
                    let mut sim = existing
                        .as_ref()
                        .and_then(|o| o.min_similarity)
                        .unwrap_or(0.86);

                    let mut changed = false;
                    let mut reset = false;

                    ui.push_id(("builtin_fingerprint", hash), |ui| {
                        md3_card(ui, tokens, |ui| {
                            ui.horizontal(|ui| {
                            paint_fingerprint_preview(
                                ui,
                                &def.fingerprint.silhouette,
                                &def.fingerprint.luma_mask,
                                40.0,
                                tokens,
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(def.label)
                                            .size(13.0)
                                            .family(semibold_family())
                                            .color(tokens.on_surface),
                                    );
                                    if is_modified {
                                        ui.label(
                                            egui::RichText::new("已修改")
                                                .size(11.0)
                                                .family(semibold_family())
                                                .color(tokens.primary),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "默认: {}",
                                            cursor_kind_label(def.kind)
                                        ))
                                        .size(11.0)
                                        .color(tokens.on_surface_variant),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    let fp_groups = self
                                        .preview_renderer
                                        .grouped_cursor_kinds(self.config.theme);
                                    if cursor_kind_selector(
                                        ui,
                                        &format!("builtin_fp_kind_{idx}"),
                                        &mut selected_kind,
                                        &fp_groups,
                                        tokens,
                                    ) {
                                        changed = true;
                                    }
                                    ui.label(
                                        egui::RichText::new("阈值")
                                            .size(11.5)
                                            .color(tokens.on_surface_variant),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut sim, 0.65..=1.0)
                                                .fixed_decimals(2),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                });
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if is_modified
                                        && chip_button(ui, false, "恢复默认", tokens).clicked()
                                    {
                                        reset = true;
                                    }
                                    if md3_theme::md3_switch(ui, &mut enabled, tokens).changed() {
                                        changed = true;
                                    }
                                },
                            );
                            });
                        });
                    });
                    ui.add_space(8.0);

                    if reset {
                        self.fp_config.remove_override(hash);
                        self.fp_dirty = true;
                        self.status_text = format!("已恢复内置指纹 {} 的默认映射", def.label);
                    } else if changed {
                        let target_ov = if selected_kind == def.kind {
                            None
                        } else {
                            Some(selected_kind.id().to_owned())
                        };
                        let enabled_ov = if enabled { None } else { Some(false) };
                        let sim_ov = if (sim - 0.86).abs() < 0.005 {
                            None
                        } else {
                            Some(sim)
                        };
                        if target_ov.is_none() && enabled_ov.is_none() && sim_ov.is_none() {
                            self.fp_config.remove_override(hash);
                        } else {
                            self.fp_config.upsert_override(BuiltinFingerprintOverride {
                                exact_hash: hash,
                                target_kind: target_ov,
                                enabled: enabled_ov,
                                min_similarity: sim_ov,
                            });
                        }
                        self.fp_dirty = true;
                    }
                }
            }
        }
    }

    fn poll_hotkey_recording(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.recording_hotkey else {
            return;
        };
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if key == egui::Key::Escape {
                self.recording_hotkey = None;
                self.status_text = "已取消快捷键录制".to_owned();
                return;
            }
            if let Some(spec) = format_recorded_hotkey(modifiers, key) {
                match slot {
                    HotkeySlot::TogglePause => self.config.hotkeys.toggle_pause = spec.clone(),
                    HotkeySlot::CaptureFingerprint => {
                        self.config.hotkeys.capture_fingerprint = spec.clone()
                    }
                    HotkeySlot::ToggleExcludeFromCapture => {
                        self.config.hotkeys.toggle_exclude_from_capture = spec.clone()
                    }
                }
                self.recording_hotkey = None;
                self.dirty = true;
                self.status_text = format!("已设置快捷键：{spec}");
                return;
            }
        }
    }

    fn render_performance(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "辅助与性能", tokens);

        md3_card(ui, tokens, |ui| {
            section_caption(ui, "性能与避让", tokens);
            let mut follow = self.config.follows_display_refresh();
            if md3_switch_row(ui, "跟随显示器刷新率", "跟随鼠标所在屏幕；静止时仍会休眠", &mut follow, tokens) {
                self.config.follow_display_refresh = Some(follow);
                self.dirty = true;
            }
            slider_label(ui, "刷新率上限 (FPS)", tokens);
            if ui
                .add_enabled(
                    !follow,
                    egui::Slider::new(&mut self.config.max_fps, 30..=240)
                        .suffix(" Hz")
                        .clamping(egui::SliderClamping::Edits),
                )
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "静止休眠延迟", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.idle_sleep_after_ms, 50..=500).suffix(" ms"),
                )
                .changed()
            {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "全屏游戏/视频自动避让",
                "检测到全屏窗口时自动恢复原生光标",
                &mut self.config.yield_on_fullscreen,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                "管理员窗口避让 (UIPI)",
                "在高权限窗口上方自动切回静态备用光标",
                &mut self.config.yield_on_elevated,
                tokens,
            ) {
                self.dirty = true;
            }
            if md3_switch_row(
                ui,
                "局部 2× 超采样抗锯齿",
                "仅对光标包围盒做 2× 渲染并盒滤波下采样，平滑白底与非整数 DPI 边缘（略增内存与 CPU）",
                &mut self.config.supersample_2x,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                section_caption(ui, "原生回退窗口类名", tokens);
                let has_overrides = !self.config.extra_protected_shell_classes.is_empty()
                    || !self.config.disabled_protected_shell_classes.is_empty();
                if has_overrides {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("恢复默认").clicked() {
                            self.config.extra_protected_shell_classes.clear();
                            self.config.disabled_protected_shell_classes.clear();
                            self.dirty = true;
                        }
                    });
                }
            });
            ui.add(
                egui::Label::new(
                    egui::RichText::new(
                        "指针位于以下类名窗口上方时自动切回原生光标，避免被系统 XAML 弹出层遮挡（可用 Spy++ / AHK 查看类名）。",
                    )
                    .size(11.5)
                    .color(tokens.on_surface_variant),
                )
                .wrap(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let input_h = 34.0;
                let btn_w = 68.0;
                let input_w =
                    (ui.available_width() - btn_w - ui.spacing().item_spacing.x).max(160.0);
                let resp = ui
                    .scope(|ui| {
                        ui.style_mut().visuals.widgets.inactive.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.hovered.corner_radius =
                            egui::CornerRadius::same(10);
                        ui.style_mut().visuals.widgets.active.corner_radius =
                            egui::CornerRadius::same(10);
                        let edit = egui::TextEdit::singleline(&mut self.shell_class_input)
                            .hint_text("输入窗口类名，如 MyPopupClass")
                            .margin(egui::vec2(10.0, 7.0))
                            .desired_width(input_w);
                        ui.add_sized([input_w, input_h], edit)
                    })
                    .inner;
                let pressed_enter =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add_btn = ui.add_sized(
                    [btn_w, input_h],
                    egui::Button::new("添加").corner_radius(egui::CornerRadius::same(10)),
                );
                if (add_btn.clicked() || pressed_enter) && !self.shell_class_input.trim().is_empty()
                {
                    let cls = self.shell_class_input.trim().to_owned();
                    self.config
                        .disabled_protected_shell_classes
                        .retain(|c| c != &cls);
                    if !BUILTIN_PROTECTED_SHELL_CLASSES.contains(&cls.as_str())
                        && !self.config.extra_protected_shell_classes.contains(&cls)
                    {
                        self.config.extra_protected_shell_classes.push(cls);
                        self.dirty = true;
                    }
                    self.shell_class_input.clear();
                }
            });

            if !self.config.extra_protected_shell_classes.is_empty() {
                ui.add_space(6.0);
                let mut remove_idx: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (idx, cls) in self.config.extra_protected_shell_classes.iter().enumerate() {
                        let label = egui::RichText::new(format!("{cls}  ×"))
                            .size(11.5)
                            .color(tokens.on_surface);
                        if ui
                            .selectable_label(true, label)
                            .on_hover_text("移除自定义类名")
                            .clicked()
                        {
                            remove_idx = Some(idx);
                        }
                    }
                });
                if let Some(idx) = remove_idx {
                    self.config.extra_protected_shell_classes.remove(idx);
                    self.dirty = true;
                }
            }

            ui.add_space(4.0);
            egui::CollapsingHeader::new(format!(
                "内置默认类名 ({})",
                BUILTIN_PROTECTED_SHELL_CLASSES.len()
            ))
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("点击切换启用状态；灰显表示强制保留动态光标。")
                        .size(11.0)
                        .color(tokens.on_surface_variant),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for &cls in BUILTIN_PROTECTED_SHELL_CLASSES {
                        let disabled = self
                            .config
                            .disabled_protected_shell_classes
                            .iter()
                            .any(|c| c == cls);
                        let label = egui::RichText::new(cls).size(11.5).color(if disabled {
                            tokens.on_surface_variant
                        } else {
                            tokens.on_surface
                        });
                        if ui.selectable_label(!disabled, label).clicked() {
                            if disabled {
                                self.config
                                    .disabled_protected_shell_classes
                                    .retain(|c| c != cls);
                            } else {
                                self.config
                                    .disabled_protected_shell_classes
                                    .push(cls.to_owned());
                            }
                            self.dirty = true;
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "系统集成", tokens);
            if md3_switch_row(
                ui,
                "开机时启动",
                "登录 Windows 后自动启动 Filide Fluctus Cursor",
                &mut self.config.launch_on_startup,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "关联 .ffcpack 文件（用 Filide Fluctus Cursor 打开）",
                "双击 .ffcpack 光标包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffcpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "关联 .ffmpack 文件（用 Filide Fluctus Cursor 打开）",
                "双击 .ffmpack 动效包时自动唤起本应用并弹出导入确认",
                &mut self.config.associate_ffmpack,
                tokens,
            ) {
                self.dirty = true;
            }
            ui.add_space(4.0);
            if md3_switch_row(
                ui,
                "截图 / 录屏时隐藏光标",
                "通过系统捕获排除属性（WDA_EXCLUDEFROMCAPTURE，需 Win10 2004+）让截图和录屏不拍到动态光标",
                &mut self.config.exclude_from_capture,
                tokens,
            ) {
                self.dirty = true;
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "全局快捷键", tokens);
            hotkey_row(
                ui,
                "暂停 / 恢复动画",
                "全局切换动态覆盖层显示状态",
                HotkeySlot::TogglePause,
                &mut self.config.hotkeys.toggle_pause,
                "Ctrl+Alt+M",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                "抓拍当前光标指纹",
                "将鼠标悬停处的系统光标轮廓直接保存到指纹映射列表",
                HotkeySlot::CaptureFingerprint,
                &mut self.config.hotkeys.capture_fingerprint,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            ui.add_space(8.0);
            hotkey_row(
                ui,
                "切换截图 / 录屏隐藏",
                "全局切换动态光标在截图和录屏中的显示状态（默认未绑定）",
                HotkeySlot::ToggleExcludeFromCapture,
                &mut self.config.hotkeys.toggle_exclude_from_capture,
                "",
                &mut self.recording_hotkey,
                &mut self.dirty,
                tokens,
            );
            let pause_trim = self.config.hotkeys.toggle_pause.trim();
            let cap_trim = self.config.hotkeys.capture_fingerprint.trim();
            let excl_trim = self.config.hotkeys.toggle_exclude_from_capture.trim();
            let has_conflict = (!pause_trim.is_empty()
                && (pause_trim.eq_ignore_ascii_case(cap_trim)
                    || pause_trim.eq_ignore_ascii_case(excl_trim)))
                || (!cap_trim.is_empty() && cap_trim.eq_ignore_ascii_case(excl_trim));
            if has_conflict {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("不同操作不能使用相同快捷键，请修改其中重复项。")
                        .size(11.5)
                        .color(egui::Color32::from_rgb(217, 65, 65)),
                );
            } else {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "点击按钮后按下组合键即可录制（Esc 取消）；支持 Ctrl / Alt / Shift + 字母 / 数字 / F1–F12。",
                        )
                        .size(11.5)
                        .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            }
        });

        ui.add_space(10.0);
        md3_card(ui, tokens, |ui| {
            section_caption(ui, "权限", tokens);
            let is_elevated = cursor_platform_win::elevation::is_current_process_elevated();
            let mut elevate_checked = is_elevated;
            let elevate_subtitle = if is_elevated {
                "当前已处于管理员权限；如需切回普通权限，请退出后重新启动"
            } else {
                "开启后将弹出 UAC 请求提权重启，可覆盖任务管理器等管理员窗口"
            };
            if md3_switch_row(
                ui,
                "以管理员权限运行",
                elevate_subtitle,
                &mut elevate_checked,
                tokens,
            ) {
                if !is_elevated && elevate_checked {
                    let signal = elevate_request_signal_path(&self.config_path);
                    match std::fs::write(&signal, "1") {
                        Ok(()) => {
                            self.status_text = "正在请求管理员权限重启…".to_owned();
                        }
                        Err(err) => {
                            self.status_text = format!("提权请求写入失败：{err}");
                        }
                    }
                } else if is_elevated {
                    self.status_text =
                        "当前已处于管理员权限；如需切回普通权限，请从托盘退出后重新启动".to_owned();
                }
            }
        });
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        curve_animation::prune(ctx);
        let theme = self.config.theme;
        let seed = self.config.cursor_seed_color;
        let os_theme=ctx.theme();
        let tokens = match self.theme_cache {
            Some((old_theme,old_seed,old_os,tokens)) if old_theme==theme && old_seed==seed && old_os==os_theme => tokens,
            _ => {
                let tokens=apply_md3_theme(ctx,theme,seed);
                self.theme_cache=Some((theme,seed,ctx.theme(),tokens));
                tokens
            }
        };
        self.poll_pending_import(ctx);
        for outcome in self.marketplace.poll(ctx) {
            self.apply_installed_marketplace_pack(outcome);
        }
        self.handle_file_drop(ctx, tokens);
        self.poll_fingerprint_capture(ctx);
        self.poll_hotkey_recording(ctx);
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

        // Seamless frameless MD3 shell: title bar and nav rail share `surface_container`
        // with no harsh panel separator lines.
        egui::TopBottomPanel::top("md3_titlebar")
            .show_separator_line(false)
            .exact_height(40.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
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
            .exact_width(176.0)
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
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

        // Content area sits inside the shell with a single rounded top-left corner.
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .inner_margin(Margin::same(0)),
            )
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tokens.surface)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius {
                        nw: 18,
                        ne: 0,
                        sw: 0,
                        se: 0,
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
                                            self.render_fingerprints(ui, tokens)
                                        }
                                        NavPage::Performance => self.render_performance(ui, tokens),
                                    });
                            });
                    });
            });

        self.render_import_confirm_modal(ctx, tokens);

        self.detect_static_cursor_appearance_change();

        if self.static_sync_prompt_visible {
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
        let screen_rect = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("frameless_border"),
        ))
        .rect_stroke(
            screen_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0_f32, tokens.outline_variant),
            egui::StrokeKind::Inside,
        );

        if self.dirty {
            self.save();
        }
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

const GITHUB_HOME_URL: &str = "https://github.com/FloranceYeh";
const REPO_URL: &str = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor";
const RELEASES_URL: &str = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases";
const ISSUES_NEW_URL: &str = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues/new";
const FILIDE_CURSOR_URL: &str = "https://github.com/FloranceYeh/Filide-Cursor";
const FILIDE_FONT_URL: &str = "https://github.com/FloranceYeh/Filide-Font";
const MAX_ISSUE_URL_LEN: usize = 6000;

/// Vector geometry for the rounded trapezoid cursor silhouette (matches `scripts/generate_pack_icons.py`).
fn rounded_polygon_points(points: &[(f32, f32)], radii: &[f32], steps: usize) -> Vec<egui::Pos2> {
    let mut out = Vec::with_capacity(points.len() * (steps + 1));
    let n = points.len();
    for i in 0..n {
        let p_prev = points[(i + n - 1) % n];
        let p_curr = points[i];
        let p_next = points[(i + 1) % n];
        let v1 = (p_prev.0 - p_curr.0, p_prev.1 - p_curr.1);
        let v2 = (p_next.0 - p_curr.0, p_next.1 - p_curr.1);
        let l1 = v1.0.hypot(v1.1);
        let l2 = v2.0.hypot(v2.1);
        let d = radii[i].min(l1 * 0.45).min(l2 * 0.45);
        let u1 = (v1.0 / l1, v1.1 / l1);
        let u2 = (v2.0 / l2, v2.1 / l2);
        let a = (p_curr.0 + u1.0 * d, p_curr.1 + u1.1 * d);
        let b = (p_curr.0 + u2.0 * d, p_curr.1 + u2.1 * d);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let mt = 1.0 - t;
            let x = mt * mt * a.0 + 2.0 * mt * t * p_curr.0 + t * t * b.0;
            let y = mt * mt * a.1 + 2.0 * mt * t * p_curr.1 + t * t * b.1;
            out.push(egui::pos2(x, y));
        }
    }
    out
}

fn draw_vector_app_icon(ui: &mut egui::Ui, size: f32, tokens: Md3Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), tokens.surface_container_high);
    painter.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );

    let raw = [
        (-0.34_f32, -0.45_f32),
        (0.36_f32, -0.02_f32),
        (0.20_f32, 0.41_f32),
        (-0.34_f32, 0.34_f32),
    ];
    let radii = [0.14_f32, 0.16_f32, 0.16_f32, 0.15_f32];
    let scale = size * 0.72;
    let center = rect.center();
    let pts: Vec<egui::Pos2> = rounded_polygon_points(&raw, &radii, 12)
        .into_iter()
        .map(|p| egui::pos2(center.x + p.x * scale, center.y + p.y * scale))
        .collect();
    painter.add(egui::Shape::closed_line(
        pts,
        Stroke::new((size * 0.068).max(2.2), tokens.on_surface),
    ));
}

fn pack_file_names(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            p.rsplit(['/', '\\'])
                .find(|seg| !seg.is_empty())
                .unwrap_or(p.as_str())
                .to_owned()
        })
        .collect()
}

fn format_pack_list(paths: &[String], builtin_name: &str) -> String {
    let names = pack_file_names(paths);
    if names.is_empty() {
        format!("{builtin_name}（内置底包）")
    } else {
        format!("{builtin_name}（内置底包） + {}", names.join(", "))
    }
}

fn build_diagnostics_text(config: &Config, os_version: &str, elevated: bool, dpi: u32) -> String {
    let dpi_pct = ((dpi as f32 / 96.0) * 100.0).round() as u32;
    let cursor_packs = config.active_cursor_pack_paths();
    let motion_packs = config.active_motion_pack_paths();
    format!(
        "- 版本: v{version}
- 系统版本: {os_version} ({arch})
- 管理员权限: {elevated}
- 系统 DPI: {dpi} ({dpi_pct}%)
- 帧率上限 (max_fps): {max_fps}
- 全屏让位 (yield_on_fullscreen): {yield_fs}
- 提权窗口让位 (yield_on_elevated): {yield_el}
- 截图/录屏隐藏光标 (exclude_from_capture): {exclude_cap}
- 局部 2x 超采样 (supersample_2x): {ss2x}
- 光标包 (.ffcpack): {cursor_packs}
- 动效包 (.ffmpack): {motion_packs}",
        version = env!("CARGO_PKG_VERSION"),
        os_version = os_version,
        arch = std::env::consts::ARCH,
        elevated = if elevated { "是" } else { "否" },
        dpi = dpi,
        dpi_pct = dpi_pct,
        max_fps = config.max_fps,
        yield_fs = config.yield_on_fullscreen,
        yield_el = config.yield_on_elevated,
        exclude_cap = config.exclude_from_capture,
        ss2x = config.supersample_2x,
        cursor_packs = format_pack_list(&cursor_packs, "FIlide Cursor"),
        motion_packs = format_pack_list(&motion_packs, "Fluctus Motion"),
    )
}

fn default_issue_title(template: IssueTemplate) -> &'static str {
    match template {
        IssueTemplate::BugReport => "[Bug] ",
        IssueTemplate::FeatureRequest => "[Feature] ",
        IssueTemplate::Question => "[Question] ",
    }
}

fn build_issue_url(title: &str, body: &str) -> String {
    let encoded_body = percent_encode_query_value(body);
    let trimmed_title = title.trim();
    if trimmed_title.is_empty() {
        format!("{ISSUES_NEW_URL}?body={encoded_body}")
    } else {
        format!(
            "{ISSUES_NEW_URL}?title={}&body={encoded_body}",
            percent_encode_query_value(trimmed_title)
        )
    }
}

fn build_issue_template(
    template: IssueTemplate,
    config: &Config,
    os_version: &str,
    elevated: bool,
    dpi: u32,
) -> String {
    let diag = build_diagnostics_text(config, os_version, elevated, dpi);
    match template {
        IssueTemplate::BugReport => format!(
            "## 问题描述
（请简要描述你遇到的漏洞或异常现象）

## 复现步骤
1. 
2. 

## 预期行为
（你期望发生什么）

## 运行环境（自动填写）
{diag}
"
        ),
        IssueTemplate::FeatureRequest => format!(
            "## 功能描述
（请简要描述你希望新增或改进的功能）

## 使用场景
（什么情况下会用到这个功能，当前有什么不便）

## 可选方案（可选）
（如果你有偏好的交互或实现方式，可以在这里补充）

## 运行环境（自动填写）
{diag}
"
        ),
        IssueTemplate::Question => format!(
            "## 想咨询的问题
（请简要描述你的疑问或配置问题）

## 已尝试的做法
（如果已经试过某些设置或排查步骤，可以在这里说明）

## 运行环境（自动填写）
{diag}
"
        ),
    }
}

fn percent_encode_query_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 32);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn open_directory(dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let status = std::process::Command::new("xdg-open").arg(dir).spawn();
    status.map(|_| ()).map_err(|e| e.to_string())
}

impl SettingsApp {
    fn apply_installed_marketplace_pack(&mut self, outcome: marketplace::InstalledPackOutcome) {
        let dest_str = outcome.path.to_string_lossy().into_owned();
        match outcome.entry.kind {
            marketplace::CommunityPackKind::Cursor => {
                self.installed_packs = scan_packs_dir(&self.packs_dir);
                let mut list = self.config.active_cursor_pack_paths();
                list.retain(|p| p != &dest_str);
                list.push(dest_str.clone());
                self.config.enabled_cursor_packs = list;
                self.config.pack_path = Some(dest_str);
                let active = self.config.active_cursor_pack_paths();
                let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                self.static_sync_prompt_visible = true;
                self.status_text = format!(
                    "已从社区市场安装并启用光标包：{} v{}",
                    outcome.entry.name, outcome.entry.version
                );
                self.dirty = true;
            }
            marketplace::CommunityPackKind::Motion => {
                self.installed_motion_packs = scan_motion_packs_dir(&self.packs_dir);
                enable_motion_pack(&mut self.config, dest_str);
                let (reg, _) =
                    load_motion_registry_paths_for_gui(&self.config.active_motion_pack_paths());
                self.motion_registry = reg;
                self.status_text = format!(
                    "已从社区市场安装并启用动效包：{} v{}",
                    outcome.entry.name, outcome.entry.version
                );
                self.dirty = true;
            }
        }
    }

    fn toggle_local_marketplace_pack(
        &mut self,
        kind: marketplace::CommunityPackKind,
        path_str: String,
        name: &str,
        enable: bool,
    ) {
        match kind {
            marketplace::CommunityPackKind::Cursor => {
                let mut list = self.config.active_cursor_pack_paths();
                list.retain(|p| p != &path_str);
                if enable {
                    list.push(path_str);
                }
                self.config.enabled_cursor_packs = list;
                self.config.pack_path = self.config.enabled_cursor_packs.last().cloned();
                let active = self.config.active_cursor_pack_paths();
                let _ = apply_packs_to_renderer_gui(&mut self.preview_renderer, &active);
                self.static_sync_prompt_visible = true;
                self.status_text = if enable {
                    format!("已启用光标包：{name}")
                } else {
                    format!("已停用光标包：{name}")
                };
                self.dirty = true;
            }
            marketplace::CommunityPackKind::Motion => {
                let mut list = self.config.active_motion_pack_paths();
                list.retain(|p| p != &path_str);
                if enable {
                    list.push(path_str);
                }
                self.config.enabled_motion_packs = list;
                self.config.motion_pack_path = self.config.enabled_motion_packs.last().cloned();
                let (reg, _) =
                    load_motion_registry_paths_for_gui(&self.config.active_motion_pack_paths());
                self.motion_registry = reg;
                self.status_text = if enable {
                    format!("已启用动效包：{name}")
                } else {
                    format!("已停用动效包：{name}")
                };
                self.dirty = true;
            }
        }
    }

    fn render_marketplace(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "社区市场", tokens);

        if !self.marketplace.has_started_initial_load() {
            self.marketplace.request_refresh(ui.ctx());
        }

        // Top toolbar card: filter chips, search, refresh, submit & repo links.
        md3_card(ui, tokens, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (filter, label) in [
                    (marketplace::MarketFilter::All, "全部"),
                    (marketplace::MarketFilter::Cursor, "光标包"),
                    (marketplace::MarketFilter::Motion, "动效包"),
                ] {
                    if chip_button(ui, self.marketplace.filter == filter, label, tokens).clicked() {
                        self.marketplace.filter = filter;
                    }
                }
                ui.add_space(6.0);
                let refresh_label = if self.marketplace.is_loading_index() {
                    "刷新中..."
                } else {
                    "刷新列表"
                };
                if ui
                    .add_enabled(
                        !self.marketplace.is_loading_index(),
                        egui::Button::new(
                            egui::RichText::new(refresh_label)
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container_high)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(16))
                        .min_size(egui::vec2(0.0, 28.0)),
                    )
                    .clicked()
                {
                    self.marketplace.request_refresh(ui.ctx());
                }
                if chip_button(ui, false, "投稿拓展包 ↗", tokens).clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(marketplace::SUBMIT_ISSUE_URL));
                }
                if chip_button(ui, false, "打开仓库 ↗", tokens).clicked() {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(marketplace::REPO_URL));
                }
            });
            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.marketplace.search)
                    .hint_text("搜索名称、作者或简介...")
                    .margin(egui::vec2(10.0, 7.0))
                    .desired_width(ui.available_width().max(180.0)),
            );
            ui.add_space(4.0);
            let source_hint = if let Some(index) = self.marketplace.index() {
                format!(
                    "来源：Fluctus-Community-Packs（共 {} 个拓展包 · 自动 SHA-256 校验）",
                    index.packs.len()
                )
            } else {
                "来源：Fluctus-Community-Packs（首次打开自动拉取索引，自动使用系统代理）".to_owned()
            };
            ui.label(
                egui::RichText::new(source_hint)
                    .size(11.0)
                    .color(tokens.on_surface_variant),
            );
        });

        ui.add_space(10.0);

        if let Some(err) = self.marketplace.last_error().map(str::to_owned) {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new(format!("加载社区索引失败：{err}"))
                        .size(12.5)
                        .color(egui::Color32::from_rgb(217, 65, 65)),
                );
                ui.add_space(6.0);
                if chip_button(ui, false, "重试", tokens).clicked() {
                    self.marketplace.request_refresh(ui.ctx());
                }
            });
            if self.marketplace.index().is_none() {
                return;
            }
            ui.add_space(8.0);
        }

        let Some(entries) = self.marketplace.index().map(|idx| idx.packs.clone()) else {
            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        egui::RichText::new("正在获取社区拓展包索引...")
                            .size(12.5)
                            .color(tokens.on_surface_variant),
                    );
                });
            });
            return;
        };

        let query = self.marketplace.search.trim().to_ascii_lowercase();
        let filtered: Vec<marketplace::CommunityPackEntry> = entries
            .into_iter()
            .filter(|entry| match self.marketplace.filter {
                marketplace::MarketFilter::All => true,
                marketplace::MarketFilter::Cursor => {
                    entry.kind == marketplace::CommunityPackKind::Cursor
                }
                marketplace::MarketFilter::Motion => {
                    entry.kind == marketplace::CommunityPackKind::Motion
                }
            })
            .filter(|entry| {
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    entry.name,
                    entry.author,
                    entry.description.as_deref().unwrap_or(""),
                    entry.directory
                )
                .to_ascii_lowercase();
                haystack.contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            md3_card(ui, tokens, |ui| {
                ui.label(
                    egui::RichText::new("没有匹配的社区拓展包")
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                );
            });
            return;
        }

        let active_cursor_paths = self.config.active_cursor_pack_paths();
        let active_motion_paths = self.config.active_motion_pack_paths();
        let theme = self.config.theme;

        for entry in filtered {
            let key = entry.unique_key();
            let preview_url = entry.preview_url_for_theme(theme);
            if let Some(url) = preview_url.as_deref() {
                self.marketplace.request_preview(url, ui.ctx());
            }

            let local_filename = entry.local_filename().ok();
            let local_path = local_filename
                .as_ref()
                .map(|name| self.packs_dir.join(name));
            let local_path_str = local_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned());
            let installed_version: Option<String> = match (entry.kind, local_path.as_ref()) {
                (marketplace::CommunityPackKind::Cursor, Some(lp)) => self
                    .installed_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                (marketplace::CommunityPackKind::Motion, Some(lp)) => self
                    .installed_motion_packs
                    .iter()
                    .find(|p| p.path.as_ref() == Some(lp) && p.error.is_none())
                    .map(|p| p.version.clone()),
                _ => None,
            };
            let is_active = match (entry.kind, local_path_str.as_deref()) {
                (marketplace::CommunityPackKind::Cursor, Some(ps)) => {
                    active_cursor_paths.iter().any(|p| p == ps)
                }
                (marketplace::CommunityPackKind::Motion, Some(ps)) => {
                    active_motion_paths.iter().any(|p| p == ps)
                }
                _ => false,
            };
            let is_installing = self.marketplace.is_installing(&key);

            md3_card(ui, tokens, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&entry.name)
                            .size(14.5)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    );
                    egui::Frame::NONE
                        .fill(tokens.primary_container)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(7, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(entry.kind.label())
                                    .size(10.5)
                                    .color(tokens.on_primary_container),
                            );
                        });
                    ui.label(
                        egui::RichText::new(format!("v{}", entry.version))
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_installing {
                            ui.add_enabled(
                                false,
                                egui::Button::new("下载中...")
                                    .corner_radius(CornerRadius::same(16))
                                    .min_size(egui::vec2(84.0, 28.0)),
                            );
                        } else if installed_version.as_deref() == Some(entry.version.as_str()) {
                            if let Some(ps) = local_path_str.clone() {
                                let (btn_text, enable) = if is_active {
                                    ("停用", false)
                                } else {
                                    ("立即启用", true)
                                };
                                if chip_button(ui, is_active, btn_text, tokens).clicked() {
                                    self.toggle_local_marketplace_pack(
                                        entry.kind,
                                        ps,
                                        &entry.name,
                                        enable,
                                    );
                                }
                            }
                        } else {
                            let label = if installed_version.is_some() {
                                "更新并启用"
                            } else {
                                "下载并启用"
                            };
                            let dl_btn = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(12.0)
                                    .family(semibold_family())
                                    .color(tokens.on_primary),
                            )
                            .fill(tokens.primary)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(egui::vec2(88.0, 28.0));
                            if ui.add(dl_btn).clicked() {
                                self.marketplace.request_install(
                                    entry.clone(),
                                    self.packs_dir.clone(),
                                    ui.ctx(),
                                );
                            }
                        }
                    });
                });

                let mut meta_parts: Vec<String> = Vec::new();
                if !entry.author.trim().is_empty() {
                    meta_parts.push(format!("作者：{}", entry.author.trim()));
                }
                if let Some(lic) = entry.license.as_deref().filter(|s| !s.trim().is_empty()) {
                    meta_parts.push(format!("协议：{lic}"));
                }
                if entry.size_bytes > 0 {
                    meta_parts.push(format!("{:.1} KB", entry.size_bytes as f64 / 1024.0));
                }
                if let Some(min_v) = entry
                    .min_ffc_version
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    meta_parts.push(format!("要求 ≥ v{min_v}"));
                }
                if let Some(mc) = entry.motion_count {
                    meta_parts.push(format!("{mc} 个动效"));
                }
                if !meta_parts.is_empty() {
                    ui.label(
                        egui::RichText::new(meta_parts.join(" · "))
                            .size(11.0)
                            .color(tokens.on_surface_variant),
                    );
                }

                if let Some(desc) = entry
                    .description
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(desc)
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .wrap(),
                    );
                }

                if let Some(url) = preview_url.as_deref() {
                    ui.add_space(6.0);
                    if let Some(handle) = self.marketplace.preview_texture(url) {
                        let size = handle.size_vec2();
                        let max_w = ui.available_width().max(120.0);
                        let max_h = 150.0_f32;
                        let scale = (max_w / size.x.max(1.0))
                            .min(max_h / size.y.max(1.0))
                            .min(1.0);
                        let display = size * scale;
                        ui.add(egui::Image::from_texture(handle).fit_to_exact_size(display));
                    } else if self.marketplace.preview_failed(url) {
                        ui.label(
                            egui::RichText::new("预览图加载失败")
                                .size(11.0)
                                .color(tokens.on_surface_variant),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("预览图加载中...")
                                .size(11.0)
                                .color(tokens.on_surface_variant),
                        );
                    }
                }

                if let Some(err) = self.marketplace.install_error(&key) {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(err)
                            .size(11.5)
                            .color(egui::Color32::from_rgb(217, 65, 65)),
                    );
                }
            });
            ui.add_space(8.0);
        }
    }

    fn render_playground(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "关于", tokens);

        // Top Hero card: vector icon + title + version badge + tagline, Star & Releases on next row.
        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                draw_vector_app_icon(ui, 46.0, tokens);
                ui.add_space(10.0);

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Filide Fluctus Cursor")
                                .size(17.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(4.0);
                        egui::Frame::NONE
                            .fill(tokens.primary_container)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                        .size(11.0)
                                        .family(semibold_family())
                                        .color(tokens.on_surface),
                                );
                            });
                    });
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(
                            "Windows 动态矢量光标引擎 · 支持 .ffcpack 光标包与 .ffmpack 动效包",
                        )
                        .size(12.0)
                        .color(tokens.on_surface_variant),
                    );
                });
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                let star_btn = egui::Button::new(
                    egui::RichText::new("★ 给仓库点个 Star")
                        .size(12.0)
                        .family(semibold_family())
                        .color(tokens.on_primary),
                )
                .fill(tokens.primary)
                .stroke(Stroke::NONE)
                .corner_radius(CornerRadius::same(16))
                .min_size(egui::vec2(0.0, 32.0));
                if ui
                    .add(star_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("喜欢这个项目的话，欢迎在 GitHub 点个 Star 支持")
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(REPO_URL));
                }

                ui.add_space(6.0);

                let releases_btn = egui::Button::new(
                    egui::RichText::new("Releases ↗")
                        .size(12.0)
                        .color(tokens.on_surface),
                )
                .fill(tokens.surface_container)
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius::same(16))
                .min_size(egui::vec2(0.0, 32.0));
                if ui
                    .add(releases_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("查看历史版本与更新日志")
                    .clicked()
                {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(RELEASES_URL));
                }
            });
        });

        ui.add_space(10.0);

        let avail_w = ui.available_width().max(440.0);
        // Leave a small bottom margin so the Issue card fills the viewport without triggering outer scroll.
        let remaining_h = (ui.available_height() - 12.0).max(240.0);
        let gap = 12.0_f32;
        let left_w = ((avail_w - gap) * 0.34).clamp(185.0, 240.0);
        let right_w = (avail_w - gap - left_w).max(240.0);

        ui.horizontal_top(|ui| {
            // Left column: Related projects.
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("相关项目")
                                .size(14.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(8.0);

                        for (label, url, hint) in [
                            ("GitHub 主页 ↗", GITHUB_HOME_URL, "打开 FloranceYeh GitHub 主页"),
                            ("Filide-Fluctus-Cursor ↗", REPO_URL, "动态矢量光标引擎仓库"),
                            ("FIlide Cursor ↗", FILIDE_CURSOR_URL, "静态矢量光标包仓库"),
                            ("Filide-Font ↗", FILIDE_FONT_URL, "开源圆体字体仓库"),
                        ] {
                            let btn = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(12.0)
                                    .color(tokens.on_surface),
                            )
                            .fill(tokens.surface_container)
                            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                            .corner_radius(CornerRadius::same(10))
                            .min_size(egui::vec2(ui.available_width(), 32.0));
                            if ui
                                .add(btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(hint)
                                .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                            ui.add_space(6.0);
                        }
                    });

                    ui.add_space(10.0);

                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("快捷操作")
                                .size(14.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(8.0);

                        let open_dir_btn = egui::Button::new(
                            egui::RichText::new("打开配置目录")
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(10))
                        .min_size(egui::vec2(ui.available_width(), 32.0));
                        if ui
                            .add(open_dir_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("在文件管理器中打开配置文件所在目录")
                            .clicked()
                        {
                            let dir = self
                                .config_path
                                .parent()
                                .filter(|p| !p.as_os_str().is_empty())
                                .unwrap_or_else(|| Path::new("."));
                            match open_directory(dir) {
                                Ok(()) => {
                                    self.issue_feedback = Some("已打开配置目录".to_owned());
                                }
                                Err(err) => {
                                    self.issue_feedback =
                                        Some(format!("无法打开配置目录: {err}"));
                                }
                            }
                        }

                        ui.add_space(6.0);

                        let copy_diag_btn = egui::Button::new(
                            egui::RichText::new("复制诊断信息")
                                .size(12.0)
                                .color(tokens.on_surface),
                        )
                        .fill(tokens.surface_container)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(10))
                        .min_size(egui::vec2(ui.available_width(), 32.0));
                        if ui
                            .add(copy_diag_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("复制当前环境诊断信息（不含本地绝对路径）")
                            .clicked()
                        {
                            let os_ver = cursor_platform_win::elevation::os_version_string();
                            let elevated =
                                cursor_platform_win::elevation::is_current_process_elevated();
                            let dpi = cursor_platform_win::dpi::system_dpi();
                            let diag =
                                build_diagnostics_text(&self.config, &os_ver, elevated, dpi);
                            ui.ctx().copy_text(diag);
                            self.issue_feedback = Some("已复制诊断信息到剪贴板".to_owned());
                        }
                    });
                },
            );

            ui.add_space(gap);

            // Right column: License + Issue template pill + full-height Issue form.
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, remaining_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    egui::Frame::NONE
                        .fill(tokens.surface_container_low)
                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            let card_inner_h = (remaining_h - 30.0).max(180.0);
                            ui.set_max_height(card_inner_h);
                            ui.set_min_height(card_inner_h);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("开源协议：")
                                        .size(12.5)
                                        .color(tokens.on_surface_variant),
                                );
                                ui.label(
                                    egui::RichText::new("GPL-3.0-only")
                                        .size(12.5)
                                        .family(semibold_family())
                                        .color(tokens.on_surface),
                                );
                                ui.label(
                                    egui::RichText::new("  ·  作者：FloranceYeh")
                                        .size(12.0)
                                        .color(tokens.on_surface_variant),
                                );
                            });

                            ui.add_space(8.0);

                            let prev_template = self.issue_template;
                            sub_tab_bar_compact(
                                ui,
                                &mut self.issue_template,
                                &[
                                    (IssueTemplate::BugReport, "漏洞报告"),
                                    (IssueTemplate::FeatureRequest, "功能请求"),
                                    (IssueTemplate::Question, "使用咨询"),
                                ],
                                tokens,
                            );
                            if self.issue_template != prev_template {
                                let os_ver = cursor_platform_win::elevation::os_version_string();
                                let elevated =
                                    cursor_platform_win::elevation::is_current_process_elevated();
                                let dpi = cursor_platform_win::dpi::system_dpi();
                                self.issue_title = default_issue_title(self.issue_template).to_owned();
                                self.issue_draft = build_issue_template(
                                    self.issue_template,
                                    &self.config,
                                    &os_ver,
                                    elevated,
                                    dpi,
                                );
                                self.issue_feedback = Some("已切换 Issue 模板".to_owned());
                            }

                            ui.add_space(8.0);

                            let title_w = (ui.available_width() - 2.0).max(120.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut self.issue_title)
                                    .desired_width(title_w)
                                    .font(egui::FontId::proportional(12.5))
                                    .margin(Margin {
                                        left: 10,
                                        right: 10,
                                        top: 6,
                                        bottom: 6,
                                    })
                                    .hint_text("Issue 标题（必填）"),
                            );

                            ui.add_space(6.0);

                            // Reserve space at the bottom for spacing + submit row (8 + 34 + 6 margin).
                            let editor_h = (ui.available_height() - 48.0).max(110.0);
                            egui::ScrollArea::vertical()
                                .id_salt("about_issue_draft_scroll")
                                .max_height(editor_h)
                                .min_scrolled_height(editor_h)
                                .show(ui, |ui| {
                                    let editor_w = (ui.available_width() - 2.0).max(120.0);
                                    ui.add(
                                        egui::TextEdit::multiline(&mut self.issue_draft)
                                            .desired_width(editor_w)
                                            .min_size(egui::vec2(editor_w, (editor_h - 6.0).max(100.0)))
                                            .font(egui::FontId::proportional(12.0))
                                            .margin(Margin {
                                                left: 10,
                                                right: 10,
                                                top: 10,
                                                bottom: 10,
                                            })
                                            .hint_text("在此填写问题内容、复现步骤与环境信息…"),
                                    );
                                });

                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                if let Some(msg) = &self.issue_feedback {
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .size(11.5)
                                            .color(tokens.on_surface_variant),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let submit_btn = egui::Button::new(
                                            egui::RichText::new("提交 Issue ↗")
                                                .size(12.0)
                                                .family(semibold_family())
                                                .color(tokens.on_primary),
                                        )
                                        .fill(tokens.primary)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(16))
                                        .min_size(egui::vec2(108.0, 32.0));
                                        if ui
                                            .add(submit_btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text("将上方内容编码后打开 GitHub 新建 Issue 页面")
                                            .clicked()
                                        {
                                            let url = build_issue_url(
                                                &self.issue_title,
                                                &self.issue_draft,
                                            );
                                            if url.len() > MAX_ISSUE_URL_LEN {
                                                ui.ctx().copy_text(self.issue_draft.clone());
                                                ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                    ISSUES_NEW_URL,
                                                ));
                                                self.issue_feedback = Some(
                                                    "内容较长，已复制到剪贴板并打开新建 Issue 页面"
                                                        .to_owned(),
                                                );
                                            } else {
                                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                                self.issue_feedback = Some(
                                                    "已在浏览器打开 GitHub Issue 页面".to_owned(),
                                                );
                                            }
                                        }

                                        ui.add_space(6.0);

                                        let reset_btn = egui::Button::new(
                                            egui::RichText::new("重填模板")
                                                .size(12.0)
                                                .color(tokens.on_surface_variant),
                                        )
                                        .fill(egui::Color32::TRANSPARENT)
                                        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                                        .corner_radius(CornerRadius::same(16))
                                        .min_size(egui::vec2(0.0, 32.0));
                                        if ui
                                            .add(reset_btn)
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .on_hover_text("用当前模板与最新环境信息重置文本框")
                                            .clicked()
                                        {
                                            let os_ver =
                                                cursor_platform_win::elevation::os_version_string();
                                            let elevated =
                                                cursor_platform_win::elevation::is_current_process_elevated();
                                            let dpi = cursor_platform_win::dpi::system_dpi();
                                            self.issue_title =
                                                default_issue_title(self.issue_template).to_owned();
                                            self.issue_draft = build_issue_template(
                                                self.issue_template,
                                                &self.config,
                                                &os_ver,
                                                elevated,
                                                dpi,
                                            );
                                            self.issue_feedback =
                                                Some("已用最新环境信息重填模板".to_owned());
                                        }
                                    },
                                );
                            });
                        });
                },
            );
        });
    }
}

fn page_heading(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(21.0)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
    ui.add_space(6.0);
}

fn field_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(13.5)
            .family(semibold_family())
            .color(tokens.on_surface),
    );
}

fn animation_header(ui: &mut egui::Ui, title: &str, subtitle: &str, tokens: Md3Tokens) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(16.0)
                .family(semibold_family())
                .color(tokens.on_surface),
        );
        if !subtitle.is_empty() {
            ui.label(
                egui::RichText::new(subtitle)
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );
        }
    });
    ui.add_space(4.0);
}

fn section_caption(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(12.0)
            .family(semibold_family())
            .color(tokens.primary),
    );
    ui.add_space(6.0);
}

fn sub_tab_bar<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    items: &[(T, &str)],
    tokens: Md3Tokens,
) {
    egui::Frame::new()
        .fill(tokens.surface_container)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(4))
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 2.0).max(160.0);
            let gap = 4.0;
            let count = items.len().max(1) as f32;
            let tab_w = ((inner_w - gap * (count - 1.0)) / count).max(64.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(value, label) in items {
                    let selected = *active == value;
                    let fill = if selected {
                        tokens.primary
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        tokens.on_primary
                    } else {
                        tokens.on_surface_variant
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(12.5)
                            .family(semibold_family())
                            .color(fg),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(16))
                    .min_size(egui::vec2(tab_w, 30.0));
                    if ui.add(btn).clicked() && !selected {
                        *active = value;
                    }
                }
            });
        });
}

fn sub_tab_bar_compact<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    active: &mut T,
    items: &[(T, &str)],
    tokens: Md3Tokens,
) {
    egui::Frame::new()
        .fill(tokens.surface_container)
        .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
        .corner_radius(CornerRadius::same(15))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            let inner_w = (ui.available_width() - 2.0).max(160.0);
            let gap = 3.0;
            let count = items.len().max(1) as f32;
            let tab_w = ((inner_w - gap * (count - 1.0)) / count).max(52.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &(value, label) in items {
                    let selected = *active == value;
                    let fill = if selected {
                        tokens.primary
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let fg = if selected {
                        tokens.on_primary
                    } else {
                        tokens.on_surface_variant
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(11.5)
                            .family(semibold_family())
                            .color(fg),
                    )
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(12))
                    .min_size(egui::vec2(tab_w, 23.0));
                    if ui.add(btn).clicked() && !selected {
                        *active = value;
                    }
                }
            });
        });
}

fn slider_label(ui: &mut egui::Ui, text: &str, tokens: Md3Tokens) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .color(tokens.on_surface_variant),
    );
}

fn chip_button(
    ui: &mut egui::Ui,
    selected: bool,
    label: &str,
    tokens: Md3Tokens,
) -> egui::Response {
    let fill = if selected {
        tokens.primary
    } else {
        tokens.surface_container
    };
    let fg = if selected {
        tokens.on_primary
    } else {
        tokens.on_surface
    };
    let stroke = if selected {
        Stroke::NONE
    } else {
        Stroke::new(1.0_f32, tokens.outline_variant)
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.5).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(16)),
    )
}

fn cursor_kind_label(kind: CursorKind) -> &'static str {
    kind.display_name_zh()
}

fn curve_label(curve: MotionCurve) -> &'static str {
    match curve {
        MotionCurve::Linear => "线性 Linear",
        MotionCurve::EaseOutCubic => "柔缓减速 EaseOut",
        MotionCurve::EaseInOutQuad => "平滑过渡 EaseInOut",
        MotionCurve::SpringSnappy => "清脆弹簧 Spring",
        MotionCurve::SpringBouncy => "Q 弹过冲 Bouncy",
    }
}

#[allow(clippy::too_many_arguments)]
fn hotkey_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    slot: HotkeySlot,
    value: &mut String,
    default_value: &str,
    recording: &mut Option<HotkeySlot>,
    dirty: &mut bool,
    tokens: Md3Tokens,
) {
    let is_recording = *recording == Some(slot);
    let left_w = (ui.available_width() - 236.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.label(
                    egui::RichText::new(title)
                        .size(13.5)
                        .family(semibold_family())
                        .color(tokens.on_surface),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(subtitle)
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if chip_button(ui, false, "默认", tokens).clicked() && value != default_value {
                *value = default_value.to_owned();
                *recording = None;
                *dirty = true;
            }
            if chip_button(ui, false, "清除", tokens).clicked() && !value.is_empty() {
                value.clear();
                *recording = None;
                *dirty = true;
            }
            let btn_label = if is_recording {
                "请按键…".to_owned()
            } else if value.trim().is_empty() {
                "未设置".to_owned()
            } else {
                value.clone()
            };
            if chip_button(ui, is_recording, &btn_label, tokens).clicked() {
                if is_recording {
                    *recording = None;
                } else {
                    *recording = Some(slot);
                }
            }
        });
    });
}

fn format_recorded_hotkey(modifiers: egui::Modifiers, key: egui::Key) -> Option<String> {
    let key_name = match key {
        egui::Key::A => "A",
        egui::Key::B => "B",
        egui::Key::C => "C",
        egui::Key::D => "D",
        egui::Key::E => "E",
        egui::Key::F => "F",
        egui::Key::G => "G",
        egui::Key::H => "H",
        egui::Key::I => "I",
        egui::Key::J => "J",
        egui::Key::K => "K",
        egui::Key::L => "L",
        egui::Key::M => "M",
        egui::Key::N => "N",
        egui::Key::O => "O",
        egui::Key::P => "P",
        egui::Key::Q => "Q",
        egui::Key::R => "R",
        egui::Key::S => "S",
        egui::Key::T => "T",
        egui::Key::U => "U",
        egui::Key::V => "V",
        egui::Key::W => "W",
        egui::Key::X => "X",
        egui::Key::Y => "Y",
        egui::Key::Z => "Z",
        egui::Key::Num0 => "0",
        egui::Key::Num1 => "1",
        egui::Key::Num2 => "2",
        egui::Key::Num3 => "3",
        egui::Key::Num4 => "4",
        egui::Key::Num5 => "5",
        egui::Key::Num6 => "6",
        egui::Key::Num7 => "7",
        egui::Key::Num8 => "8",
        egui::Key::Num9 => "9",
        egui::Key::F1 => "F1",
        egui::Key::F2 => "F2",
        egui::Key::F3 => "F3",
        egui::Key::F4 => "F4",
        egui::Key::F5 => "F5",
        egui::Key::F6 => "F6",
        egui::Key::F7 => "F7",
        egui::Key::F8 => "F8",
        egui::Key::F9 => "F9",
        egui::Key::F10 => "F10",
        egui::Key::F11 => "F11",
        egui::Key::F12 => "F12",
        egui::Key::Space => "Space",
        egui::Key::Tab => "Tab",
        egui::Key::Insert => "Insert",
        egui::Key::Delete => "Delete",
        egui::Key::Home => "Home",
        egui::Key::End => "End",
        egui::Key::PageUp => "PageUp",
        egui::Key::PageDown => "PageDown",
        egui::Key::ArrowUp => "Up",
        egui::Key::ArrowDown => "Down",
        egui::Key::ArrowLeft => "Left",
        egui::Key::ArrowRight => "Right",
        _ => return None,
    };

    let mut parts: Vec<&str> = Vec::new();
    if modifiers.ctrl || modifiers.command {
        parts.push("Ctrl");
    }
    if modifiers.alt {
        parts.push("Alt");
    }
    if modifiers.shift {
        parts.push("Shift");
    }
    if parts.is_empty()
        && !matches!(
            key,
            egui::Key::F1
                | egui::Key::F2
                | egui::Key::F3
                | egui::Key::F4
                | egui::Key::F5
                | egui::Key::F6
                | egui::Key::F7
                | egui::Key::F8
                | egui::Key::F9
                | egui::Key::F10
                | egui::Key::F11
                | egui::Key::F12
        )
    {
        return None;
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

fn paint_fingerprint_preview(
    ui: &mut egui::Ui,
    silhouette: &[u64; cursor_platform_win::fingerprint::SILHOUETTE_WORDS],
    luma_mask: &[u64; cursor_platform_win::fingerprint::SILHOUETTE_WORDS],
    size: f32,
    tokens: Md3Tokens,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), tokens.surface_container);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, tokens.outline_variant),
        egui::StrokeKind::Inside,
    );
    let dim = cursor_platform_win::fingerprint::FINGERPRINT_DIM;
    let pad = 4.0;
    let inner = (size - pad * 2.0).max(1.0);
    let cell = inner / dim as f32;
    let has_luma = luma_mask.iter().any(|&w| w != 0);
    let mut mesh = egui::Mesh::default();
    for gy in 0..dim {
        for gx in 0..dim {
            let bit = gy * dim + gx;
            if (silhouette[bit / 64] & (1u64 << (bit % 64))) != 0 {
                let is_dark = (luma_mask[bit / 64] & (1u64 << (bit % 64))) != 0;
                let color = if has_luma && !is_dark {
                    tokens.primary.linear_multiply(0.32)
                } else {
                    tokens.primary
                };
                let p0 = egui::pos2(
                    rect.left() + pad + gx as f32 * cell,
                    rect.top() + pad + gy as f32 * cell,
                );
                let px = egui::Rect::from_min_size(p0, egui::vec2(cell, cell));
                mesh.add_colored_rect(px, color);
            }
        }
    }
    if !mesh.is_empty() {
        painter.add(egui::Shape::Mesh(Arc::new(mesh)));
    }
}

fn cursor_kind_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut CursorKind,
    groups: &[(String, Vec<CursorKind>)],
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    let current_source = groups
        .iter()
        .find(|(_, kinds)| kinds.contains(current))
        .map(|(name, _)| name.as_str())
        .unwrap_or("FIlide Cursor");
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(cursor_kind_label(*current)).color(tokens.on_surface))
        .width(156.0)
        .show_ui(ui, |ui| {
            for (group_idx, (source_name, kinds)) in groups.iter().enumerate() {
                if group_idx > 0 {
                    ui.separator();
                }
                ui.label(
                    egui::RichText::new(source_name)
                        .size(10.5)
                        .color(tokens.on_surface_variant),
                );
                for &kind in kinds {
                    let selected = *current == kind;
                    let color = if selected {
                        tokens.primary
                    } else {
                        tokens.on_surface
                    };
                    if ui
                        .selectable_label(
                            selected,
                            egui::RichText::new(format!("  {}", cursor_kind_label(kind)))
                                .color(color),
                        )
                        .on_hover_text(format!("来源：{source_name}"))
                        .clicked()
                        && !selected
                    {
                        *current = kind;
                        changed = true;
                    }
                }
            }
        })
        .response
        .on_hover_text(format!("来源：{current_source}"));
    changed
}

#[cfg(windows)]
fn pick_json_open_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("JSON 指纹规则", &["json"])
        .pick_file()
}

#[cfg(not(windows))]
fn pick_json_open_dialog() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn pick_json_save_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_file_name("custom-fingerprints.json")
        .add_filter("JSON 指纹规则", &["json"])
        .save_file()
}

#[cfg(not(windows))]
fn pick_json_save_dialog() -> Option<PathBuf> {
    None
}

fn curve_field(
    ui: &mut egui::Ui,
    label: &str,
    id_salt: &str,
    curve: &mut MotionCurve,
    tokens: Md3Tokens,
    plot: impl FnOnce(&mut egui::Ui, MotionCurve, Md3Tokens),
) -> bool {
    field_label(ui, label, tokens);
    ui.horizontal_wrapped(|ui| {
        let changed = curve_selector(ui, id_salt, curve, tokens);
        plot(ui, *curve, tokens);
        changed
    })
    .inner
}

fn curve_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut MotionCurve,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(curve_label(*current)).color(tokens.on_surface))
        .width(ui.available_width().min(176.0))
        .truncate()
        .show_ui(ui, |ui| {
            for curve in MotionCurve::ALL {
                let selected = *current == curve;
                let color = if selected {
                    tokens.primary
                } else {
                    tokens.on_surface
                };
                if ui
                    .selectable_label(
                        selected,
                        egui::RichText::new(curve_label(curve)).color(color),
                    )
                    .clicked()
                    && !selected
                {
                    *current = curve;
                    changed = true;
                }
            }
        });
    changed
}

#[allow(clippy::too_many_arguments)]
fn button_anim_card(
    ui: &mut egui::Ui,
    id_salt: &str,
    slot_key: &str,
    title: &str,
    subtitle: &str,
    click_groups: &[(String, Vec<&cursor_core::MotionDef>)],
    motion_bindings: &mut std::collections::BTreeMap<String, String>,
    action: &mut ButtonAction,
    curve: &mut MotionCurve,
    strength: &mut f32,
    rebound:f32,
    renderer:&mut RigVectorRenderer,
    theme:ThemeVariant,
    seed:[u8;3],
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    md3_card(ui, tokens, |ui| {
        animation_header(ui, title, subtitle, tokens);
        let default_action = match id_salt {
            "middle_anim" => ButtonAction::Squeeze,
            "right_anim" => ButtonAction::Secondary,
            _ => ButtonAction::Primary,
        };
        let mut enabled = *action != ButtonAction::None;
        if md3_switch_row(ui, "启用点击动画", "", &mut enabled, tokens) {
            *action = if enabled {
                default_action
            } else {
                ButtonAction::None
            };
            changed = true;
        }
        ui.add_space(4.0);
        let mut selected_motion_id = motion_bindings
            .get(slot_key)
            .cloned()
            .filter(|id| {
                click_groups
                    .iter()
                    .any(|(_, ms)| ms.iter().any(|m| &m.id == id))
            })
            .or_else(|| action.motion_id().map(str::to_owned));
        for (group_idx, (pack_source, motions)) in click_groups.iter().enumerate() {
            if group_idx > 0 {
                ui.add_space(6.0);
            }
            let items: Vec<(usize, &str)> = motions
                .iter()
                .enumerate()
                .map(|(i, m)| (i, m.name.as_str()))
                .collect();
            let selected_idx = selected_motion_id
                .as_deref()
                .and_then(|id| motions.iter().position(|m| m.id == id));
            if let Some(clicked_idx) = dashed_collapsible_chip_box(
                ui,
                &format!("btn_action_chips_{id_salt}_{pack_source}"),
                &items,
                selected_idx,
                pack_source,
                tokens,
            ) {
                let chosen = motions[clicked_idx];
                selected_motion_id = Some(chosen.id.clone());
                motion_bindings.insert(slot_key.to_owned(), chosen.id.clone());
                if let Some(builtin_action) = button_action_for_motion_id(&chosen.id) {
                    *action = builtin_action;
                }
                changed = true;
            }
        }
        ui.add_space(6.0);
        changed |= curve_field(ui, "响应曲线", id_salt, curve, tokens, curve_preview);
        let custom=selected_motion_id.as_deref().is_some_and(|id|click_groups.iter().flat_map(|(_,ms)|ms.iter())
            .any(|m|m.id==id && m.operator.is_none() && !m.channels.is_empty()));
        let demo=if custom || *action==ButtonAction::None {curve_animation::Demo::Response(*curve)} else {
            curve_animation::Demo::Click{curve:*curve,action:*action,strength:*strength,rebound}
        };
        curve_animation::show(ui,id_salt,demo,renderer,theme,seed,tokens);
        ui.add_space(6.0);
        field_label(ui, "强度", tokens);
        changed |= ui
            .add(egui::Slider::new(strength, 0.0..=2.0).suffix("×"))
            .changed();
    });
    changed
}

fn load_config(path: &PathBuf) -> Result<Config> {
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

fn save_config(path: &PathBuf, config: &Config) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(config)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn run_gui(config_path: PathBuf) -> eframe::Result<()> {
    run_gui_with_import(config_path, None)
}

pub fn run_gui_with_import(
    config_path: PathBuf,
    initial_import: Option<PathBuf>,
) -> eframe::Result<()> {
    const APP_ICON_RGBA: &[u8] = include_bytes!("../../../assets/app-icon-32.rgba");
    let icon = egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 32,
        height: 32,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 560.0])
            .with_min_inner_size([640.0, 480.0])
            .with_icon(std::sync::Arc::new(icon))
            .with_decorations(false)
            .with_title("Filide Fluctus Cursor"),
        ..Default::default()
    };

    eframe::run_native(
        "Filide Fluctus Cursor",
        options,
        Box::new(move |cc| {
            apply_native_window_rounding(cc);
            install_filide_font(&cc.egui_ctx);
            let mut app = SettingsApp::new(config_path)?;
            if let Some(import_path) = initial_import {
                app.page = NavPage::Appearance;
                app.request_import_dialog(import_path);
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(target_os = "windows")]
fn apply_native_window_rounding(_cc: &eframe::CreationContext<'_>) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: i32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    let title: Vec<u16> = "Filide Fluctus Cursor\0".encode_utf16().collect();
    // SAFETY: `title` is null-terminated UTF-16; `pref` is a valid 4-byte i32 for DWM.
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd != 0 {
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&pref as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_native_window_rounding(_cc: &eframe::CreationContext<'_>) {}

fn load_motion_registry_paths_for_gui(paths: &[String]) -> (MotionRegistry, String) {
    let (registry, errors) = MotionRegistry::with_pack_paths(paths);
    let msg = if !errors.is_empty() {
        format!("部分动效包加载失败：{}", errors.join("；"))
    } else if paths.is_empty() {
        "当前使用内置 Fluctus Motion 动效包".to_owned()
    } else {
        format!("已叠加启用 {} 个外部动效包", paths.len())
    };
    (registry, msg)
}

fn apply_packs_to_renderer_gui(renderer: &mut RigVectorRenderer, paths: &[String]) -> String {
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
        format!("部分光标包加载失败：{}", errors.join("；"))
    } else if paths.is_empty() {
        "当前使用内置 FIlide Cursor 光标包".to_owned()
    } else {
        format!("已叠加启用 {} 个外部光标包", paths.len())
    }
}

fn scan_motion_packs_dir(dir: &Path) -> Vec<MotionPackListEntry> {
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
                    error: Some(err),
                }
            }
        })
        .collect()
}

fn scan_packs_dir(dir: &Path) -> Vec<PackListEntry> {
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
            Ok(pack) => PackListEntry {
                path: Some(path),
                name: pack.name,
                version: pack.version,
                supports_seed: pack.palette.supports_seed,
                error: None,
            },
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
                    supports_seed: false,
                    error: Some(err),
                }
            }
        })
        .collect()
}

fn import_pack_file(
    source: &Path,
    packs_dir: &Path,
) -> Result<(PathBuf, cursor_core::CursorPack), String> {
    let is_ffcpack = source
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ffcpack"));
    if !is_ffcpack {
        return Err("仅支持导入 .ffcpack 光标包文件".to_owned());
    }
    let pack = cursor_core::CursorPack::from_file(source)?;
    fs::create_dir_all(packs_dir).map_err(|err| format!("创建光标包目录失败：{err}"))?;
    let file_name = source
        .file_name()
        .ok_or_else(|| "无效的文件名".to_owned())?;
    let dest = packs_dir.join(file_name);
    let same_file = fs::canonicalize(source).ok() == fs::canonicalize(&dest).ok();
    if !same_file {
        fs::copy(source, &dest).map_err(|err| format!("复制光标包失败：{err}"))?;
    }
    Ok((dest, pack))
}

fn open_folder(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
}

#[cfg(windows)]
fn pick_ffcpack_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Fluctus Cursor Pack", &["ffcpack"])
        .set_title("选择 .ffcpack 光标包")
        .pick_file()
}

#[cfg(not(windows))]
fn pick_ffcpack_dialog() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn pick_ffmpack_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Fluctus Motion Pack", &["ffmpack"])
        .set_title("选择 .ffmpack 动效包")
        .pick_file()
}

#[cfg(not(windows))]
fn pick_ffmpack_dialog() -> Option<PathBuf> {
    None
}

fn enable_motion_pack(config: &mut Config, path: String) {
    let mut paths = config.active_motion_pack_paths();
    paths.retain(|p| p != &path);
    paths.push(path.clone());
    config.enabled_motion_packs = paths;
    config.motion_pack_path = Some(path);
}

fn import_motion_pack_file(
    source: &Path,
    packs_dir: &Path,
) -> Result<(PathBuf, MotionPack), String> {
    let pack = MotionPack::from_file(source)?;
    fs::create_dir_all(packs_dir)
        .map_err(|e| format!("无法创建动效包目录 '{}': {e}", packs_dir.display()))?;
    let file_name = source
        .file_name()
        .ok_or_else(|| "无效的动效包文件名".to_owned())?;
    let dest = packs_dir.join(file_name);
    if source != dest {
        fs::copy(source, &dest).map_err(|e| format!("复制动效包失败 '{}': {e}", dest.display()))?;
    }
    Ok((dest, pack))
}

fn group_motions_by_source<'a>(
    registry: &'a MotionRegistry,
    event: MotionEventKind,
) -> Vec<(String, Vec<&'a cursor_core::MotionDef>)> {
    let mut groups: Vec<(String, Vec<&'a cursor_core::MotionDef>)> = Vec::new();
    for motion in registry.motions_for(event) {
        let source = registry
            .source_of(&motion.id)
            .unwrap_or("Fluctus Motion")
            .to_owned();
        if let Some((_, list)) = groups.iter_mut().find(|(name, _)| name == &source) {
            list.push(motion);
        } else {
            groups.push((source, vec![motion]));
        }
    }
    groups
}

fn motion_style_for_motion_id(id: &str) -> Option<MotionStyle> {
    match id {
        "anchored-drag" => Some(MotionStyle::AnchoredDrag),
        "elastic-bend" => Some(MotionStyle::ElasticBend),
        "glide-tilt" => Some(MotionStyle::GlideTilt),
        "follow-heading" => Some(MotionStyle::FollowHeading),
        _ => None,
    }
}

fn button_action_for_motion_id(id: &str) -> Option<ButtonAction> {
    match id {
        "primary-press" => Some(ButtonAction::Primary),
        "squeeze" => Some(ButtonAction::Squeeze),
        "secondary-wing" => Some(ButtonAction::Secondary),
        "rotate-tap" => Some(ButtonAction::RotateTap),
        _ => None,
    }
}

fn render_motion_params(
    ui: &mut egui::Ui,
    slot: &str,
    motion: &cursor_core::MotionDef,
    config: &mut Config,
    renderer: &mut RigVectorRenderer,
    tokens: Md3Tokens,
) -> bool {
    let mut resolved = config.effective_motion_params(motion);
    let mut changed = false;
    for param in &motion.params {
        ui.add_space(6.0);
        let enabled = param.is_enabled(&resolved);
        let entry = resolved
            .entry(param.key.clone())
            .or_insert_with(|| param.default_value());
        changed |= render_param_schema_row(
            ui,
            &format!("{slot}_{}_{}", motion.id,param.key),
            param,
            entry,
            enabled,
            renderer,config.theme,config.cursor_seed_color,
            (motion.operator.as_deref()==Some("scroll_spinner")).then_some(&config.scroll),
            tokens,
        );
    }
    if changed {
        config
            .motion_param_overrides
            .insert(motion.id.clone(), resolved);
    }
    changed
}

fn render_param_schema_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    schema: &cursor_core::ParamSchema,
    value: &mut cursor_core::ParamValue,
    enabled: bool,
    renderer:&mut RigVectorRenderer,
    theme:ThemeVariant,
    seed:[u8;3],
    scroll:Option<&cursor_core::ScrollAnimConfig>,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| match (&schema.kind, value) {
        (
            cursor_core::ParamKind::Float {
                min,
                max,
                step,
                unit,
                ..
            },
            cursor_core::ParamValue::Float(v),
        ) => {
            field_label(ui, &schema.label, tokens);
            let mut slider = egui::Slider::new(v, *min..=*max);
            if let Some(s) = step {
                slider = slider.step_by(*s as f64);
            }
            if let Some(u) = unit {
                slider = slider.suffix(u.as_str());
            }
            if ui.add(slider).changed() {
                changed = true;
            }
        }
        (cursor_core::ParamKind::Bool { .. }, cursor_core::ParamValue::Bool(b)) => {
            if md3_switch_row(ui, &schema.label, "", b, tokens) {
                changed = true;
            }
        }
        (cursor_core::ParamKind::Enum { options, .. }, cursor_core::ParamValue::Enum(selected)) => {
            field_label(ui, &schema.label, tokens);
            let current_label = options
                .iter()
                .find(|o| o.value == *selected)
                .map_or(selected.as_str(), |o| o.label.as_str());
            egui::ComboBox::from_id_salt(id_salt)
                .selected_text(current_label)
                .truncate()
                .show_ui(ui, |ui| {
                    for opt in options {
                        if ui
                            .selectable_value(selected, opt.value.clone(), &opt.label)
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        }
        (cursor_core::ParamKind::Curve { .. }, cursor_core::ParamValue::Curve(curve)) => {
            changed |= curve_field(ui, &schema.label, id_salt, curve, tokens, curve_preview);
            if enabled {
                let demo=if let Some(cfg)=scroll {let mut cfg=cfg.clone();cfg.curve=*curve;curve_animation::Demo::Scroll(cfg)}
                    else {curve_animation::Demo::Response(*curve)};
                curve_animation::show(ui,id_salt,demo,renderer,theme,seed,tokens);
            }
        }
        _ => {}
    });
    changed
}

fn dashed_collapsible_chip_box<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    items: &[(T, &str)],
    selected: Option<T>,
    source_label: &str,
    tokens: Md3Tokens,
) -> Option<T> {
    let mut clicked_item = None;
    let expand_id = egui::Id::new(id_salt).with("expanded");
    let mut expanded = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(expand_id))
        .unwrap_or(false);

    let outer_margin = 10.0_f32;
    let bottom_label_space = 16.0_f32;
    let available_w = (ui.available_width() - outer_margin * 2.0).max(80.0);
    let item_gap = ui.spacing().item_spacing.x;
    let chip_font = egui::FontId::proportional(12.5);
    let btn_pad_x = ui.spacing().button_padding.x * 2.0 + 4.0;

    let measure_chip = |ui: &egui::Ui, label: &str| -> f32 {
        ui.painter()
            .layout_no_wrap(label.to_owned(), chip_font.clone(), tokens.on_surface)
            .size()
            .x
            + btn_pad_x
    };

    // Pass 1: check whether all items fit within 2 rows.
    let mut overflows = false;
    let mut row = 0usize;
    let mut row_x = 0.0_f32;
    for (_, label) in items {
        let chip_w = measure_chip(ui, label);
        let next_x = if row_x == 0.0 {
            chip_w
        } else {
            row_x + item_gap + chip_w
        };
        if row_x > 0.0 && next_x > available_w {
            row += 1;
            row_x = chip_w;
        } else {
            row_x = next_x;
        }
        if row >= 2 {
            overflows = true;
            break;
        }
    }

    // Pass 2: if overflowing and collapsed, pack items into 2 rows leaving exact room on row 2 for the toggle button.
    let visible_count = if overflows && !expanded {
        let toggle_sample = format!("+ 展开 ({})", items.len());
        let toggle_w = measure_chip(ui, &toggle_sample) + 6.0;
        let mut r = 0usize;
        let mut rx = 0.0_f32;
        let mut count = 0usize;
        for (_, label) in items {
            let chip_w = measure_chip(ui, label);
            let next_x = if rx == 0.0 {
                chip_w
            } else {
                rx + item_gap + chip_w
            };
            if rx > 0.0 && next_x > available_w {
                r += 1;
                rx = chip_w;
            } else {
                rx = next_x;
            }
            if r >= 2 {
                break;
            }
            if r == 1 && rx + item_gap + toggle_w > available_w {
                break;
            }
            count += 1;
        }
        count
    } else {
        items.len()
    };

    let response = egui::Frame::NONE
        .inner_margin(egui::Margin {
            left: outer_margin as i8,
            right: outer_margin as i8,
            top: outer_margin as i8,
            bottom: (outer_margin + bottom_label_space) as i8,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for &(value, label) in items.iter().take(visible_count) {
                    if chip_button(ui, selected == Some(value), label, tokens).clicked() {
                        clicked_item = Some(value);
                    }
                }
                if overflows {
                    let toggle_text = if expanded {
                        "− 收起".to_owned()
                    } else {
                        format!("+ 展开 ({})", items.len() - visible_count)
                    };
                    let toggle_resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(toggle_text)
                                .size(12.0)
                                .color(tokens.primary),
                        )
                        .fill(tokens.primary.linear_multiply(0.10))
                        .stroke(egui::Stroke::new(
                            1.0_f32,
                            tokens.primary.linear_multiply(0.45),
                        ))
                        .corner_radius(CornerRadius::same(16)),
                    );
                    if toggle_resp.clicked() {
                        expanded = !expanded;
                        ui.ctx().data_mut(|d| d.insert_temp(expand_id, expanded));
                        ui.ctx().request_repaint();
                    }
                }
            });
        });

    // Draw a continuous rounded-rectangle dashed outline.
    let rect = response.response.rect;
    let r = 10.0_f32.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let mut pts = Vec::with_capacity(32);
    let arc_steps = 6usize;
    let corners = [
        (
            egui::pos2(rect.right() - r, rect.top() + r),
            -std::f32::consts::FRAC_PI_2,
            0.0_f32,
        ),
        (
            egui::pos2(rect.right() - r, rect.bottom() - r),
            0.0_f32,
            std::f32::consts::FRAC_PI_2,
        ),
        (
            egui::pos2(rect.left() + r, rect.bottom() - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            egui::pos2(rect.left() + r, rect.top() + r),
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
    let stroke = egui::Stroke::new(1.0_f32, tokens.outline_variant);
    let painter = ui.painter();
    painter.add(egui::Shape::dashed_line(&pts, stroke, 5.0_f32, 4.0_f32));

    // Draw source pack label tucked into the bottom-right corner of the dashed frame.
    let badge_text = format!("来源：{source_label}");
    let galley = painter.layout_no_wrap(
        badge_text,
        egui::FontId::proportional(10.5),
        tokens.on_surface_variant,
    );
    let badge_pos = egui::pos2(
        rect.right() - outer_margin - galley.size().x,
        rect.bottom() - galley.size().y - 4.0,
    );
    painter.galley(badge_pos, galley, tokens.on_surface_variant);

    clicked_item
}

#[cfg(test)]
#[path = "tests/lib.rs"]
mod pack_ui_tests;
