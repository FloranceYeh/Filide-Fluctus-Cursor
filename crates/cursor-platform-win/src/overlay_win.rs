use crate::PlatformError;

#[cfg(windows)]
static CURSOR_SCHEME_INVALIDATED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
mod screen_sampler;

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PixelRect {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

#[cfg(windows)]
impl PixelRect {
    fn full(width: u32, height: u32) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        }
    }

    fn occupied(pixels: &[u8], width: u32) -> Option<Self> {
        if width == 0 {
            return None;
        }
        Self::full(width, (pixels.len() / 4 / width as usize) as u32).occupied_in(pixels, width)
    }

    /// Keep the window in place if the complete new footprint fits. The source
    /// canvas still uses the sampled hotspot, including on negative monitors.
    fn place(
        self,
        origin: (i32, i32),
        previous: Option<(i32, i32)>,
        size: (u32, u32),
    ) -> (Self, (i32, i32)) {
        if let Some(prev) = previous {
            let dx = i64::from(origin.0) - i64::from(prev.0);
            let dy = i64::from(origin.1) - i64::from(prev.1);
            let left = i64::from(self.left) + dx;
            let top = i64::from(self.top) + dy;
            let right = i64::from(self.right) + dx;
            let bottom = i64::from(self.bottom) + dy;
            if left >= 0 && top >= 0 && right <= i64::from(size.0) && bottom <= i64::from(size.1) {
                return (
                    Self {
                        left: left as u32,
                        top: top as u32,
                        right: right as u32,
                        bottom: bottom as u32,
                    },
                    prev,
                );
            }
        }
        (self, origin)
    }

    fn occupied_in(self, pixels: &[u8], width: u32) -> Option<Self> {
        let mut bounds = None;
        for y in self.top..self.bottom {
            let mut row = pixels[self.row(y, width)].chunks_exact(4);
            let Some(first) = row.position(|p| p[3] != 0) else {
                continue;
            };
            let left = self.left + first as u32;
            let right = row
                .rposition(|p| p[3] != 0)
                .map_or(left + 1, |n| left + n as u32 + 2);
            bounds = Some(
                Self {
                    left,
                    top: y,
                    right,
                    bottom: y + 1,
                }
                .union(bounds),
            );
        }
        bounds
    }

    fn row(self, y: u32, width: u32) -> std::ops::Range<usize> {
        let offset = y as usize * width as usize;
        (offset + self.left as usize) * 4..(offset + self.right as usize) * 4
    }

    fn union(self, other: Option<Self>) -> Self {
        let Some(other) = other else { return self };
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

#[cfg(windows)]
struct BackingSurface {
    mem_dc: windows::Win32::Graphics::Gdi::HDC,
    hbmp: windows::Win32::Graphics::Gdi::HBITMAP,
    old_obj: windows::Win32::Graphics::Gdi::HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
    occupied: Option<PixelRect>,
}

#[cfg(windows)]
impl std::fmt::Debug for BackingSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackingSurface")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

#[cfg(windows)]
impl BackingSurface {
    fn new(width: u32, height: u32) -> Result<Box<Self>, PlatformError> {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, GetDC, ReleaseDC, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        };

        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| PlatformError::Win32("overlay dimensions overflow".to_owned()))?;
        if expected == 0 {
            return Err(PlatformError::Win32(
                "overlay dimensions must be non-zero".to_owned(),
            ));
        }

        // SAFETY: Acquiring screen DC only to create a compatible memory DC.
        let screen_dc = unsafe { GetDC(None) };
        if screen_dc.0.is_null() {
            return Err(PlatformError::Win32("GetDC(None) returned null".to_owned()));
        }
        // SAFETY: Creates a memory DC compatible with the screen.
        let mem_dc = unsafe { CreateCompatibleDC(screen_dc) };
        if mem_dc.0.is_null() {
            // SAFETY: Releases the screen DC acquired above.
            unsafe {
                ReleaseDC(None, screen_dc);
            }
            return Err(PlatformError::Win32(
                "CreateCompatibleDC returned null".to_owned(),
            ));
        }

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

        let mut raw_bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creates a persistent 32-bit top-down DIB section owned by this surface.
        let hbmp =
            unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut raw_bits, None, 0) }
                .map_err(|err| {
                    // SAFETY: Clean up DCs on failure.
                    unsafe {
                        let _ = DeleteDC(mem_dc);
                        ReleaseDC(None, screen_dc);
                    }
                    PlatformError::Win32(format!("CreateDIBSection failed: {err}"))
                })?;

        // SAFETY: Release screen DC once the compatible DIB is created.
        unsafe {
            ReleaseDC(None, screen_dc);
        }

        if raw_bits.is_null() {
            // SAFETY: Clean up allocated GDI objects on failure.
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(hbmp);
                let _ = DeleteDC(mem_dc);
            }
            return Err(PlatformError::Win32(
                "CreateDIBSection returned null pixel buffer".to_owned(),
            ));
        }

        let bits = raw_bits.cast::<u8>();
        // SAFETY: `bits` points to `expected` writable bytes allocated by CreateDIBSection.
        unsafe {
            std::ptr::write_bytes(bits, 0, expected);
        }
        // SAFETY: Selecting our newly created DIB into `mem_dc`.
        let old_obj = unsafe { SelectObject(mem_dc, hbmp) };

        Ok(Box::new(Self {
            mem_dc,
            hbmp,
            old_obj,
            bits,
            width,
            height,
            occupied: None,
        }))
    }

    fn byte_len(&self) -> usize {
        (self.width as usize) * (self.height as usize) * 4
    }

    /// The window and DIB keep a fixed origin throughout a cursor animation. Include
    /// the previous bounds in the copy so pixels vacated by the new pose become clear.
    fn update_rgba(&mut self, pixels: &[u8], crop: bool) -> Option<PixelRect> {
        let current = if crop {
            PixelRect::occupied(pixels, self.width)
        } else {
            Some(PixelRect::full(self.width, self.height))
        };
        let previous = std::mem::replace(&mut self.occupied, current);
        let dirty = current.map(|rect| rect.union(previous)).or(previous)?;
        let stride = self.width as usize * 4;
        // SAFETY: The DIB has byte_len() writable bytes and is owned by this surface.
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_len()) };
        let mut changed = false;
        for y in dirty.top..dirty.bottom {
            let row = y as usize * stride;
            let range = row + dirty.left as usize * 4..row + dirty.right as usize * 4;
            let src = pixels[range.clone()].chunks_exact(4);
            for (d, s) in dst[range].chunks_exact_mut(4).zip(src) {
                let bgra = [s[2], s[1], s[0], s[3]];
                changed |= d != bgra;
                d.copy_from_slice(&bgra);
            }
        }
        changed.then_some(dirty)
    }

    /// Copy only the comet footprint. The vacated area must also be submitted
    /// even when the new footprint no longer overlaps the old one.
    fn update_comet(&mut self, pixels: &[u8], src: PixelRect, dest: PixelRect) -> PixelRect {
        let previous = self.occupied.replace(dest);
        // SAFETY: Both rectangles have been checked against this DIB. It is exclusively owned.
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_len()) };
        if let Some(old) = previous {
            for y in old.top..old.bottom {
                dst[old.row(y, self.width)].fill(0);
            }
        }
        self.write_region(pixels, src, dest);
        dest.union(previous)
    }

    fn write_region(&mut self, pixels: &[u8], src: PixelRect, dest: PixelRect) {
        // SAFETY: The owned DIB remains valid and exclusively borrowed for this copy.
        let dst = unsafe { std::slice::from_raw_parts_mut(self.bits, self.byte_len()) };
        for (sy, dy) in (src.top..src.bottom).zip(dest.top..dest.bottom) {
            let from = pixels[src.row(sy, self.width)].chunks_exact(4);
            let to = dst[dest.row(dy, self.width)].chunks_exact_mut(4);
            for (d, s) in to.zip(from) {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
        }
    }

    fn clear_transparent(&mut self) {
        self.occupied = None;
        let expected = self.byte_len();
        // SAFETY: `self.bits` remains valid for `expected` writable bytes until Drop.
        unsafe {
            std::ptr::write_bytes(self.bits, 0, expected);
        }
    }

    fn blit_to(&self, dst_dc: windows::Win32::Graphics::Gdi::HDC) -> Result<(), PlatformError> {
        self.blit_region(dst_dc, PixelRect::full(self.width, self.height))
    }

    fn blit_region(
        &self,
        dst_dc: windows::Win32::Graphics::Gdi::HDC,
        rect: PixelRect,
    ) -> Result<(), PlatformError> {
        use windows::Win32::Graphics::Gdi::{BitBlt, GdiFlush, SRCCOPY};
        // SAFETY: Copies our 32bpp top-down premultiplied BGRA surface into `dst_dc`.
        unsafe {
            BitBlt(
                dst_dc,
                rect.left as i32,
                rect.top as i32,
                (rect.right - rect.left) as i32,
                (rect.bottom - rect.top) as i32,
                self.mem_dc,
                rect.left as i32,
                rect.top as i32,
                SRCCOPY,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("BitBlt failed: {err}")))?;
        // Complete batched reads of the DIB before the next CPU write.
        unsafe { GdiFlush() }
            .ok()
            .map_err(|err| PlatformError::Win32(format!("GdiFlush failed: {err}")))
    }
}

