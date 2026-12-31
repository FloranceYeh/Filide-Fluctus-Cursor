use std::collections::HashMap;
use std::sync::OnceLock;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

const MAX_CACHE_ENTRIES: usize = 64;

const FILIDE_SC_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/FilideFontSC-Regular.ttf");
const FILIDE_SC_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/FilideFontSC-SemiBold.ttf");

fn font_regular() -> Option<&'static FontRef<'static>> {
    static FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(FILIDE_SC_REGULAR).ok())
        .as_ref()
}

fn font_semibold() -> Option<&'static FontRef<'static>> {
    static FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    FONT.get_or_init(|| FontRef::try_from_slice(FILIDE_SC_SEMIBOLD).ok())
        .as_ref()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextCacheKey {
    text: String,
    pixel_size_tenths: u32,
    fg: [u8; 4],
    bg: Option<[u8; 4]>,
    padding_tenths: u32,
    radius_tenths: u32,
    bold: bool,
}

/// Bounded bitmap cache for dynamic attachment text badges rendered with the
/// bundled `FilideFontSC` TrueType fonts. Rasterizes only when the displayed
/// string or visual style changes.
#[derive(Debug, Default)]
pub struct SignalTextCache {
    entries: HashMap<TextCacheKey, Pixmap>,
    hits: u64,
    misses: u64,
}

impl SignalTextCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn hits(&self) -> u64 {
        self.hits
    }

    #[must_use]
    pub fn misses(&self) -> u64 {
        self.misses
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_or_render(
        &mut self,
        text: &str,
        pixel_size: f32,
        fg: [u8; 4],
        bg: Option<[u8; 4]>,
        padding_px: f32,
        radius_px: f32,
        bold: bool,
    ) -> Option<&Pixmap> {
        if text.is_empty() || !pixel_size.is_finite() || pixel_size <= 0.0 {
            return None;
        }
        let key = TextCacheKey {
            text: text.to_owned(),
            pixel_size_tenths: (pixel_size * 10.0).round().max(1.0) as u32,
            fg,
            bg,
            padding_tenths: (padding_px.max(0.0) * 10.0).round() as u32,
            radius_tenths: (radius_px.max(0.0) * 10.0).round() as u32,
            bold,
        };
        if self.entries.contains_key(&key) {
            self.hits += 1;
            return self.entries.get(&key);
        }
        self.misses += 1;
        if self.entries.len() >= MAX_CACHE_ENTRIES {
            self.entries.clear();
        }
        let pixmap = rasterize_pill_text(text, pixel_size, fg, bg, padding_px, radius_px, bold)?;
        self.entries.insert(key.clone(), pixmap);
        self.entries.get(&key)
    }
}

fn rounded_rect_path(w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.clamp(0.0, (w.min(h) * 0.5).max(0.0));
    if r <= 0.05 {
        return Rect::from_xywh(0.0, 0.0, w, h).map(PathBuilder::from_rect);
    }
    let k = 0.552_284_8 * r;
    let mut pb = PathBuilder::new();
    pb.move_to(r, 0.0);
    pb.line_to(w - r, 0.0);
    pb.cubic_to(w - r + k, 0.0, w, r - k, w, r);
    pb.line_to(w, h - r);
    pb.cubic_to(w, h - r + k, w - r + k, h, w - r, h);
    pb.line_to(r, h);
    pb.cubic_to(r - k, h, 0.0, h - r + k, 0.0, h - r);
    pb.line_to(0.0, r);
    pb.cubic_to(0.0, r - k, r - k, 0.0, r, 0.0);
    pb.close();
    pb.finish()
}

fn blend_premultiplied_over(dst: &mut [u8], src_rgb: [u8; 3], src_alpha: f32) {
    let sa = src_alpha.clamp(0.0, 1.0);
    if sa <= 0.001 {
        return;
    }
    let inv = 1.0 - sa;
    let sr = (f32::from(src_rgb[0]) / 255.0) * sa;
    let sg = (f32::from(src_rgb[1]) / 255.0) * sa;
    let sb = (f32::from(src_rgb[2]) / 255.0) * sa;

    let dr = f32::from(dst[0]) / 255.0;
    let dg = f32::from(dst[1]) / 255.0;
    let db = f32::from(dst[2]) / 255.0;
    let da = f32::from(dst[3]) / 255.0;

    let out_r = (sr + dr * inv).clamp(0.0, 1.0);
    let out_g = (sg + dg * inv).clamp(0.0, 1.0);
    let out_b = (sb + db * inv).clamp(0.0, 1.0);
    let out_a = (sa + da * inv).clamp(0.0, 1.0);

    dst[0] = (out_r * 255.0).round() as u8;
    dst[1] = (out_g * 255.0).round() as u8;
    dst[2] = (out_b * 255.0).round() as u8;
    dst[3] = (out_a * 255.0).round() as u8;
}

fn rasterize_pill_text(
    text: &str,
    pixel_size: f32,
    fg: [u8; 4],
    bg: Option<[u8; 4]>,
    padding_px: f32,
    radius_px: f32,
    bold: bool,
) -> Option<Pixmap> {
    let font = if bold {
        font_semibold().or_else(font_regular)
    } else {
        font_regular()
    }?;
    let scale = PxScale::from(pixel_size.max(4.0));
    let scaled = font.as_scaled(scale);

    let mut glyphs = Vec::new();
    let mut pen_x = 0.0f32;
    let mut prev_id = None;
    let baseline = scaled.ascent();
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_id {
            pen_x += scaled.kern(prev, gid);
        }
        let glyph = gid.with_scale_and_position(scale, point(pen_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph.clone()) {
            let bounds = outlined.px_bounds();
            min_x = min_x.min(bounds.min.x);
            max_x = max_x.max(bounds.max.x);
            min_y = min_y.min(bounds.min.y);
            max_y = max_y.max(bounds.max.y);
            glyphs.push(outlined);
        }
        pen_x += scaled.h_advance(gid);
        prev_id = Some(gid);
    }

    if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return None;
    }

    let pad_x = padding_px.max(0.0).round();
    let pad_y = (padding_px * 0.85).max(0.0).round();
    let ink_w = (max_x - min_x).ceil().max(1.0);
    let ink_h = (max_y - min_y).ceil().max(1.0);
    let total_w = (ink_w + pad_x * 2.0).max(1.0) as u32;
    let total_h = (ink_h + pad_y * 2.0).max(1.0) as u32;

    let mut pixmap = Pixmap::new(total_w, total_h)?;
    if let Some([r, g, b, a]) = bg {
        if a > 0 {
            if let Some(path) = rounded_rect_path(total_w as f32, total_h as f32, radius_px) {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(r, g, b, a));
                paint.anti_alias = true;
                pixmap.fill_path(
                    &path,
                    &paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    let shift_x = (pad_x - min_x).round();
    let shift_y = ((total_h as f32 - ink_h) * 0.5 - min_y).round();
    let fg_rgb = [fg[0], fg[1], fg[2]];
    let fg_opacity = f32::from(fg[3]) / 255.0;
    let width = pixmap.width() as i32;
    let height = pixmap.height() as i32;
    let data = pixmap.data_mut();

    for outlined in glyphs {
        let bounds = outlined.px_bounds();
        outlined.draw(|gx, gy, coverage| {
            let px = (bounds.min.x + gx as f32 + shift_x).round() as i32;
            let py = (bounds.min.y + gy as f32 + shift_y).round() as i32;
            if px >= 0 && py >= 0 && px < width && py < height {
                let idx = ((py * width + px) * 4) as usize;
                blend_premultiplied_over(&mut data[idx..idx + 4], fg_rgb, coverage * fg_opacity);
            }
        });
    }

    Some(pixmap)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    #[test]
    fn renders_and_caches_ascii_and_cjk_badges_with_bundled_font() {
        let mut cache = SignalTextCache::new();
        let pm1 = cache
            .get_or_render(
                "中",
                14.0,
                [255, 255, 255, 255],
                Some([110, 72, 230, 235]),
                3.5,
                4.0,
                true,
            )
            .expect("should render CJK badge with FilideFontSC-SemiBold");
        assert!(pm1.width() > 10 && pm1.height() > 10);
        assert!(pm1.pixels().iter().any(|p| p.alpha() > 0));
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);

        // Second lookup with identical key hits cache without re-rasterizing
        let _pm2 = cache
            .get_or_render(
                "中",
                14.0,
                [255, 255, 255, 255],
                Some([110, 72, 230, 235]),
                3.5,
                4.0,
                true,
            )
            .expect("should hit cache");
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);

        // Verify Regular weight renders multi-character strings cleanly
        let pm3 = cache
            .get_or_render(
                "14:30 85%",
                12.0,
                [255, 255, 255, 255],
                Some([24, 24, 34, 230]),
                3.0,
                3.5,
                false,
            )
            .expect("should render digits and symbols with FilideFontSC-Regular");
        assert!(pm3.width() > 30);
    }
}
