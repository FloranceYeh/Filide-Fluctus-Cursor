//! OS-neutral contracts. Native implementations depend on this crate.
//! Native handles and event-loop requirements stay in their backend crates.
#![forbid(unsafe_code)]

mod backend;
pub mod config_store;
mod paths;
pub mod signals;
pub use backend::{BackendDescriptor, BackendId, BackendStage};
pub use config_store::{
    config_file_signature, load_config, load_config_with_signature,
    load_config_with_signature_timeout, merge_external_config, save_config_atomic,
    update_config_atomic, update_config_atomic_with_signature, ConfigFileSignature,
    ConfigStoreError,
};
pub use paths::{AppPaths, HostOs};
pub use signals::{
    cpu_usage_from_totals, parse_proc_meminfo_ratio, parse_proc_stat_cpu_totals,
    utc_time_signal_from_system_time, LazySignalPoller, SignalPollIntervals, SystemSignalSource,
};

use cursor_core::{CursorKind, CursorSnapshot};
use serde::{Deserialize, Serialize};
use std::fmt::Debug;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error("{0} is unavailable on this platform")]
    Unsupported(&'static str),
    #[error("{operation} failed: {message}")]
    Failed {
        operation: &'static str,
        message: String,
    },
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Availability of implemented operations, independent of permission grants.
/// A false capability must never be represented by a successful no-op.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCapabilities {
    pub cursor_overlay: bool,
    pub cursor_fingerprints: bool,
    pub static_cursor_install: bool,
    pub startup_registration: bool,
    pub file_associations: bool,
    pub global_hotkeys: bool,
    pub capture_exclusion: bool,
    pub elevation: bool,
    pub file_dialogs: bool,
    pub https: bool,
    pub in_app_update: bool,
}

/// Only non-identifying system facts belong here. No paths or account names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformDiagnostics {
    pub os_version: String,
    pub elevated: Option<bool>,
    pub system_dpi: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileDialogKind {
    CursorPack,
    MotionPack,
    AttachmentPack,
    FingerprintImport,
    FingerprintExport,
    CursorMappingsImport,
    CursorMappingsExport,
}

/// Bounded image sample of the current system cursor, used by platform mapping UIs.
/// Pixel dimensions are raster pixels; hotspot coordinates use the same pixel space.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CursorShapeSample {
    pub width: u16,
    pub height: u16,
    pub hot_x: u16,
    pub hot_y: u16,
    pub rgba: Vec<u8>,
}

impl CursorShapeSample {
    pub const MAX_EDGE: u16 = 256;

    pub fn validate(&self) -> Result<(), ServiceError> {
        let expected = usize::from(self.width)
            .checked_mul(usize::from(self.height))
            .and_then(|pixels| pixels.checked_mul(4));
        if self.width == 0
            || self.height == 0
            || self.width > Self::MAX_EDGE
            || self.height > Self::MAX_EDGE
            || self.hot_x >= self.width
            || self.hot_y >= self.height
            || expected != Some(self.rgba.len())
        {
            return Err(ServiceError::Failed {
                operation: "capture cursor shape",
                message: cursor_core::i18n::t_cur(
                    "errors.validation.platform.invalid_cursor_sample",
                )
                .into(),
            });
        }
        Ok(())
    }
}

