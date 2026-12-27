//! Low-latency macOS cursor shape detection using `CGSCurrentCursorSeed` and
//! `CGSGetGlobalCursorData`, with a TIFF fallback if CGS cursor data is unavailable.

use std::time::{Duration, Instant};

use cursor_core::CursorKind;

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone)]
struct CursorFingerprint {
    tiff: Vec<u8>,
    rgba: Vec<u8>,
    width: f64,
    height: f64,
    hot_x: f64,
    hot_y: f64,
    role: CursorKind,
}

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone)]
struct RgbaSample {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
    hot_x: f64,
    hot_y: f64,
}

/// Skips redundant cursor queries while `CGSCurrentCursorSeed()` is unchanged.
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

/// Detects the active macOS cursor role using `CGSCurrentCursorSeed()` and
/// `CGSGetGlobalCursorData()`, avoiding AppKit's deprecated `currentSystemCursor`
/// IPC timeout whenever CGS cursor data is available.
#[derive(Debug)]
pub struct MacCursorShapeWatcher {
    #[cfg(target_os = "macos")]
    templates: Vec<CursorFingerprint>,
    #[cfg(target_os = "macos")]
    seed_gate: SeedGate,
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
            #[cfg(target_os = "macos")]
            seed_gate: SeedGate::default(),
            #[cfg(any(target_os = "macos", test))]
            pending_unknown: false,
            role: CursorKind::UnknownCustom,
            last_poll: Instant::now() - Duration::from_millis(45),
        }
    }

    pub fn poll(&mut self) {
        #[cfg(target_os = "macos")]
        {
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
                self.observe(macos::current_system_role(&self.templates));
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.last_poll.elapsed() >= Duration::from_millis(45) {
                self.last_poll = Instant::now();
            }
        }
    }

    // Only a fresh observation counts. Frames between seed changes reuse the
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

    fn matches_cgs_geometry(&self, width: f64, height: f64, hot_x: f64, hot_y: f64) -> bool {
        (self.width - width).abs() < 1.0
            && (self.height - height).abs() < 1.0
            && (self.hot_x - hot_x).abs() < 1.0
            && (self.hot_y - hot_y).abs() < 1.0
    }
}

#[cfg(any(target_os = "macos", test))]
fn mean_abs_diff(a: &[u8], b: &[u8], swap_rb: bool) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return f64::INFINITY;
    }
    let mut sum = 0u64;
    let pixels = a.len() / 4;
    for i in 0..pixels {
        let base = i * 4;
        let (r, g, bl, al) = if swap_rb {
            (a[base + 2], a[base + 1], a[base], a[base + 3])
        } else {
            (a[base], a[base + 1], a[base + 2], a[base + 3])
        };
        sum += r.abs_diff(b[base]) as u64
            + g.abs_diff(b[base + 1]) as u64
            + bl.abs_diff(b[base + 2]) as u64
            + al.abs_diff(b[base + 3]) as u64;
    }
    sum as f64 / a.len() as f64
}

