#[cfg(target_os = "windows")]
pub(crate) fn apply_native_window_rounding(_cc: &eframe::CreationContext<'_>) {
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    // Disable Windows 11 automatic native rounding on frameless windows so the
    // app-drawn 14 px rounded frame is the sole source of window corners.
    const DWMWCP_DONOTROUND: i32 = 1;

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    let title: Vec<u16> = "Filide Fluctus Cursor\0".encode_utf16().collect();
    // SAFETY: `title` is null-terminated UTF-16; `pref` is a valid 4-byte i32 for DWM.
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if hwnd != 0 {
            let pref = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&pref as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

/// DX12's HWND swap chain is opaque, so clip the transparent shell corners in USER32.
#[cfg(windows)]
pub(crate) fn sync_window_region(ctx: &eframe::egui::Context, frame: &eframe::Frame) {
    use wgpu::rwh::{HasWindowHandle, RawWindowHandle};

    if frame.wgpu_render_state().is_none() {
        return;
    }
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return;
    };
    let scale = ctx.pixels_per_point();
    let size = ctx.screen_rect().size() * scale;
    let radius = if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        0
    } else {
        (f32::from(super::LayoutTokens::WINDOW_CORNER_RADIUS) * scale).round() as i32
    };
    let key = (size.x.round() as i32, size.y.round() as i32, radius);
    let id = eframe::egui::Id::new(("window_region", window.hwnd));
    if ctx.data(|data| data.get_temp(id)) == Some(key) {
        return;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(hwnd: isize, region: isize, redraw: i32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRoundRectRgn(x: i32, y: i32, right: i32, bottom: i32, w: i32, h: i32) -> isize;
        fn DeleteObject(object: isize) -> i32;
    }

    // SAFETY: The frame owns this HWND. USER32 takes ownership of a non-null
    // region only on success. Passing null removes the clip when maximized.
    unsafe {
        let region = if radius == 0 {
            0
        } else {
            let diameter = 2 * radius;
            let region = CreateRoundRectRgn(0, 0, key.0 + 1, key.1 + 1, diameter, diameter);
            if region == 0 {
                return;
            }
            region
        };
        if SetWindowRgn(window.hwnd.get(), region, 1) == 0 {
            if region != 0 {
                DeleteObject(region);
            }
            return;
        }
    }
    ctx.data_mut(|data| data.insert_temp(id, key));
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn apply_native_window_rounding(_cc: &eframe::CreationContext<'_>) {}
