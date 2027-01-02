use std::collections::HashMap;

use cursor_core::{ButtonMask, CursorKind, CursorSnapshot};
use glam::Vec2;

use crate::fingerprint::{capture_hcursor_fingerprint, FingerprintRegistry};
use crate::remote::PointerActivityDelta;
use crate::PlatformError;

/// Upper bound on cached custom `HCURSOR -> CursorKind` classifications.
#[cfg(windows)]
const MAX_CUSTOM_CACHE_ENTRIES: usize = 256;

/// Samples cursor position, OS cursor kind, mouse buttons, and non-blocking wheel delta.
#[derive(Debug, Default)]
pub struct CursorTracker {
    last: Option<CursorSnapshot>,
    fingerprints: FingerprintRegistry,
    last_source_is_custom: bool,
    last_raw_hcursor: isize,
    custom_cache: HashMap<isize, CursorKind>,
    #[cfg(windows)]
    known_cursors: Vec<(isize, CursorKind)>,
    #[cfg(windows)]
    wheel_hook: Option<crate::wheel_hook::WheelHook>,
}

impl CursorTracker {
    pub fn new() -> Self {
        let tracker = Self::new_without_hook();
        #[cfg(windows)]
        let tracker = {
            let mut tracker = tracker;
            tracker.wheel_hook = crate::wheel_hook::WheelHook::start();
            if tracker.wheel_hook.is_none() {
                tracing::warn!("wheel hook unavailable; pointer tracking remains active");
            }
            tracker
        };
        tracker
    }

    /// Creates a tracker without installing a wheel hook (e.g. CLI fingerprint collection).
    pub fn new_without_hook() -> Self {
        Self {
            last: None,
            fingerprints: crate::fingerprint_store::FingerprintConfigFile::default()
                .build_registry(),
            last_source_is_custom: false,
            last_raw_hcursor: 0,
            custom_cache: HashMap::new(),
            #[cfg(windows)]
            known_cursors: load_standard_cursors(),
            #[cfg(windows)]
            wheel_hook: None,
        }
    }

    /// Returns a mutable reference to the silhouette fingerprint registry.
    ///
    /// Clears the per-handle cache so newly registered templates take effect immediately.
    pub fn fingerprint_registry_mut(&mut self) -> &mut FingerprintRegistry {
        self.custom_cache.clear();
        &mut self.fingerprints
    }

    /// Replaces the silhouette fingerprint registry and invalidates the handle cache.
    pub fn set_fingerprint_registry(&mut self, registry: FingerprintRegistry) {
        self.fingerprints = registry;
        self.custom_cache.clear();
    }

    /// Returns `true` when the last sampled `HCURSOR` came from a non-standard/app handle
    /// (classified via fingerprint matching rather than the 17 OS `OCR_*` cursor slots).
    pub fn last_source_is_custom(&self) -> bool {
        self.last_source_is_custom
    }

    /// Returns the raw OS `HCURSOR` handle seen on the most recent sample (`0` if unavailable).
    pub fn last_raw_hcursor(&self) -> isize {
        self.last_raw_hcursor
    }

    /// Reloads shared standard OS cursor handles and clears cached custom classifications.
    pub fn refresh_standard_cursors(&mut self) {
        #[cfg(windows)]
        {
            self.known_cursors = load_standard_cursors();
        }
        self.custom_cache.clear();
    }

    /// Clears cached `HCURSOR -> CursorKind` classifications for non-standard handles.
    pub fn clear_custom_cache(&mut self) {
        self.custom_cache.clear();
    }

    /// Discard input accumulated while another desktop owned the pointer.
    pub fn reset_input_history(&mut self) {
        self.last = None;
        self.last_source_is_custom = false;
        self.last_raw_hcursor = 0;
        #[cfg(windows)]
        if let Some(hook) = &self.wheel_hook {
            hook.set_watch_physical(false);
            let _ = hook.take_delta();
            let _ = hook.take_pointer_activity();
        }
    }

