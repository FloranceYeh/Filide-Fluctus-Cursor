//! Own at most one CoreGraphics cursor hide, regardless of the number of displays.

use crate::PlatformError;

type Result<T> = std::result::Result<T, PlatformError>;

trait CursorBackend {
    fn hide(&mut self) -> Result<()>;
    fn show(&mut self) -> Result<()>;
    fn is_visible(&self) -> Option<bool> {
        None
    }
}

#[derive(Debug, Default)]
struct Native {
    #[cfg(target_os = "macos")]
    configured: Option<[u32; 2]>,
}

#[cfg(not(target_os = "macos"))]
impl CursorBackend for Native {
    fn hide(&mut self) -> Result<()> {
        Err(PlatformError::UnsupportedPlatform)
    }
    fn show(&mut self) -> Result<()> {
        Err(PlatformError::UnsupportedPlatform)
    }
}

#[derive(Debug, Default)]
enum HideState {
    #[default]
    Inactive,
    Held,
    // A failed show leaves the count outstanding, but must never trigger a new hide.
    ReleasePending,
}

#[derive(Debug, Default)]
struct HideLease<B: CursorBackend> {
    backend: B,
    state: HideState,
}

impl<B: CursorBackend> HideLease<B> {
    fn acquire(&mut self) -> Result<()> {
        match self.state {
            HideState::Held => return Ok(()),
            HideState::ReleasePending => self.release()?,
            HideState::Inactive => {}
        }
        self.backend.hide()?;
        self.state = HideState::Held;
        Ok(())
    }

    fn release(&mut self) -> Result<()> {
        if !matches!(self.state, HideState::Inactive) {
            self.state = HideState::ReleasePending;
            self.backend.show()?;
            self.state = HideState::Inactive;
        }
        Ok(())
    }

    fn reassert(&mut self) -> Result<()> {
        if matches!(self.state, HideState::Held) && self.backend.is_visible() == Some(true) {
            self.release()?;
            self.acquire()?;
        }
        Ok(())
    }
}

impl<B: CursorBackend> Drop for HideLease<B> {
    fn drop(&mut self) {
        if let Err(err) = self.release() {
            eprintln!("[macos-cursor] failed to restore cursor on drop: {err}");
        }
    }
}

/// Hides the system cursor while active and restores it on drop.
#[derive(Debug, Default)]
pub struct SystemCursorHider(HideLease<Native>);

