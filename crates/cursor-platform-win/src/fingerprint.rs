//! Lightweight cursor silhouette fingerprinting & template matching.
//!
//! Non-standard cursors created at runtime by browsers, editors, or shell tools
//! (e.g. `grab`, `col-resize`, `zoom-in`) have no standard `IDC_*` handle ID.
//! This module extracts a compact 32×32 normalized silhouette bitmask + exact
//! FNV-1a hash so `CursorTracker` can match them cheaply and cache the result
//! per `HCURSOR` handle.

use std::collections::HashMap;

use cursor_core::CursorKind;

/// Side length of the normalized silhouette grid (`32 × 32 = 1024` bits).
pub const FINGERPRINT_DIM: usize = 32;

/// Number of `u64` words required to store `FINGERPRINT_DIM * FINGERPRINT_DIM` bits.
pub const SILHOUETTE_WORDS: usize = (FINGERPRINT_DIM * FINGERPRINT_DIM) / 64;

/// Default minimum Jaccard (IoU) similarity required to accept a fuzzy match.
pub const DEFAULT_MIN_SIMILARITY: f32 = 0.86;

/// Maximum allowed bounding-box aspect ratio divergence (`max(r1/r2, r2/r1)`).
const MAX_ASPECT_RATIO_FACTOR: f32 = 1.35;

/// Alpha cutoff (`0..=255`) used to binarize cursor silhouettes.
const ALPHA_THRESHOLD: u8 = 96;

