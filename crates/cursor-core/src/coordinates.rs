//! Logical animation units are macOS points or Windows DIPs at 96 DPI.
//! Native desktop origins stay with the backend. Raster density is independent
//! of cursor-pack geometry, user size, and internal supersampling.
//!
//! macOS pointer acceleration and tracking speed are already reflected in the
//! CoreGraphics desktop-point positions. Do not apply Retina backing scale or a
//! Windows-style DPI conversion to those input deltas; backing scale only picks
//! the output raster density.
use crate::CursorSnapshot;
use glam::Vec2;

/// Positive, finite number of destination units per logical animation unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoordinateScale(f32);

impl CoordinateScale {
    pub const ONE: Self = Self(1.0);

    pub fn new(units_per_logical: f32) -> Option<Self> {
        (units_per_logical.is_finite() && units_per_logical > 0.0)
            .then_some(Self(units_per_logical))
    }

    pub fn factor(self) -> f32 {
        self.0
    }
}

/// Continuous motion coordinates, separate from native desktop placement.
/// Integrating relative deltas prevents a change of display scale from moving
/// the animation's origin. Never use this position to place a native window.
#[derive(Debug, Default)]
pub struct MotionCoordinates {
    last_native: Option<Vec2>,
    logical_position: Vec2,
}

impl MotionCoordinates {
    /// Forget a discontinuous native input history while retaining the logical
    /// anchor used by animation history (for example after unlocking a desktop).
    pub fn reset_input_history(&mut self) {
        self.last_native = None;
    }

    /// `native_scale` is 1 for macOS point input, or monitor DPI / 96 for
    /// DPI-aware Windows physical-pixel input. Backing scale is not used here.
    pub fn normalize(
        &mut self,
        native: &CursorSnapshot,
        native_scale: CoordinateScale,
    ) -> CursorSnapshot {
        if let Some(previous) = self.last_native {
            self.logical_position += (native.position - previous) / native_scale.factor();
        }
        self.last_native = Some(native.position);
        CursorSnapshot {
            position: self.logical_position,
            velocity: native.velocity / native_scale.factor(),
            ..*native
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn scale_rejects_invalid_values() {
        for value in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(CoordinateScale::new(value).is_none());
        }
        for value in [1.0, 1.25, 1.5, 2.0] {
            assert_eq!(CoordinateScale::new(value).map(|s| s.factor()), Some(value));
        }
    }

    #[test]
    fn motion_matches_points_and_physical_pixels() {
        let mut reference = MotionCoordinates::default();
        let mut expected = Vec::new();
        for tick in 0..3 {
            let input = CursorSnapshot {
                position: Vec2::new(-700.25, 50.5) + Vec2::new(12.0, -6.0) * tick as f32,
                velocity: Vec2::new(120.0, -60.0),
                timestamp_sec: tick as f64 * 0.1,
                wheel_delta: 120,
                ..Default::default()
            };
            expected.push(reference.normalize(&input, CoordinateScale::ONE));
        }
        for factor in [1.0, 1.25, 1.5, 2.0] {
            let scale = CoordinateScale::new(factor).unwrap();
            let mut coordinates = MotionCoordinates::default();
            for (tick, expected) in expected.iter().enumerate() {
                let native = CursorSnapshot {
                    position: Vec2::new(-1000.0, -200.0)
                        + Vec2::new(12.0, -6.0) * tick as f32 * factor,
                    velocity: Vec2::new(120.0, -60.0) * factor,
                    ..*expected
                };
                assert_eq!(coordinates.normalize(&native, scale), *expected);
            }
        }
    }

    #[test]
    fn stationary_monitor_change_and_reset_preserve_motion_anchor() {
        let mut coordinates = MotionCoordinates::default();
        let mut native = CursorSnapshot {
            position: Vec2::new(-1800.5, 300.25),
            ..Default::default()
        };
        coordinates.normalize(&native, CoordinateScale::ONE);
        native.position.x += 8.0;
        let before = coordinates.normalize(&native, CoordinateScale::ONE);
        let retina = CoordinateScale::new(2.0).unwrap();
        assert_eq!(coordinates.normalize(&native, retina), before);
        native.position.x += 8.0;
        assert_eq!(coordinates.normalize(&native, retina).position.x, 12.0);
        coordinates.reset_input_history();
        native.position = Vec2::new(4000.0, -800.0);
        assert_eq!(coordinates.normalize(&native, retina).position.x, 12.0);
    }
}
