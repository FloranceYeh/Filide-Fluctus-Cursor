use std::collections::HashMap;
use std::path::Path;

use cursor_core::CursorKind;
use cursor_pack::{LoadedSvg, PackManifest, load_svg_file};
use glam::Vec2;
use tiny_skia::{Color, Pixmap, Transform};

use crate::{CursorRenderer, FrameTransform, GeometryCache, RenderError};

/// Pure-Rust cross-platform SVG renderer backed by `resvg` + `tiny-skia`.
/// Produces premultiplied RGBA pixels suitable for Win32 `UpdateLayeredWindow` (`ULW_ALPHA`).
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

    pub fn load_cursor_svg(
        &mut self,
        kind: CursorKind,
        svg: LoadedSvg,
        hotspot: Vec2,
    ) {
        self.svgs.insert(kind, (svg, hotspot));
        self.cache.mark_loaded(kind, 1);
    }

    /// Loads all cursor entries listed in a `PackManifest` relative to `pack_root`.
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
            let svg = load_svg_file(&path)
                .map_err(|err| RenderError::Backend(format!("load {} failed: {err}", path.display())))?;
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

        let center_x = self.pixmap.width() as f32 * 0.5;
        let center_y = self.pixmap.height() as f32 * 0.5;
        let scale = transform.scale.max(0.05);

        let hs = if transform.hotspot.length_squared() > 0.0 {
            transform.hotspot
        } else {
            *hotspot
        };

        let xform = Transform::from_translate(-hs.x, -hs.y)
            .post_scale(scale, scale)
            .post_translate(
                center_x + transform.drag_offset.x,
                center_y + transform.drag_offset.y,
            );

        resvg::render(&svg.tree, xform, &mut self.pixmap.as_mut());
        Ok(())
    }
}
