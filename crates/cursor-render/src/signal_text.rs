use std::collections::HashMap;

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

const MAX_CACHE_ENTRIES: usize = 64;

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

/// Bounded bitmap cache for dynamic attachment text badges.
/// Rasterizes only when the displayed text or visual style changes.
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

fn glyph_for(ch: char) -> (&'static [u8], u8, u8) {
    // (row bitmasks, width, height)
    match ch {
        '0' => (&[0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110], 5, 7),
        '1' => (&[0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110], 5, 7),
        '2' => (&[0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111], 5, 7),
        '3' => (&[0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110], 5, 7),
        '4' => (&[0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010], 5, 7),
        '5' => (&[0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110], 5, 7),
        '6' => (&[0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110], 5, 7),
        '7' => (&[0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000], 5, 7),
        '8' => (&[0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110], 5, 7),
        '9' => (&[0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100], 5, 7),
        'A' | 'a' => (&[0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001], 5, 7),
        'B' | 'b' => (&[0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110], 5, 7),
        'C' | 'c' => (&[0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110], 5, 7),
        'D' | 'd' => (&[0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100], 5, 7),
        'E' | 'e' => (&[0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111], 5, 7),
        'F' | 'f' => (&[0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000], 5, 7),
        'G' | 'g' => (&[0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110], 5, 7),
        'H' | 'h' => (&[0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001], 5, 7),
        'I' | 'i' => (&[0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110], 5, 7),
        'J' | 'j' => (&[0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100], 5, 7),
        'K' | 'k' => (&[0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001], 5, 7),
        'L' | 'l' => (&[0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111], 5, 7),
        'M' | 'm' => (&[0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001], 5, 7),
        'N' | 'n' => (&[0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001], 5, 7),
        'O' | 'o' => (&[0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110], 5, 7),
        'P' | 'p' => (&[0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000], 5, 7),
        'Q' | 'q' => (&[0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101], 5, 7),
        'R' | 'r' => (&[0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001], 5, 7),
        'S' | 's' => (&[0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110], 5, 7),
        'T' | 't' => (&[0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100], 5, 7),
        'U' | 'u' => (&[0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110], 5, 7),
        'V' | 'v' => (&[0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100], 5, 7),
        'W' | 'w' => (&[0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001], 5, 7),
        'X' | 'x' => (&[0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001], 5, 7),
        'Y' | 'y' => (&[0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100], 5, 7),
        'Z' | 'z' => (&[0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111], 5, 7),
        ':' => (&[0b000, 0b010, 0b010, 0b000, 0b010, 0b010, 0b000], 3, 7),
        '.' => (&[0b000, 0b000, 0b000, 0b000, 0b000, 0b010, 0b010], 3, 7),
        '-' => (&[0b0000, 0b0000, 0b0000, 0b1111, 0b0000, 0b0000, 0b0000], 4, 7),
        '+' => (&[0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000], 5, 7),
        '/' => (&[0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000], 5, 7),
        '%' => (&[0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011], 5, 7),
        '?' => (&[0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100], 5, 7),
        '!' => (&[0b010, 0b010, 0b010, 0b010, 0b010, 0b000, 0b010], 3, 7),
        ' ' => (&[0, 0, 0, 0, 0, 0, 0], 3, 7),
        // Crisp 7x7 glyph for "中"
        '中' => (
            &[
                0b0001000,
                0b1111111,
                0b1001001,
                0b1001001,
                0b1111111,
                0b0001000,
                0b0001000,
            ],
            7,
            7,
        ),
        // Crisp 7x7 glyph for "あ"
        'あ' => (
            &[
                0b0011100,
                0b1111111,
                0b0010000,
                0b0111110,
                0b1010101,
                0b1001001,
                0b0110010,
            ],
            7,
            7,
        ),
        // Crisp 7x7 glyph for "한"
        '한' => (
            &[
                0b0100001,
                0b1111001,
                0b0110011,
                0b1001001,
                0b0110001,
                0b0100000,
                0b0111110,
            ],
            7,
            7,
        ),
        _ => (&[0b01110, 0b10001, 0b00010, 0b00100, 0b00100, 0b00000, 0b00100], 5, 7),
    }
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
    let dot = (pixel_size / 7.0).max(0.75);
    let gap = dot * 1.0;
    let mut text_w = 0.0f32;
    let chars: Vec<char> = text.chars().collect();
    for (idx, ch) in chars.iter().enumerate() {
        let (_, gw, _) = glyph_for(*ch);
        text_w += f32::from(gw) * dot;
        if bold {
            text_w += dot * 0.35;
        }
        if idx + 1 < chars.len() {
            text_w += gap;
        }
    }
    let text_h = 7.0 * dot;
    let pad = padding_px.max(0.0);
    let total_w = (text_w + pad * 2.0).ceil().max(1.0) as u32;
    let total_h = (text_h + pad * 2.0).ceil().max(1.0) as u32;

    let mut pixmap = Pixmap::new(total_w, total_h)?;
    if let Some([r, g, b, a]) = bg {
        if a > 0 {
            if let Some(path) = rounded_rect_path(total_w as f32, total_h as f32, radius_px) {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(r, g, b, a));
                paint.anti_alias = true;
                pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
    }

    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(fg[0], fg[1], fg[2], fg[3]));
    paint.anti_alias = true;

    let mut cursor_x = pad;
    let base_y = (total_h as f32 - text_h) * 0.5;
    let stroke_w = if bold { dot * 1.32 } else { dot * 1.02 };

    for ch in chars {
        let (rows, gw, _) = glyph_for(ch);
        for (ry, row) in rows.iter().enumerate() {
            for col in 0..gw {
                let bit = 1u8 << (gw - 1 - col);
                if (row & bit) != 0 {
                    let x = cursor_x + f32::from(col) * dot;
                    let y = base_y + ry as f32 * dot;
                    if let Some(rect) = Rect::from_xywh(x, y, stroke_w, dot * 1.02) {
                        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                    }
                }
            }
        }
        cursor_x += f32::from(gw) * dot + gap + if bold { dot * 0.35 } else { 0.0 };
    }

    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_and_caches_ascii_and_cjk_badges() {
        let mut cache = SignalTextCache::new();
        let pm1 = cache
            .get_or_render(
                "中",
                12.0,
                [255, 255, 255, 255],
                Some([110, 72, 230, 235]),
                3.0,
                4.0,
                true,
            )
            .expect("should render CJK badge");
        assert!(pm1.width() > 6 && pm1.height() > 6);
        assert!(pm1.pixels().iter().any(|p| p.alpha() > 0));
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);

        // Second lookup with identical key hits cache without re-rasterizing
        let _pm2 = cache
            .get_or_render(
                "中",
                12.0,
                [255, 255, 255, 255],
                Some([110, 72, 230, 235]),
                3.0,
                4.0,
                true,
            )
            .expect("should hit cache");
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);
    }
}
