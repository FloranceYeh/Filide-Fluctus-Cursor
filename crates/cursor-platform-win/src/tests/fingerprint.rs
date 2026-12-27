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
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn exact_hash_hit_returns_full_score() {
    let mut reg = FingerprintRegistry::new();
    let fp =
        CursorFingerprint::from_alpha_grid(32, 32, &make_rect_alpha(32, 8, 6, 24, 26), (16, 16))
            .unwrap();
    reg.register(CursorKind::Grab, "grab-32", fp);

    let matched = reg.match_fingerprint(&fp);
    assert_eq!(matched, Some((CursorKind::Grab, 1.0)));
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn scaled_silhouette_matches_above_threshold() {
    let mut reg = FingerprintRegistry::new();
    let base =
        CursorFingerprint::from_alpha_grid(32, 32, &make_rect_alpha(32, 8, 8, 24, 24), (16, 16))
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
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn different_shape_is_rejected() {
    let mut reg = FingerprintRegistry::new();
    let tall_bar =
        CursorFingerprint::from_alpha_grid(32, 32, &make_rect_alpha(32, 14, 2, 18, 30), (16, 16))
            .unwrap();
    let wide_bar =
        CursorFingerprint::from_alpha_grid(32, 32, &make_rect_alpha(32, 2, 14, 30, 18), (16, 16))
            .unwrap();

    reg.register(CursorKind::ColResize, "col-bar", tall_bar);
    assert_eq!(reg.match_fingerprint(&wide_bar), None);
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn format_rust_literal_contains_hash_and_silhouette() {
    let fp =
        CursorFingerprint::from_alpha_grid(32, 32, &make_rect_alpha(32, 8, 8, 24, 24), (16, 16))
            .unwrap();
    let text = fp.format_rust_literal("grab");
    assert!(text.contains("CursorFingerprint {"));
    assert!(text.contains(&format!("0x{:016x}", fp.exact_hash)));
    assert!(text.contains("silhouette: ["));
}

#[test]
fn builtin_templates_self_match() {
    let reg = FingerprintRegistry::with_builtin_templates();
    assert_eq!(
        reg.len(),
        crate::cursor_mappings::BUILTIN_FINGERPRINTS.len()
    );
    for tpl in &reg.templates {
        assert_eq!(
            reg.match_fingerprint(&tpl.fingerprint),
            Some((tpl.kind, 1.0))
        );
    }
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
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
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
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
    let fp_plus =
        CursorFingerprint::from_bgra_grid(w, h, Some(&bgra_plus), &alpha, (15, 15)).unwrap();
    let fp_minus =
        CursorFingerprint::from_bgra_grid(w, h, Some(&bgra_minus), &alpha, (15, 15)).unwrap();
    assert_eq!(fp_plus.silhouette, fp_minus.silhouette);
    assert_ne!(fp_plus.luma_mask, fp_minus.luma_mask);
    assert_ne!(fp_plus.exact_hash, fp_minus.exact_hash);
}
