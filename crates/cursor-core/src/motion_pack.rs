use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::MotionCurve;

/// Current `.ffmpack` format version.
pub const MOTION_PACK_FORMAT_VERSION: u32 = 3;
pub const MAX_OVERLAY_PATHS_PER_MOTION: usize = 8;
pub const MAX_EMITTERS_PER_MOTION: usize = 4;
pub const MAX_EMITTER_PARTICLES_PER_MOTION: usize = 64;

fn default_format_version_v1() -> u32 {
    1
}

/// Coarse event categories a motion asset can declare compatibility with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionEventKind {
    Move,
    Switch,
    Click,
    DoubleClick,
    LongPress,
    Scroll,
    Finder,
    Context,
}

/// Selectable option for an `enum` motion parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParamOption {
    pub value: String,
    pub label: String,
}

/// Parameter type descriptor consumed by the GUI to auto-generate controls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ParamKind {
    Float {
        default: f32,
        min: f32,
        max: f32,
        #[serde(default)]
        step: Option<f32>,
        #[serde(default)]
        unit: Option<String>,
    },
    Bool {
        default: bool,
    },
    Enum {
        default: String,
        options: Vec<ParamOption>,
    },
    Curve {
        default: MotionCurve,
    },
}

/// Schema entry describing a single tunable parameter on a `MotionDef`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamSchema {
    pub key: String,
    pub label: String,
    /// Optional parent `bool` parameter conditions (AND semantics).
    /// `"flag"` requires `flag == true`; `"!flag"` requires `flag == false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub enabled_when: Vec<String>,
    #[serde(flatten)]
    pub kind: ParamKind,
}

impl ParamSchema {
    /// Evaluates `enabled_when` conditions against resolved parameter values (AND semantics).
    pub fn is_enabled(&self, resolved: &BTreeMap<String, ParamValue>) -> bool {
        self.enabled_when.iter().all(|cond| {
            let trimmed = cond.trim();
            let (negate, key) = match trimmed.strip_prefix('!') {
                Some(rest) => (true, rest.trim()),
                None => (false, trimmed),
            };
            match resolved.get(key) {
                Some(ParamValue::Bool(v)) => {
                    if negate {
                        !*v
                    } else {
                        *v
                    }
                }
                _ => false,
            }
        })
    }

    /// Returns the default value clamped to valid bounds for `float` parameters.
    pub fn default_value(&self) -> ParamValue {
        match &self.kind {
            ParamKind::Float {
                default, min, max, ..
            } => ParamValue::Float(default.clamp(*min, *max)),
            ParamKind::Bool { default } => ParamValue::Bool(*default),
            ParamKind::Enum { default, .. } => ParamValue::Enum(default.clone()),
            ParamKind::Curve { default } => ParamValue::Curve(*default),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.key.trim().is_empty() {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.param_key_empty").to_owned(),
            );
        }
        match &self.kind {
            ParamKind::Float { min, max, step, .. } => {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(format!(
                        "parameter '{}' has invalid bounds [{min}, {max}]",
                        self.key
                    ));
                }
                if let Some(s) = step {
                    if !s.is_finite() || *s <= 0.0 {
                        return Err(crate::i18n::t_cur_fmt(
                            "errors.validation.motion_pack.param_invalid_step",
                            &[("key", &self.key), ("step", &s.to_string())],
                        ));
                    }
                }
            }
            ParamKind::Enum { default, options } => {
                if options.is_empty() {
                    return Err(format!(
                        "enum parameter '{}' must declare at least one option",
                        self.key
                    ));
                }
                if !options.iter().any(|opt| &opt.value == default) {
                    return Err(format!(
                        "enum parameter '{}' default '{default}' is not in options",
                        self.key
                    ));
                }
            }
            ParamKind::Bool { .. } | ParamKind::Curve { .. } => {}
        }
        Ok(())
    }
}

/// Concrete runtime/config value for a motion parameter override.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Float(f32),
    Curve(MotionCurve),
    Enum(String),
}

/// Rig-local channels driven by normalized-time keyframes (`u` in `0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionChannel {
    ScaleAlong,
    ScaleAcross,
    ScaleUniform,
    TranslateAlong,
    TranslateAcross,
    TranslateScreenX,
    TranslateScreenY,
    RotateDeg,
    Shear,
    TwistDeg,
    WaveAmplitude,
    WaveFrequency,
    BendTail,
    Opacity,
    DotMorph,
    TrailOpacity,
    StrokeScale,
    HueShiftDeg,
    RippleOpacity,
    ParticleOpacity,
    RotateXDeg,
    RotateYDeg,
    OverlayProgress,
    OverlayOpacity,
}

/// Pivot used by a motion's geometric transform channels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionPivot {
    #[default]
    Hotspot,
    VisualCenter,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    Smoothstep,
}

/// Maps pointer speed to the normalized input of a move motion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveDriver {
    #[default]
    Speed,
    Threshold,
}

/// Instantaneous input in logical px/s, logical px/s² or signed degrees/s.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionInput {
    Speed,
    Acceleration,
    AngularVelocity,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Kinematics {
    pub speed: f32,
    pub acceleration: f32,
    pub angular_velocity: f32,
}

/// Keyframe curve bound to a single `MotionChannel`.
/// Built-in zero-side-effect declarative wave operators for `.ffmpack` v2 tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveKind {
    Sine,
    Triangle,
    DampedSine,
    Pulse,
}

/// Parametric waveform evaluated over normalized progress `u` in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WaveSpec {
    pub kind: WaveKind,
    #[serde(default)]
    pub base: f32,
    pub amplitude: f32,
    #[serde(default = "default_wave_frequency")]
    pub frequency: f32,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub decay: f32,
}

fn default_wave_frequency() -> f32 {
    1.0
}

impl WaveSpec {
    pub fn sample(&self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        let tau = std::f32::consts::TAU;
        let angle = tau * (self.frequency * u + self.phase);
        let wave = match self.kind {
            WaveKind::Sine => angle.sin(),
            WaveKind::Triangle => {
                let p = (self.frequency * u + self.phase).rem_euclid(1.0);
                if p < 0.25 {
                    p * 4.0
                } else if p < 0.75 {
                    2.0 - p * 4.0
                } else {
                    p * 4.0 - 4.0
                }
            }
            WaveKind::DampedSine => (-self.decay * u).exp() * angle.sin(),
            WaveKind::Pulse => (std::f32::consts::PI * u).sin().max(0.0) * (-self.decay * u).exp(),
        };
        let value = self.base + self.amplitude * wave;
        if value.is_finite() {
            value
        } else {
            self.base
        }
    }

    pub fn validate(&self, channel: MotionChannel) -> Result<(), String> {
        if !self.base.is_finite()
            || !self.amplitude.is_finite()
            || !self.frequency.is_finite()
            || !self.phase.is_finite()
            || !self.decay.is_finite()
        {
            return Err(format!(
                "channel '{channel:?}' wave must use finite numbers"
            ));
        }
        if self.frequency < 0.0 || self.decay < 0.0 {
            return Err(format!(
                "channel '{channel:?}' wave frequency and decay must be non-negative"
            ));
        }
        Ok(())
    }
}

/// Named parameter preset declared on a `MotionDef`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionPreset {
    pub name: String,
    #[serde(default)]
    pub values: BTreeMap<String, ParamValue>,
}

/// Automatically derived capability summary for a `.ffmpack` motion pack.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MotionPackCapabilities {
    pub motion_count: usize,
    pub events: Vec<MotionEventKind>,
    pub uses_physical_inputs: bool,
    pub uses_declarative_waves: bool,
    pub uses_effects: bool,
    pub uses_operators: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelTrack {
    /// Sorted `[u, value]` keyframes where `u` is normalized progress in `0.0..=1.0`.
    #[serde(default)]
    pub keys: Vec<[f32; 2]>,
    /// Optional declarative wave operator (when present, overrides keyframe interpolation).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave: Option<WaveSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<MotionInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f32; 2]>,
    #[serde(default)]
    pub interpolation: Interpolation,
    /// Optional `float` parameter key scaling deviation from neutral (`1.0` for scale/opacity, `0.0` otherwise).
    #[serde(default)]
    pub amount: Option<String>,
    /// Optional `bool` parameter key gating whether this track is active.
    #[serde(default)]
    pub when: Option<String>,
}

impl ChannelTrack {
    /// Samples the track at normalized time u in 0.0..=1.0.
    pub fn sample_normalized(&self, u: f32) -> f32 {
        if let Some(wave) = self.wave {
            return wave.sample(u);
        }
        let Some(&first) = self.keys.first() else {
            return 0.0;
        };
        if self.keys.len() == 1 || u <= first[0] {
            return first[1];
        }
        for pair in self.keys.windows(2) {
            let [t0, v0] = pair[0];
            let [t1, v1] = pair[1];
            if u <= t1 {
                let span = (t1 - t0).max(1e-6);
                let k = ((u - t0) / span).clamp(0.0, 1.0);
                let k = match self.interpolation {
                    Interpolation::Linear => k,
                    Interpolation::Smoothstep => k * k * (3.0 - 2.0 * k),
                };
                return v0 + (v1 - v0) * k;
            }
        }
        self.keys.last().map_or(0.0, |k| k[1])
    }

    pub fn validate(&self, channel: MotionChannel) -> Result<(), String> {
        match (self.input, self.range) {
            (None, None) => {}
            (Some(_), Some([min, max])) if min < max && (max - min).is_finite() => {}
            _ => {
                return Err(format!(
                    "channel '{channel:?}' needs an input and increasing finite range"
                ))
            }
        }
        if let Some(wave) = self.wave {
            wave.validate(channel)?;
        }
        if self.wave.is_none() && self.keys.is_empty() {
            return Err(format!(
                "channel '{channel:?}' must have at least one keyframe"
            ));
        }
        let mut prev_u = -f32::INFINITY;
        for &[u, v] in &self.keys {
            if !u.is_finite() || !v.is_finite() || !(0.0..=1.0).contains(&u) {
                return Err(format!(
                    "channel '{channel:?}' has invalid keyframe [{u}, {v}]"
                ));
            }
            if u < prev_u {
                return Err(format!(
                    "channel '{channel:?}' keyframes must be sorted by time"
                ));
            }
            prev_u = u;
        }
        Ok(())
    }
}

