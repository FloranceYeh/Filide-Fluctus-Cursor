//! Lightweight cursor silhouette fingerprinting & template matching.
//!
//! Non-standard cursors created at runtime by browsers, editors, or shell tools
//! (e.g. `grab`, `col-resize`, `zoom-in`) have no standard `IDC_*` handle ID.
//! This module extracts a compact 16×16 normalized silhouette bitmask + exact
//! FNV-1a hash so `CursorTracker` can match them cheaply and cache the result
//! per `HCURSOR` handle.

use std::collections::HashMap;

use cursor_core::CursorKind;

/// Side length of the normalized silhouette grid (`16 × 16 = 256` bits).
pub const FINGERPRINT_DIM: usize = 16;

/// Default minimum Jaccard (IoU) similarity required to accept a fuzzy match.
pub const DEFAULT_MIN_SIMILARITY: f32 = 0.86;

/// Maximum allowed bounding-box aspect ratio divergence (`max(r1/r2, r2/r1)`).
const MAX_ASPECT_RATIO_FACTOR: f32 = 1.35;

/// Alpha cutoff (`0..=255`) used to binarize cursor silhouettes.
const ALPHA_THRESHOLD: u8 = 96;

/// Compact, DPI-tolerant fingerprint of a cursor's visible silhouette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorFingerprint {
    /// FNV-1a hash of the normalized 16×16 silhouette and quantized aspect ratio.
    pub exact_hash: u64,
    /// Row-major 16×16 binary mask packed into 4 × `u64` (256 bits).
    pub silhouette: [u64; 4],
    /// Number of foreground bits set in `silhouette`.
    pub active_bits: u32,
    /// Tight bounding-box aspect ratio (`width / height`).
    pub aspect_ratio: f32,
    /// Hotspot position normalized into the tight bounding box (`0.0..=1.0`).
    pub hotspot_norm: (f32, f32),
}

