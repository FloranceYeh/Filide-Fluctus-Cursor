/// Converts physical screen pixels to DPI-independent pixels (DIPs).
#[inline]
pub fn px_to_dip(px: f32, dpi: u32) -> f32 {
    if dpi == 0 {
        return px;
    }
    px * 96.0 / dpi as f32
}

/// Converts DPI-independent pixels (DIPs) to physical screen pixels.
#[inline]
pub fn dip_to_px(dip: f32, dpi: u32) -> f32 {
    if dpi == 0 {
        return dip;
    }
    dip * dpi as f32 / 96.0
}

/// Enables `PER_MONITOR_AWARE_V2` DPI awareness so `UpdateLayeredWindow` renders
/// 1:1 in physical pixels without blurry DWM bitmap stretching.
pub fn enable_per_monitor_dpi_awareness() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SetProcessDpiAwarenessContext(value: isize) -> i32;
        }
        // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
        unsafe {
            let _ = SetProcessDpiAwarenessContext(-4);
        }
    }
}

/// Returns the system DPI (96 = 100%, 120 = 125%, 144 = 150%, 192 = 200%).
pub fn system_dpi() -> u32 {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetDpiForSystem() -> u32;
        }
        let dpi = unsafe { GetDpiForSystem() };
        if dpi > 0 {
            dpi
        } else {
            96
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        96
    }
}
