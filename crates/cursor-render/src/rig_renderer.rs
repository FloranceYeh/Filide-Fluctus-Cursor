use crate::signal_text::SignalTextCache;
use cursor_core::presentation::CometBounds;
use cursor_core::{
    resolve_attachment_mount, resolve_attachments_for_cursor, window_progress_with_outside,
    AttachmentLayer, AttachmentPack, ColorRef, Config, CursorKind, CursorPack, CursorPose,
    CursorRig, EmitterChannel, EmitterShape, MotionPivot, MotionStyle, OverlayBlendMode,
    OverlayCap, OverlayChannel, OverlayLayer, OverlayShape, OverlaySpace, PackBitmap, PackCmd,
    PackCursor, PackPalette, PackShape, ResolvedAttachment, SignalInterest, ThemeVariant,
    VisualInertia,
};
use glam::Vec2;
use std::collections::HashMap;
use tiny_skia::{
    Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint,
    Stroke, StrokeDash, Transform,
};

const MAX_BITMAP_EDGE: u32 = 512;
const MAX_BITMAP_ENCODED_BYTES: usize = 512 * 1024;

use crate::color_palette::resolve_pack_color;

const DEFAULT_PACK_JSON: &str = include_str!("../../../assets/packs/filide-cursor.ffcpack");
use crate::{CursorRenderer, FrameTransform, RenderError};

mod comet;
use comet::{DotKey, DotStamp};

#[path = "morph.rs"]
mod morph;
use morph::MorphPair;
#[cfg(test)]
use morph::{flatten_shape_cmds, polyline_length};

/// Per-layer coverage summary across the 30 known cursor roles (`CursorKind::ALL_KNOWN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackLayerCoverage {
    pub name: String,
    pub version: String,
    pub is_builtin: bool,
    /// Original index inside `extra_packs` (`None` for the built-in base pack).
    /// Higher index corresponds to higher priority (topmost).
    pub extra_index: Option<usize>,
    pub defines: [bool; 30],
    pub wins: [bool; 30],
    pub win_count: usize,
}

/// Snapshot of active layered cursor packs and which layer wins each of the 30 roles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackCoverageSnapshot {
    /// Active layers ordered from highest priority (`0` = topmost) down to built-in base (last).
    pub layers: Vec<PackLayerCoverage>,
    /// Index into `layers` of the winning pack for each `CursorKind::ALL_KNOWN[i]`.
    pub winner_layer: [Option<usize>; 30],
}

/// Hybrid exact + dynamic renderer powered by code-generated Bézier control points
/// from `Filide-Cursor/svg/{light,dark}/*.svg`.
///
/// - At rest: 100% exact copy of every original curve, stroke width, color, and opacity.
/// - In motion: every Bézier control point deforms smoothly around `CursorRig`
///   according to `MotionStyle`, wheel rotation, and per-button feedback channels.
/// - On switch (`PathMorph`): GSAP MorphSVG-style uniform arc-length contour morphing
///   with cyclic start-point alignment to avoid twisting.
/// - On `Wait` / `Progress`: drives the original aurora-green `stroke-dasharray` sweep.
#[derive(Debug)]
pub struct RigVectorRenderer {
    pixmap: Pixmap,
    last_pose: Option<(CursorKind, FrameTransform<'static>)>,
    morph_cache: std::cell::RefCell<Option<MorphPair>>,
    dot_cache: Option<DotStamp>,
    ssaa_pixmap: Option<Pixmap>,
    last_ssaa_rect: Option<(u32, u32, u32, u32)>,
    last_frame_rect: Option<(u32, u32, u32, u32)>,
    supersample_2x: bool,
    theme: ThemeVariant,
    seed_color: [u8; 3],
    base_scale: f32,
    output_scale: cursor_core::CoordinateScale,
    default_pack: CursorPack,
    extra_packs: Vec<CursorPack>,
    attachment_packs: Vec<AttachmentPack>,
    active_attachments: Vec<ResolvedAttachment>,
    signal_text_cache: std::cell::RefCell<SignalTextCache>,
    pack_revision: u64,
    bitmap_cache: HashMap<(CursorKind, usize), Option<Pixmap>>,
    invert_mask_pixmap: Option<Pixmap>,
    // At 1x the mask can be borrowed directly from the raster target.
    downsampled_mask: Option<Pixmap>,
    comet_bounds: Option<CometBounds>,
    mask_bounds: Option<[u32; 4]>,
    invert_mask_enabled: bool,
    has_invert_mask: bool,
}

impl RigVectorRenderer {
    pub fn new(width: u32, height: u32, theme: ThemeVariant) -> Result<Self, RenderError> {
        let pixmap = Pixmap::new(width.max(1), height.max(1))
            .ok_or_else(|| RenderError::Backend("failed to allocate pixmap".to_owned()))?;
        let default_pack = CursorPack::from_json_str(DEFAULT_PACK_JSON).map_err(|err| {
            RenderError::Backend(format!("failed to parse built-in .ffcpack: {err}"))
        })?;
        Ok(Self {
            pixmap,
            last_pose: None,
            morph_cache: Default::default(),
            dot_cache: None,
            ssaa_pixmap: None,
            last_ssaa_rect: None,
            last_frame_rect: None,
            supersample_2x: false,
            theme,
            seed_color: default_pack.palette.default_seed,
            base_scale: 1.0,
            output_scale: cursor_core::CoordinateScale::ONE,
            default_pack,
            extra_packs: Vec::new(),
            attachment_packs: Vec::new(),
            active_attachments: Vec::new(),
            signal_text_cache: std::cell::RefCell::new(SignalTextCache::new()),
            pack_revision: 0,
            bitmap_cache: HashMap::new(),
            invert_mask_pixmap: None,
            downsampled_mask: None,
            comet_bounds: None,
            mask_bounds: None,
            invert_mask_enabled: true,
            has_invert_mask: false,
        })
    }

    /// Resizes the backing pixel surface for dynamic tiered overlay windows.
    ///
    /// Returns `Ok(false)` when the requested dimensions already match. When resized,
    /// all cached frame/dirty-rect/SSAA/mask buffers are invalidated so the next frame
    /// renders cleanly without stale pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<bool, RenderError> {
        let w = width.max(1);
        let h = height.max(1);
        if self.pixmap.width() == w && self.pixmap.height() == h {
            return Ok(false);
        }
        let pixmap = Pixmap::new(w, h)
            .ok_or_else(|| RenderError::Backend("failed to reallocate pixmap".to_owned()))?;
        self.pixmap = pixmap;
        self.last_pose = None;
        self.ssaa_pixmap = None;
        self.last_ssaa_rect = None;
        self.last_frame_rect = None;
        self.invert_mask_pixmap = None;
        self.downsampled_mask = None;
        self.comet_bounds = None;
        self.mask_bounds = None;
        self.has_invert_mask = false;
        Ok(true)
    }

    pub fn set_theme(&mut self, theme: ThemeVariant) {
        if self.theme != theme {
            self.theme = theme;
            self.invalidate_render_cache();
        }
    }

    pub fn set_seed_color(&mut self, seed_color: [u8; 3]) {
        if self.seed_color != seed_color {
            self.seed_color = seed_color;
            self.invalidate_render_cache();
        }
    }

    /// Loads a single custom `.ffcpack` cursor pack; any missing cursor falls back to the built-in pack.
    pub fn set_pack(&mut self, pack: CursorPack) {
        self.extra_packs = vec![pack];
        self.pack_revision = self.pack_revision.wrapping_add(1);
        self.invalidate_render_cache();
    }

    /// Loads multiple custom `.ffcpack` cursor packs in order (later overrides earlier).
    pub fn set_packs(&mut self, packs: Vec<CursorPack>) {
        self.extra_packs = packs;
        self.pack_revision = self.pack_revision.wrapping_add(1);
        self.invalidate_render_cache();
    }

    /// Restores the built-in Filide Cursor `.ffcpack` template.
    pub fn set_attachment_packs(&mut self, packs: Vec<AttachmentPack>) {
        self.attachment_packs = packs;
        self.last_pose = None;
        self.pack_revision = self.pack_revision.wrapping_add(1);
    }

    pub fn attachment_packs(&self) -> &[AttachmentPack] {
        &self.attachment_packs
    }

    pub fn sync_active_attachments(
        &mut self,
        config: &Config,
        kind: CursorKind,
        fingerprint: Option<&str>,
    ) {
        self.active_attachments = resolve_attachments_for_cursor(
            &self.attachment_packs,
            &config.attachment_profiles,
            &config.attachment_assignments,
            kind,
            fingerprint,
        );
        self.last_pose = None;
    }

    pub fn active_attachments(&self) -> &[ResolvedAttachment] {
        &self.active_attachments
    }

