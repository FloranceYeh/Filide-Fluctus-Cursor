use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

const MAX_CACHE_ENTRIES: usize = 64;

const BUILTIN_BASIC_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/FilideFont-Regular.ttf");
const BUILTIN_BASIC_SEMIBOLD: &[u8] =
    include_bytes!("../../../assets/fonts/FilideFont-SemiBold.ttf");

fn builtin_basic_regular() -> Option<(Arc<[u8]>, FontArc)> {
    let bytes = Arc::from(BUILTIN_BASIC_REGULAR);
    FontArc::try_from_slice(BUILTIN_BASIC_REGULAR)
        .ok()
        .map(|f| (bytes, f))
}

fn builtin_basic_semibold() -> Option<(Arc<[u8]>, FontArc)> {
    let bytes = Arc::from(BUILTIN_BASIC_SEMIBOLD);
    FontArc::try_from_slice(BUILTIN_BASIC_SEMIBOLD)
        .ok()
        .map(|f| (bytes, f))
}

const REGULAR_CANDIDATES: &[&str] = &["FilideFontCJKSC-Regular.ttf", "FilideFontSC-Regular.ttf"];
const SEMIBOLD_CANDIDATES: &[&str] = &["FilideFontCJKSC-SemiBold.ttf", "FilideFontSC-SemiBold.ttf"];

/// Shared raw font bytes discovered externally (app/user/system font directories).
///
/// Stored as `Arc<[u8]>` so `cursor-gui` (`egui`) and `cursor-render` (`ab_glyph`)
/// share a single copy of each font file in memory instead of embedding fonts via
/// `include_bytes!`.
#[derive(Debug, Clone, Default)]
pub struct DiscoveredFontBytes {
    pub regular: Option<Arc<[u8]>>,
    pub semibold: Option<Arc<[u8]>>,
    pub cjk_fallback: Option<Arc<[u8]>>,
}

struct LoadedFonts {
    bytes: DiscoveredFontBytes,
    regular: Option<FontArc>,
    semibold: Option<FontArc>,
    cjk_fallback: Option<FontArc>,
}

fn push_env_path(dirs: &mut Vec<PathBuf>, key: &str, suffix: &str) {
    if let Some(val) = std::env::var_os(key) {
        let base = PathBuf::from(val);
        if base.is_absolute() {
            dirs.push(if suffix.is_empty() {
                base
            } else {
                base.join(suffix)
            });
        }
    }
}

fn filide_font_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    // 1. Portable `fonts/` directory next to the executable.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("fonts"));
        }
    }

    // 2. App-specific user data directory (persists across app updates).
    #[cfg(windows)]
    {
        push_env_path(&mut dirs, "LOCALAPPDATA", "FilideFluctusCursor\\fonts");
        push_env_path(&mut dirs, "LOCALAPPDATA", "Microsoft\\Windows\\Fonts");
        push_env_path(&mut dirs, "WINDIR", "Fonts");
    }
    #[cfg(target_os = "macos")]
    {
        push_env_path(
            &mut dirs,
            "HOME",
            "Library/Application Support/FilideFluctusCursor/fonts",
        );
        push_env_path(&mut dirs, "HOME", "Library/Fonts");
        dirs.push(PathBuf::from("/Library/Fonts"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        push_env_path(&mut dirs, "XDG_CONFIG_HOME", "FilideFluctusCursor/fonts");
        push_env_path(&mut dirs, "HOME", ".config/FilideFluctusCursor/fonts");
        push_env_path(&mut dirs, "XDG_DATA_HOME", "fonts");
        push_env_path(&mut dirs, "HOME", ".local/share/fonts");
        dirs.push(PathBuf::from("/usr/local/share/fonts"));
        dirs.push(PathBuf::from("/usr/share/fonts"));
    }

    dirs
}

fn system_cjk_fallback_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    #[cfg(windows)]
    {
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let fonts = windir.join("Fonts");
        for name in [
            "msyh.ttc",
            "msyh.ttf",
            "simhei.ttf",
            "Deng.ttf",
            "simsun.ttc",
        ] {
            paths.push(fonts.join(name));
        }
    }
    #[cfg(target_os = "macos")]
    {
        for p in [
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/Library/Fonts/Arial Unicode.ttf",
        ] {
            paths.push(PathBuf::from(p));
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for p in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansSC-Regular.otf",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/wenquanyi/wqy-zenhei/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
        ] {
            paths.push(PathBuf::from(p));
        }
    }

    paths
}

