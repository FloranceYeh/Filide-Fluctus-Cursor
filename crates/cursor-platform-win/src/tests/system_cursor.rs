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

#[test]
fn blank_cursor_row_bytes_are_word_aligned() {
    assert_eq!(blank_cursor_row_bytes(16), 2);
    assert_eq!(blank_cursor_row_bytes(32), 4);
    assert_eq!(blank_cursor_row_bytes(40), 6);
    assert_eq!(blank_cursor_row_bytes(48), 6);
    assert_eq!(blank_cursor_row_bytes(64), 8);
}

#[cfg(windows)]
#[test]
fn blank_cursor_creation_and_visibility_detection() {
    use std::ffi::c_void;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateCursor, CreateIconIndirect, DestroyCursor, HCURSOR, ICONINFO,
    };

    assert_eq!(is_hcursor_blank(0), None);

    let host_dims = blank_cursor_dimensions();
    for (w, h) in [(32, 32), (40, 40), (48, 48), (64, 64), host_dims] {
        let Ok(cursor) = create_blank_cursor(w, h) else {
            panic!("create_blank_cursor({w}, {h}) failed");
        };
        assert_eq!(
            is_hcursor_blank(cursor.0 as isize),
            Some(true),
            "expected blank cursor {w}x{h} to be detected as transparent"
        );
        // SAFETY: `cursor` was created locally by `create_blank_cursor`.
        let _ = unsafe { DestroyCursor(cursor) };
    }

    // 1bpp opaque black pixel (AND=0, XOR=0).
    let mut opaque_and = [0xFFu8; 128];
    opaque_and[0] = 0x7F;
    let zero_xor = [0x00u8; 128];
    // SAFETY: Both masks are 32x32 1bpp = 128 bytes.
    let Ok(opaque_cursor) = (unsafe {
        CreateCursor(
            None,
            0,
            0,
            32,
            32,
            opaque_and.as_ptr().cast(),
            zero_xor.as_ptr().cast(),
        )
    }) else {
        panic!("CreateCursor for opaque cursor failed");
    };
    assert_eq!(is_hcursor_blank(opaque_cursor.0 as isize), Some(false));
    let _ = unsafe { DestroyCursor(opaque_cursor) };

    // 1bpp inverted pixel (AND=1, XOR=1, as used by monochrome IDC_IBEAM / IDC_CROSS).
    let all_and = [0xFFu8; 128];
    let mut inverted_xor = [0x00u8; 128];
    inverted_xor[0] = 0x80;
    // SAFETY: Both masks are 32x32 1bpp = 128 bytes.
    let Ok(inverted_cursor) = (unsafe {
        CreateCursor(
            None,
            0,
            0,
            32,
            32,
            all_and.as_ptr().cast(),
            inverted_xor.as_ptr().cast(),
        )
    }) else {
        panic!("CreateCursor for inverted cursor failed");
    };
    assert_eq!(is_hcursor_blank(inverted_cursor.0 as isize), Some(false));
    let _ = unsafe { DestroyCursor(inverted_cursor) };

    // 32bpp ARGB cursor with a single visible pixel.
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: 32,
            biHeight: -32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    // SAFETY: Creates a temporary 32x32 32bpp DIB section.
    let Ok(color_bmp) =
        (unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) })
    else {
        panic!("CreateDIBSection failed");
    };
    if !bits.is_null() {
        // SAFETY: `bits` points to 32 * 32 * 4 writable bytes.
        let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), 32 * 32 * 4) };
        dst.fill(0);
        dst[0..4].copy_from_slice(&[255, 255, 255, 255]);
    }
    // SAFETY: Temporary monochrome mask bitmap.
    let mask_bmp = unsafe { CreateBitmap(32, 32, 1, 1, None) };
    let icon_info = ICONINFO {
        fIcon: BOOL(0),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    // SAFETY: Creates a local cursor and immediately frees source bitmaps.
    let hicon = unsafe { CreateIconIndirect(&icon_info) };
    unsafe {
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
    }
    let Ok(hicon) = hicon else {
        panic!("CreateIconIndirect failed");
    };
    let argb_cursor = HCURSOR(hicon.0);
    assert_eq!(is_hcursor_blank(argb_cursor.0 as isize), Some(false));
    let _ = unsafe { DestroyCursor(argb_cursor) };
}
