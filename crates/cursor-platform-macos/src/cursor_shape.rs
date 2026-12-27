//! Main-thread macOS cursor shape detection using the active AppKit cursor.

use std::time::{Duration, Instant};

use cursor_core::CursorKind;

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone)]
struct CursorFingerprint {
    tiff: Vec<u8>,
    width: f64,
    height: f64,
    hot_x: f64,
    hot_y: f64,
    role: CursorKind,
}

/// Polls `+[NSCursor currentSystemCursor]` at 45ms intervals on the AppKit main thread.
#[derive(Debug)]
pub struct MacCursorShapeWatcher {
    #[cfg(target_os = "macos")]
    templates: Vec<CursorFingerprint>,
    #[cfg(any(target_os = "macos", test))]
    pending_unknown: bool,
    role: CursorKind,
    last_poll: Instant,
}

impl MacCursorShapeWatcher {
    /// Caches standard cursor fingerprints. Call on the AppKit main thread.
    pub fn start() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            templates: macos::system_cursor_templates(),
            #[cfg(any(target_os = "macos", test))]
            pending_unknown: false,
            role: CursorKind::UnknownCustom,
            last_poll: Instant::now() - Duration::from_millis(45),
        }
    }

    pub fn poll(&mut self) {
        if self.last_poll.elapsed() < Duration::from_millis(45) {
            return;
        }
        self.last_poll = Instant::now();
        #[cfg(target_os = "macos")]
        {
            self.observe(macos::current_system_role(&self.templates));
        }
    }

    // Only a fresh AppKit observation counts. Frames between polls reuse the
    // stable role. Never take ownership based on an unknown initial sample.
    #[cfg(any(target_os = "macos", test))]
    fn observe(&mut self, next: CursorKind) {
        if next == CursorKind::UnknownCustom && self.role != next && !self.pending_unknown {
            self.pending_unknown = true;
            return;
        }
        self.pending_unknown = false;
        self.role = next;
    }

    /// Returns the most recently detected cursor role.
    pub fn current_role(&self) -> CursorKind {
        self.role
    }
}

#[cfg(any(target_os = "macos", test))]
impl CursorFingerprint {
    fn matches_geometry(&self, width: f64, height: f64, hot_x: f64, hot_y: f64) -> bool {
        (self.width - width).abs() < 0.01
            && (self.height - height).abs() < 0.01
            && (self.hot_x - hot_x).abs() < 0.01
            && (self.hot_y - hot_y).abs() < 0.01
    }
}

