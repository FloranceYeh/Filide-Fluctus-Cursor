//! Rendering backend abstraction and frame transform pipeline.

pub mod budget;
pub mod cache;
pub mod color_palette;
pub mod cursor_geometry;
mod pointer;
mod scene;
pub use scene::{SceneAnimator, SceneFrame};
pub mod fx_layer;
pub mod overlay_surface;
pub mod rig_renderer;
pub mod signal_text;
pub mod transform;

pub use budget::{
    compute_alpha_dirty_rect, BudgetReport, BudgetScenario, DirtyRect, FrameBudget,
    FrameBudgetTracker, FrameSample, PlatformCapabilitiesHint, PlatformDegradationPolicy,
};
pub use cache::GeometryCache;
pub use fx_layer::{
    coalesce_damage_rects, FxFramePlan, FxLayerPlanner, FxLayerPolicy, ScreenRect, MAX_DAMAGE_RECTS,
};
pub use overlay_surface::{
    compute_dpi_overlay_edge, edge_feather_alpha, estimate_frame_logical_radius,
    AdaptiveSurfaceSizer, OverlaySurfacePolicy, SURFACE_TIERS_LOGICAL,
};
pub use pointer::PointerAnimator;
pub use rig_renderer::{PackCoverageSnapshot, PackLayerCoverage, RigVectorRenderer};
pub use signal_text::SignalTextCache;
pub use transform::{AttachmentMotionFrame, FrameTransform};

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
