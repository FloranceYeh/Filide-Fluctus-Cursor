//! Menu-bar controls, owned by the resident AppKit main thread.
use crate::{overlay::initialize_app, PlatformError};
use std::{ffi::c_void, ptr::NonNull};

extern "C" {
    fn ffc_status_create() -> *mut c_void;
    fn ffc_status_next(handle: *mut c_void, state: i32) -> i32;
    fn ffc_status_destroy(handle: *mut c_void);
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
            _ => None,
        }
    }
}

impl Drop for StatusMenu {
    fn drop(&mut self) {
        // SAFETY: balance the bridge retain in ffc_status_create exactly once.
        unsafe { ffc_status_destroy(self.0.as_ptr()) }
    }
}
