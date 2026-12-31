use super::{compute_dpi_overlay_edge, OverlaySurfacePolicy};

#[test]
fn dpi_overlay_edge_scales_and_clamps_evenly() {
    let policy = OverlaySurfacePolicy::default();
    assert_eq!(policy.physical_edge_for_dpi(1.0), 384);
    assert_eq!(policy.physical_edge_for_dpi(1.25), 480);
    assert_eq!(policy.physical_edge_for_dpi(1.5), 576);
    assert_eq!(policy.physical_edge_for_dpi(2.0), 768);
    assert_eq!(policy.physical_edge_for_dpi(3.0), 1024);
    assert_eq!(policy.physical_edge_for_dpi(f32::NAN), 384);
    assert_eq!(policy.physical_edge_for_dpi(0.5), 384);
}

#[test]
fn custom_bounds_align_even_and_respect_floor() {
    assert_eq!(compute_dpi_overlay_edge(129, 1.0, 64, 512), 128);
    assert_eq!(compute_dpi_overlay_edge(50, 1.0, 127, 512), 128);
    assert_eq!(compute_dpi_overlay_edge(256, 2.0, 128, 384), 384);
}