/// Z-order layer for overlay paths and particle emitters relative to the cursor body.
/// Compositing blend mode for overlay paths and particle emitters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayBlendMode {
    #[default]
    Normal,
    Screen,
    Add,
}

impl OverlayBlendMode {
    pub fn is_normal(&self) -> bool {
        matches!(self, Self::Normal)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayLayer {
    Behind,
    #[default]
    Front,
}

/// Coordinate space governing how overlay paths and emitters follow the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlaySpace {
    /// Fixed at the screen position and orientation where the motion triggered.
    #[default]
    World,
    /// Follows cursor position (including rotated visual-center), keeps screen-upright orientation.
    Cursor,
    /// Follows cursor position and rotates with the cursor's current axis/orientation.
    Local,
    /// Follows cursor position and aligns local -Y with pointer travel direction (+Y = wake behind cursor).
    Velocity,
}

/// Optional local coordinate transform applied independently to an overlay path or emitter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LayerTransform {
    #[serde(default)]
    pub translate: [f32; 2],
    #[serde(default)]
    pub rotate_deg: f32,
    #[serde(default = "default_one")]
    pub scale: f32,
}

impl Default for LayerTransform {
    fn default() -> Self {
        Self {
            translate: [0.0, 0.0],
            rotate_deg: 0.0,
            scale: 1.0,
        }
    }
}

impl LayerTransform {
    pub fn is_identity(&self) -> bool {
        self.translate[0].abs() < 1e-4
            && self.translate[1].abs() < 1e-4
            && self.rotate_deg.abs() < 1e-4
            && (self.scale - 1.0).abs() < 1e-4
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.translate[0].is_finite()
            || !self.translate[1].is_finite()
            || !self.rotate_deg.is_finite()
            || !self.scale.is_finite()
        {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.layer_transform_not_finite",
            )
            .to_owned());
        }
        if !(0.05..=8.0).contains(&self.scale) {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.layer_transform_scale_range",
            )
            .to_owned());
        }
        Ok(())
    }
}

/// Stroke line-cap style for overlay paths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayCap {
    #[default]
    Round,
    Butt,
    Square,
}

/// Geometric form of a declarative overlay path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum OverlayShape {
    Arc {
        radius: f32,
        #[serde(default = "default_arc_start_deg")]
        start_deg: f32,
        #[serde(default = "default_arc_sweep_deg")]
        sweep_deg: f32,
        #[serde(default = "default_one")]
        squash_y: f32,
        #[serde(default)]
        tilt_deg: f32,
    },
    Line {
        from: [f32; 2],
        to: [f32; 2],
    },
}

fn default_arc_start_deg() -> f32 {
    -90.0
}

fn default_arc_sweep_deg() -> f32 {
    360.0
}

fn default_one() -> f32 {
    1.0
}

fn default_overlay_stroke() -> f32 {
    2.2
}

/// Controls how a layer behaves when global progress lies outside its `[start, end]` window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowOutside {
    #[default]
    Hidden,
    Hold,
}

impl WindowOutside {
    pub fn is_hidden(&self) -> bool {
        matches!(self, Self::Hidden)
    }
}

/// Maps normalized global progress `u` into an optional layer `[start, end]` time window.
/// Returns `None` when `u` lies outside the window (or if the window bounds are invalid).
pub fn window_progress(window: Option<[f32; 2]>, u: f32) -> Option<f32> {
    window_progress_with_outside(window, u, WindowOutside::Hidden)
}

/// Maps normalized global progress `u` into an optional `[start, end]` window using `outside`.
pub fn window_progress_with_outside(
    window: Option<[f32; 2]>,
    u: f32,
    outside: WindowOutside,
) -> Option<f32> {
    let u = u.clamp(0.0, 1.0);
    let Some([start, end]) = window else {
        return Some(u);
    };
    if !start.is_finite() || !end.is_finite() || start >= end {
        return None;
    }
    if u < start {
        return match outside {
            WindowOutside::Hidden => None,
            WindowOutside::Hold => Some(0.0),
        };
    }
    if u > end {
        return match outside {
            WindowOutside::Hidden => None,
            WindowOutside::Hold => Some(1.0),
        };
    }
    Some(((u - start) / (end - start)).clamp(0.0, 1.0))
}

fn validate_window(window: Option<[f32; 2]>, owner: &str) -> Result<(), String> {
    let Some([start, end]) = window else {
        return Ok(());
    };
    if !start.is_finite()
        || !end.is_finite()
        || !(0.0..=1.0).contains(&start)
        || !(0.0..=1.0).contains(&end)
        || start >= end
    {
        return Err(format!(
            "{owner} window must satisfy 0.0 <= start < end <= 1.0"
        ));
    }
    Ok(())
}

/// Per-layer dynamic animation channels evaluated on an overlay path's local window progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayChannel {
    Progress,
    Opacity,
    TrackOpacity,
    StrokeScale,
    TrimStart,
    TrimEnd,
    TranslateX,
    TranslateY,
    RotateDeg,
    Scale,
    HueShiftDeg,
    Radius,
    StartDeg,
    SweepDeg,
    SquashY,
    TiltDeg,
    FromX,
    FromY,
    ToX,
    ToY,
    WaveBase,
    WaveAmplitude,
    WaveFrequency,
    WavePhase,
    WaveDecay,
}

impl OverlayChannel {
    fn validation_channel(self) -> MotionChannel {
        match self {
            Self::Progress | Self::TrimStart | Self::TrimEnd => MotionChannel::OverlayProgress,
            Self::Opacity | Self::TrackOpacity => MotionChannel::OverlayOpacity,
            Self::StrokeScale => MotionChannel::StrokeScale,
            Self::HueShiftDeg => MotionChannel::HueShiftDeg,
            Self::TranslateX | Self::FromX | Self::ToX | Self::Radius | Self::SquashY => {
                MotionChannel::TranslateScreenX
            }
            Self::TranslateY | Self::FromY | Self::ToY => MotionChannel::TranslateScreenY,
            Self::RotateDeg | Self::StartDeg | Self::SweepDeg | Self::TiltDeg => {
                MotionChannel::RotateDeg
            }
            Self::Scale => MotionChannel::ScaleUniform,
            Self::WaveBase | Self::WaveAmplitude | Self::WavePhase | Self::WaveDecay => {
                MotionChannel::WaveAmplitude
            }
            Self::WaveFrequency => MotionChannel::WaveFrequency,
        }
    }
}

/// Per-emitter dynamic animation channels evaluated on an emitter's local window progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmitterChannel {
    Opacity,
    HueShiftDeg,
    TranslateX,
    TranslateY,
    RotateDeg,
    Scale,
    AngleDeg,
    SpreadDeg,
    SpeedScale,
    SizeScale,
    GravityY,
}

impl EmitterChannel {
    fn validation_channel(self) -> MotionChannel {
        match self {
            Self::Opacity => MotionChannel::OverlayOpacity,
            Self::HueShiftDeg => MotionChannel::HueShiftDeg,
            Self::TranslateX | Self::SpeedScale => MotionChannel::TranslateScreenX,
            Self::TranslateY | Self::GravityY => MotionChannel::TranslateScreenY,
            Self::RotateDeg | Self::AngleDeg | Self::SpreadDeg => MotionChannel::RotateDeg,
            Self::Scale | Self::SizeScale => MotionChannel::ScaleUniform,
        }
    }
}

/// Declarative vector overlay path (progress ring, charge bar, beam, or accretion disk).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayPathSpec {
    #[serde(flatten)]
    pub shape: OverlayShape,
    #[serde(default)]
    pub layer: OverlayLayer,
    #[serde(default)]
    pub space: OverlaySpace,
    #[serde(default)]
    pub anchor: MotionPivot,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default)]
    pub transform: LayerTransform,
    #[serde(default = "default_overlay_stroke")]
    pub stroke_width: f32,
    #[serde(default)]
    pub track_opacity: f32,
    #[serde(default)]
    pub cap: OverlayCap,
    #[serde(default)]
    pub trim_start: f32,
    #[serde(default = "default_one")]
    pub trim_end: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wave: Option<WaveSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "OverlayBlendMode::is_normal")]
    pub blend_mode: OverlayBlendMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "WindowOutside::is_hidden")]
    pub window_outside: WindowOutside,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<OverlayChannel, ChannelTrack>,
}