#[cfg(windows)]
impl Drop for BackingSurface {
    fn drop(&mut self) {
        use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, SelectObject};
        // SAFETY: Restore previous GDI object and release owned DIB and memory DC once.
        unsafe {
            let _ = SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.hbmp);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

/// Click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE`) topmost overlay window.
///
/// Uses `SetLayeredWindowAttributes(255)` + full-bleed DWM glass (`DwmExtendFrameIntoClientArea`)
/// with a persistent 32bpp premultiplied BGRA DIB blitted via `BitBlt`, instead of
/// `UpdateLayeredWindow`, because Windows 10 rejects `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`
/// on `UpdateLayeredWindow` windows with `ERROR_NOT_ENOUGH_MEMORY` (error 8).
#[derive(Debug)]
pub struct OverlayWindow {
    width_px: u32,
    height_px: u32,
    exclude_from_capture: bool,
    visible: bool,
    #[cfg(windows)]
    last_pos: Option<(i32, i32)>,
    #[cfg(windows)]
    hwnd: windows::Win32::Foundation::HWND,
    #[cfg(windows)]
    backing: Box<BackingSurface>,
    #[cfg(windows)]
    sampler: Option<screen_sampler::Sampler>,
    #[cfg(windows)]
    invert_buf: Vec<u8>,
    #[cfg(windows)]
    invert_threshold: u8,
    #[cfg(windows)]
    needs_full_present: bool,
}

#[cfg(windows)]
fn extend_dwm_glass(hwnd: windows::Win32::Foundation::HWND) -> Result<(), PlatformError> {
    use windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
    use windows::Win32::UI::Controls::MARGINS;

    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    // SAFETY: `hwnd` is a valid top-level window handle and `margins` lives on the stack.
    unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) }
        .map_err(|err| PlatformError::Win32(format!("DwmExtendFrameIntoClientArea failed: {err}")))
}