    /// Enables or disables remote injected pointer tracking in the low-level hook.
    pub fn set_track_remote_pointer(&self, enabled: bool) {
        #[cfg(windows)]
        if let Some(hook) = &self.wheel_hook {
            hook.set_track_remote(enabled);
        }
        #[cfg(not(windows))]
        let _ = enabled;
    }

    /// Enables or disables counting local physical mouse events in the low-level hook.
    pub fn set_watch_physical_pointer(&self, watch: bool) {
        #[cfg(windows)]
        if let Some(hook) = &self.wheel_hook {
            hook.set_watch_physical(watch);
        }
        #[cfg(not(windows))]
        let _ = watch;
    }

    /// Drains injected vs. physical pointer activity observed by the low-level mouse hook.
    pub fn take_pointer_activity(&self) -> PointerActivityDelta {
        #[cfg(windows)]
        {
            self.wheel_hook
                .as_ref()
                .map_or_else(PointerActivityDelta::default, |hook| {
                    hook.take_pointer_activity()
                })
        }
        #[cfg(not(windows))]
        {
            PointerActivityDelta::default()
        }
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
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorInfo, CURSORINFO, CURSOR_SHOWING};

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

        let raw_hcursor = info.hCursor.0 as isize;
        self.last_raw_hcursor = raw_hcursor;
        let kind = self.classify_hcursor(raw_hcursor);
        let visible = (info.flags.0 & CURSOR_SHOWING.0) != 0;
        // SAFETY: `GetAsyncKeyState` takes a valid virtual key code and has no pointer side effects.
        let buttons = unsafe {
            ButtonMask {
                left: GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0,
                middle: GetAsyncKeyState(i32::from(VK_MBUTTON.0)) < 0,
                right: GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0,
            }
        };

        let wheel_delta = self.wheel_hook.as_ref().map_or(0, |hook| hook.take_delta());
        let snap = CursorSnapshot {
            position: pos,
            velocity,
            kind,
            buttons,
            wheel_delta,
            visible,
            timestamp_sec: now_sec,
        };
        self.last = Some(snap);
        Ok(snap)
    }

    #[cfg(windows)]
    fn classify_hcursor(&mut self, raw: isize) -> CursorKind {
        if raw == 0 {
            self.last_source_is_custom = false;
            return self.last.map_or(CursorKind::Normal, |prev| prev.kind);
        }
        if let Some(&(_, kind)) = self
            .known_cursors
            .iter()
            .find(|&&(handle, _)| handle == raw)
        {
            self.last_source_is_custom = false;
            return kind;
        }
        self.last_source_is_custom = true;
        if let Some(&cached) = self.custom_cache.get(&raw) {
            return cached;
        }
        if self.fingerprints.is_empty() {
            return CursorKind::UnknownCustom;
        }

        let detected = capture_hcursor_fingerprint(raw)
            .and_then(|fp| {
                self.fingerprints
                    .match_fingerprint(&fp)
                    .map(|(kind, _score)| kind)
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
        let _ = capture_hcursor_fingerprint;
        let mut snap = self.last.unwrap_or(CursorSnapshot {
            position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            kind: CursorKind::Normal,
            buttons: ButtonMask::default(),
            wheel_delta: 0,
            visible: true,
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
    use windows::Win32::UI::WindowsAndMessaging::LoadCursorW;

    let slots = crate::cursor_mappings::STANDARD_CURSOR_SLOTS;
    let mut out = Vec::with_capacity(slots.len());
    for slot in slots {
        let id = PCWSTR(slot.ocr_id as usize as *const u16);
        // SAFETY: Loading shared system cursor handles (must not be destroyed).
        if let Ok(handle) = unsafe { LoadCursorW(None, id) } {
            out.push((handle.0 as isize, slot.kind));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_resume_discards_previous_input_sample() {
        let mut tracker = CursorTracker::new_without_hook();
        tracker.last = Some(CursorSnapshot {
            kind: CursorKind::Text,
            wheel_delta: 120,
            ..Default::default()
        });
        tracker.last_source_is_custom = true;
        tracker.reset_input_history();
        assert!(tracker.last.is_none());
        assert!(!tracker.last_source_is_custom());
    }
}