    /// Union of all system signal categories referenced by currently active attachments.
    /// Used by runtime pollers to lazily query OS APIs only when needed.
    #[must_use]
    pub fn required_attachment_signals(&self) -> SignalInterest {
        self.active_attachments
            .iter()
            .fold(SignalInterest::NONE, |acc, att| {
                acc.union(att.required_signals())
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_attachments_for_layer(
        &self,
        target: &mut Pixmap,
        layer: AttachmentLayer,
        parent_rig: CursorRig,
        parent_is_radial: bool,
        parent_origin_px: Vec2,
        unit_scale: f32,
        transform: &FrameTransform,
        dirty_bounds: &mut Option<[f32; 4]>,
    ) {
        if self.active_attachments.is_empty() {
            return;
        }
        let parent_angle_rad = if parent_is_radial {
            0.0
        } else if transform.angle_rad.abs() > 1e-6 {
            transform.angle_rad
        } else {
            transform.heading_angle + transform.scroll_angle
        } + (transform.motion_sample.rotate_deg
            + transform.center_sample.rotate_deg)
            .to_radians();
        let parent_uniform = (transform.motion_sample.scale_uniform
            * transform.center_sample.scale_uniform)
            .max(0.05);
        let parent_scale = transform.switch_scale * parent_uniform;

        for att in &self.active_attachments {
            if att.mount.layer != layer {
                continue;
            }
            if !att.is_visible_for(transform.signals.as_ref()) {
                continue;
            }
            let signal_delta = att.evaluate_mount_delta(transform.signals.as_ref());
            let mut resolved = resolve_attachment_mount(
                parent_rig,
                &att.mount,
                parent_scale,
                parent_angle_rad,
                parent_origin_px,
                unit_scale,
            );
            resolved.position += signal_delta.offset * unit_scale;
            resolved.rotation_rad += signal_delta.rotation_deg.to_radians();
            resolved.scale = (resolved.scale * signal_delta.scale_mul).max(0.05);
            let [ahx, ahy] = att.cursor.hotspot;
            let att_scale = (unit_scale * resolved.scale).max(0.05);
            let xf = Transform::from_translate(-ahx, -ahy)
                .post_scale(att_scale, att_scale)
                .post_translate(resolved.position.x, resolved.position.y);
            let frame = transform
                .attachment_frames
                .iter()
                .find(|f| f.instance_id == att.instance_id);
            let (att_transform, owned_parts, att_rig_offsets) = if let Some(f) = frame {
                (
                    FrameTransform {
                        drag_offset: f.drag_offset,
                        motion_style: f.motion_style,
                        motion_pivot: f.motion_pivot,
                        primary_press: f.primary_press,
                        squeeze_press: f.squeeze_press,
                        secondary_press: f.secondary_press,
                        rotate_tap_press: f.rotate_tap_press,
                        angle_rad: resolved.rotation_rad + f.angle_rad,
                        opacity: (transform.opacity * f.opacity * signal_delta.opacity_mul)
                            .clamp(0.0, 1.0),
                        time_sec: transform.time_sec,
                        motion_sample: f.sample,
                        center_sample: f.center_sample,
                        clicks: f.clicks.as_slice(),
                        overlays: f.overlays.as_slice(),
                        emitters: f.emitters.as_slice(),
                        ..Default::default()
                    },
                    f.part_samples.as_slice(),
                    f.rig_offsets,
                )
            } else {
                (
                    FrameTransform {
                        angle_rad: resolved.rotation_rad,
                        opacity: (transform.opacity * signal_delta.opacity_mul).clamp(0.0, 1.0),
                        time_sec: transform.time_sec,
                        ..Default::default()
                    },
                    &[][..],
                    cursor_core::RigOffsets::default(),
                )
            };
            let signal_parts = att.evaluate_part_samples(transform.signals.as_ref());
            let mut merged_parts: Vec<(String, cursor_core::PartSample)>;
            let effective_parts = if signal_parts.is_empty() {
                owned_parts
            } else if owned_parts.is_empty() {
                signal_parts.as_slice()
            } else {
                merged_parts = owned_parts.to_vec();
                for (name, sp) in signal_parts {
                    if let Some((_, existing)) = merged_parts.iter_mut().find(|(n, _)| n == &name) {
                        existing.translate_x += sp.translate_x;
                        existing.translate_y += sp.translate_y;
                        existing.rotate_deg += sp.rotate_deg;
                        existing.scale_x *= sp.scale_x;
                        existing.scale_y *= sp.scale_y;
                        existing.opacity *= sp.opacity;
                        existing.stroke_scale *= sp.stroke_scale;
                        existing.hue_shift_deg += sp.hue_shift_deg;
                    } else {
                        merged_parts.push((name, sp));
                    }
                }
                merged_parts.as_slice()
            };
            let sig_motion = att.evaluate_motion_sample(transform.signals.as_ref());
            let merged_motion = att_transform.motion_sample.combine(&sig_motion);
            let mut signal_overlays: Vec<crate::transform::ActiveOverlay> = Vec::new();
            if let (Some(sig_cfg), Some(snap)) = (&att.signals, transform.signals.as_ref()) {
                for ov in &sig_cfg.overlays {
                    if !ov.is_visible(snap) {
                        continue;
                    }
                    let (spec, progress, opacity) = ov.evaluate_overlay(snap, transform.time_sec);
                    signal_overlays.push(crate::transform::ActiveOverlay {
                        offset: Vec2::ZERO,
                        progress,
                        overlay_progress: progress,
                        opacity,
                        sign: 1.0,
                        spec,
                    });
                }
            }
            let merged_overlays: Vec<crate::transform::ActiveOverlay>;
            let effective_overlays = if signal_overlays.is_empty() {
                att_transform.overlays
            } else if att_transform.overlays.is_empty() {
                signal_overlays.as_slice()
            } else {
                merged_overlays = att_transform
                    .overlays
                    .iter()
                    .cloned()
                    .chain(signal_overlays)
                    .collect();
                merged_overlays.as_slice()
            };
            let att_transform = FrameTransform {
                part_samples: effective_parts,
                rig_offsets: att_rig_offsets,
                motion_sample: merged_motion,
                overlays: effective_overlays,
                ..att_transform
            };
            let (att_accent, _) = self.dot_colors(&att.palette);
            let att_rig = att.cursor.resolved_rig();
            let att_visual_center = att_rig.center - att_rig.hotspot;
            let has_att_fx =
                !att_transform.overlays.is_empty() || !att_transform.emitters.is_empty();
            let fx_output_scale = if unit_scale > 0.0 {
                unit_scale / self.raster_scale().max(0.05)
            } else {
                self.output_scale.factor()
            };
            if has_att_fx {
                draw_overlays_and_emitters(
                    target,
                    &att_transform,
                    OverlayLayer::Behind,
                    att_accent,
                    resolved.position,
                    att_visual_center,
                    att_transform.angle_rad,
                    transform.velocity_angle,
                    att_scale,
                    fx_output_scale,
                    dirty_bounds,
                );
            }
            if !att.cursor.shapes.is_empty() {
                self.draw_cursor_shapes(
                    target,
                    None,
                    &att.cursor,
                    &att.palette,
                    att_rig,
                    false,
                    att_rig_offsets,
                    &att_transform,
                    xf,
                    dirty_bounds,
                );
            }
            if let (Some(sig_cfg), Some(snap)) = (&att.signals, transform.signals.as_ref()) {
                if let Some(text_spec) = sig_cfg.resolve_text_overlay(snap) {
                    let rendered = text_spec.resolve_text(snap);
                    if !rendered.is_empty() {
                        let fg_rgb = self.resolve_color(&text_spec.color, &att.palette, true);
                        let bg_rgba = text_spec.bg_color.as_ref().map(|c| {
                            let rgb = self.resolve_color(c, &att.palette, false);
                            [rgb[0], rgb[1], rgb[2], 230]
                        });
                        let fg_rgba = [fg_rgb[0], fg_rgb[1], fg_rgb[2], 255];
                        let px_size = (text_spec.size * att_scale).max(4.0);
                        let pad_px = text_spec.padding * att_scale;
                        let rad_px = text_spec.radius * att_scale;
                        let mut cache = self.signal_text_cache.borrow_mut();
                        if let Some(pm) = cache.get_or_render(
                            &rendered,
                            px_size,
                            fg_rgba,
                            bg_rgba,
                            pad_px,
                            rad_px,
                            text_spec.bold,
                        ) {
                            let tx = (resolved.position.x + text_spec.offset[0] * att_scale
                                - pm.width() as f32 * 0.5)
                                .round();
                            let ty = (resolved.position.y + text_spec.offset[1] * att_scale
                                - pm.height() as f32 * 0.5)
                                .round();
                            let paint = tiny_skia::PixmapPaint {
                                opacity: att_transform.opacity.clamp(0.0, 1.0),
                                blend_mode: tiny_skia::BlendMode::SourceOver,
                                quality: tiny_skia::FilterQuality::Nearest,
                            };
                            target.draw_pixmap(
                                0,
                                0,
                                pm.as_ref(),
                                &paint,
                                Transform::from_translate(tx, ty),
                                None,
                            );
                            let bx0 = tx;
                            let by0 = ty;
                            let bx1 = tx + pm.width() as f32;
                            let by1 = ty + pm.height() as f32;
                            if let Some(b) = dirty_bounds.as_mut() {
                                b[0] = b[0].min(bx0);
                                b[1] = b[1].min(by0);
                                b[2] = b[2].max(bx1);
                                b[3] = b[3].max(by1);
                            } else {
                                *dirty_bounds = Some([bx0, by0, bx1, by1]);
                            }
                        }
                    }
                }
            }
            if !att_transform.clicks.is_empty() {
                draw_clicks(
                    target,
                    &att_transform,
                    att_accent,
                    resolved.position,
                    att_scale,
                    fx_output_scale,
                    dirty_bounds,
                );
            }
            if has_att_fx {
                draw_overlays_and_emitters(
                    target,
                    &att_transform,
                    OverlayLayer::Front,
                    att_accent,
                    resolved.position,
                    att_visual_center,
                    att_transform.angle_rad,
                    transform.velocity_angle,
                    att_scale,
                    fx_output_scale,
                    dirty_bounds,
                );
            }
        }
    }

    pub fn reset_default_pack(&mut self) {
        self.extra_packs.clear();
        self.pack_revision = self.pack_revision.wrapping_add(1);
        self.invalidate_render_cache();
    }

    /// Changes on loading, replacing or clearing cursor packs (including equal names).
    pub fn pack_revision(&self) -> u64 {
        self.pack_revision
    }

    /// Returns the highest-priority active pack (or the built-in pack if none are enabled).
    pub fn active_pack(&self) -> &CursorPack {
        self.extra_packs.last().unwrap_or(&self.default_pack)
    }

    /// Returns the source pack name that currently provides `kind` for `theme`.
    pub fn cursor_source(&self, theme: ThemeVariant, kind: CursorKind) -> &str {
        for pack in self.extra_packs.iter().rev() {
            if pack.lookup(theme, kind).is_some() {
                return &pack.name;
            }
        }
        &self.default_pack.name
    }

    /// Returns all available cursors for `theme`, grouped by the source pack that actually provides them.
    pub fn grouped_cursor_kinds(&self, theme: ThemeVariant) -> Vec<(String, Vec<CursorKind>)> {
        let mut order: Vec<String> = Vec::new();
        let mut groups: std::collections::BTreeMap<String, Vec<CursorKind>> =
            std::collections::BTreeMap::new();
        for &kind in &CursorKind::ALL_KNOWN {
            let source = self.cursor_source(theme, kind).to_owned();
            if !groups.contains_key(&source) {
                order.push(source.clone());
            }
            groups.entry(source).or_default().push(kind);
        }
        order
            .into_iter()
            .filter_map(|name| groups.remove(&name).map(|kinds| (name, kinds)))
            .collect()
    }

    /// Returns unified capabilities strictly from the effective winning cursors across
    /// active layered packs for both light and dark themes.
    pub fn pack_capabilities(&self) -> cursor_core::PackCapabilities {
        let mut supports_seed = false;
        let mut supports_path_invert = false;
        for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
            for &kind in &CursorKind::ALL_KNOWN {
                if let Some((cursor, palette)) =
                    Self::lookup_in_packs(&self.extra_packs, &self.default_pack, theme, kind)
                {
                    if palette.supports_seed && cursor.bitmap.is_none() {
                        supports_seed = true;
                    }
                    if cursor.has_invert_shapes() {
                        supports_path_invert = true;
                    }
                    if supports_seed && supports_path_invert {
                        return cursor_core::PackCapabilities {
                            supports_seed,
                            supports_path_invert,
                        };
                    }
                }
            }
        }
        cursor_core::PackCapabilities {
            supports_seed,
            supports_path_invert,
        }
    }

    /// Returns a per-layer, per-cursor coverage snapshot ordered from highest priority
    /// (`0` = topmost external pack) down to the built-in base pack (last element).
    pub fn pack_coverage(&self, theme: ThemeVariant) -> PackCoverageSnapshot {
        let mut layers = Vec::with_capacity(self.extra_packs.len() + 1);
        for (orig_idx, pack) in self.extra_packs.iter().enumerate().rev() {
            layers.push(PackLayerCoverage {
                name: pack.name.clone(),
                version: pack.version.clone(),
                is_builtin: false,
                extra_index: Some(orig_idx),
                defines: [false; 30],
                wins: [false; 30],
                win_count: 0,
            });
        }
        layers.push(PackLayerCoverage {
            name: self.default_pack.name.clone(),
            version: self.default_pack.version.clone(),
            is_builtin: true,
            extra_index: None,
            defines: [false; 30],
            wins: [false; 30],
            win_count: 0,
        });

        let mut winner_layer = [None; 30];
        for (col, &kind) in CursorKind::ALL_KNOWN.iter().enumerate() {
            let mut claimed = false;
            for (row, pack) in self
                .extra_packs
                .iter()
                .rev()
                .chain(std::iter::once(&self.default_pack))
                .enumerate()
            {
                let has_kind = pack.lookup(theme, kind).is_some();
                if let Some(layer) = layers.get_mut(row) {
                    layer.defines[col] = has_kind;
                    if has_kind && !claimed {
                        layer.wins[col] = true;
                        layer.win_count += 1;
                        winner_layer[col] = Some(row);
                        claimed = true;
                    }
                }
            }
        }

        PackCoverageSnapshot {
            layers,
            winner_layer,
        }
    }

    /// Returns `true` if any active layered pack supports dynamic seed recoloring.
    pub fn pack_supports_seed(&self) -> bool {
        self.pack_capabilities().supports_seed
    }

    pub fn pack_default_seed(&self) -> [u8; 3] {
        self.extra_packs
            .iter()
            .rev()
            .find(|p| p.palette.supports_seed)
            .map_or(self.default_pack.palette.default_seed, |p| {
                p.palette.default_seed
            })
    }

    /// Returns whether `kind` behaves as a radial cursor according to its effective pack.
    pub fn cursor_is_radial(&self, kind: CursorKind) -> bool {
        self.lookup_pack_cursor(kind)
            .map_or_else(|| kind.is_radial(), |(c, _)| c.is_radial(kind))
    }

    pub(crate) fn theme(&self) -> ThemeVariant {
        self.theme
    }

    pub(crate) fn anchors(&self, kind: CursorKind) -> &[cursor_core::RigAnchor] {
        self.lookup_pack_cursor(kind)
            .or_else(|| self.lookup_pack_cursor(CursorKind::Normal))
            .map_or(&[], |(cursor, _)| cursor.rig_anchors.as_slice())
    }

    /// Returns the resolved geometric rig for `kind` from its effective pack (hotspot, center, axis).
    pub fn cursor_rig(&self, kind: CursorKind) -> CursorRig {
        self.lookup_pack_cursor(kind)
            .map_or_else(|| CursorRig::for_kind(kind), |(c, _)| c.resolved_rig())
    }

    pub fn center_offset(&self, kind: CursorKind, angle: f32) -> Vec2 {
        let rig = self.cursor_rig(kind);
        let angle = if self.cursor_is_radial(kind) {
            0.0
        } else {
            angle
        };
        CursorPose::from_rig(rig, angle).rotate_point(rig.center) - rig.hotspot
    }

    /// Counts `(native, extended)` effective cursors across all active layered packs for `theme`.
    pub fn effective_cursor_counts(&self, theme: ThemeVariant) -> (usize, usize) {
        let mut native_n = 0usize;
        let mut ext_n = 0usize;
        for (_, kinds) in self.grouped_cursor_kinds(theme) {
            for k in kinds {
                if k.is_extended() {
                    ext_n += 1;
                } else {
                    native_n += 1;
                }
            }
        }
        (native_n, ext_n)
    }

    fn lookup_pack_cursor(&self, kind: CursorKind) -> Option<(&PackCursor, &PackPalette)> {
        Self::lookup_in_packs(&self.extra_packs, &self.default_pack, self.theme, kind)
    }

    fn lookup_in_packs<'a>(
        extra_packs: &'a [CursorPack],
        default_pack: &'a CursorPack,
        theme: ThemeVariant,
        kind: CursorKind,
    ) -> Option<(&'a PackCursor, &'a PackPalette)> {
        extra_packs
            .iter()
            .rev()
            .chain(std::iter::once(default_pack))
            .find_map(|pack| {
                pack.lookup(theme, kind)
                    .map(|cursor| (cursor, &pack.palette))
            })
    }

    fn resolve_color(
        &self,
        color_ref: &ColorRef,
        palette: &PackPalette,
        recolorable: bool,
    ) -> [u8; 3] {
        resolve_pack_color(color_ref, palette, self.seed_color, self.theme, recolorable)
    }

    /// Raster pixels per logical animation unit. Independent of user size and SSAA.
    pub fn set_output_scale(&mut self, scale: cursor_core::CoordinateScale) {
        if self.output_scale != scale {
            self.output_scale = scale;
            self.invalidate_render_cache();
        }
    }

    fn raster_scale(&self) -> f32 {
        self.base_scale * self.output_scale.factor()
    }

    /// User-selected cursor size relative to pack viewBox geometry.
    pub fn set_base_scale(&mut self, scale: f32) {
        if self.base_scale != scale.clamp(0.5, 8.0) {
            self.base_scale = scale.clamp(0.5, 8.0);
            self.invalidate_render_cache();
        }
    }

    fn dot_colors(&self, palette: &PackPalette) -> ([u8; 3], [u8; 3]) {
        let accent = if palette.supports_seed {
            self.seed_color
        } else {
            palette.default_seed
        };
        let [r, g, b] = accent.map(u32::from);
        let edge = if 299 * r + 587 * g + 114 * b > 150_000 {
            [20; 3]
        } else {
            [255; 3]
        };
        (accent, edge)
    }

    /// Enables or disables local 2x supersampled rendering with 2x2 box downsampling.
    /// Drops the backing 2x buffer immediately when disabled.
    pub fn set_supersample_2x(&mut self, enabled: bool) {
        if self.supersample_2x == enabled {
            return;
        }
        self.supersample_2x = enabled;
        self.has_invert_mask = false;
        self.mask_bounds = None;
        self.downsampled_mask = None;
        self.invalidate_render_cache();
        if !enabled {
            self.ssaa_pixmap = None;
            self.last_ssaa_rect = None;
        }
    }

    fn invalidate_render_cache(&mut self) {
        self.last_pose = None;
        self.last_frame_rect = None;
        self.morph_cache.get_mut().take();
        self.dot_cache = None;
        self.bitmap_cache.clear();
    }

    pub fn frame_size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    pub fn frame_pixels(&self) -> &[u8] {
        self.pixmap.data()
    }

    /// Premultiplied RGBA (`width * height * 4`) mask for shapes annotated with
    /// `InvertTarget::{Fill, Stroke, Both}`. RGB holds the exact color contribution to
    /// remove from `frame_pixels()`, and A holds the coverage replaced by inverted background.
    pub fn set_invert_mask_enabled(&mut self, enabled: bool) {
        if self.invert_mask_enabled != enabled {
            self.invert_mask_enabled = enabled;
            self.last_pose = None;
            if !enabled {
                self.has_invert_mask = false;
            }
        }
    }

    pub fn invert_mask(&self) -> Option<&[u8]> {
        if !self.has_invert_mask {
            return None;
        }
        if self.supersample_2x {
            self.downsampled_mask.as_ref().map(Pixmap::data)
        } else {
            self.invert_mask_pixmap.as_ref().map(Pixmap::data)
        }
    }

    /// Half-open [left, top, right, bottom] in output pixels. Only fully morphed
    /// comets have a bounded raster path. Other poses use the regular presenter.
    pub fn comet_bounds(&self) -> Option<CometBounds> {
        self.comet_bounds
    }

    fn rotate_around(pt: Vec2, pivot: Vec2, angle_rad: f32) -> Vec2 {
        let rel = pt - pivot;
        let (sin_a, cos_a) = angle_rad.sin_cos();
        pivot + Vec2::new(rel.x * cos_a - rel.y * sin_a, rel.x * sin_a + rel.y * cos_a)
    }

    fn deform_pt(pt: Vec2, rig: CursorRig, t: &FrameTransform, is_radial: bool) -> Vec2 {
        // 1. Moving inertia deformation governed by `t.motion_style`.
        let p = match t.motion_style {
            MotionStyle::Off => pt,
            MotionStyle::AnchoredDrag => {
                if is_radial {
                    pt + t.drag_offset * 0.22
                } else {
                    VisualInertia::apply_anchored_drag(pt, rig.hotspot, t.drag_offset, 20.0)
                }
            }
            MotionStyle::ElasticBend => {
                if is_radial {
                    pt + t.drag_offset * 0.32
                } else {
                    let amplified = t.drag_offset * 1.28;
                    let bent = VisualInertia::apply_anchored_drag(pt, rig.hotspot, amplified, 14.5);
                    let speed_norm = (t.drag_offset.length() / 16.0).clamp(0.0, 0.25);
                    let rel = bent - rig.hotspot;
                    rig.hotspot + rel * (1.0 + speed_norm * 0.22)
                }
            }
            MotionStyle::GlideTilt => {
                if is_radial {
                    pt + t.drag_offset * 0.14
                } else {
                    let angle = (t.drag_offset.x * 0.022).clamp(-0.32, 0.32);
                    let tilted = Self::rotate_around(pt, rig.hotspot, angle);
                    VisualInertia::apply_anchored_drag(
                        tilted,
                        rig.hotspot,
                        t.drag_offset * 0.28,
                        24.0,
                    )
                }
            }
            MotionStyle::FollowHeading => pt,
        };

        // 2. Rig-local coordinates decomposed along/across `rig.axis`.
        let local = p - rig.hotspot;
        let perp_axis = Vec2::new(-rig.axis.y, rig.axis.x);
        let mut along = local.dot(rig.axis);
        let mut across = local.dot(perp_axis);

        // Squeeze: isotropic pinch toward hotspot.
        let sq = 1.0 - t.squeeze_press.clamp(-0.4, 1.8) * 0.16;
        along *= sq;
        across *= sq;

        // Primary: axial squash along spine with slight perpendicular compensation.
        if t.primary_press.abs() > 1e-4 {
            let pr = t.primary_press.clamp(-0.45, 1.8);
            along *= 1.0 - pr * 0.14;
            across *= 1.0 + pr * 0.04;
        }

        // Secondary: subtle wing tuck on the positive perpendicular side.
        if t.secondary_press.abs() > 1e-4 && !is_radial {
            let sr = t.secondary_press.clamp(-0.45, 1.8);
            if across > 0.0 {
                across *= 1.0 - sr * 0.22;
            }
            along *= 1.0 - sr * 0.05;
        }

        let mut out = rig.hotspot + rig.axis * along + perp_axis * across;

        // RotateTap: crisp clockwise tap around hotspot with gentle scale dip.
        if t.rotate_tap_press.abs() > 1e-4 {
            let rt = t.rotate_tap_press.clamp(-0.45, 1.8);
            let angle = rt * 0.24;
            let scaled = rig.hotspot + (out - rig.hotspot) * (1.0 - rt * 0.07);
            out = Self::rotate_around(scaled, rig.hotspot, angle);
        }

        // Keep concurrent movement, click and wheel effects on their own pivot.
        for (ms, pivot) in [
            (
                t.motion_sample,
                match t.motion_pivot {
                    MotionPivot::Hotspot => rig.hotspot,
                    MotionPivot::VisualCenter => rig.center,
                },
            ),
            (t.center_sample, rig.center),
        ] {
            if ms.has_neutral_geometry() {
                continue;
            }
            let rel = out - pivot;
            let along = rel.dot(rig.axis);
            let across = rel.dot(perp_axis);
            let foreshorten_along = if ms.rotate_x_deg.abs() > 1e-4 {
                ms.rotate_x_deg.to_radians().cos().abs().max(0.05)
            } else {
                1.0
            };
            let foreshorten_across = if ms.rotate_y_deg.abs() > 1e-4 {
                ms.rotate_y_deg.to_radians().cos().abs().max(0.05)
            } else {
                1.0
            };
            let a = along * ms.scale_along * ms.scale_uniform * foreshorten_along
                + across * ms.shear
                + ms.translate_along;
            let tail = (along / 20.0).clamp(0.0, 1.0);
            let phase = (along / 20.0 * ms.wave_frequency).sin() * ms.wave_amplitude;
            let twist = (rel.length() / 32.0).clamp(0.0, 1.0) * ms.twist_deg;
            let b = across * ms.scale_across * ms.scale_uniform * foreshorten_across
                + ms.translate_across
                + ms.bend_tail * tail * tail
                + phase;
            out = pivot + rig.axis * a + perp_axis * b;
            let angle = ms.rotate_deg + twist;
            if angle.abs() > 1e-4 {
                out = Self::rotate_around(out, pivot, angle.to_radians());
            }
        }

        // 3. Anisotropic squash/stretch around visual center during cursor switching
        //    (evaluated in cursor-local frame so the squash axis rotates with the cursor).
        if (t.switch_scale - Vec2::ONE).length_squared() > 1e-6 {
            let rel = out - rig.center;
            let a = rel.dot(rig.axis) * t.switch_scale.x;
            let b = rel.dot(perp_axis) * t.switch_scale.y;
            out = rig.center + rig.axis * a + perp_axis * b;
        }

        // 4. Apply the cursor's single authoritative `CursorPose` rotation ONCE around `hotspot`.
        //    Guarantees animation axes, click taps, squashes, and `PathMorph` silhouettes all rotate together.
        let unified_angle = if is_radial {
            0.0
        } else if t.angle_rad.abs() > 1e-6 {
            t.angle_rad
        } else {
            t.heading_angle + t.scroll_angle
        };
        let pose = CursorPose::from_rig(rig, unified_angle);
        let rotated = pose.rotate_point(out)
            + Vec2::new(
                t.motion_sample.translate_screen_x + t.center_sample.translate_screen_x,
                t.motion_sample.translate_screen_y + t.center_sample.translate_screen_y,
            );
        if let Some(center) = t.switch_center {
            rotated + (center - (pose.rotate_point(rig.center) - rig.hotspot))
        } else {
            rotated
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_cursor_shapes(
        &self,
        pixmap: &mut Pixmap,
        mut invert_mask: Option<&mut Pixmap>,
        cursor: &PackCursor,
        palette: &PackPalette,
        rig: CursorRig,
        is_radial: bool,
        offsets: cursor_core::RigOffsets,
        transform: &FrameTransform,
        xf: Transform,
        dirty_2x: &mut Option<[f32; 4]>,
    ) {
        for (index, shape) in cursor.shapes.iter().enumerate() {
            let part_sample = shape
                .part
                .as_deref()
                .map(|part| transform.part_sample(part))
                .filter(|s| !s.is_identity());
            let part_pivot = part_sample
                .map(|_| shape.resolved_pivot())
                .unwrap_or(Vec2::ZERO);
            let deform = |point| {
                let local_pt = match part_sample {
                    Some(ps) => ps.apply_point(point, part_pivot),
                    None => point,
                };
                Self::deform_pt(local_pt, rig, transform, is_radial)
                    + offsets.offset(&cursor.rig_anchors, index, local_pt, rig.hotspot)
            };
            let mut pb = PathBuilder::new();
            for &cmd in &shape.cmds {
                match cmd {
                    PackCmd::MoveTo { p: [x, y] } => {
                        let p = deform(Vec2::new(x, y));
                        pb.move_to(p.x, p.y);
                    }
                    PackCmd::LineTo { p: [x, y] } => {
                        let p = deform(Vec2::new(x, y));
                        pb.line_to(p.x, p.y);
                    }
                    PackCmd::QuadTo {
                        c: [qx, qy],
                        p: [x, y],
                    } => {
                        let qc = deform(Vec2::new(qx, qy));
                        let p = deform(Vec2::new(x, y));
                        pb.quad_to(qc.x, qc.y, p.x, p.y);
                    }
                    PackCmd::CubicTo {
                        c1: [c1x, c1y],
                        c2: [c2x, c2y],
                        p: [x, y],
                    } => {
                        let c1 = deform(Vec2::new(c1x, c1y));
                        let c2 = deform(Vec2::new(c2x, c2y));
                        let p = deform(Vec2::new(x, y));
                        pb.cubic_to(c1.x, c1.y, c2.x, c2.y, p.x, p.y);
                    }
                    PackCmd::Close => pb.close(),
                }
            }

            let Some(path) = pb.finish() else {
                continue;
            };
            let mut style = Style::resolve(self, shape, palette);
            let mut local_transform;
            let draw_transform = if let Some(ps) = part_sample {
                style.fill.alpha = (style.fill.alpha * ps.opacity).clamp(0.0, 1.0);
                style.stroke.alpha = (style.stroke.alpha * ps.opacity).clamp(0.0, 1.0);
                style.width *= ps.stroke_scale;
                local_transform = *transform;
                local_transform.motion_sample.hue_shift_deg += ps.hue_shift_deg;
                &local_transform
            } else {
                transform
            };
            style.draw(
                pixmap,
                invert_mask.as_deref_mut(),
                &path,
                draw_transform,
                xf,
                dirty_2x,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_path_morph(
        &self,
        pixmap: &mut Pixmap,
        mut invert_mask: Option<&mut Pixmap>,
        from: &PackCursor,
        from_palette: &PackPalette,
        to: &PackCursor,
        to_palette: &PackPalette,
        from_kind: CursorKind,
        to_kind: CursorKind,
        transform: &FrameTransform,
        ssaa_scale: f32,
        dirty_2x: &mut Option<[f32; 4]>,
    ) {
        let dot = transform.motion_sample.dot_morph;
        let switching = from_kind != to_kind;
        let t = if switching { transform.morph_t } else { 1.0 };
        let tc = t.clamp(0.0, 1.0);
        let cx = pixmap.width() as f32 * 0.5
            + transform.hotspot.x * self.output_scale.factor() * ssaa_scale;
        let cy = pixmap.height() as f32 * 0.5
            + transform.hotspot.y * self.output_scale.factor() * ssaa_scale;
        let s = (transform.scale * self.raster_scale() * ssaa_scale).max(0.05);

        let hx = from.hotspot[0] + (to.hotspot[0] - from.hotspot[0]) * tc;
        let hy = from.hotspot[1] + (to.hotspot[1] - from.hotspot[1]) * tc;
        let xf = Transform::from_translate(-hx, -hy)
            .post_scale(s, s)
            .post_translate(cx, cy);

        if dot == 0.0 && (t == 0.0 || t == 1.0) {
            let (cursor, palette, kind) = if t == 0.0 {
                (from, from_palette, from_kind)
            } else {
                (to, to_palette, to_kind)
            };
            self.draw_cursor_shapes(
                pixmap,
                invert_mask,
                cursor,
                palette,
                cursor.resolved_rig(),
                cursor.is_radial(kind),
                if switching && t == 0.0 {
                    transform.source_offsets
                } else {
                    transform.rig_offsets
                },
                transform,
                xf,
                dirty_2x,
            );
            return;
        }
        let mut cache = self.morph_cache.borrow_mut();
        let kinds = (from_kind, to_kind);
        if cache.as_ref().is_some_and(|m| m.kinds != kinds) {
            *cache = None;
        }
        let pair = cache
            .get_or_insert_with(|| MorphPair::new(self, kinds, from, from_palette, to, to_palette));
        let from_rig = from.resolved_rig();
        let to_rig = to.resolved_rig();
        let from_radial = from.is_radial(from_kind);
        let to_radial = to.is_radial(to_kind);
        // Deform each end in its own rig, then interpolate in hotspot-relative space.
        // This keeps both endpoint poses continuous even when one ignores rotation.
        let hotspot = Vec2::new(hx, hy);
        let dot_colors = self.dot_colors(to_palette);
        for (index, layer) in pair.layers.iter().enumerate() {
            let point = |a, b| {
                let target = Self::deform_pt(b, to_rig, transform, to_radial)
                    + transform
                        .rig_offsets
                        .offset(&to.rig_anchors, layer.shape, b, to_rig.hotspot);
                if !switching {
                    return target;
                }
                let source = Self::deform_pt(a, from_rig, transform, from_radial)
                    + transform.source_offsets.offset(
                        &from.rig_anchors,
                        layer.shape,
                        a,
                        from_rig.hotspot,
                    );
                hotspot + (source - from_rig.hotspot).lerp(target - to_rig.hotspot, t)
            };
            let Some(path) = layer.path(point, hotspot, transform.motion_sample, index == 0) else {
                continue;
            };
            let mut style = layer.from.interpolate(layer.to, tc);
            if dot > 0.0 {
                let target = if index == 0 {
                    Style::dot(dot_colors, dot_inversion(from, to, tc))
                } else {
                    Style::default()
                };
                style = style.interpolate(target, dot);
            }
            style.draw(
                pixmap,
                invert_mask.as_deref_mut(),
                &path,
                transform,
                xf,
                dirty_2x,
            );
        }
    }
}

/// Appearance of a single fill or stroke. Invert is a fraction of its visible coverage.
#[derive(Clone, Copy, Debug, Default)]
struct Ink {
    rgb: [u8; 3],
    alpha: f32,
    invert: f32,
    invert_rgb: [u8; 3],
}

impl Ink {
    fn interpolate(self, other: Self, t: f32) -> Self {
        let left = self.alpha * (1.0 - t);
        let right = other.alpha * t;
        let alpha = left + right;
        if alpha <= 0.0 {
            return Self::default();
        }
        let mix = |a: [u8; 3], b: [u8; 3], weight: f32| {
            std::array::from_fn(|i| {
                let a = f32::from(a[i]);
                (a + (f32::from(b[i]) - a) * weight).round() as u8
            })
        };
        // Windows subtracts mask RGB before adding the inverted background. Only
        // the inverted endpoint's color should be removed during a crossfade.
        let masked = left * self.invert + right * other.invert;
        let invert_rgb = if masked > 0.0 {
            mix(
                self.invert_rgb,
                other.invert_rgb,
                right * other.invert / masked,
            )
        } else {
            [0; 3]
        };
        Self {
            rgb: mix(self.rgb, other.rgb, right / alpha),
            alpha,
            invert: masked / alpha,
            invert_rgb,
        }
    }

    fn draw(
        self,
        pixmap: &mut Pixmap,
        mask: Option<&mut Pixmap>,
        opacity: f32,
        hue: f32,
        draw: impl Fn(&mut Pixmap, &Paint),
    ) {
        let alpha = (self.alpha * opacity * 255.0).round() as u8;
        if alpha == 0 {
            return;
        }
        let [r, g, b] = shift_hue(self.rgb, hue);
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, alpha);
        draw(pixmap, &paint);
        let Some(mask) = mask else { return };
        // Mask = previous * (1 - coverage) + source * invert. Partial inversion
        // needs both operations, including at antialiased edges.
        if self.invert < 1.0 {
            paint.blend_mode = tiny_skia::BlendMode::DestinationOut;
            draw(mask, &paint);
            if self.invert <= 0.0 {
                return;
            }
            paint.blend_mode = tiny_skia::BlendMode::Plus;
            let [r, g, b] = shift_hue(self.invert_rgb, hue);
            paint.set_color_rgba8(r, g, b, (f32::from(alpha) * self.invert).round() as u8);
        }
        draw(mask, &paint);
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Style {
    fill: Ink,
    stroke: Ink,
    width: f32,
    dash: Option<cursor_core::PackDash>,
}

// Motion v2 morphs the first paint layer into the dot. Preserve that layer's
// fill and outline coverage through both the transition and the cached endpoint.
fn dot_inversion(from: &PackCursor, to: &PackCursor, t: f32) -> [f32; 2] {
    let coverage = |cursor: &PackCursor| {
        let tag = cursor.shapes.first().map(|s| s.invert).unwrap_or_default();
        [
            f32::from(tag.inverts_fill()),
            f32::from(tag.inverts_stroke()),
        ]
    };
    let a = coverage(from);
    let b = coverage(to);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}

impl Style {
    fn resolve(renderer: &RigVectorRenderer, shape: &PackShape, palette: &PackPalette) -> Self {
        let ink = |color: &ColorRef, invert: bool| {
            let rgb = renderer.resolve_color(color, palette, shape.recolorable);
            Ink {
                rgb,
                alpha: shape.opacity.clamp(0.0, 1.0),
                invert: f32::from(invert),
                invert_rgb: rgb,
            }
        };
        Self {
            fill: shape
                .fill
                .as_ref()
                .map(|c| ink(c, shape.invert.inverts_fill()))
                .unwrap_or_default(),
            stroke: shape
                .stroke
                .as_ref()
                .filter(|_| shape.stroke_width > 0.0)
                .map(|c| ink(c, shape.invert.inverts_stroke()))
                .unwrap_or_default(),
            width: shape.stroke_width,
            dash: shape.dash,
        }
    }

    fn dot((fill, edge): ([u8; 3], [u8; 3]), invert: [f32; 2]) -> Self {
        let ink = |rgb, invert| Ink {
            rgb,
            alpha: 1.0,
            invert,
            invert_rgb: rgb,
        };
        Self {
            fill: ink(fill, invert[0]),
            stroke: ink(edge, invert[1]),
            width: 1.25,
            dash: None,
        }
    }

    fn interpolate(self, other: Self, t: f32) -> Self {
        let (width, dash) = if self.stroke.alpha == 0.0 {
            (other.width, other.dash)
        } else if other.stroke.alpha == 0.0 {
            (self.width, self.dash)
        } else {
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            // Treat solid as a zero-gap dash with the same cycle length and phase.
            let dash = self.dash.or(other.dash).map(|cycle| {
                let solid = cursor_core::PackDash {
                    on: cycle.on + cycle.off,
                    off: 0.0,
                    ..cycle
                };
                let a = self.dash.unwrap_or(solid);
                let b = other.dash.unwrap_or(solid);
                cursor_core::PackDash {
                    on: lerp(a.on, b.on),
                    off: lerp(a.off, b.off),
                    period_sec: lerp(a.period_sec, b.period_sec),
                }
            });
            (lerp(self.width, other.width), dash)
        };
        Self {
            fill: self.fill.interpolate(other.fill, t),
            stroke: self.stroke.interpolate(other.stroke, t),
            width,
            dash,
        }
    }

    fn draw(
        self,
        pixmap: &mut Pixmap,
        mut mask: Option<&mut Pixmap>,
        path: &tiny_skia::Path,
        transform: &FrameTransform,
        xf: Transform,
        dirty: &mut Option<[f32; 4]>,
    ) {
        let hue = transform.motion_sample.hue_shift_deg;
        let width = self.width * transform.motion_sample.stroke_scale.min(8.0);
        let pad = width * xf.sx.abs().max(xf.sy.abs()) * 0.5 + 4.0;
        expand_transformed_bounds(dirty, path.bounds(), xf, pad);
        let opacity =
            transform.opacity * transform.motion_sample.opacity * transform.center_sample.opacity;
        self.fill.draw(
            pixmap,
            mask.as_deref_mut(),
            opacity,
            hue,
            |target, paint| {
                target.fill_path(path, paint, FillRule::Winding, xf, None);
            },
        );
        if self.stroke.alpha > 0.0 && width > 0.0 {
            let dash = self.dash.and_then(|d| {
                let total = d.on + d.off;
                let u = (transform.time_sec as f32 / d.period_sec.max(0.1)).rem_euclid(1.0);
                StrokeDash::new(vec![d.on, d.off], u * total)
            });
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                dash,
                ..Default::default()
            };
            self.stroke
                .draw(pixmap, mask, opacity, hue, |target, paint| {
                    target.stroke_path(path, paint, &stroke, xf, None);
                });
        }
    }
}

// Rotate HSV hue, preserving the original black level and chroma.
fn shift_hue(rgb: [u8; 3], degrees: f32) -> [u8; 3] {
    if degrees == 0.0 {
        return rgb;
    }
    let [r, g, b] = rgb.map(f32::from);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = max - min;
    if chroma == 0.0 {
        return rgb;
    }
    let sector = if max == r {
        (g - b) / chroma
    } else if max == g {
        2.0 + (b - r) / chroma
    } else {
        4.0 + (r - g) / chroma
    };
    let h = (sector + degrees / 60.0).rem_euclid(6.0);
    let x = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let shifted = match h as u8 {
        0 => [chroma, x, 0.0],
        1 => [x, chroma, 0.0],
        2 => [0.0, chroma, x],
        3 => [0.0, x, chroma],
        4 => [x, 0.0, chroma],
        _ => [chroma, 0.0, x],
    };
    shifted.map(|v| (v + min).round() as u8)
}

/// Only the color surface is passed to this layer, never the inversion mask.
fn draw_clicks(
    target: &mut Pixmap,
    transform: &FrameTransform,
    color: [u8; 3],
    center: Vec2,
    size: f32,
    density: f32,
    dirty: &mut Option<[f32; 4]>,
) {
    let [r, g, b] = shift_hue(color, transform.motion_sample.hue_shift_deg);
    let xf = Transform::identity();
    let mut paint = Paint::default();
    for click in transform.clicks {
        let origin = center + click.offset * density;
        let u = click.progress.clamp(0.0, 1.0);
        let radius = (3.0 + 19.0 * u * (2.0 - u)) * size;
        let alpha = |value: f32| (255.0 * transform.opacity * value).round() as u8;
        if click.ripple > 0.0 {
            if let Some(path) = PathBuilder::from_circle(origin.x, origin.y, radius) {
                paint.set_color_rgba8(r, g, b, alpha(click.ripple));
                let stroke = Stroke {
                    width: size * (1.8 - u),
                    ..Default::default()
                };
                target.stroke_path(&path, &paint, &stroke, xf, None);
                expand_transformed_bounds(dirty, path.bounds(), xf, stroke.width + 1.0);
            }
        }
        if click.particles > 0.0 {
            // One batched path per button. Positions depend only on playback time.
            let mut sparks = PathBuilder::new();
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::FRAC_PI_4 + 0.24;
                let distance = radius * if i % 2 == 0 { 1.23 } else { 0.78 };
                let p = origin + Vec2::from_angle(angle) * distance;
                sparks.push_circle(p.x, p.y, size * (1.45 - u));
            }
            if let Some(path) = sparks.finish() {
                paint.set_color_rgba8(r, g, b, alpha(click.particles));
                target.fill_path(&path, &paint, FillRule::Winding, xf, None);
                expand_transformed_bounds(dirty, path.bounds(), xf, 1.0);
            }
        }
    }
}

fn emitter_hash(seed: u32, index: u32, salt: u32) -> f32 {
    let mut x = seed ^ index.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x as f32) / (u32::MAX as f32)
}

fn build_overlay_subpath(
    spec: &cursor_core::OverlayPathSpec,
    origin: Vec2,
    rotation_rad: f32,
    size: f32,
    t_start: f32,
    t_end: f32,
) -> Option<tiny_skia::Path> {
    if t_end <= t_start + 1e-4 {
        return None;
    }
    let mut builder = PathBuilder::new();
    match spec.shape {
        OverlayShape::Arc {
            radius,
            start_deg,
            sweep_deg,
            squash_y,
            tilt_deg,
        } => {
            let span_deg = (sweep_deg * (t_end - t_start)).abs();
            let steps = if let Some(w) = spec.wave {
                let wave_steps =
                    ((w.frequency * (t_end - t_start) * 10.0).ceil() as usize).clamp(16, 72);
                let arc_steps = ((span_deg / 360.0) * 64.0).ceil() as usize;
                wave_steps.max(arc_steps).clamp(16, 72)
            } else {
                (((span_deg / 360.0) * 48.0).ceil() as usize).clamp(6, 48)
            };
            let tilt = tilt_deg.to_radians() + rotation_rad;
            let (sin_t, cos_t) = tilt.sin_cos();
            let r_base = radius * size;
            for i in 0..=steps {
                let frac = i as f32 / steps as f32;
                let t = t_start + (t_end - t_start) * frac;
                let wave_off = spec.wave.map_or(0.0, |w| w.sample(t) * size);
                let theta = (start_deg + sweep_deg * t).to_radians();
                let (s, c) = theta.sin_cos();
                let r = (r_base + wave_off).max(0.5);
                let ex = c * r;
                let ey = s * r * squash_y;
                let px = origin.x + ex * cos_t - ey * sin_t;
                let py = origin.y + ex * sin_t + ey * cos_t;
                if i == 0 {
                    builder.move_to(px, py);
                } else {
                    builder.line_to(px, py);
                }
            }
        }
        OverlayShape::Line { from, to } => {
            let rot = Vec2::from_angle(rotation_rad);
            let f = rot.rotate(Vec2::new(from[0], from[1])) * size;
            let t = rot.rotate(Vec2::new(to[0], to[1])) * size;
            let p0 = origin + f;
            let p1 = origin + t;
            let delta = p1 - p0;
            let len = delta.length();
            if len < 1e-3 {
                return None;
            }
            let normal = Vec2::new(-delta.y / len, delta.x / len);
            let steps = if let Some(w) = spec.wave {
                ((w.frequency * (t_end - t_start) * 10.0).ceil() as usize).clamp(16, 36)
            } else {
                1
            };
            for i in 0..=steps {
                let frac = i as f32 / steps as f32;
                let t = t_start + (t_end - t_start) * frac;
                let wave_off = spec.wave.map_or(0.0, |w| w.sample(t) * size);
                let p = p0 + delta * t + normal * wave_off;
                if i == 0 {
                    builder.move_to(p.x, p.y);
                } else {
                    builder.line_to(p.x, p.y);
                }
            }
        }
    }
    builder.finish()
}

fn resolve_overlay_spec<'a>(
    spec: &'a cursor_core::OverlayPathSpec,
    local_u: f32,
) -> std::borrow::Cow<'a, cursor_core::OverlayPathSpec> {
    use cursor_core::{OverlayChannel, OverlayShape};
    let has_geom_or_wave = spec.tracks.keys().any(|ch| {
        matches!(
            ch,
            OverlayChannel::Radius
                | OverlayChannel::StartDeg
                | OverlayChannel::SweepDeg
                | OverlayChannel::SquashY
                | OverlayChannel::TiltDeg
                | OverlayChannel::FromX
                | OverlayChannel::FromY
                | OverlayChannel::ToX
                | OverlayChannel::ToY
                | OverlayChannel::WaveBase
                | OverlayChannel::WaveAmplitude
                | OverlayChannel::WaveFrequency
                | OverlayChannel::WavePhase
                | OverlayChannel::WaveDecay
        )
    });
    if !has_geom_or_wave {
        return std::borrow::Cow::Borrowed(spec);
    }
    let mut eff = spec.clone();
    match &mut eff.shape {
        OverlayShape::Arc {
            radius,
            start_deg,
            sweep_deg,
            squash_y,
            tilt_deg,
        } => {
            if let Some(v) = spec.sample_channel(OverlayChannel::Radius, local_u) {
                *radius = v.clamp(1.0, 160.0);
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::StartDeg, local_u) {
                *start_deg = v;
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::SweepDeg, local_u) {
                *sweep_deg = v;
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::SquashY, local_u) {
                *squash_y = v.clamp(0.05, 2.0);
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::TiltDeg, local_u) {
                *tilt_deg = v;
            }
        }
        OverlayShape::Line { from, to } => {
            if let Some(v) = spec.sample_channel(OverlayChannel::FromX, local_u) {
                from[0] = v;
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::FromY, local_u) {
                from[1] = v;
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::ToX, local_u) {
                to[0] = v;
            }
            if let Some(v) = spec.sample_channel(OverlayChannel::ToY, local_u) {
                to[1] = v;
            }
        }
    }
    if let Some(wave) = &mut eff.wave {
        if let Some(v) = spec.sample_channel(OverlayChannel::WaveBase, local_u) {
            wave.base = v;
        }
        if let Some(v) = spec.sample_channel(OverlayChannel::WaveAmplitude, local_u) {
            wave.amplitude = v;
        }
        if let Some(v) = spec.sample_channel(OverlayChannel::WaveFrequency, local_u) {
            wave.frequency = v.max(0.0);
        }
        if let Some(v) = spec.sample_channel(OverlayChannel::WavePhase, local_u) {
            wave.phase = v;
        }
        if let Some(v) = spec.sample_channel(OverlayChannel::WaveDecay, local_u) {
            wave.decay = v.max(0.0);
        }
    }
    std::borrow::Cow::Owned(eff)
}

#[allow(clippy::too_many_arguments)]
fn draw_overlays_and_emitters(
    target: &mut Pixmap,
    transform: &FrameTransform,
    layer: OverlayLayer,
    color: [u8; 3],
    center: Vec2,
    visual_center_offset: Vec2,
    local_rotation_rad: f32,
    velocity_angle: Option<f32>,
    size: f32,
    density: f32,
    dirty: &mut Option<[f32; 4]>,
) {
    let base_hue = transform.motion_sample.hue_shift_deg;
    let xf = Transform::identity();
    let mut paint = Paint::default();

    for overlay in transform.overlays {
        if overlay.spec.layer != layer {
            continue;
        }
        let Some(local_u) = window_progress_with_outside(
            overlay.spec.window,
            overlay.progress,
            overlay.spec.window_outside,
        ) else {
            continue;
        };
        let layer_opacity = overlay
            .spec
            .sample_channel(OverlayChannel::Opacity, local_u)
            .map_or(1.0, |v| v.clamp(0.0, 1.0));
        let effective_opacity = overlay.opacity * layer_opacity;
        if effective_opacity <= 0.001 {
            continue;
        }
        let sign = if overlay.sign < 0.0 { -1.0 } else { 1.0 };
        let base_rot = match overlay.spec.space {
            OverlaySpace::Local => local_rotation_rad,
            OverlaySpace::Velocity => velocity_angle.unwrap_or(local_rotation_rad),
            OverlaySpace::World | OverlaySpace::Cursor => 0.0,
        };
        let lt = overlay.spec.transform;
        let dyn_tx = overlay
            .spec
            .sample_channel(OverlayChannel::TranslateX, local_u)
            .unwrap_or(0.0);
        let dyn_ty = overlay
            .spec
            .sample_channel(OverlayChannel::TranslateY, local_u)
            .unwrap_or(0.0);
        let dyn_rot = overlay
            .spec
            .sample_channel(OverlayChannel::RotateDeg, local_u)
            .unwrap_or(0.0);
        let dyn_scale = overlay
            .spec
            .sample_channel(OverlayChannel::Scale, local_u)
            .map_or(1.0, |v| v.clamp(0.05, 8.0));
        let rotation_rad = base_rot + (lt.rotate_deg + dyn_rot).to_radians() * sign;
        let draw_size = size * lt.scale * dyn_scale;
        let world_off = if overlay.spec.space == OverlaySpace::World {
            overlay.offset * density
        } else {
            Vec2::ZERO
        };
        let anchor_off = if overlay.spec.anchor == MotionPivot::VisualCenter {
            visual_center_offset * size
        } else {
            Vec2::ZERO
        };
        let spec_off = Vec2::new(
            overlay.spec.offset[0] + lt.translate[0] + dyn_tx,
            overlay.spec.offset[1] + lt.translate[1] + dyn_ty,
        ) * size;
        let spec_off = if base_rot.abs() > 1e-5 {
            Vec2::from_angle(base_rot).rotate(spec_off)
        } else {
            spec_off
        };
        let origin = center + world_off + anchor_off + spec_off;
        let line_cap = match overlay.spec.cap {
            OverlayCap::Round => LineCap::Round,
            OverlayCap::Butt => LineCap::Butt,
            OverlayCap::Square => LineCap::Square,
        };
        let stroke_scale = overlay
            .spec
            .sample_channel(OverlayChannel::StrokeScale, local_u)
            .map_or(1.0, |v| v.clamp(0.05, 8.0));
        let stroke = Stroke {
            width: (overlay.spec.stroke_width * stroke_scale * size).max(0.5),
            line_cap,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let dyn_hue = overlay
            .spec
            .sample_channel(OverlayChannel::HueShiftDeg, local_u)
            .unwrap_or(0.0);
        let [or, og, ob] = shift_hue(overlay.spec.color.unwrap_or(color), base_hue + dyn_hue);
        paint.blend_mode = match overlay.spec.blend_mode {
            OverlayBlendMode::Normal => tiny_skia::BlendMode::SourceOver,
            OverlayBlendMode::Screen => tiny_skia::BlendMode::Screen,
            OverlayBlendMode::Add => tiny_skia::BlendMode::Plus,
        };
        let mut spec_eff = resolve_overlay_spec(&overlay.spec, local_u);
        if sign < 0.0 {
            if let OverlayShape::Arc { sweep_deg, .. } = &mut spec_eff.to_mut().shape {
                if sweep_deg.abs() < 359.5 {
                    *sweep_deg = -*sweep_deg;
                }
            }
        }
        let t_start = overlay
            .spec
            .sample_channel(OverlayChannel::TrimStart, local_u)
            .unwrap_or(overlay.spec.trim_start)
            .clamp(0.0, 1.0);
        let t_end = overlay
            .spec
            .sample_channel(OverlayChannel::TrimEnd, local_u)
            .unwrap_or(overlay.spec.trim_end)
            .clamp(t_start, 1.0);
        let track_opacity = overlay
            .spec
            .sample_channel(OverlayChannel::TrackOpacity, local_u)
            .unwrap_or(overlay.spec.track_opacity)
            .clamp(0.0, 1.0);
        if track_opacity > 0.001 {
            if let Some(path) =
                build_overlay_subpath(&spec_eff, origin, rotation_rad, draw_size, t_start, t_end)
            {
                let alpha = (255.0 * transform.opacity * effective_opacity * track_opacity)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                paint.set_color_rgba8(or, og, ob, alpha);
                target.stroke_path(&path, &paint, &stroke, xf, None);
                expand_transformed_bounds(dirty, path.bounds(), xf, stroke.width + 1.0);
            }
        }
        let effective_progress = overlay
            .spec
            .sample_channel(OverlayChannel::Progress, local_u)
            .unwrap_or(overlay.overlay_progress)
            .clamp(0.0, 1.0);
        let cur_end = t_start + (t_end - t_start) * effective_progress;
        if cur_end > t_start + 1e-4 {
            if let Some(path) =
                build_overlay_subpath(&spec_eff, origin, rotation_rad, draw_size, t_start, cur_end)
            {
                let alpha = (255.0 * transform.opacity * effective_opacity)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                paint.set_color_rgba8(or, og, ob, alpha);
                target.stroke_path(&path, &paint, &stroke, xf, None);
                expand_transformed_bounds(dirty, path.bounds(), xf, stroke.width + 1.0);
            }
        }
    }

    for emitter in transform.emitters {
        if emitter.spec.layer != layer {
            continue;
        }
        let Some(u) = window_progress_with_outside(
            emitter.spec.window,
            emitter.progress,
            emitter.spec.window_outside,
        ) else {
            continue;
        };
        let em_opacity = emitter
            .spec
            .sample_channel(EmitterChannel::Opacity, u)
            .map_or(1.0, |v| v.clamp(0.0, 1.0));
        let effective_opacity = emitter.opacity * em_opacity;
        if effective_opacity <= 0.001 {
            continue;
        }
        let em_hue = emitter
            .spec
            .sample_channel(EmitterChannel::HueShiftDeg, u)
            .unwrap_or(0.0);
        let [er, eg, eb] = shift_hue(emitter.spec.color.unwrap_or(color), base_hue + em_hue);
        paint.blend_mode = match emitter.spec.blend_mode {
            OverlayBlendMode::Normal => tiny_skia::BlendMode::SourceOver,
            OverlayBlendMode::Screen => tiny_skia::BlendMode::Screen,
            OverlayBlendMode::Add => tiny_skia::BlendMode::Plus,
        };
        let sign = if emitter.sign < 0.0 { -1.0 } else { 1.0 };
        let base_rot = match emitter.spec.space {
            OverlaySpace::Local => local_rotation_rad,
            OverlaySpace::Velocity => velocity_angle.unwrap_or(local_rotation_rad),
            OverlaySpace::World | OverlaySpace::Cursor => 0.0,
        };
        let lt = emitter.spec.transform;
        let dyn_tx = emitter
            .spec
            .sample_channel(EmitterChannel::TranslateX, u)
            .unwrap_or(0.0);
        let dyn_ty = emitter
            .spec
            .sample_channel(EmitterChannel::TranslateY, u)
            .unwrap_or(0.0);
        let dyn_rot = emitter
            .spec
            .sample_channel(EmitterChannel::RotateDeg, u)
            .unwrap_or(0.0);
        let dyn_scale = emitter
            .spec
            .sample_channel(EmitterChannel::Scale, u)
            .map_or(1.0, |v| v.clamp(0.05, 8.0));
        let rotation_rad = base_rot + (lt.rotate_deg + dyn_rot).to_radians() * sign;
        let draw_size = size * lt.scale * dyn_scale;
        let world_off = if emitter.spec.space == OverlaySpace::World {
            emitter.offset * density
        } else {
            Vec2::ZERO
        };
        let anchor_off = if emitter.spec.anchor == MotionPivot::VisualCenter {
            visual_center_offset * size
        } else {
            Vec2::ZERO
        };
        let spec_off = Vec2::new(
            emitter.spec.offset[0] + lt.translate[0] + dyn_tx,
            emitter.spec.offset[1] + lt.translate[1] + dyn_ty,
        ) * size;
        let spec_off = if base_rot.abs() > 1e-5 {
            Vec2::from_angle(base_rot).rotate(spec_off)
        } else {
            spec_off
        };
        let origin = center + world_off + anchor_off + spec_off;
        let alpha = (255.0 * transform.opacity * effective_opacity)
            .round()
            .clamp(0.0, 255.0) as u8;
        paint.set_color_rgba8(er, eg, eb, alpha);
        let base_angle = emitter
            .spec
            .sample_channel(EmitterChannel::AngleDeg, u)
            .unwrap_or(emitter.spec.angle_deg);
        let spread = emitter
            .spec
            .sample_channel(EmitterChannel::SpreadDeg, u)
            .unwrap_or(emitter.spec.spread_deg)
            .clamp(0.0, 360.0);
        let speed_scale = emitter
            .spec
            .sample_channel(EmitterChannel::SpeedScale, u)
            .map_or(1.0, |v| v.clamp(0.05, 8.0));
        let size_scale = emitter
            .spec
            .sample_channel(EmitterChannel::SizeScale, u)
            .map_or(1.0, |v| v.clamp(0.05, 8.0));
        let gravity_y = emitter
            .spec
            .sample_channel(EmitterChannel::GravityY, u)
            .unwrap_or(emitter.spec.gravity_y);
        let half_spread = spread * 0.5;
        let stagger = emitter.spec.life_stagger.clamp(0.0, 0.95);
        let life_span = (1.0 - stagger).max(0.05);
        let mut builder = PathBuilder::new();
        for i in 0..emitter.spec.count as u32 {
            let (h_ang, h_spd, pu, env) = if let Some(loop_t) = emitter.loop_time {
                let phase = emitter_hash(emitter.spec.seed, i, 3);
                let raw = loop_t.max(0.0) + phase;
                let generation = raw.floor() as u32;
                let pu = raw.fract();
                let env = (pu * 5.0).min(1.0) * ((1.0 - pu) * 4.0).min(1.0);
                if env <= 0.02 {
                    continue;
                }
                let p_seed = emitter
                    .spec
                    .seed
                    .wrapping_add(generation.wrapping_mul(0x9e37_79b9));
                (
                    emitter_hash(p_seed, i, 1),
                    emitter_hash(p_seed, i, 2),
                    pu,
                    env,
                )
            } else {
                let pu = if stagger > 0.0 {
                    let delay = emitter_hash(emitter.spec.seed, i, 3) * stagger;
                    if u < delay || u > delay + life_span {
                        continue;
                    }
                    ((u - delay) / life_span).clamp(0.0, 1.0)
                } else {
                    u
                };
                (
                    emitter_hash(emitter.spec.seed, i, 1),
                    emitter_hash(emitter.spec.seed, i, 2),
                    pu,
                    1.0,
                )
            };
            let angle = (base_angle - half_spread + h_ang * spread).to_radians() + rotation_rad;
            let dir = Vec2::from_angle(angle);
            let speed = (emitter.spec.speed_min
                + (emitter.spec.speed_max - emitter.spec.speed_min) * h_spd)
                * speed_scale;
            let p = origin
                + dir * (speed * pu * draw_size)
                + Vec2::new(0.0, 0.5 * gravity_y * pu * pu * draw_size);
            let sz = (emitter.spec.size_start
                + (emitter.spec.size_end - emitter.spec.size_start) * pu)
                .max(0.2)
                * size_scale
                * draw_size
                * env;
            match emitter.spec.shape {
                EmitterShape::Circle => {
                    builder.push_circle(p.x, p.y, sz);
                }
                EmitterShape::Square => {
                    if let Some(rect) =
                        tiny_skia::Rect::from_xywh(p.x - sz, p.y - sz, sz * 2.0, sz * 2.0)
                    {
                        builder.push_rect(rect);
                    }
                }
                EmitterShape::Star => {
                    let inner = sz * 0.35;
                    for k in 0..8 {
                        let a = k as f32 * std::f32::consts::FRAC_PI_4 + angle;
                        let rad = if k % 2 == 0 { sz * 1.4 } else { inner };
                        let sp = p + Vec2::from_angle(a) * rad;
                        if k == 0 {
                            builder.move_to(sp.x, sp.y);
                        } else {
                            builder.line_to(sp.x, sp.y);
                        }
                    }
                    builder.close();
                }
                EmitterShape::Line => {
                    let perp = Vec2::new(-dir.y, dir.x) * (sz * 0.35);
                    let tail = p - dir * (sz * 2.2);
                    let head = p + dir * (sz * 2.2);
                    builder.move_to(tail.x + perp.x, tail.y + perp.y);
                    builder.line_to(head.x + perp.x, head.y + perp.y);
                    builder.line_to(head.x - perp.x, head.y - perp.y);
                    builder.line_to(tail.x - perp.x, tail.y - perp.y);
                    builder.close();
                }
            }
        }
        if let Some(path) = builder.finish() {
            target.fill_path(&path, &paint, FillRule::Winding, xf, None);
            expand_transformed_bounds(dirty, path.bounds(), xf, 1.5);
        }
    }
}

/// Draw into the cleared background. Max coverage keeps overlapping joins and
/// nearby samples from forming brighter beads at high polling rates.
fn draw_trail(
    target: &mut Pixmap,
    transform: &FrameTransform,
    color: [u8; 3],
    base_scale: f32,
    output_scale: f32,
    ssaa: f32,
    dirty: &mut Option<[f32; 4]>,
) {
    let size = Vec2::new(target.width() as f32, target.height() as f32);
    let center = size * 0.5;
    let hotspot = center + transform.hotspot * output_scale * ssaa;
    let stride = target.width() as usize;
    let pixels = target.data_mut();
    let opacity = transform.opacity * transform.motion_sample.opacity;
    for pair in transform.trail.windows(2) {
        let (head, tail) = (pair[0], pair[1]);
        let a = hotspot + head.offset * output_scale * ssaa;
        let b = hotspot + tail.offset * output_scale * ssaa;
        let delta = b - a;
        let len_sq = delta.length_squared().max(0.001);
        let pad = Vec2::splat(head.radius.max(tail.radius) * base_scale * ssaa + 1.0);
        let min = (a.min(b) - pad).floor().max(Vec2::ZERO);
        let max = (a.max(b) + pad).ceil().min(size);
        let Some(bounds) = tiny_skia::Rect::from_ltrb(min.x, min.y, max.x, max.y) else {
            continue;
        };
        expand_transformed_bounds(dirty, bounds, Transform::identity(), 0.0);
        // Four horizontally adjacent samples share a row and a segment. Preserve
        // the scalar evaluation order, including the gradient beyond the cap.
        use glam::Vec4;
        let xs = Vec4::new(0.5, 1.5, 2.5, 3.5);
        let dx = Vec4::splat(delta.x);
        let dy = Vec4::splat(delta.y);
        let can_fade = head.radius < tail.radius
            || min.x < 24.0 * ssaa
            || min.y < 24.0 * ssaa
            || max.x > size.x - 24.0 * ssaa
            || max.y > size.y - 24.0 * ssaa;
        for y in min.y as usize..max.y as usize {
            let row =
                &mut pixels[(y * stride + min.x as usize) * 4..(y * stride + max.x as usize) * 4];
            let ry = Vec4::splat(y as f32 + 0.5 - a.y);
            for (i, block) in row.chunks_mut(16).enumerate() {
                let rx = Vec4::splat(min.x + (i * 4) as f32) + xs - Vec4::splat(a.x);
                let fade_u = ((rx * dx + ry * dy) / len_sq).max(Vec4::ZERO);
                let u = fade_u.min(Vec4::ONE);
                let radius = (Vec4::splat(head.radius) + fade_u * (tail.radius - head.radius))
                    * base_scale
                    * ssaa;
                let ex = rx - dx * u;
                let ey = ry - dy * u;
                let distance = Vec4::from_array((ex * ex + ey * ey).to_array().map(f32::sqrt));
                let coverage = (radius + Vec4::splat(0.5) - distance).clamp(Vec4::ZERO, Vec4::ONE);
                let mut fade = Vec4::splat(head.opacity) + fade_u * (tail.opacity - head.opacity);
                if can_fade {
                    let cx = Vec4::splat(center.x);
                    let cy = Vec4::splat(center.y);
                    let edge_x = cx - (Vec4::splat(a.x) + dx * u - cx).abs();
                    let edge_y = cy - (Vec4::splat(a.y) + dy * u - cy).abs();
                    fade *= ((edge_x.min(edge_y) - radius) / (24.0 * ssaa))
                        .clamp(Vec4::ZERO, Vec4::ONE);
                }
                let alphas = (coverage * fade * opacity * 255.0).to_array();
                for (p, value) in block.chunks_exact_mut(4).zip(alphas) {
                    if value <= f32::from(p[3]) {
                        continue;
                    }
                    let alpha = value.round() as u8;
                    let rgb = color.map(|v| ((v as u16 * alpha as u16 + 127) / 255) as u8);
                    p.copy_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
                }
            }
        }
    }
}

fn expand_transformed_bounds(
    acc: &mut Option<[f32; 4]>,
    bounds: tiny_skia::Rect,
    xf: Transform,
    pad: f32,
) {
    let corners = [
        (bounds.left(), bounds.top()),
        (bounds.right(), bounds.top()),
        (bounds.left(), bounds.bottom()),
        (bounds.right(), bounds.bottom()),
    ];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (x, y) in corners {
        let tx = xf.sx * x + xf.kx * y + xf.tx;
        let ty = xf.ky * x + xf.sy * y + xf.ty;
        min_x = min_x.min(tx);
        min_y = min_y.min(ty);
        max_x = max_x.max(tx);
        max_y = max_y.max(ty);
    }
    let next = [min_x - pad, min_y - pad, max_x + pad, max_y + pad];
    *acc = Some(match *acc {
        Some(prev) => [
            prev[0].min(next[0]),
            prev[1].min(next[1]),
            prev[2].max(next[2]),
            prev[3].max(next[3]),
        ],
        None => next,
    });
}

fn clear_rect_transparent(pixmap: &mut Pixmap, rect: (u32, u32, u32, u32)) {
    let w = pixmap.width();
    let h = pixmap.height();
    let (x0, y0, x1, y1) = (rect.0.min(w), rect.1.min(h), rect.2.min(w), rect.3.min(h));
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let data = pixmap.data_mut();
    let row_bytes = (w as usize) * 4;
    let start_x = (x0 as usize) * 4;
    let end_x = (x1 as usize) * 4;
    for y in y0..y1 {
        let base = (y as usize) * row_bytes;
        data[base + start_x..base + end_x].fill(0);
    }
}

fn downsample_2x_box(src: &Pixmap, dst: &mut Pixmap, rect_1x: (u32, u32, u32, u32)) {
    let dw = dst.width();
    let dh = dst.height();
    let sw = src.width() as usize;
    let (x0, y0, x1, y1) = (
        rect_1x.0.min(dw),
        rect_1x.1.min(dh),
        rect_1x.2.min(dw),
        rect_1x.3.min(dh),
    );
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let src_data = src.data();
    let dst_data = dst.data_mut();
    let dst_stride = (dw as usize) * 4;
    let src_stride = sw * 4;
    for y in y0..y1 {
        let sy0 = (y as usize * 2) * src_stride;
        let sy1 = sy0 + src_stride;
        let dy = (y as usize) * dst_stride;
        for x in x0..x1 {
            let sx = (x as usize) * 8;
            let dx = dy + (x as usize) * 4;
            for c in 0..4 {
                let sum = src_data[sy0 + sx + c] as u32
                    + src_data[sy0 + sx + 4 + c] as u32
                    + src_data[sy1 + sx + c] as u32
                    + src_data[sy1 + sx + 4 + c] as u32;
                dst_data[dx + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
}

impl CursorRenderer for RigVectorRenderer {
    fn render_frame(
        &mut self,
        kind: CursorKind,
        transform: &FrameTransform,
    ) -> Result<(), RenderError> {
        // Screen-space effects borrow per-frame data and bypass the pose cache.
        // Only dashed shapes read time_sec; identical non-dashed poses are exact pixel matches.
        let time_sensitive = |k| {
            self.lookup_pack_cursor(k)
                .or_else(|| self.lookup_pack_cursor(CursorKind::Normal))
                .is_some_and(|(c, _)| {
                    if let Some(bmp) = &c.bitmap {
                        bmp.frames.len() > 1
                    } else {
                        c.shapes.iter().any(|s| s.dash.is_some())
                    }
                })
        };
        let key = (!transform.has_screen_effects()
            && transform.part_samples.is_empty()
            && transform.attachment_frames.is_empty()
            && self.active_attachments.is_empty())
        .then(|| {
            let mut pose: FrameTransform<'static> = FrameTransform {
                trail: &[],
                clicks: &[],
                overlays: &[],
                emitters: &[],
                part_samples: &[],
                attachment_frames: &[],
                ..*transform
            };
            if !time_sensitive(kind) && !transform.morph_from.is_some_and(time_sensitive) {
                pose.time_sec = 0.0;
            }
            (kind, pose)
        });
        if key.is_some() && self.last_pose == key {
            return Ok(());
        }
        self.last_pose = None;
        self.has_invert_mask = false;
        self.comet_bounds = None;
        if let Some(prev) = self.last_frame_rect.take() {
            clear_rect_transparent(&mut self.pixmap, prev);
        } else {
            self.pixmap.fill(Color::TRANSPARENT);
        }

        let lookup =
            |kind| Self::lookup_in_packs(&self.extra_packs, &self.default_pack, self.theme, kind);
        let Some((cursor, palette)) = lookup(kind).or_else(|| lookup(CursorKind::Normal)) else {
            return Ok(());
        };

        // Keep only the raster metadata. An animated bitmap can contain many encoded PNGs.
        let bitmap = cursor.bitmap.as_ref().map(|bmp| {
            let (frame_idx, frame_b64) = select_bitmap_frame(bmp, transform.time_sec);
            let cache_key = (kind, frame_idx);
            self.bitmap_cache
                .entry(cache_key)
                .or_insert_with(|| decode_bitmap_pixmap(frame_b64));
            (cache_key, cursor.hotspot, bmp.size, bmp.pixelated)
        });
        let use_ssaa = self.supersample_2x && (bitmap.is_none() || transform.has_screen_effects());
        let ssaa_scale = if use_ssaa { 2.0 } else { 1.0 };

        let mut target = if use_ssaa {
            let tw = self.pixmap.width().saturating_mul(2).max(2);
            let th = self.pixmap.height().saturating_mul(2).max(2);
            let mut ss = match self.ssaa_pixmap.take() {
                Some(p) if p.width() == tw && p.height() == th => p,
                _ => {
                    let p = Pixmap::new(tw, th).ok_or_else(|| {
                        RenderError::Backend("failed to allocate 2x ssaa pixmap".to_owned())
                    })?;
                    self.last_ssaa_rect = None;
                    p
                }
            };
            if let Some(prev) = self.last_ssaa_rect.take() {
                clear_rect_transparent(&mut ss, (prev.0 * 2, prev.1 * 2, prev.2 * 2, prev.3 * 2));
            }
            ss
        } else {
            std::mem::replace(
                &mut self.pixmap,
                Pixmap::new(1, 1).ok_or_else(|| RenderError::Backend("alloc".to_owned()))?,
            )
        };

        let mut dot_cache = self.dot_cache.take();
        let mut cached_invert_mask = self.invert_mask_pixmap.take();
        let previous_mask = self.mask_bounds;
        let mut dirty_bounds: Option<[f32; 4]> = None;

        let center = Vec2::new(target.width() as f32, target.height() as f32) * 0.5
            + transform.hotspot * self.output_scale.factor() * ssaa_scale;
        let scale = (transform.scale * self.raster_scale() * ssaa_scale).max(0.05);
        let (overlay_accent, _) = self.dot_colors(palette);
        let (visual_center_offset, local_rotation_rad) = {
            let rig = cursor.resolved_rig();
            let is_radial = cursor.is_radial(kind);
            let unified_angle = if is_radial {
                0.0
            } else if transform.angle_rad.abs() > 1e-6 {
                transform.angle_rad
            } else {
                transform.heading_angle + transform.scroll_angle
            };
            let pose = CursorPose::from_rig(rig, unified_angle);
            let motion_rot = (transform.motion_sample.rotate_deg
                + transform.center_sample.rotate_deg)
                .to_radians();
            let rest_axis_angle = if is_radial {
                0.0
            } else {
                let front = -rig.axis;
                front.y.atan2(front.x) + std::f32::consts::FRAC_PI_2
            };
            (
                pose.rotate_point(rig.center) - rig.hotspot,
                rest_axis_angle + unified_angle + motion_rot,
            )
        };
        if transform.has_screen_effects() {
            draw_trail(
                &mut target,
                transform,
                transform.trail_color.unwrap_or_else(|| {
                    shift_hue(overlay_accent, transform.motion_sample.hue_shift_deg)
                }),
                self.raster_scale(),
                self.output_scale.factor(),
                ssaa_scale,
                &mut dirty_bounds,
            );
            draw_clicks(
                &mut target,
                transform,
                overlay_accent,
                center,
                self.raster_scale() * ssaa_scale,
                self.output_scale.factor() * ssaa_scale,
                &mut dirty_bounds,
            );
            draw_overlays_and_emitters(
                &mut target,
                transform,
                OverlayLayer::Behind,
                overlay_accent,
                center,
                visual_center_offset,
                local_rotation_rad,
                transform.velocity_angle,
                self.raster_scale() * ssaa_scale,
                self.output_scale.factor() * ssaa_scale,
                &mut dirty_bounds,
            );
        }
        let source = transform
            .morph_from
            .filter(|&k| k != kind)
            .and_then(|k| self.lookup_pack_cursor(k).map(|(c, p)| (k, c, p)));
        let wants_invert = bitmap.is_none()
            && self.invert_mask_enabled
            && (cursor.shapes.iter().any(|s| !s.invert.is_none())
                || source.is_some_and(|(_, c, _)| c.shapes.iter().any(|s| !s.invert.is_none())));
        let mut mask_pix = if wants_invert {
            let tw = target.width();
            let th = target.height();
            let needs_alloc = cached_invert_mask
                .as_ref()
                .map_or(true, |m| m.width() != tw || m.height() != th);
            if needs_alloc {
                cached_invert_mask = Pixmap::new(tw, th);
            }
            if let Some(mut m) = cached_invert_mask.take() {
                if let Some([x0, y0, x1, y1]) = previous_mask {
                    let k = if use_ssaa { 2 } else { 1 };
                    clear_rect_transparent(&mut m, (x0 * k, y0 * k, x1 * k, y1 * k));
                } else {
                    m.fill(Color::TRANSPARENT);
                }
                Some(m)
            } else {
                None
            }
        } else {
            None
        };
        let parent_rig = cursor.resolved_rig();
        let parent_is_radial = cursor.is_radial(kind);
        self.draw_attachments_for_layer(
            &mut target,
            AttachmentLayer::Behind,
            parent_rig,
            parent_is_radial,
            center,
            scale,
            transform,
            &mut dirty_bounds,
        );
        let mut dot_bounds = None;
        if bitmap.is_some() {
            // Composite the original bitmap after downsampling the effects below.
        } else if transform.motion_sample.dot_morph >= 1.0 {
            let dot_scale = (transform.motion_sample.scale_uniform
                * transform.center_sample.scale_uniform)
                .max(0.25);
            let radius = transform.motion_sample.dot_radius * scale * dot_scale;
            if let Some(path) = PathBuilder::from_circle(center.x, center.y, radius) {
                let invert = if mask_pix.is_some() {
                    dot_inversion(
                        source.map_or(cursor, |(_, c, _)| c),
                        cursor,
                        transform.morph_t,
                    )
                } else {
                    [0.0; 2]
                };
                let stroke_width = 1.25 * scale * transform.motion_sample.stroke_scale.min(8.0);
                let (fill, edge) = self.dot_colors(palette);
                let fill = shift_hue(fill, transform.motion_sample.hue_shift_deg);
                let opacity = (transform.opacity
                    * transform.motion_sample.opacity
                    * transform.center_sample.opacity
                    * 255.0)
                    .round() as u8;
                let key = DotKey {
                    center,
                    radius,
                    stroke_width,
                    fill,
                    edge,
                    opacity,
                    invert,
                };
                if dot_cache.as_ref().map(|dot| dot.key) != Some(key) {
                    dot_cache = DotStamp::new(key, &path, target.width(), target.height());
                }
                if let Some(dot) = &dot_cache {
                    dot.draw(&mut target, mask_pix.as_mut());
                }
                for bounds in [&mut dirty_bounds, &mut dot_bounds] {
                    expand_transformed_bounds(
                        bounds,
                        path.bounds(),
                        Transform::identity(),
                        stroke_width * 0.5 + 2.0,
                    );
                }
            }
        } else if source.is_some() || transform.motion_sample.dot_morph > 0.0 {
            let (from_kind, from, from_palette) = source.unwrap_or((kind, cursor, palette));
            self.render_path_morph(
                &mut target,
                mask_pix.as_mut(),
                from,
                from_palette,
                cursor,
                palette,
                from_kind,
                kind,
                transform,
                ssaa_scale,
                &mut dirty_bounds,
            );
        } else {
            let [hx, hy] = cursor.hotspot;
            let xf = Transform::from_translate(-hx, -hy)
                .post_scale(scale, scale)
                .post_translate(center.x, center.y);
            self.draw_cursor_shapes(
                &mut target,
                mask_pix.as_mut(),
                cursor,
                palette,
                cursor.resolved_rig(),
                cursor.is_radial(kind),
                transform.rig_offsets,
                transform,
                xf,
                &mut dirty_bounds,
            );
        }

        self.draw_attachments_for_layer(
            &mut target,
            AttachmentLayer::Front,
            parent_rig,
            parent_is_radial,
            center,
            scale,
            transform,
            &mut dirty_bounds,
        );
        if !transform.overlays.is_empty() || !transform.emitters.is_empty() {
            draw_overlays_and_emitters(
                &mut target,
                transform,
                OverlayLayer::Front,
                overlay_accent,
                center,
                visual_center_offset,
                local_rotation_rad,
                transform.velocity_angle,
                self.raster_scale() * ssaa_scale,
                self.output_scale.factor() * ssaa_scale,
                &mut dirty_bounds,
            );
        }

        let (dw, dh) = if use_ssaa {
            (self.pixmap.width(), self.pixmap.height())
        } else {
            (target.width(), target.height())
        };
        self.dot_cache = dot_cache;
        let output_rect = |[x0, y0, x1, y1]: [f32; 4]| {
            [
                ((x0 / ssaa_scale).floor() as u32).min(dw),
                ((y0 / ssaa_scale).floor() as u32).min(dh),
                ((x1 / ssaa_scale).ceil() as u32).min(dw),
                ((y1 / ssaa_scale).ceil() as u32).min(dh),
            ]
        };
        let frame_rect = dirty_bounds.map(output_rect);
        if let (Some(frame), Some(dot)) = (frame_rect, dot_bounds.map(output_rect)) {
            self.comet_bounds = Some(CometBounds { frame, dot });
        }
        if let Some(m) = mask_pix {
            // The trailing pixels never enter the inversion mask. On ordinary
            // vector frames keep the original full-canvas fallback at 1x.
            let bounds = dot_bounds.map(output_rect);
            let [x0, y0, x1, y1] = bounds
                .or(if use_ssaa { frame_rect } else { None })
                .unwrap_or([0, 0, dw, dh]);
            let output = if use_ssaa {
                if self.downsampled_mask.is_none() {
                    self.downsampled_mask = Pixmap::new(dw, dh);
                }
                let out = self.downsampled_mask.as_mut().ok_or_else(|| {
                    RenderError::Backend("failed to allocate inversion mask".into())
                })?;
                if let Some([left, top, right, bottom]) = previous_mask {
                    clear_rect_transparent(out, (left, top, right, bottom));
                } else {
                    out.fill(Color::TRANSPARENT);
                }
                downsample_2x_box(&m, out, (x0, y0, x1, y1));
                out.data()
            } else {
                m.data()
            };
            self.has_invert_mask = (y0..y1).any(|y| {
                let row = y as usize * dw as usize;
                output[(row + x0 as usize) * 4..(row + x1 as usize) * 4]
                    .chunks_exact(4)
                    .any(|p| p[3] != 0)
            });
            self.mask_bounds = bounds;
            cached_invert_mask = Some(m);
        }
        self.invert_mask_pixmap = cached_invert_mask;
        if use_ssaa {
            if let Some([x0, y0, x1, y1]) = frame_rect {
                let rect = (x0, y0, x1, y1);
                downsample_2x_box(&target, &mut self.pixmap, rect);
                self.last_ssaa_rect = Some(rect);
            }
            self.ssaa_pixmap = Some(target);
        } else {
            self.pixmap = target;
        }
        self.last_frame_rect = Some(
            frame_rect
                .map(|[x0, y0, x1, y1]| (x0, y0, x1, y1))
                .unwrap_or((0, 0, 0, 0)),
        );
        // Optional bitmap compatibility path: draw directly at hotspot without vector deformation or recoloring.
        if let Some((cache_key, hotspot, size, pixelated)) = bitmap {
            self.last_frame_rect = None;
            let canvas_size = self.active_pack().canvas_size.max(1.0);
            if let Some(Some(src)) = self.bitmap_cache.get(&cache_key) {
                let logical_w = size.map(|s| s[0]).unwrap_or(canvas_size).max(1.0);
                let logical_h = size.map(|s| s[1]).unwrap_or(canvas_size).max(1.0);
                let sx = (logical_w * self.raster_scale()) / src.width().max(1) as f32;
                let sy = (logical_h * self.raster_scale()) / src.height().max(1) as f32;
                let cx = self.pixmap.width() as f32 * 0.5
                    + transform.hotspot.x * self.output_scale.factor();
                let cy = self.pixmap.height() as f32 * 0.5
                    + transform.hotspot.y * self.output_scale.factor();
                let tx = cx - hotspot[0] * self.raster_scale();
                let ty = cy - hotspot[1] * self.raster_scale();
                let xf = Transform::from_scale(sx, sy).post_translate(tx, ty);
                let paint = PixmapPaint {
                    opacity: (transform.opacity * transform.motion_sample.opacity).clamp(0.0, 1.0),
                    quality: if pixelated {
                        FilterQuality::Nearest
                    } else {
                        FilterQuality::Bilinear
                    },
                    ..PixmapPaint::default()
                };
                self.pixmap
                    .draw_pixmap(0, 0, src.as_ref(), &paint, xf, None);
            }
        }

        self.last_pose = key;
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/rig_renderer.rs"]
mod pack_invariant_tests;

fn select_bitmap_frame(bmp: &PackBitmap, time_sec: f64) -> (usize, &str) {
    if bmp.frames.is_empty() {
        return (0, &bmp.png_base64);
    }
    let total_ms: u64 = bmp
        .frames
        .iter()
        .map(|f| u64::from(f.duration_ms.max(16)))
        .sum();
    if total_ms == 0 {
        return (0, &bmp.frames[0].png_base64);
    }
    let now_ms = (time_sec.max(0.0) * 1000.0) as u64 % total_ms;
    let mut acc = 0u64;
    for (idx, frame) in bmp.frames.iter().enumerate() {
        acc += u64::from(frame.duration_ms.max(16));
        if now_ms < acc {
            return (idx, &frame.png_base64);
        }
    }
    (0, &bmp.frames[0].png_base64)
}

fn decode_bitmap_pixmap(b64: &str) -> Option<Pixmap> {
    if b64.is_empty() || b64.len() > MAX_BITMAP_ENCODED_BYTES {
        return None;
    }
    let bytes = decode_base64(b64)?;
    let pixmap = Pixmap::decode_png(&bytes).ok()?;
    if pixmap.width() == 0
        || pixmap.height() == 0
        || pixmap.width() > MAX_BITMAP_EDGE
        || pixmap.height() > MAX_BITMAP_EDGE
    {
        return None;
    }
    Some(pixmap)
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let filtered: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if filtered.is_empty() || filtered.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(filtered.len() / 4 * 3);
    for chunk in filtered.chunks_exact(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}
