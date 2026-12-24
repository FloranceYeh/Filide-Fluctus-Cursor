#![forbid(unsafe_code)]

//! Custom SVG cursor pack loader compatible with FIlide Cursor style directories.

pub mod manifest;
pub mod rig;
pub mod svg_loader;

pub use manifest::{CursorEntry, PackManifest};
pub use rig::MotionRig;
pub use svg_loader::{load_svg_file, LoadedSvg};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PackError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Manifest parse error: {0}")]
    ManifestJson(#[from] serde_json::Error),
    #[error("SVG parse error: {0}")]
    SvgParse(String),
}