/// Matches a raw 32-bit CGS cursor bitmap against rendered template bitmaps.
/// Returns `(matched_role, best_candidate_role, best_mad)` for diagnostics.
#[cfg(any(target_os = "macos", test))]
fn match_rgba_sample(
    sample: &RgbaSample,
    templates: &[CursorFingerprint],
) -> (CursorKind, Option<CursorKind>, f64) {
    const MAX_MAD: f64 = 12.0;
    let w = sample.width as f64;
    let h = sample.height as f64;
    let mut best: Option<(CursorKind, f64)> = None;
    for template in templates {
        if !template.matches_cgs_geometry(w, h, sample.hot_x, sample.hot_y) {
            continue;
        }
        if template.rgba.len() != sample.pixels.len() {
            continue;
        }
        let mad_rgba = mean_abs_diff(&sample.pixels, &template.rgba, false);
        let mad_bgra = mean_abs_diff(&sample.pixels, &template.rgba, true);
        let mad = mad_rgba.min(mad_bgra);
        if best.is_none() || best.is_some_and(|(_, prev)| mad < prev) {
            best = Some((template.role, mad));
        }
        if mad < 0.01 {
            return (template.role, Some(template.role), mad);
        }
    }
    match best {
        Some((role, mad)) if mad <= MAX_MAD => (role, Some(role), mad),
        Some((role, mad)) => (CursorKind::UnknownCustom, Some(role), mad),
        None => (CursorKind::UnknownCustom, None, f64::INFINITY),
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
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use super::{match_fingerprint, match_rgba_sample, CursorFingerprint, CursorKind, RgbaSample};

    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    const RTLD_LAZY: i32 = 1;
    const RTLD_LOCAL: i32 = 4;
    const K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST: u32 = 1;
    const K_CG_BITMAP_BYTE_ORDER_32_BIG: u32 = 4 << 12;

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

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGRect {
        origin: NSPoint,
        size: NSSize,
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

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            space: *mut c_void,
            bitmap_info: u32,
        ) -> *mut c_void;
        fn CGContextDrawImage(context: *mut c_void, rect: CGRect, image: *mut c_void);
        fn CGContextRelease(context: *mut c_void);
    }

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}

    extern "C" {
        fn dlopen(filename: *const c_char, flags: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    #[derive(Clone, Copy)]
    struct CgsSymbols {
        main_cid: usize,
        default_cid: usize,
        seed: usize,
        data_size: usize,
        data: usize,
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

    fn cgs_symbols() -> &'static CgsSymbols {
        static SYMBOLS: OnceLock<CgsSymbols> = OnceLock::new();
        SYMBOLS.get_or_init(|| unsafe {
            let skylight = dlopen(
                c"/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );
            let core_graphics = dlopen(
                c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics".as_ptr(),
                RTLD_LAZY | RTLD_LOCAL,
            );
            CgsSymbols {
                main_cid: lookup(
                    b"CGSMainConnectionID\0",
                    &[skylight, core_graphics, RTLD_DEFAULT],
                ) as usize,
                default_cid: lookup(
                    b"_CGSDefaultConnection\0",
                    &[core_graphics, skylight, RTLD_DEFAULT],
                ) as usize,
                seed: lookup(
                    b"CGSCurrentCursorSeed\0",
                    &[skylight, core_graphics, RTLD_DEFAULT],
                ) as usize,
                data_size: lookup(
                    b"CGSGetGlobalCursorDataSize\0",
                    &[skylight, core_graphics, RTLD_DEFAULT],
                ) as usize,
                data: lookup(
                    b"CGSGetGlobalCursorData\0",
                    &[skylight, core_graphics, RTLD_DEFAULT],
                ) as usize,
            }
        })
    }

    pub fn current_cursor_seed() -> Option<i32> {
        let addr = cgs_symbols().seed;
        if addr == 0 {
            return None;
        }
        // SAFETY: CGSCurrentCursorSeed takes no args and returns an i32 seed.
        let seed_fn: extern "C" fn() -> i32 = unsafe { transmute(addr) };
        Some(seed_fn())
    }

    fn cgs_global_cursor_sample() -> Option<RgbaSample> {
        let sym = cgs_symbols();
        let cid_addr = if sym.main_cid != 0 {
            sym.main_cid
        } else {
            sym.default_cid
        };
        if cid_addr == 0 || sym.data_size == 0 || sym.data == 0 {
            return None;
        }
        // SAFETY: Signatures match SkyLight/CoreGraphics CGSGetGlobalCursorData*.
        unsafe {
            let cid_fn: extern "C" fn() -> u32 = transmute(cid_addr);
            let size_fn: extern "C" fn(u32, *mut i32) -> i32 = transmute(sym.data_size);
            let data_fn: extern "C" fn(
                u32,
                *mut u8,
                *mut i32,
                *mut i32,
                *mut CGRect,
                *mut NSPoint,
                *mut i32,
                *mut i32,
                *mut i32,
            ) -> i32 = transmute(sym.data);

            let cid = cid_fn();
            if cid == 0 {
                return None;
            }
            let mut size = 0i32;
            if size_fn(cid, &mut size) != 0 || size <= 0 || size > 1_048_576 {
                return None;
            }
            let mut raw = vec![0u8; size as usize];
            let mut out_size = size;
            let mut row_bytes = 0i32;
            let mut rect = CGRect::default();
            let mut hot = NSPoint::default();
            let mut depth = 0i32;
            let mut comps = 0i32;
            let mut bpc = 0i32;
            if data_fn(
                cid,
                raw.as_mut_ptr(),
                &mut out_size,
                &mut row_bytes,
                &mut rect,
                &mut hot,
                &mut depth,
                &mut comps,
                &mut bpc,
            ) != 0
            {
                return None;
            }
            let width = rect.size.width.round() as isize;
            let height = rect.size.height.round() as isize;
            let row = row_bytes as isize;
            if width <= 0 || height <= 0 || depth != 32 || comps != 4 || bpc != 8 {
                return None;
            }
            let width = width as usize;
            let height = height as usize;
            let row = row as usize;
            let tightly_packed_row = width.checked_mul(4)?;
            let needed = row.checked_mul(height)?;
            if row < tightly_packed_row || needed > raw.len() {
                return None;
            }
            let pixels = if row == tightly_packed_row {
                raw.truncate(needed);
                raw
            } else {
                let mut packed = Vec::with_capacity(tightly_packed_row * height);
                for y in 0..height {
                    let start = y * row;
                    packed.extend_from_slice(&raw[start..start + tightly_packed_row]);
                }
                packed
            };
            Some(RgbaSample {
                pixels,
                width,
                height,
                hot_x: hot.x,
                hot_y: hot.y,
            })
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

    unsafe fn msg_cg_image(receiver: *mut c_void, rect: *mut CGRect) -> *mut c_void {
        let f: extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut CGRect,
            *mut c_void,
            *mut c_void,
        ) -> *mut c_void = unsafe { transmute(objc_msgSend as *const ()) };
        f(
            receiver,
            sel(b"CGImageForProposedRect:context:hints:\0"),
            rect,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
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

    unsafe fn render_ns_image_rgba(image: *mut c_void, size: NSSize) -> Option<Vec<u8>> {
        let width = size.width.round() as isize;
        let height = size.height.round() as isize;
        if width <= 0 || height <= 0 || width > 256 || height > 256 {
            return None;
        }
        let width = width as usize;
        let height = height as usize;
        let mut rect = CGRect {
            origin: NSPoint { x: 0.0, y: 0.0 },
            size,
        };
        let cg_image = unsafe { msg_cg_image(image, &mut rect) };
        if cg_image.is_null() {
            return None;
        }
        let row_bytes = width * 4;
        let mut buf = vec![0u8; row_bytes * height];
        let space = unsafe { CGColorSpaceCreateDeviceRGB() };
        if space.is_null() {
            return None;
        }
        let ctx = unsafe {
            CGBitmapContextCreate(
                buf.as_mut_ptr() as *mut c_void,
                width,
                height,
                8,
                row_bytes,
                space,
                K_CG_IMAGE_ALPHA_PREMULTIPLIED_LAST | K_CG_BITMAP_BYTE_ORDER_32_BIG,
            )
        };
        unsafe { CGColorSpaceRelease(space) };
        if ctx.is_null() {
            return None;
        }
        unsafe {
            CGContextDrawImage(ctx, rect, cg_image);
            CGContextRelease(ctx);
        }
        Some(buf)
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
        let rgba = if candidates.is_none() {
            unsafe { render_ns_image_rgba(image, size) }.unwrap_or_default()
        } else {
            Vec::new()
        };
        Some(CursorFingerprint {
            tiff,
            rgba,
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
        let started = Instant::now();
        if let Some(sample) = cgs_global_cursor_sample() {
            let (role, best_role, best_mad) = match_rgba_sample(&sample, templates);
            let elapsed = started.elapsed();
            if elapsed > Duration::from_millis(20) {
                eprintln!(
                    "[macos-prototype] shape detail cgs=true query_ms={:.3}",
                    elapsed.as_secs_f64() * 1000.0
                );
            }
            if role == CursorKind::UnknownCustom {
                eprintln!(
                    "[macos-prototype] cgs unmatched rect={}x{} hot={:.1},{:.1} best={best_role:?} mad={best_mad:.2}",
                    sample.width, sample.height, sample.hot_x, sample.hot_y
                );
            }
            return role;
        }
        // Fallback when CGSGetGlobalCursorData is unavailable.
        // SAFETY: This function is called from the AppKit main thread.
        unsafe {
            with_autorelease_pool(|| {
                let Some((class, current_selector)) = cursor_class_method(CURRENT_CURSOR) else {
                    return CursorKind::UnknownCustom;
                };
                let cursor = msg0(class, current_selector);
                let queried = Instant::now();
                let current = cursor_fingerprint(cursor, CursorKind::Normal, Some(templates));
                let finished = Instant::now();
                if finished.duration_since(started) > Duration::from_millis(20) {
                    eprintln!(
                        "[macos-prototype] shape detail cgs=false query_ms={:.3} fingerprint_ms={:.3}",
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
            templates: Vec::new(),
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
        rgba: &[u8],
        width: f64,
        height: f64,
        hot_x: f64,
        hot_y: f64,
        role: CursorKind,
    ) -> CursorFingerprint {
        CursorFingerprint {
            tiff: tiff.to_vec(),
            rgba: rgba.to_vec(),
            width,
            height,
            hot_x,
            hot_y,
            role,
        }
    }

    #[test]
    fn rgba_sample_matches_exact_and_bgra_order() {
        let tpl = fingerprint(
            b"",
            &[10, 20, 30, 255],
            1.0,
            1.0,
            0.0,
            0.0,
            CursorKind::Pointer,
        );
        let exact = RgbaSample {
            pixels: vec![10, 20, 30, 255],
            width: 1,
            height: 1,
            hot_x: 0.0,
            hot_y: 0.0,
        };
        let bgra = RgbaSample {
            pixels: vec![30, 20, 10, 255],
            width: 1,
            height: 1,
            hot_x: 0.0,
            hot_y: 0.0,
        };
        assert_eq!(
            match_rgba_sample(&exact, std::slice::from_ref(&tpl)).0,
            CursorKind::Pointer
        );
        assert_eq!(match_rgba_sample(&bgra, &[tpl]).0, CursorKind::Pointer);
    }

    #[test]
    fn rgba_sample_rejects_custom_color_with_same_geometry() {
        let tpl = fingerprint(b"", &[0, 0, 0, 255], 1.0, 1.0, 0.0, 0.0, CursorKind::Normal);
        let red = RgbaSample {
            pixels: vec![255, 0, 0, 255],
            width: 1,
            height: 1,
            hot_x: 0.0,
            hot_y: 0.0,
        };
        assert_eq!(match_rgba_sample(&red, &[tpl]).0, CursorKind::UnknownCustom);
    }

    #[test]
    fn exact_tiff_match_takes_precedence_over_geometry() {
        let arrow = fingerprint(b"arrow", &[], 16.0, 16.0, 0.0, 0.0, CursorKind::Normal);
        let hand = fingerprint(b"hand", &[], 16.0, 16.0, 0.0, 0.0, CursorKind::Pointer);

        assert_eq!(
            match_fingerprint(&hand, &[arrow, hand.clone()]),
            CursorKind::Pointer
        );
    }

    #[test]
    fn matching_geometry_does_not_override_a_different_image() {
        let hand = fingerprint(
            b"hand-template",
            &[],
            20.0,
            20.0,
            8.0,
            2.0,
            CursorKind::Pointer,
        );
        let current = fingerprint(
            b"system-hand",
            &[],
            20.0,
            20.0,
            8.0,
            2.0,
            CursorKind::Normal,
        );

        assert_eq!(
            match_fingerprint(&current, &[hand]),
            CursorKind::UnknownCustom
        );
    }

    #[test]
    fn different_hotspot_yields_to_native() {
        let arrow = fingerprint(b"arrow", &[], 16.0, 16.0, 0.0, 0.0, CursorKind::Normal);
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
        let custom = fingerprint(b"custom", &[], 30.0, 10.0, 15.0, 5.0, CursorKind::Normal);

        assert_eq!(match_fingerprint(&custom, &[]), CursorKind::UnknownCustom);
    }
}