/// Desktop services may be called from workers except for `pick_file`, which
/// must be called on the GUI thread. Cancellation is `Ok(None)`. Failures and
/// unavailable operations are errors. HTTPS must enforce the response limit,
/// finite timeouts and HTTPS-only redirects before returning bytes.
pub trait PlatformServices: Debug + Send + Sync {
    fn backend(&self) -> BackendDescriptor {
        BackendDescriptor::shared_only(BackendId::Unsupported)
    }
    fn capabilities(&self) -> PlatformCapabilities;
    fn paths(&self) -> AppPaths;
    fn diagnostics(&self) -> PlatformDiagnostics;
    fn http_get_bytes(&self, _url: &str, _max_bytes: usize) -> Result<Vec<u8>, ServiceError> {
        Err(ServiceError::Unsupported("HTTPS"))
    }
    fn pick_file(&self, _kind: FileDialogKind) -> Result<Option<PathBuf>, ServiceError> {
        Err(ServiceError::Unsupported("file dialogs"))
    }
    fn open_folder(&self, _path: &Path) -> Result<(), ServiceError> {
        Err(ServiceError::Unsupported("open folder"))
    }
    fn capture_cursor_shape(&self) -> Result<CursorShapeSample, ServiceError> {
        Err(ServiceError::Unsupported("cursor shape capture"))
    }
    fn classify_cursor_shape(
        &self,
        _sample: &CursorShapeSample,
    ) -> Result<Option<CursorKind>, ServiceError> {
        Err(ServiceError::Unsupported("cursor shape classification"))
    }
    fn cursor_shape_seed(&self) -> Result<Option<i32>, ServiceError> {
        Err(ServiceError::Unsupported("cursor shape change tracking"))
    }
    /// OS-configured base cursor size in logical pixels (Windows `CursorBaseSize`, default `32`).
    fn system_cursor_base_size(&self) -> Option<u32> {
        None
    }
}

/// Input uses the native backend's desktop coordinate space and seconds.
/// Input and presentation must use the same coordinate space. Windows uses
/// physical screen pixels and macOS uses logical points. Before animation, use
/// `cursor_core::MotionCoordinates` with native units per logical unit. Keep the
/// original sample for native placement and use output scale for rasterization. Platform
/// cursor identity is resolved by the native backend before producing a sample.
/// This trait deliberately has no Send bound because native APIs may be affine.
pub trait CursorInput {
    type Error: std::error::Error + Send + Sync + 'static;
    fn sample_cursor(&mut self, now_sec: f64) -> Result<CursorSnapshot, Self::Error>;
}

/// A tightly packed premultiplied RGBA8 frame. Image dimensions are pixels.
/// Position is the sampled desktop position in the input backend's coordinate
/// space (physical pixels on Windows). The backend owns display scale conversion,
/// hotspot placement and late latch.
#[derive(Debug, Clone, Copy)]
pub struct CursorFrame<'a> {
    pub width: u32,
    pub height: u32,
    pub pixels: &'a [u8],
    /// Floating-point native coordinates retain sub-point macOS positions.
    pub position: (f64, f64),
    pub late_latch: bool,
}

impl CursorFrame<'_> {
    pub fn validate(&self) -> Result<(), ServiceError> {
        let len = (self.width as usize)
            .checked_mul(self.height as usize)
            .and_then(|n| n.checked_mul(4));
        if self.width == 0
            || self.height == 0
            || len != Some(self.pixels.len())
            || !self.position.0.is_finite()
            || !self.position.1.is_finite()
        {
            return Err(ServiceError::Failed {
                operation: "present frame",
                message: cursor_core::i18n::t_cur("errors.validation.platform.invalid_rgba_sample")
                    .into(),
            });
        }
        Ok(())
    }
}

/// The presenter is created and destroyed on its native event-loop thread.
/// Visibility, cursor ownership and crash recovery remain backend policy.
pub trait CursorPresenter {
    type Error: std::error::Error + Send + Sync + 'static;
    fn present_cursor(&mut self, frame: CursorFrame<'_>) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_preserves_fractional_negative_positions_and_rejects_nonfinite() {
        let mut frame = CursorFrame {
            width: 1,
            height: 1,
            pixels: &[0; 4],
            position: (-100.25, -0.5),
            late_latch: false,
        };
        assert!(frame.validate().is_ok());
        for position in [(f64::NAN, 0.0), (0.0, f64::INFINITY)] {
            frame.position = position;
            assert!(frame.validate().is_err());
        }
    }

    #[test]
    fn frame_rejects_invalid_dimensions_and_overflow() {
        for (width, height, pixels) in [
            (0, 1, &[][..]),
            (1, 1, &[][..]),
            (u32::MAX, u32::MAX, &[][..]),
        ] {
            assert!(CursorFrame {
                width,
                height,
                pixels,
                position: (0.0, 0.0),
                late_latch: false
            }
            .validate()
            .is_err());
        }
        assert!(CursorFrame {
            width: 1,
            height: 1,
            pixels: &[0; 4],
            position: (-1.25, 2.5),
            late_latch: true
        }
        .validate()
        .is_ok());
    }
}
