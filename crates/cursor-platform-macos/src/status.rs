//! Menu-bar controls, owned by the resident AppKit main thread.
use crate::{overlay::initialize_app, PlatformError};
use std::ffi::CString;
use std::{ffi::c_void, ptr::NonNull};

extern "C" {
    fn ffc_status_create() -> *mut c_void;
    fn ffc_status_next(handle: *mut c_void, state: i32) -> i32;
    fn ffc_status_destroy(handle: *mut c_void);
    fn ffc_status_set_hotkeys(
        handle: *mut c_void,
        toggle: *const i8,
        capture: *const i8,
        open_gui: *const i8,
    ) -> i32;
    fn ffc_status_set_visible(handle: *mut c_void, visible: i32);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum CursorState {
    Inactive = 0,
    Starting = 1,
    Running = 2,
    Paused = 3,
    Failed = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Settings,
    TogglePause,
    CaptureCursor,
    ToggleTheme,
    Quit,
}

#[derive(Debug)]
pub struct StatusMenu(NonNull<c_void>);

impl StatusMenu {
    pub fn new() -> Result<Self, PlatformError> {
        initialize_app()?;
        // SAFETY: initialize_app verified the main thread. NonNull is !Send + !Sync.
        NonNull::new(unsafe { ffc_status_create() })
            .map(Self)
            .ok_or_else(|| PlatformError::MacOs("cannot create menu bar item".into()))
    }

    pub fn next_action(&mut self, state: CursorState) -> Option<MenuAction> {
        // SAFETY: this live main-thread handle exclusively owns the status item.
        match unsafe { ffc_status_next(self.0.as_ptr(), state as i32) } {
            1 => Some(MenuAction::Settings),
            2 => Some(MenuAction::TogglePause),
            3 => Some(MenuAction::ToggleTheme),
            4 => Some(MenuAction::Quit),
            11 => Some(MenuAction::TogglePause),
            12 => Some(MenuAction::CaptureCursor),
            13 => Some(MenuAction::Settings),
            _ => None,
        }
    }

    pub fn set_hotkeys(
        &mut self,
        toggle: &str,
        capture: &str,
        open_gui: &str,
    ) -> Result<(), PlatformError> {
        let toggle = CString::new(toggle).map_err(|err| PlatformError::MacOs(err.to_string()))?;
        let capture = CString::new(capture).map_err(|err| PlatformError::MacOs(err.to_string()))?;
        let open_gui =
            CString::new(open_gui).map_err(|err| PlatformError::MacOs(err.to_string()))?;
        // SAFETY: C strings remain alive for the call; the handle is owned on AppKit's main thread.
        let ok = unsafe {
            ffc_status_set_hotkeys(
                self.0.as_ptr(),
                toggle.as_ptr(),
                capture.as_ptr(),
                open_gui.as_ptr(),
            )
        };
        if ok == 1 {
            Ok(())
        } else {
            Err(PlatformError::MacOs(
                cursor_core::i18n::t_cur("errors.platform.macos_hotkey_invalid_or_busy").into(),
            ))
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        // SAFETY: the handle is owned on AppKit's main thread.
        unsafe { ffc_status_set_visible(self.0.as_ptr(), i32::from(visible)) };
    }
}

impl Drop for StatusMenu {
    fn drop(&mut self) {
        // SAFETY: balance the bridge retain in ffc_status_create exactly once.
        unsafe { ffc_status_destroy(self.0.as_ptr()) }
    }
}
