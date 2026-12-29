//! X11 cursor input, ARGB transparent overlay presenter, and RAII cursor hider.
//!
//! Libraries (`libX11.so.6`, `libXfixes.so.3`, `libXext.so.6`, and optional
//! `libXi.so.6`) are resolved at runtime with `dlopen` so builds require zero
//! extra link-time flags on Arch Linux or Ubuntu CI.

#[cfg(not(target_os = "linux"))]
use crate::PlatformError;

/// Converts tightly packed premultiplied RGBA8 pixels into little-endian BGRA8 (`ZPixmap`).
pub fn rgba_to_bgra_premultiplied(rgba: &[u8], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(rgba.len());
    for px in rgba.chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
}

/// Parses `Xft.dpi:` from the X11 `RESOURCE_MANAGER` property string.
pub fn parse_xft_dpi(resource_manager: &str) -> Option<u32> {
    for line in resource_manager.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Xft.dpi:") {
            let value = rest.trim().parse::<f32>().ok()?;
            if value.is_finite() && (48.0..=576.0).contains(&value) {
                return Some(value.round() as u32);
            }
        }
    }
    None
}

/// Computes the top-left overlay window origin so the cursor hotspot rests at frame center.
pub fn overlay_origin_for_cursor(position: (f64, f64), width: u32, height: u32) -> (i32, i32) {
    (
        (position.0 - width as f64 * 0.5).round() as i32,
        (position.1 - height as f64 * 0.5).round() as i32,
    )
}

/// Resolves a semantic `CursorKind` from XFixes `name`, falling back to `atom` when `name` is null or empty.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn resolve_cursor_kind(
    direct_name: Option<&str>,
    atom_name: impl FnOnce() -> Option<String>,
) -> cursor_core::CursorKind {
    if let Some(name) = direct_name.filter(|s| !s.is_empty()) {
        return crate::cursor_map::cursor_kind_from_x11_name(name);
    }
    match atom_name() {
        Some(name) if !name.is_empty() => crate::cursor_map::cursor_kind_from_x11_name(&name),
        _ => cursor_core::CursorKind::UnknownCustom,
    }
}

