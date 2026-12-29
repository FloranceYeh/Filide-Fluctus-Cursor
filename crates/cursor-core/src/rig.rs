use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::CursorKind;

pub const MAX_ANCHORS: usize = 8;

/// Radial influence in pack coordinates, limited to the listed vector layers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RigAnchor {
    pub position: [f32; 2],
    pub radius: f32,
    pub shapes: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
    pub response_speed: f32,
    pub damping: f32,
    pub max_offset: f32,
}

impl RigAnchor {
    pub(crate) fn valid(&self, index: usize, shape_count: usize) -> bool {
        self.position.iter().all(|v| v.is_finite())
            && self.radius.is_finite()
            && self.radius > 0.0
            && !self.shapes.is_empty()
            && self.shapes.len() <= shape_count
            && self.shapes.iter().all(|&i| i < shape_count)
            && self.parent.map_or(true, |parent| parent < index)
            && (1.0..=38.0).contains(&self.response_speed)
            && (0.28..=1.2).contains(&self.damping)
            && (0.0..=24.0).contains(&self.max_offset)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct RigOffsets([Vec2; MAX_ANCHORS]);

impl RigOffsets {
    pub fn offset(&self, anchors: &[RigAnchor], shape: usize, point: Vec2, hotspot: Vec2) -> Vec2 {
        let mut offset = Vec2::ZERO;
        for (anchor, &delta) in anchors.iter().zip(&self.0) {
            if delta == Vec2::ZERO || !anchor.shapes.contains(&shape) {
                continue;
            }
            let distance = point.distance(Vec2::from_array(anchor.position));
            let weight = (1.0 - distance / anchor.radius.max(0.001)).clamp(0.0, 1.0);
            offset += delta * weight * weight * (3.0 - 2.0 * weight);
        }
        // Pin the hotspot and prevent crossing it even with overlapping influences.
        if offset != Vec2::ZERO {
            offset = offset.clamp_length_max(point.distance(hotspot) * 0.5);
        }
        offset
    }
}

#[derive(Debug, Default)]
pub struct SecondaryRig {
    springs: [crate::VisualInertia; MAX_ANCHORS],
}

impl SecondaryRig {
    pub fn step(&mut self, anchors: &[RigAnchor], velocity: Vec2, dt: f32) -> RigOffsets {
        let mut offsets = RigOffsets::default();
        for (i, (spring, anchor)) in self.springs.iter_mut().zip(anchors).enumerate() {
            let amount = spring.step_tuned(velocity, dt, anchor.response_speed, anchor.damping);
            let inherited = anchor
                .parent
                .and_then(|p| offsets.0.get(p))
                .copied()
                .unwrap_or_default();
            if spring.is_settled(0.001) && velocity.length_squared() < 1.0 {
                spring.reset();
                offsets.0[i] = inherited;
            } else {
                offsets.0[i] = inherited + amount.clamp_length_max(1.0) * anchor.max_offset;
            }
        }
        offsets
    }
}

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

    /// Returns the default rig matching Filide Cursor's `32x32` viewBox coordinates.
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
            CursorKind::NwseResize => Self::with_axis(
                Vec2::new(16.0, 16.0),
                Vec2::new(16.0, 16.0),
                Vec2::new(1.0, 1.0),
            ),
            CursorKind::NeswResize => Self::with_axis(
                Vec2::new(16.0, 16.0),
                Vec2::new(16.0, 16.0),
                Vec2::new(-1.0, 1.0),
            ),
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
#[path = "tests/rig.rs"]
mod tests;
