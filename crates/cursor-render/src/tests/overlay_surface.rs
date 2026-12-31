use super::{
    compute_dpi_overlay_edge, edge_feather_alpha, estimate_frame_logical_radius,
    AdaptiveSurfaceSizer, OverlaySurfacePolicy, SURFACE_TIERS_LOGICAL,
};
use crate::transform::{ActiveEmitter, ClickEffect, FrameTransform};
use cursor_core::{EmitterSpec, TrailPoint};
use glam::Vec2;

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

#[test]
fn adaptive_sizer_escalates_immediately_and_shrinks_after_cooldown() {
    let mut sizer = AdaptiveSurfaceSizer::new(SURFACE_TIERS_LOGICAL, 2.5);
    assert_eq!(sizer.current_logical_edge(), 256);

    // Big burst jumps immediately to 768.
    assert_eq!(sizer.update(1.0, 300.0), 768);
    // Quiet right after stays at 768 during cooldown.
    assert_eq!(sizer.update(2.0, 40.0), 768);
    assert_eq!(sizer.update(3.4, 40.0), 768);
    // Once cooldown expires, shrinks cleanly back down to 256.
    assert_eq!(sizer.update(3.6, 40.0), 256);
    // Huge radius clamps to highest tier.
    assert_eq!(sizer.update(4.0, 999.0), 1024);
}

#[test]
fn frame_radius_accounts_for_trail_clicks_and_emitters() {
    let trail = [TrailPoint {
        offset: Vec2::new(-180.0, 0.0),
        opacity: 0.8,
        radius: 6.0,
    }];
    let clicks = [ClickEffect {
        offset: Vec2::new(0.0, 120.0),
        progress: 0.5,
        ripple: 1.0,
        particles: 0.5,
    }];
    let emitters = [ActiveEmitter {
        offset: Vec2::new(20.0, 0.0),
        progress: 0.5,
        opacity: 1.0,
        sign: 1.0,
        loop_time: None,
        spec: EmitterSpec {
            count: 8,
            layer: Default::default(),
            space: Default::default(),
            anchor: Default::default(),
            offset: [0.0, 0.0],
            transform: Default::default(),
            shape: Default::default(),
            angle_deg: 0.0,
            spread_deg: 360.0,
            speed_min: 100.0,
            speed_max: 240.0,
            size_start: 4.0,
            size_end: 0.0,
            gravity_y: 80.0,
            seed: 1,
            life_stagger: 0.0,
            color: None,
            blend_mode: Default::default(),
            window: None,
            window_outside: Default::default(),
            tracks: Default::default(),
        },
    }];

    let r = estimate_frame_logical_radius(
        &FrameTransform {
            trail: &trail,
            clicks: &clicks,
            emitters: &emitters,
            ..Default::default()
        },
        48.0,
    );
    assert!(r >= 204.0, "expected trail/emitter radius >= 204, got {r}");
}

#[test]
fn edge_feather_fades_smoothly_near_boundary() {
    assert_eq!(edge_feather_alpha(0.0, 100.0, 0.12), 1.0);
    assert_eq!(edge_feather_alpha(88.0, 100.0, 0.12), 1.0);
    let mid = edge_feather_alpha(94.0, 100.0, 0.12);
    assert!(mid > 0.4 && mid < 0.6, "expected midpoint ~0.5, got {mid}");
    assert_eq!(edge_feather_alpha(100.0, 100.0, 0.12), 0.0);
    assert_eq!(edge_feather_alpha(140.0, 100.0, 0.12), 0.0);
}