impl OverlayPathSpec {
    pub fn validate(&self) -> Result<(), String> {
        if !self.offset[0].is_finite() || !self.offset[1].is_finite() {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.overlay_path_offset_not_finite",
            )
            .to_owned());
        }
        self.transform.validate()?;
        if !self.stroke_width.is_finite() || !(0.1..=24.0).contains(&self.stroke_width) {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.overlay_path_stroke_width_range",
            )
            .to_owned());
        }
        if !self.track_opacity.is_finite() || !(0.0..=1.0).contains(&self.track_opacity) {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.overlay_path_track_opacity_range",
            )
            .to_owned());
        }
        if !self.trim_start.is_finite()
            || !self.trim_end.is_finite()
            || !(0.0..=1.0).contains(&self.trim_start)
            || !(0.0..=1.0).contains(&self.trim_end)
            || self.trim_end < self.trim_start
        {
            return Err(
                "overlay_path trim_start/trim_end must satisfy 0 <= start <= end <= 1".to_owned(),
            );
        }
        match self.shape {
            OverlayShape::Arc {
                radius,
                start_deg,
                sweep_deg,
                squash_y,
                tilt_deg,
            } => {
                if !radius.is_finite() || !(1.0..=160.0).contains(&radius) {
                    return Err(crate::i18n::t_cur(
                        "errors.validation.motion_pack.overlay_path_arc_radius_range",
                    )
                    .to_owned());
                }
                if !start_deg.is_finite() || !sweep_deg.is_finite() || !tilt_deg.is_finite() {
                    return Err(crate::i18n::t_cur(
                        "errors.validation.motion_pack.overlay_path_arc_angles_not_finite",
                    )
                    .to_owned());
                }
                if !squash_y.is_finite() || !(0.05..=2.0).contains(&squash_y) {
                    return Err(crate::i18n::t_cur(
                        "errors.validation.motion_pack.overlay_path_arc_squash_y_range",
                    )
                    .to_owned());
                }
            }
            OverlayShape::Line { from, to } => {
                if !from[0].is_finite()
                    || !from[1].is_finite()
                    || !to[0].is_finite()
                    || !to[1].is_finite()
                {
                    return Err(crate::i18n::t_cur(
                        "errors.validation.motion_pack.overlay_path_line_endpoints_not_finite",
                    )
                    .to_owned());
                }
            }
        }
        if let Some(wave) = &self.wave {
            wave.validate(MotionChannel::OverlayProgress)?;
        }
        validate_window(self.window, "overlay_path")?;
        for (channel, track) in &self.tracks {
            track.validate(channel.validation_channel())?;
        }
        Ok(())
    }

    /// Samples an optional per-layer dynamic channel at normalized local progress `local_u`.
    pub fn sample_channel(&self, channel: OverlayChannel, local_u: f32) -> Option<f32> {
        let track = self.tracks.get(&channel)?;
        let value = track.sample_normalized(local_u);
        value.is_finite().then_some(value)
    }
}

/// Particle shape rendered by an [`EmitterSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmitterShape {
    #[default]
    Circle,
    Star,
    Square,
    Line,
}

fn default_emitter_count() -> u8 {
    8
}

fn default_emitter_spread() -> f32 {
    360.0
}

fn default_emitter_speed_min() -> f32 {
    8.0
}

fn default_emitter_speed_max() -> f32 {
    24.0
}

fn default_emitter_size_start() -> f32 {
    1.8
}

fn default_emitter_size_end() -> f32 {
    0.4
}

/// Open-ended deterministic directional particle emitter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmitterSpec {
    #[serde(default = "default_emitter_count")]
    pub count: u8,
    #[serde(default)]
    pub shape: EmitterShape,
    #[serde(default)]
    pub layer: OverlayLayer,
    #[serde(default)]
    pub space: OverlaySpace,
    #[serde(default)]
    pub anchor: MotionPivot,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default)]
    pub transform: LayerTransform,
    #[serde(default)]
    pub angle_deg: f32,
    #[serde(default = "default_emitter_spread")]
    pub spread_deg: f32,
    #[serde(default = "default_emitter_speed_min")]
    pub speed_min: f32,
    #[serde(default = "default_emitter_speed_max")]
    pub speed_max: f32,
    #[serde(default = "default_emitter_size_start")]
    pub size_start: f32,
    #[serde(default = "default_emitter_size_end")]
    pub size_end: f32,
    #[serde(default)]
    pub gravity_y: f32,
    #[serde(default)]
    pub seed: u32,
    #[serde(default)]
    pub life_stagger: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "OverlayBlendMode::is_normal")]
    pub blend_mode: OverlayBlendMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "WindowOutside::is_hidden")]
    pub window_outside: WindowOutside,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tracks: BTreeMap<EmitterChannel, ChannelTrack>,
}

impl EmitterSpec {
    pub fn validate(&self) -> Result<(), String> {
        if self.count == 0 || self.count as usize > MAX_EMITTER_PARTICLES_PER_MOTION {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.emitter_count_range").to_owned(),
            );
        }
        if !self.offset[0].is_finite() || !self.offset[1].is_finite() {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.emitter_offset_not_finite",
            )
            .to_owned());
        }
        self.transform.validate()?;
        for v in [
            self.angle_deg,
            self.spread_deg,
            self.speed_min,
            self.speed_max,
            self.size_start,
            self.size_end,
            self.gravity_y,
        ] {
            if !v.is_finite() {
                return Err(crate::i18n::t_cur(
                    "errors.validation.motion_pack.emitter_numeric_not_finite",
                )
                .to_owned());
            }
        }
        if self.speed_max < self.speed_min {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.emitter_speed_order").to_owned(),
            );
        }
        if !(0.0..=360.0).contains(&self.spread_deg) {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.emitter_spread_deg_range",
            )
            .to_owned());
        }
        if !(0.1..=16.0).contains(&self.size_start) || !(0.0..=16.0).contains(&self.size_end) {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.emitter_size_range").to_owned(),
            );
        }
        if !self.life_stagger.is_finite() || !(0.0..=0.95).contains(&self.life_stagger) {
            return Err(crate::i18n::t_cur(
                "errors.validation.motion_pack.emitter_life_stagger_range",
            )
            .to_owned());
        }
        validate_window(self.window, "emitter")?;
        for (channel, track) in &self.tracks {
            track.validate(channel.validation_channel())?;
        }
        Ok(())
    }

    /// Samples an optional per-emitter dynamic channel at normalized local progress `local_u`.
    pub fn sample_channel(&self, channel: EmitterChannel, local_u: f32) -> Option<f32> {
        let track = self.tracks.get(&channel)?;
        let value = track.sample_normalized(local_u);
        value.is_finite().then_some(value)
    }
}

/// Reusable, time-normalized motion asset decoupled from event bindings and durations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub applies_to: Vec<MotionEventKind>,
    /// Pivot for geometric channels. Omitted in format v1 packs means hotspot.
    #[serde(default)]
    pub pivot: MotionPivot,
    /// Optional built-in operator name for stateful/topological motions (e.g. `path_morph`, `anchored_drag`).
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub move_driver: MoveDriver,
    #[serde(default)]
    pub params: Vec<ParamSchema>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<MotionPreset>,
    #[serde(default)]
    pub channels: BTreeMap<MotionChannel, ChannelTrack>,
    /// Optional per-part localized animation tracks keyed by `PackShape::part`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part_tracks: BTreeMap<String, BTreeMap<MotionChannel, ChannelTrack>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlay_paths: Vec<OverlayPathSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emitters: Vec<EmitterSpec>,
    /// Pack-authored default playback duration in milliseconds for slot-triggered motions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    /// Pack-authored behavior when a held motion (e.g. `long_press`) is released.
    #[serde(default)]
    pub release_mode: ReleaseMode,
    /// Optional rewind duration in milliseconds when `release_mode` is `rewind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_ms: Option<u32>,
    /// Unified playback lifecycle (takes precedence over top-level `duration_ms` / `release_mode` / `release_ms`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playback: Option<PlaybackSpec>,
    /// Optional per-language localized metadata (populated inline or merged from `MotionPack::i18n`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n: BTreeMap<String, MotionI18n>,
}

impl MotionDef {
    /// Returns the localized display name for `lang`, falling back to `name` or `id`.
    pub fn localized_name(&self, lang: crate::Language) -> &str {
        if let Some(name) = self
            .i18n
            .get(lang.code())
            .and_then(|e| e.name.as_deref())
            .filter(|s| !s.trim().is_empty())
        {
            return name;
        }
        if self.name.trim().is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    /// Returns the localized parameter label for `lang`, falling back to `schema.label`.
    pub fn localized_param_label<'a>(
        &'a self,
        schema: &'a ParamSchema,
        lang: crate::Language,
    ) -> &'a str {
        self.i18n
            .get(lang.code())
            .and_then(|e| e.params.get(&schema.key))
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&schema.label)
    }
}

/// Behavior when a held or looping motion is released.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseMode {
    /// End immediately on release (default — avoids redundantly reversing animations that already settle).
    #[default]
    Snap,
    /// Smoothly rewind visual progress `u` back to `0.0` (shortest path home; skips if already at 0).
    Rewind,
    /// Strictly reverse the logical timeline `t` back to `0.0`.
    RewindTimeline,
    /// Finish playing the current cycle to completion and stop.
    /// When `hold_at < 1.0`, releasing from hold plays `[hold_at, 1.0]` forward
    /// (timed by `release.duration_ms` when set, or continuing at `duration_ms` pace).
    Finish,
    /// Two-phase charge-and-release: releasing at or after `hold_at` plays `[hold_at, 1.0]`
    /// forward (timed by `release.duration_ms` when set, or continuing at `duration_ms` pace);
    /// releasing earlier rewinds `cur_t -> 0.0` to cancel the charge without firing.
    Launch,
}

/// Direction profile mapped across normalized timeline `t` in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackDirection {
    /// Forward `0.0 -> 1.0`.
    #[default]
    Normal,
    /// Backward `1.0 -> 0.0`.
    Reverse,
    /// Round-trip `0.0 -> 1.0 -> 0.0` within a single cycle.
    Alternate,
}

/// Repeat policy for a motion slot playback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackRepeat {
    #[default]
    Once,
    Loop,
}

/// Hold policy once a forward cycle reaches completion on a press-and-hold slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackHold {
    #[default]
    None,
    End,
}

/// Release behavior for a [`PlaybackSpec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseSpec {
    #[serde(default)]
    pub mode: ReleaseMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
}

/// Unified declarative playback lifecycle for a motion definition.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaybackSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    #[serde(default)]
    pub direction: PlaybackDirection,
    #[serde(default)]
    pub repeat: PlaybackRepeat,
    #[serde(default)]
    pub hold: PlaybackHold,
    /// Optional normalized timeline pause point in `0.01..=0.99` when `hold` is `end`.
    /// Omitted means `1.0` (hold at the end of the cycle).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_at: Option<f32>,
    #[serde(default)]
    pub release: ReleaseSpec,
}

