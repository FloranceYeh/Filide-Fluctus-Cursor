mod md3_theme;
mod seed_color_picker;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use std::time::Instant;

use cursor_core::{
    ButtonAction, Config, CursorKind, MotionCurve, MotionEventKind, MotionPack, MotionRegistry,
    MotionStyle, ScrollSpinner, ThemeVariant,
    TransitionAnimator, TransitionStyle,
};
use cursor_platform_win::cursor_mappings::BUILTIN_FINGERPRINTS;
use cursor_platform_win::fingerprint::capture_hcursor_fingerprint;
use cursor_platform_win::shell_guard::BUILTIN_PROTECTED_SHELL_CLASSES;
use cursor_platform_win::fingerprint_store::{
    custom_fingerprints_path, BuiltinFingerprintOverride, CustomFingerprintEntry,
    FingerprintConfigFile,
};
use cursor_platform_win::tracker::CursorTracker;
use cursor_render::{CursorRenderer, FrameTransform, RenderError, RigVectorRenderer};
use eframe::egui::{self, CornerRadius, Margin, Stroke};
use md3_theme::{
    apply_md3_theme, curve_preview, install_filide_font, md3_card, md3_switch_row, semibold_family,
    Md3Tokens,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Preview,
    Playground,
    Appearance,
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
    preview_scroll: ScrollSpinner,
    preview_switch_player: cursor_core::SlotPlayer,
    preview_scroll_player: cursor_core::SlotPlayer,
    preview_move_player: cursor_core::MovePlayer,
    preview_area: Option<egui::Rect>,
    preview_position: glam::Vec2,
    preview_texture: Option<egui::TextureHandle>,
    show_hotspot: bool,
    preview_scroll_returning: bool,
    preview_last_kind: CursorKind,
    blog_note: String,
    blog_popup_pos: Option<egui::Pos2>,
    blog_popup_size: egui::Vec2,
    blog_sync_started: Option<Instant>,
    static_sync_prompt_visible: bool,
    last_synced_static: Option<(ThemeVariant, [u8; 3], u32)>,
    pending_import: Option<PendingPackImport>,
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
        let mut preview_renderer = RigVectorRenderer::new(320, 320, theme_for_preview)?;
        let init_cursor_paths = config.active_cursor_pack_paths();
        apply_packs_to_renderer_gui(&mut preview_renderer, &init_cursor_paths);
        let init_motion_paths = config.active_motion_pack_paths();
        let (motion_registry, _) = load_motion_registry_paths_for_gui(&init_motion_paths);
        let mut preview_move_player = cursor_core::MovePlayer::default();
        preview_move_player.configure(&config, &motion_registry);
        preview_renderer.set_base_scale(4.16 * config.cursor_size_scale);
        preview_renderer.set_seed_color(config.cursor_seed_color);
        let initial_synced_static = if config.shell_cursor_fallback {
            Some((
                config.theme,
                config.cursor_seed_color,
                (config.cursor_size_scale * 100.0).round() as u32,
            ))
        } else {
            None
        };
        Ok(Self {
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
            preview_scroll: ScrollSpinner::default(),
            preview_switch_player: cursor_core::SlotPlayer::default(),
            preview_scroll_player: cursor_core::SlotPlayer::default(),
            preview_move_player,
            preview_area: None,
            preview_position: glam::Vec2::ZERO,
            preview_texture: None,
            show_hotspot: false,
            preview_scroll_returning: false,
            preview_last_kind: CursorKind::Normal,
            blog_note: String::new(),
            blog_popup_pos: None,
            blog_popup_size: egui::vec2(228.0, 132.0),
            static_sync_prompt_visible: false,
            last_synced_static: initial_synced_static,
            blog_sync_started: None,
            pending_import: None,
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
                    p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| {
                            ext.eq_ignore_ascii_case("ffcpack")
                                || ext.eq_ignore_ascii_case("ffmpack")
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
                        (egui::pos2(inset.right() - r, inset.top() + r), -std::f32::consts::FRAC_PI_2, 0.0_f32),
                        (egui::pos2(inset.right() - r, inset.bottom() - r), 0.0_f32, std::f32::consts::FRAC_PI_2),
                        (egui::pos2(inset.left() + r, inset.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
                        (egui::pos2(inset.left() + r, inset.top() + r), std::f32::consts::PI, std::f32::consts::PI * 1.5),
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
                        egui::pos2(center.x - title.size().x * 0.5, center.y - title.size().y - 4.0),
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

    fn current_static_key(&self) -> (ThemeVariant, [u8; 3], u32) {
        (
            self.config.theme,
            self.config.cursor_seed_color,
            (self.config.cursor_size_scale * 100.0).round() as u32,
        )
    }

    fn save(&mut self) {
        self.preview_move_player.configure(&self.config, &self.motion_registry);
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
                (NavPage::Playground, "关于与测试"),
                (NavPage::Appearance, "主题与拓展"),
                (NavPage::Motion, "移动动画"),
                (NavPage::Buttons, "事件动画"),
                (NavPage::Fingerprints, "指纹映射"),
                (NavPage::Performance, "辅助与性能"),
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
                ui.add_space(6.0);
                let reset_btn = egui::Button::new(
                    egui::RichText::new("恢复默认设置")
                        .size(12.5)
                        .color(tokens.on_surface),
                )
                .fill(tokens.surface_container_high)
                .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                .corner_radius(CornerRadius::same(18))
                .min_size(egui::vec2(148.0, 34.0));
                if ui.add(reset_btn).clicked() {
                    let preserved_pack = self.config.pack_path.clone();
                    self.config = Config {
                        pack_path: preserved_pack,
                        ..Config::default()
                    };
                    self.dirty = true;
                    self.status_text = "已恢复默认设置".to_owned();
                }
            });
        });
    }

    fn render_preview(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "光标预览与切换动画", tokens);

        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame).as_secs_f32();
        let dt = elapsed.min(0.05);
        self.last_frame = now;
        let time_sec = now.duration_since(self.start_time).as_secs_f64();

        self.preview_renderer.set_theme(self.config.theme);
        self.preview_renderer
            .set_seed_color(self.config.cursor_seed_color);
        self.preview_renderer
            .set_base_scale(4.16 * self.config.cursor_size_scale);
        let tr = self
            .preview_transition
            .update(self.preview_kind, dt, &self.config.transition);
        let force_upright = self.preview_renderer.cursor_is_radial(tr.kind)
            || (tr.kind.is_resize() && self.config.resize_auto_upright)
            || (tr.kind == CursorKind::Text && self.config.text_auto_upright);
        let kind_changed = self.preview_kind != self.preview_last_kind;
        if kind_changed {
            self.preview_last_kind = self.preview_kind;
            if self.config.scroll.auto_return {
                self.preview_scroll_returning = true;
            }
        }
        let sc_motion = self
            .config
            .effective_motion_id("scroll")
            .and_then(|id| self.motion_registry.get(id));
        let sc_uses_spinner = self.config.scroll.enabled
            && sc_motion.is_some_and(|m| m.operator.as_deref() == Some("scroll_spinner"));
        let sc_uses_decl = self.config.scroll.enabled
            && sc_motion.is_some_and(|m| m.operator.is_none() && !m.channels.is_empty());

        let scroll_angle = if sc_uses_spinner {
            self.preview_scroll_player.cancel();
            let a = self.preview_scroll.step_with_return(
                dt,
                &self.config.scroll,
                self.preview_scroll_returning || force_upright,
            );
            if self.preview_scroll.is_settled() {
                self.preview_scroll_returning = false;
            }
            a
        } else {
            self.preview_scroll_returning = false;
            self.preview_scroll.reset();
            0.0
        };
        let sc_decl_state = if sc_uses_decl {
            self.preview_scroll_player.step(dt)
        } else {
            None
        };

        let sw_motion = self
            .config
            .effective_motion_id("switch")
            .and_then(|id| self.motion_registry.get(id));
        let sw_decl = self.config.transition.enabled
            && sw_motion.is_some_and(|m| m.operator.is_none() && !m.channels.is_empty());
        if sw_decl && kind_changed {
            self.preview_switch_player
                .trigger(self.config.transition.duration_ms, 1.0);
        }
        let sw_decl_state = if sw_decl {
            self.preview_switch_player.step(dt)
        } else {
            self.preview_switch_player.cancel();
            None
        };

        let mut motion_sample = cursor_core::MotionSample::default();
        if self.preview_move_player.is_bound() {
            let delta = ui.input(|input| {
                let over_preview = input.pointer.hover_pos().is_some_and(|pos| {
                    self.preview_area.is_some_and(|rect| rect.contains(pos))
                });
                if over_preview && elapsed < 0.2 {
                    input.pointer.delta() * input.pixels_per_point()
                } else {
                    egui::Vec2::ZERO
                }
            });
            let movement = glam::Vec2::new(delta.x, delta.y);
            self.preview_position += movement;
            let snap = cursor_core::CursorSnapshot {
                position: self.preview_position,
                velocity: movement / elapsed.max(0.001),
                timestamp_sec: time_sec,
                ..Default::default()
            };
            motion_sample = self.preview_move_player.step(&snap, elapsed);
        }
        let (out_switch_scale, out_morph_from, out_opacity, out_switch_progress) = if sw_decl {
            if let Some((u, _)) = sw_decl_state {
                if let Some(m) = sw_motion {
                    let params = self.config.effective_motion_params(m);
                    motion_sample = motion_sample.combine(&m.sample(u, &params));
                }
                (FrameTransform::default().switch_scale, None, 1.0, u)
            } else {
                (FrameTransform::default().switch_scale, None, 1.0, 1.0)
            }
        } else {
            (
                tr.scale_xy,
                tr.morph_from,
                tr.opacity,
                self.preview_transition.progress(&self.config.transition),
            )
        };
        if let Some((u, sign)) = sc_decl_state {
            if let Some(m) = sc_motion {
                let params = self.config.effective_motion_params(m);
                let mut s = m.sample(u, &params);
                s.rotate_deg *= sign;
                s.bend_tail *= sign;
                motion_sample = motion_sample.combine(&s);
            }
        }

        let transform = FrameTransform {
            trail: self.preview_move_player.trail(),
            scale: 1.0,
            angle_rad: scroll_angle,
            scroll_angle,
            switch_scale: out_switch_scale,
            morph_from: out_morph_from,
            morph_t: tr.morph_t,
            morph_by_center: self.config.transition.morph_by_center,
            switch_progress: out_switch_progress,
            opacity: out_opacity,
            motion_sample,
            time_sec,
            ..Default::default()
        };
        let _ = self.preview_renderer.render_frame(tr.kind, &transform);
        let (w, h) = self.preview_renderer.frame_size();
        let color_image = egui::ColorImage::from_rgba_premultiplied(
            [w as usize, h as usize],
            self.preview_renderer.frame_pixels(),
        );
        let tex = match &mut self.preview_texture {
            Some(handle) => {
                handle.set(color_image, egui::TextureOptions::LINEAR);
                handle.clone()
            }
            None => {
                let handle = ui.ctx().load_texture(
                    "cursor_preview",
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.preview_texture = Some(handle.clone());
                handle
            }
        };

        if tr.active
            || self.preview_move_player.is_active()
            || !self.preview_scroll.is_settled()
            || self.preview_switch_player.is_active()
            || self.preview_scroll_player.is_active()
            || matches!(tr.kind, CursorKind::Wait | CursorKind::Progress)
        {
            ui.ctx().request_repaint();
        }

        md3_card(ui, tokens, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(tokens.surface_container)
                    .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let resp = ui.add(
                            egui::Image::new((tex.id(), egui::vec2(160.0, 160.0)))
                                .sense(egui::Sense::hover()),
                        );
                        self.preview_area = Some(resp.rect);
                        if self.show_hotspot {
                            paint_hotspot_marker(ui.painter(), resp.rect.center());
                        }
                        if resp.hovered() {
                            let dy = ui.input(|i| i.raw_scroll_delta.y);
                            if dy.abs() > 0.1 {
                                let delta = (dy / 40.0 * 120.0).round() as i32;
                                if !self.preview_renderer.cursor_is_radial(self.preview_kind) {
                                    self.preview_scroll_returning = false;
                                    let sc_decl = self
                                        .config
                                        .effective_motion_id("scroll")
                                        .and_then(|id| self.motion_registry.get(id))
                                        .is_some_and(|m| m.operator.is_none() && !m.channels.is_empty());
                                    if sc_decl {
                                        let sign = if delta < 0 { -1.0 } else { 1.0 };
                                        self.preview_scroll_player.trigger(360, sign);
                                    } else {
                                        self.preview_scroll.impulse(delta, &self.config.scroll);
                                    }
                                }
                                ui.ctx().request_repaint();
                            }
                        }
                    });

                ui.add_space(10.0);
                ui.vertical(|ui| {
                    field_label(ui, "点击切换测试形态", tokens);
                    ui.label(
                        egui::RichText::new(if self.preview_move_player.is_bound() {
                            "在预览框内移动或滚动鼠标可测试动效"
                        } else {
                            "点击切换光标，在预览框内滚动鼠标可测试滚轮动效"
                        })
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
                    if let Some(builtin_style) = transition_style_for_motion_id(&chosen.id) {
                        self.config.transition.style = builtin_style;
                    }
                    self.dirty = true;
                }
            }

            ui.add_space(8.0);
            field_label(ui, "切换响应曲线", tokens);
            ui.horizontal(|ui| {
                self.dirty |= curve_selector(
                    ui,
                    "transition_curve",
                    &mut self.config.transition.curve,
                    tokens,
                );
                curve_preview(ui, self.config.transition.curve, tokens);
            });

            ui.add_space(6.0);
            slider_label(ui, "过渡时长 (ms)", tokens);
            if ui
                .add(
                    egui::Slider::new(&mut self.config.transition.duration_ms, 60..=450)
                        .suffix(" ms"),
                )
                .changed()
            {
                self.dirty = true;
            }
            ui.add_space(6.0);
            if md3_switch_row(
                ui,
                "按光标中心变形再归位热点",
                "光标切换动画先围绕视觉中心完成形变/缩放，再平滑滑动归位到目标热点位置",
                &mut self.config.transition.morph_by_center,
                tokens,
            ) {
                self.dirty = true;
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
                            .on_hover_text(format!("{seed_tag}\n点击启用/停用（靠后覆盖靠前）\n{entry_path_str}"))
                            .clicked()
                        {
                            let mut list = self.config.active_cursor_pack_paths();
                            if let Some(pos) = list.iter().position(|p| p == &entry_path_str) {
                                list.remove(pos);
                            } else {
                                list.push(entry_path_str.clone());
                            }
                            self.config.enabled_cursor_packs = list;
                            self.config.pack_path = self.config.enabled_cursor_packs.last().cloned();
                            let active = self.config.active_cursor_pack_paths();
                            self.status_text = apply_packs_to_renderer_gui(
                                &mut self.preview_renderer,
                                &active,
                            );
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
                        .or_else(|| Path::new(p).file_stem().and_then(|s| s.to_str()).map(|s| (s, "1.0.0")))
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
            section_caption(ui, "移动惯性", tokens);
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
                    self.dirty |= render_motion_params(ui, "move", motion, &mut self.config, tokens);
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
            section_caption(ui, "回正与响应参数", tokens);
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

            if self.config.bound_motion_id("move")
                .and_then(|id| self.motion_registry.get(id))
                .is_some_and(|m| m.operator.is_none() && !m.channels.is_empty())
            {
                return;
            }
            ui.add_space(10.0);
            field_label(ui, "移动响应曲线", tokens);
            ui.horizontal(|ui| {
                self.dirty |=
                    curve_selector(ui, "motion_curve", &mut self.config.inertia.curve, tokens);
                curve_preview(ui, self.config.inertia.curve, tokens);
            });

            ui.add_space(10.0);
            slider_label(ui, "甩动强度 (0× ~ 5×)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.inertia.strength, 0.0..=5.0).suffix("×"))
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "响应速度", tokens);
            if ui
                .add(egui::Slider::new(
                    &mut self.config.inertia.response_speed,
                    8.0..=30.0,
                ))
                .changed()
            {
                self.dirty = true;
            }
            slider_label(ui, "最大拖拽位移", tokens);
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
            let sub_items: &[(ButtonEventSubTab, &str)] = if self.button_tab == ButtonAnimTab::Middle
            {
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
                        section_caption(ui, "全局单击参数", tokens);
                        slider_label(ui, "全局回弹势能（降低阻尼，作用于左/右/中键）", tokens);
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
                        section_caption(ui, "全局双击触发参数", tokens);
                        if md3_switch_row(
                            ui,
                            "跟随系统双击时间",
                            "使用系统双击间隔（不可用时回退至下方自定义值）",
                            &mut self.config.gestures.double_click_follow_system,
                            tokens,
                        ) {
                            self.dirty = true;
                        }
                        ui.add_enabled_ui(
                            !self.config.gestures.double_click_follow_system,
                            |ui| {
                                slider_label(ui, "自定义双击窗口", tokens);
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
                            },
                        );
                        ui.add_space(4.0);
                        slider_label(ui, "双击位置容差", tokens);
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
                        section_caption(ui, "全局长按触发参数", tokens);
                        slider_label(ui, "长按触发阈值", tokens);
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
                        slider_label(ui, "拖拽取消容差", tokens);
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
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(card_title)
                            .size(14.0)
                            .family(semibold_family())
                            .color(tokens.on_surface),
                    );
                    ui.label(
                        egui::RichText::new(card_subtitle)
                            .size(11.5)
                            .color(tokens.on_surface_variant),
                    );
                });
                ui.add_space(4.0);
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
                        app.config
                            .motion_bindings
                            .insert(slot.to_owned(), new_id);
                        app.dirty = true;
                    }
                }

                if let Some(sel_id) = selected_motion_id.as_deref() {
                    if let Some(motion) = groups
                        .iter()
                        .flat_map(|(_, ms)| ms.iter())
                        .find(|m| m.id == sel_id)
                    {
                        app.dirty |= render_motion_params(ui, slot, motion, &mut app.config, tokens);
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
                    section_caption(ui, "滚轮动画", tokens);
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
                    section_caption(ui, "寻针动画", tokens);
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
                                self.fp_config
                                    .custom
                                    .push(CustomFingerprintEntry::from_captured_pending(
                                        format!("待处理 #{idx}"),
                                        fp,
                                    ));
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
                        md3_card(ui, tokens, |ui| {
                            ui.horizontal(|ui| {
                                paint_fingerprint_preview(ui, &entry.silhouette, &entry.luma_mask, 40.0, tokens);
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
            slider_label(ui, "刷新率上限 (FPS)", tokens);
            if ui
                .add(egui::Slider::new(&mut self.config.max_fps, 30..=240).suffix(" Hz"))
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
                let input_w = (ui.available_width() - btn_w - ui.spacing().item_spacing.x).max(160.0);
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
                if (add_btn.clicked() || pressed_enter)
                    && !self.shell_class_input.trim().is_empty()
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
                        if ui
                            .small_button(format!("{cls}  ×"))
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
        let tokens = apply_md3_theme(ctx, self.config.theme, self.config.cursor_seed_color);
        self.poll_pending_import(ctx);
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
                                    "已修改种子色或光标大小，点击立即同步到静态回退光标。",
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

fn paint_hotspot_marker(painter: &egui::Painter, c: egui::Pos2) {
    let accent = egui::Color32::from_rgb(239, 68, 68);
    let halo = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 220);
    let s = 1.6_f32;
    painter.line_segment(
        [egui::pos2(c.x - 9.0, c.y), egui::pos2(c.x + 9.0, c.y)],
        Stroke::new(s + 1.4, halo),
    );
    painter.line_segment(
        [egui::pos2(c.x, c.y - 9.0), egui::pos2(c.x, c.y + 9.0)],
        Stroke::new(s + 1.4, halo),
    );
    painter.line_segment(
        [egui::pos2(c.x - 9.0, c.y), egui::pos2(c.x + 9.0, c.y)],
        Stroke::new(s, accent),
    );
    painter.line_segment(
        [egui::pos2(c.x, c.y - 9.0), egui::pos2(c.x, c.y + 9.0)],
        Stroke::new(s, accent),
    );
    painter.circle_filled(c, 2.8, halo);
    painter.circle_filled(c, 1.8, accent);
}

impl SettingsApp {
    /// Two-column simulated FloranceYeh blog page using real OS/overlay cursor icons,
    /// plus a draggable & 8-direction-resizable version popup in the bottom-left corner.
    fn render_playground(&mut self, ui: &mut egui::Ui, tokens: Md3Tokens) {
        page_heading(ui, "关于与测试", tokens);

        let avail_w = ui.available_width().max(360.0);
        let gap = 12.0_f32;
        let left_w = ((avail_w - gap) * 0.63).max(220.0);
        let right_w = (avail_w - gap - left_w).max(160.0);

        ui.horizontal_top(|ui| {
            // Left column: Blog article + tags + fake Discussions comment box.
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("Sonnet 18")
                                .size(15.0)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(6.0);

                        // Tag strip testing PointingHand, NotAllowed, Help, and Progress cursors.
                        ui.horizontal_wrapped(|ui| {
                            let _ = ui
                                .add(
                                    egui::Button::new(egui::RichText::new("Rust · 渲染").size(11.0))
                                        .fill(tokens.primary_container),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let _ = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("已禁用标签")
                                            .size(11.0)
                                            .color(tokens.on_surface_variant),
                                    )
                                    .fill(tokens.surface_container),
                                )
                                .on_hover_cursor(egui::CursorIcon::NotAllowed)
                                .on_hover_text("用于测试禁止状态（NotAllowed）光标");
                            let _ = ui
                                .add(
                                    egui::Button::new(egui::RichText::new("更多信息 ?").size(11.0))
                                        .fill(tokens.surface_container_high),
                                )
                                .on_hover_cursor(egui::CursorIcon::Help)
                                .on_hover_text("用于测试帮助（Help）光标；本页直接使用真实系统/叠加层光标。");
                            let _ = ui
                                .add(
                                    egui::Button::new(egui::RichText::new("同步中…").size(11.0))
                                        .fill(tokens.surface_container_high),
                                )
                                .on_hover_cursor(egui::CursorIcon::Progress)
                                .on_hover_text("用于测试后台工作（Progress）光标");
                        });

                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Shall I compare thee to a summer’s day?\nThou art more lovely and more temperate:\nRough winds do shake the darling buds of May,\nAnd summer’s lease hath all too short a date:\nSometime too hot the eye of heaven shines,\nAnd often is his gold complexion dimm’d;\nAnd every fair from fair sometime declines,\nBy chance or nature’s changing course untrimm’d;\nBut thy eternal summer shall not fade,\nNor lose possession of that fair thou ow’st;\nNor shall death brag thou wander’st in his shade,\nWhen in eternal lines to time thou grow’st:\nSo long as men can breathe or eyes can see,\nSo long lives this, and this gives life to thee.",
                                )
                                .size(12.2)
                                .color(tokens.on_surface),
                            )
                            .wrap()
                            .selectable(true),
                        )
                        .on_hover_cursor(egui::CursorIcon::Text);

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("评论 / 问题反馈")
                                .size(11.5)
                                .color(tokens.on_surface_variant),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.blog_note)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .margin(Margin {
                                    left: 10,
                                    right: 10,
                                    top: 10,
                                    bottom: 10,
                                })
                                .hint_text("写下问题或建议，点击下方按钮前往 GitHub 提交 Issue…"),
                        );
                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("提交 Issue ↗")
                                            .size(12.0)
                                            .color(tokens.on_primary),
                                    )
                                    .fill(tokens.primary),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("在浏览器打开 GitHub Issues 页面")
                                .clicked()
                            {
                                let base = "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues";
                                ui.ctx().open_url(egui::OpenUrl::new_tab(base));
                            }
                        });
                    });
                },
            );

            ui.add_space(gap);

            // Right column: Author card + GitHub / Font / Cursor / Fluctus repositories.
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    md3_card(ui, tokens, |ui| {
                        ui.label(
                            egui::RichText::new("FloranceYeh")
                                .size(14.5)
                                .family(semibold_family())
                                .color(tokens.on_surface),
                        );
                        ui.add_space(8.0);

                        for (label, url, hint) in [
                            ("GitHub 主页 ↗", "https://github.com/FloranceYeh", "打开 FloranceYeh 主页"),
                            ("Filide-Font 字体 ↗", "https://github.com/FloranceYeh/Filide-Font", "开源圆体字体仓库"),
                            ("Filide-Cursor 光标 ↗", "https://github.com/FloranceYeh/Filide-Cursor", "静态矢量光标包仓库"),
                            (
                                "Filide-Fluctus-Cursor ↗",
                                "https://github.com/FloranceYeh/Filide-Fluctus-Cursor",
                                "打开 Filide-Fluctus-Cursor 仓库",
                            ),
                        ] {
                            let btn = egui::Button::new(
                                egui::RichText::new(label)
                                    .size(12.0)
                                    .color(tokens.on_surface),
                            )
                            .fill(tokens.surface_container)
                            .stroke(Stroke::new(1.0_f32, tokens.outline_variant))
                            .min_size(egui::vec2(ui.available_width(), 30.0));
                            if ui
                                .add(btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(hint)
                                .clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                            ui.add_space(4.0);
                        }

                        ui.add_space(4.0);
                        let star_btn = egui::Button::new(
                            egui::RichText::new("★ 给仓库点个 Star")
                                .size(12.0)
                                .family(semibold_family())
                                .color(tokens.on_primary),
                        )
                        .fill(tokens.primary)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(16))
                        .min_size(egui::vec2(ui.available_width(), 32.0));
                        if ui
                            .add(star_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("喜欢这个项目的话，欢迎在 GitHub 点个 Star 支持")
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(
                                "https://github.com/FloranceYeh/Filide-Fluctus-Cursor",
                            ));
                        }
                    });
                },
            );
        });

        // Bottom-right draggable & 4-corner/4-edge resizable floating Version Info card.
        let max_rect = ui.ctx().screen_rect();
        let min_sz = egui::vec2(236.0, 128.0);
        let max_sz = egui::vec2(380.0, 220.0);
        self.blog_popup_size = self.blog_popup_size.clamp(min_sz, max_sz);
        let bounds_min = egui::pos2(max_rect.left() + 184.0, max_rect.top() + 50.0);
        let bounds_max = egui::pos2(
            (max_rect.right() - self.blog_popup_size.x - 14.0).max(bounds_min.x),
            (max_rect.bottom() - self.blog_popup_size.y - 14.0).max(bounds_min.y),
        );
        let mut popup_pos = self.blog_popup_pos.unwrap_or_else(|| {
            egui::pos2(
                max_rect.right() - self.blog_popup_size.x - 22.0,
                max_rect.bottom() - self.blog_popup_size.y - 20.0,
            )
        });
        popup_pos = popup_pos.clamp(bounds_min, bounds_max);
        self.blog_popup_pos = Some(popup_pos);
        let popup_rect = egui::Rect::from_min_size(popup_pos, self.blog_popup_size);

        egui::Area::new(egui::Id::new("blog_version_popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(popup_rect.min)
            .show(ui.ctx(), |ui| {
                let (r, _) = ui.allocate_exact_size(self.blog_popup_size, egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(r, CornerRadius::same(14), tokens.surface_container_low);
                painter.rect_stroke(
                    r,
                    CornerRadius::same(14),
                    Stroke::new(1.0_f32, tokens.outline_variant),
                    egui::StrokeKind::Inside,
                );

                // Titlebar drag strip (`Move` cursor).
                let title_r = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), 28.0));
                painter.line_segment(
                    [
                        egui::pos2(title_r.left() + 10.0, title_r.bottom()),
                        egui::pos2(title_r.right() - 10.0, title_r.bottom()),
                    ],
                    Stroke::new(1.0_f32, tokens.outline_variant),
                );
                let title_clip = title_r.shrink2(egui::vec2(10.0, 2.0));
                painter.with_clip_rect(title_clip).text(
                    egui::pos2(title_r.left() + 12.0, title_r.center().y),
                    egui::Align2::LEFT_CENTER,
                    "版本信息（可拖拽 / 缩放）",
                    egui::FontId::proportional(11.5),
                    tokens.on_surface,
                );
                let drag_resp = ui
                    .interact(
                        title_r.shrink2(egui::vec2(10.0, 4.0)),
                        egui::Id::new("popup_drag"),
                        egui::Sense::drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Move);
                if drag_resp.dragged() {
                    if let Some(p) = &mut self.blog_popup_pos {
                        *p += drag_resp.drag_delta();
                    }
                }

                // Body content with version details + crosshair spot.
                let body_r = egui::Rect::from_min_max(
                    egui::pos2(r.left() + 12.0, title_r.bottom() + 8.0),
                    egui::pos2(r.right() - 12.0, r.bottom() - 10.0),
                );
                let body_text_r = egui::Rect::from_min_max(
                    body_r.left_top(),
                    egui::pos2(
                        body_r.right(),
                        (body_r.bottom() - 28.0).max(body_r.top() + 16.0),
                    ),
                );
                let body_galley = painter.layout(
                    format!(
                        "Filide Fluctus Cursor v{}\n主题: {:?} · 切换: {:?}",
                        env!("CARGO_PKG_VERSION"),
                        self.config.theme,
                        self.config.transition.style
                    ),
                    egui::FontId::proportional(11.0),
                    tokens.on_surface_variant,
                    body_text_r.width().max(40.0),
                );
                painter.with_clip_rect(body_text_r).galley(
                    body_text_r.left_top(),
                    body_galley,
                    tokens.on_surface_variant,
                );

                // Demo button for testing Wait -> Progress cursor states without implying a real update check.
                let (sync_label, sync_cursor, spinning) = match self.blog_sync_started {
                    None => ("演示加载态", egui::CursorIcon::PointingHand, false),
                    Some(started) => {
                        let elapsed = started.elapsed().as_secs_f32();
                        if elapsed < 1.2 {
                            ui.ctx().request_repaint();
                            ("等待态 (Wait)…", egui::CursorIcon::Wait, true)
                        } else if elapsed < 3.2 {
                            ui.ctx().request_repaint();
                            ("后台态 (Progress)…", egui::CursorIcon::Progress, true)
                        } else {
                            ("演示完成（再试）", egui::CursorIcon::PointingHand, false)
                        }
                    }
                };
                let sync_rect = egui::Rect::from_min_size(
                    egui::pos2(body_r.left(), body_r.bottom() - 24.0),
                    egui::vec2((body_r.width() - 34.0).max(96.0), 24.0),
                );
                let sync_resp = ui
                    .interact(
                        sync_rect,
                        egui::Id::new("popup_sync_btn"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(sync_cursor)
                    .on_hover_text("点击演示：先进入等待光标，再切为后台转圈，最后提示未搜到");
                painter.rect_filled(
                    sync_rect,
                    CornerRadius::same(12),
                    if spinning {
                        tokens.primary_container
                    } else {
                        tokens.surface_container_high
                    },
                );
                painter.text(
                    sync_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    sync_label,
                    egui::FontId::proportional(11.0),
                    tokens.on_surface,
                );
                if sync_resp.clicked() && !spinning {
                    self.blog_sync_started = Some(Instant::now());
                    ui.ctx().request_repaint();
                }
                let cross_resp = ui
                    .interact(
                        egui::Rect::from_min_size(
                            egui::pos2(body_r.right() - 28.0, body_r.bottom() - 22.0),
                            egui::vec2(26.0, 20.0),
                        ),
                        egui::Id::new("popup_cross"),
                        egui::Sense::hover(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Crosshair)
                    .on_hover_text("精准十字光标测试点");
                let cc = cross_resp.rect.center();
                painter.line_segment(
                    [egui::pos2(cc.x - 6.0, cc.y), egui::pos2(cc.x + 6.0, cc.y)],
                    Stroke::new(1.2_f32, tokens.primary),
                );
                painter.line_segment(
                    [egui::pos2(cc.x, cc.y - 6.0), egui::pos2(cc.x, cc.y + 6.0)],
                    Stroke::new(1.2_f32, tokens.primary),
                );

                // 4 corners + 4 edges resize hit zones (opposite edge stays pinned).
                let e = 10.0_f32;
                let handles = [
                    (
                        "nw",
                        egui::Rect::from_min_size(r.min, egui::vec2(e, e)),
                        egui::CursorIcon::ResizeNwSe,
                        -1.0,
                        -1.0,
                    ),
                    (
                        "ne",
                        egui::Rect::from_min_size(
                            egui::pos2(r.right() - e, r.top()),
                            egui::vec2(e, e),
                        ),
                        egui::CursorIcon::ResizeNeSw,
                        1.0,
                        -1.0,
                    ),
                    (
                        "sw",
                        egui::Rect::from_min_size(
                            egui::pos2(r.left(), r.bottom() - e),
                            egui::vec2(e, e),
                        ),
                        egui::CursorIcon::ResizeNeSw,
                        -1.0,
                        1.0,
                    ),
                    (
                        "se",
                        egui::Rect::from_min_size(
                            egui::pos2(r.right() - e, r.bottom() - e),
                            egui::vec2(e, e),
                        ),
                        egui::CursorIcon::ResizeNwSe,
                        1.0,
                        1.0,
                    ),
                    (
                        "n",
                        egui::Rect::from_min_max(
                            egui::pos2(r.left() + e, r.top()),
                            egui::pos2(r.right() - e, r.top() + e * 0.7),
                        ),
                        egui::CursorIcon::ResizeVertical,
                        0.0,
                        -1.0,
                    ),
                    (
                        "s",
                        egui::Rect::from_min_max(
                            egui::pos2(r.left() + e, r.bottom() - e),
                            egui::pos2(r.right() - e, r.bottom()),
                        ),
                        egui::CursorIcon::ResizeVertical,
                        0.0,
                        1.0,
                    ),
                    (
                        "w",
                        egui::Rect::from_min_max(
                            egui::pos2(r.left(), r.top() + e),
                            egui::pos2(r.left() + e, r.bottom() - e),
                        ),
                        egui::CursorIcon::ResizeHorizontal,
                        -1.0,
                        0.0,
                    ),
                    (
                        "e",
                        egui::Rect::from_min_max(
                            egui::pos2(r.right() - e, r.top() + e),
                            egui::pos2(r.right(), r.bottom() - e),
                        ),
                        egui::CursorIcon::ResizeHorizontal,
                        1.0,
                        0.0,
                    ),
                ];
                for (id, hr, icon, dx_sign, dy_sign) in handles {
                    let resp = ui
                        .interact(hr, egui::Id::new(("popup_rs", id)), egui::Sense::drag())
                        .on_hover_cursor(icon);
                    if resp.dragged() {
                        let d = resp.drag_delta();
                        let dw = d.x * dx_sign;
                        let dh = d.y * dy_sign;
                        let next =
                            (self.blog_popup_size + egui::vec2(dw, dh)).clamp(min_sz, max_sz);
                        let actual = next - self.blog_popup_size;
                        if let Some(p) = &mut self.blog_popup_pos {
                            if dx_sign < 0.0 {
                                p.x -= actual.x;
                            }
                            if dy_sign < 0.0 {
                                p.y -= actual.y;
                            }
                        }
                        self.blog_popup_size = next;
                    }
                }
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
                painter.rect_filled(px, CornerRadius::ZERO, color);
            }
        }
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

fn curve_selector(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut MotionCurve,
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(curve_label(*current)).color(tokens.on_surface))
        .width(176.0)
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
    tokens: Md3Tokens,
) -> bool {
    let mut changed = false;
    md3_card(ui, tokens, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .size(14.0)
                    .family(semibold_family())
                    .color(tokens.on_surface),
            );
            ui.label(
                egui::RichText::new(subtitle)
                    .size(11.5)
                    .color(tokens.on_surface_variant),
            );
        });
        ui.add_space(4.0);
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
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("曲线")
                    .size(12.5)
                    .color(tokens.on_surface_variant),
            );
            changed |= curve_selector(ui, id_salt, curve, tokens);
            curve_preview(ui, *curve, tokens);
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("强度")
                    .size(12.5)
                    .color(tokens.on_surface_variant),
            );
            if ui
                .add(egui::Slider::new(strength, 0.0..=2.0).suffix("×"))
                .changed()
            {
                changed = true;
            }
        });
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

