use cursor_core::{ButtonMask, CursorKind, CursorSnapshot};
use glam::Vec2;

use crate::PlatformError;

/// Samples cursor position, OS cursor kind, and mouse buttons without installing global hooks.
#[derive(Debug, Default)]
pub struct CursorTracker {
    last: Option<CursorSnapshot>,
    #[cfg(windows)]
    known_cursors: Vec<(isize, CursorKind)>,
}

impl CursorTracker {
    pub fn new() -> Self {
        Self {
            last: None,
            #[cfg(windows)]
            known_cursors: load_standard_cursors(),
        }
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

        let snap = CursorSnapshot {
            position: pos,
            velocity,
            kind,
            buttons,
            timestamp_sec: now_sec,
        };
        self.last = Some(snap);
        Ok(snap)
    }

    #[cfg(windows)]
    fn classify_hcursor(&self, raw: isize) -> CursorKind {
        if raw == 0 {
            return CursorKind::Normal;
        }
        self.known_cursors
            .iter()
            .find(|&&(handle, _)| handle == raw)
            .map(|&(_, kind)| kind)
            .unwrap_or(CursorKind::UnknownCustom)
    }

    #[cfg(not(windows))]
    pub fn sample(&mut self, now_sec: f64) -> Result<CursorSnapshot, PlatformError> {
        let mut snap = self.last.unwrap_or(CursorSnapshot {
            position: Vec2::ZERO,
            velocity: Vec2::ZERO,
            kind: CursorKind::Normal,
            buttons: ButtonMask::default(),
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
        IDC_SIZEALL, IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, IDC_WAIT,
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
