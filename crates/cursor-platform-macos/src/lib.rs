//! Native macOS cursor runtime.
//!
//! A menu-managed overlay and a standalone timed session share the same presenter.

pub mod cursor_hide;
pub mod cursor_shape;
pub mod http;
pub mod overlay;
pub mod signals;
#[cfg(target_os = "macos")]
pub mod status;

use cursor_core::CursorSnapshot;
use cursor_platform::{CursorFrame, CursorInput, CursorPresenter, ServiceError};
use cursor_shape::MacCursorShapeWatcher;
use std::{marker::PhantomData, rc::Rc, time::Instant};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("macOS API error: {0}")]
    MacOs(String),
    #[error("operation is only supported on macOS")]
    UnsupportedPlatform,
}

#[derive(Debug)]
pub struct MacCursorInput {
    last: Option<((f64, f64), Instant)>,
    shape: MacCursorShapeWatcher,
    _main_thread: PhantomData<Rc<()>>,
}

impl MacCursorInput {
    pub fn new() -> Result<Self, PlatformError> {
        Self::with_mappings_path(None)
    }

    pub fn with_mappings_path(
        mappings_path: Option<std::path::PathBuf>,
    ) -> Result<Self, PlatformError> {
        overlay::initialize_app()?;
        #[cfg(target_os = "macos")]
        let shape = match mappings_path {
            Some(path) => MacCursorShapeWatcher::start().with_mappings_path(path),
            None => MacCursorShapeWatcher::start(),
        };
        #[cfg(not(target_os = "macos"))]
        let shape = {
            let _ = mappings_path;
            MacCursorShapeWatcher::start()
        };
        Ok(Self {
            last: None,
            shape,
            _main_thread: PhantomData,
        })
    }
}

pub fn capture_cursor_shape() -> Result<cursor_platform::CursorShapeSample, PlatformError> {
    #[cfg(target_os = "macos")]
    {
        cursor_shape::capture_cursor_shape().map_err(PlatformError::MacOs)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(PlatformError::UnsupportedPlatform)
    }
}

impl CursorInput for MacCursorInput {
    type Error = PlatformError;

    fn sample_cursor(&mut self, now_sec: f64) -> Result<CursorSnapshot, Self::Error> {
        let started = Instant::now();
        let (x, y) = overlay::current_mouse_location().ok_or_else(|| {
            PlatformError::MacOs("CoreGraphics could not sample the pointer position".into())
        })?;
        let now = Instant::now();
        let velocity = self.last.map_or((0.0, 0.0), |((px, py), at)| {
            let dt = now.duration_since(at).as_secs_f64().max(1.0 / 1000.0);
            ((x - px) / dt, (y - py) / dt)
        });
        self.last = Some(((x, y), now));
        self.shape.poll();
        let shaped = Instant::now();
        let buttons = overlay::mouse_buttons();
        let finished = Instant::now();
        if finished.duration_since(started) > std::time::Duration::from_millis(20) {
            eprintln!(
                "[macos-prototype] sample detail position_ms={:.3} shape_ms={:.3} buttons_ms={:.3}",
                now.duration_since(started).as_secs_f64() * 1000.0,
                shaped.duration_since(now).as_secs_f64() * 1000.0,
                finished.duration_since(shaped).as_secs_f64() * 1000.0,
            );
        }
        Ok(CursorSnapshot {
            position: glam::Vec2::new(x as f32, y as f32),
            velocity: glam::Vec2::new(velocity.0 as f32, velocity.1 as f32),
            kind: self.shape.current_role(),
            buttons,
            wheel_delta: 0,
            visible: true,
            timestamp_sec: now_sec,
        })
    }
}

#[derive(Debug)]
pub struct MacCursorPresenter {
    window: overlay::MacOverlayWindow,
}

impl MacCursorPresenter {
    pub fn new(width: u32, height: u32, stop_item: bool) -> Result<Self, PlatformError> {
        Ok(Self {
            window: overlay::MacOverlayWindow::new(width, height, stop_item)?,
        })
    }

    pub fn pump_events(&mut self) {
        self.window.pump_events();
    }

    pub fn backing_scale_at(&self, position: (f64, f64)) -> f64 {
        self.window.backing_scale_at(position)
    }
    pub fn take_scroll(&mut self) -> i32 {
        self.window.take_scroll()
    }
    pub fn scroll_available(&self) -> bool {
        self.window.scroll_available()
    }
    pub fn stop_requested(&self) -> bool {
        self.window.stop_requested()
    }

    /// Resizes the logical cursor layer bounds for dynamic tiered overlay rendering.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.window.set_logical_size(width, height);
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.window.set_visible(visible);
    }
}

impl CursorPresenter for MacCursorPresenter {
    type Error = PlatformError;

    fn present_cursor(&mut self, frame: CursorFrame<'_>) -> Result<(), Self::Error> {
        self.window.present(frame)
    }
}

impl From<ServiceError> for PlatformError {
    fn from(value: ServiceError) -> Self {
        Self::MacOs(value.to_string())
    }
}