fn read_first_valid_font(paths: impl IntoIterator<Item = PathBuf>) -> Option<(Arc<[u8]>, FontArc)> {
    for path in paths {
        if !path.is_file() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(font) = FontArc::try_from_vec(bytes.clone()) {
                return Some((Arc::from(bytes), font));
            }
        }
    }
    None
}

fn find_in_dirs(dirs: &[PathBuf], names: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(dirs.len() * names.len());
    for dir in dirs {
        for name in names {
            out.push(dir.join(name));
        }
    }
    out
}

fn font_store() -> &'static RwLock<LoadedFonts> {
    static FONTS: OnceLock<RwLock<LoadedFonts>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let dirs = filide_font_search_dirs();
        let regular = read_first_valid_font(find_in_dirs(&dirs, REGULAR_CANDIDATES))
            .or_else(builtin_basic_regular);
        let semibold = read_first_valid_font(find_in_dirs(&dirs, SEMIBOLD_CANDIDATES))
            .or_else(builtin_basic_semibold);
        let cjk_fallback = read_first_valid_font(system_cjk_fallback_paths());

        let (regular_bytes, regular_font) = match regular {
            Some((b, f)) => (Some(b), Some(f)),
            None => (None, None),
        };
        let (semibold_bytes, semibold_font) = match semibold {
            Some((b, f)) => (Some(b), Some(f)),
            None => (None, None),
        };
        let (fallback_bytes, fallback_font) = match cjk_fallback {
            Some((b, f)) => (Some(b), Some(f)),
            None => (None, None),
        };

        RwLock::new(LoadedFonts {
            bytes: DiscoveredFontBytes {
                regular: regular_bytes,
                semibold: semibold_bytes,
                cjk_fallback: fallback_bytes,
            },
            regular: regular_font,
            semibold: semibold_font,
            cjk_fallback: fallback_font,
        })
    })
}

/// Returns a cloned snapshot (`Arc` handles only) of the currently loaded external
/// Filide font bytes and system CJK fallback.
pub fn discovered_font_bytes() -> DiscoveredFontBytes {
    font_store()
        .read()
        .map(|g| g.bytes.clone())
        .unwrap_or_default()
}

/// Returns `true` if both external Regular and SemiBold Filide font weights are loaded.
pub fn has_external_filide_font() -> bool {
    font_store()
        .read()
        .map(|g| g.regular.is_some() && g.semibold.is_some())
        .unwrap_or(false)
}

/// Replaces the active external Filide font weights at runtime (for example,
/// right after a first-launch background download completes) while preserving
/// the system CJK fallback font.
pub fn set_external_fonts(regular: Option<Vec<u8>>, semibold: Option<Vec<u8>>) {
    let regular_loaded = regular.and_then(|bytes| {
        FontArc::try_from_vec(bytes.clone())
            .ok()
            .map(|font| (Arc::from(bytes), font))
    });
    let semibold_loaded = semibold.and_then(|bytes| {
        FontArc::try_from_vec(bytes.clone())
            .ok()
            .map(|font| (Arc::from(bytes), font))
    });
    if let Ok(mut guard) = font_store().write() {
        if let Some((b, f)) = regular_loaded {
            guard.bytes.regular = Some(b);
            guard.regular = Some(f);
        }
        if let Some((b, f)) = semibold_loaded {
            guard.bytes.semibold = Some(b);
            guard.semibold = Some(f);
        }
    }
}

