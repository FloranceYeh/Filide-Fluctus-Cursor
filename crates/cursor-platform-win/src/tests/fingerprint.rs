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

#[test]
fn ole_drag_templates_have_unique_hashes_and_distinguish_copy_from_link() {
    use std::collections::HashSet;

    let builtins = crate::cursor_mappings::BUILTIN_FINGERPRINTS;
    let mut hashes = HashSet::new();
    for def in builtins {
        assert!(
            hashes.insert(def.fingerprint.exact_hash),
            "duplicate exact_hash for {}",
            def.label
        );
    }

    let expected = [
        ("win-ole-drag-none", CursorKind::NotAllowed),
        ("win-ole-drag-move", CursorKind::Grabbing),
        ("win-ole-drag-copy", CursorKind::Copy),
        ("win-ole-drag-link", CursorKind::Alias),
        ("win-ole-drag-scroll-move", CursorKind::Grabbing),
        ("win-ole-drag-scroll-copy", CursorKind::Copy),
        ("win-ole-drag-scroll-link", CursorKind::Alias),
    ];
    for (label, kind) in expected {
        let found = builtins.iter().find(|d| d.label == label);
        assert_eq!(
            found.map(|d| d.kind),
            Some(kind),
            "missing or mismatched OLE template {label}"
        );
    }

    let find = |label: &str| {
        builtins
            .iter()
            .find(|d| d.label == label)
            .map(|d| d.fingerprint)
    };
    if let (Some(copy), Some(link)) = (find("win-ole-drag-copy"), find("win-ole-drag-link")) {
        assert!(copy.similarity(&copy) > copy.similarity(&link));
    }
    if let (Some(zin), Some(zout)) = (find("win-chromium-zoom-in"), find("win-chromium-zoom-out")) {
        assert!(zin.similarity(&zin) > zin.similarity(&zout));
    }
}

#[test]
fn luma_similarity_tolerates_one_cell_cross_dpi_outline_shift() {
    fn render_outlined_box(size: usize, with_cross: bool) -> Option<CursorFingerprint> {
        let mut alpha = vec![0u8; size * size];
        let mut bgra = vec![0u8; size * size * 4];
        let pad = size / 8;
        let hi = size - pad;
        let border = (size / 32).max(1);
        for y in pad..hi {
            for x in pad..hi {
                let i = y * size + x;
                alpha[i] = 255;
                let on_edge =
                    x < pad + border || x >= hi - border || y < pad + border || y >= hi - border;
                let on_cross = with_cross
                    && ((x as isize - (size / 2) as isize).abs() <= border as isize
                        || (y as isize - (size / 2) as isize).abs() <= border as isize);
                let px = if on_edge || on_cross {
                    [20, 20, 20, 255]
                } else {
                    [245, 245, 245, 255]
                };
                bgra[i * 4..i * 4 + 4].copy_from_slice(&px);
            }
        }
        CursorFingerprint::from_bgra_grid(size, size, Some(&bgra), &alpha, (0, 0))
    }

    let (Some(base), Some(scaled), Some(crossed)) = (
        render_outlined_box(32, false),
        render_outlined_box(48, false),
        render_outlined_box(48, true),
    ) else {
        panic!("synthetic cursor grids should produce fingerprints");
    };
    let scaled_score = base.similarity(&scaled);
    let crossed_score = base.similarity(&crossed);
    assert!(
        scaled_score >= DEFAULT_MIN_SIMILARITY,
        "expected scaled outline similarity >= {DEFAULT_MIN_SIMILARITY}, got {scaled_score}"
    );
    assert!(
        scaled_score > crossed_score,
        "expected scaled ({scaled_score}) > crossed ({crossed_score})"
    );
}

#[cfg(windows)]
#[test]
fn live_ole32_drag_cursors_match_builtin_templates_at_common_dpis() {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_AS_DATAFILE};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyCursor, LoadImageW, HCURSOR, IMAGE_CURSOR, IMAGE_FLAGS,
    };

    // SAFETY: Loads system `ole32.dll` read-only as a datafile for resource inspection.
    let Ok(module) = (unsafe { LoadLibraryExW(w!("ole32.dll"), None, LOAD_LIBRARY_AS_DATAFILE) })
    else {
        panic!("failed to load ole32.dll as datafile");
    };
    let mut fp_cfg = crate::fingerprint_store::FingerprintConfigFile::default();
    let reg = fp_cfg.build_registry();
    let cases = [
        (1usize, CursorKind::NotAllowed),
        (2, CursorKind::Grabbing),
        (3, CursorKind::Copy),
        (4, CursorKind::Alias),
        (5, CursorKind::Grabbing),
        (6, CursorKind::Copy),
        (7, CursorKind::Alias),
    ];

    let mut ole2_32px = None;
    for (id, expected) in cases {
        for size in [32i32, 40, 48, 64] {
            // SAFETY: Loads cursor resource `id` from `ole32.dll` and destroys it after capture.
            let Ok(handle) = (unsafe {
                LoadImageW(
                    module,
                    PCWSTR(id as *const u16),
                    IMAGE_CURSOR,
                    size,
                    size,
                    IMAGE_FLAGS(0),
                )
            }) else {
                panic!("LoadImageW failed for ole32.dll #{id} at {size}px");
            };
            let fp = capture_hcursor_fingerprint(handle.0 as isize);
            // SAFETY: Handle was returned by non-shared `LoadImageW`.
            let _ = unsafe { DestroyCursor(HCURSOR(handle.0)) };
            let Some(fp) = fp else {
                panic!("capture_hcursor_fingerprint returned None for ole32.dll #{id} at {size}px");
            };
            if id == 2 && size == 32 {
                ole2_32px = Some(fp);
            }
            let matched = reg.match_fingerprint(&fp);
            assert_eq!(
                matched.map(|(k, _)| k),
                Some(expected),
                "ole32.dll #{id} at {size}px matched {matched:?}, expected {expected:?}"
            );
        }
    }

    // SAFETY: Balances the `LoadLibraryExW` call above.
    let _ = unsafe { FreeLibrary(module) };

    // Verify user overrides on `win-ole-drag-move` propagate to host `ole32.dll` variants.
    let Some(move_def) = crate::cursor_mappings::BUILTIN_FINGERPRINTS
        .iter()
        .find(|d| d.label == "win-ole-drag-move")
    else {
        panic!("missing win-ole-drag-move builtin template");
    };
    let Some(ole2_fp) = ole2_32px else {
        panic!("missing ole32.dll #2 32px fingerprint");
    };
    fp_cfg.upsert_override(crate::fingerprint_store::BuiltinFingerprintOverride {
        exact_hash: move_def.fingerprint.exact_hash,
        target_kind: Some(CursorKind::Normal.id().to_owned()),
        enabled: Some(true),
        min_similarity: None,
    });
    assert_eq!(
        fp_cfg
            .build_registry()
            .match_fingerprint(&ole2_fp)
            .map(|(k, _)| k),
        Some(CursorKind::Normal)
    );
    fp_cfg.upsert_override(crate::fingerprint_store::BuiltinFingerprintOverride {
        exact_hash: move_def.fingerprint.exact_hash,
        target_kind: None,
        enabled: Some(false),
        min_similarity: None,
    });
    assert_ne!(
        fp_cfg
            .build_registry()
            .match_fingerprint(&ole2_fp)
            .map(|(k, _)| k),
        Some(CursorKind::Grabbing)
    );
}
