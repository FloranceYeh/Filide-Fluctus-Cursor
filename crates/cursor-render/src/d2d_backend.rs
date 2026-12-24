use cursor_core::CursorKind;

use crate::{CursorRenderer, FrameTransform, GeometryCache, RenderError};

/// Placeholder Direct2D + DirectComposition renderer backend.
#[derive(Debug, Default)]
pub struct D2DRenderer {
    cache: GeometryCache,
}

impl D2DRenderer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cache(&self) -> &GeometryCache {
        &self.cache
    }
}

impl CursorRenderer for D2DRenderer {
    fn render_frame(
        &mut self,
        _kind: CursorKind,
        _transform: &FrameTransform,
    ) -> Result<(), RenderError> {
        // TODO(d2d): Draw cached SVG geometry with anchored inertia transform and commit DComp visual.
        Ok(())
    }
}
