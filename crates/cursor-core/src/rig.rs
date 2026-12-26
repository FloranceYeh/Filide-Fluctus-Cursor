use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::CursorKind;

/// Geometric reference frame for a cursor shape.
/// All rotations, scales, squeezes, and inertia drags are defined relative to this rig.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorRig {
    /// Fixed mechanical anchor (screen click point).
    pub hotspot: Vec2,
    /// Visual centroid of the cursor silhouette.
    pub center: Vec2,
    /// Normalized primary spine direction pointing from hotspot toward tail.
    pub axis: Vec2,
}

impl CursorRig {
    pub fn new(hotspot: Vec2, center: Vec2) -> Self {
        let delta = center - hotspot;
        let axis = if delta.length_squared() > 1e-4 {
            delta.normalize()
        } else {
            Vec2::Y
        };
        Self {
            hotspot,
            center,
            axis,
        }
    }

    /// Creates a rig with an explicit spine axis (normalized when non-zero).
    pub fn with_axis(hotspot: Vec2, center: Vec2, axis: Vec2) -> Self {
        let norm_axis = if axis.length_squared() > 1e-6 {
            axis.normalize()
        } else {
            return Self::new(hotspot, center);
        };
        Self {
            hotspot,
            center,
            axis: norm_axis,
        }
    }

    /// Returns the default rig matching FIlide Cursor's `32x32` viewBox coordinates.
    pub fn for_kind(kind: CursorKind) -> Self {
        match kind {
            CursorKind::Normal
            | CursorKind::Progress
            | CursorKind::Help
            | CursorKind::NotAllowed => Self::new(Vec2::new(9.57, 7.8), Vec2::new(15.5, 17.5)),
            CursorKind::Pointer => Self::new(Vec2::new(14.0, 6.0), Vec2::new(15.2, 17.5)),
            CursorKind::Alternate => Self::new(Vec2::new(16.0, 10.0), Vec2::new(16.0, 17.6)),
            CursorKind::Pen => Self::new(Vec2::new(7.0, 7.0), Vec2::new(16.0, 16.0)),
            CursorKind::Location | CursorKind::Person => {
                Self::new(Vec2::new(14.0, 4.0), Vec2::new(15.2, 17.5))
            }
            CursorKind::Copy | CursorKind::Alias | CursorKind::ContextMenu => {
                Self::new(Vec2::new(7.0, 8.0), Vec2::new(15.5, 17.5))
            }
            CursorKind::RightPtr => Self::new(Vec2::new(22.0, 7.0), Vec2::new(16.5, 17.5)),
            CursorKind::ZoomIn | CursorKind::ZoomOut => {
                Self::new(Vec2::new(14.0, 14.0), Vec2::new(14.2, 14.2))
            }
            CursorKind::EwResize | CursorKind::ColResize | CursorKind::VerticalText => {
                Self::with_axis(Vec2::new(16.0, 16.0), Vec2::new(16.0, 16.0), Vec2::X)
            }
            CursorKind::NwseResize => {
                Self::with_axis(
                    Vec2::new(16.0, 16.0),
                    Vec2::new(16.0, 16.0),
                    Vec2::new(1.0, 1.0),
                )
            }
            CursorKind::NeswResize => {
                Self::with_axis(
                    Vec2::new(16.0, 16.0),
                    Vec2::new(16.0, 16.0),
                    Vec2::new(-1.0, 1.0),
                )
            }
            _ => Self::new(Vec2::new(16.0, 16.0), Vec2::new(16.0, 16.0)),
        }
    }

    /// Resolves the pivot point in cursor canvas coordinates.
    #[inline]
    pub fn pivot_point(self, pivot: Pivot) -> Vec2 {
        match pivot {
            Pivot::Hotspot => self.hotspot,
            Pivot::Center => self.center,
        }
    }
}

/// Unified spatial & orientation properties of the active cursor.
/// Rotation is modeled as a first-class cursor property rather than an isolated animation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CursorPose {
    /// Active action point (click hotspot) in 32x32 cursor space.
    pub hotspot: Vec2,
    /// Visual centroid in 32x32 cursor space.
    pub center: Vec2,
    /// Rest-state spine axis (normalized, pointing from hotspot toward tail).
    pub rest_axis: Vec2,
    /// Single authoritative rotation angle in radians around `hotspot`.
    pub angle_rad: f32,
}

impl CursorPose {
    pub fn from_rig(rig: CursorRig, angle_rad: f32) -> Self {
        let axis = if rig.axis.length_squared() > 1e-6 {
            rig.axis.normalize()
        } else {
            Vec2::Y
        };
        Self {
            hotspot: rig.hotspot,
            center: rig.center,
            rest_axis: axis,
            angle_rad,
        }
    }