/// Compact, DPI-tolerant fingerprint of a cursor's visible silhouette.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorFingerprint {
    /// FNV-1a hash of the normalized 32×32 silhouette, dark-pixel `luma_mask`, and quantized aspect ratio.
    pub exact_hash: u64,
    /// Row-major 32×32 binary mask packed into 16 × `u64` (1024 bits).
    pub silhouette: [u64; SILHOUETTE_WORDS],
    /// Row-major 32×32 dark-pixel mask inside `silhouette` (distinguishes opaque `+` vs `-` zoom cursors).
    pub luma_mask: [u64; SILHOUETTE_WORDS],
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
        Self::from_bgra_grid(width, height, None, alpha, hotspot)
    }

    /// Builds a normalized 32×32 fingerprint from a row-major 8-bit alpha plane and optional
    /// BGRA color buffer. When `bgra` is provided, also extracts a dark-pixel `luma_mask`
    /// so solid-filled cursors with identical alpha (e.g. `zoom-in` `+` vs `zoom-out` `-`)
    /// get distinct hashes and silhouettes.
    pub fn from_bgra_grid(
        width: usize,
        height: usize,
        bgra: Option<&[u8]>,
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

        let mut silhouette = [0u64; SILHOUETTE_WORDS];
        let mut active_bits = 0u32;

        for gy in 0..FINGERPRINT_DIM {
            let sy0 = min_y + (gy * bh) / FINGERPRINT_DIM;
            let sy1 = (min_y + ((gy + 1) * bh) / FINGERPRINT_DIM)
                .max(sy0 + 1)
                .min(height);
            for gx in 0..FINGERPRINT_DIM {
                let sx0 = min_x + (gx * bw) / FINGERPRINT_DIM;
                let sx1 = (min_x + ((gx + 1) * bw) / FINGERPRINT_DIM)
                    .max(sx0 + 1)
                    .min(width);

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
            // Very thin 1px cursors (e.g. col-resize / row-resize) can miss the 50%
            // cell-coverage cutoff; retry with any-hit coverage so they aren't dropped.
            for gy in 0..FINGERPRINT_DIM {
                let sy0 = min_y + (gy * bh) / FINGERPRINT_DIM;
                let sy1 = (min_y + ((gy + 1) * bh) / FINGERPRINT_DIM)
                    .max(sy0 + 1)
                    .min(height);
                for gx in 0..FINGERPRINT_DIM {
                    let sx0 = min_x + (gx * bw) / FINGERPRINT_DIM;
                    let sx1 = (min_x + ((gx + 1) * bw) / FINGERPRINT_DIM)
                        .max(sx0 + 1)
                        .min(width);
                    let mut hit = false;
                    for y in sy0..sy1 {
                        let row = &alpha[y * width..(y + 1) * width];
                        if row[sx0..sx1].iter().any(|&a| a >= ALPHA_THRESHOLD) {
                            hit = true;
                            break;
                        }
                    }
                    if hit {
                        let bit = gy * FINGERPRINT_DIM + gx;
                        silhouette[bit / 64] |= 1u64 << (bit % 64);
                        active_bits += 1;
                    }
                }
            }
            if active_bits == 0 {
                return None;
            }
        }

        let mut luma_mask = [0u64; SILHOUETTE_WORDS];
        if let Some(buf) = bgra.filter(|b| b.len() >= width * height * 4) {
            let mut cell_lumas = [f32::NAN; FINGERPRINT_DIM * FINGERPRINT_DIM];
            let mut sum_luma = 0.0f32;
            let mut min_luma = f32::INFINITY;
            let mut max_luma = f32::NEG_INFINITY;
            let mut count_luma = 0u32;

            for gy in 0..FINGERPRINT_DIM {
                let sy0 = min_y + (gy * bh) / FINGERPRINT_DIM;
                let sy1 = (min_y + ((gy + 1) * bh) / FINGERPRINT_DIM)
                    .max(sy0 + 1)
                    .min(height);
                for gx in 0..FINGERPRINT_DIM {
                    let bit = gy * FINGERPRINT_DIM + gx;
                    if (silhouette[bit / 64] & (1u64 << (bit % 64))) == 0 {
                        continue;
                    }
                    let sx0 = min_x + (gx * bw) / FINGERPRINT_DIM;
                    let sx1 = (min_x + ((gx + 1) * bw) / FINGERPRINT_DIM)
                        .max(sx0 + 1)
                        .min(width);
                    let mut csum = 0.0f32;
                    let mut ccnt = 0u32;
                    for y in sy0..sy1 {
                        let row = &alpha[y * width..(y + 1) * width];
                        for x in sx0..sx1 {
                            if row[x] >= ALPHA_THRESHOLD {
                                let p = &buf[(y * width + x) * 4..(y * width + x) * 4 + 4];
                                let l = 0.114 * p[0] as f32 + 0.587 * p[1] as f32 + 0.299 * p[2] as f32;
                                csum += l;
                                ccnt += 1;
                            }
                        }
                    }
                    if ccnt > 0 {
                        let cl = csum / ccnt as f32;
                        cell_lumas[bit] = cl;
                        sum_luma += cl;
                        min_luma = min_luma.min(cl);
                        max_luma = max_luma.max(cl);
                        count_luma += 1;
                    }
                }
            }

            if count_luma > 0 && (max_luma - min_luma) >= 24.0 {
                let threshold = sum_luma / count_luma as f32;
                for (bit, &cl) in cell_lumas.iter().enumerate() {
                    if !cl.is_nan() && cl < threshold {
                        luma_mask[bit / 64] |= 1u64 << (bit % 64);
                    }
                }
            }
        }

        let hx = ((hotspot.0 as f32 - min_x as f32) / bw as f32).clamp(0.0, 1.0);
        let hy = ((hotspot.1 as f32 - min_y as f32) / bh as f32).clamp(0.0, 1.0);
        let exact_hash = compute_hash(&silhouette, &luma_mask, aspect_ratio);

        Some(Self {
            exact_hash,
            silhouette,
            luma_mask,
            active_bits,
            aspect_ratio,
            hotspot_norm: (hx, hy),
        })
    }

    /// Computes Jaccard (IoU) similarity between two silhouettes in `0.0..=1.0`.
    pub fn similarity(&self, other: &Self) -> f32 {
        let mut sil_inter = 0u32;
        let mut sil_union = 0u32;
        let mut lum_inter = 0u32;
        let mut lum_union = 0u32;
        for i in 0..SILHOUETTE_WORDS {
            sil_inter += (self.silhouette[i] & other.silhouette[i]).count_ones();
            sil_union += (self.silhouette[i] | other.silhouette[i]).count_ones();
            lum_inter += (self.luma_mask[i] & other.luma_mask[i]).count_ones();
            lum_union += (self.luma_mask[i] | other.luma_mask[i]).count_ones();
        }
        let sil_iou = if sil_union == 0 {
            0.0
        } else {
            sil_inter as f32 / sil_union as f32
        };
        if lum_union == 0 {
            sil_iou
        } else {
            let lum_iou = lum_inter as f32 / lum_union as f32;
            sil_iou * 0.5 + lum_iou * 0.5
        }
    }

    /// Formats this fingerprint as a copy-pasteable Rust literal for built-in templates.
    pub fn format_rust_literal(&self, label: &str) -> String {
        let mut sil = String::new();
        for word in &self.silhouette {
            sil.push_str(&format!("        0x{word:016x},\n"));
        }
        let mut lum = String::new();
        for word in &self.luma_mask {
            lum.push_str(&format!("        0x{word:016x},\n"));
        }
        format!(
            "// {label}\nCursorFingerprint {{\n    exact_hash: 0x{hash:016x},\n    silhouette: [\n{sil}    ],\n    luma_mask: [\n{lum}    ],\n    active_bits: {bits},\n    aspect_ratio: {ar:.4},\n    hotspot_norm: ({hx:.4}, {hy:.4}),\n}}",
            hash = self.exact_hash,
            sil = sil,
            lum = lum,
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
    /// Optional per-template IoU similarity override (`None` uses registry default).
    pub min_similarity: Option<f32>,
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

    /// Creates a registry pre-populated with built-in templates from `crate::cursor_mappings`.
    pub fn with_builtin_templates() -> Self {
        let mut reg = Self::new();
        crate::cursor_mappings::register_builtin_fingerprints(&mut reg);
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
        self.register_with_similarity(kind, label, fingerprint, None);
    }

    /// Registers a reference template for `kind` with an optional per-template
    /// minimum IoU similarity threshold.
    pub fn register_with_similarity(
        &mut self,
        kind: CursorKind,
        label: impl Into<String>,
        fingerprint: CursorFingerprint,
        min_similarity: Option<f32>,
    ) {
        self.exact.entry(fingerprint.exact_hash).or_insert(kind);
        self.templates.push(FingerprintTemplate {
            kind,
            label: label.into(),
            fingerprint,
            min_similarity: min_similarity.map(|v| v.clamp(0.5, 1.0)),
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
            let threshold = tpl.min_similarity.unwrap_or(self.min_similarity);
            let score = fp.similarity(&tpl.fingerprint);
            if score >= threshold {
                match best {
                    Some((_, best_score)) if score <= best_score => {}
                    _ => best = Some((tpl.kind, score)),
                }
            }
        }
        best
    }
}

fn compute_hash(
    silhouette: &[u64; SILHOUETTE_WORDS],
    luma_mask: &[u64; SILHOUETTE_WORDS],
    aspect_ratio: f32,
) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = FNV_OFFSET;
    for word in silhouette {
        for b in word.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    for word in luma_mask {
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

/// Captures a normalized [`CursorFingerprint`] directly from a live Win32 `HCURSOR`.
///
/// Uses `GetIconInfo` + `GetDIBits` and releases temporary GDI bitmaps before returning.
#[cfg(windows)]
pub fn capture_hcursor_fingerprint(raw: isize) -> Option<CursorFingerprint> {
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
        if unsafe {
            GetObjectW(
                target_bmp,
                size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut _ as *mut c_void),
            )
        } == 0
        {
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

        let read_mask_alpha = |hdc, mask_bmp, w: usize, h: usize| -> Option<(Vec<u8>, Vec<u8>)> {
            let mut mask_bm = BITMAP::default();
            // SAFETY: Query dimensions of `hbmMask` returned by `GetIconInfo`.
            if unsafe {
                GetObjectW(
                    mask_bmp,
                    size_of::<BITMAP>() as i32,
                    Some(&mut mask_bm as *mut _ as *mut c_void),
                )
            } == 0
            {
                return None;
            }
            let mask_full_h = mask_bm.bmHeight.max(0) as usize;
            if mask_full_h < h || mask_full_h > 1024 {
                return None;
            }
            let mut mask_bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(mask_full_h as i32), // top-down full height (AND above XOR)
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut mask_buf = vec![0u8; w * mask_full_h * 4];
            // SAFETY: `mask_buf` holds `w * mask_full_h` 32bpp pixels.
            let got = unsafe {
                GetDIBits(
                    hdc,
                    mask_bmp,
                    0,
                    mask_full_h as u32,
                    Some(mask_buf.as_mut_ptr().cast()),
                    &mut mask_bmi,
                    DIB_RGB_COLORS,
                )
            };
            if got == 0 {
                return None;
            }
            let has_xor = mask_full_h >= h * 2;
            let mut out_alpha = vec![0u8; w * h];
            let mut out_bgra = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let px_idx = y * w + x;
                    let and_val = mask_buf[px_idx * 4];
                    let xor_val = if has_xor {
                        mask_buf[((y + h) * w + x) * 4]
                    } else {
                        0
                    };
                    // Standard Win32 monochrome cursor truth table:
                    //   AND=0, XOR=0 => opaque black
                    //   AND=0, XOR=1 => opaque white
                    //   AND=1, XOR=1 => inverted screen pixel (common on col/row-resize)
                    //   AND=1, XOR=0 => transparent
                    if and_val < 128 {
                        out_alpha[px_idx] = 255;
                        let shade = if xor_val >= 128 { 255u8 } else { 0u8 };
                        out_bgra[px_idx * 4..px_idx * 4 + 4]
                            .copy_from_slice(&[shade, shade, shade, 255]);
                    } else if xor_val >= 128 {
                        out_alpha[px_idx] = 255;
                        out_bgra[px_idx * 4..px_idx * 4 + 4].copy_from_slice(&[40, 40, 40, 255]);
                    }
                }
            }
            Some((out_alpha, out_bgra))
        };

        let mut buf = vec![0u8; width * height * 4];
        let alpha: Vec<u8> = if !info.hbmColor.is_invalid() {
            // SAFETY: `buf` holds `width * height` 32bpp pixels.
            let rows = unsafe {
                GetDIBits(
                    hdc,
                    info.hbmColor,
                    0,
                    height as u32,
                    Some(buf.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            if rows == 0 {
                unsafe {
                    let _ = DeleteDC(hdc);
                }
                return None;
            }
            let has_alpha = buf.chunks_exact(4).any(|px| px[3] != 0);
            if has_alpha {
                buf.chunks_exact(4).map(|px| px[3]).collect()
            } else {
                // Legacy 32bpp color cursor without alpha channel: combine non-black RGB with hbmMask.
                let mut a: Vec<u8> = buf
                    .chunks_exact(4)
                    .map(|px| if px[0] | px[1] | px[2] != 0 { 255 } else { 0 })
                    .collect();
                if !info.hbmMask.is_invalid() {
                    if let Some((mask_a, mask_bgra)) =
                        read_mask_alpha(hdc, info.hbmMask, width, height)
                    {
                        for (i, (&m, dst)) in mask_a.iter().zip(a.iter_mut()).enumerate() {
                            if m > *dst {
                                *dst = m;
                                buf[i * 4..i * 4 + 4]
                                    .copy_from_slice(&mask_bgra[i * 4..i * 4 + 4]);
                            }
                        }
                    }
                }
                a
            }
        } else {
            let Some((mask_a, mask_bgra)) = read_mask_alpha(hdc, info.hbmMask, width, height) else {
                unsafe {
                    let _ = DeleteDC(hdc);
                }
                return None;
            };
            buf = mask_bgra;
            mask_a
        };

        // SAFETY: Releasing temporary DC.
        unsafe {
            let _ = DeleteDC(hdc);
        }

        CursorFingerprint::from_bgra_grid(
            width,
            height,
            Some(buf.as_slice()),
            &alpha,
            (info.xHotspot, info.yHotspot),
        )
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
        assert_eq!(reg.len(), crate::cursor_mappings::BUILTIN_FINGERPRINTS.len());
        for tpl in &reg.templates {
            assert_eq!(
                reg.match_fingerprint(&tpl.fingerprint),
                Some((tpl.kind, 1.0))
            );
        }
    }

    #[test]
    fn thin_one_pixel_col_resize_extracts_non_empty_fingerprint() {
        let (w, h) = (32usize, 32usize);
        let mut alpha = vec![0u8; w * h];
        // Vertical 1px bar at x = 16
        for y in 4..28 {
            alpha[y * w + 16] = 255;
        }
        let fp = CursorFingerprint::from_alpha_grid(w, h, &alpha, (16, 16))
            .expect("1px vertical line should produce a fingerprint");
        assert!(fp.active_bits > 0);
    }

    #[test]
    fn solid_zoom_plus_and_minus_have_distinct_luma_masks_and_hashes() {
        let w = 32usize;
        let h = 32usize;
        let cx = 15isize;
        let cy = 15isize;
        let mut alpha = vec![0u8; w * h];
        let mut bgra_plus = vec![0u8; w * h * 4];
        let mut bgra_minus = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let dx = x as isize - cx;
                let dy = y as isize - cy;
                if dx * dx + dy * dy <= 10 * 10 {
                    let i = y * w + x;
                    alpha[i] = 255;
                    bgra_plus[i * 4..i * 4 + 4].copy_from_slice(&[245, 245, 245, 255]);
                    bgra_minus[i * 4..i * 4 + 4].copy_from_slice(&[245, 245, 245, 255]);
                }
            }
        }
        // Horizontal bar on both
        for x in (cx - 5)..=(cx + 5) {
            let i = (cy as usize) * w + (x as usize);
            bgra_plus[i * 4..i * 4 + 4].copy_from_slice(&[20, 20, 20, 255]);
            bgra_minus[i * 4..i * 4 + 4].copy_from_slice(&[20, 20, 20, 255]);
        }
        // Vertical bar on plus only
        for y in (cy - 5)..=(cy + 5) {
            let i = (y as usize) * w + (cx as usize);
            bgra_plus[i * 4..i * 4 + 4].copy_from_slice(&[20, 20, 20, 255]);
        }
        let fp_plus = CursorFingerprint::from_bgra_grid(w, h, Some(&bgra_plus), &alpha, (15, 15)).unwrap();
        let fp_minus = CursorFingerprint::from_bgra_grid(w, h, Some(&bgra_minus), &alpha, (15, 15)).unwrap();
        assert_eq!(fp_plus.silhouette, fp_minus.silhouette);
        assert_ne!(fp_plus.luma_mask, fp_minus.luma_mask);
        assert_ne!(fp_plus.exact_hash, fp_minus.exact_hash);
    }

}
