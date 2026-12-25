use std::collections::HashMap;

use cursor_core::{ButtonMask, CursorKind, CursorSnapshot};
use glam::Vec2;

use crate::fingerprint::{capture_hcursor_with_hints, FingerprintRegistry};
use crate::PlatformError;

/// Upper bound on cached custom `HCURSOR -> CursorKind` classifications.
#[cfg(windows)]
const MAX_CUSTOM_CACHE_ENTRIES: usize = 256;

#[cfg(windows)]
static PENDING_WHEEL_DELTA: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

#[cfg(windows)]
unsafe extern "system" fn wheel_hook_proc(
    code: i32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use std::sync::atomic::Ordering;
    use windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, MSLLHOOKSTRUCT, WM_MOUSEWHEEL};

    if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
        // SAFETY: For `code >= 0` on `WH_MOUSE_LL`, `lparam` points to `MSLLHOOKSTRUCT`.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let delta = ((info.mouseData >> 16) as u16) as i16 as i32;
        PENDING_WHEEL_DELTA.fetch_add(delta, Ordering::Relaxed);
    }
    // SAFETY: Pass the hook event along immediately without blocking.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Samples cursor position, OS cursor kind, mouse buttons, and non-blocking wheel delta.
#[derive(Debug, Default)]
pub struct CursorTracker {
    last: Option<CursorSnapshot>,
    fingerprints: FingerprintRegistry,
    custom_cache: HashMap<isize, CursorKind>,
    #[cfg(windows)]
    known_cursors: Vec<(isize, CursorKind)>,
    #[cfg(windows)]
    wheel_hook: isize,
}

#[cfg(windows)]
impl Drop for CursorTracker {
    fn drop(&mut self) {
        if self.wheel_hook != 0 {
            use windows::Win32::UI::WindowsAndMessaging::{UnhookWindowsHookEx, HHOOK};
            // SAFETY: Hook handle was installed by `SetWindowsHookExW` in `new()`.
            let _ =
                unsafe { UnhookWindowsHookEx(HHOOK(self.wheel_hook as *mut core::ffi::c_void)) };
            self.wheel_hook = 0;
        }
    }
}