impl PlaybackSpec {
    pub fn validate(&self, motion_id: &str) -> Result<(), String> {
        if let Some(ms) = self.duration_ms {
            if !(40..=10000).contains(&ms) {
                return Err(format!(
                    "motion '{motion_id}': playback.duration_ms ({ms}) must be in 40..=10000"
                ));
            }
        }
        if let Some(ms) = self.release.duration_ms {
            if !(16..=5000).contains(&ms) {
                return Err(format!(
                    "motion '{motion_id}': playback.release.duration_ms ({ms}) must be in 16..=5000"
                ));
            }
        }
        if let Some(h) = self.hold_at {
            if !h.is_finite() || !(0.01..=0.99).contains(&h) {
                return Err(format!(
                    "motion '{motion_id}': playback.hold_at ({h}) must be a finite value in 0.01..=0.99"
                ));
            }
        }
        Ok(())
    }
}

/// Evaluated rig-local transform deltas produced by sampling a `MotionDef`'s channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSample {
    pub scale_along: f32,
    pub scale_across: f32,
    pub scale_uniform: f32,
    pub translate_along: f32,
    pub translate_across: f32,
    pub translate_screen_x: f32,
    pub translate_screen_y: f32,
    pub rotate_deg: f32,
    pub shear: f32,
    pub twist_deg: f32,
    pub wave_amplitude: f32,
    pub wave_frequency: f32,
    pub bend_tail: f32,
    pub opacity: f32,
    pub dot_morph: f32,
    pub dot_radius: f32,
    pub trail_opacity: f32,
    pub stroke_scale: f32,
    pub hue_shift_deg: f32,
    pub ripple_opacity: f32,
    pub particle_opacity: f32,
    pub rotate_x_deg: f32,
    pub rotate_y_deg: f32,
    pub overlay_progress: f32,
    pub overlay_opacity: f32,
}

impl Default for MotionSample {
    fn default() -> Self {
        Self {
            scale_along: 1.0,
            scale_across: 1.0,
            scale_uniform: 1.0,
            translate_along: 0.0,
            translate_across: 0.0,
            translate_screen_x: 0.0,
            translate_screen_y: 0.0,
            rotate_deg: 0.0,
            shear: 0.0,
            twist_deg: 0.0,
            wave_amplitude: 0.0,
            wave_frequency: 1.0,
            bend_tail: 0.0,
            opacity: 1.0,
            dot_morph: 0.0,
            dot_radius: 5.0,
            trail_opacity: 0.0,
            stroke_scale: 1.0,
            hue_shift_deg: 0.0,
            ripple_opacity: 0.0,
            particle_opacity: 0.0,
            rotate_x_deg: 0.0,
            rotate_y_deg: 0.0,
            overlay_progress: 0.0,
            overlay_opacity: 0.0,
        }
    }
}

impl MotionSample {
    /// Returns `true` when every channel is at its neutral identity value.
    pub fn is_neutral(&self) -> bool {
        self.has_neutral_geometry()
            && (self.opacity - 1.0).abs() < 1e-4
            && self.dot_morph < 1e-4
            && self.trail_opacity < 1e-4
            && (self.stroke_scale - 1.0).abs() < 1e-4
            && self.hue_shift_deg.abs() < 1e-4
            && self.ripple_opacity < 1e-4
            && self.particle_opacity < 1e-4
            && self.overlay_progress < 1e-4
            && self.overlay_opacity < 1e-4
    }

    pub fn has_neutral_geometry(&self) -> bool {
        (self.scale_along - 1.0).abs() < 1e-4
            && (self.scale_across - 1.0).abs() < 1e-4
            && (self.scale_uniform - 1.0).abs() < 1e-4
            && self.translate_along.abs() < 1e-4
            && self.translate_across.abs() < 1e-4
            && self.translate_screen_x.abs() < 1e-4
            && self.translate_screen_y.abs() < 1e-4
            && self.rotate_deg.abs() < 1e-4
            && self.shear.abs() < 1e-4
            && self.twist_deg.abs() < 1e-4
            && self.wave_amplitude.abs() < 1e-4
            && (self.wave_frequency - 1.0).abs() < 1e-4
            && self.bend_tail.abs() < 1e-4
            && self.rotate_x_deg.abs() < 1e-4
            && self.rotate_y_deg.abs() < 1e-4
    }

