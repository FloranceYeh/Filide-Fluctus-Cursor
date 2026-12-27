//! Main-thread AppKit overlay, public mouse polling and scroll monitoring.
use crate::PlatformError;
use std::{marker::PhantomData, rc::Rc};

#[cfg(target_os = "macos")]
mod native {
    use std::ffi::c_void;
    extern "C" {
        pub fn ffc_app_init() -> bool;
        pub fn ffc_app_pump();
        pub fn ffc_overlay_create(width: u32, height: u32) -> *mut c_void;
        pub fn ffc_overlay_destroy(handle: *mut c_void);
        pub fn ffc_overlay_present(
            handle: *mut c_void,
            pixels: *const u8,
            width: u32,
            height: u32,
            x: f64,
            y: f64,
            logical_width: f64,
            logical_height: f64,
        ) -> bool;
        pub fn ffc_overlay_visible(handle: *mut c_void, visible: bool);
        pub fn ffc_overlay_stop_requested(handle: *mut c_void) -> bool;
        pub fn ffc_overlay_scroll_available(handle: *mut c_void) -> bool;
        pub fn ffc_overlay_take_scroll(handle: *mut c_void) -> i32;
        pub fn ffc_pointer_scale() -> f64;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        pub fn CGEventCreate(source: *const c_void) -> *mut c_void;
        pub fn CGEventGetLocation(event: *mut c_void) -> Point;
        pub fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub fn CFRelease(value: *const c_void);
    }
    #[repr(C)]
    pub struct Point {
        pub x: f64,
        pub y: f64,
    }
}

/// Initializes AppKit and enforces its main-thread requirement.
pub fn initialize_app() -> Result<(), PlatformError> {
    #[cfg(target_os = "macos")]
    // SAFETY: The bridge checks NSThread before using AppKit.
    unsafe {
        if native::ffc_app_init() {
            return Ok(());
        }
    }
    Err(PlatformError::MacOs(
        "AppKit requires the main thread on macOS".into(),
    ))
}

/// Reads button state without an event tap or keyboard monitoring.
pub fn mouse_buttons() -> cursor_core::ButtonMask {
    #[cfg(target_os = "macos")]
    // SAFETY: Queries HID system state using public CoreGraphics constants.
    unsafe {
        cursor_core::ButtonMask {
            left: native::CGEventSourceButtonState(1, 0),
            middle: native::CGEventSourceButtonState(1, 2),
            right: native::CGEventSourceButtonState(1, 1),
        }
    }
    #[cfg(not(target_os = "macos"))]
    cursor_core::ButtonMask::default()
}

/// Top-left desktop coordinates in logical points.
pub fn current_mouse_location() -> Option<(f64, f64)> {
    #[cfg(target_os = "macos")]
    // SAFETY: Owns and releases the temporary CoreGraphics event.
    unsafe {
        let event = native::CGEventCreate(std::ptr::null());
        if event.is_null() {
            return None;
        }
        let point = native::CGEventGetLocation(event);
        native::CFRelease(event);
        Some((point.x, point.y))
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// Non-Send, non-Sync handle keeps AppKit construction, use and destruction on its owner thread.
#[derive(Debug)]
pub struct MacOverlayWindow {
    #[cfg(target_os = "macos")]
    handle: std::ptr::NonNull<std::ffi::c_void>,
    #[cfg(target_os = "macos")]
    width: u32,
    #[cfg(target_os = "macos")]
    height: u32,
    _main_thread: PhantomData<Rc<()>>,
}

impl MacOverlayWindow {
    pub fn new(width: u32, height: u32) -> Result<Self, PlatformError> {
        if width == 0 || height == 0 {
            return Err(PlatformError::MacOs("overlay size must be positive".into()));
        }
        #[cfg(target_os = "macos")]
        // SAFETY: The bridge rejects construction outside the AppKit main thread.
        unsafe {
            let handle = std::ptr::NonNull::new(native::ffc_overlay_create(width, height))
                .ok_or_else(|| {
                    PlatformError::MacOs("overlay creation failed (requires main thread)".into())
                })?;
            Ok(Self {
                handle,
                width,
                height,
                _main_thread: PhantomData,
            })
        }
        #[cfg(not(target_os = "macos"))]
        Err(PlatformError::UnsupportedPlatform)
    }

    pub fn pump_events(&mut self) {
        #[cfg(target_os = "macos")]
        // SAFETY: Construction and !Send ownership establish main-thread affinity.
        unsafe {
            native::ffc_app_pump();
        }
    }

    pub fn stop_requested(&self) -> bool {
        #[cfg(target_os = "macos")]
        // SAFETY: Live main-thread handle.
        unsafe {
            native::ffc_overlay_stop_requested(self.handle.as_ptr())
        }
        #[cfg(not(target_os = "macos"))]
        true
    }

    pub fn scroll_available(&self) -> bool {
        #[cfg(target_os = "macos")]
        // SAFETY: Live main-thread handle.
        unsafe {
            native::ffc_overlay_scroll_available(self.handle.as_ptr())
        }
        #[cfg(not(target_os = "macos"))]
        false
    }

    pub fn take_scroll(&mut self) -> i32 {
        #[cfg(target_os = "macos")]
        // SAFETY: The monitor and this method run on the main thread.
        unsafe {
            native::ffc_overlay_take_scroll(self.handle.as_ptr())
        }
        #[cfg(not(target_os = "macos"))]
        0
    }

    pub fn pointer_scale(&self) -> f64 {
        #[cfg(target_os = "macos")]
        // SAFETY: Main-thread NSScreen access.
        unsafe {
            native::ffc_pointer_scale().clamp(1.0, 4.0)
        }
        #[cfg(not(target_os = "macos"))]
        1.0
    }

    pub fn set_visible(&mut self, visible: bool) {
        #[cfg(target_os = "macos")]
        // SAFETY: Live main-thread handle.
        unsafe {
            native::ffc_overlay_visible(self.handle.as_ptr(), visible);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = visible;
    }

    pub fn present(
        &mut self,
        frame: cursor_platform::CursorFrame<'_>,
    ) -> Result<(), PlatformError> {
        frame
            .validate()
            .map_err(|e| PlatformError::MacOs(e.to_string()))?;
        let position = if frame.late_latch {
            current_mouse_location().unwrap_or((frame.position.0 as f64, frame.position.1 as f64))
        } else {
            (frame.position.0 as f64, frame.position.1 as f64)
        };
        #[cfg(target_os = "macos")]
        // SAFETY: Buffer length validated above. Bridge copies it before returning.
        unsafe {
            if native::ffc_overlay_present(
                self.handle.as_ptr(),
                frame.pixels.as_ptr(),
                frame.width,
                frame.height,
                position.0,
                position.1,
                self.width as f64,
                self.height as f64,
            ) {
                return Ok(());
            }
            Err(PlatformError::MacOs(
                "CoreGraphics frame upload failed".into(),
            ))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = position;
            Err(PlatformError::UnsupportedPlatform)
        }
    }
}

impl Drop for MacOverlayWindow {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        // SAFETY: Releases this handle's retained bridge object exactly once.
        unsafe {
            native::ffc_overlay_destroy(self.handle.as_ptr());
        }
    }
}
