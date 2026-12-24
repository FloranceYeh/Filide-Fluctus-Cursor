use std::collections::HashMap;
use std::path::Path;

use cursor_core::{CursorKind, CursorRig, ThemeVariant};
use cursor_pack::{LoadedSvg, PackManifest, load_svg_file};
use glam::Vec2;
use tiny_skia::{Color, Pixmap, Transform};
use usvg::{Options, Tree};

use crate::{CursorRenderer, FrameTransform, GeometryCache, RenderError};

/// Pure-Rust SVG renderer backed by `resvg` + `tiny-skia`.
/// Renders pixel-exact copies of `Filide-Cursor`'s official `svg/{light,dark}/*.svg`
/// assets (embedded directly into the binary — zero external files needed at runtime)
/// while applying `CursorRig`-based inertia and click-feedback transforms.
#[derive(Debug)]
pub struct SwSvgRenderer {
    pixmap: Pixmap,
    svgs: HashMap<CursorKind, (LoadedSvg, Vec2)>,
    cache: GeometryCache,
}

impl SwSvgRenderer {
    pub fn new(width: u32, height: u32) -> Result<Self, RenderError> {
        let pixmap = Pixmap::new(width.max(1), height.max(1))
            .ok_or_else(|| RenderError::Backend("failed to allocate pixmap".to_owned()))?;
        Ok(Self {
            pixmap,
            svgs: HashMap::new(),
            cache: GeometryCache::default(),
        })
    }

    pub fn load_cursor_svg(&mut self, kind: CursorKind, svg: LoadedSvg, hotspot: Vec2) {
        self.svgs.insert(kind, (svg, hotspot));
        self.cache.mark_loaded(kind, 1);
    }