/// Queries the active X11 `Xft.dpi` value when running on Linux under X11.
pub fn query_system_dpi() -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        native::query_system_dpi()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr, CString};
    use std::marker::PhantomData;
    use std::rc::Rc;

    use cursor_core::{ButtonMask, CursorKind, CursorSnapshot};
    use cursor_platform::{CursorFrame, CursorInput, CursorPresenter};
    use glam::Vec2;

    use super::{
        overlay_origin_for_cursor, parse_xft_dpi, resolve_cursor_kind, rgba_to_bgra_premultiplied,
    };
    use crate::PlatformError;

    const RTLD_LAZY: c_int = 1;
    const RTLD_LOCAL: c_int = 0;
    const TRUE_COLOR: c_int = 4;
    const INPUT_OUTPUT: c_uint = 1;
    const Z_PIXMAP: c_int = 2;
    const SHAPE_INPUT: c_int = 2;
    const SHAPE_SET: c_int = 0;
    const UNSORTED: c_int = 0;

    const CW_BACK_PIXEL: c_ulong = 1 << 1;
    const CW_BORDER_PIXEL: c_ulong = 1 << 3;
    const CW_OVERRIDE_REDIRECT: c_ulong = 1 << 9;
    const CW_SAVE_UNDER: c_ulong = 1 << 10;
    const CW_COLORMAP: c_ulong = 1 << 13;

    const BUTTON1_MASK: c_uint = 1 << 8;
    const BUTTON2_MASK: c_uint = 1 << 9;
    const BUTTON3_MASK: c_uint = 1 << 10;
    const PROP_MODE_REPLACE: c_int = 0;
    const XA_ATOM: c_ulong = 4;
    const XA_CARDINAL: c_ulong = 6;
    const ALLOC_NONE: c_int = 0;

    const GENERIC_EVENT: c_int = 35;
    const XI_RAW_BUTTON_PRESS: c_int = 15;
    const XI_ALL_MASTER_DEVICES: c_int = 1;

    type Display = c_void;
    type Window = c_ulong;
    type Atom = c_ulong;
    type Colormap = c_ulong;
    type Gc = *mut c_void;

    #[repr(C)]
    struct Visual {
        _opaque: [u8; 0],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct XVisualInfo {
        visual: *mut Visual,
        visualid: c_ulong,
        screen: c_int,
        depth: c_int,
        class: c_int,
        red_mask: c_ulong,
        green_mask: c_ulong,
        blue_mask: c_ulong,
        colormap_size: c_int,
        bits_per_rgb: c_int,
    }

    #[repr(C)]
    #[derive(Default)]
    struct XSetWindowAttributes {
        background_pixmap: c_ulong,
        background_pixel: c_ulong,
        border_pixmap: c_ulong,
        border_pixel: c_ulong,
        bit_gravity: c_int,
        win_gravity: c_int,
        backing_store: c_int,
        backing_planes: c_ulong,
        backing_pixel: c_ulong,
        save_under: c_int,
        event_mask: c_long,
        do_not_propagate_mask: c_long,
        override_redirect: c_int,
        colormap: Colormap,
        cursor: c_ulong,
    }

    #[repr(C)]
    struct XRectangle {
        x: i16,
        y: i16,
        width: u16,
        height: u16,
    }

    #[repr(C)]
    struct XFixesCursorImage {
        x: i16,
        y: i16,
        width: u16,
        height: u16,
        xhot: u16,
        yhot: u16,
        cursor_serial: c_ulong,
        pixels: *mut c_ulong,
        atom: Atom,
        name: *const c_char,
    }

    #[repr(C)]
    struct XImage {
        width: c_int,
        height: c_int,
        xoffset: c_int,
        format: c_int,
        data: *mut c_char,
        byte_order: c_int,
        bitmap_unit: c_int,
        bitmap_bit_order: c_int,
        bitmap_pad: c_int,
        depth: c_int,
        bytes_per_line: c_int,
        bits_per_pixel: c_int,
        red_mask: c_ulong,
        green_mask: c_ulong,
        blue_mask: c_ulong,
        obdata: *mut c_void,
        _funcs: [usize; 8],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct XGenericEventCookie {
        kind: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut Display,
        extension: c_int,
        evtype: c_int,
        cookie: c_uint,
        data: *mut c_void,
    }

    #[repr(C)]
    union XEvent {
        kind: c_int,
        xcookie: XGenericEventCookie,
        _pad: [c_long; 24],
    }

    #[repr(C)]
    struct XIEventMask {
        deviceid: c_int,
        mask_len: c_int,
        mask: *mut u8,
    }

    #[repr(C)]
    struct XIRawEvent {
        kind: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut Display,
        extension: c_int,
        evtype: c_int,
        time: c_ulong,
        deviceid: c_int,
        sourceid: c_int,
        detail: c_int,
        flags: c_int,
    }

    struct LibX11 {
        handle: *mut c_void,
        open_display: unsafe extern "C" fn(*const c_char) -> *mut Display,
        close_display: unsafe extern "C" fn(*mut Display) -> c_int,
        default_screen: unsafe extern "C" fn(*mut Display) -> c_int,
        default_root_window: unsafe extern "C" fn(*mut Display) -> Window,
        flush: unsafe extern "C" fn(*mut Display) -> c_int,
        sync: unsafe extern "C" fn(*mut Display, c_int) -> c_int,
        pending: unsafe extern "C" fn(*mut Display) -> c_int,
        next_event: unsafe extern "C" fn(*mut Display, *mut XEvent) -> c_int,
        get_event_data: unsafe extern "C" fn(*mut Display, *mut XGenericEventCookie) -> c_int,
        free_event_data: unsafe extern "C" fn(*mut Display, *mut XGenericEventCookie),
        query_extension: unsafe extern "C" fn(
            *mut Display,
            *const c_char,
            *mut c_int,
            *mut c_int,
            *mut c_int,
        ) -> c_int,
        query_pointer: unsafe extern "C" fn(
            *mut Display,
            Window,
            *mut Window,
            *mut Window,
            *mut c_int,
            *mut c_int,
            *mut c_int,
            *mut c_int,
            *mut c_uint,
        ) -> c_int,
        intern_atom: unsafe extern "C" fn(*mut Display, *const c_char, c_int) -> Atom,
        get_selection_owner: unsafe extern "C" fn(*mut Display, Atom) -> Window,
        get_atom_name: unsafe extern "C" fn(*mut Display, Atom) -> *mut c_char,
        resource_manager_string: unsafe extern "C" fn(*mut Display) -> *mut c_char,
        match_visual_info:
            unsafe extern "C" fn(*mut Display, c_int, c_int, c_int, *mut XVisualInfo) -> c_int,
        create_colormap: unsafe extern "C" fn(*mut Display, Window, *mut Visual, c_int) -> Colormap,
        free_colormap: unsafe extern "C" fn(*mut Display, Colormap) -> c_int,
        create_window: unsafe extern "C" fn(
            *mut Display,
            Window,
            c_int,
            c_int,
            c_uint,
            c_uint,
            c_uint,
            c_int,
            c_uint,
            *mut Visual,
            c_ulong,
            *mut XSetWindowAttributes,
        ) -> Window,
        destroy_window: unsafe extern "C" fn(*mut Display, Window) -> c_int,
        map_raised: unsafe extern "C" fn(*mut Display, Window) -> c_int,
        unmap_window: unsafe extern "C" fn(*mut Display, Window) -> c_int,
        move_window: unsafe extern "C" fn(*mut Display, Window, c_int, c_int) -> c_int,
        raise_window: unsafe extern "C" fn(*mut Display, Window) -> c_int,
        change_property: unsafe extern "C" fn(
            *mut Display,
            Window,
            Atom,
            Atom,
            c_int,
            c_int,
            *const u8,
            c_int,
        ) -> c_int,
        create_gc: unsafe extern "C" fn(*mut Display, Window, c_ulong, *mut c_void) -> Gc,
        free_gc: unsafe extern "C" fn(*mut Display, Gc) -> c_int,
        create_image: unsafe extern "C" fn(
            *mut Display,
            *mut Visual,
            c_uint,
            c_int,
            c_int,
            *mut c_char,
            c_uint,
            c_uint,
            c_int,
            c_int,
        ) -> *mut XImage,
        put_image: unsafe extern "C" fn(
            *mut Display,
            Window,
            Gc,
            *mut XImage,
            c_int,
            c_int,
            c_int,
            c_int,
            c_uint,
            c_uint,
        ) -> c_int,
        free_x: unsafe extern "C" fn(*mut c_void) -> c_int,
    }

    struct LibXFixes {
        handle: *mut c_void,
        get_cursor_image: unsafe extern "C" fn(*mut Display) -> *mut XFixesCursorImage,
        hide_cursor: unsafe extern "C" fn(*mut Display, Window),
        show_cursor: unsafe extern "C" fn(*mut Display, Window),
    }

    struct LibXExt {
        handle: *mut c_void,
        shape_combine_rectangles: unsafe extern "C" fn(
            *mut Display,
            Window,
            c_int,
            c_int,
            c_int,
            *mut XRectangle,
            c_int,
            c_int,
            c_int,
        ),
    }

    struct LibXi {
        handle: *mut c_void,
        select_events: unsafe extern "C" fn(*mut Display, Window, *mut XIEventMask, c_int) -> c_int,
    }

    unsafe fn sym<T: Copy>(lib: *mut c_void, name: &[u8]) -> Result<T, PlatformError> {
        let ptr = unsafe { libc::dlsym(lib, name.as_ptr().cast::<c_char>()) };
        if ptr.is_null() {
            let label = String::from_utf8_lossy(name);
            return Err(PlatformError::Linux(format!(
                "missing X11 symbol {}",
                label.trim_end_matches('\0')
            )));
        }
        // SAFETY: Symbol signature matches the C ABI declared in the loader struct.
        Ok(unsafe { std::mem::transmute_copy(&ptr) })
    }

    fn open_lib(name: &[u8]) -> Result<*mut c_void, PlatformError> {
        // SAFETY: `name` is a NUL-terminated static library soname.
        let handle =
            unsafe { libc::dlopen(name.as_ptr().cast::<c_char>(), RTLD_LAZY | RTLD_LOCAL) };
        if handle.is_null() {
            return Err(PlatformError::Unsupported("X11 shared library missing"));
        }
        Ok(handle)
    }

    impl LibX11 {
        fn load() -> Result<Self, PlatformError> {
            let handle = open_lib(b"libX11.so.6\0")?;
            // SAFETY: Loaded symbols match libX11 C signatures.
            let loaded = unsafe {
                (|| -> Result<Self, PlatformError> {
                    Ok(Self {
                        handle,
                        open_display: sym(handle, b"XOpenDisplay\0")?,
                        close_display: sym(handle, b"XCloseDisplay\0")?,
                        default_screen: sym(handle, b"XDefaultScreen\0")?,
                        default_root_window: sym(handle, b"XDefaultRootWindow\0")?,
                        flush: sym(handle, b"XFlush\0")?,
                        sync: sym(handle, b"XSync\0")?,
                        pending: sym(handle, b"XPending\0")?,
                        next_event: sym(handle, b"XNextEvent\0")?,
                        get_event_data: sym(handle, b"XGetEventData\0")?,
                        free_event_data: sym(handle, b"XFreeEventData\0")?,
                        query_extension: sym(handle, b"XQueryExtension\0")?,
                        query_pointer: sym(handle, b"XQueryPointer\0")?,
                        intern_atom: sym(handle, b"XInternAtom\0")?,
                        get_selection_owner: sym(handle, b"XGetSelectionOwner\0")?,
                        get_atom_name: sym(handle, b"XGetAtomName\0")?,
                        resource_manager_string: sym(handle, b"XResourceManagerString\0")?,
                        match_visual_info: sym(handle, b"XMatchVisualInfo\0")?,
                        create_colormap: sym(handle, b"XCreateColormap\0")?,
                        free_colormap: sym(handle, b"XFreeColormap\0")?,
                        create_window: sym(handle, b"XCreateWindow\0")?,
                        destroy_window: sym(handle, b"XDestroyWindow\0")?,
                        map_raised: sym(handle, b"XMapRaised\0")?,
                        unmap_window: sym(handle, b"XUnmapWindow\0")?,
                        move_window: sym(handle, b"XMoveWindow\0")?,
                        raise_window: sym(handle, b"XRaiseWindow\0")?,
                        change_property: sym(handle, b"XChangeProperty\0")?,
                        create_gc: sym(handle, b"XCreateGC\0")?,
                        free_gc: sym(handle, b"XFreeGC\0")?,
                        create_image: sym(handle, b"XCreateImage\0")?,
                        put_image: sym(handle, b"XPutImage\0")?,
                        free_x: sym(handle, b"XFree\0")?,
                    })
                })()
            };
            if loaded.is_err() {
                unsafe {
                    libc::dlclose(handle);
                }
            }
            loaded
        }
    }

    impl Drop for LibX11 {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }

    impl LibXFixes {
        fn load() -> Result<Self, PlatformError> {
            let handle = open_lib(b"libXfixes.so.3\0")?;
            let loaded = unsafe {
                (|| -> Result<Self, PlatformError> {
                    Ok(Self {
                        handle,
                        get_cursor_image: sym(handle, b"XFixesGetCursorImage\0")?,
                        hide_cursor: sym(handle, b"XFixesHideCursor\0")?,
                        show_cursor: sym(handle, b"XFixesShowCursor\0")?,
                    })
                })()
            };
            if loaded.is_err() {
                unsafe {
                    libc::dlclose(handle);
                }
            }
            loaded
        }
    }

    impl Drop for LibXFixes {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }

    impl LibXExt {
        fn load() -> Result<Self, PlatformError> {
            let handle = open_lib(b"libXext.so.6\0")?;
            let loaded = unsafe {
                (|| -> Result<Self, PlatformError> {
                    Ok(Self {
                        handle,
                        shape_combine_rectangles: sym(handle, b"XShapeCombineRectangles\0")?,
                    })
                })()
            };
            if loaded.is_err() {
                unsafe {
                    libc::dlclose(handle);
                }
            }
            loaded
        }
    }

    impl Drop for LibXExt {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }

    impl LibXi {
        fn load() -> Option<Self> {
            let handle = open_lib(b"libXi.so.6\0").ok()?;
            let select_events = unsafe { sym(handle, b"XISelectEvents\0") }.ok();
            match select_events {
                Some(select_events) => Some(Self {
                    handle,
                    select_events,
                }),
                None => {
                    unsafe {
                        libc::dlclose(handle);
                    }
                    None
                }
            }
        }
    }

    impl Drop for LibXi {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.handle);
            }
        }
    }

    pub fn query_system_dpi() -> Option<u32> {
        let x11 = LibX11::load().ok()?;
        let display = unsafe { (x11.open_display)(std::ptr::null()) };
        if display.is_null() {
            return None;
        }
        let rms = unsafe { (x11.resource_manager_string)(display) };
        let dpi = if rms.is_null() {
            None
        } else {
            let text = unsafe { CStr::from_ptr(rms) }.to_string_lossy();
            parse_xft_dpi(&text)
        };
        unsafe {
            (x11.close_display)(display);
        }
        dpi
    }

    pub struct X11CursorInput {
        x11: LibX11,
        xfixes: LibXFixes,
        xi: Option<LibXi>,
        xi_opcode: Option<c_int>,
        display: *mut Display,
        root: Window,
        last_pos: Option<Vec2>,
        last_time_sec: Option<f64>,
        dpi: Option<u32>,
        _affinity: PhantomData<Rc<()>>,
    }

    impl std::fmt::Debug for X11CursorInput {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("X11CursorInput")
                .field("xi_enabled", &self.xi_opcode.is_some())
                .field("dpi", &self.dpi)
                .finish()
        }
    }

    impl X11CursorInput {
        pub fn new() -> Result<Self, PlatformError> {
            let x11 = LibX11::load()?;
            let xfixes = LibXFixes::load()?;
            let display = unsafe { (x11.open_display)(std::ptr::null()) };
            if display.is_null() {
                return Err(PlatformError::Linux(
                    "XOpenDisplay failed (is DISPLAY set and X11 running?)".to_owned(),
                ));
            }
            let root = unsafe { (x11.default_root_window)(display) };
            let rms = unsafe { (x11.resource_manager_string)(display) };
            let dpi = if rms.is_null() {
                None
            } else {
                let text = unsafe { CStr::from_ptr(rms) }.to_string_lossy();
                parse_xft_dpi(&text)
            };

            let xi = LibXi::load();
            let mut xi_opcode = None;
            if let Some(ref xi_lib) = xi {
                let mut opcode = 0;
                let mut event = 0;
                let mut error = 0;
                let ext = unsafe {
                    (x11.query_extension)(
                        display,
                        c"XInputExtension".as_ptr(),
                        &mut opcode,
                        &mut event,
                        &mut error,
                    )
                };
                if ext != 0 {
                    let mut mask_bytes = [0u8; 4];
                    let byte_idx = (XI_RAW_BUTTON_PRESS / 8) as usize;
                    mask_bytes[byte_idx] |= 1u8 << (XI_RAW_BUTTON_PRESS % 8);
                    let mut ev_mask = XIEventMask {
                        deviceid: XI_ALL_MASTER_DEVICES,
                        mask_len: mask_bytes.len() as c_int,
                        mask: mask_bytes.as_mut_ptr(),
                    };
                    let status = unsafe { (xi_lib.select_events)(display, root, &mut ev_mask, 1) };
                    if status == 0 {
                        unsafe {
                            (x11.flush)(display);
                        }
                        xi_opcode = Some(opcode);
                    }
                }
            }

            Ok(Self {
                x11,
                xfixes,
                xi,
                xi_opcode,
                display,
                root,
                last_pos: None,
                last_time_sec: None,
                dpi,
                _affinity: PhantomData,
            })
        }

        pub fn scroll_available(&self) -> bool {
            self.xi.is_some() && self.xi_opcode.is_some()
        }

        pub fn query_scale(&self) -> f32 {
            if let Some(dpi) = self.dpi {
                return (dpi as f32 / 96.0).clamp(1.0, 4.0);
            }
            if let Ok(raw) = std::env::var("QT_SCALE_FACTOR") {
                if let Ok(v) = raw.trim().parse::<f32>() {
                    if v.is_finite() {
                        return v.clamp(1.0, 4.0);
                    }
                }
            }
            if let Ok(raw) = std::env::var("GDK_SCALE") {
                if let Ok(v) = raw.trim().parse::<f32>() {
                    if v.is_finite() {
                        return v.clamp(1.0, 4.0);
                    }
                }
            }
            1.0
        }

        fn drain_scroll_delta(&mut self) -> i32 {
            let Some(opcode) = self.xi_opcode else {
                return 0;
            };
            let mut wheel = 0i32;
            while unsafe { (self.x11.pending)(self.display) } > 0 {
                let mut ev = XEvent { kind: 0 };
                unsafe {
                    (self.x11.next_event)(self.display, &mut ev);
                }
                if unsafe { ev.kind } != GENERIC_EVENT {
                    continue;
                }
                let cookie = unsafe { &mut ev.xcookie };
                if cookie.extension != opcode || cookie.evtype != XI_RAW_BUTTON_PRESS {
                    continue;
                }
                if unsafe { (self.x11.get_event_data)(self.display, cookie) } != 0 {
                    if !cookie.data.is_null() {
                        let raw = unsafe { &*(cookie.data.cast::<XIRawEvent>()) };
                        match raw.detail {
                            4 => wheel += 120,
                            5 => wheel -= 120,
                            _ => {}
                        }
                    }
                    unsafe {
                        (self.x11.free_event_data)(self.display, cookie);
                    }
                }
            }
            wheel
        }

        fn current_cursor_kind(&self) -> CursorKind {
            let img = unsafe { (self.xfixes.get_cursor_image)(self.display) };
            if img.is_null() {
                return CursorKind::UnknownCustom;
            }
            let kind = unsafe {
                let name_ptr = (*img).name;
                let direct = if !name_ptr.is_null() {
                    Some(CStr::from_ptr(name_ptr).to_string_lossy())
                } else {
                    None
                };
                resolve_cursor_kind(direct.as_deref(), || {
                    if (*img).atom == 0 {
                        return None;
                    }
                    let atom_name = (self.x11.get_atom_name)(self.display, (*img).atom);
                    if atom_name.is_null() {
                        return None;
                    }
                    let name = CStr::from_ptr(atom_name).to_string_lossy().into_owned();
                    (self.x11.free_x)(atom_name.cast::<c_void>());
                    Some(name)
                })
            };
            unsafe {
                (self.x11.free_x)(img.cast::<c_void>());
            }
            kind
        }
    }

    impl CursorInput for X11CursorInput {
        type Error = PlatformError;

        fn sample_cursor(&mut self, now_sec: f64) -> Result<CursorSnapshot, Self::Error> {
            let mut root_ret = 0;
            let mut child_ret = 0;
            let mut root_x = 0;
            let mut root_y = 0;
            let mut win_x = 0;
            let mut win_y = 0;
            let mut mask = 0;
            let ok = unsafe {
                (self.x11.query_pointer)(
                    self.display,
                    self.root,
                    &mut root_ret,
                    &mut child_ret,
                    &mut root_x,
                    &mut root_y,
                    &mut win_x,
                    &mut win_y,
                    &mut mask,
                )
            };
            if ok == 0 {
                return Err(PlatformError::Linux("XQueryPointer failed".to_owned()));
            }
            let pos = Vec2::new(root_x as f32, root_y as f32);
            let velocity = match (self.last_pos, self.last_time_sec) {
                (Some(prev), Some(prev_t)) if now_sec > prev_t => {
                    (pos - prev) / (now_sec - prev_t) as f32
                }
                _ => Vec2::ZERO,
            };
            self.last_pos = Some(pos);
            self.last_time_sec = Some(now_sec);
            let wheel_delta = self.drain_scroll_delta();
            let kind = self.current_cursor_kind();

            Ok(CursorSnapshot {
                timestamp_sec: now_sec,
                position: pos,
                velocity,
                buttons: ButtonMask {
                    left: (mask & BUTTON1_MASK) != 0,
                    middle: (mask & BUTTON2_MASK) != 0,
                    right: (mask & BUTTON3_MASK) != 0,
                },
                wheel_delta,
                kind,
                visible: true,
            })
        }
    }

    impl Drop for X11CursorInput {
        fn drop(&mut self) {
            unsafe {
                (self.x11.close_display)(self.display);
            }
        }
    }

    pub struct X11OverlayPresenter {
        x11: LibX11,
        xext: LibXExt,
        display: *mut Display,
        window: Window,
        colormap: Colormap,
        gc: Gc,
        visual: *mut Visual,
        width: u32,
        height: u32,
        bgra_buf: Vec<u8>,
        visible: bool,
        _affinity: PhantomData<Rc<()>>,
    }

    impl std::fmt::Debug for X11OverlayPresenter {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("X11OverlayPresenter")
                .field("width", &self.width)
                .field("height", &self.height)
                .field("visible", &self.visible)
                .finish()
        }
    }

    impl X11OverlayPresenter {
        pub fn new(width: u32, height: u32) -> Result<Self, PlatformError> {
            if width == 0 || height == 0 {
                return Err(PlatformError::Linux(
                    "overlay size must be positive".to_owned(),
                ));
            }
            let x11 = LibX11::load()?;
            let xext = LibXExt::load()?;
            let display = unsafe { (x11.open_display)(std::ptr::null()) };
            if display.is_null() {
                return Err(PlatformError::Linux("XOpenDisplay failed".to_owned()));
            }
            let screen = unsafe { (x11.default_screen)(display) };
            let root = unsafe { (x11.default_root_window)(display) };

            let cm_name = CString::new(format!("_NET_WM_CM_S{screen}"))
                .map_err(|_| PlatformError::Linux("invalid compositor atom".to_owned()))?;
            let cm_atom = unsafe { (x11.intern_atom)(display, cm_name.as_ptr(), 0) };
            let cm_owner = unsafe { (x11.get_selection_owner)(display, cm_atom) };
            if cm_owner == 0 {
                unsafe {
                    (x11.close_display)(display);
                }
                return Err(PlatformError::Unsupported(
                    "X11 compositor (_NET_WM_CM_S*) is not running; ARGB transparent overlay unavailable",
                ));
            }

            let mut vinfo = XVisualInfo {
                visual: std::ptr::null_mut(),
                visualid: 0,
                screen: 0,
                depth: 0,
                class: 0,
                red_mask: 0,
                green_mask: 0,
                blue_mask: 0,
                colormap_size: 0,
                bits_per_rgb: 0,
            };
            let matched =
                unsafe { (x11.match_visual_info)(display, screen, 32, TRUE_COLOR, &mut vinfo) };
            if matched == 0 || vinfo.visual.is_null() {
                unsafe {
                    (x11.close_display)(display);
                }
                return Err(PlatformError::Unsupported("32-bit ARGB TrueColor visual"));
            }

            let colormap =
                unsafe { (x11.create_colormap)(display, root, vinfo.visual, ALLOC_NONE) };
            let mut attrs = XSetWindowAttributes {
                background_pixel: 0,
                border_pixel: 0,
                override_redirect: 1,
                save_under: 0,
                colormap,
                ..Default::default()
            };
            let window = unsafe {
                (x11.create_window)(
                    display,
                    root,
                    0,
                    0,
                    width,
                    height,
                    0,
                    32,
                    INPUT_OUTPUT,
                    vinfo.visual,
                    CW_BACK_PIXEL
                        | CW_BORDER_PIXEL
                        | CW_OVERRIDE_REDIRECT
                        | CW_SAVE_UNDER
                        | CW_COLORMAP,
                    &mut attrs,
                )
            };
            if window == 0 {
                unsafe {
                    (x11.free_colormap)(display, colormap);
                    (x11.close_display)(display);
                }
                return Err(PlatformError::Linux("XCreateWindow failed".to_owned()));
            }

            // Configure click-through input region via empty XShapeInput.
            let mut empty_rect = XRectangle {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
            };
            unsafe {
                (xext.shape_combine_rectangles)(
                    display,
                    window,
                    SHAPE_INPUT,
                    0,
                    0,
                    &mut empty_rect,
                    0,
                    SHAPE_SET,
                    UNSORTED,
                );
            }

            // Mark window type as DnD overlay and suppress compositor drop shadows.
            unsafe {
                let wt = (x11.intern_atom)(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), 0);
                let wt_dnd = (x11.intern_atom)(display, c"_NET_WM_WINDOW_TYPE_DND".as_ptr(), 0);
                (x11.change_property)(
                    display,
                    window,
                    wt,
                    XA_ATOM,
                    32,
                    PROP_MODE_REPLACE,
                    (&wt_dnd as *const Atom).cast::<u8>(),
                    1,
                );
                let compton_shadow = (x11.intern_atom)(display, c"_COMPTON_SHADOW".as_ptr(), 0);
                let no_shadow: c_ulong = 0;
                (x11.change_property)(
                    display,
                    window,
                    compton_shadow,
                    XA_CARDINAL,
                    32,
                    PROP_MODE_REPLACE,
                    (&no_shadow as *const c_ulong).cast::<u8>(),
                    1,
                );
                // Zero _GTK_FRAME_EXTENTS disables both drop shadows and background blur
                // under picom v13 default rules (in addition to _COMPTON_SHADOW = 0).
                let gtk_frame_extents =
                    (x11.intern_atom)(display, c"_GTK_FRAME_EXTENTS".as_ptr(), 0);
                let zero_extents: [c_ulong; 4] = [0; 4];
                (x11.change_property)(
                    display,
                    window,
                    gtk_frame_extents,
                    XA_CARDINAL,
                    32,
                    PROP_MODE_REPLACE,
                    zero_extents.as_ptr().cast::<u8>(),
                    4,
                );
                let st = (x11.intern_atom)(display, c"_NET_WM_STATE".as_ptr(), 0);
                let st_above = (x11.intern_atom)(display, c"_NET_WM_STATE_ABOVE".as_ptr(), 0);
                (x11.change_property)(
                    display,
                    window,
                    st,
                    XA_ATOM,
                    32,
                    PROP_MODE_REPLACE,
                    (&st_above as *const Atom).cast::<u8>(),
                    1,
                );
            }

            let gc = unsafe { (x11.create_gc)(display, window, 0, std::ptr::null_mut()) };
            if gc.is_null() {
                unsafe {
                    (x11.destroy_window)(display, window);
                    (x11.free_colormap)(display, colormap);
                    (x11.close_display)(display);
                }
                return Err(PlatformError::Linux("XCreateGC failed".to_owned()));
            }
            unsafe {
                (x11.flush)(display);
            }

            Ok(Self {
                x11,
                xext,
                display,
                window,
                colormap,
                gc,
                visual: vinfo.visual,
                width,
                height,
                bgra_buf: Vec::with_capacity((width * height * 4) as usize),
                visible: false,
                _affinity: PhantomData,
            })
        }

        pub fn set_visible(&mut self, visible: bool) {
            if self.visible == visible {
                return;
            }
            unsafe {
                if visible {
                    (self.x11.map_raised)(self.display, self.window);
                } else {
                    (self.x11.unmap_window)(self.display, self.window);
                }
                (self.x11.flush)(self.display);
            }
            self.visible = visible;
        }
    }

    impl CursorPresenter for X11OverlayPresenter {
        type Error = PlatformError;

        fn present_cursor(&mut self, frame: CursorFrame<'_>) -> Result<(), Self::Error> {
            frame
                .validate()
                .map_err(|e| PlatformError::Linux(e.to_string()))?;
            let _ = &self.xext;
            rgba_to_bgra_premultiplied(frame.pixels, &mut self.bgra_buf);
            let (ox, oy) = overlay_origin_for_cursor(frame.position, frame.width, frame.height);
            let ximage = unsafe {
                (self.x11.create_image)(
                    self.display,
                    self.visual,
                    32,
                    Z_PIXMAP,
                    0,
                    self.bgra_buf.as_mut_ptr().cast::<c_char>(),
                    frame.width,
                    frame.height,
                    32,
                    (frame.width * 4) as c_int,
                )
            };
            if ximage.is_null() {
                return Err(PlatformError::Linux("XCreateImage failed".to_owned()));
            }
            // Prevent XDestroyImage from freeing Rust's `self.bgra_buf`; free only the header via XFree.
            unsafe {
                (self.x11.move_window)(self.display, self.window, ox, oy);
                if !self.visible {
                    (self.x11.map_raised)(self.display, self.window);
                    self.visible = true;
                } else {
                    (self.x11.raise_window)(self.display, self.window);
                }
                (self.x11.put_image)(
                    self.display,
                    self.window,
                    self.gc,
                    ximage,
                    0,
                    0,
                    0,
                    0,
                    frame.width.min(self.width),
                    frame.height.min(self.height),
                );
                (*ximage).data = std::ptr::null_mut();
                (self.x11.free_x)(ximage.cast::<c_void>());
                (self.x11.flush)(self.display);
            }
            Ok(())
        }
    }

    impl Drop for X11OverlayPresenter {
        fn drop(&mut self) {
            unsafe {
                (self.x11.unmap_window)(self.display, self.window);
                (self.x11.free_gc)(self.display, self.gc);
                (self.x11.destroy_window)(self.display, self.window);
                (self.x11.free_colormap)(self.display, self.colormap);
                (self.x11.flush)(self.display);
                (self.x11.close_display)(self.display);
            }
        }
    }

    pub struct X11CursorHider {
        x11: LibX11,
        xfixes: LibXFixes,
        display: *mut Display,
        root: Window,
        hidden: bool,
        _affinity: PhantomData<Rc<()>>,
    }

    impl std::fmt::Debug for X11CursorHider {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("X11CursorHider")
                .field("hidden", &self.hidden)
                .finish()
        }
    }

    impl X11CursorHider {
        pub fn new() -> Result<Self, PlatformError> {
            let x11 = LibX11::load()?;
            let xfixes = LibXFixes::load()?;
            let display = unsafe { (x11.open_display)(std::ptr::null()) };
            if display.is_null() {
                return Err(PlatformError::Linux("XOpenDisplay failed".to_owned()));
            }
            let root = unsafe { (x11.default_root_window)(display) };
            Ok(Self {
                x11,
                xfixes,
                display,
                root,
                hidden: false,
                _affinity: PhantomData,
            })
        }

        pub fn is_hidden(&self) -> bool {
            self.hidden
        }

        pub fn set_hidden(&mut self, hide: bool) {
            if self.hidden == hide {
                return;
            }
            unsafe {
                if hide {
                    (self.xfixes.hide_cursor)(self.display, self.root);
                    (self.x11.flush)(self.display);
                } else {
                    (self.xfixes.show_cursor)(self.display, self.root);
                    (self.x11.sync)(self.display, 0);
                }
            }
            self.hidden = hide;
        }
    }

    impl Drop for X11CursorHider {
        fn drop(&mut self) {
            if self.hidden {
                self.set_hidden(false);
            }
            unsafe {
                (self.x11.close_display)(self.display);
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use native::{X11CursorHider, X11CursorInput, X11OverlayPresenter};

#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct X11CursorInput;
#[cfg(not(target_os = "linux"))]
impl X11CursorInput {
    pub fn new() -> Result<Self, PlatformError> {
        Err(PlatformError::UnsupportedPlatform)
    }
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct X11OverlayPresenter;
#[cfg(not(target_os = "linux"))]
impl X11OverlayPresenter {
    pub fn new(_width: u32, _height: u32) -> Result<Self, PlatformError> {
        Err(PlatformError::UnsupportedPlatform)
    }
}

#[cfg(not(target_os = "linux"))]
#[derive(Debug)]
pub struct X11CursorHider;
#[cfg(not(target_os = "linux"))]
impl X11CursorHider {
    pub fn new() -> Result<Self, PlatformError> {
        Err(PlatformError::UnsupportedPlatform)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rgba_to_bgra_premultiplied() {
        let mut out = Vec::new();
        rgba_to_bgra_premultiplied(&[10, 20, 30, 40, 1, 2, 3, 255], &mut out);
        assert_eq!(out, vec![30, 20, 10, 40, 3, 2, 1, 255]);
    }

    #[test]
    fn parses_xft_dpi_and_computes_overlay_origin() {
        assert_eq!(parse_xft_dpi("Xft.antialias: 1\nXft.dpi: 144\n"), Some(144));
        assert_eq!(parse_xft_dpi("Xft.dpi:\t120.4"), Some(120));
        assert_eq!(parse_xft_dpi("Xft.dpi: 12"), None);
        assert_eq!(
            overlay_origin_for_cursor((100.0, 200.0), 128, 128),
            (36, 136)
        );
    }

    #[test]
    fn empty_cursor_name_falls_back_to_atom_lookup_and_unknown_yields() {
        use cursor_core::CursorKind;
        assert_eq!(
            resolve_cursor_kind(Some("left_ptr"), || Some("xterm".to_owned())),
            CursorKind::Normal
        );
        assert_eq!(
            resolve_cursor_kind(Some(""), || Some("xterm".to_owned())),
            CursorKind::Text
        );
        assert_eq!(
            resolve_cursor_kind(None, || Some("hand2".to_owned())),
            CursorKind::Pointer
        );
        assert_eq!(
            resolve_cursor_kind(Some(""), || Some(String::new())),
            CursorKind::UnknownCustom
        );
        assert_eq!(
            resolve_cursor_kind(None, || None),
            CursorKind::UnknownCustom
        );
    }
}
