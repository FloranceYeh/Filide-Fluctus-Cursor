use crate::PlatformError;

/// Click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE`) topmost overlay window.
#[derive(Debug)]
pub struct OverlayWindow {
    width_px: u32,
    height_px: u32,
    #[cfg(windows)]
    hwnd: windows::Win32::Foundation::HWND,
}

#[cfg(windows)]
impl OverlayWindow {
    pub fn new(width_px: u32, height_px: u32) -> Result<Self, PlatformError> {
        use std::mem::size_of;
        use windows::core::w;
        use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, RegisterClassExW, WNDCLASSEXW, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        };

        unsafe extern "system" fn overlay_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: Default window procedure safely handles all standard messages.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        // SAFETY: Passing `None` returns the current module instance handle.
        let hmodule = unsafe { GetModuleHandleW(None) }
            .map_err(|err| PlatformError::Win32(format!("GetModuleHandleW failed: {err}")))?;
        let hinstance = HINSTANCE(hmodule.0);
        let class_name = w!("FilideFluctusOverlayClass");

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..Default::default()
        };

        // SAFETY: `wc` is fully initialized with a static null-terminated class name.
        let _ = unsafe { RegisterClassExW(&wc) };

        let ex_style =
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;

        // SAFETY: Creating a popup layered click-through window owned by this process.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("Filide Fluctus Overlay"),
                WS_POPUP,
                0,
                0,
                width_px as i32,
                height_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("CreateWindowExW failed: {err}")))?;

        Ok(Self {
            width_px,
            height_px,
            hwnd,
        })
    }

    pub fn hwnd_raw(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn show(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        // SAFETY: `self.hwnd` is valid and owned by this struct.
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        // SAFETY: `self.hwnd` is valid and owned by this struct.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// Excludes or includes this overlay window in screenshots/screen captures
    /// using `SetWindowDisplayAffinity` (`WDA_EXCLUDEFROMCAPTURE` requires Win10 2004+).
    pub fn set_exclude_from_capture(&self, exclude: bool) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        };
        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: `self.hwnd` is valid and owned by this struct.
        unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) }
            .map_err(|err| PlatformError::Win32(format!("SetWindowDisplayAffinity failed: {err}")))
    }

    pub fn reposition(&self, x: i32, y: i32) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE,
        };
        // SAFETY: Moves the overlay without activating it or changing its dimensions.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("SetWindowPos failed: {err}")))
    }

    pub fn ensure_topmost(&self) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        };
        // SAFETY: Re-asserts topmost z-order without moving, resizing, or activating.
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("SetWindowPos(TOPMOST) failed: {err}")))
    }

    /// Presents a premultiplied RGBA pixel buffer with per-pixel alpha via `UpdateLayeredWindow`.
    /// Note: Windows DIB expects BGRA byte order, so R/B channels are swapped during copy.
    pub fn present_rgba_premultiplied(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dst_x: i32,
        dst_y: i32,
    ) -> Result<(), PlatformError> {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::Foundation::{POINT, SIZE};
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
            SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            BLENDFUNCTION, DIB_RGB_COLORS,
        };
        use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

        let expected = (width as usize) * (height as usize) * 4;
        if pixels.len() < expected {
            return Err(PlatformError::Win32(
                "pixel buffer smaller than dimensions".to_owned(),
            ));
        }

        // SAFETY: Acquiring screen DC for creating a compatible memory DC.
        let screen_dc = unsafe { GetDC(None) };
        // SAFETY: Creating a memory DC compatible with the screen.
        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creates a 32-bit top-down DIB section owned by this call.
        let hbmp = unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(|err| {
                // SAFETY: Clean up DCs on failure.
                unsafe {
                    let _ = DeleteDC(mem_dc);
                    ReleaseDC(None, screen_dc);
                }
                PlatformError::Win32(format!("CreateDIBSection failed: {err}"))
            })?;

        if !bits.is_null() {
            // SAFETY: `bits` points to `expected` writable bytes allocated by CreateDIBSection.
            let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), expected) };
            for (d, s) in dst
                .chunks_exact_mut(4)
                .zip(pixels[..expected].chunks_exact(4))
            {
                d[0] = s[2]; // B
                d[1] = s[1]; // G
                d[2] = s[0]; // R
                d[3] = s[3]; // A
            }
        }

        // SAFETY: Selecting our newly created DIB into `mem_dc`.
        let old_obj = unsafe { SelectObject(mem_dc, hbmp) };
        let dst_pt = POINT { x: dst_x, y: dst_y };
        let src_pt = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        // SAFETY: Updates the layered window with per-pixel alpha from `mem_dc`.
        let result = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                screen_dc,
                Some(&dst_pt),
                Some(&size),
                mem_dc,
                Some(&src_pt),
                windows::Win32::Foundation::COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        };

        // SAFETY: Restore old GDI object and free all temporary GDI resources.
        unsafe {
            let _ = SelectObject(mem_dc, old_obj);
            let _ = DeleteObject(hbmp);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
        }

        result.map_err(|err| PlatformError::Win32(format!("UpdateLayeredWindow failed: {err}")))
    }
}

#[cfg(windows)]
impl Drop for OverlayWindow {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;
        if !self.hwnd.0.is_null() {
            // SAFETY: We exclusively own `self.hwnd` and destroy it once on drop.
            let _ = unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

#[cfg(not(windows))]
impl OverlayWindow {
    pub fn new(width_px: u32, height_px: u32) -> Result<Self, PlatformError> {
        Ok(Self {
            width_px,
            height_px,
        })
    }

    pub fn hwnd_raw(&self) -> isize {
        0
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn show(&self) {}

    pub fn hide(&self) {}

    pub fn set_exclude_from_capture(&self, _exclude: bool) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn reposition(&self, _x: i32, _y: i32) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn ensure_topmost(&self) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn present_rgba_premultiplied(
        &self,
        _width: u32,
        _height: u32,
        _pixels: &[u8],
        _dst_x: i32,
        _dst_y: i32,
    ) -> Result<(), PlatformError> {
        Ok(())
    }
}

/// Pumps pending Win32 messages on the calling thread without blocking.
/// Returns `false` if `WM_QUIT` was received.
#[cfg(windows)]
pub fn pump_messages() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_QUIT,
    };

    let mut msg = MSG::default();
    // SAFETY: Standard non-blocking Win32 message pump on the UI/tray owner thread.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        if msg.message == WM_QUIT {
            return false;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

#[cfg(not(windows))]
pub fn pump_messages() -> bool {
    true
}