#[cfg(any(target_os = "macos", test))]
fn match_fingerprint(current: &CursorFingerprint, templates: &[CursorFingerprint]) -> CursorKind {
    if let Some(template) = templates.iter().find(|item| {
        item.matches_geometry(current.width, current.height, current.hot_x, current.hot_y)
            && item.tiff == current.tiff
    }) {
        return template.role;
    }

    // Geometry alone is not a reliable semantic signal. A custom arrow can have
    // the same aspect ratio as an I-beam, and a custom tool cursor can resemble a
    // resize cursor. Keep the native cursor visible for an unknown fingerprint.
    CursorKind::UnknownCustom
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::{c_char, c_void};
    use std::mem::transmute;

    use super::{match_fingerprint, CursorFingerprint, CursorKind};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NSPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct NSSize {
        width: f64,
        height: f64,
    }

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
        fn class_getClassMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
        #[cfg(test)]
        fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
    }

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}

    fn cls(name: &[u8]) -> *mut c_void {
        // SAFETY: Class name is a null-terminated static C string.
        unsafe { objc_getClass(name.as_ptr() as *const c_char) }
    }

    fn sel(name: &[u8]) -> *mut c_void {
        // SAFETY: Selector name is a null-terminated static C string.
        unsafe { sel_registerName(name.as_ptr() as *const c_char) }
    }

    const CURRENT_CURSOR: &[u8] = b"currentSystemCursor\0";
    const TIFF: &[u8] = b"TIFFRepresentation\0";

    fn cursor_class_method(name: &[u8]) -> Option<(*mut c_void, *mut c_void)> {
        let class = cls(b"NSCursor\0");
        let selector = sel(name);
        // SAFETY: Look up a class method, not an instance method on NSCursor.
        if class.is_null() || unsafe { class_getClassMethod(class, selector) }.is_null() {
            return None;
        }
        Some((class, selector))
    }

    unsafe fn msg0(receiver: *mut c_void, selector: *mut c_void) -> *mut c_void {
        // SAFETY: Call sites use selectors with an object return and no arguments.
        let f: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { transmute(objc_msgSend as *const ()) };
        f(receiver, selector)
    }

    unsafe fn msg2_u64(
        receiver: *mut c_void,
        selector: *mut c_void,
        first: u64,
        second: u64,
    ) -> *mut c_void {
        // SAFETY: The selector takes two NSUInteger values and returns an NSCursor object.
        let f: extern "C" fn(*mut c_void, *mut c_void, u64, u64) -> *mut c_void =
            unsafe { transmute(objc_msgSend as *const ()) };
        f(receiver, selector, first, second)
    }

    unsafe fn msg_size(receiver: *mut c_void, selector: *mut c_void) -> NSSize {
        // SAFETY: Both x86_64 and arm64 return this pair of doubles in registers.
        let f: extern "C" fn(*mut c_void, *mut c_void) -> NSSize =
            unsafe { transmute(objc_msgSend as *const ()) };
        f(receiver, selector)
    }

    unsafe fn msg_point(receiver: *mut c_void, selector: *mut c_void) -> NSPoint {
        // SAFETY: NSPoint has the same register-return ABI as NSSize, not stret.
        let f: extern "C" fn(*mut c_void, *mut c_void) -> NSPoint =
            unsafe { transmute(objc_msgSend as *const ()) };
        f(receiver, selector)
    }

    unsafe fn with_autorelease_pool<T>(f: impl FnOnce() -> T) -> T {
        // SAFETY: The pool is allocated, initialized, and drained on the calling AppKit thread.
        let pool_class = cls(b"NSAutoreleasePool\0");
        let pool = unsafe { msg0(pool_class, sel(b"alloc\0")) };
        let pool = unsafe { msg0(pool, sel(b"init\0")) };
        let result = f();
        if !pool.is_null() {
            let drain: extern "C" fn(*mut c_void, *mut c_void) =
                unsafe { transmute(objc_msgSend as *const ()) };
            drain(pool, sel(b"drain\0"));
        }
        result
    }

    unsafe fn cursor_fingerprint(
        cursor: *mut c_void,
        role: CursorKind,
        candidates: Option<&[CursorFingerprint]>,
    ) -> Option<CursorFingerprint> {
        if cursor.is_null() {
            return None;
        }
        let image = unsafe { msg0(cursor, sel(b"image\0")) };
        if image.is_null() {
            return None;
        }
        let size = unsafe { msg_size(image, sel(b"size\0")) };
        let hot = unsafe { msg_point(cursor, sel(b"hotSpot\0")) };
        // Reject impossible matches before asking AppKit to encode every representation.
        if let Some(templates) = candidates {
            if !templates
                .iter()
                .any(|item| item.matches_geometry(size.width, size.height, hot.x, hot.y))
            {
                return None;
            }
        }
        let representation = unsafe { msg0(image, sel(TIFF)) };
        if representation.is_null() {
            return None;
        }

        let bytes: extern "C" fn(*mut c_void, *mut c_void) -> *const u8 =
            unsafe { transmute(objc_msgSend as *const ()) };
        let length: extern "C" fn(*mut c_void, *mut c_void) -> usize =
            unsafe { transmute(objc_msgSend as *const ()) };
        let data = bytes(representation, sel(b"bytes\0"));
        let len = length(representation, sel(b"length\0"));
        if data.is_null() || len == 0 || len > 1_048_576 {
            return None;
        }
        let tiff = unsafe { std::slice::from_raw_parts(data, len) }.to_vec();
        Some(CursorFingerprint {
            tiff,
            width: size.width,
            height: size.height,
            hot_x: hot.x,
            hot_y: hot.y,
            role,
        })
    }

    enum CursorTemplate {
        Selector(&'static [u8], CursorKind),
        Divider(&'static [u8], u64, CursorKind),
        FrameResize(u64, u64, CursorKind),
    }

    fn standard_cursor_templates() -> Vec<CursorTemplate> {
        // AppKit 15's divider images can alias the legacy resize images. Prefer
        // the more specific role when both have an identical fingerprint.
        let mut templates = vec![
            CursorTemplate::Selector(b"columnResizeCursor\0", CursorKind::ColResize),
            CursorTemplate::Selector(b"rowResizeCursor\0", CursorKind::RowResize),
            CursorTemplate::Selector(b"arrowCursor\0", CursorKind::Normal),
            CursorTemplate::Selector(b"pointingHandCursor\0", CursorKind::Pointer),
            CursorTemplate::Selector(b"IBeamCursor\0", CursorKind::Text),
            CursorTemplate::Selector(b"resizeLeftRightCursor\0", CursorKind::EwResize),
            CursorTemplate::Selector(b"resizeUpDownCursor\0", CursorKind::NsResize),
            CursorTemplate::Selector(b"crosshairCursor\0", CursorKind::Crosshair),
            CursorTemplate::Selector(b"openHandCursor\0", CursorKind::Grab),
            CursorTemplate::Selector(b"closedHandCursor\0", CursorKind::Grabbing),
            CursorTemplate::Selector(b"operationNotAllowedCursor\0", CursorKind::NotAllowed),
            CursorTemplate::Selector(b"zoomInCursor\0", CursorKind::ZoomIn),
            CursorTemplate::Selector(b"zoomOutCursor\0", CursorKind::ZoomOut),
            CursorTemplate::Selector(b"contextualMenuCursor\0", CursorKind::ContextMenu),
            CursorTemplate::Selector(b"dragCopyCursor\0", CursorKind::Copy),
            CursorTemplate::Selector(b"dragLinkCursor\0", CursorKind::Alias),
            CursorTemplate::Selector(b"IBeamCursorForVerticalLayout\0", CursorKind::VerticalText),
        ];
        // NSCursor.h and NSGeometry.h use two independent direction bits.
        // Frame positions combine top, left, bottom and right respectively.
        const TOP: u64 = 1;
        const LEFT: u64 = 2;
        const BOTTOM: u64 = 4;
        const RIGHT: u64 = 8;
        for directions in [1, 2, 3] {
            templates.push(CursorTemplate::Divider(
                b"columnResizeCursorInDirections:\0",
                directions,
                CursorKind::ColResize,
            ));
            templates.push(CursorTemplate::Divider(
                b"rowResizeCursorInDirections:\0",
                directions,
                CursorKind::RowResize,
            ));
            for (position, role) in [
                (TOP, CursorKind::NsResize),
                (BOTTOM, CursorKind::NsResize),
                (LEFT, CursorKind::EwResize),
                (RIGHT, CursorKind::EwResize),
                (TOP | LEFT, CursorKind::NwseResize),
                (BOTTOM | RIGHT, CursorKind::NwseResize),
                (TOP | RIGHT, CursorKind::NeswResize),
                (BOTTOM | LEFT, CursorKind::NeswResize),
            ] {
                templates.push(CursorTemplate::FrameResize(position, directions, role));
            }
        }
        templates
    }

    unsafe fn template_cursor(template: &CursorTemplate) -> Option<*mut c_void> {
        let class = cls(b"NSCursor\0");
        match *template {
            CursorTemplate::Selector(name, _) => {
                let selector = sel(name);
                if class.is_null() || unsafe { class_getClassMethod(class, selector) }.is_null() {
                    None
                } else {
                    Some(unsafe { msg0(class, selector) })
                }
            }
            CursorTemplate::Divider(name, directions, _) => {
                let (receiver, selector) = cursor_class_method(name)?;
                // SAFETY: Both divider methods take one NSUInteger and return an NSCursor.
                let send: extern "C" fn(*mut c_void, *mut c_void, u64) -> *mut c_void =
                    unsafe { transmute(objc_msgSend as *const ()) };
                Some(send(receiver, selector, directions))
            }
            CursorTemplate::FrameResize(position, directions, _) => {
                let selector = sel(b"frameResizeCursorFromPosition:inDirections:\0");
                if class.is_null() || unsafe { class_getClassMethod(class, selector) }.is_null() {
                    None
                } else {
                    Some(unsafe { msg2_u64(class, selector, position, directions) })
                }
            }
        }
    }

    #[test]
    fn appkit_selectors_resolve_without_sending_ui_messages() {
        assert!(cursor_class_method(CURRENT_CURSOR).is_some());
        // New cursor selectors are optional on macOS versions before 15.
        assert!(cursor_class_method(b"arrowCursor\0").is_some());
        let image = cls(b"NSImage\0");
        assert!(!image.is_null());
        // SAFETY: Runtime metadata inspection only; no AppKit UI on the test thread.
        assert!(!unsafe { class_getInstanceMethod(image, sel(TIFF)) }.is_null());
    }

    pub fn system_cursor_templates() -> Vec<CursorFingerprint> {
        // SAFETY: This function is called from the AppKit main thread.
        unsafe {
            with_autorelease_pool(|| {
                let mut cursors = Vec::new();
                for template in standard_cursor_templates() {
                    let role = match template {
                        CursorTemplate::Selector(_, role)
                        | CursorTemplate::Divider(_, _, role)
                        | CursorTemplate::FrameResize(_, _, role) => role,
                    };
                    if let Some(cursor) = template_cursor(&template) {
                        if let Some(fingerprint) = cursor_fingerprint(cursor, role, None) {
                            cursors.push(fingerprint);
                        }
                    }
                }
                cursors
            })
        }
    }

    pub fn current_system_role(templates: &[CursorFingerprint]) -> CursorKind {
        // SAFETY: This function is called from the AppKit main thread.
        unsafe {
            with_autorelease_pool(|| {
                let Some((class, current_selector)) = cursor_class_method(CURRENT_CURSOR) else {
                    return CursorKind::UnknownCustom;
                };
                let started = std::time::Instant::now();
                let cursor = msg0(class, current_selector);
                let queried = std::time::Instant::now();
                let current = cursor_fingerprint(cursor, CursorKind::Normal, Some(templates));
                let finished = std::time::Instant::now();
                if finished.duration_since(started) > std::time::Duration::from_millis(20) {
                    eprintln!(
                        "[macos-prototype] shape detail query_ms={:.3} fingerprint_ms={:.3}",
                        queried.duration_since(started).as_secs_f64() * 1000.0,
                        finished.duration_since(queried).as_secs_f64() * 1000.0
                    );
                }
                current.map_or(CursorKind::UnknownCustom, |item| {
                    match_fingerprint(&item, templates)
                })
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_handoff_requires_two_fresh_unknown_observations() {
        use CursorKind::{Normal, Text, UnknownCustom};
        let mut watcher = MacCursorShapeWatcher {
            #[cfg(target_os = "macos")]
            templates: Vec::new(),
            role: UnknownCustom,
            pending_unknown: false,
            last_poll: Instant::now(),
        };
        for (sample, expected) in [
            (UnknownCustom, UnknownCustom),
            (Normal, Normal),
            (UnknownCustom, Normal),
            (Text, Text),
            (UnknownCustom, Text),
            (UnknownCustom, UnknownCustom),
            (UnknownCustom, UnknownCustom),
            (Normal, Normal),
        ] {
            watcher.observe(sample);
            assert_eq!(watcher.current_role(), expected);
        }
    }

    fn fingerprint(
        tiff: &[u8],
        width: f64,
        height: f64,
        hot_x: f64,
        hot_y: f64,
        role: CursorKind,
    ) -> CursorFingerprint {
        CursorFingerprint {
            tiff: tiff.to_vec(),
            width,
            height,
            hot_x,
            hot_y,
            role,
        }
    }

    #[test]
    fn exact_tiff_match_takes_precedence_over_geometry() {
        let arrow = fingerprint(b"arrow", 16.0, 16.0, 0.0, 0.0, CursorKind::Normal);
        let hand = fingerprint(b"hand", 16.0, 16.0, 0.0, 0.0, CursorKind::Pointer);

        assert_eq!(
            match_fingerprint(&hand, &[arrow, hand.clone()]),
            CursorKind::Pointer
        );
    }

    #[test]
    fn matching_geometry_does_not_override_a_different_image() {
        let hand = fingerprint(b"hand-template", 20.0, 20.0, 8.0, 2.0, CursorKind::Pointer);
        let current = fingerprint(b"system-hand", 20.0, 20.0, 8.0, 2.0, CursorKind::Normal);

        assert_eq!(
            match_fingerprint(&current, &[hand]),
            CursorKind::UnknownCustom
        );
    }

    #[test]
    fn different_hotspot_yields_to_native() {
        let arrow = fingerprint(b"arrow", 16.0, 16.0, 0.0, 0.0, CursorKind::Normal);
        let other = CursorFingerprint {
            hot_x: 6.0,
            ..arrow.clone()
        };
        assert_eq!(
            match_fingerprint(&other, &[arrow]),
            CursorKind::UnknownCustom
        );
    }

    #[test]
    fn unmatched_custom_cursors_yield_to_native() {
        let custom = fingerprint(b"custom", 30.0, 10.0, 15.0, 5.0, CursorKind::Normal);

        assert_eq!(match_fingerprint(&custom, &[]), CursorKind::UnknownCustom);
    }
}
