//! Rendering backend abstraction and frame transform pipeline.

pub mod cache;
pub mod color_palette;
pub mod cursor_geometry;
mod pointer;
mod scene;
pub use scene::{SceneAnimator, SceneFrame};
pub mod rig_renderer;
pub mod transform;

pub use cache::GeometryCache;
pub use pointer::PointerAnimator;
pub use rig_renderer::RigVectorRenderer;
pub use transform::FrameTransform;

use cursor_core::CursorKind;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("Renderer backend error: {0}")]
    Backend(String),
}

pub trait CursorRenderer {
    fn render_frame(
        &mut self,
        kind: CursorKind,
        transform: &FrameTransform,
    ) -> Result<(), RenderError>;
}