    /// Fold sampled channels in order: move, scroll, buttons (left, middle, right), context, finder, switch.
    /// Scale, frequency and opacity multiply. Offsets, angles, shear, wave amplitude and bend
    /// add without intermediate saturation. Opacities and dot progress are sampled in [0, 1].
    /// Strongest trail and dot win independently. Equal dots keep the earlier slot's radius.
    pub fn combine(&self, other: &Self) -> Self {
        Self {
            scale_along: self.scale_along * other.scale_along,
            scale_across: self.scale_across * other.scale_across,
            scale_uniform: self.scale_uniform * other.scale_uniform,
            translate_along: self.translate_along + other.translate_along,
            translate_across: self.translate_across + other.translate_across,
            translate_screen_x: self.translate_screen_x + other.translate_screen_x,
            translate_screen_y: self.translate_screen_y + other.translate_screen_y,
            rotate_deg: self.rotate_deg + other.rotate_deg,
            shear: self.shear + other.shear,
            twist_deg: self.twist_deg + other.twist_deg,
            wave_amplitude: self.wave_amplitude + other.wave_amplitude,
            wave_frequency: self.wave_frequency * other.wave_frequency,
            bend_tail: self.bend_tail + other.bend_tail,
            opacity: (self.opacity * other.opacity).clamp(0.0, 1.0),
            dot_morph: self.dot_morph.max(other.dot_morph),
            dot_radius: if other.dot_morph > self.dot_morph {
                other.dot_radius
            } else {
                self.dot_radius
            },
            trail_opacity: self.trail_opacity.max(other.trail_opacity),
            stroke_scale: self.stroke_scale * other.stroke_scale,
            hue_shift_deg: self.hue_shift_deg + other.hue_shift_deg,
            ripple_opacity: self.ripple_opacity.max(other.ripple_opacity),
            particle_opacity: self.particle_opacity.max(other.particle_opacity),
            rotate_x_deg: self.rotate_x_deg + other.rotate_x_deg,
            rotate_y_deg: self.rotate_y_deg + other.rotate_y_deg,
            overlay_progress: self.overlay_progress.max(other.overlay_progress),
            overlay_opacity: self.overlay_opacity.max(other.overlay_opacity),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResolvedMotion {
    pub motion: MotionDef,
    pub params: BTreeMap<String, ParamValue>,
}

impl ResolvedMotion {
    pub fn float(&self, key: &str, fallback: f32) -> f32 {
        match self.params.get(key) {
            Some(ParamValue::Float(v)) => *v,
            _ => fallback,
        }
    }
}

impl MotionDef {
    /// Resolves the effective [`PlaybackSpec`], merging legacy top-level fields when `playback` is omitted.
    pub fn effective_playback(&self) -> PlaybackSpec {
        if let Some(pb) = self.playback {
            return pb;
        }
        PlaybackSpec {
            duration_ms: self.duration_ms,
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: PlaybackHold::None,
            hold_at: None,
            release: ReleaseSpec {
                mode: self.release_mode,
                duration_ms: self.release_ms,
            },
        }
    }

    /// Resolves the effective [`PlaybackSpec`] with optional user `params` overrides:
    /// - `duration_ms` (`Float`, clamped to `40..=10000`)
    /// - `playback_direction` (`Enum`: `normal` | `reverse` | `alternate`)
    /// - `playback_repeat` (`Enum`: `once` | `loop`)
    /// - `playback_hold` (`Enum`: `none` | `end`, or `Bool`)
    /// - `hold_at` (`Float`, clamped to `0.01..=0.99`)
    /// - `release_mode` (`Enum`: `snap` | `rewind` | `rewind_timeline` | `finish` | `launch`)
    /// - `release_ms` (`Float`, clamped to `16..=5000`)
    pub fn resolve_playback(
        &self,
        params: &BTreeMap<String, ParamValue>,
        fallback_ms: u32,
    ) -> PlaybackSpec {
        let mut pb = self.effective_playback();
        let dur_ms = match params.get("duration_ms") {
            Some(ParamValue::Float(v)) if v.is_finite() => v.round().clamp(40.0, 10000.0) as u32,
            _ => pb.duration_ms.unwrap_or(fallback_ms).clamp(40, 10000),
        };
        pb.duration_ms = Some(dur_ms);
        if let Some(ParamValue::Enum(s)) = params.get("playback_direction") {
            match s.as_str() {
                "normal" => pb.direction = PlaybackDirection::Normal,
                "reverse" => pb.direction = PlaybackDirection::Reverse,
                "alternate" => pb.direction = PlaybackDirection::Alternate,
                _ => {}
            }
        }
        if let Some(ParamValue::Enum(s)) = params.get("playback_repeat") {
            match s.as_str() {
                "once" => pb.repeat = PlaybackRepeat::Once,
                "loop" => pb.repeat = PlaybackRepeat::Loop,
                _ => {}
            }
        }
        match params.get("playback_hold") {
            Some(ParamValue::Bool(b)) => {
                pb.hold = if *b {
                    PlaybackHold::End
                } else {
                    PlaybackHold::None
                };
            }
            Some(ParamValue::Enum(s)) => match s.as_str() {
                "none" => pb.hold = PlaybackHold::None,
                "end" => pb.hold = PlaybackHold::End,
                _ => {}
            },
            _ => {}
        }
        if let Some(ParamValue::Float(v)) = params.get("hold_at") {
            if v.is_finite() {
                pb.hold_at = Some(v.clamp(0.01, 0.99));
            }
        }
        if let Some(ParamValue::Enum(s)) = params.get("release_mode") {
            match s.as_str() {
                "snap" => pb.release.mode = ReleaseMode::Snap,
                "rewind" => pb.release.mode = ReleaseMode::Rewind,
                "rewind_timeline" => pb.release.mode = ReleaseMode::RewindTimeline,
                "finish" => pb.release.mode = ReleaseMode::Finish,
                "launch" => pb.release.mode = ReleaseMode::Launch,
                _ => {}
            }
        }
        if let Some(ParamValue::Float(v)) = params.get("release_ms") {
            if v.is_finite() {
                pb.release.duration_ms = Some(v.round().clamp(16.0, 5000.0) as u32);
            }
        }
        pb
    }

    pub fn applies_to_event(&self, event: MotionEventKind) -> bool {
        self.applies_to.contains(&event)
    }

    /// Resolves effective parameter values by overlaying valid user overrides onto defaults.
    pub fn resolve_params(
        &self,
        overrides: &BTreeMap<String, ParamValue>,
    ) -> BTreeMap<String, ParamValue> {
        let mut resolved = BTreeMap::new();
        for schema in &self.params {
            let value = match (overrides.get(&schema.key), &schema.kind) {
                (Some(ParamValue::Float(v)), ParamKind::Float { min, max, .. })
                    if v.is_finite() =>
                {
                    ParamValue::Float(v.clamp(*min, *max))
                }
                (Some(ParamValue::Bool(v)), ParamKind::Bool { .. }) => ParamValue::Bool(*v),
                (Some(ParamValue::Enum(v)), ParamKind::Enum { options, .. })
                    if options.iter().any(|opt| &opt.value == v) =>
                {
                    ParamValue::Enum(v.clone())
                }
                (Some(ParamValue::Curve(v)), ParamKind::Curve { .. }) => ParamValue::Curve(*v),
                _ => schema.default_value(),
            };
            resolved.insert(schema.key.clone(), value);
        }
        resolved
    }

    /// Samples all declarative keyframe channels at normalized progress `u` (`0.0..=1.0`).
    ///
    /// Tracks gated by a `when` bool parameter resolving to `false` are skipped.
    /// Tracks referencing an `amount` float parameter scale deviation relative to the channel's
    /// neutral value (`1.0` for scale/opacity, `0.0` for translation/rotation/bend).
    pub fn sample(&self, u: f32, resolved_params: &BTreeMap<String, ParamValue>) -> MotionSample {
        self.sample_tracks(u, resolved_params, None)
    }

    pub(crate) fn sample_tracks(
        &self,
        u: f32,
        resolved_params: &BTreeMap<String, ParamValue>,
        inputs: Option<Kinematics>,
    ) -> MotionSample {
        let mut out = MotionSample::default();
        let u = u.clamp(0.0, 1.0);
        for (channel, track) in &self.channels {
            if let Some(when_key) = &track.when {
                if matches!(resolved_params.get(when_key), Some(ParamValue::Bool(false))) {
                    continue;
                }
            }
            let progress = match (inputs, track.input, track.range) {
                (Some(values), Some(input), Some([min, max])) => {
                    let value = match input {
                        MotionInput::Speed => values.speed,
                        MotionInput::Acceleration => values.acceleration,
                        MotionInput::AngularVelocity => values.angular_velocity,
                    };
                    ((value - min) / (max - min)).clamp(0.0, 1.0)
                }
                // Legacy move tracks contribute nothing at rest, including in mixed motions.
                (Some(_), None, _) if u == 0.0 => continue,
                _ => u,
            };
            let raw = track.sample_normalized(progress);
            let neutral = match channel {
                MotionChannel::ScaleAlong
                | MotionChannel::ScaleAcross
                | MotionChannel::ScaleUniform
                | MotionChannel::StrokeScale
                | MotionChannel::Opacity => 1.0,
                MotionChannel::WaveFrequency => 1.0,
                MotionChannel::TranslateAlong
                | MotionChannel::TranslateAcross
                | MotionChannel::TranslateScreenX
                | MotionChannel::TranslateScreenY
                | MotionChannel::RotateDeg
                | MotionChannel::Shear
                | MotionChannel::TwistDeg
                | MotionChannel::WaveAmplitude
                | MotionChannel::BendTail
                | MotionChannel::DotMorph
                | MotionChannel::HueShiftDeg
                | MotionChannel::RippleOpacity
                | MotionChannel::ParticleOpacity
                | MotionChannel::RotateXDeg
                | MotionChannel::RotateYDeg
                | MotionChannel::OverlayProgress
                | MotionChannel::OverlayOpacity
                | MotionChannel::TrailOpacity => 0.0,
            };
            let amount = track
                .amount
                .as_ref()
                .and_then(|key| match resolved_params.get(key) {
                    Some(ParamValue::Float(v)) if v.is_finite() => Some(*v),
                    _ => None,
                })
                .unwrap_or(1.0);
            let value = neutral + (raw - neutral) * amount;
            match channel {
                MotionChannel::ScaleAlong => out.scale_along = value,
                MotionChannel::ScaleAcross => out.scale_across = value,
                MotionChannel::ScaleUniform => out.scale_uniform = value,
                MotionChannel::TranslateAlong => out.translate_along = value,
                MotionChannel::TranslateAcross => out.translate_across = value,
                MotionChannel::TranslateScreenX => out.translate_screen_x = value,
                MotionChannel::TranslateScreenY => out.translate_screen_y = value,
                MotionChannel::RotateDeg => out.rotate_deg = value,
                MotionChannel::Shear => out.shear = value,
                MotionChannel::TwistDeg => out.twist_deg = value,
                MotionChannel::WaveAmplitude => out.wave_amplitude = value,
                MotionChannel::WaveFrequency => out.wave_frequency = value.max(0.0),
                MotionChannel::BendTail => out.bend_tail = value,
                MotionChannel::Opacity => out.opacity = value.clamp(0.0, 1.0),
                MotionChannel::DotMorph => {
                    out.dot_morph = value.clamp(0.0, 1.0);
                    if let Some(ParamValue::Float(radius)) = resolved_params.get("dot_radius") {
                        out.dot_radius = radius.clamp(1.0, 32.0);
                    }
                }
                MotionChannel::StrokeScale => out.stroke_scale = value.clamp(0.0, 8.0),
                MotionChannel::HueShiftDeg => out.hue_shift_deg = value,
                MotionChannel::RippleOpacity => out.ripple_opacity = value.clamp(0.0, 1.0),
                MotionChannel::ParticleOpacity => out.particle_opacity = value.clamp(0.0, 1.0),
                MotionChannel::RotateXDeg => out.rotate_x_deg = value,
                MotionChannel::RotateYDeg => out.rotate_y_deg = value,
                MotionChannel::OverlayProgress => out.overlay_progress = value.clamp(0.0, 1.0),
                MotionChannel::OverlayOpacity => out.overlay_opacity = value.clamp(0.0, 1.0),
                MotionChannel::TrailOpacity => out.trail_opacity = value.clamp(0.0, 1.0),
            }
        }
        out
    }

    /// Returns the effective `MotionCurve` parameter if declared on this motion.
    pub fn resolved_curve(
        &self,
        resolved_params: &BTreeMap<String, ParamValue>,
    ) -> Option<MotionCurve> {
        match resolved_params.get("curve") {
            Some(ParamValue::Curve(curve)) => Some(*curve),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.motion_id_empty").to_owned(),
            );
        }
        if self.name.trim().is_empty() {
            return Err(crate::i18n::t_cur_fmt(
                "errors.validation.motion_pack.motion_name_empty",
                &[("id", &self.id)],
            ));
        }
        if self.applies_to.is_empty() {
            return Err(crate::i18n::t_cur_fmt(
                "errors.validation.motion_pack.motion_applies_to_missing",
                &[("id", &self.id)],
            ));
        }
        if (self.move_driver == MoveDriver::Threshold
            || self.channels.contains_key(&MotionChannel::TrailOpacity))
            && !self.applies_to_event(MotionEventKind::Move)
        {
            return Err(crate::i18n::t_cur_fmt(
                "errors.validation.motion_pack.motion_move_event_missing",
                &[("id", &self.id)],
            ));
        }
        let mut seen_keys = HashSet::new();
        let mut param_kinds = BTreeMap::new();
        for param in &self.params {
            param.validate()?;
            if !seen_keys.insert(&param.key) {
                return Err(format!(
                    "motion '{}' has duplicate parameter key '{}'",
                    self.id, param.key
                ));
            }
            param_kinds.insert(param.key.as_str(), &param.kind);
        }
        if self.applies_to_event(MotionEventKind::Context) {
            if self.operator.is_some()
                || (self.channels.is_empty()
                    && self.overlay_paths.is_empty()
                    && self.emitters.is_empty()
                    && self.part_tracks.is_empty())
            {
                return Err(format!(
                    "motion '{}' context requires declarative channels or effects",
                    self.id
                ));
            }
            if let Some(kind) = param_kinds.get("period_ms") {
                if !matches!(kind, ParamKind::Float { min, max, default, .. }
                    if *min >= 100.0 && *max <= 60000.0 && (*min..=*max).contains(default))
                {
                    return Err(format!(
                        "motion '{}' period_ms must be a float within 100..=60000",
                        self.id
                    ));
                }
            }
        }
        for preset in &self.presets {
            if preset.name.trim().is_empty() {
                return Err(crate::i18n::t_cur_fmt(
                    "errors.validation.motion_pack.motion_preset_name_empty",
                    &[("id", &self.id)],
                ));
            }
            for key in preset.values.keys() {
                if !param_kinds.contains_key(key.as_str()) {
                    return Err(format!(
                        "motion '{}' preset '{}' references unknown parameter '{key}'",
                        self.id, preset.name
                    ));
                }
            }
        }
        for param in &self.params {
            for cond in &param.enabled_when {
                let trimmed = cond.trim();
                let target_key = trimmed.strip_prefix('!').map_or(trimmed, str::trim);
                if target_key.is_empty() {
                    return Err(format!(
                        "motion '{}' parameter '{}' has empty enabled_when condition",
                        self.id, param.key
                    ));
                }
                if target_key == param.key {
                    return Err(format!(
                        "motion '{}' parameter '{}' cannot reference itself in enabled_when",
                        self.id, param.key
                    ));
                }
                match param_kinds.get(target_key) {
                    Some(ParamKind::Bool { .. }) => {}
                    Some(_) => {
                        return Err(format!(
                            "motion '{}' parameter '{}' enabled_when target '{}' must be bool",
                            self.id, param.key, target_key
                        ));
                    }
                    None => {
                        return Err(format!(
                            "motion '{}' parameter '{}' enabled_when references unknown key '{}'",
                            self.id, param.key, target_key
                        ));
                    }
                }
            }
        }
        for (channel, track) in &self.channels {
            track.validate(*channel)?;
            if track.input.is_some()
                && (self.operator.is_some() || self.applies_to != [MotionEventKind::Move])
            {
                return Err(format!(
                    "motion '{}' physical inputs require a declarative move motion",
                    self.id
                ));
            }
            if matches!(
                channel,
                MotionChannel::RippleOpacity | MotionChannel::ParticleOpacity
            ) && self.operator.is_some()
            {
                return Err(format!(
                    "motion '{}' effects require a declarative motion",
                    self.id
                ));
            }
        }
        if self.overlay_paths.len() > MAX_OVERLAY_PATHS_PER_MOTION {
            return Err(format!(
                "motion '{}' exceeds max overlay_paths ({MAX_OVERLAY_PATHS_PER_MOTION})",
                self.id
            ));
        }
        for overlay in &self.overlay_paths {
            overlay.validate()?;
        }
        if let Some(ms) = self.duration_ms {
            if !(40..=10000).contains(&ms) {
                return Err(format!(
                    "motion '{}': duration_ms ({ms}) must be in 40..=10000",
                    self.id
                ));
            }
        }
        if let Some(ms) = self.release_ms {
            if !(16..=5000).contains(&ms) {
                return Err(format!(
                    "motion '{}': release_ms ({ms}) must be in 16..=5000",
                    self.id
                ));
            }
        }
        if let Some(pb) = &self.playback {
            pb.validate(&self.id)?;
        }
        if self.emitters.len() > MAX_EMITTERS_PER_MOTION {
            return Err(format!(
                "motion '{}' exceeds max emitters ({MAX_EMITTERS_PER_MOTION})",
                self.id
            ));
        }
        let mut total_particles = 0usize;
        for emitter in &self.emitters {
            emitter.validate()?;
            total_particles += emitter.count as usize;
        }
        for (part, tracks) in &self.part_tracks {
            if part.trim().is_empty() {
                return Err(crate::i18n::t_cur_fmt(
                    "errors.validation.motion_pack.motion_part_tracks_key_empty",
                    &[("id", &self.id)],
                ));
            }
            for (channel, track) in tracks {
                track.validate(*channel)?;
            }
        }
        if total_particles > MAX_EMITTER_PARTICLES_PER_MOTION {
            return Err(format!(
                "motion '{}' exceeds max total emitter particles ({MAX_EMITTER_PARTICLES_PER_MOTION})",
                self.id
            ));
        }
        Ok(())
    }
}

/// User-level or preset binding attaching a motion asset to an event slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventBinding {
    pub motion: String,
    #[serde(default)]
    pub duration_ms: Option<u32>,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

/// Top-level `.ffmpack` motion pack document.
/// Optional localized metadata for a single motion entry inside a `.ffmpack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionI18n {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
}

/// Optional per-language localization table at the top level of a `.ffmpack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionPackI18n {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub motions: BTreeMap<String, MotionI18n>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionPack {
    #[serde(default = "default_format_version_v1")]
    pub format_version: u32,
    pub name: String,
    #[serde(default = "default_motion_pack_version")]
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ffc_version: Option<String>,
    #[serde(default)]
    pub motions: Vec<MotionDef>,
    #[serde(default)]
    pub presets: BTreeMap<String, EventBinding>,
    /// Optional per-language localized names, descriptions, and parameter labels.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n: BTreeMap<String, MotionPackI18n>,
}