impl SystemCursorHider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether we own a hide count, not the global visibility of the cursor.
    pub fn is_hidden(&self) -> bool {
        !matches!(self.0.state, HideState::Inactive)
    }

    pub fn set_hidden(&mut self, hide: bool) -> Result<()> {
        if hide {
            self.0.acquire()
        } else {
            self.0.release()
        }
    }

    /// Release our count, leaving a failed release available for retry.
    pub fn emergency_restore(&mut self) -> Result<()> {
        self.0.release()
    }

    /// Re-establish our hide count if macOS or another app made the cursor visible.
    pub fn reassert_hidden(&mut self) -> Result<()> {
        self.0.reassert()
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_void};
    use std::sync::OnceLock;

    use super::{CursorBackend, Native, PlatformError, Result};

    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const RTLD_LAZY: i32 = 1;
    const RTLD_LOCAL: i32 = 4;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayHideCursor(display: u32) -> i32;
        fn CGDisplayShowCursor(display: u32) -> i32;
        fn CGCursorIsVisible() -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: *const c_void;
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFRelease(cf: *const c_void);
    }

    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    #[derive(Clone, Copy)]
    struct PrivateSymbols {
        default_connection: usize,
        main_connection: usize,
        set_property: usize,
    }

    fn private_symbols() -> &'static PrivateSymbols {
        static SYMBOLS: OnceLock<PrivateSymbols> = OnceLock::new();
        SYMBOLS.get_or_init(|| unsafe {
            let skylight = dlopen(
                c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );
            let core_graphics = dlopen(
                c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );

            let default_connection = lookup(
                b"_CGSDefaultConnection\0",
                &[core_graphics, skylight, RTLD_DEFAULT],
            );
            let main_connection = lookup(
                b"CGSMainConnectionID\0",
                &[skylight, core_graphics, RTLD_DEFAULT],
            );
            let set_property = lookup(
                b"CGSSetConnectionProperty\0",
                &[skylight, core_graphics, RTLD_DEFAULT],
            );
            PrivateSymbols {
                default_connection: default_connection as usize,
                main_connection: main_connection as usize,
                set_property: set_property as usize,
            }
        })
    }

    unsafe fn lookup(name: &[u8], handles: &[*mut c_void]) -> *mut c_void {
        for handle in handles {
            if !handle.is_null() {
                let found = unsafe { dlsym(*handle, name.as_ptr() as *const c_char) };
                if !found.is_null() {
                    return found;
                }
            }
        }
        std::ptr::null_mut()
    }

    fn enable_background_cursor_control(configured: &mut Option<[u32; 2]>) -> Result<()> {
        let symbols = private_symbols();
        if symbols.set_property == 0 {
            return Err(PlatformError::MacOs(
                "CGSSetConnectionProperty unavailable".into(),
            ));
        }
        // SAFETY: Only call non-null symbols resolved from the system frameworks.
        // The default and main connection accessors can alias or be absent independently.
        unsafe {
            // Reuse successful setup across native handoffs, but reconfigure a
            // new WindowServer connection. Never cache an unavailable connection.
            let ids = [symbols.default_connection, symbols.main_connection].map(|address| {
                if address == 0 {
                    return 0;
                }
                let connection: extern "C" fn() -> u32 = std::mem::transmute(address);
                connection()
            });
            if *configured == Some(ids) {
                return Ok(());
            }
            *configured = None;
            let set_property: extern "C" fn(u32, u32, *const c_void, *const c_void) -> i32 =
                std::mem::transmute(symbols.set_property);
            let key = CFStringCreateWithCString(
                std::ptr::null(),
                c"SetsCursorInBackground".as_ptr(),
                K_CF_STRING_ENCODING_UTF8,
            );
            if key.is_null() {
                return Err(PlatformError::MacOs(
                    "failed to create cursor property key".into(),
                ));
            }
            let mut previous = 0;
            let mut enabled = false;
            let mut failed = false;
            for id in ids {
                if id != 0 && id != previous {
                    previous = id;
                    let success = set_property(id, id, key, kCFBooleanTrue) == 0;
                    enabled |= success;
                    failed |= !success;
                }
            }
            CFRelease(key);
            if !enabled {
                return Err(PlatformError::MacOs(
                    "background cursor control unavailable".into(),
                ));
            }
            if !failed {
                *configured = Some(ids);
            }
        }
        Ok(())
    }

    impl CursorBackend for Native {
        fn hide(&mut self) -> Result<()> {
            enable_background_cursor_control(&mut self.configured)?;
            // CGDirectDisplay.h: display is ignored. This is one global count, not
            // one per screen. Don't stack an additional NSCursor.hide on top.
            // SAFETY: CGMainDisplayID supplies a valid display argument.
            let code = unsafe { CGDisplayHideCursor(CGMainDisplayID()) };
            if code != 0 {
                self.configured = None;
                return Err(PlatformError::MacOs(format!(
                    "CGDisplayHideCursor failed ({code})"
                )));
            }
            Ok(())
        }

        fn show(&mut self) -> Result<()> {
            // SAFETY: Only called to balance our own outstanding successful hide.
            let code = unsafe { CGDisplayShowCursor(CGMainDisplayID()) };
            if code != 0 {
                return Err(PlatformError::MacOs(format!(
                    "CGDisplayShowCursor failed ({code})"
                )));
            }
            Ok(())
        }

        fn is_visible(&self) -> Option<bool> {
            // SAFETY: CoreGraphics documents this zero-argument visibility query.
            Some(unsafe { CGCursorIsVisible() != 0 })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Debug, Default)]
    struct Fake {
        calls: Rc<RefCell<Vec<&'static str>>>,
        fail_hide: bool,
        fail_show: bool,
    }
    impl CursorBackend for Fake {
        fn hide(&mut self) -> Result<()> {
            self.calls.borrow_mut().push("hide");
            if self.fail_hide {
                return Err(PlatformError::MacOs("hide".into()));
            }
            Ok(())
        }
        fn show(&mut self) -> Result<()> {
            self.calls.borrow_mut().push("show");
            if self.fail_show {
                return Err(PlatformError::MacOs("show".into()));
            }
            Ok(())
        }
    }
    #[test]
    fn repeat_hide_and_drop_balance_one_count() -> Result<()> {
        let mut lease = HideLease::<Fake>::default();
        let calls = lease.backend.calls.clone();
        lease.acquire()?;
        lease.acquire()?;
        drop(lease);
        assert_eq!(*calls.borrow(), ["hide", "show"]);
        Ok(())
    }
    #[test]
    fn recovery_is_idempotent() -> Result<()> {
        let mut lease = HideLease::<Fake>::default();
        let calls = lease.backend.calls.clone();
        lease.release()?;
        lease.acquire()?;
        lease.release()?;
        lease.release()?;
        drop(lease);
        assert_eq!(*calls.borrow(), ["hide", "show"]);
        Ok(())
    }
    #[test]
    fn failed_hide_does_not_own_a_count() {
        let mut lease = HideLease::<Fake>::default();
        let calls = lease.backend.calls.clone();
        lease.backend.fail_hide = true;
        assert!(lease.acquire().is_err());
        drop(lease);
        assert_eq!(*calls.borrow(), ["hide"]);
    }
    #[test]
    fn failed_release_cannot_stack_a_second_hide() -> Result<()> {
        let mut lease = HideLease::<Fake>::default();
        let calls = lease.backend.calls.clone();
        lease.acquire()?;
        lease.backend.fail_show = true;
        assert!(lease.release().is_err());
        assert!(lease.acquire().is_err());
        assert_eq!(*calls.borrow(), ["hide", "show", "show"]);
        lease.backend.fail_show = false;
        lease.release()?;
        lease.acquire()?;
        drop(lease);
        assert_eq!(
            *calls.borrow(),
            ["hide", "show", "show", "show", "hide", "show"]
        );
        Ok(())
    }
}
