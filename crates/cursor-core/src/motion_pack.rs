use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::MotionCurve;

/// Current `.ffmpack` format version.
pub const MOTION_PACK_FORMAT_VERSION: u32 = 1;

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
            return Err("parameter key cannot be empty".to_owned());
        }
        match &self.kind {
            ParamKind::Float { min, max, step, .. } => {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(format!("parameter '{}' has invalid bounds [{min}, {max}]", self.key));
                }
                if let Some(s) = step {
                    if !s.is_finite() || *s <= 0.0 {
                        return Err(format!("parameter '{}' has invalid step {s}", self.key));
                    }
                }
            }
            ParamKind::Enum { default, options } => {
                if options.is_empty() {
                    return Err(format!("enum parameter '{}' must declare at least one option", self.key));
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
    TranslateAlong,
    TranslateAcross,
    RotateDeg,
    BendTail,
    Opacity,
}

/// Keyframe curve bound to a single `MotionChannel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelTrack {
    /// Sorted `[u, value]` keyframes where `u` is normalized progress in `0.0..=1.0`.
    pub keys: Vec<[f32; 2]>,
    /// Optional `float` parameter key scaling deviation from neutral (`1.0` for scale/opacity, `0.0` otherwise).
    #[serde(default)]
    pub amount: Option<String>,
    /// Optional `bool` parameter key gating whether this track is active.
    #[serde(default)]
    pub when: Option<String>,
}

impl ChannelTrack {
    /// Linearly samples the track at normalized time `u` in `0.0..=1.0`.
    pub fn sample_normalized(&self, u: f32) -> f32 {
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
                return v0 + (v1 - v0) * k;
            }
        }
        self.keys.last().map_or(0.0, |k| k[1])
    }

    pub fn validate(&self, channel: MotionChannel) -> Result<(), String> {
        if self.keys.is_empty() {
            return Err(format!("channel '{channel:?}' must have at least one keyframe"));
        }
        let mut prev_u = -f32::INFINITY;
        for &[u, v] in &self.keys {
            if !u.is_finite() || !v.is_finite() || !(0.0..=1.0).contains(&u) {
                return Err(format!(
                    "channel '{channel:?}' has invalid keyframe [{u}, {v}]"
                ));
            }
            if u < prev_u {
                return Err(format!("channel '{channel:?}' keyframes must be sorted by time"));
            }
            prev_u = u;
        }
        Ok(())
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
    /// Optional built-in operator name for stateful/topological motions (e.g. `path_morph`, `anchored_drag`).
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub params: Vec<ParamSchema>,
    #[serde(default)]
    pub channels: BTreeMap<MotionChannel, ChannelTrack>,
}

/// Evaluated rig-local transform deltas produced by sampling a `MotionDef`'s channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSample {
    pub scale_along: f32,
    pub scale_across: f32,
    pub translate_along: f32,
    pub translate_across: f32,
    pub rotate_deg: f32,
    pub bend_tail: f32,
    pub opacity: f32,
}

impl Default for MotionSample {
    fn default() -> Self {
        Self {
            scale_along: 1.0,
            scale_across: 1.0,
            translate_along: 0.0,
            translate_across: 0.0,
            rotate_deg: 0.0,
            bend_tail: 0.0,
            opacity: 1.0,
        }
    }
}

impl MotionSample {
    /// Returns `true` when every channel is at its neutral identity value.
    pub fn is_neutral(&self) -> bool {
        (self.scale_along - 1.0).abs() < 1e-4
            && (self.scale_across - 1.0).abs() < 1e-4
            && self.translate_along.abs() < 1e-4
            && self.translate_across.abs() < 1e-4
            && self.rotate_deg.abs() < 1e-4
            && self.bend_tail.abs() < 1e-4
            && (self.opacity - 1.0).abs() < 1e-4
    }

    /// Composes two samples (multiplicative for scale/opacity, additive for offset/rotation/bend).
    pub fn combine(&self, other: &Self) -> Self {
        Self {
            scale_along: self.scale_along * other.scale_along,
            scale_across: self.scale_across * other.scale_across,
            translate_along: self.translate_along + other.translate_along,
            translate_across: self.translate_across + other.translate_across,
            rotate_deg: self.rotate_deg + other.rotate_deg,
            bend_tail: self.bend_tail + other.bend_tail,
            opacity: (self.opacity * other.opacity).clamp(0.0, 1.0),
        }
    }
}