fn default_motion_pack_version() -> String {
    "1.0.0".to_owned()
}

/// Embedded default motion pack JSON (`assets/packs/fluctus-motion.ffmpack`).
pub const BUILTIN_MOTION_PACK_JSON: &str =
    include_str!("../../../assets/packs/fluctus-motion.ffmpack");

/// Pre-checks `format_version` (and reports `min_ffc_version` when present) before full
/// deserialization so future schema additions (e.g. new `MotionChannel` variants) surface
/// an actionable version error instead of a raw `serde` `unknown variant` failure.
fn precheck_motion_pack_header(raw: &str) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|err| err.to_string())?;
    let Some(obj) = value.as_object() else {
        return Ok(());
    };
    let format_version = match obj.get("format_version") {
        None => default_format_version_v1(),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "motion pack format_version must be a positive integer".to_owned())?,
    };
    if format_version == 0 || format_version > MOTION_PACK_FORMAT_VERSION {
        let min_hint = obj
            .get("min_ffc_version")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        return Err(match min_hint {
            Some(min_ver) => format!(
                "unsupported motion pack format_version {format_version} (supported: 1..={MOTION_PACK_FORMAT_VERSION}, requires Filide Fluctus Cursor >= {min_ver})"
            ),
            None => format!(
                "unsupported motion pack format_version {format_version} (supported: 1..={MOTION_PACK_FORMAT_VERSION})"
            ),
        });
    }
    Ok(())
}

impl MotionPack {
    pub fn capabilities(&self) -> MotionPackCapabilities {
        let mut events = Vec::new();
        let mut uses_physical_inputs = false;
        let mut uses_declarative_waves = false;
        let mut uses_effects = false;
        let mut uses_operators = false;
        for motion in &self.motions {
            for &ev in &motion.applies_to {
                if !events.contains(&ev) {
                    events.push(ev);
                }
            }
            if motion.operator.is_some() {
                uses_operators = true;
            }
            if !motion.overlay_paths.is_empty() || !motion.emitters.is_empty() {
                uses_effects = true;
            }
            for (&ch, track) in &motion.channels {
                if track.input.is_some() {
                    uses_physical_inputs = true;
                }
                if track.wave.is_some() {
                    uses_declarative_waves = true;
                }
                if matches!(
                    ch,
                    MotionChannel::TrailOpacity
                        | MotionChannel::RippleOpacity
                        | MotionChannel::ParticleOpacity
                ) {
                    uses_effects = true;
                }
            }
        }
        MotionPackCapabilities {
            motion_count: self.motions.len(),
            events,
            uses_physical_inputs,
            uses_declarative_waves,
            uses_effects,
            uses_operators,
        }
    }

    /// Loads the embedded default Fluctus Motion pack.
    #[allow(clippy::expect_used)]
    pub fn builtin() -> Self {
        Self::from_json_str(BUILTIN_MOTION_PACK_JSON)
            .expect("embedded fluctus-motion.ffmpack must be valid")
    }

    /// Loads and validates a `.ffmpack` file from disk.
    pub fn from_file(path: &std::path::Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read motion pack '{}': {e}", path.display()))?;
        Self::from_json_str(&raw)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        precheck_motion_pack_header(raw)?;
        let pack: Self = serde_json::from_str(raw).map_err(|err| err.to_string())?;
        pack.validate()?;
        Ok(pack)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.format_version == 0 || self.format_version > MOTION_PACK_FORMAT_VERSION {
            return Err(format!(
                "unsupported motion pack format_version {}",
                self.format_version
            ));
        }
        if self.name.trim().is_empty() {
            return Err(
                crate::i18n::t_cur("errors.validation.motion_pack.pack_name_empty").to_owned(),
            );
        }
        let mut seen_ids = HashSet::new();
        for motion in &self.motions {
            motion.validate()?;
            if !seen_ids.insert(&motion.id) {
                return Err(crate::i18n::t_cur_fmt(
                    "errors.validation.motion_pack.duplicate_motion_id",
                    &[("id", &motion.id)],
                ));
            }
        }
        Ok(())
    }

    /// Lists motions compatible with the given coarse event category.
    pub fn motions_for(&self, event: MotionEventKind) -> Vec<&MotionDef> {
        self.motions
            .iter()
            .filter(|m| m.applies_to_event(event))
            .collect()
    }
}

/// Unified catalog combining the embedded default pack and any imported external `.ffmpack` packs.
#[derive(Debug, Clone)]
pub struct MotionRegistry {
    motions: BTreeMap<String, MotionDef>,
    motion_sources: BTreeMap<String, String>,
    order: Vec<String>,
    presets: BTreeMap<String, EventBinding>,
}

impl Default for MotionRegistry {
    fn default() -> Self {
        Self::with_builtin()
    }
}

impl MotionRegistry {
    /// Creates a registry pre-populated with the embedded `fluctus-motion.ffmpack`.
    pub fn with_builtin() -> Self {
        let mut registry = Self {
            motions: BTreeMap::new(),
            motion_sources: BTreeMap::new(),
            order: Vec::new(),
            presets: BTreeMap::new(),
        };
        registry.register_pack(MotionPack::builtin());
        registry
    }

    /// Creates a registry with the built-in pack and optionally overlays an external `.ffmpack`.
    pub fn with_optional_pack_path(path: Option<&str>) -> Result<Self, String> {
        let mut registry = Self::with_builtin();
        if let Some(raw) = path.map(str::trim).filter(|s| !s.is_empty()) {
            let pack = MotionPack::from_file(std::path::Path::new(raw))?;
            registry.register_pack(pack);
        }
        Ok(registry)
    }

    /// Creates a registry with the built-in pack and overlays multiple external `.ffmpack` files in order.
    pub fn with_pack_paths(paths: &[String]) -> (Self, Vec<String>) {
        let mut registry = Self::with_builtin();
        let mut errors = Vec::new();
        for raw in paths {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            match MotionPack::from_file(std::path::Path::new(trimmed)) {
                Ok(pack) => registry.register_pack(pack),
                Err(err) => errors.push(err),
            }
        }
        (registry, errors)
    }

