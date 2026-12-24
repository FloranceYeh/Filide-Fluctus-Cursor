//! Rendering backend abstraction and frame transform pipeline.

pub mod cache;
pub mod d2d_backend;
pub mod procedural;
pub mod sw_backend;
pub mod transform;

pub use cache::GeometryCache;
pub use d2d_backend::D2DRenderer;
pub use procedural::ProceduralCursorRenderer;
pub use sw_backend::SwSvgRenderer;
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