impl MotionDef {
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
                (Some(ParamValue::Float(v)), ParamKind::Float { min, max, .. }) if v.is_finite() => {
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
    pub fn sample(
        &self,
        u: f32,
        resolved_params: &BTreeMap<String, ParamValue>,
    ) -> MotionSample {
        let mut out = MotionSample::default();
        let u = u.clamp(0.0, 1.0);
        for (channel, track) in &self.channels {
            if let Some(when_key) = &track.when {
                if matches!(resolved_params.get(when_key), Some(ParamValue::Bool(false))) {
                    continue;
                }
            }
            let raw = track.sample_normalized(u);
            let neutral = match channel {
                MotionChannel::ScaleAlong | MotionChannel::ScaleAcross | MotionChannel::Opacity => {
                    1.0
                }
                MotionChannel::TranslateAlong
                | MotionChannel::TranslateAcross
                | MotionChannel::RotateDeg
                | MotionChannel::BendTail => 0.0,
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
                MotionChannel::TranslateAlong => out.translate_along = value,
                MotionChannel::TranslateAcross => out.translate_across = value,
                MotionChannel::RotateDeg => out.rotate_deg = value,
                MotionChannel::BendTail => out.bend_tail = value,
                MotionChannel::Opacity => out.opacity = value.clamp(0.0, 1.0),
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
            return Err("motion id cannot be empty".to_owned());
        }
        if self.name.trim().is_empty() {
            return Err(format!("motion '{}' name cannot be empty", self.id));
        }
        if self.applies_to.is_empty() {
            return Err(format!("motion '{}' must declare applies_to", self.id));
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionPack {
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    pub name: String,
    #[serde(default = "default_motion_pack_version")]
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub motions: Vec<MotionDef>,
    #[serde(default)]
    pub presets: BTreeMap<String, EventBinding>,
}

fn default_format_version() -> u32 {
    MOTION_PACK_FORMAT_VERSION
}

fn default_motion_pack_version() -> String {
    "1.0.0".to_owned()
}

/// Embedded default motion pack JSON (`assets/packs/fluctus-motion.ffmpack`).
pub const BUILTIN_MOTION_PACK_JSON: &str =
    include_str!("../../../assets/packs/fluctus-motion.ffmpack");

impl MotionPack {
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
            return Err("motion pack name cannot be empty".to_owned());
        }
        let mut seen_ids = HashSet::new();
        for motion in &self.motions {
            motion.validate()?;
            if !seen_ids.insert(&motion.id) {
                return Err(format!("duplicate motion id '{}'", motion.id));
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
        for motion in pack.motions {
            let id = motion.id.clone();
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
    sign: f32,
    active: bool,
    hold: bool,
    holding: bool,
}

impl SlotPlayer {
    /// Starts (or restarts) a one-shot forward playback with optional direction `sign`.
    pub fn trigger(&mut self, duration_ms: u32, sign: f32) {
        self.trigger_with_hold(duration_ms, sign, false);
    }

    /// Starts (or restarts) playback; when `hold` is true, stays at `u = 1.0` until `release_hold()`.
    pub fn trigger_with_hold(&mut self, duration_ms: u32, sign: f32, hold: bool) {
        self.elapsed_sec = 0.0;
        self.duration_sec = (duration_ms.max(40) as f32) / 1000.0;
        self.sign = if sign < 0.0 { -1.0 } else { 1.0 };
        self.active = true;
        self.hold = hold;
        self.holding = false;
    }

    /// Releases a held animation back to idle (smoothly clearing hold state).
    pub fn release_hold(&mut self) {
        if self.hold {
            self.hold = false;
            self.holding = false;
            self.elapsed_sec = 0.0;
            self.active = false;
        }
    }

    /// Stops playback immediately and resets to idle.
    pub fn cancel(&mut self) {
        self.elapsed_sec = 0.0;
        self.active = false;
        self.hold = false;
        self.holding = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_holding(&self) -> bool {
        self.holding
    }

    pub fn sign(&self) -> f32 {
        self.sign
    }

    /// Advances playback by `dt` seconds. Returns `Some((u, sign))` while playing or held, `None` when settled.
    pub fn step(&mut self, dt: f32) -> Option<(f32, f32)> {
        if !self.active {
            return None;
        }
        self.elapsed_sec += dt.clamp(0.0, 0.05);
        let u = (self.elapsed_sec / self.duration_sec.max(0.04)).clamp(0.0, 1.0);
        if self.elapsed_sec >= self.duration_sec {
            if self.hold {
                self.holding = true;
                return Some((1.0, self.sign));
            }
            self.active = false;
            return None;
        }
        Some((u, self.sign))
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
mod tests {
    use super::*;

    const SAMPLE_PACK: &str = r#"{
        "format_version": 1,
        "name": "Demo Motion Pack",
        "motions": [
            {
                "id": "jelly-squash",
                "name": "果冻压扁",
                "applies_to": ["click", "switch"],
                "params": [
                    { "key": "amplitude", "type": "float", "label": "压扁幅度", "default": 1.0, "min": 0.2, "max": 2.0, "step": 0.05, "unit": "×" },
                    { "key": "preserve_area", "type": "bool", "label": "保持面积", "default": true },
                    { "key": "curve", "type": "curve", "label": "响应曲线", "default": "spring-snappy" }
                ],
                "channels": {
                    "scale_along": {
                        "keys": [[0.0, 1.0], [0.5, 0.8], [1.0, 1.0]],
                        "amount": "amplitude"
                    },
                    "scale_across": {
                        "keys": [[0.0, 1.0], [0.5, 1.15], [1.0, 1.0]],
                        "amount": "amplitude",
                        "when": "preserve_area"
                    }
                }
            }
        ],
        "presets": {
            "click_left": {
                "motion": "jelly-squash",
                "duration_ms": 160,
                "params": { "amplitude": 1.4 }
            }
        }
    }"#;

    #[test]
    #[allow(clippy::expect_used)]
    fn parses_filters_and_resolves_params() {
        let pack = MotionPack::from_json_str(SAMPLE_PACK).expect("valid motion pack");
        assert_eq!(pack.motions_for(MotionEventKind::Click).len(), 1);
        assert_eq!(pack.motions_for(MotionEventKind::Switch).len(), 1);
        assert_eq!(pack.motions_for(MotionEventKind::Move).len(), 0);

        let motion = &pack.motions[0];
        let preset = pack.presets.get("click_left").expect("preset exists");
        let resolved = motion.resolve_params(&preset.params);
        assert_eq!(resolved.get("amplitude"), Some(&ParamValue::Float(1.4)));
        assert_eq!(resolved.get("preserve_area"), Some(&ParamValue::Bool(true)));
        assert_eq!(
            resolved.get("curve"),
            Some(&ParamValue::Curve(MotionCurve::SpringSnappy))
        );

        let track = motion
            .channels
            .get(&MotionChannel::ScaleAlong)
            .expect("scale_along track");
        assert!((track.sample_normalized(0.0) - 1.0).abs() < 1e-5);
        assert!((track.sample_normalized(0.25) - 0.9).abs() < 1e-5);
        assert!((track.sample_normalized(0.5) - 0.8).abs() < 1e-5);
        assert!((track.sample_normalized(1.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn clamps_float_override_and_rejects_invalid_bounds() {
        let mut overrides = BTreeMap::new();
        overrides.insert("amplitude".to_owned(), ParamValue::Float(9.0));
        let pack = MotionPack::from_json_str(SAMPLE_PACK).unwrap();
        let resolved = pack.motions[0].resolve_params(&overrides);
        assert_eq!(resolved.get("amplitude"), Some(&ParamValue::Float(2.0)));

        let bad = r#"{
            "format_version": 1,
            "name": "Bad",
            "motions": [{
                "id": "bad",
                "name": "Bad",
                "applies_to": ["click"],
                "params": [{ "key": "x", "type": "float", "label": "X", "default": 1.0, "min": 5.0, "max": 2.0 }]
            }]
        }"#;
        assert!(MotionPack::from_json_str(bad).is_err());
    }

    #[test]
    fn builtin_fluctus_motion_pack_is_valid_and_complete() {
        let pack = MotionPack::builtin();
        assert_eq!(pack.name, "Fluctus Motion");
        assert_eq!(pack.motions_for(MotionEventKind::Move).len(), 4);
        assert_eq!(pack.motions_for(MotionEventKind::Switch).len(), 4);
        assert_eq!(pack.motions_for(MotionEventKind::Click).len(), 4);
        assert_eq!(pack.motions_for(MotionEventKind::Scroll).len(), 1);
        assert_eq!(pack.motions_for(MotionEventKind::Finder).len(), 1);
        assert_eq!(pack.motions_for(MotionEventKind::DoubleClick).len(), 1);
        assert_eq!(pack.motions_for(MotionEventKind::LongPress).len(), 1);
        assert_eq!(pack.presets.len(), 13);
        for binding in pack.presets.values() {
            assert!(
                pack.motions.iter().any(|m| m.id == binding.motion),
                "preset references missing motion '{}'",
                binding.motion
            );
        }
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn evaluator_scales_amounts_gates_when_and_registry_overrides() {
        let mut registry = MotionRegistry::with_builtin();
        assert_eq!(registry.motions_for(MotionEventKind::Click).len(), 4);

        let left = registry.preset("click_left").expect("click_left preset").clone();
        let s1 = registry.sample_binding(&left, 0.32).expect("sample ok");
        assert!((s1.scale_along - 0.86).abs() < 1e-4);
        assert!((s1.scale_across - 1.04).abs() < 1e-4);

        let mut doubled = left;
        doubled
            .params
            .insert("strength".to_owned(), ParamValue::Float(2.0));
        let s2 = registry.sample_binding(&doubled, 0.32).expect("sample ok");
        assert!((s2.scale_along - 0.72).abs() < 1e-4);
        assert!((s2.scale_across - 1.08).abs() < 1e-4);

        let rot_binding = EventBinding {
            motion: "rotate-tap".to_owned(),
            duration_ms: None,
            params: BTreeMap::new(),
        };
        let sr = registry.sample_binding(&rot_binding, 0.30).expect("rotate sample");
        assert!((sr.rotate_deg - 13.75).abs() < 1e-3);
        assert!((sr.scale_along - 0.93).abs() < 1e-4);

        // `when` bool gate disables `scale_across`
        let sample_pack = MotionPack::from_json_str(SAMPLE_PACK).expect("sample pack");
        registry.register_pack(sample_pack);
        let mut gated = EventBinding {
            motion: "jelly-squash".to_owned(),
            duration_ms: None,
            params: BTreeMap::new(),
        };
        gated
            .params
            .insert("preserve_area".to_owned(), ParamValue::Bool(false));
        let sg = registry.sample_binding(&gated, 0.5).expect("gated sample");
        assert!((sg.scale_along - 0.8).abs() < 1e-4);
        assert!((sg.scale_across - 1.0).abs() < 1e-4);

        // External pack can override an existing motion ID
        let override_pack = MotionPack::from_json_str(
            r#"{
                "format_version": 1,
                "name": "Override",
                "motions": [{
                    "id": "squeeze",
                    "name": "强力收缩",
                    "applies_to": ["click"],
                    "channels": { "scale_along": { "keys": [[0.0, 1.0], [0.5, 0.5], [1.0, 1.0]] } }
                }]
            }"#,
        )
        .expect("override pack");
        registry.register_pack(override_pack);
        assert_eq!(registry.get("squeeze").expect("squeeze").name, "强力收缩");
        assert_eq!(registry.motions_for(MotionEventKind::Click).len(), 5);
    }

    #[test]
    fn motion_sample_combine_and_neutral_check() {
        let neutral = MotionSample::default();
        assert!(neutral.is_neutral());
        let a = MotionSample {
            scale_along: 0.9,
            rotate_deg: 10.0,
            translate_along: 2.0,
            opacity: 0.8,
            ..Default::default()
        };
        let b = MotionSample {
            scale_along: 0.8,
            rotate_deg: -3.0,
            translate_across: -1.5,
            opacity: 0.5,
            ..Default::default()
        };
        let combined = a.combine(&b);
        assert!(!combined.is_neutral());
        assert!((combined.scale_along - 0.72).abs() < 1e-4);
        assert!((combined.rotate_deg - 7.0).abs() < 1e-4);
        assert!((combined.translate_along - 2.0).abs() < 1e-4);
        assert!((combined.translate_across + 1.5).abs() < 1e-4);
        assert!((combined.opacity - 0.4).abs() < 1e-4);
    }

    #[test]
    fn enabled_when_gates_and_validates() {
        let pack = MotionPack::builtin();
        let spinner = pack
            .motions
            .iter()
            .find(|m| m.id == "scroll-spinner")
            .expect("scroll-spinner exists");
        let max_deg = spinner
            .params
            .iter()
            .find(|p| p.key == "max_deg")
            .expect("max_deg param");
        let unwind = spinner
            .params
            .iter()
            .find(|p| p.key == "unwind_turns")
            .expect("unwind_turns param");

        // Default: unlimited=false, auto_return=true -> max_deg enabled, unwind disabled
        let defaults = spinner.resolve_params(&BTreeMap::new());
        assert!(max_deg.is_enabled(&defaults));
        assert!(!unwind.is_enabled(&defaults));

        // unlimited=true, auto_return=true -> max_deg disabled, unwind enabled
        let mut overrides = BTreeMap::new();
        overrides.insert("unlimited".to_owned(), ParamValue::Bool(true));
        let resolved = spinner.resolve_params(&overrides);
        assert!(!max_deg.is_enabled(&resolved));
        assert!(unwind.is_enabled(&resolved));

        // unlimited=true, auto_return=false -> both disabled
        overrides.insert("auto_return".to_owned(), ParamValue::Bool(false));
        let resolved = spinner.resolve_params(&overrides);
        assert!(!max_deg.is_enabled(&resolved));
        assert!(!unwind.is_enabled(&resolved));

        // Reject missing target, non-bool target, and self-reference
        let missing = r#"{
            "format_version": 1, "name": "Bad",
            "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
                "params": [{ "key": "a", "type": "float", "label": "A", "default": 1.0, "min": 0.0, "max": 2.0, "enabled_when": ["nope"] }]
            }]
        }"#;
        assert!(MotionPack::from_json_str(missing).is_err());

        let non_bool = r#"{
            "format_version": 1, "name": "Bad",
            "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
                "params": [
                    { "key": "a", "type": "float", "label": "A", "default": 1.0, "min": 0.0, "max": 2.0 },
                    { "key": "b", "type": "float", "label": "B", "default": 1.0, "min": 0.0, "max": 2.0, "enabled_when": ["a"] }
                ]
            }]
        }"#;
        assert!(MotionPack::from_json_str(non_bool).is_err());

        let self_ref = r#"{
            "format_version": 1, "name": "Bad",
            "motions": [{ "id": "m", "name": "M", "applies_to": ["click"],
                "params": [{ "key": "flag", "type": "bool", "label": "F", "default": true, "enabled_when": ["flag"] }]
            }]
        }"#;
        assert!(MotionPack::from_json_str(self_ref).is_err());
    }

    #[test]
    fn slot_player_advances_signs_and_settles() {
        let mut p = SlotPlayer::default();
        assert!(!p.is_active());
        assert_eq!(p.step(0.016), None);

        p.trigger(200, -1.0);
        assert!(p.is_active());
        let (u1, s1) = p.step(0.05).expect("playing");
        assert!((u1 - 0.25).abs() < 1e-4);
        assert_eq!(s1, -1.0);

        p.step(0.05);
        p.step(0.05);
        // Reaches duration_sec (0.20) -> settles cleanly
        assert_eq!(p.step(0.05), None);
        assert!(!p.is_active());
    }

    #[test]
    fn gesture_detector_double_click_and_long_press() {
        let mut det = PointerGestureDetector::default();
        let cfg = crate::GestureConfig {
            double_click_follow_system: false,
            double_click_ms: 400,
            long_press_ms: 350,
            drag_cancel_px: 6.0,
            ..Default::default()
        };

        // 1st click fires immediately without delay.
        let e1 = det.update_button(GestureButton::Left, true, [10.0, 10.0], 0.0, &cfg, None);
        assert!(e1.clicked);
        assert!(!e1.double_clicked);
        det.update_button(GestureButton::Left, false, [10.0, 10.0], 0.08, &cfg, None);

        // 2nd click within window and tolerance fires double-click and consumes pair.
        let e2 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.25, &cfg, None);
        assert!(e2.clicked);
        assert!(e2.double_clicked);
        det.update_button(GestureButton::Left, false, [12.0, 11.0], 0.30, &cfg, None);

        // 3rd rapid click does NOT fire a second double-click.
        let e3 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.42, &cfg, None);
        assert!(e3.clicked);
        assert!(!e3.double_clicked);

        // Hold past long_press_ms without dragging triggers long press, holds until release.
        let lp1 = det.update_button(GestureButton::Left, true, [12.0, 11.0], 0.80, &cfg, None);
        assert!(lp1.long_press_triggered);
        assert!(lp1.long_press_held);
        let lp_hold = det.update_button(GestureButton::Left, true, [13.0, 11.0], 1.10, &cfg, None);
        assert!(!lp_hold.long_press_triggered);
        assert!(lp_hold.long_press_held);
        let lp_rel = det.update_button(GestureButton::Left, false, [13.0, 11.0], 1.20, &cfg, None);
        assert!(lp_rel.long_press_released);

        // Dragging past tolerance cancels long press.
        det.update_button(GestureButton::Right, true, [0.0, 0.0], 2.0, &cfg, None);
        let drag = det.update_button(GestureButton::Right, true, [20.0, 0.0], 2.5, &cfg, None);
        assert!(!drag.long_press_triggered);
        assert!(!drag.long_press_held);
    }

    #[test]
    fn slot_player_hold_stays_at_end_until_released() {
        let mut p = SlotPlayer::default();
        p.trigger_with_hold(100, 1.0, true);
        let _ = p.step(0.05);
        assert!(p.is_active());
        assert!(!p.is_holding());
        let held = p.step(0.05).expect("should hold at 1.0");
        assert_eq!(held.0, 1.0);
        assert!(p.is_holding());
        p.release_hold();
        assert!(!p.is_active());
        assert!(!p.is_holding());
        assert!(p.step(0.01).is_none());
    }
}
