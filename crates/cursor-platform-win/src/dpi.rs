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

/// Returns the effective DPI of the monitor containing physical screen point `(x, y)`.
///
/// Falls back to [`system_dpi`] if `shcore.dll` / `GetDpiForMonitor` is unavailable.
pub fn dpi_for_point(x: i32, y: i32) -> u32 {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::mem::transmute;
        use windows::core::{s, w};
        use windows::Win32::Foundation::{FreeLibrary, POINT};
        use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        // SAFETY: `MONITOR_DEFAULTTONEAREST` always returns a valid handle on desktops with >= 1 monitor.
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        if hmon.is_invalid() {
            return system_dpi();
        }

        // Dynamic lookup avoids adding a `Win32_UI_HiDpi` feature or hard `shcore.dll` link requirement.
        type GetDpiForMonitorFn =
            unsafe extern "system" fn(*mut c_void, i32, *mut u32, *mut u32) -> i32;

        static GET_DPI_FN: std::sync::OnceLock<Option<GetDpiForMonitorFn>> =
            std::sync::OnceLock::new();
        let func = *GET_DPI_FN.get_or_init(|| {
            let module = unsafe { LoadLibraryW(w!("shcore.dll")) }.ok()?;
            let proc = unsafe { GetProcAddress(module, s!("GetDpiForMonitor")) };
            match proc {
                Some(p) => {
                    // Intentionally keep `shcore.dll` loaded for the lifetime of the process.
                    Some(unsafe {
                        transmute::<unsafe extern "system" fn() -> isize, GetDpiForMonitorFn>(p)
                    })
                }
                None => {
                    unsafe {
                        let _ = FreeLibrary(module);
                    }
                    None
                }
            }
        });

        if let Some(get_dpi) = func {
            let mut dpi_x = 0u32;
            let mut dpi_y = 0u32;
            // MDT_EFFECTIVE_DPI = 0, S_OK = 0
            if unsafe { get_dpi(hmon.0, 0, &mut dpi_x, &mut dpi_y) } == 0 && dpi_x > 0 {
                return dpi_x;
            }
        }
        system_dpi()
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (x, y);
        96
    }
}