#[cfg(windows)]
impl OverlayWindow {
    pub fn new(width_px: u32, height_px: u32) -> Result<Self, PlatformError> {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::core::w;
        use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
            DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWM_WINDOW_CORNER_PREFERENCE,
        };
        use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassExW,
            SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, LWA_ALPHA,
            SW_SHOWNOACTIVATE, WM_DWMCOMPOSITIONCHANGED, WM_ERASEBKGND, WM_PAINT, WNDCLASSEXW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
            WS_POPUP,
        };

        unsafe extern "system" fn overlay_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if msg == windows::Win32::UI::WindowsAndMessaging::WM_DISPLAYCHANGE {
                crate::refresh::display_changed();
                CURSOR_SCHEME_INVALIDATED.store(true, std::sync::atomic::Ordering::Release);
            } else if matches!(
                msg,
                windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE
                    | windows::Win32::UI::WindowsAndMessaging::WM_THEMECHANGED
            ) {
                CURSOR_SCHEME_INVALIDATED.store(true, std::sync::atomic::Ordering::Release);
            }
            match msg {
                WM_ERASEBKGND => LRESULT(1),
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    // SAFETY: Standard BeginPaint/EndPaint pair for WM_PAINT.
                    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
                    // SAFETY: `GWLP_USERDATA` is either 0 or points to our live boxed `BackingSurface`,
                    // and is cleared before `DestroyWindow` and before dropping the surface.
                    let ptr =
                        unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const BackingSurface;
                    if !ptr.is_null() && !hdc.0.is_null() {
                        let surface = unsafe { &*ptr };
                        let _ = surface.blit_to(hdc);
                    }
                    unsafe {
                        let _ = EndPaint(hwnd, &ps);
                    }
                    LRESULT(0)
                }
                WM_DWMCOMPOSITIONCHANGED => {
                    let _ = extend_dwm_glass(hwnd);
                    LRESULT(0)
                }
                // SAFETY: Default window procedure safely handles all other standard messages.
                _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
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

        let backing = match BackingSurface::new(width_px, height_px) {
            Ok(surface) => surface,
            Err(err) => {
                // SAFETY: Destroy the window created above before returning the error.
                let _ = unsafe { DestroyWindow(hwnd) };
                return Err(err);
            }
        };

        let backing_ptr = (&*backing as *const BackingSurface) as isize;
        // SAFETY: `backing` is heap-allocated via `Box` and cleared in `Drop` before freeing.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, backing_ptr) };

        // Start fully transparent via LWA alpha=0 so we can show the window once here and avoid
        // synthetic WM_MOUSEMOVE / WM_SETCURSOR messages from future ShowWindow(SW_HIDE/SW_SHOW*).
        if let Err(err) = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA) } {
            // SAFETY: Clear user data before destroying the window on initialization failure.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
            }
            return Err(PlatformError::Win32(format!(
                "SetLayeredWindowAttributes failed: {err}"
            )));
        }

        if let Err(err) = extend_dwm_glass(hwnd) {
            // SAFETY: Clear user data before destroying the window on initialization failure.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
            }
            return Err(err);
        }

        // Defensively suppress Windows 11 rounded corners and accent borders;
        // unsupported on Windows 10, so errors are ignored.
        let corner_pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND;
        // SAFETY: Passing a valid pointer matching the attribute's byte size.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
                size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
            )
        };
        let border_color: u32 = DWMWA_COLOR_NONE;
        // SAFETY: Passing a valid pointer matching the attribute's byte size.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_color as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            )
        };

        // Show once while alpha=0; subsequent show()/hide() toggle LWA_ALPHA only.
        // SAFETY: `hwnd` is a valid layered no-activate window owned by this struct.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };

        Ok(Self {
            width_px,
            height_px,
            exclude_from_capture: false,
            visible: false,
            last_pos: None,
            hwnd,
            backing,
            sampler: None,
            invert_buf: Vec::new(),
            invert_threshold: u8::MAX,
            needs_full_present: true,
        })
    }

    pub fn hwnd_raw(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn is_excluded_from_capture(&self) -> bool {
        self.exclude_from_capture
    }

    /// Consumes whether Windows notified the overlay that display settings, themes, or
    /// system cursor settings changed since the last poll.
    pub fn take_cursor_scheme_invalidated(&self) -> bool {
        CURSOR_SCHEME_INVALIDATED.swap(false, std::sync::atomic::Ordering::AcqRel)
    }

    /// Excludes or includes this overlay window from screenshots and screen capture
    /// using `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` (Windows 10 2004+).
    ///
    /// Deliberately never falls back to `WDA_MONITOR`, which would paint a solid black box
    /// into screenshots on older Windows builds.
    pub fn set_exclude_from_capture(&mut self, exclude: bool) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        };

        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        // SAFETY: `self.hwnd` is a valid top-level window owned by this struct.
        unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) }.map_err(|err| {
            PlatformError::Win32(format!(
                "SetWindowDisplayAffinity(exclude={exclude}) failed: {err}"
            ))
        })?;
        if self.exclude_from_capture != exclude {
            self.sampler = None;
        }
        self.exclude_from_capture = exclude;
        Ok(())
    }

    pub fn show(&mut self) {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::UI::WindowsAndMessaging::{SetLayeredWindowAttributes, LWA_ALPHA};
        if self.visible {
            return;
        }
        // SAFETY: `self.hwnd` is valid and owned by this struct; toggling LWA_ALPHA avoids
        // synthetic WM_MOUSEMOVE / WM_SETCURSOR messages caused by ShowWindow.
        if unsafe { SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA) }.is_ok() {
            self.visible = true;
        }
    }

    pub fn hide(&mut self) {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
        use windows::Win32::UI::WindowsAndMessaging::{SetLayeredWindowAttributes, LWA_ALPHA};

        self.sampler = None;
        if !self.visible {
            return;
        }
        // SAFETY: Hide via alpha=0 instead of SW_HIDE so underlying windows never receive
        // synthetic WM_MOUSEMOVE / WM_SETCURSOR that cancel "Hide pointer while typing".
        if unsafe { SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 0, LWA_ALPHA) }.is_ok() {
            self.visible = false;
        }
        // Clear the backing surface while alpha=0 so the next `show()` never flashes a stale frame.
        self.backing.clear_transparent();
        self.needs_full_present = true;
        // SAFETY: Acquires and releases the window DC to push the cleared transparent buffer.
        let hdc = unsafe { GetDC(self.hwnd) };
        if !hdc.0.is_null() {
            let _ = self.backing.blit_to(hdc);
            unsafe {
                ReleaseDC(self.hwnd, hdc);
            }
        }
    }

    pub fn reposition(&mut self, x: i32, y: i32) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
        };
        if self.last_pos == Some((x, y)) {
            return Ok(());
        }
        // SAFETY: Moves the overlay without activating it or changing its dimensions.
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            )
        }
        .map_err(|err| PlatformError::Win32(format!("SetWindowPos failed: {err}")))?;
        self.last_pos = Some((x, y));
        Ok(())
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

    /// Presents a premultiplied RGBA pixel buffer with per-pixel alpha via our persistent
    /// 32bpp BGRA DIB backing surface and `BitBlt(SRCCOPY)` over DWM full-bleed glass.
    /// Note: Windows DIB expects BGRA byte order, so R/B channels are swapped during copy.
    pub fn present_rgba_premultiplied(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        dst_x: i32,
        dst_y: i32,
    ) -> Result<(), PlatformError> {
        self.present_frame_at(width, height, pixels, false, || (dst_x, dst_y))
    }

    /// Late-latch the cursor's actual screen point after the pixel copy, with a safe sampled fallback.
    pub fn present_cursor_frame(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        sampled: (i32, i32),
    ) -> Result<(), PlatformError> {
        self.present_cursor_canvas(width, height, pixels, sampled, true)
    }

    /// Submit only the occupied portion of a cursor canvas. Trails must keep the
    /// sampled anchor used by their screen-relative history.
    pub fn present_cursor_canvas(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        sampled: (i32, i32),
        late_latch: bool,
    ) -> Result<(), PlatformError> {
        self.present_cursor_canvas_with_invert(width, height, pixels, None, sampled, late_latch)
    }

    /// Set the maximum path/background luma difference for inversion.
    pub fn set_invert_threshold(&mut self, threshold: u8) {
        self.invert_threshold = threshold;
    }

    /// The renderer supplies conservative half-open bounds for a fully formed
    /// comet. A transition, resize or absent bounds uses the normal canvas path.
    pub fn present_cursor_region(
        &mut self,
        size: (u32, u32),
        pixels: &[u8],
        invert_mask: Option<&[u8]>,
        sampled: (i32, i32),
        late_latch: bool,
        bounds: Option<cursor_core::presentation::CometBounds>,
    ) -> Result<(), PlatformError> {
        let (width, height) = size;
        let Some(area) = bounds.filter(|area| {
            let [l, t, r, b] = area.frame;
            let [x0, y0, x1, y1] = area.dot;
            !late_latch
                && size == self.size()
                && size == (self.backing.width, self.backing.height)
                && l < r
                && t < b
                && r <= width
                && b <= height
                && l <= x0
                && x0 < x1
                && x1 <= r
                && t <= y0
                && y0 < y1
                && y1 <= b
                && pixels.len() >= self.backing.byte_len()
        }) else {
            return self.present_cursor_canvas_with_invert(
                width,
                height,
                pixels,
                invert_mask,
                sampled,
                late_latch,
            );
        };
        let [left, top, right, bottom] = area.dot;
        let dot = PixelRect {
            left,
            top,
            right,
            bottom,
        };
        let [left, top, right, bottom] = area.frame;
        let src = PixelRect {
            left,
            top,
            right,
            bottom,
        };
        let origin = cursor_origin(None, sampled, width, height);
        let (dest, window) = src.place(origin, self.last_pos, size);
        let expected = self.backing.byte_len();
        let dirty = self.backing.update_comet(pixels, src, dest);
        let masked = invert_mask
            .filter(|m| m.len() == expected)
            .and_then(|mask| dot.occupied_in(mask, width).map(|rect| (mask, rect)));
        if let Some((mask, rect)) = masked {
            let mut buf = std::mem::take(&mut self.invert_buf);
            buf.resize(expected, 0);
            // Ring sampling may inspect two more pixels beyond the mask. Never
            // sample another frame's contents, even at an edge of the canvas.
            let copy = PixelRect {
                left: rect.left.saturating_sub(2),
                top: rect.top.saturating_sub(2),
                right: (rect.right + 2).min(width),
                bottom: (rect.bottom + 2).min(height),
            };
            for y in copy.top..copy.bottom {
                let row = copy.row(y, width);
                buf[row.clone()].copy_from_slice(&pixels[row]);
            }
            if self.apply_screen_invert(&mut buf, mask, width, height, origin.0, origin.1, rect) {
                // Patch only the inverted dot; the rest of the trail is already in the DIB.
                let patch = PixelRect {
                    left: dest.left + (rect.left - src.left),
                    top: dest.top + (rect.top - src.top),
                    right: dest.left + (rect.right - src.left),
                    bottom: dest.top + (rect.bottom - src.top),
                };
                self.backing.write_region(&buf, rect, patch);
            }
            self.invert_buf = buf;
        } else if invert_mask.is_none() {
            self.sampler = None;
        }
        self.submit_surface(size, Some(dirty), window)
    }

    /// Submit a cursor canvas with an optional premultiplied RGBA inversion mask.
    /// When provided on Windows, the screen region under the cursor is asynchronously captured via
    /// `BitBlt` (omitting `CAPTUREBLT` when `exclude_from_capture` is off to avoid self-capture)
    /// and masked contributions within the threshold are replaced with a high-contrast inverse.
    pub fn present_cursor_canvas_with_invert(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        invert_mask: Option<&[u8]>,
        sampled: (i32, i32),
        late_latch: bool,
    ) -> Result<(), PlatformError> {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4));
        let mask = invert_mask.filter(|m| {
            m.len()
                == (width as usize)
                    .saturating_mul(height as usize)
                    .saturating_mul(4)
        });

        if let (Some(mask), Some(expected)) = (mask, expected) {
            if pixels.len() >= expected {
                let mut pt = POINT::default();
                let live = if late_latch {
                    unsafe { GetCursorPos(&mut pt) }.ok().map(|_| (pt.x, pt.y))
                } else {
                    None
                };
                let (dst_x, dst_y) = cursor_origin(live, sampled, width, height);
                if let Some(rect) = PixelRect::occupied(mask, width) {
                    let mut buf = std::mem::take(&mut self.invert_buf);
                    buf.clear();
                    buf.extend_from_slice(&pixels[..expected]);
                    let applied =
                        self.apply_screen_invert(&mut buf, mask, width, height, dst_x, dst_y, rect);
                    let res = self.present_frame_at(width, height, &buf, true, || (dst_x, dst_y));
                    self.invert_buf = buf;
                    let _ = applied;
                    return res;
                }
            }
        }

        if invert_mask.is_none() {
            self.sampler = None;
        }
        self.present_frame_at(width, height, pixels, true, || {
            let mut pt = POINT::default();
            let live = if late_latch {
                unsafe { GetCursorPos(&mut pt) }.ok().map(|_| (pt.x, pt.y))
            } else {
                None
            };
            cursor_origin(live, sampled, width, height)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_screen_invert(
        &mut self,
        rgba: &mut [u8],
        mask: &[u8],
        width: u32,
        height: u32,
        dst_x: i32,
        dst_y: i32,
        rect: PixelRect,
    ) -> bool {
        let rw = rect.right.saturating_sub(rect.left);
        let rh = rect.bottom.saturating_sub(rect.top);
        if rw == 0 || rh == 0 || rect.right > width || rect.bottom > height {
            return false;
        }
        // When capture exclusion is disabled, DWM still composites this window into `screen_dc`
        // even without `CAPTUREBLT`, causing a per-frame self-inversion strobe. Fall back to
        // sampling only the transparent border ring around the cursor in a padded capture box.
        let use_ring_sample = !self.exclude_from_capture;
        let pad = if use_ring_sample { 2u32 } else { 0u32 };
        let cap_rect = PixelRect {
            left: rect.left.saturating_sub(pad),
            top: rect.top.saturating_sub(pad),
            right: rect.right.saturating_add(pad).min(width),
            bottom: rect.bottom.saturating_add(pad).min(height),
        };
        let cap_w = cap_rect.right.saturating_sub(cap_rect.left);
        let cap_h = cap_rect.bottom.saturating_sub(cap_rect.top);
        if self.sampler.is_none() {
            self.sampler = screen_sampler::Sampler::start(self.exclude_from_capture);
        }
        let Some(sampler) = self.sampler.as_mut() else {
            return false;
        };
        let Some((bg_bgra, stride)) = sampler.request(
            dst_x.saturating_add(cap_rect.left as i32),
            dst_y.saturating_add(cap_rect.top as i32),
            cap_w,
            cap_h,
        ) else {
            return false;
        };
        if use_ring_sample {
            let Some(mean_rgb) =
                sample_transparent_ring_rgb(rgba, width, cap_rect, bg_bgra, stride)
            else {
                return false;
            };
            let sample = InvertSample::new(mean_rgb.0, mean_rgb.1, mean_rgb.2);
            apply_invert_mask_to_rgba(rgba, mask, width, rect, self.invert_threshold, |_, _| {
                Some(sample)
            });
        } else {
            apply_invert_mask_to_rgba(rgba, mask, width, rect, self.invert_threshold, |x, y| {
                let offset = (y * stride as usize + x) * 4;
                let bg = bg_bgra.get(offset..offset + 4)?;
                Some(InvertSample::new(bg[2], bg[1], bg[0]))
            });
        }
        true
    }

    fn present_frame_at(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        crop: bool,
        origin: impl FnOnce() -> (i32, i32),
    ) -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{SetWindowLongPtrW, GWLP_USERDATA};

        if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
            return Err(PlatformError::Win32(
                "invalid overlay dimensions".to_owned(),
            ));
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| PlatformError::Win32("pixel buffer dimensions overflow".to_owned()))?;
        if pixels.len() < expected {
            return Err(PlatformError::Win32(
                "pixel buffer smaller than dimensions".to_owned(),
            ));
        }

        if (width, height) != (self.backing.width, self.backing.height) {
            let new_backing = BackingSurface::new(width, height)?;
            let new_ptr = (&*new_backing as *const BackingSurface) as isize;
            // SAFETY: Publish the new heap-allocated surface pointer before dropping the old one.
            unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, new_ptr) };
            self.backing = new_backing;
            self.needs_full_present = true;
        }

        let dirty = self.backing.update_rgba(&pixels[..expected], crop);
        self.submit_surface((width, height), dirty, origin())
    }

    fn submit_surface(
        &mut self,
        (width, height): (u32, u32),
        dirty: Option<PixelRect>,
        (dst_x, dst_y): (i32, i32),
    ) -> Result<(), PlatformError> {
        use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOSIZE, SWP_NOZORDER,
        };

        let resized = (width, height) != self.size();
        let dirty = if self.needs_full_present || resized {
            Some(PixelRect::full(width, height))
        } else {
            dirty
        };
        // Retry with the entire DIB if positioning or blitting fails mid-frame.
        self.needs_full_present = dirty.is_some();

        let moved = self.last_pos != Some((dst_x, dst_y));
        if resized || moved {
            let flags = if resized {
                SWP_NOACTIVATE | SWP_NOCOPYBITS
            } else {
                SWP_NOACTIVATE | SWP_NOSIZE
            };
            // Preserve the WS_EX_TOPMOST window's position among its peers. Only
            // ensure_topmost may change it after confirming persistent occlusion.
            // SAFETY: Only call SetWindowPos when moving or resizing to avoid stationary
            // synthetic WM_MOUSEMOVE / WM_SETCURSOR messages to underlying windows.
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    None,
                    dst_x,
                    dst_y,
                    width as i32,
                    height as i32,
                    flags | SWP_NOZORDER,
                )
            }
            .map_err(|err| PlatformError::Win32(format!("SetWindowPos failed: {err}")))?;
            self.last_pos = Some((dst_x, dst_y));
            self.width_px = width;
            self.height_px = height;
        }

        let Some(rect) = dirty else {
            return Ok(());
        };

        // SAFETY: Acquires and always releases the window DC for blitting our premultiplied DIB.
        let hdc = unsafe { GetDC(self.hwnd) };
        if hdc.0.is_null() {
            return Err(PlatformError::Win32("GetDC(hwnd) returned null".to_owned()));
        }
        let blit_res = self.backing.blit_region(hdc, rect);
        unsafe {
            ReleaseDC(self.hwnd, hdc);
        }
        if blit_res.is_ok() {
            self.needs_full_present = false;
        }
        blit_res
    }
}

