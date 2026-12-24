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
        // Calling RegisterClassExW twice returns 0 if already registered, which is benign here.
        let _ = unsafe { RegisterClassExW(&wc) };

        let ex_style = WS_EX_TOPMOST
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_NOACTIVATE
            | WS_EX_TOOLWINDOW;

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
        Ok(Self { width_px, height_px })
    }

    pub fn hwnd_raw(&self) -> isize {
        0
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn show(&self) {}

    pub fn hide(&self) {}

    pub fn reposition(&self, _x: i32, _y: i32) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn ensure_topmost(&self) -> Result<(), PlatformError> {
        Ok(())
    }
}