    /// Registers a validated pack, overriding existing motions/presets with matching keys.
    pub fn register_pack(&mut self, pack: MotionPack) {
        let source_name = pack.name;
        let pack_i18n = pack.i18n;
        for mut motion in pack.motions {
            let id = motion.id.clone();
            for (lang_code, locale) in &pack_i18n {
                if let Some(entry) = locale.motions.get(&id) {
                    let target = motion.i18n.entry(lang_code.clone()).or_default();
                    if entry.name.is_some() {
                        target.name.clone_from(&entry.name);
                    }
                    if entry.description.is_some() {
                        target.description.clone_from(&entry.description);
                    }
                    for (k, v) in &entry.params {
                        target.params.insert(k.clone(), v.clone());
                    }
                }
            }
            if !self.motions.contains_key(&id) {
                self.order.push(id.clone());
            }
            self.motion_sources.insert(id.clone(), source_name.clone());
            self.motions.insert(id, motion);
        }
        for (slot, binding) in pack.presets {
            self.presets.insert(slot, binding);
        }
    }

    pub fn source_of(&self, id: &str) -> Option<&str> {
        self.motion_sources.get(id).map(String::as_str)
    }

    pub fn get(&self, id: &str) -> Option<&MotionDef> {
        self.motions.get(id)
    }

    pub fn all(&self) -> Vec<&MotionDef> {
        self.order
            .iter()
            .filter_map(|id| self.motions.get(id))
            .collect()
    }

    pub fn preset(&self, slot: &str) -> Option<&EventBinding> {
        self.presets.get(slot)
    }

    pub fn motions_for(&self, event: MotionEventKind) -> Vec<&MotionDef> {
        self.order
            .iter()
            .filter_map(|id| self.motions.get(id))
            .filter(|m| m.applies_to_event(event))
            .collect()
    }

    pub fn resolve_binding(
        &self,
        binding: &EventBinding,
    ) -> Option<(&MotionDef, BTreeMap<String, ParamValue>)> {
        let motion = self.motions.get(&binding.motion)?;
        let params = motion.resolve_params(&binding.params);
        Some((motion, params))
    }

    pub fn sample_binding(&self, binding: &EventBinding, u: f32) -> Option<MotionSample> {
        let (motion, params) = self.resolve_binding(binding)?;
        Some(motion.sample(u, &params))
    }
}

/// Independent normalized-time playback cursor (`u` in `0.0..=1.0`) for declarative motions.
///
/// Decoupled from legacy physics (`ScrollSpinner`, `Spring1D`, `TransitionAnimator`) so
/// external `.ffmpack` keyframes always play cleanly forward from `0.0` to `1.0` without
/// being reversed, clamped, or masked by another animation's state.
#[derive(Debug, Clone, Copy, Default)]
pub struct SlotPlayer {
    elapsed_sec: f32,
    duration_sec: f32,
    release_duration_sec: f32,
    hold_at: f32,
    release_start_t: f32,
    sign: f32,
    active: bool,
    hold: bool,
    holding: bool,
    looping: bool,
    reversing: bool,
    releasing_forward: bool,
    post_hold_release: bool,
    rewind_visual_u: bool,
    direction: PlaybackDirection,
    release_mode: ReleaseMode,
}

impl SlotPlayer {
    fn map_u(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self.direction {
            PlaybackDirection::Normal => t,
            PlaybackDirection::Reverse => 1.0 - t,
            PlaybackDirection::Alternate => 1.0 - (2.0 * t - 1.0).abs(),
        }
    }

    /// Starts (or restarts) a one-shot forward playback with optional direction `sign`.
    pub fn trigger(&mut self, duration_ms: u32, sign: f32) {
        self.trigger_with_hold(duration_ms, sign, false);
    }

    /// Starts (or restarts) playback; when `hold` is true, stays at `u = 1.0` until `release_hold()`
    /// and snaps off immediately on release (no automatic reverse rewind).
    pub fn trigger_with_hold(&mut self, duration_ms: u32, sign: f32, hold: bool) {
        let pb = PlaybackSpec {
            duration_ms: Some(duration_ms),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: if hold {
                PlaybackHold::End
            } else {
                PlaybackHold::None
            },
            hold_at: None,
            release: ReleaseSpec {
                mode: ReleaseMode::Snap,
                duration_ms: None,
            },
        };
        self.trigger_with_playback(duration_ms, sign, pb);
    }

    /// Starts playback with an explicit release/rewind duration for held motions.
    pub fn trigger_with_release(
        &mut self,
        duration_ms: u32,
        release_ms: u32,
        sign: f32,
        hold: bool,
    ) {
        let pb = PlaybackSpec {
            duration_ms: Some(duration_ms),
            direction: PlaybackDirection::Normal,
            repeat: PlaybackRepeat::Once,
            hold: if hold {
                PlaybackHold::End
            } else {
                PlaybackHold::None
            },
            hold_at: None,
            release: ReleaseSpec {
                mode: ReleaseMode::Rewind,
                duration_ms: Some(release_ms),
            },
        };
        self.trigger_with_playback(duration_ms, sign, pb);
    }

    /// Starts playback driven by a unified [`PlaybackSpec`].
    pub fn trigger_with_playback(&mut self, duration_ms: u32, sign: f32, playback: PlaybackSpec) {
        let dur_ms = playback.duration_ms.unwrap_or(duration_ms).max(40);
        let rel_ms = playback.release.duration_ms.unwrap_or(0);
        self.elapsed_sec = 0.0;
        self.duration_sec = (dur_ms as f32) / 1000.0;
        self.release_duration_sec = if rel_ms > 0 {
            (rel_ms.max(16) as f32) / 1000.0
        } else {
            0.0
        };
        self.hold = playback.hold == PlaybackHold::End;
        self.hold_at = if self.hold {
            playback.hold_at.unwrap_or(1.0).clamp(0.01, 1.0)
        } else {
            1.0
        };
        self.release_start_t = 0.0;
        self.sign = if sign < 0.0 { -1.0 } else { 1.0 };
        self.active = true;
        self.holding = false;
        self.looping = playback.repeat == PlaybackRepeat::Loop;
        self.reversing = false;
        self.releasing_forward = false;
        self.post_hold_release = false;
        self.rewind_visual_u = false;
        self.direction = playback.direction;
        self.release_mode = playback.release.mode;
    }

    /// Releases a held or looping animation according to its configured [`ReleaseMode`].
    pub fn release_hold(&mut self) {
        if !self.active || (!self.hold && !self.looping) {
            return;
        }
        let was_holding = self.holding;
        let cur_t = if was_holding {
            self.hold_at
        } else {
            (self.elapsed_sec / self.duration_sec.max(0.04)).clamp(0.0, 1.0)
        };
        let cur_u = self.map_u(cur_t);
        self.hold = false;
        self.holding = false;
        self.looping = false;
        self.post_hold_release = false;
        match self.release_mode {
            ReleaseMode::Snap => {
                self.elapsed_sec = 0.0;
                self.active = false;
                self.reversing = false;
                self.releasing_forward = false;
            }
            ReleaseMode::Finish => {
                self.reversing = false;
                if was_holding && self.hold_at < 1.0 - 1e-4 {
                    self.post_hold_release = true;
                    if self.release_duration_sec > 0.0 {
                        self.releasing_forward = true;
                        self.release_start_t = self.hold_at;
                        self.elapsed_sec = 0.0;
                    } else {
                        self.releasing_forward = false;
                        self.elapsed_sec = self.hold_at * self.duration_sec;
                    }
                } else {
                    self.releasing_forward = false;
                }
            }
            ReleaseMode::Launch => {
                self.reversing = false;
                if was_holding || cur_t >= self.hold_at - 1e-4 {
                    if self.hold_at >= 1.0 - 1e-4 {
                        self.releasing_forward = false;
                    } else {
                        self.post_hold_release = true;
                        if self.release_duration_sec > 0.0 {
                            self.releasing_forward = true;
                            self.release_start_t = self.hold_at;
                            self.elapsed_sec = 0.0;
                        } else {
                            self.releasing_forward = false;
                            self.elapsed_sec = self.hold_at * self.duration_sec;
                        }
                    }
                } else if cur_t <= 1e-4 {
                    self.elapsed_sec = 0.0;
                    self.active = false;
                    self.releasing_forward = false;
                } else {
                    let rewind_sec = if self.release_duration_sec > 0.0 {
                        self.release_duration_sec
                    } else {
                        self.duration_sec.max(0.04)
                    };
                    self.release_duration_sec = rewind_sec;
                    self.rewind_visual_u = false;
                    self.releasing_forward = false;
                    self.elapsed_sec = cur_t * rewind_sec;
                    self.reversing = true;
                }
            }
            ReleaseMode::Rewind => {
                self.releasing_forward = false;
                if cur_u <= 1e-4 || self.release_duration_sec <= 0.0 {
                    self.elapsed_sec = 0.0;
                    self.active = false;
                    self.reversing = false;
                } else {
                    self.rewind_visual_u = true;
                    self.elapsed_sec = cur_u * self.release_duration_sec;
                    self.reversing = true;
                }
            }
            ReleaseMode::RewindTimeline => {
                self.releasing_forward = false;
                if cur_t <= 1e-4 || self.release_duration_sec <= 0.0 {
                    self.elapsed_sec = 0.0;
                    self.active = false;
                    self.reversing = false;
                } else {
                    self.rewind_visual_u = false;
                    self.elapsed_sec = cur_t * self.release_duration_sec;
                    self.reversing = true;
                }
            }
        }
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.hold = false;
        self.holding = false;
        self.looping = false;
        self.reversing = false;
        self.releasing_forward = false;
        self.post_hold_release = false;
        self.rewind_visual_u = false;
        self.hold_at = 1.0;
        self.release_start_t = 0.0;
        self.elapsed_sec = 0.0;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_holding(&self) -> bool {
        self.holding
    }

    pub fn is_reversing(&self) -> bool {
        self.reversing
    }

    /// Returns `true` while playing the post-hold forward release phase `[hold_at, 1.0]`.
    pub fn is_post_hold_release(&self) -> bool {
        self.post_hold_release
    }

    /// Advances playback and returns `(u, sign)` while active.
    pub fn step(&mut self, dt_sec: f32) -> Option<(f32, f32)> {
        if !self.active {
            return None;
        }
        let dt = if dt_sec.is_finite() {
            dt_sec.max(0.0)
        } else {
            0.0
        };
        if self.reversing {
            self.elapsed_sec -= dt;
            if self.elapsed_sec <= 0.0 {
                self.elapsed_sec = 0.0;
                self.active = false;
                self.reversing = false;
                self.post_hold_release = false;
                self.rewind_visual_u = false;
                return None;
            }
            let frac = (self.elapsed_sec / self.release_duration_sec.max(0.016)).clamp(0.0, 1.0);
            let u = if self.rewind_visual_u {
                frac
            } else {
                self.map_u(frac)
            };
            return Some((u, self.sign));
        }
        if self.releasing_forward {
            self.elapsed_sec += dt;
            let dur = self.release_duration_sec.max(0.016);
            if self.elapsed_sec >= dur {
                self.elapsed_sec = 0.0;
                self.active = false;
                self.releasing_forward = false;
                self.post_hold_release = false;
                return None;
            }
            let frac = (self.elapsed_sec / dur).clamp(0.0, 1.0);
            let t = self.release_start_t + (1.0 - self.release_start_t) * frac;
            return Some((self.map_u(t), self.sign));
        }
        if self.holding {
            return Some((self.map_u(self.hold_at), self.sign));
        }
        let dur = self.duration_sec.max(0.04);
        self.elapsed_sec += dt;
        if !self.looping && self.hold && self.elapsed_sec >= self.hold_at * dur {
            self.elapsed_sec = self.hold_at * dur;
            self.holding = true;
            return Some((self.map_u(self.hold_at), self.sign));
        }
        if self.elapsed_sec >= self.duration_sec {
            if self.looping {
                self.elapsed_sec = self.elapsed_sec.rem_euclid(dur);
            } else {
                self.elapsed_sec = 0.0;
                self.active = false;
                self.post_hold_release = false;
                return None;
            }
        }
        let t = (self.elapsed_sec / dur).clamp(0.0, 1.0);
        Some((self.map_u(t), self.sign))
    }
}

/// Mouse button tracked by `PointerGestureDetector`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GestureButton {
    Left,
    Right,
    Middle,
}