    /// Loads the exact official `Filide-Cursor` SVGs embedded at compile time for `theme`.
    pub fn load_embedded_filide(&mut self, theme: ThemeVariant) -> Result<usize, RenderError> {
        let entries: &[(CursorKind, &[u8], (f32, f32))] = match theme {
            ThemeVariant::Light => &[
                (CursorKind::Normal, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/normal.svg"), (10.0, 7.0)),
                (CursorKind::Pointer, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/pointer.svg"), (14.0, 6.0)),
                (CursorKind::Text, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/text.svg"), (16.0, 16.0)),
                (CursorKind::Progress, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/progress.svg"), (10.0, 7.0)),
                (CursorKind::Wait, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/wait.svg"), (16.0, 16.0)),
                (CursorKind::Help, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/help.svg"), (7.0, 8.0)),
                (CursorKind::NotAllowed, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/not-allowed.svg"), (7.0, 8.0)),
                (CursorKind::Crosshair, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/crosshair.svg"), (16.0, 16.0)),
                (CursorKind::Move, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/move.svg"), (16.0, 16.0)),
                (CursorKind::EwResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/ew-resize.svg"), (16.0, 16.0)),
                (CursorKind::NsResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/ns-resize.svg"), (16.0, 16.0)),
                (CursorKind::NwseResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/nwse-resize.svg"), (16.0, 16.0)),
                (CursorKind::NeswResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/light/nesw-resize.svg"), (16.0, 16.0)),
            ],
            ThemeVariant::Dark => &[
                (CursorKind::Normal, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/normal.svg"), (10.0, 7.0)),
                (CursorKind::Pointer, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/pointer.svg"), (14.0, 6.0)),
                (CursorKind::Text, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/text.svg"), (16.0, 16.0)),
                (CursorKind::Progress, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/progress.svg"), (10.0, 7.0)),
                (CursorKind::Wait, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/wait.svg"), (16.0, 16.0)),
                (CursorKind::Help, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/help.svg"), (7.0, 8.0)),
                (CursorKind::NotAllowed, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/not-allowed.svg"), (7.0, 8.0)),
                (CursorKind::Crosshair, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/crosshair.svg"), (16.0, 16.0)),
                (CursorKind::Move, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/move.svg"), (16.0, 16.0)),
                (CursorKind::EwResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/ew-resize.svg"), (16.0, 16.0)),
                (CursorKind::NsResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/ns-resize.svg"), (16.0, 16.0)),
                (CursorKind::NwseResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/nwse-resize.svg"), (16.0, 16.0)),
                (CursorKind::NeswResize, include_bytes!("../../../assets/packs/Filide-Cursor/svg/dark/nesw-resize.svg"), (16.0, 16.0)),
            ],
        };

        self.svgs.clear();
        self.cache.clear();
        let opts = Options::default();
        for &(kind, bytes, (hx, hy)) in entries {
            let tree = Tree::from_data(bytes, &opts)
                .map_err(|err| RenderError::Backend(format!("parse embedded {kind:?} failed: {err}")))?;
            let size = tree.size();
            self.load_cursor_svg(
                kind,
                LoadedSvg {
                    width: size.width(),
                    height: size.height(),
                    tree,
                },
                Vec2::new(hx, hy),
            );
        }
        Ok(entries.len())
    }

    /// Loads all cursor entries listed in an external `PackManifest` relative to `pack_root`.
    pub fn load_pack_manifest(
        &mut self,
        pack_root: impl AsRef<Path>,
        manifest: &PackManifest,
    ) -> Result<usize, RenderError> {
        let root = pack_root.as_ref();
        let mut count = 0usize;
        for (&kind, entry) in &manifest.cursors {
            let path = root.join(&entry.file);
            if !path.exists() {
                continue;
            }
            let svg = load_svg_file(&path).map_err(|err| {
                RenderError::Backend(format!("load {} failed: {err}", path.display()))
            })?;
            self.load_cursor_svg(kind, svg, Vec2::new(entry.hotspot_x, entry.hotspot_y));
            count += 1;
        }
        Ok(count)
    }

    pub fn frame_size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    /// Premultiplied RGBA byte slice matching `frame_size()`.
    pub fn frame_pixels(&self) -> &[u8] {
        self.pixmap.data()
    }

    pub fn cache(&self) -> &GeometryCache {
        &self.cache
    }
}

impl CursorRenderer for SwSvgRenderer {
    fn render_frame(
        &mut self,
        kind: CursorKind,
        transform: &FrameTransform,
    ) -> Result<(), RenderError> {
        self.pixmap.fill(Color::TRANSPARENT);

        let Some((svg, hotspot)) = self
            .svgs
            .get(&kind)
            .or_else(|| self.svgs.get(&CursorKind::Normal))
        else {
            return Ok(());
        };

        let rig = CursorRig::for_kind(kind);
        let hs = if transform.hotspot.length_squared() > 0.0 {
            transform.hotspot
        } else {
            *hotspot
        };

        let center_x = self.pixmap.width() as f32 * 0.5;
        let center_y = self.pixmap.height() as f32 * 0.5;

        // Combine finder scale with distinct Primary / Squeeze / Secondary spring deformations.
        let sq = 1.0 - transform.squeeze_press.clamp(-0.3, 1.0) * 0.16;
        let pr = transform.primary_press.clamp(-0.35, 1.0);
        let sr = transform.secondary_press.clamp(-0.35, 1.0);

        let sx = (transform.scale * sq * (1.0 - pr * 0.10 - sr * 0.04)).max(0.05);
        let sy = (transform.scale * sq * (1.0 - pr * 0.10 + sr * 0.06)).max(0.05);

        // Mild axial rotation on Primary/Secondary press around the hotspot (skipped for radial shapes).
        let rot_deg = if kind.is_radial() {
            0.0
        } else {
            pr * -4.0 + sr * 4.5
        };

        // Soft trailing offset capped so the hotspot stays crisp.
        let drag = transform.drag_offset * 0.35;
        let _ = rig;

        let xform = Transform::from_translate(-hs.x, -hs.y)
            .post_scale(sx, sy)
            .post_rotate(rot_deg)
            .post_translate(center_x + drag.x, center_y + drag.y);

        resvg::render(&svg.tree, xform, &mut self.pixmap.as_mut());
        Ok(())
    }
}