impl CursorFingerprint {
    /// Builds a normalized fingerprint from a row-major 8-bit alpha plane.
    ///
    /// Returns `None` if the image is empty or completely transparent.
    pub fn from_alpha_grid(
        width: usize,
        height: usize,
        alpha: &[u8],
        hotspot: (u32, u32),
    ) -> Option<Self> {
        if width == 0 || height == 0 || alpha.len() < width * height {
            return None;
        }

        let mut min_x = width;
        let mut min_y = height;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut found = false;

        for y in 0..height {
            let row = &alpha[y * width..(y + 1) * width];
            for (x, &a) in row.iter().enumerate() {
                if a >= ALPHA_THRESHOLD {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        if !found {
            return None;
        }

        let bw = max_x - min_x + 1;
        let bh = max_y - min_y + 1;
        let aspect_ratio = bw as f32 / bh as f32;

        let mut silhouette = [0u64; 4];
        let mut active_bits = 0u32;

        for gy in 0..FINGERPRINT_DIM {
            let sy0 = min_y + (gy * bh) / FINGERPRINT_DIM;
            let sy1 = (min_y + ((gy + 1) * bh) / FINGERPRINT_DIM).max(sy0 + 1).min(height);
            for gx in 0..FINGERPRINT_DIM {
                let sx0 = min_x + (gx * bw) / FINGERPRINT_DIM;
                let sx1 = (min_x + ((gx + 1) * bw) / FINGERPRINT_DIM).max(sx0 + 1).min(width);

                let mut total = 0u32;
                let mut filled = 0u32;
                for y in sy0..sy1 {
                    let row = &alpha[y * width..(y + 1) * width];
                    for &a in &row[sx0..sx1] {
                        total += 1;
                        if a >= ALPHA_THRESHOLD {
                            filled += 1;
                        }
                    }
                }

                if total > 0 && filled * 2 >= total {
                    let bit = gy * FINGERPRINT_DIM + gx;
                    silhouette[bit / 64] |= 1u64 << (bit % 64);
                    active_bits += 1;
                }
            }
        }

        if active_bits == 0 {
            return None;
        }

        let hx = ((hotspot.0 as f32 - min_x as f32) / bw as f32).clamp(0.0, 1.0);
        let hy = ((hotspot.1 as f32 - min_y as f32) / bh as f32).clamp(0.0, 1.0);
        let exact_hash = compute_hash(&silhouette, aspect_ratio);

        Some(Self {
            exact_hash,
            silhouette,
            active_bits,
            aspect_ratio,
            hotspot_norm: (hx, hy),
        })
    }

    /// Computes Jaccard (IoU) similarity between two silhouettes in `0.0..=1.0`.
    pub fn similarity(&self, other: &Self) -> f32 {
        let mut intersection = 0u32;
        let mut union = 0u32;
        for i in 0..4 {
            intersection += (self.silhouette[i] & other.silhouette[i]).count_ones();
            union += (self.silhouette[i] | other.silhouette[i]).count_ones();
        }
        if union == 0 {
            0.0
        } else {
            intersection as f32 / union as f32
        }
    }

    /// Formats this fingerprint as a copy-pasteable Rust literal for built-in templates.
    pub fn format_rust_literal(&self, label: &str) -> String {
        format!(
            "// {label}\nCursorFingerprint {{\n    exact_hash: 0x{hash:016x},\n    silhouette: [\n        0x{s0:016x},\n        0x{s1:016x},\n        0x{s2:016x},\n        0x{s3:016x},\n    ],\n    active_bits: {bits},\n    aspect_ratio: {ar:.4},\n    hotspot_norm: ({hx:.4}, {hy:.4}),\n}}",
            hash = self.exact_hash,
            s0 = self.silhouette[0],
            s1 = self.silhouette[1],
            s2 = self.silhouette[2],
            s3 = self.silhouette[3],
            bits = self.active_bits,
            ar = self.aspect_ratio,
            hx = self.hotspot_norm.0,
            hy = self.hotspot_norm.1,
        )
    }

    fn aspect_compatible(&self, other: &Self) -> bool {
        if self.aspect_ratio <= 1e-4 || other.aspect_ratio <= 1e-4 {
            return false;
        }
        let ratio = if self.aspect_ratio >= other.aspect_ratio {
            self.aspect_ratio / other.aspect_ratio
        } else {
            other.aspect_ratio / self.aspect_ratio
        };
        ratio <= MAX_ASPECT_RATIO_FACTOR
    }
}

/// A named reference silhouette registered inside [`FingerprintRegistry`].
#[derive(Debug, Clone)]
pub struct FingerprintTemplate {
    pub kind: CursorKind,
    pub label: String,
    pub fingerprint: CursorFingerprint,
}

/// Extensible registry mapping runtime `HCURSOR` silhouettes to semantic [`CursorKind`]s.
///
/// Ships empty by default so future `.ffcpack` / app-specific templates can be
/// plugged in without changing the Win32 tracker loop.
#[derive(Debug, Clone)]
pub struct FingerprintRegistry {
    exact: HashMap<u64, CursorKind>,
    templates: Vec<FingerprintTemplate>,
    min_similarity: f32,
}

impl Default for FingerprintRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl FingerprintRegistry {
    pub fn new() -> Self {
        Self::with_min_similarity(DEFAULT_MIN_SIMILARITY)
    }

    /// Creates a registry pre-populated with built-in templates collected on Windows Chromium.
    ///
    /// Collected via `Filide-Fluctus-Cursor.exe --dump-fingerprints`.
    pub fn with_builtin_templates() -> Self {
        let mut reg = Self::new();

        // Zoom lens (zoom-in / zoom-out share the same outer alpha silhouette;
        // interior +/- tie-breaking can be added on top of this silhouette match).
        reg.register(
            CursorKind::ZoomIn,
            "win-chromium-zoom",
            CursorFingerprint {
                exact_hash: 0x2d334c13a1700eb7,
                silhouette: [
                    0x07fe07fe03fc00f0,
                    0x0fff0fff0fff0fff,
                    0x1cf00ffc07fe07fe,
                    0x4000e00070003800,
                ],
                active_bits: 127,
                aspect_ratio: 1.0000,
                hotspot_norm: (0.3750, 0.3750),
            },
        );
        reg.register(
            CursorKind::Grab,
            "win-chromium-grab",
            CursorFingerprint {
                exact_hash: 0x748b785b6a80cf89,
                silhouette: [
                    0x1bf01bf01b300700,
                    0xffe0ffe0dfe0fbe0,
                    0x3ffc7ffe7fff7ff7,
                    0x0fe01fe01ff03ff8,
                ],
                active_bits: 157,
                aspect_ratio: 1.0000,
                hotspot_norm: (0.5833, 0.5833),
            },
        );
        reg.register(
            CursorKind::Grabbing,
            "win-chromium-grabbing",
            CursorFingerprint {
                exact_hash: 0x2c42d930158d3414,
                silhouette: [
                    0xfff83ff83ff803c0,
                    0xfffffffcfff8fff8,
                    0xffffffffffffffff,
                    0x1ff83ff83ffc3ffc,
                ],
                active_bits: 204,
                aspect_ratio: 1.0000,
                hotspot_norm: (0.5556, 0.4444),
            },
        );
        reg.register(
            CursorKind::Copy,
            "win-chromium-copy",
            CursorFingerprint {
                exact_hash: 0xbad07e1787a2eb5a,
                silhouette: [
                    0x7c3ffe0f7c0f1000,
                    0x0fff03ff11ff38ff,
                    0x03ef03ff01ff1fff,
                    0x06000f000f8007c3,
                ],
                active_bits: 134,
                aspect_ratio: 0.7188,
                hotspot_norm: (0.0435, 0.0625),
            },
        );
        reg.register(
            CursorKind::Alias,
            "win-chromium-alias",
            CursorFingerprint {
                exact_hash: 0xa2da378230a5b230,
                silhouette: [
                    0xfe3ffc0ffc03fc00,
                    0x07ff1bff1cffde3f,
                    0x03ff01ff1fff0fff,
                    0x06000f0007c307c3,
                ],
                active_bits: 147,
                aspect_ratio: 0.6970,
                hotspot_norm: (0.0435, 0.0909),
            },
        );
        reg.register(
            CursorKind::Cell,
            "win-chromium-cell",
            CursorFingerprint {
                exact_hash: 0x9a3e1c6028588539,
                silhouette: [
                    0x0fe00fe00fe007e0,
                    0xffffffffffff0fe0,
                    0xfffeffffffffffff,
                    0x0fe00fe00fe00fe0,
                ],
                active_bits: 173,
                aspect_ratio: 1.0000,
                hotspot_norm: (0.5000, 0.5000),
            },
        );

        reg
    }

    pub fn with_min_similarity(min_similarity: f32) -> Self {
        Self {
            exact: HashMap::new(),
            templates: Vec::new(),
            min_similarity: min_similarity.clamp(0.5, 1.0),
        }
    }

    pub fn len(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    pub fn min_similarity(&self) -> f32 {
        self.min_similarity
    }

    /// Registers a reference template for `kind`.
    pub fn register(
        &mut self,
        kind: CursorKind,
        label: impl Into<String>,
        fingerprint: CursorFingerprint,
    ) {
        self.exact.entry(fingerprint.exact_hash).or_insert(kind);
        self.templates.push(FingerprintTemplate {
            kind,
            label: label.into(),
            fingerprint,
        });
    }

    /// Attempts O(1) exact hash matching, then falls back to silhouette IoU scoring.
    pub fn match_fingerprint(&self, fp: &CursorFingerprint) -> Option<(CursorKind, f32)> {
        if let Some(&kind) = self.exact.get(&fp.exact_hash) {
            return Some((kind, 1.0));
        }

        let mut best: Option<(CursorKind, f32)> = None;
        for tpl in &self.templates {
            if !fp.aspect_compatible(&tpl.fingerprint) {
                continue;
            }
            let score = fp.similarity(&tpl.fingerprint);
            if score >= self.min_similarity {
                match best {
                    Some((_, best_score)) if score <= best_score => {}
                    _ => best = Some((tpl.kind, score)),
                }
            }
        }
        best
    }
}

fn compute_hash(silhouette: &[u64; 4], aspect_ratio: f32) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = FNV_OFFSET;
    for word in silhouette {
        for b in word.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    let aspect_bucket = (aspect_ratio * 10.0).round().clamp(1.0, 200.0) as u16;
    for b in aspect_bucket.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Captured cursor fingerprint plus optional interior disambiguation hints.
#[derive(Debug, Clone, Copy)]
pub struct CapturedCursor {
    pub fingerprint: CursorFingerprint,
    /// When the cursor has a magnifying-glass interior, distinguishes `+` vs `-`.
    pub zoom_hint: Option<CursorKind>,
}

/// Distinguishes `zoom-in` (`+`) from `zoom-out` (`-`) by comparing vertical vs.
/// horizontal stroke contrast inside the lens around `hotspot`.
///
/// Works for both light-lens and dark-lens cursors and scales with bounding box size.
pub fn classify_zoom_from_bgra(
    width: usize,
    height: usize,
    bgra: &[u8],
    alpha: &[u8],
    hotspot: (u32, u32),
) -> Option<CursorKind> {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 || alpha.len() < width * height {
        return None;
    }

    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;
    for y in 0..height {
        let row = &alpha[y * width..(y + 1) * width];
        for (x, &a) in row.iter().enumerate() {
            if a >= ALPHA_THRESHOLD {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if !found {
        return None;
    }

    let bw = (max_x - min_x + 1) as f32;
    let bh = (max_y - min_y + 1) as f32;
    let lens_size = bw.min(bh);
    if lens_size < 10.0 {
        return None;
    }

    let cx = hotspot.0 as isize;
    let cy = hotspot.1 as isize;
    let arm_d = (lens_size * 0.16).round().max(2.0) as isize;
    let diag_d = (lens_size * 0.15).round().max(2.0) as isize;

    let sample_luma = |x: isize, y: isize| -> Option<f32> {
        if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
            return None;
        }
        let idx = (y as usize) * width + (x as usize);
        if alpha[idx] < ALPHA_THRESHOLD {
            return None;
        }
        let px = &bgra[idx * 4..idx * 4 + 4];
        // Rec. 601 approximate luminance from BGRA.
        Some(0.114 * px[0] as f32 + 0.587 * px[1] as f32 + 0.299 * px[2] as f32)
    };

    let avg = |pts: &[(isize, isize)]| -> Option<f32> {
        let mut sum = 0.0f32;
        let mut cnt = 0u32;
        for &(x, y) in pts {
            if let Some(l) = sample_luma(x, y) {
                sum += l;
                cnt += 1;
            }
        }
        (cnt > 0).then(|| sum / cnt as f32)
    };

    // Sample a small band on each vertical/horizontal arm to tolerate 1px offsets.
    let horiz = avg(&[(cx - arm_d, cy), (cx + arm_d, cy)])?;
    let vert = avg(&[(cx, cy - arm_d), (cx, cy + arm_d)])?;
    let diag = avg(&[
        (cx - diag_d, cy - diag_d),
        (cx + diag_d, cy - diag_d),
        (cx - diag_d, cy + diag_d),
        (cx + diag_d, cy + diag_d),
    ])?;

    let horiz_contrast = (horiz - diag).abs();
    let vert_contrast = (vert - diag).abs();
    if horiz_contrast < 15.0 {
        return None;
    }

    if vert_contrast >= horiz_contrast * 0.45 {
        Some(CursorKind::ZoomIn)
    } else {
        Some(CursorKind::ZoomOut)
    }
}

/// Captures a normalized [`CursorFingerprint`] directly from a live Win32 `HCURSOR`.
///
/// Uses `GetIconInfo` + `GetDIBits` and releases temporary GDI bitmaps before returning.
#[cfg(windows)]
pub fn capture_hcursor_with_hints(raw: isize) -> Option<CapturedCursor> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HCURSOR, ICONINFO};

    if raw == 0 {
        return None;
    }

    let mut info = ICONINFO::default();
    // SAFETY: Validating a live HCURSOR handle via `GetIconInfo`.
    if unsafe { GetIconInfo(HCURSOR(raw as *mut c_void), &mut info) }.is_err() {
        return None;
    }

    let result = (|| {
        let mut bm = BITMAP::default();
        let target_bmp = if !info.hbmColor.is_invalid() {
            info.hbmColor
        } else {
            info.hbmMask
        };
        if target_bmp.is_invalid() {
            return None;
        }
        // SAFETY: Querying dimensions of the bitmap returned by `GetIconInfo`.
        if unsafe { GetObjectW(target_bmp, size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut c_void)) } == 0 {
            return None;
        }

        let width = bm.bmWidth.max(0) as usize;
        let height = if !info.hbmColor.is_invalid() {
            bm.bmHeight.max(0) as usize
        } else {
            // Monochrome cursor mask stacks AND above XOR vertically.
            (bm.bmHeight.max(0) / 2) as usize
        };
        if width == 0 || height == 0 || width > 512 || height > 512 {
            return None;
        }

        // SAFETY: Temporary memory DC for `GetDIBits`.
        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return None;
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = vec![0u8; width * height * 4];
        let rows = if !info.hbmColor.is_invalid() {
            // SAFETY: `buf` holds `width * height` 32bpp pixels.
            unsafe {
                GetDIBits(
                    hdc,
                    info.hbmColor,
                    0,
                    height as u32,
                    Some(buf.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            }
        } else {
            // SAFETY: Extract the AND mask top half as opaque/transparent luminance.
            unsafe {
                GetDIBits(
                    hdc,
                    info.hbmMask,
                    0,
                    height as u32,
                    Some(buf.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            }
        };

        // SAFETY: Releasing temporary DC.
        unsafe {
            let _ = DeleteDC(hdc);
        }

        if rows == 0 {
            return None;
        }

        let alpha: Vec<u8> = if !info.hbmColor.is_invalid() {
            let has_alpha = buf.chunks_exact(4).any(|px| px[3] != 0);
            if has_alpha {
                buf.chunks_exact(4).map(|px| px[3]).collect()
            } else {
                // Legacy 32bpp color cursor without alpha channel: fall back to non-black.
                buf.chunks_exact(4)
                    .map(|px| if px[0] | px[1] | px[2] != 0 { 255 } else { 0 })
                    .collect()
            }
        } else {
            // In monochrome AND masks, 0 = opaque pixel, 255 = transparent.
            buf.chunks_exact(4).map(|px| 255u8.saturating_sub(px[0])).collect()
        };

        let fingerprint =
            CursorFingerprint::from_alpha_grid(width, height, &alpha, (info.xHotspot, info.yHotspot))?;
        let zoom_hint = if !info.hbmColor.is_invalid() {
            classify_zoom_from_bgra(width, height, &buf, &alpha, (info.xHotspot, info.yHotspot))
        } else {
            None
        };
        Some(CapturedCursor {
            fingerprint,
            zoom_hint,
        })
    })();

    // SAFETY: `GetIconInfo` creates bitmap copies that the caller must delete.
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }
    }

    result
}

/// Captures only the silhouette fingerprint (convenience wrapper over [`capture_hcursor_with_hints`]).
#[cfg(windows)]
pub fn capture_hcursor_fingerprint(raw: isize) -> Option<CursorFingerprint> {
    capture_hcursor_with_hints(raw).map(|c| c.fingerprint)
}

#[cfg(not(windows))]
pub fn capture_hcursor_with_hints(_raw: isize) -> Option<CapturedCursor> {
    None
}

#[cfg(not(windows))]
pub fn capture_hcursor_fingerprint(_raw: isize) -> Option<CursorFingerprint> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_rect_alpha(size: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> Vec<u8> {
        let mut alpha = vec![0u8; size * size];
        for y in y0..y1 {
            for x in x0..x1 {
                alpha[y * size + x] = 255;
            }
        }
        alpha
    }

    #[test]
    fn empty_alpha_returns_none() {
        let alpha = vec![0u8; 32 * 32];
        assert!(CursorFingerprint::from_alpha_grid(32, 32, &alpha, (0, 0)).is_none());
    }

    #[test]
    fn exact_hash_hit_returns_full_score() {
        let mut reg = FingerprintRegistry::new();
        let fp = CursorFingerprint::from_alpha_grid(
            32,
            32,
            &make_rect_alpha(32, 8, 6, 24, 26),
            (16, 16),
        )
        .unwrap();
        reg.register(CursorKind::Grab, "grab-32", fp);

        let matched = reg.match_fingerprint(&fp);
        assert_eq!(matched, Some((CursorKind::Grab, 1.0)));
    }

    #[test]
    fn scaled_silhouette_matches_above_threshold() {
        let mut reg = FingerprintRegistry::new();
        let base = CursorFingerprint::from_alpha_grid(
            32,
            32,
            &make_rect_alpha(32, 8, 8, 24, 24),
            (16, 16),
        )
        .unwrap();
        // Same square scaled to 48×48 with 1px missing corner (simulates DPI / AA drift).
        let mut scaled_alpha = make_rect_alpha(48, 12, 12, 36, 36);
        scaled_alpha[12 * 48 + 12] = 0;
        let scaled = CursorFingerprint::from_alpha_grid(48, 48, &scaled_alpha, (24, 24)).unwrap();

        reg.register(CursorKind::ColResize, "col-resize-tpl", base);
        let matched = reg.match_fingerprint(&scaled);
        assert!(matched.is_some());
        let (kind, score) = matched.unwrap();
        assert_eq!(kind, CursorKind::ColResize);
        assert!(score >= DEFAULT_MIN_SIMILARITY);
    }

    #[test]
    fn different_shape_is_rejected() {
        let mut reg = FingerprintRegistry::new();
        let tall_bar = CursorFingerprint::from_alpha_grid(
            32,
            32,
            &make_rect_alpha(32, 14, 2, 18, 30),
            (16, 16),
        )
        .unwrap();
        let wide_bar = CursorFingerprint::from_alpha_grid(
            32,
            32,
            &make_rect_alpha(32, 2, 14, 30, 18),
            (16, 16),
        )
        .unwrap();

        reg.register(CursorKind::ColResize, "col-bar", tall_bar);
        assert_eq!(reg.match_fingerprint(&wide_bar), None);
    }

    #[test]
    fn format_rust_literal_contains_hash_and_silhouette() {
        let fp = CursorFingerprint::from_alpha_grid(
            32,
            32,
            &make_rect_alpha(32, 8, 8, 24, 24),
            (16, 16),
        )
        .unwrap();
        let text = fp.format_rust_literal("grab");
        assert!(text.contains("CursorFingerprint {"));
        assert!(text.contains(&format!("0x{:016x}", fp.exact_hash)));
        assert!(text.contains("silhouette: ["));
    }

    #[test]
    fn builtin_templates_self_match() {
        let reg = FingerprintRegistry::with_builtin_templates();
        assert_eq!(reg.len(), 6);
        for tpl in &reg.templates {
            assert_eq!(reg.match_fingerprint(&tpl.fingerprint), Some((tpl.kind, 1.0)));
        }
    }

    fn make_zoom_bgra(plus: bool, dark_lens: bool) -> (Vec<u8>, Vec<u8>) {
        let size = 32usize;
        let bg = if dark_lens { 24u8 } else { 245u8 };
        let fg = if dark_lens { 245u8 } else { 24u8 };
        let mut bgra = vec![0u8; size * size * 4];
        let mut alpha = vec![0u8; size * size];
        let cx = 12i32;
        let cy = 12i32;
        for y in 0..size {
            for x in 0..size {
                let dx = x as i32 - cx;
                let dy = y as i32 - cy;
                if dx * dx + dy * dy <= 10 * 10 {
                    let is_h = dy.abs() <= 1 && dx.abs() <= 5;
                    let is_v = plus && dx.abs() <= 1 && dy.abs() <= 5;
                    let lum = if is_h || is_v { fg } else { bg };
                    let idx = y * size + x;
                    alpha[idx] = 255;
                    bgra[idx * 4..idx * 4 + 4].copy_from_slice(&[lum, lum, lum, 255]);
                }
            }
        }
        (bgra, alpha)
    }

    #[test]
    fn zoom_interior_distinguishes_plus_and_minus_in_both_themes() {
        let (bgra_lp, a_lp) = make_zoom_bgra(true, false);
        assert_eq!(
            classify_zoom_from_bgra(32, 32, &bgra_lp, &a_lp, (12, 12)),
            Some(CursorKind::ZoomIn)
        );
        let (bgra_lm, a_lm) = make_zoom_bgra(false, false);
        assert_eq!(
            classify_zoom_from_bgra(32, 32, &bgra_lm, &a_lm, (12, 12)),
            Some(CursorKind::ZoomOut)
        );
        let (bgra_dp, a_dp) = make_zoom_bgra(true, true);
        assert_eq!(
            classify_zoom_from_bgra(32, 32, &bgra_dp, &a_dp, (12, 12)),
            Some(CursorKind::ZoomIn)
        );
        let (bgra_dm, a_dm) = make_zoom_bgra(false, true);
        assert_eq!(
            classify_zoom_from_bgra(32, 32, &bgra_dm, &a_dm, (12, 12)),
            Some(CursorKind::ZoomOut)
        );
    }
}