/// Clears any active external Filide font weights, reverting to the system CJK
/// fallback font and `egui`'s built-in Latin fonts.
pub fn clear_external_fonts() {
    let regular = builtin_basic_regular();
    let semibold = builtin_basic_semibold();
    if let Ok(mut guard) = font_store().write() {
        let (rb, rf) = match regular {
            Some((b, f)) => (Some(b), Some(f)),
            None => (None, None),
        };
        let (sb, sf) = match semibold {
            Some((b, f)) => (Some(b), Some(f)),
            None => (None, None),
        };
        guard.bytes.regular = rb;
        guard.bytes.semibold = sb;
        guard.regular = rf;
        guard.semibold = sf;
    }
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

/// Bounded bitmap cache for dynamic attachment text badges rendered with
/// externally loaded `FilideFont` files and a system CJK fallback font.
/// Rasterizes only when the displayed string or visual style changes.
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

fn resolve_font_for_char<'a>(
    candidates: &[&'a FontArc],
    ch: char,
) -> Option<(usize, &'a FontArc, ab_glyph::GlyphId)> {
    for (idx, font) in candidates.iter().enumerate() {
        let gid = font.glyph_id(ch);
        if gid.0 != 0 {
            return Some((idx, font, gid));
        }
    }
    candidates.first().map(|font| (0, *font, font.glyph_id(ch)))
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
    let loaded = font_store().read().ok()?;
    let mut candidates: Vec<&FontArc> = Vec::with_capacity(3);
    if bold {
        if let Some(f) = loaded.semibold.as_ref() {
            candidates.push(f);
        }
        if let Some(f) = loaded.regular.as_ref() {
            candidates.push(f);
        }
    } else if let Some(f) = loaded.regular.as_ref() {
        candidates.push(f);
    }
    if let Some(f) = loaded.cjk_fallback.as_ref() {
        candidates.push(f);
    }
    let primary = *candidates.first()?;

    let scale = PxScale::from(pixel_size.max(4.0));
    let baseline = primary.as_scaled(scale).ascent();

    let mut glyphs = Vec::new();
    let mut pen_x = 0.0f32;
    let mut prev: Option<(usize, ab_glyph::GlyphId)> = None;
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for ch in text.chars() {
        let Some((font_idx, font, gid)) = resolve_font_for_char(&candidates, ch) else {
            continue;
        };
        let scaled = font.as_scaled(scale);
        if let Some((prev_idx, prev_gid)) = prev {
            if prev_idx == font_idx {
                pen_x += scaled.kern(prev_gid, gid);
            }
        }
        let glyph = gid.with_scale_and_position(scale, point(pen_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            min_x = min_x.min(bounds.min.x);
            max_x = max_x.max(bounds.max.x);
            min_y = min_y.min(bounds.min.y);
            max_y = max_y.max(bounds.max.y);
            glyphs.push(outlined);
        }
        pen_x += scaled.h_advance(gid);
        prev = Some((font_idx, gid));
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
    fn renders_and_caches_ascii_and_cjk_badges_with_external_or_fallback_font() {
        let mut cache = SignalTextCache::new();
        let pm1 = cache
            .get_or_render(
                "中槃",
                14.0,
                [255, 255, 255, 255],
                Some([110, 72, 230, 235]),
                3.5,
                4.0,
                true,
            )
            .expect("should render CJK badge including rare glyph via external/fallback font");
        assert!(pm1.width() > 10 && pm1.height() > 10);
        assert!(pm1.pixels().iter().any(|p| p.alpha() > 0));
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);

        // Second lookup with identical key hits cache without re-rasterizing
        let _pm2 = cache
            .get_or_render(
                "中槃",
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
            .expect("should render digits and symbols");
        assert!(pm3.width() > 30);
    }
}
