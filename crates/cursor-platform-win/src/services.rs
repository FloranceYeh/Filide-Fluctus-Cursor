//! Windows adapters for the shared contracts. Native error detail is preserved.
use cursor_platform::{
    AppPaths, CursorFrame, CursorInput, CursorPresenter, PlatformCapabilities, PlatformDiagnostics,
    PlatformServices, ServiceError,
};

#[derive(Debug)]
pub struct WindowsServices;
impl PlatformServices for WindowsServices {
    fn paths(&self) -> AppPaths {
        AppPaths::discover()
    }
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            cursor_overlay: true,
            cursor_fingerprints: true,
            static_cursor_install: true,
            startup_registration: true,
            file_associations: true,
            global_hotkeys: true,
            capture_exclusion: true,
            elevation: true,
            https: true,
            in_app_update: cfg!(target_arch = "x86_64"),
            file_dialogs: false,
        }
    }
    fn diagnostics(&self) -> PlatformDiagnostics {
        PlatformDiagnostics {
            os_version: crate::elevation::os_version_string(),
            elevated: Some(crate::elevation::is_current_process_elevated()),
            system_dpi: Some(crate::dpi::system_dpi()),
        }
    }
    fn system_cursor_base_size(&self) -> Option<u32> {
        Some(crate::system_cursor::system_cursor_base_size())
    }
    fn http_get_bytes(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, ServiceError> {
        crate::http::http_get_bytes(url, max_bytes).map_err(|e| ServiceError::Failed {
            operation: "HTTPS",
            message: e.to_string(),
        })
    }
}

impl CursorInput for crate::tracker::CursorTracker {
    type Error = crate::PlatformError;
    fn sample_cursor(&mut self, now_sec: f64) -> Result<cursor_core::CursorSnapshot, Self::Error> {
        self.sample(now_sec)
    }
}

impl CursorPresenter for crate::overlay_win::OverlayWindow {
    type Error = crate::PlatformError;
    fn present_cursor(&mut self, frame: CursorFrame<'_>) -> Result<(), Self::Error> {
        frame
            .validate()
            .map_err(|e| crate::PlatformError::Win32(e.to_string()))?;
        self.present_cursor_canvas(
            frame.width,
            frame.height,
            frame.pixels,
            (
                frame.position.0.round() as i32,
                frame.position.1.round() as i32,
            ),
            frame.late_latch,
        )
    }
}
