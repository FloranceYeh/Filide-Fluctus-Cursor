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

#[cfg(not(target_os = "windows"))]
pub(crate) fn apply_native_window_rounding(_cc: &eframe::CreationContext<'_>) {}