#[cfg(windows)]
fn weighted_rgb(r: u8, g: u8, b: u8) -> u32 {
    77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b)
}

#[cfg(windows)]
#[derive(Clone, Copy)]
struct InvertSample {
    luma: u8,
    inverse: (u8, u8, u8),
}

#[cfg(windows)]
impl InvertSample {
    fn new(r: u8, g: u8, b: u8) -> Self {
        let luma = (weighted_rgb(r, g, b) >> 8) as u8;
        // Keep mid-gray backgrounds legible even when their inverse is also gray.
        let inverse = match luma {
            105..=127 => (255, 255, 255),
            128..=150 => (0, 0, 0),
            _ => (255 - r, 255 - g, 255 - b),
        };
        Self { luma, inverse }
    }
}

/// Averages the background RGB of completely transparent cursor pixels inside `cap_rect`
/// so self-capture never feeds back into the inverted cursor fill.
#[cfg(windows)]
fn sample_transparent_ring_rgb(
    rgba: &[u8],
    frame_width: u32,
    cap_rect: PixelRect,
    bg_bgra: &[u8],
    bg_stride_px: u32,
) -> Option<(u8, u8, u8)> {
    let fw = frame_width as usize;
    let bs = bg_stride_px as usize;
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut count = 0u64;
    for y in cap_rect.top..cap_rect.bottom {
        let local_y = (y - cap_rect.top) as usize;
        for x in cap_rect.left..cap_rect.right {
            let px_off = ((y as usize) * fw + (x as usize)) * 4;
            if px_off + 3 >= rgba.len() || rgba[px_off + 3] != 0 {
                continue;
            }
            let local_x = (x - cap_rect.left) as usize;
            let bg_off = (local_y * bs + local_x) * 4;
            if bg_off + 3 >= bg_bgra.len() {
                continue;
            }
            sum_b += u64::from(bg_bgra[bg_off]);
            sum_g += u64::from(bg_bgra[bg_off + 1]);
            sum_r += u64::from(bg_bgra[bg_off + 2]);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    Some((
        (sum_r / count) as u8,
        (sum_g / count) as u8,
        (sum_b / count) as u8,
    ))
}

/// Use the same trigger and compositing rules for a ring average and per-pixel samples.
#[cfg(windows)]
fn apply_invert_mask_to_rgba(
    rgba: &mut [u8],
    invert_mask: &[u8],
    frame_width: u32,
    rect: PixelRect,
    threshold: u8,
    sample_at: impl Fn(usize, usize) -> Option<InvertSample>,
) {
    let fw = frame_width as usize;
    for y in rect.top..rect.bottom {
        let local_y = (y - rect.top) as usize;
        for x in rect.left..rect.right {
            let px_idx = (y as usize) * fw + (x as usize);
            let px_off = px_idx * 4;
            if px_off + 3 >= invert_mask.len() || px_off + 3 >= rgba.len() {
                continue;
            }
            let mask_a_u8 = invert_mask[px_off + 3];
            if mask_a_u8 == 0 {
                continue;
            }
            let local_x = (x - rect.left) as usize;
            let Some(sample) = sample_at(local_x, local_y) else {
                continue;
            };
            if threshold != u8::MAX {
                // Recover path luma from the premultiplied mask, excluding any overlaid stroke.
                let rgb = &invert_mask[px_off..px_off + 3];
                let weighted = weighted_rgb(rgb[0], rgb[1], rgb[2]);
                let path_luma = (weighted * 255 / u32::from(mask_a_u8)) >> 8;
                if path_luma.abs_diff(u32::from(sample.luma)) > u32::from(threshold) {
                    continue;
                }
            }
            let (inv_r, inv_g, inv_b) = sample.inverse;
            // Exact premultiplied replacement removes the old fill contribution cleanly even
            // on anti-aliased inner seams between the fill and an overlying non-inverted stroke:
            //   out = rgba - mask_rgb + mask_a * inv
            let ma = f32::from(mask_a_u8) / 255.0;
            let mr = f32::from(invert_mask[px_off]);
            let mg = f32::from(invert_mask[px_off + 1]);
            let mb = f32::from(invert_mask[px_off + 2]);
            let out_r = f32::from(rgba[px_off]) - mr + f32::from(inv_r) * ma;
            let out_g = f32::from(rgba[px_off + 1]) - mg + f32::from(inv_g) * ma;
            let out_b = f32::from(rgba[px_off + 2]) - mb + f32::from(inv_b) * ma;
            let max_rgb = f32::from(rgba[px_off + 3]);
            rgba[px_off] = out_r.round().clamp(0.0, max_rgb) as u8;
            rgba[px_off + 1] = out_g.round().clamp(0.0, max_rgb) as u8;
            rgba[px_off + 2] = out_b.round().clamp(0.0, max_rgb) as u8;
        }
    }
}

#[cfg(windows)]
impl Drop for OverlayWindow {
    fn drop(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            DestroyWindow, SetWindowLongPtrW, GWLP_USERDATA,
        };
        if !self.hwnd.0.is_null() {
            // SAFETY: Clear `GWLP_USERDATA` and destroy the window BEFORE `self.backing` is dropped
            // so `overlay_wnd_proc` can never observe a dangling pointer.
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
impl OverlayWindow {
    pub fn new(width_px: u32, height_px: u32) -> Result<Self, PlatformError> {
        Ok(Self {
            width_px,
            height_px,
            exclude_from_capture: false,
            visible: false,
        })
    }

    pub fn hwnd_raw(&self) -> isize {
        0
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    pub fn is_excluded_from_capture(&self) -> bool {
        self.exclude_from_capture
    }

    pub fn take_cursor_scheme_invalidated(&self) -> bool {
        false
    }

    pub fn set_exclude_from_capture(&mut self, exclude: bool) -> Result<(), PlatformError> {
        self.exclude_from_capture = exclude;
        Ok(())
    }

    pub fn show(&mut self) {
        self.visible = true;
    }

    pub fn hide(&mut self) {
        self.visible = false;
    }

    pub fn reposition(&mut self, _x: i32, _y: i32) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn ensure_topmost(&self) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn present_cursor_frame(
        &mut self,
        _width: u32,
        _height: u32,
        _pixels: &[u8],
        _sampled: (i32, i32),
    ) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn present_cursor_canvas(
        &mut self,
        _width: u32,
        _height: u32,
        _pixels: &[u8],
        _sampled: (i32, i32),
        _late_latch: bool,
    ) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn present_cursor_canvas_with_invert(
        &mut self,
        _width: u32,
        _height: u32,
        _pixels: &[u8],
        _invert_mask: Option<&[u8]>,
        _sampled: (i32, i32),
        _late_latch: bool,
    ) -> Result<(), PlatformError> {
        Ok(())
    }

    pub fn present_rgba_premultiplied(
        &mut self,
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

#[cfg(windows)]
fn cursor_origin(
    live: Option<(i32, i32)>,
    sampled: (i32, i32),
    width: u32,
    height: u32,
) -> (i32, i32) {
    let (x, y) = live.unwrap_or(sampled);
    (x - width as i32 / 2, y - height as i32 / 2)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires an interactive Windows desktop for GDI timing"]
    fn paced_inversion_sampling() -> Result<(), PlatformError> {
        use std::time::{Duration, Instant};
        let mut overlay = OverlayWindow::new(32, 32)?;
        let rect = PixelRect {
            left: 10,
            top: 10,
            right: 22,
            bottom: 22,
        };
        let mut mask = vec![0; 32 * 32 * 4];
        for y in rect.top..rect.bottom {
            mask[rect.row(y, 32)].fill(255);
        }
        let mut pixels = mask.clone();
        for excluded in [false, true] {
            overlay.set_exclude_from_capture(excluded)?;
            let mut applied = 0;
            let mut times = Vec::new();
            let start = Instant::now();
            for i in 0..240 {
                let x = 400 + (180.0 * (i as f32 * 0.05236).sin()) as i32;
                pixels.copy_from_slice(&mask);
                let frame = Instant::now();
                applied += usize::from(overlay.apply_screen_invert(
                    &mut pixels,
                    &mask,
                    32,
                    32,
                    x,
                    300,
                    rect,
                ));
                times.push(frame.elapsed());
                std::thread::sleep(
                    Duration::from_secs_f64((i + 1) as f64 / 120.).saturating_sub(start.elapsed()),
                );
            }
            times.sort_unstable();
            println!(
                "excluded={excluded} sampled={applied}/240 p95={:?}",
                times[227]
            );
            assert!(applied > 120);
        }
        Ok(())
    }

    #[test]
    fn path_invert_threshold_is_inclusive_for_each_background_pixel() {
        let mask = [100, 100, 100, 255].repeat(4);
        let mut frame = mask.clone();
        let backgrounds = [59, 60, 140, 141];
        apply_invert_mask_to_rgba(&mut frame, &mask, 4, PixelRect::full(4, 1), 40, |x, _| {
            let v = backgrounds[x];
            Some(InvertSample::new(v, v, v))
        });
        assert_eq!(&frame[..4], &mask[..4]);
        assert_eq!(&frame[4..8], &[195, 195, 195, 255]);
        assert_eq!(&frame[8..12], &[0, 0, 0, 255]);
        assert_eq!(&frame[12..], &mask[12..]);
    }

    #[test]
    fn uniform_invert_uses_path_color_before_coverage_and_preserves_strokes() {
        // Half-covered white under a red stroke, opaque gray, then an unmarked pixel.
        let mask = [128, 128, 128, 128, 128, 128, 128, 255, 0, 0, 0, 0];
        let original = [255, 128, 128, 255, 128, 128, 128, 255, 10, 20, 30, 255];
        let mut frame = original;
        let white = InvertSample::new(255, 255, 255);
        apply_invert_mask_to_rgba(&mut frame, &mask, 3, PixelRect::full(3, 1), 0, |_, _| {
            Some(white)
        });
        assert_eq!(&frame[..4], &[127, 0, 0, 255]);
        assert_eq!(&frame[4..], &original[4..]);
    }

    #[test]
    fn max_invert_threshold_keeps_legacy_colors() {
        let mask = [0, 0, 0, 255].repeat(3);
        let mut frame = mask.clone();
        let samples = [(255, 255, 255), (127, 127, 127), (10, 20, 30)];
        apply_invert_mask_to_rgba(&mut frame, &mask, 3, PixelRect::full(3, 1), 255, |x, _| {
            let (r, g, b) = samples[x];
            Some(InvertSample::new(r, g, b))
        });
        assert_eq!(
            frame,
            [0, 0, 0, 255, 255, 255, 255, 255, 245, 235, 225, 255]
        );
    }

    #[test]
    fn comet_reuses_window_only_while_the_entire_trail_fits() -> Result<(), PlatformError> {
        let mut surface = BackingSurface::new(32, 32)?;
        let mut frame = vec![0; surface.byte_len()];
        let src = PixelRect {
            left: 4,
            top: 11,
            right: 19,
            bottom: 20,
        };
        let center = (16 * 32 + 16) * 4;
        frame[center..center + 4].copy_from_slice(&[1, 2, 3, 4]);
        frame[(15 * 32 + 4) * 4 + 3] = 200;
        let prev = (-600, -100);
        let origin = (-590, -108);
        let (dest, window) = src.place(origin, Some(prev), (32, 32));
        assert_eq!(window, prev);
        assert_eq!((dest.left, dest.top), (14, 3));
        surface.update_comet(&frame, src, src);
        assert_eq!(
            surface.update_comet(&frame, src, dest),
            dest.union(Some(src))
        );
        // SAFETY: The DIB is initialized and remains alive for this read.
        let data = unsafe { std::slice::from_raw_parts(surface.bits, surface.byte_len()) };
        let new_center = (8 * 32 + 26) * 4;
        assert_eq!(&data[new_center..new_center + 4], &[3, 2, 1, 4]);
        assert_eq!(data[center + 3], 0);
        assert_eq!(data[(7 * 32 + 14) * 4 + 3], 200);
        assert_eq!(data[(15 * 32 + 4) * 4 + 3], 0);
        let outside = (-605, -100);
        assert_eq!(src.place(outside, Some(prev), (32, 32)), (src, outside));
        assert_eq!(
            surface.update_rgba(&frame, true),
            Some(dest.union(PixelRect::occupied(&frame, 32)))
        );
        Ok(())
    }

    #[test]
    fn animation_clears_vacated_pixels_without_moving_the_hotspot() -> Result<(), PlatformError> {
        let mut surface = BackingSurface::new(384, 384)?;
        let mut frame = vec![0; surface.byte_len()];
        let center = (192 * 384 + 192) * 4;
        frame[center..center + 4].copy_from_slice(&[10, 20, 30, 40]);
        let small = PixelRect {
            left: 192,
            top: 192,
            right: 193,
            bottom: 193,
        };
        assert_eq!(surface.update_rgba(&frame, true), Some(small));
        assert_eq!(surface.update_rgba(&frame, true), None);

        // A trail grows to the left edge, then disappears in one frame.
        let edge = 192 * 384 * 4;
        let wide = PixelRect { left: 0, ..small };
        frame[edge + 3] = 1;
        assert_eq!(surface.update_rgba(&frame, true), Some(wide));
        frame[edge + 3] = 0;
        assert_eq!(surface.update_rgba(&frame, true), Some(wide));
        // SAFETY: Only read the initialized DIB while the surface is alive.
        let data = unsafe { std::slice::from_raw_parts(surface.bits, surface.byte_len()) };
        assert_eq!(&data[center..center + 4], &[30, 20, 10, 40]);
        assert_eq!(data[edge + 3], 0);

        frame.fill(0);
        assert_eq!(surface.update_rgba(&frame, true), Some(small));
        assert_eq!(surface.update_rgba(&frame, true), None);
        Ok(())
    }

    #[test]
    fn presentation_follows_latest_hotspot_including_negative_monitor_coordinates() {
        assert_eq!(
            cursor_origin(Some((-120, 30)), (800, 400), 256, 192),
            (-248, -66)
        );
        assert_eq!(cursor_origin(None, (800, 400), 256, 192), (672, 304));
    }

    #[test]
    fn moving_and_resizing_respect_a_topmost_peer() -> Result<(), PlatformError> {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GW_HWNDPREV};

        let mut overlay = OverlayWindow::new(32, 32)?;
        let peer = OverlayWindow::new(32, 32)?;
        let hwnd = overlay.hwnd;
        let peer_above = || {
            let mut current = hwnd;
            for _ in 0..256 {
                // SAFETY: Read-only walk from an overlay owned by this test.
                let Ok(next) = (unsafe { GetWindow(current, GW_HWNDPREV) }) else {
                    break;
                };
                if next == peer.hwnd {
                    return true;
                }
                current = next;
            }
            false
        };
        peer.ensure_topmost()?;
        assert!(peer_above());
        overlay.reposition(10, 10)?;
        assert!(peer_above());
        overlay.present_rgba_premultiplied(16, 16, &[0; 16 * 16 * 4], 20, 20)?;
        assert!(peer_above());
        overlay.ensure_topmost()?;
        assert!(!peer_above());
        Ok(())
    }

    #[test]
    fn exclude_from_capture_toggles_display_affinity() {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        };

        let Ok(mut overlay) = OverlayWindow::new(64, 64) else {
            panic!("OverlayWindow::new failed");
        };
        let hwnd = HWND(overlay.hwnd_raw() as *mut core::ffi::c_void);

        assert!(!overlay.is_excluded_from_capture());
        assert!(overlay.set_exclude_from_capture(true).is_ok());
        assert!(overlay.is_excluded_from_capture());
        let mut affinity = 0u32;
        assert!(unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_ok());
        assert_eq!(affinity, WDA_EXCLUDEFROMCAPTURE.0);

        assert!(overlay.set_exclude_from_capture(false).is_ok());
        assert!(!overlay.is_excluded_from_capture());
        assert!(unsafe { GetWindowDisplayAffinity(hwnd, &mut affinity) }.is_ok());
        assert_eq!(affinity, WDA_NONE.0);
    }

    #[test]
    #[ignore = "requires an interactive desktop with DWM composition"]
    fn live_capture_excludes_overlay_and_passes_clicks_through() {
        crate::dpi::enable_per_monitor_dpi_awareness();
        use std::ffi::c_void;
        use std::mem::size_of;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::thread;
        use std::time::Duration;
        use windows::core::w;
        use windows::Win32::Foundation::{HINSTANCE, HWND, POINT};
        use windows::Win32::Graphics::Dwm::DwmFlush;
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DeleteDC, DeleteObject,
            GdiFlush, GetDC, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
        };
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, RegisterClassExW,
            ShowWindow, WindowFromPoint, SW_SHOWNOACTIVATE, WM_MOUSEMOVE, WM_SETCURSOR,
            WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };

        static MOUSE_MOVE_COUNT: AtomicUsize = AtomicUsize::new(0);
        static SET_CURSOR_COUNT: AtomicUsize = AtomicUsize::new(0);

        struct BackdropGuard {
            hwnd: HWND,
            brush: windows::Win32::Graphics::Gdi::HBRUSH,
        }

        impl Drop for BackdropGuard {
            fn drop(&mut self) {
                // SAFETY: Owned test window and brush cleaned up once on exit.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                    let _ = DeleteObject(self.brush);
                }
            }
        }

        fn sample_pixel(x: i32, y: i32) -> u32 {
            // SAFETY: Standard 1x1 screen BitBlt with CAPTUREBLT into a temporary DIB section.
            unsafe {
                let sdc = GetDC(None);
                let mdc = CreateCompatibleDC(sdc);
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: 1,
                        biHeight: -1,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut bits: *mut c_void = std::ptr::null_mut();
                let Ok(hbmp) = CreateDIBSection(mdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                else {
                    let _ = DeleteDC(mdc);
                    ReleaseDC(None, sdc);
                    panic!("CreateDIBSection failed during pixel sample");
                };
                let old = SelectObject(mdc, hbmp);
                let _ = BitBlt(mdc, 0, 0, 1, 1, sdc, x, y, SRCCOPY | CAPTUREBLT);
                let _ = GdiFlush();
                let px = if bits.is_null() {
                    0
                } else {
                    *(bits.cast::<u32>()) & 0x00FF_FFFF
                };
                let _ = SelectObject(mdc, old);
                let _ = DeleteObject(hbmp);
                let _ = DeleteDC(mdc);
                ReleaseDC(None, sdc);
                px
            }
        }

        unsafe extern "system" fn backdrop_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wparam: windows::Win32::Foundation::WPARAM,
            lparam: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            if msg == WM_MOUSEMOVE {
                MOUSE_MOVE_COUNT.fetch_add(1, Ordering::Relaxed);
            } else if msg == WM_SETCURSOR {
                SET_CURSOR_COUNT.fetch_add(1, Ordering::Relaxed);
            }
            // SAFETY: Default window procedure safely handles all messages for the test backdrop.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }

        let Ok(hmodule) = (unsafe { GetModuleHandleW(None) }) else {
            panic!("GetModuleHandleW failed");
        };
        let hinstance = HINSTANCE(hmodule.0);
        // COLORREF is 0x00BBGGRR; 0x00E0E0E0 is solid light gray.
        let brush = unsafe { CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00E0_E0E0)) };
        let cls = w!("FfcTestBackdropClass");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(backdrop_wnd_proc),
            hInstance: hinstance,
            hbrBackground: brush,
            lpszClassName: cls,
            ..Default::default()
        };
        let _ = unsafe { RegisterClassExW(&wc) };

        // Place backdrop and overlay over the real pointer position so synthetic WM_MOUSEMOVE /
        // WM_SETCURSOR messages would be observable on `backdrop_wnd_proc`.
        let mut cursor_pt = POINT { x: 200, y: 200 };
        let _ = unsafe { GetCursorPos(&mut cursor_pt) };
        let bx = cursor_pt.x - 80;
        let by = cursor_pt.y - 80;
        let Ok(bg_hwnd) = (unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls,
                w!("Ffc Test Backdrop"),
                WS_POPUP,
                bx,
                by,
                160,
                160,
                None,
                None,
                hinstance,
                None,
            )
        }) else {
            let _ = unsafe { DeleteObject(brush) };
            panic!("CreateWindowExW backdrop failed");
        };
        let _bg = BackdropGuard {
            hwnd: bg_hwnd,
            brush,
        };
        let _ = unsafe { ShowWindow(bg_hwnd, SW_SHOWNOACTIVATE) };

        let Ok(mut overlay) = OverlayWindow::new(64, 64) else {
            panic!("OverlayWindow::new failed");
        };
        let ox = cursor_pt.x - 32;
        let oy = cursor_pt.y - 32;
        // Sample inside the overlay but offset from the pointer hotspot.
        let cx = ox + 48;
        let cy = oy + 48;

        // Premultiplied opaque magenta RGBA pixels.
        let mut magenta = vec![0u8; 64 * 64 * 4];
        for px in magenta.chunks_exact_mut(4) {
            px[0] = 255;
            px[1] = 0;
            px[2] = 255;
            px[3] = 255;
        }

        assert!(overlay.set_exclude_from_capture(true).is_ok());
        overlay.show();
        assert!(overlay
            .present_rgba_premultiplied(64, 64, &magenta, ox, oy)
            .is_ok());
        let _ = pump_messages();
        let _ = unsafe { DwmFlush() };
        let _ = unsafe { DwmFlush() };
        thread::sleep(Duration::from_millis(50));

        let hit = unsafe { WindowFromPoint(POINT { x: cx, y: cy }) };
        assert_eq!(hit, bg_hwnd, "overlay must pass clicks through to backdrop");

        let excluded_px = sample_pixel(cx, cy);
        println!("excluded_px=0x{excluded_px:06X} (expect 0xE0E0E0)");
        assert_eq!(
            excluded_px, 0x00E0_E0E0,
            "capture must omit overlay completely (neither magenta nor black)"
        );

        assert!(overlay.set_exclude_from_capture(false).is_ok());
        assert!(overlay
            .present_rgba_premultiplied(64, 64, &magenta, ox, oy)
            .is_ok());
        let _ = pump_messages();
        let _ = unsafe { DwmFlush() };
        let _ = unsafe { DwmFlush() };
        thread::sleep(Duration::from_millis(50));

        let visible_px = sample_pixel(cx, cy);
        println!("visible_px=0x{visible_px:06X} (expect 0xFF00FF)");
        assert_eq!(
            visible_px, 0x00FF_00FF,
            "overlay must be rendered and capturable when exclusion is disabled"
        );

        // Keep a fixed window while the animation expands, shrinks, and repeats.
        let mut canvas = vec![0; 384 * 384 * 4];
        for y in 160..224 {
            for x in 160..224 {
                canvas[(y * 384 + x) * 4..(y * 384 + x) * 4 + 4]
                    .copy_from_slice(&[255, 0, 255, 255]);
            }
        }
        for expanded in [false, true, false, false] {
            for y in 188..196 {
                for x in 240..248 {
                    let offset = (y * 384 + x) * 4;
                    let color = if expanded { [255, 0, 255, 255] } else { [0; 4] };
                    canvas[offset..offset + 4].copy_from_slice(&color);
                }
            }
            assert!(overlay
                .present_cursor_canvas(384, 384, &canvas, (cursor_pt.x, cursor_pt.y), false,)
                .is_ok());
            let _ = pump_messages();
            let _ = unsafe { DwmFlush() };
            thread::sleep(Duration::from_millis(40));
            assert_eq!(overlay.size(), (384, 384));
            assert_eq!(
                overlay.last_pos,
                Some((cursor_pt.x - 192, cursor_pt.y - 192))
            );
            assert_eq!(sample_pixel(cx, cy), 0x00FF_00FF);
            let edge = sample_pixel(cursor_pt.x + 52, cursor_pt.y);
            assert_eq!(edge, if expanded { 0x00FF_00FF } else { 0x00E0_E0E0 });
        }

        // Verify hide() / show() toggle LWA_ALPHA without synthetic WM_MOUSEMOVE / WM_SETCURSOR.
        assert!(overlay
            .present_rgba_premultiplied(64, 64, &magenta, ox, oy)
            .is_ok());
        let _ = pump_messages();
        MOUSE_MOVE_COUNT.store(0, Ordering::Relaxed);
        SET_CURSOR_COUNT.store(0, Ordering::Relaxed);
        overlay.hide();
        let _ = pump_messages();
        let _ = unsafe { DwmFlush() };
        let _ = unsafe { DwmFlush() };
        thread::sleep(Duration::from_millis(40));
        let hidden_px = sample_pixel(cx, cy);
        let mm_hide = MOUSE_MOVE_COUNT.load(Ordering::Relaxed);
        let sc_hide = SET_CURSOR_COUNT.load(Ordering::Relaxed);
        println!(
            "after hide(): px=0x{hidden_px:06X} WM_MOUSEMOVE={mm_hide} WM_SETCURSOR={sc_hide}"
        );
        assert_eq!(hidden_px, 0x00E0_E0E0, "hide() must make overlay invisible");
        assert_eq!(mm_hide, 0, "hide() must not emit WM_MOUSEMOVE");
        assert_eq!(sc_hide, 0, "hide() must not emit WM_SETCURSOR");

        MOUSE_MOVE_COUNT.store(0, Ordering::Relaxed);
        SET_CURSOR_COUNT.store(0, Ordering::Relaxed);
        overlay.show();
        assert!(overlay
            .present_rgba_premultiplied(64, 64, &magenta, ox, oy)
            .is_ok());
        let _ = pump_messages();
        let _ = unsafe { DwmFlush() };
        let _ = unsafe { DwmFlush() };
        thread::sleep(Duration::from_millis(40));
        let reshown_px = sample_pixel(cx, cy);
        let mm_show = MOUSE_MOVE_COUNT.load(Ordering::Relaxed);
        let sc_show = SET_CURSOR_COUNT.load(Ordering::Relaxed);
        println!(
            "after show(): px=0x{reshown_px:06X} WM_MOUSEMOVE={mm_show} WM_SETCURSOR={sc_show}"
        );
        assert_eq!(
            reshown_px, 0x00FF_00FF,
            "show() must restore overlay visibility when exclusion is disabled"
        );
        assert_eq!(mm_show, 0, "show() must not emit WM_MOUSEMOVE");
        assert_eq!(sc_show, 0, "show() must not emit WM_SETCURSOR");

        // Re-enable capture exclusion after hide/show toggles and confirm it remains excluded.
        assert!(overlay.set_exclude_from_capture(true).is_ok());
        let _ = pump_messages();
        let _ = unsafe { DwmFlush() };
        let _ = unsafe { DwmFlush() };
        thread::sleep(Duration::from_millis(40));
        let re_excluded_px = sample_pixel(cx, cy);
        println!("re_excluded_px=0x{re_excluded_px:06X} (expect 0xE0E0E0)");
        assert_eq!(
            re_excluded_px, 0x00E0_E0E0,
            "capture exclusion must stay active across hide()/show() toggles"
        );
    }
}