/// Per-frame gesture edge events for a single mouse button.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonGestureEvents {
    /// Immediate press edge (never delayed waiting for double-click).
    pub clicked: bool,
    /// Second press edge within double-click time & distance tolerance.
    pub double_clicked: bool,
    /// Emitted once when held past `long_press_ms` without dragging.
    pub long_press_triggered: bool,
    /// Remains `true` from `long_press_triggered` until release.
    pub long_press_held: bool,
    /// Emitted on release if long-press had triggered.
    pub long_press_released: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct ButtonGestureState {
    is_down: bool,
    down_time_sec: f64,
    down_pos: [f32; 2],
    last_down_time_sec: Option<f64>,
    last_down_pos: [f32; 2],
    long_press_fired: bool,
    drag_cancelled: bool,
}

/// Pure OS-agnostic detector for immediate click, double-click, and long-press events.
#[derive(Debug, Clone, Copy, Default)]
pub struct PointerGestureDetector {
    left: ButtonGestureState,
    right: ButtonGestureState,
    middle: ButtonGestureState,
}

impl PointerGestureDetector {
    /// A drag stays latched until the corresponding button is released.
    pub fn dragging(&self) -> crate::ButtonMask {
        crate::ButtonMask {
            left: self.left.drag_cancelled,
            middle: self.middle.drag_cancelled,
            right: self.right.drag_cancelled,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update_button(
        &mut self,
        button: GestureButton,
        down: bool,
        pos: [f32; 2],
        now_sec: f64,
        cfg: &crate::GestureConfig,
        system_double_click_ms: Option<u32>,
    ) -> ButtonGestureEvents {
        let state = match button {
            GestureButton::Left => &mut self.left,
            GestureButton::Right => &mut self.right,
            GestureButton::Middle => &mut self.middle,
        };
        let mut out = ButtonGestureEvents::default();
        let tolerance = cfg.effective_drag_cancel_px();
        let dbl_window_sec = cfg.effective_double_click_ms(system_double_click_ms) as f64 / 1000.0;
        let long_sec = cfg.effective_long_press_ms() as f64 / 1000.0;

        let dist = |a: [f32; 2], b: [f32; 2]| -> f32 {
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            (dx * dx + dy * dy).sqrt()
        };

        if down && !state.is_down {
            // Immediate press edge.
            state.is_down = true;
            state.down_time_sec = now_sec;
            state.down_pos = pos;
            state.long_press_fired = false;
            state.drag_cancelled = false;
            out.clicked = true;

            // Check double-click against previous press edge; consume on hit so triple-click doesn't re-trigger.
            if let Some(prev_t) = state.last_down_time_sec {
                if now_sec >= prev_t
                    && (now_sec - prev_t) <= dbl_window_sec
                    && dist(pos, state.last_down_pos) <= tolerance
                {
                    out.double_clicked = true;
                    state.last_down_time_sec = None;
                } else {
                    state.last_down_time_sec = Some(now_sec);
                    state.last_down_pos = pos;
                }
            } else {
                state.last_down_time_sec = Some(now_sec);
                state.last_down_pos = pos;
            }
        } else if down && state.is_down {
            if !state.drag_cancelled && dist(pos, state.down_pos) > tolerance {
                state.drag_cancelled = true;
            }
            if !state.drag_cancelled
                && !state.long_press_fired
                && (now_sec - state.down_time_sec) >= long_sec
            {
                state.long_press_fired = true;
                out.long_press_triggered = true;
            }
            out.long_press_held = state.long_press_fired;
        } else if !down && state.is_down {
            if state.long_press_fired {
                out.long_press_released = true;
            }
            state.is_down = false;
            state.long_press_fired = false;
            state.drag_cancelled = false;
        }

        out
    }
}

#[cfg(test)]
#[path = "tests/motion_pack.rs"]
mod tests;

/// Localized transform and style delta applied to shapes matching a `PackShape::part` label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartSample {
    pub translate_x: f32,
    pub translate_y: f32,
    pub rotate_deg: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub opacity: f32,
    pub stroke_scale: f32,
    pub hue_shift_deg: f32,
}

impl Default for PartSample {
    fn default() -> Self {
        Self {
            translate_x: 0.0,
            translate_y: 0.0,
            rotate_deg: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            opacity: 1.0,
            stroke_scale: 1.0,
            hue_shift_deg: 0.0,
        }
    }
}

impl PartSample {
    /// Returns true when this sample leaves geometry and style unchanged.
    pub fn is_identity(&self) -> bool {
        self.translate_x.abs() < 1e-4
            && self.translate_y.abs() < 1e-4
            && self.rotate_deg.abs() < 1e-4
            && (self.scale_x - 1.0).abs() < 1e-4
            && (self.scale_y - 1.0).abs() < 1e-4
            && (self.opacity - 1.0).abs() < 1e-4
            && (self.stroke_scale - 1.0).abs() < 1e-4
            && self.hue_shift_deg.abs() < 1e-4
    }

    /// Combines another localized delta on top of `self`.
    pub fn combine(&mut self, other: Self) {
        self.translate_x += other.translate_x;
        self.translate_y += other.translate_y;
        self.rotate_deg += other.rotate_deg;
        self.scale_x *= other.scale_x;
        self.scale_y *= other.scale_y;
        self.opacity = (self.opacity * other.opacity).clamp(0.0, 1.0);
        self.stroke_scale = (self.stroke_scale * other.stroke_scale).clamp(0.0, 8.0);
        self.hue_shift_deg += other.hue_shift_deg;
    }

    /// Applies local scale, rotation, and translation to `point` around `pivot`.
    pub fn apply_point(&self, point: glam::Vec2, pivot: glam::Vec2) -> glam::Vec2 {
        let mut p = point - pivot;
        p.x *= self.scale_x;
        p.y *= self.scale_y;
        if self.rotate_deg.abs() > 1e-4 {
            let (s, c) = self.rotate_deg.to_radians().sin_cos();
            p = glam::Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c);
        }
        p + pivot + glam::Vec2::new(self.translate_x, self.translate_y)
    }
}

impl MotionDef {
    /// Samples the localized [`PartSample`] for `part` at normalized progress `u`.
    pub fn sample_part(&self, part: &str, u: f32) -> Option<PartSample> {
        let tracks = self.part_tracks.get(part)?;
        let mut out = PartSample::default();
        for (channel, track) in tracks {
            let value = track.sample_normalized(u);
            if !value.is_finite() {
                continue;
            }
            match channel {
                MotionChannel::TranslateAlong | MotionChannel::TranslateScreenX => {
                    out.translate_x += value;
                }
                MotionChannel::TranslateAcross | MotionChannel::TranslateScreenY => {
                    out.translate_y += value;
                }
                MotionChannel::RotateDeg => out.rotate_deg += value,
                MotionChannel::ScaleUniform => {
                    out.scale_x *= value;
                    out.scale_y *= value;
                }
                MotionChannel::ScaleAlong => out.scale_x *= value,
                MotionChannel::ScaleAcross => out.scale_y *= value,
                MotionChannel::Opacity => out.opacity = (out.opacity * value).clamp(0.0, 1.0),
                MotionChannel::StrokeScale => {
                    out.stroke_scale = (out.stroke_scale * value).clamp(0.0, 8.0);
                }
                MotionChannel::HueShiftDeg => out.hue_shift_deg += value,
                _ => {}
            }
        }
        Some(out)
    }

    /// Samples all configured `part_tracks` entries at normalized progress `u`.
    pub fn sample_all_parts(&self, u: f32) -> Vec<(String, PartSample)> {
        self.part_tracks
            .keys()
            .filter_map(|part| {
                let sample = self.sample_part(part, u)?;
                (!sample.is_identity()).then(|| (part.clone(), sample))
            })
            .collect()
    }
}
