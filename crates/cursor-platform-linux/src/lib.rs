//! Linux platform backend for Filide Fluctus Cursor.
//!
//! Provides session detection (X11 / Wayland / Unknown), XCursor name mapping,
//! HTTPS transport via system `curl`, desktop services (`kdialog`/`zenity` file
//! dialogs and `xdg-open`), an honest Wayland capability probe, and a dynamic
//! X11 overlay runtime loaded via `dlopen` (zero extra compile-time `-l` flags).

pub mod arch_update;
pub mod cursor_map;
pub mod http;
pub mod services;
pub mod session;
pub mod signals;
pub mod single_instance;
pub mod wayland;
pub mod x11;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("Linux backend error: {0}")]
    Linux(String),
    #[error("{0} is unavailable on this Linux session")]
    Unsupported(&'static str),
    #[error("operation is only supported on Linux")]
    UnsupportedPlatform,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
