use super::*;

#[test]
fn cursor_lease_starts_not_blank() {
    let backup_path = std::env::temp_dir().join(format!(
        "filide-new-cursor-backup-{}.json",
        std::process::id()
    ));
    let lease = SystemCursorLease::new(backup_path, "test-session".to_owned());
    assert!(!lease.is_hidden());
    assert!(!lease.is_blank());
}

#[test]
fn failed_restore_keeps_cursor_lease_active() {
    let backup_path = std::env::temp_dir().join(format!(
        "filide-missing-cursor-backup-{}.json",
        std::process::id()
    ));
    let _ = fs::remove_file(&backup_path);
    let mut lease = SystemCursorLease::new(backup_path, "test-session".to_owned());
    lease.active = true;
    lease.blank = true;

    assert!(lease.restore().is_err());
    assert!(lease.is_hidden());
    assert!(lease.is_blank());
    lease.blank = false;
    lease.active = false;
}

#[test]
fn cursor_hider_toggles_and_restores_on_drop() {
    let mut hider = SystemCursorHider::new();
    assert!(!hider.is_hidden());
    hider.set_hidden(true);
    assert!(hider.is_hidden());
    hider.set_hidden(false);
    assert!(!hider.is_hidden());
}

#[test]
fn static_cursor_crop_preserves_off_center_pixels_and_hotspot() {
    let src_w = 384u32;
    let src_h = 384u32;
    let src_hx = 192u32;
    let src_hy = 192u32;
    let mut rgba = vec![0u8; (src_w as usize) * (src_h as usize) * 4];
    let stride = (src_w as usize) * 4;
    // Simulates a 32x32 pack whose hotspot is at (2, 2), spanning [-2..30, -2..30] around hotspot.
    for y in 190..222u32 {
        for x in 190..222u32 {
            let off = (y as usize) * stride + (x as usize) * 4;
            rgba[off] = 200;
            rgba[off + 1] = 100;
            rgba[off + 2] = 50;
            rgba[off + 3] = 255;
        }
    }

    let img = StaticCursorImage::from_rendered_frame(
        CursorKind::Normal,
        src_w,
        src_h,
        &rgba,
        src_hx,
        src_hy,
    );
    assert_eq!(img.width, img.height);
    assert!((MIN_STATIC_CURSOR_SIZE..=MAX_STATIC_CURSOR_SIZE).contains(&img.width));

    let opaque_count = img.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
    assert_eq!(opaque_count, 32 * 32);

    let out_stride = (img.width as usize) * 4;
    for (dx, dy) in [(-2i32, -2i32), (29, -2), (-2, 29), (29, 29)] {
        let px = (img.hotspot_x as i32 + dx) as usize;
        let py = (img.hotspot_y as i32 + dy) as usize;
        assert_eq!(img.rgba[py * out_stride + px * 4 + 3], 255);
    }
}

#[test]
fn static_cursor_crop_downscales_oversized_content_within_windows_limit() {
    let src_w = 384u32;
    let src_h = 384u32;
    let mut rgba = vec![0u8; (src_w as usize) * (src_h as usize) * 4];
    let stride = (src_w as usize) * 4;
    // 300x280 filled box fully inside 384x384 containing hotspot (192, 192).
    for y in 40..320u32 {
        for x in 40..340u32 {
            let off = (y as usize) * stride + (x as usize) * 4;
            rgba[off + 3] = 255;
        }
    }

    let img =
        StaticCursorImage::from_rendered_frame(CursorKind::Normal, src_w, src_h, &rgba, 192, 192);
    assert_eq!(img.width, MAX_STATIC_CURSOR_SIZE);
    assert_eq!(img.height, MAX_STATIC_CURSOR_SIZE);
    assert!(img.hotspot_x < img.width && img.hotspot_y < img.height);
    let opaque_count = img.rgba.chunks_exact(4).filter(|px| px[3] > 0).count();
    assert!(opaque_count > 40_000);
}

#[test]
fn static_cursor_crop_handles_empty_frame_cleanly() {
    let img = StaticCursorImage::from_rendered_frame(CursorKind::Normal, 32, 32, &[], 5, 5);
    assert_eq!(img.width, MIN_STATIC_CURSOR_SIZE);
    assert_eq!(img.height, MIN_STATIC_CURSOR_SIZE);
    assert_eq!((img.hotspot_x, img.hotspot_y), (16, 16));

    let transparent = vec![0u8; 64 * 64 * 4];
    let img2 =
        StaticCursorImage::from_rendered_frame(CursorKind::Normal, 64, 64, &transparent, 10, 10);
    assert_eq!(img2.width, MIN_STATIC_CURSOR_SIZE);
    assert_eq!(img2.height, MIN_STATIC_CURSOR_SIZE);
    assert_eq!((img2.hotspot_x, img2.hotspot_y), (16, 16));
}