    /// World-space spine axis rotated by `angle_rad`.
    #[inline]
    pub fn axis(&self) -> Vec2 {
        let (s, c) = self.angle_rad.sin_cos();
        Vec2::new(
            self.rest_axis.x * c - self.rest_axis.y * s,
            self.rest_axis.x * s + self.rest_axis.y * c,
        )
        .normalize_or_zero()
    }

    /// World-space angle (radians) of the rotated spine axis.
    #[inline]
    pub fn axis_angle_rad(&self) -> f32 {
        let a = self.axis();
        a.y.atan2(a.x)
    }

    /// Rotates a point around the cursor's action point (`hotspot`) by `angle_rad`.
    #[inline]
    pub fn rotate_point(&self, pt: Vec2) -> Vec2 {
        if self.angle_rad.abs() <= 1e-6 {
            return pt;
        }
        let (s, c) = self.angle_rad.sin_cos();
        let d = pt - self.hotspot;
        self.hotspot + Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
    }
}

/// Origin used for a scaling, rotation, or squash transform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pivot {
    #[default]
    Hotspot,
    Center,
}

/// Easing / timing curve evaluated over normalized progress `t in [0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum EasingFn {
    Linear,
    #[default]
    EaseOutCubic,
    EaseInOutQuad,
    Spring {
        omega: f32,
        damping: f32,
    },
    CubicBezier {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
}

impl EasingFn {
    pub fn sample(self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => u,
            Self::EaseOutCubic => 1.0 - (1.0 - u).powi(3),
            Self::EaseInOutQuad => {
                if u < 0.5 {
                    2.0 * u * u
                } else {
                    1.0 - (-2.0 * u + 2.0).powi(2) / 2.0
                }
            }
            Self::Spring { omega, damping } => {
                let w = omega.max(1.0);
                let z = damping.clamp(0.05, 1.5);
                let decay = (-z * w * u).exp();
                if z < 1.0 {
                    let wd = w * (1.0 - z * z).sqrt();
                    1.0 - decay * ((wd * u).cos() + (z / (1.0 - z * z).sqrt()) * (wd * u).sin())
                } else {
                    1.0 - decay * (1.0 + w * u)
                }
            }
            Self::CubicBezier { y1, y2, .. } => {
                // Lightweight vertical Bernstein approximation for immediate preview/evaluation.
                let inv = 1.0 - u;
                3.0 * inv * inv * u * y1 + 3.0 * inv * u * u * y2 + u * u * u
            }
        }
    }
}

/// Orthogonal transform primitives that can be composed around a `CursorRig`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum MotionPrimitive {
    Scale {
        pivot: Pivot,
        x: f32,
        y: f32,
    },
    RotateDeg {
        pivot: Pivot,
        angle: f32,
    },
    Translate {
        along_axis: f32,
        across_axis: f32,
    },
    AxialSquash {
        pivot: Pivot,
        /// Compression along `rig.axis` (e.g. `0.85` shortens spine by 15%).
        along: f32,
        /// Expansion perpendicular to `rig.axis` (e.g. `1.08` preserves area).
        across: f32,
    },
}

/// Single timed animation building block ready for future composable clip graphs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimationTrack {
    pub primitive: MotionPrimitive,
    pub easing: EasingFn,
    pub duration_ms: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_endpoints_match() {
        for e in [
            EasingFn::Linear,
            EasingFn::EaseOutCubic,
            EasingFn::EaseInOutQuad,
        ] {
            assert!((e.sample(0.0) - 0.0).abs() < 1e-5);
            assert!((e.sample(1.0) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn rig_axis_is_normalized() {
        let rig = CursorRig::for_kind(CursorKind::Normal);
        assert!((rig.axis.length() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn symmetric_resize_defaults_use_expected_axes() {
        let nwse = CursorRig::for_kind(CursorKind::NwseResize).axis;
        assert!((nwse.length() - 1.0).abs() < 1e-5);
        assert!((nwse.x - nwse.y).abs() < 1e-5);

        let nesw = CursorRig::for_kind(CursorKind::NeswResize).axis;
        assert!((nesw.length() - 1.0).abs() < 1e-5);
        assert!((nesw.x + nesw.y).abs() < 1e-5);

        let ew = CursorRig::for_kind(CursorKind::EwResize).axis;
        assert!(ew.x.abs() > 0.99 && ew.y.abs() < 1e-5);

        let ns = CursorRig::for_kind(CursorKind::NsResize).axis;
        assert!(ns.x.abs() < 1e-5 && ns.y.abs() > 0.99);
    }
}
