//! Non-blocking macOS cursor shape detection using `CGSCurrentCursorSeed`
//! and an off-thread `+[NSCursor currentSystemCursor]` query.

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

/// Skips redundant `currentSystemCursor` IPC calls while the cursor seed is unchanged.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Default)]
struct SeedGate {
    last_seed: Option<i32>,
    has_queried: bool,
}

#[cfg(any(target_os = "macos", test))]
impl SeedGate {
    fn should_query(&self, seed: Option<i32>, confirm_unknown: bool) -> bool {
        if !self.has_queried || confirm_unknown {
            return true;
        }
        match seed {
            Some(current) => self.last_seed != Some(current),
            None => true,
        }
    }

    fn mark_queried(&mut self, seed: Option<i32>) {
        self.has_queried = true;
        self.last_seed = seed;
    }
}

/// Checks `CGSCurrentCursorSeed()` on the caller thread and dispatches
/// `+[NSCursor currentSystemCursor]` queries to a background worker so a
/// WindowServer IPC timeout never stalls the render loop.
#[derive(Debug)]
pub struct MacCursorShapeWatcher {
    #[cfg(target_os = "macos")]
    worker: macos::ShapeWorker,
    #[cfg(target_os = "macos")]
    seed_gate: SeedGate,
    #[cfg(any(target_os = "macos", test))]
    pending_unknown: bool,
    role: CursorKind,
    last_poll: Instant,
}

impl MacCursorShapeWatcher {
    /// Caches standard cursor fingerprints on the AppKit main thread and starts
    /// the background shape query worker.
    pub fn start() -> Self {
        let now = Instant::now();
        Self {
            #[cfg(target_os = "macos")]
            worker: macos::ShapeWorker::spawn(macos::system_cursor_templates()),
            #[cfg(target_os = "macos")]
            seed_gate: SeedGate::default(),
            #[cfg(any(target_os = "macos", test))]
            pending_unknown: false,
            role: CursorKind::UnknownCustom,
            last_poll: now - Duration::from_millis(45),
        }
    }

    pub fn poll(&mut self) {
        #[cfg(target_os = "macos")]
        {
            if let Some((_seed, next)) = self.worker.take_completed() {
                self.observe(next);
            }
            let seed = macos::current_cursor_seed();
            let interval_elapsed = self.last_poll.elapsed() >= Duration::from_millis(45);
            let seed_changed =
                seed.is_some() && self.seed_gate.has_queried && self.seed_gate.last_seed != seed;
            let confirm_unknown = self.pending_unknown && interval_elapsed;
            if !seed_changed && !interval_elapsed {
                return;
            }
            if self.seed_gate.should_query(seed, confirm_unknown) {
                self.last_poll = Instant::now();
                self.seed_gate.mark_queried(seed);
                self.worker.request(seed);
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.last_poll.elapsed() >= Duration::from_millis(45) {
                self.last_poll = Instant::now();
            }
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
    use std::sync::{Arc, Condvar, Mutex, OnceLock};
    use std::thread;

    use super::{match_fingerprint, CursorFingerprint, CursorKind};

    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const RTLD_LAZY: i32 = 1;
    const RTLD_LOCAL: i32 = 4;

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

    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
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

    pub fn current_cursor_seed() -> Option<i32> {
        static SEED_FN: OnceLock<usize> = OnceLock::new();
        let addr = *SEED_FN.get_or_init(|| unsafe {
            let skylight = dlopen(
                c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );
            let core_graphics = dlopen(
                c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );
            lookup(
                b"CGSCurrentCursorSeed\0",
                &[skylight, core_graphics, RTLD_DEFAULT],
            ) as usize
        });
        if addr == 0 {
            return None;
        }
        // SAFETY: CGSCurrentCursorSeed is resolved from CoreGraphics/SkyLight and returns an i32 seed.
        let seed_fn: extern "C" fn() -> i32 = unsafe { transmute(addr) };
        Some(seed_fn())
    }

    #[derive(Debug, Default)]
    struct WorkerQueue {
        pending: Option<Option<i32>>,
        completed: Option<(Option<i32>, CursorKind)>,
        shutdown: bool,
    }

    #[derive(Debug)]
    struct WorkerState {
        queue: Mutex<WorkerQueue>,
        cv: Condvar,
    }

    #[derive(Debug)]
    pub struct ShapeWorker {
        state: Arc<WorkerState>,
    }

    impl ShapeWorker {
        pub fn spawn(templates: Vec<CursorFingerprint>) -> Self {
            let state = Arc::new(WorkerState {
                queue: Mutex::new(WorkerQueue::default()),
                cv: Condvar::new(),
            });
            let worker_state = Arc::clone(&state);
            let _ = thread::Builder::new()
                .name("macos-cursor-shape".into())
                .spawn(move || loop {
                    let seed = {
                        let mut guard = match worker_state.queue.lock() {
                            Ok(guard) => guard,
                            Err(_) => return,
                        };
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = match worker_state.cv.wait(guard) {
                                Ok(guard) => guard,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown {
                            return;
                        }
                        guard.pending.take()
                    };
                    let Some(seed) = seed else {
                        continue;
                    };
                    let role = current_system_role(&templates);
                    if let Ok(mut guard) = worker_state.queue.lock() {
                        if guard.shutdown {
                            return;
                        }
                        guard.completed = Some((seed, role));
                    }
                });
            Self { state }
        }

        pub fn request(&self, seed: Option<i32>) {
            if let Ok(mut guard) = self.state.queue.lock() {
                guard.pending = Some(seed);
                self.state.cv.notify_one();
            }
        }

        pub fn take_completed(&self) -> Option<(Option<i32>, CursorKind)> {
            self.state
                .queue
                .lock()
                .ok()
                .and_then(|mut guard| guard.completed.take())
        }
    }

    impl Drop for ShapeWorker {
        fn drop(&mut self) {
            // Do not join synchronously: a stuck 5s currentSystemCursor IPC call
            // must never delay exit or cursor restoration.
            if let Ok(mut guard) = self.state.queue.lock() {
                guard.shutdown = true;
                guard.pending = None;
                self.state.cv.notify_one();
            }
        }
    }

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
        // SAFETY: The pool is allocated, initialized, and drained on the calling thread.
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
        // SAFETY: Called from the dedicated macos-cursor-shape worker thread with
        // its own autorelease pool so IPC timeouts cannot block rendering.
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
                        "[macos-prototype] shape detail bg=true query_ms={:.3} fingerprint_ms={:.3}",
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
    fn seed_gate_skips_unchanged_seed_unless_confirming_unknown() {
        let mut gate = SeedGate::default();
        assert!(gate.should_query(Some(10), false));
        gate.mark_queried(Some(10));
        assert!(!gate.should_query(Some(10), false));
        assert!(gate.should_query(Some(10), true));
        assert!(gate.should_query(Some(11), false));
        gate.mark_queried(Some(11));
        assert!(!gate.should_query(Some(11), false));
        assert!(gate.should_query(None, false));
    }

    #[test]
    fn native_handoff_requires_two_fresh_unknown_observations() {
        use CursorKind::{Normal, Text, UnknownCustom};
        let mut watcher = MacCursorShapeWatcher {
            #[cfg(target_os = "macos")]
            worker: macos::ShapeWorker::spawn(Vec::new()),
            #[cfg(target_os = "macos")]
            seed_gate: SeedGate::default(),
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