fn import_motion_pack_file(source: &Path, packs_dir: &Path) -> Result<(PathBuf, MotionPack), String> {
    let pack = MotionPack::from_file(source)?;
    fs::create_dir_all(packs_dir)
        .map_err(|e| format!("无法创建动效包目录 '{}': {e}", packs_dir.display()))?;
    let file_name = source
        .file_name()
        .ok_or_else(|| "无效的动效包文件名".to_owned())?;
    let dest = packs_dir.join(file_name);
    if source != dest {
        fs::copy(source, &dest)
            .map_err(|e| format!("复制动效包失败 '{}': {e}", dest.display()))?;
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

fn transition_style_for_motion_id(id: &str) -> Option<TransitionStyle> {
    match id {
        "path-morph" => Some(TransitionStyle::PathMorph),
        "axial-squash" => Some(TransitionStyle::AxialSquash),
        "perp-squash" => Some(TransitionStyle::PerpSquash),
        "scale-pop" => Some(TransitionStyle::ScalePop),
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
    tokens: Md3Tokens,
) -> bool {
    let mut resolved = config.effective_motion_params(motion);
    let mut changed = false;
    for param in &motion.params {
        ui.add_space(6.0);
        let enabled = param.is_enabled(&resolved);
        let entry = resolved.entry(param.key.clone()).or_insert_with(|| param.default_value());
        changed |= render_param_schema_row(
            ui, &format!("{slot}_{}", param.key), param, entry, enabled, tokens,
        );
    }
    if changed {
        config.motion_param_overrides.insert(motion.id.clone(), resolved);
    }
    changed
}

fn render_param_schema_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    schema: &cursor_core::ParamSchema,
    value: &mut cursor_core::ParamValue,
    enabled: bool,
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
            slider_label(ui, &schema.label, tokens);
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
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&schema.label)
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                );
                let current_label = options
                    .iter()
                    .find(|o| o.value == *selected)
                    .map_or(selected.as_str(), |o| o.label.as_str());
                egui::ComboBox::from_id_salt(id_salt)
                    .selected_text(current_label)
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
            });
        }
        (cursor_core::ParamKind::Curve { .. }, cursor_core::ParamValue::Curve(curve)) => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&schema.label)
                        .size(12.5)
                        .color(tokens.on_surface_variant),
                );
                changed |= curve_selector(ui, id_salt, curve, tokens);
                curve_preview(ui, *curve, tokens);
            });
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
        (egui::pos2(rect.right() - r, rect.top() + r), -std::f32::consts::FRAC_PI_2, 0.0_f32),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0_f32, std::f32::consts::FRAC_PI_2),
        (egui::pos2(rect.left() + r, rect.bottom() - r), std::f32::consts::FRAC_PI_2, std::f32::consts::PI),
        (egui::pos2(rect.left() + r, rect.top() + r), std::f32::consts::PI, std::f32::consts::PI * 1.5),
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