impl CursorTracker {
    pub fn new() -> Self {
        let mut tracker = Self::new_without_hook();
        #[cfg(windows)]
        {
            use windows::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_MOUSE_LL};
            // SAFETY: Global low-level mouse hook only reads WM_MOUSEWHEEL and forwards immediately.
            tracker.wheel_hook =
                unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(wheel_hook_proc), None, 0) }
                    .map(|h| h.0 as isize)
                    .unwrap_or(0);
        }
        tracker
    }

    /// Creates a tracker without installing the global `WH_MOUSE_LL` wheel hook.
    ///
    /// Use this in CLI / non-message-pump modes (such as `--dump-fingerprints`),
    /// where installing `WH_MOUSE_LL` without a Win32 message loop stalls all mouse input.
    pub fn new_without_hook() -> Self {
        Self {
            last: None,
            fingerprints: FingerprintRegistry::with_builtin_templates(),
            custom_cache: HashMap::new(),
            #[cfg(windows)]
            known_cursors: load_standard_cursors(),
            #[cfg(windows)]
            wheel_hook: 0,
        }
    }

    /// Returns a mutable reference to the silhouette fingerprint registry.
    ///
    /// Clears the per-handle cache so newly registered templates take effect immediately.
    pub fn fingerprint_registry_mut(&mut self) -> &mut FingerprintRegistry {
        self.custom_cache.clear();
        &mut self.fingerprints
    }

    /// Clears cached `HCURSOR -> CursorKind` classifications for non-standard handles.
    pub fn clear_custom_cache(&mut self) {
        self.custom_cache.clear();
    }

    /// Returns `true` if `raw` matches one of the loaded standard `IDC_*` system cursor handles.
    pub fn is_known_standard_handle(&self, raw: isize) -> bool {
        #[cfg(windows)]
        {
            self.known_cursors.iter().any(|&(handle, _)| handle == raw)
        }
        #[cfg(not(windows))]
        {
            let _ = raw;
            false
        }
    }

    /// Returns the raw current OS `HCURSOR` handle (`0` when unavailable).
    #[cfg(windows)]
    pub fn current_hcursor() -> isize {
        use std::mem::size_of;
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorInfo, CURSORINFO};

        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `cbSize` is properly initialized to the size of `CURSORINFO`.
        if unsafe { GetCursorInfo(&mut info) }.is_ok() {
            info.hCursor.0 as isize
        } else {
            0
        }
    }

    #[cfg(not(windows))]
    pub fn current_hcursor() -> isize {
        0
    }

    /// Samples the latest cursor state from Windows APIs and estimates velocity.
    #[cfg(windows)]
    pub fn sample(&mut self, now_sec: f64) -> Result<CursorSnapshot, PlatformError> {
        use std::mem::size_of;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorInfo, CURSORINFO};

        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `cbSize` is properly initialized to the size of `CURSORINFO`.
        unsafe { GetCursorInfo(&mut info) }
            .map_err(|err| PlatformError::Win32(format!("GetCursorInfo failed: {err}")))?;

        let pos = Vec2::new(info.ptScreenPos.x as f32, info.ptScreenPos.y as f32);
        let velocity = match self.last {
            Some(prev) => {
                let dt = (now_sec - prev.timestamp_sec) as f32;
                if dt > 1e-4 && dt < 0.25 {
                    let v = (pos - prev.position) / dt;
                    if v.length_squared() < 12_000.0 * 12_000.0 {
                        v
                    } else {
                        Vec2::ZERO
                    }
                } else {
                    Vec2::ZERO
                }
            }
            None => Vec2::ZERO,
        };

        let kind = self.classify_hcursor(info.hCursor.0 as isize);
        // SAFETY: `GetAsyncKeyState` takes a valid virtual key code and has no pointer side effects.
        let buttons = unsafe {
            ButtonMask {
                left: GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0,
                middle: GetAsyncKeyState(i32::from(VK_MBUTTON.0)) < 0,
                right: GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0,
            }
        };

        let wheel_delta = PENDING_WHEEL_DELTA.swap(0, std::sync::atomic::Ordering::Relaxed);
        let snap = CursorSnapshot {
            position: pos,
            velocity,
            kind,
            buttons,
            wheel_delta,
            timestamp_sec: now_sec,
        };
        self.last = Some(snap);
        Ok(snap)
    }

    #[cfg(windows)]
    fn classify_hcursor(&mut self, raw: isize) -> CursorKind {
        if raw == 0 {
            return CursorKind::Normal;
        }
        if let Some(&(_, kind)) = self.known_cursors.iter().find(|&&(handle, _)| handle == raw) {
            return kind;
        }
        if let Some(&cached) = self.custom_cache.get(&raw) {
            return cached;
        }
        if self.fingerprints.is_empty() {
            return CursorKind::UnknownCustom;
        }

        let detected = capture_hcursor_with_hints(raw)
            .and_then(|captured| {
                self.fingerprints
                    .match_fingerprint(&captured.fingerprint)
                    .map(|(kind, _score)| {
                        if matches!(kind, CursorKind::ZoomIn | CursorKind::ZoomOut) {
                            captured.zoom_hint.unwrap_or(kind)
                        } else {
                            kind
                        }
                    })
            })
            .unwrap_or(CursorKind::UnknownCustom);

        if self.custom_cache.len() >= MAX_CUSTOM_CACHE_ENTRIES {
            self.custom_cache.clear();
        }
        self.custom_cache.insert(raw, detected);
        detected
    }

    #[cfg(not(windows))]
    pub fn sample(&mut self, now_sec: f64) -> Result<CursorSnapshot, PlatformError> {
        let _ = capture_hcursor_with_hints;
        let mut snap = self.last.unwrap_or(CursorSnapshot {
            position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            kind: CursorKind::Normal,
            buttons: ButtonMask::default(),
            wheel_delta: 0,
            timestamp_sec: now_sec,
        });
        snap.timestamp_sec = now_sec;
        self.last = Some(snap);
        Ok(snap)
    }
}

#[cfg(windows)]
fn load_standard_cursors() -> Vec<(isize, CursorKind)> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadCursorW, IDC_APPSTARTING, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_HELP, IDC_IBEAM, IDC_NO,
        IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_UPARROW, IDC_WAIT,
    };

    let mapping: &[(PCWSTR, CursorKind)] = &[
        (IDC_ARROW, CursorKind::Normal),
        (IDC_HAND, CursorKind::Pointer),
        (IDC_IBEAM, CursorKind::Text),
        (IDC_APPSTARTING, CursorKind::Progress),
        (IDC_WAIT, CursorKind::Wait),
        (IDC_HELP, CursorKind::Help),
        (IDC_NO, CursorKind::NotAllowed),
        (IDC_CROSS, CursorKind::Crosshair),
        (IDC_SIZEALL, CursorKind::Move),
        (IDC_SIZEWE, CursorKind::EwResize),
        (IDC_SIZENS, CursorKind::NsResize),
        (IDC_SIZENWSE, CursorKind::NwseResize),
        (IDC_SIZENESW, CursorKind::NeswResize),
        (IDC_UPARROW, CursorKind::Alternate),
        // Windows 10+ OCR_PIN / OCR_PERSON numeric IDs (avoid version-gated constant names).
        (PCWSTR(32671 as *const u16), CursorKind::Location),
        (PCWSTR(32672 as *const u16), CursorKind::Person),
    ];

    let mut out = Vec::with_capacity(mapping.len());
    for &(id, kind) in mapping {
        // SAFETY: Loading shared system cursor handles (must not be destroyed).
        if let Ok(handle) = unsafe { LoadCursorW(None, id) } {
            out.push((handle.0 as isize, kind));
        }
    }
    out
}
