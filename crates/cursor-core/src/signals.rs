use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::{ColorRef, MotionSample, OverlayChannel, OverlayPathSpec, OverlayShape, PartSample};

/// Bitmask-style struct indicating which system signal categories are actively needed.
/// Used to lazily poll OS APIs only for signals referenced by enabled attachments.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SignalInterest {
    pub time: bool,
    pub battery: bool,
    pub perf: bool,
    pub ime: bool,
}

impl SignalInterest {
    pub const NONE: Self = Self {
        time: false,
        battery: false,
        perf: false,
        ime: false,
    };

    pub const ALL: Self = Self {
        time: true,
        battery: true,
        perf: true,
        ime: true,
    };

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self {
            time: self.time || other.time,
            battery: self.battery || other.battery,
            perf: self.perf || other.perf,
            ime: self.ime || other.ime,
        }
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        !self.time && !self.battery && !self.perf && !self.ime
    }
}

/// Local wall-clock time snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimeSignal {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
}

impl TimeSignal {
    /// Hour hand progress across a 12-hour dial in `[0.0, 1.0)`.
    #[must_use]
    pub fn hour_12_frac(self) -> f32 {
        let h = f32::from(self.hour % 12);
        let m = f32::from(self.minute);
        let s = f32::from(self.second);
        (h + m / 60.0 + s / 3600.0) / 12.0
    }

    /// Minute hand progress across a 60-minute dial in `[0.0, 1.0)`.
    #[must_use]
    pub fn minute_frac(self) -> f32 {
        (f32::from(self.minute) + f32::from(self.second) / 60.0) / 60.0
    }

    /// Discrete second hand progress in `[0.0, 1.0)`.
    #[must_use]
    pub fn second_frac(self) -> f32 {
        f32::from(self.second % 60) / 60.0
    }

    /// Smooth second hand progress including milliseconds in `[0.0, 1.0)`.
    #[must_use]
    pub fn second_smooth_frac(self) -> f32 {
        (f32::from(self.second % 60) + f32::from(self.millis.min(999)) / 1000.0) / 60.0
    }

    #[must_use]
    pub fn format_hh_mm(self) -> String {
        format!("{:02}:{:02}", self.hour.min(23), self.minute.min(59))
    }

    #[must_use]
    pub fn format_hh_mm_ss(self) -> String {
        format!(
            "{:02}:{:02}:{:02}",
            self.hour.min(23),
            self.minute.min(59),
            self.second.min(59)
        )
    }
}

/// Battery telemetry snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BatterySignal {
    pub present: bool,
    /// Normalized charge level in `[0.0, 1.0]`.
    pub percent: f32,
    pub charging: bool,
}

impl BatterySignal {
    #[must_use]
    pub fn percent_u8(self) -> u8 {
        (self.percent.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

/// CPU and memory utilization snapshot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerfSignal {
    /// Total CPU usage in `[0.0, 1.0]`.
    pub cpu: f32,
    /// Physical memory usage in `[0.0, 1.0]`.
    pub mem: f32,
}

impl PerfSignal {
    #[must_use]
    pub fn cpu_u8(self) -> u8 {
        (self.cpu.clamp(0.0, 1.0) * 100.0).round() as u8
    }

    #[must_use]
    pub fn mem_u8(self) -> u8 {
        (self.mem.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

/// Input method conversion mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImeMode {
    #[default]
    Unknown,
    Native,
    Ascii,
}

impl ImeMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Native => "native",
            Self::Ascii => "ascii",
        }
    }
}

/// Input method language & state snapshot (fixed-size so snapshot stays `Copy`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImeSignal {
    lang_buf: [u8; 8],
    lang_len: u8,
    pub mode: ImeMode,
    pub caps_lock: bool,
}

impl ImeSignal {
    #[must_use]
    pub fn new(lang: &str, mode: ImeMode, caps_lock: bool) -> Self {
        let mut sig = Self {
            lang_buf: [0; 8],
            lang_len: 0,
            mode,
            caps_lock,
        };
        sig.set_lang(lang);
        sig
    }

    pub fn set_lang(&mut self, lang: &str) {
        let bytes = lang.trim().to_ascii_lowercase();
        let raw = bytes.as_bytes();
        let len = raw.len().min(self.lang_buf.len());
        self.lang_buf = [0; 8];
        self.lang_buf[..len].copy_from_slice(&raw[..len]);
        self.lang_len = len as u8;
    }

    #[must_use]
    pub fn lang(&self) -> &str {
        std::str::from_utf8(&self.lang_buf[..usize::from(self.lang_len)]).unwrap_or("")
    }

    /// Short display badge suited for cursor attachment pills (e.g. `"中"`, `"EN"`, `"CAPS"`).
    #[must_use]
    pub fn badge(&self) -> &'static str {
        if self.caps_lock {
            return "A";
        }
        match self.mode {
            ImeMode::Ascii => "EN",
            ImeMode::Native => match self.lang() {
                "zh" | "zh-cn" | "zh-tw" | "zh-hk" => "中",
                "ja" => "あ",
                "ko" => "한",
                _ => "中",
            },
            ImeMode::Unknown => match self.lang() {
                "zh" | "zh-cn" | "zh-tw" | "zh-hk" => "中",
                "en" | "en-us" | "en-gb" => "EN",
                "ja" => "あ",
                "ko" => "한",
                _ => "?",
            },
        }
    }
}

/// Complete read-only system signal snapshot passed into the renderer each frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SystemSignalSnapshot {
    pub time: TimeSignal,
    pub battery: BatterySignal,
    pub perf: PerfSignal,
    pub ime: ImeSignal,
}

impl SystemSignalSnapshot {
    /// Returns `true` if any signal category enabled in `interest` changed meaningfully.
    #[must_use]
    pub fn changed_for(&self, prev: &Self, interest: SignalInterest) -> bool {
        if interest.time && self.time != prev.time {
            return true;
        }
        if interest.battery
            && (self.battery.present != prev.battery.present
                || self.battery.charging != prev.battery.charging
                || (self.battery.percent - prev.battery.percent).abs() >= 0.005)
        {
            return true;
        }
        if interest.perf
            && ((self.perf.cpu - prev.perf.cpu).abs() >= 0.005
                || (self.perf.mem - prev.perf.mem).abs() >= 0.005)
        {
            return true;
        }
        if interest.ime && self.ime != prev.ime {
            return true;
        }
        false
    }

    #[must_use]
    pub fn numeric_value(&self, key: SignalKey) -> Option<f32> {
        match key {
            SignalKey::TimeHour12 => Some(self.time.hour_12_frac()),
            SignalKey::TimeMinute => Some(self.time.minute_frac()),
            SignalKey::TimeSecond => Some(self.time.second_frac()),
            SignalKey::TimeSecondSmooth => Some(self.time.second_smooth_frac()),
            SignalKey::BatteryPercent => self.battery.present.then_some(self.battery.percent),
            SignalKey::BatteryCharging => Some(if self.battery.charging { 1.0 } else { 0.0 }),
            SignalKey::BatteryPresent => Some(if self.battery.present { 1.0 } else { 0.0 }),
            SignalKey::PerfCpu => Some(self.perf.cpu),
            SignalKey::PerfMem => Some(self.perf.mem),
            SignalKey::ImeCapsLock => Some(if self.ime.caps_lock { 1.0 } else { 0.0 }),
            SignalKey::ImeMode | SignalKey::ImeLang => None,
        }
    }

    #[must_use]
    pub fn bool_value(&self, key: SignalKey) -> Option<bool> {
        match key {
            SignalKey::BatteryCharging => Some(self.battery.charging),
            SignalKey::BatteryPresent => Some(self.battery.present),
            SignalKey::ImeCapsLock => Some(self.ime.caps_lock),
            _ => None,
        }
    }

    #[must_use]
    pub fn text_value(&self, key: SignalKey) -> Option<&str> {
        match key {
            SignalKey::ImeMode => Some(self.ime.mode.as_str()),
            SignalKey::ImeLang => Some(self.ime.lang()),
            _ => None,
        }
    }
}

/// Typed identifier for supported system signals inside `.ffapack` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SignalKey {
    #[serde(rename = "time.hour_12")]
    TimeHour12,
    #[serde(rename = "time.minute")]
    TimeMinute,
    #[serde(rename = "time.second")]
    TimeSecond,
    #[serde(rename = "time.second_smooth")]
    TimeSecondSmooth,
    #[serde(rename = "battery.percent")]
    BatteryPercent,
    #[serde(rename = "battery.charging")]
    BatteryCharging,
    #[serde(rename = "battery.present")]
    BatteryPresent,
    #[serde(rename = "perf.cpu")]
    PerfCpu,
    #[serde(rename = "perf.mem")]
    PerfMem,
    #[serde(rename = "ime.mode")]
    ImeMode,
    #[serde(rename = "ime.lang")]
    ImeLang,
    #[serde(rename = "ime.caps_lock")]
    ImeCapsLock,
}

impl SignalKey {
    #[must_use]
    pub const fn interest(self) -> SignalInterest {
        match self {
            Self::TimeHour12 | Self::TimeMinute | Self::TimeSecond | Self::TimeSecondSmooth => {
                SignalInterest {
                    time: true,
                    ..SignalInterest::NONE
                }
            }
            Self::BatteryPercent | Self::BatteryCharging | Self::BatteryPresent => SignalInterest {
                battery: true,
                ..SignalInterest::NONE
            },
            Self::PerfCpu | Self::PerfMem => SignalInterest {
                perf: true,
                ..SignalInterest::NONE
            },
            Self::ImeMode | Self::ImeLang | Self::ImeCapsLock => SignalInterest {
                ime: true,
                ..SignalInterest::NONE
            },
        }
    }
}

/// Literal value used inside equality checks of [`SignalCondition`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SignalValue {
    Bool(bool),
    Number(f32),
    Text(String),
}

/// Declarative visibility condition for an attachment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SignalCondition {
    Eq {
        signal: SignalKey,
        value: SignalValue,
    },
    Neq {
        signal: SignalKey,
        value: SignalValue,
    },
    Gt {
        signal: SignalKey,
        value: f32,
    },
    Gte {
        signal: SignalKey,
        value: f32,
    },
    Lt {
        signal: SignalKey,
        value: f32,
    },
    Lte {
        signal: SignalKey,
        value: f32,
    },
    And {
        rules: Vec<SignalCondition>,
    },
    Or {
        rules: Vec<SignalCondition>,
    },
}

impl SignalCondition {
    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        match self {
            Self::Eq { signal, .. }
            | Self::Neq { signal, .. }
            | Self::Gt { signal, .. }
            | Self::Gte { signal, .. }
            | Self::Lt { signal, .. }
            | Self::Lte { signal, .. } => signal.interest(),
            Self::And { rules } | Self::Or { rules } => rules
                .iter()
                .fold(SignalInterest::NONE, |acc, r| acc.union(r.interest())),
        }
    }

    #[must_use]
    pub fn evaluate(&self, snapshot: &SystemSignalSnapshot) -> bool {
        match self {
            Self::Eq { signal, value } => matches_eq(snapshot, *signal, value),
            Self::Neq { signal, value } => !matches_eq(snapshot, *signal, value),
            Self::Gt { signal, value } => {
                snapshot.numeric_value(*signal).is_some_and(|v| v > *value)
            }
            Self::Gte { signal, value } => {
                snapshot.numeric_value(*signal).is_some_and(|v| v >= *value)
            }
            Self::Lt { signal, value } => {
                snapshot.numeric_value(*signal).is_some_and(|v| v < *value)
            }
            Self::Lte { signal, value } => {
                snapshot.numeric_value(*signal).is_some_and(|v| v <= *value)
            }
            Self::And { rules } => rules.iter().all(|r| r.evaluate(snapshot)),
            Self::Or { rules } => rules.iter().any(|r| r.evaluate(snapshot)),
        }
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        match self {
            Self::Gt { value, .. }
            | Self::Gte { value, .. }
            | Self::Lt { value, .. }
            | Self::Lte { value, .. }
            | Self::Eq {
                value: SignalValue::Number(value),
                ..
            }
            | Self::Neq {
                value: SignalValue::Number(value),
                ..
            } => {
                if !value.is_finite() {
                    return Err(format!(
                        "attachment '{attachment_id}' signal condition number must be finite"
                    ));
                }
            }
            Self::And { rules } | Self::Or { rules } => {
                if rules.is_empty() {
                    return Err(format!(
                        "attachment '{attachment_id}' compound signal condition must not be empty"
                    ));
                }
                for rule in rules {
                    rule.validate(attachment_id)?;
                }
            }
            Self::Eq { .. } | Self::Neq { .. } => {}
        }
        Ok(())
    }
}

fn matches_eq(snapshot: &SystemSignalSnapshot, key: SignalKey, expected: &SignalValue) -> bool {
    match expected {
        SignalValue::Bool(b) => snapshot.bool_value(key) == Some(*b),
        SignalValue::Number(n) => snapshot
            .numeric_value(key)
            .is_some_and(|v| (v - *n).abs() <= 1e-4),
        SignalValue::Text(t) => snapshot
            .text_value(key)
            .is_some_and(|v| v.eq_ignore_ascii_case(t)),
    }
}

/// Mount, part, or motion-sample channel driven by a continuous [`SignalBinding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalTarget {
    RotationDeg,
    Scale,
    ScaleX,
    ScaleY,
    Opacity,
    OffsetX,
    OffsetY,
    StrokeScale,
    HueShiftDeg,
    Shear,
    TwistDeg,
    WaveAmplitude,
    WaveFrequency,
    BendTail,
}

fn default_in_range() -> [f32; 2] {
    [0.0, 1.0]
}

fn default_clamp() -> bool {
    true
}

/// Linear channel mapping from a numeric signal to an attachment mount delta.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalBinding {
    pub signal: SignalKey,
    pub target: SignalTarget,
    /// Optional `PackShape::part` name. When set, drives that shape around its own pivot
    /// instead of transforming the whole attachment mount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    #[serde(default = "default_in_range")]
    pub in_range: [f32; 2],
    pub out_range: [f32; 2],
    #[serde(default = "default_clamp")]
    pub clamp: bool,
}

impl SignalBinding {
    #[must_use]
    pub fn evaluate(&self, snapshot: &SystemSignalSnapshot) -> Option<f32> {
        let raw = snapshot.numeric_value(self.signal)?;
        let span = self.in_range[1] - self.in_range[0];
        if span.abs() <= 1e-6 {
            return None;
        }
        let mut t = (raw - self.in_range[0]) / span;
        if self.clamp {
            t = t.clamp(0.0, 1.0);
        }
        Some(self.out_range[0] + t * (self.out_range[1] - self.out_range[0]))
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if let Some(part) = &self.part {
            if part.trim().is_empty() {
                return Err(format!(
                    "attachment '{attachment_id}' signal binding part name must not be empty"
                ));
            }
        }
        if !self.in_range.iter().all(|v| v.is_finite())
            || !self.out_range.iter().all(|v| v.is_finite())
        {
            return Err(format!(
                "attachment '{attachment_id}' signal binding ranges must be finite"
            ));
        }
        if (self.in_range[1] - self.in_range[0]).abs() <= 1e-6 {
            return Err(format!(
                "attachment '{attachment_id}' signal binding in_range must have non-zero span"
            ));
        }
        Ok(())
    }
}

fn default_text_size() -> f32 {
    8.0
}

fn default_text_color() -> ColorRef {
    ColorRef::Rgb([0xFF, 0xFF, 0xFF])
}

fn default_padding() -> f32 {
    2.5
}

fn default_radius() -> f32 {
    3.0
}

/// Cached dynamic text pill overlay rendered on top of an attachment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalTextOverlay {
    /// Template supporting tokens like `{time.HH:MM}`, `{time.HH:MM:SS}`, `{battery.percent}`,
    /// `{perf.cpu}`, `{perf.mem}`, `{ime.badge}`, `{ime.lang}`, `{ime.mode}`.
    pub template: String,
    #[serde(default)]
    pub offset: [f32; 2],
    #[serde(default = "default_text_size")]
    pub size: f32,
    #[serde(default = "default_text_color")]
    pub color: ColorRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_color: Option<ColorRef>,
    #[serde(default = "default_padding")]
    pub padding: f32,
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(default)]
    pub bold: bool,
}

impl SignalTextOverlay {
    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        let mut out = SignalInterest::NONE;
        if self.template.contains("{time.") {
            out.time = true;
        }
        if self.template.contains("{battery.") {
            out.battery = true;
        }
        if self.template.contains("{perf.") {
            out.perf = true;
        }
        if self.template.contains("{ime.") {
            out.ime = true;
        }
        out
    }

    #[must_use]
    pub fn resolve_text(&self, snapshot: &SystemSignalSnapshot) -> String {
        let mut s = self.template.clone();
        if s.contains("{time.") {
            s = s
                .replace("{time.HH:MM:SS}", &snapshot.time.format_hh_mm_ss())
                .replace("{time.HH:MM}", &snapshot.time.format_hh_mm())
                .replace("{time.HH}", &format!("{:02}", snapshot.time.hour.min(23)))
                .replace("{time.MM}", &format!("{:02}", snapshot.time.minute.min(59)))
                .replace("{time.SS}", &format!("{:02}", snapshot.time.second.min(59)));
        }
        if s.contains("{battery.") {
            let pct = if snapshot.battery.present {
                snapshot.battery.percent_u8().to_string()
            } else {
                "--".to_owned()
            };
            s = s.replace("{battery.percent}", &pct);
        }
        if s.contains("{perf.") {
            s = s
                .replace("{perf.cpu}", &snapshot.perf.cpu_u8().to_string())
                .replace("{perf.mem}", &snapshot.perf.mem_u8().to_string());
        }
        if s.contains("{ime.") {
            s = s
                .replace("{ime.badge}", snapshot.ime.badge())
                .replace("{ime.lang}", &snapshot.ime.lang().to_ascii_uppercase())
                .replace("{ime.mode}", snapshot.ime.mode.as_str());
        }
        s
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if self.template.trim().is_empty() {
            return Err(format!(
                "attachment '{attachment_id}' signal text template must not be empty"
            ));
        }
        if !self.size.is_finite() || self.size <= 0.0 || self.size > 48.0 {
            return Err(format!(
                "attachment '{attachment_id}' signal text size must be within (0.0, 48.0]"
            ));
        }
        if !self.offset.iter().all(|v| v.is_finite()) {
            return Err(format!(
                "attachment '{attachment_id}' signal text offset must be finite"
            ));
        }
        if !self.padding.is_finite() || self.padding < 0.0 || self.padding > 24.0 {
            return Err(format!(
                "attachment '{attachment_id}' signal text padding must be within [0.0, 24.0]"
            ));
        }
        if !self.radius.is_finite() || self.radius < 0.0 || self.radius > 24.0 {
            return Err(format!(
                "attachment '{attachment_id}' signal text radius must be within [0.0, 24.0]"
            ));
        }
        Ok(())
    }
}

/// Per-part visibility rule inside a single multi-part attachment (e.g. charging bolt inside a battery HUD).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartSignalRule {
    pub part: String,
    pub when: SignalCondition,
}

impl PartSignalRule {
    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if self.part.trim().is_empty() {
            return Err(format!(
                "attachment '{attachment_id}' part_rule part name must not be empty"
            ));
        }
        self.when.validate(attachment_id)
    }
}

/// Conditional text/style override evaluated in order inside a single attachment
/// (e.g. switching one IME badge between `A` / `EN` / `中` and background colors).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalStateVariant {
    pub when: SignalCondition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SignalTextOverlay>,
}

impl SignalStateVariant {
    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        let mut out = self.when.interest();
        if let Some(text) = &self.text {
            out = out.union(text.interest());
        }
        out
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        self.when.validate(attachment_id)?;
        if let Some(text) = &self.text {
            text.validate(attachment_id)?;
        }
        Ok(())
    }
}

/// Optional declarative system-signal behavior attached to an [`AttachmentDef`].
/// Linear binding from a system signal to any V3 [`OverlayChannel`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalOverlayBinding {
    pub channel: OverlayChannel,
    pub signal: SignalKey,
    #[serde(default = "default_in_range")]
    pub in_range: [f32; 2],
    pub out_range: [f32; 2],
    #[serde(default = "default_clamp")]
    pub clamp: bool,
}

impl SignalOverlayBinding {
    #[must_use]
    pub fn evaluate(&self, snapshot: &SystemSignalSnapshot) -> Option<f32> {
        let raw = snapshot.numeric_value(self.signal)?;
        let span = self.in_range[1] - self.in_range[0];
        if span.abs() <= 1e-6 {
            return None;
        }
        let mut t = (raw - self.in_range[0]) / span;
        if self.clamp {
            t = t.clamp(0.0, 1.0);
        }
        Some(self.out_range[0] + t * (self.out_range[1] - self.out_range[0]))
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if !self.in_range.iter().all(|v| v.is_finite())
            || !self.out_range.iter().all(|v| v.is_finite())
        {
            return Err(format!(
                "attachment '{attachment_id}' overlay binding ranges must be finite"
            ));
        }
        if (self.in_range[1] - self.in_range[0]).abs() <= 1e-6 {
            return Err(format!(
                "attachment '{attachment_id}' overlay binding in_range must have non-zero span"
            ));
        }
        Ok(())
    }
}

/// Signal-driven V3 [`OverlayPathSpec`] (supports wavy circular progress rings, arcs, and lines).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalOverlaySpec {
    #[serde(flatten)]
    pub spec: OverlayPathSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<SignalCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<SignalOverlayBinding>,
    /// Optional continuous wave-phase scrolling speed in radians/second.
    #[serde(default)]
    pub wave_phase_speed: f32,
}

impl SignalOverlaySpec {
    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        let mut out = self
            .when
            .as_ref()
            .map_or(SignalInterest::NONE, SignalCondition::interest);
        for binding in &self.bindings {
            out = out.union(binding.signal.interest());
        }
        if self.wave_phase_speed.abs() > 1e-5 {
            out.time = true;
        }
        out
    }

    #[must_use]
    pub fn is_visible(&self, snapshot: &SystemSignalSnapshot) -> bool {
        self.when
            .as_ref()
            .map_or(true, |cond| cond.evaluate(snapshot))
    }

    /// Applies signal bindings and optional continuous wave flow to produce `(spec, progress, opacity)`.
    #[must_use]
    pub fn evaluate_overlay(
        &self,
        snapshot: &SystemSignalSnapshot,
        time_sec: f64,
    ) -> (OverlayPathSpec, f32, f32) {
        let mut spec = self.spec.clone();
        let mut progress = 1.0f32;
        let mut opacity = 1.0f32;

        if self.wave_phase_speed.abs() > 1e-5 {
            if let Some(wave) = spec.wave.as_mut() {
                wave.phase += (time_sec as f32) * self.wave_phase_speed;
            }
        }

        for binding in &self.bindings {
            let Some(val) = binding.evaluate(snapshot) else {
                continue;
            };
            match binding.channel {
                OverlayChannel::Progress => progress = val.clamp(0.0, 1.0),
                OverlayChannel::Opacity => opacity = (opacity * val).clamp(0.0, 1.0),
                OverlayChannel::TrackOpacity => spec.track_opacity = val.clamp(0.0, 1.0),
                OverlayChannel::StrokeScale => {
                    spec.stroke_width = (spec.stroke_width * val.max(0.05)).max(0.1);
                }
                OverlayChannel::TrimStart => spec.trim_start = val.clamp(0.0, 1.0),
                OverlayChannel::TrimEnd => spec.trim_end = val.clamp(0.0, 1.0),
                OverlayChannel::TranslateX => spec.transform.translate[0] += val,
                OverlayChannel::TranslateY => spec.transform.translate[1] += val,
                OverlayChannel::RotateDeg => spec.transform.rotate_deg += val,
                OverlayChannel::Scale => {
                    spec.transform.scale = (spec.transform.scale * val).max(0.05)
                }
                OverlayChannel::HueShiftDeg => {
                    let base = spec.color.unwrap_or([255, 255, 255]);
                    spec.color = Some(shift_rgb_hue(base, val));
                }
                OverlayChannel::Radius => {
                    if let OverlayShape::Arc { radius, .. } = &mut spec.shape {
                        *radius = val.max(0.5);
                    }
                }
                OverlayChannel::StartDeg => {
                    if let OverlayShape::Arc { start_deg, .. } = &mut spec.shape {
                        *start_deg = val;
                    }
                }
                OverlayChannel::SweepDeg => {
                    if let OverlayShape::Arc { sweep_deg, .. } = &mut spec.shape {
                        *sweep_deg = val;
                    }
                }
                OverlayChannel::SquashY => {
                    if let OverlayShape::Arc { squash_y, .. } = &mut spec.shape {
                        *squash_y = val.max(0.05);
                    }
                }
                OverlayChannel::TiltDeg => {
                    if let OverlayShape::Arc { tilt_deg, .. } = &mut spec.shape {
                        *tilt_deg = val;
                    }
                }
                OverlayChannel::FromX => {
                    if let OverlayShape::Line { from, .. } = &mut spec.shape {
                        from[0] = val;
                    }
                }
                OverlayChannel::FromY => {
                    if let OverlayShape::Line { from, .. } = &mut spec.shape {
                        from[1] = val;
                    }
                }
                OverlayChannel::ToX => {
                    if let OverlayShape::Line { to, .. } = &mut spec.shape {
                        to[0] = val;
                    }
                }
                OverlayChannel::ToY => {
                    if let OverlayShape::Line { to, .. } = &mut spec.shape {
                        to[1] = val;
                    }
                }
                OverlayChannel::WaveBase => {
                    if let Some(wave) = spec.wave.as_mut() {
                        wave.base = val;
                    }
                }
                OverlayChannel::WaveAmplitude => {
                    if let Some(wave) = spec.wave.as_mut() {
                        wave.amplitude = val;
                    }
                }
                OverlayChannel::WaveFrequency => {
                    if let Some(wave) = spec.wave.as_mut() {
                        wave.frequency = val;
                    }
                }
                OverlayChannel::WavePhase => {
                    if let Some(wave) = spec.wave.as_mut() {
                        wave.phase = val;
                    }
                }
                OverlayChannel::WaveDecay => {
                    if let Some(wave) = spec.wave.as_mut() {
                        wave.decay = val;
                    }
                }
            }
        }
        (spec, progress, opacity)
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        self.spec
            .validate()
            .map_err(|e| format!("attachment '{attachment_id}' overlay invalid: {e}"))?;
        if !self.wave_phase_speed.is_finite() {
            return Err(format!(
                "attachment '{attachment_id}' overlay wave_phase_speed must be finite"
            ));
        }
        if let Some(when) = &self.when {
            when.validate(attachment_id)?;
        }
        for binding in &self.bindings {
            binding.validate(attachment_id)?;
        }
        Ok(())
    }
}

fn shift_rgb_hue(rgb: [u8; 3], deg: f32) -> [u8; 3] {
    if !deg.is_finite() || deg.abs() <= 1e-4 {
        return rgb;
    }
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta <= 1e-5 {
        return rgb;
    }
    let mut h = if (max - r).abs() <= 1e-5 {
        ((g - b) / delta).rem_euclid(6.0)
    } else if (max - g).abs() <= 1e-5 {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    h = (h * 60.0 + deg).rem_euclid(360.0) / 60.0;
    let s = if max > 1e-5 { delta / max } else { 0.0 };
    let v = max;
    let c = v * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match h.floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [
        ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AttachmentSignalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<SignalCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<SignalBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_rules: Vec<PartSignalRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<SignalStateVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<SignalOverlaySpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SignalTextOverlay>,
}

impl AttachmentSignalConfig {
    #[must_use]
    pub fn has_text(&self) -> bool {
        self.text.is_some() || self.variants.iter().any(|v| v.text.is_some())
    }

    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        let mut out = self
            .when
            .as_ref()
            .map_or(SignalInterest::NONE, SignalCondition::interest);
        for binding in &self.bindings {
            out = out.union(binding.signal.interest());
        }
        for rule in &self.part_rules {
            out = out.union(rule.when.interest());
        }
        for variant in &self.variants {
            out = out.union(variant.interest());
        }
        for overlay in &self.overlays {
            out = out.union(overlay.interest());
        }
        if let Some(text) = &self.text {
            out = out.union(text.interest());
        }
        out
    }

    #[must_use]
    pub fn is_visible(&self, snapshot: &SystemSignalSnapshot) -> bool {
        self.when
            .as_ref()
            .map_or(true, |cond| cond.evaluate(snapshot))
    }

    /// Resolves the active text pill overlay: first matching `variant` with `text`,
    /// falling back to the base `self.text`.
    #[must_use]
    pub fn resolve_text_overlay(
        &self,
        snapshot: &SystemSignalSnapshot,
    ) -> Option<&SignalTextOverlay> {
        for variant in &self.variants {
            if variant.when.evaluate(snapshot) {
                if let Some(text) = &variant.text {
                    return Some(text);
                }
            }
        }
        self.text.as_ref()
    }

    /// Evaluates mount-level bindings (`part.is_none()`) applied to the entire attachment.
    #[must_use]
    pub fn evaluate_mount_delta(&self, snapshot: &SystemSignalSnapshot) -> MountSignalDelta {
        let mut delta = MountSignalDelta::default();
        for binding in &self.bindings {
            if binding.part.is_some() {
                continue;
            }
            let Some(val) = binding.evaluate(snapshot) else {
                continue;
            };
            match binding.target {
                SignalTarget::RotationDeg => delta.rotation_deg += val,
                SignalTarget::Scale => delta.scale_mul *= val.max(0.05),
                SignalTarget::Opacity => delta.opacity_mul *= val.clamp(0.0, 1.0),
                SignalTarget::OffsetX => delta.offset.x += val,
                SignalTarget::OffsetY => delta.offset.y += val,
                // Non-mount channels are routed through evaluate_motion_sample().
                SignalTarget::ScaleX
                | SignalTarget::ScaleY
                | SignalTarget::StrokeScale
                | SignalTarget::HueShiftDeg
                | SignalTarget::Shear
                | SignalTarget::TwistDeg
                | SignalTarget::WaveAmplitude
                | SignalTarget::WaveFrequency
                | SignalTarget::BendTail => {}
            }
        }
        delta
    }

    /// Evaluates per-part bindings (`part.is_some()`) and `part_rules` into `PartSample` entries.
    #[must_use]
    pub fn evaluate_part_samples(
        &self,
        snapshot: &SystemSignalSnapshot,
    ) -> Vec<(String, PartSample)> {
        let mut samples: Vec<(String, PartSample)> = Vec::new();
        let get_or_insert = |list: &mut Vec<(String, PartSample)>, name: &str| -> usize {
            if let Some(idx) = list.iter().position(|(n, _)| n == name) {
                idx
            } else {
                list.push((name.to_owned(), PartSample::default()));
                list.len() - 1
            }
        };

        for rule in &self.part_rules {
            let idx = get_or_insert(&mut samples, &rule.part);
            if !rule.when.evaluate(snapshot) {
                samples[idx].1.opacity = 0.0;
            }
        }

        for binding in &self.bindings {
            let Some(part_name) = binding.part.as_deref() else {
                continue;
            };
            let Some(val) = binding.evaluate(snapshot) else {
                continue;
            };
            let idx = get_or_insert(&mut samples, part_name);
            let s = &mut samples[idx].1;
            match binding.target {
                SignalTarget::RotationDeg => s.rotate_deg += val,
                SignalTarget::Scale => {
                    let f = val.max(0.05);
                    s.scale_x *= f;
                    s.scale_y *= f;
                }
                SignalTarget::ScaleX => s.scale_x *= val.max(0.05),
                SignalTarget::ScaleY => s.scale_y *= val.max(0.05),
                SignalTarget::Opacity => s.opacity *= val.clamp(0.0, 1.0),
                SignalTarget::OffsetX => s.translate_x += val,
                SignalTarget::OffsetY => s.translate_y += val,
                SignalTarget::StrokeScale => s.stroke_scale *= val.max(0.05),
                SignalTarget::HueShiftDeg => s.hue_shift_deg += val,
                // Whole-attachment deformation channels are routed through evaluate_motion_sample().
                SignalTarget::Shear
                | SignalTarget::TwistDeg
                | SignalTarget::WaveAmplitude
                | SignalTarget::WaveFrequency
                | SignalTarget::BendTail => {}
            }
        }

        samples
    }

    /// Evaluates whole-attachment deformation & appearance bindings (`part.is_none()`)
    /// into a [`MotionSample`] merged into the attachment's render transform.
    #[must_use]
    pub fn evaluate_motion_sample(&self, snapshot: &SystemSignalSnapshot) -> MotionSample {
        let mut m = MotionSample::default();
        for binding in &self.bindings {
            if binding.part.is_some() {
                continue;
            }
            let Some(val) = binding.evaluate(snapshot) else {
                continue;
            };
            match binding.target {
                SignalTarget::ScaleX => m.scale_across *= val.max(0.05),
                SignalTarget::ScaleY => m.scale_along *= val.max(0.05),
                SignalTarget::StrokeScale => m.stroke_scale *= val.max(0.05),
                SignalTarget::HueShiftDeg => m.hue_shift_deg += val,
                SignalTarget::Shear => m.shear += val,
                SignalTarget::TwistDeg => m.twist_deg += val,
                SignalTarget::WaveAmplitude => m.wave_amplitude += val,
                SignalTarget::WaveFrequency => m.wave_frequency += val,
                SignalTarget::BendTail => m.bend_tail += val,
                SignalTarget::RotationDeg
                | SignalTarget::Scale
                | SignalTarget::Opacity
                | SignalTarget::OffsetX
                | SignalTarget::OffsetY => {}
            }
        }
        m
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if let Some(when) = &self.when {
            when.validate(attachment_id)?;
        }
        for binding in &self.bindings {
            binding.validate(attachment_id)?;
        }
        for rule in &self.part_rules {
            rule.validate(attachment_id)?;
        }
        for variant in &self.variants {
            variant.validate(attachment_id)?;
        }
        for overlay in &self.overlays {
            overlay.validate(attachment_id)?;
        }
        if let Some(text) = &self.text {
            text.validate(attachment_id)?;
        }
        Ok(())
    }
}

/// Additive/multiplicative mount transform delta computed from [`AttachmentSignalConfig`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MountSignalDelta {
    pub rotation_deg: f32,
    pub scale_mul: f32,
    pub opacity_mul: f32,
    pub offset: Vec2,
}

impl Default for MountSignalDelta {
    fn default() -> Self {
        Self {
            rotation_deg: 0.0,
            scale_mul: 1.0,
            opacity_mul: 1.0,
            offset: Vec2::ZERO,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn sample_snapshot() -> SystemSignalSnapshot {
        SystemSignalSnapshot {
            time: TimeSignal {
                hour: 14,
                minute: 30,
                second: 15,
                millis: 500,
            },
            battery: BatterySignal {
                present: true,
                percent: 0.85,
                charging: true,
            },
            perf: PerfSignal {
                cpu: 0.42,
                mem: 0.68,
            },
            ime: ImeSignal::new("zh", ImeMode::Native, false),
        }
    }

    #[test]
    fn condition_and_interest_evaluation() {
        let snap = sample_snapshot();
        let cond = SignalCondition::And {
            rules: vec![
                SignalCondition::Eq {
                    signal: SignalKey::ImeMode,
                    value: SignalValue::Text("native".to_owned()),
                },
                SignalCondition::Gte {
                    signal: SignalKey::BatteryPercent,
                    value: 0.5,
                },
            ],
        };
        assert_eq!(
            cond.interest(),
            SignalInterest {
                ime: true,
                battery: true,
                ..SignalInterest::NONE
            }
        );
        assert!(cond.evaluate(&snap));

        let low_batt = SignalCondition::And {
            rules: vec![
                SignalCondition::Eq {
                    signal: SignalKey::BatteryPresent,
                    value: SignalValue::Bool(true),
                },
                SignalCondition::Lt {
                    signal: SignalKey::BatteryPercent,
                    value: 0.2,
                },
            ],
        };
        assert!(!low_batt.evaluate(&snap));
    }

    #[test]
    fn continuous_binding_maps_clock_hands_and_scale() {
        let snap = sample_snapshot();
        let cfg = AttachmentSignalConfig {
            bindings: vec![
                SignalBinding {
                    signal: SignalKey::TimeMinute,
                    part: None,
                    target: SignalTarget::RotationDeg,
                    in_range: [0.0, 1.0],
                    out_range: [0.0, 360.0],
                    clamp: true,
                },
                SignalBinding {
                    signal: SignalKey::BatteryPercent,
                    part: None,
                    target: SignalTarget::Scale,
                    in_range: [0.0, 1.0],
                    out_range: [0.5, 1.5],
                    clamp: true,
                },
            ],
            ..Default::default()
        };
        let delta = cfg.evaluate_mount_delta(&snap);
        assert!((delta.rotation_deg - 181.5).abs() < 0.01);
        assert!((delta.scale_mul - 1.35).abs() < 0.01);
    }

    #[test]
    fn text_overlay_templates_resolve_cleanly() {
        let snap = sample_snapshot();
        let text = SignalTextOverlay {
            template: "{time.HH:MM} {battery.percent}% C{perf.cpu}% {ime.badge}".to_owned(),
            offset: [0.0, 0.0],
            size: 8.0,
            color: default_text_color(),
            bg_color: None,
            padding: 2.0,
            radius: 3.0,
            bold: false,
        };
        assert_eq!(text.interest(), SignalInterest::ALL);
        assert_eq!(text.resolve_text(&snap), "14:30 85% C42% 中");

        let mut no_batt = snap;
        no_batt.battery.present = false;
        no_batt.ime = ImeSignal::new("en", ImeMode::Ascii, false);
        assert_eq!(text.resolve_text(&no_batt), "14:30 --% C42% EN");
    }

    #[test]
    fn changed_for_respects_interest_mask() {
        let a = sample_snapshot();
        let mut b = a;
        b.time.second = 16;
        assert!(!b.changed_for(
            &a,
            SignalInterest {
                battery: true,
                ..SignalInterest::NONE
            }
        ));
        assert!(b.changed_for(
            &a,
            SignalInterest {
                time: true,
                ..SignalInterest::NONE
            }
        ));
    }

    #[test]
    fn single_attachment_drives_clock_hands_battery_parts_and_ime_variants() {
        let mut snap = sample_snapshot();
        let clock_cfg = AttachmentSignalConfig {
            bindings: vec![
                SignalBinding {
                    signal: SignalKey::TimeHour12,
                    part: Some("hour_hand".to_owned()),
                    target: SignalTarget::RotationDeg,
                    in_range: [0.0, 1.0],
                    out_range: [0.0, 360.0],
                    clamp: true,
                },
                SignalBinding {
                    signal: SignalKey::TimeMinute,
                    part: Some("minute_hand".to_owned()),
                    target: SignalTarget::RotationDeg,
                    in_range: [0.0, 1.0],
                    out_range: [0.0, 360.0],
                    clamp: true,
                },
            ],
            part_rules: vec![PartSignalRule {
                part: "charging_bolt".to_owned(),
                when: SignalCondition::Eq {
                    signal: SignalKey::BatteryCharging,
                    value: SignalValue::Bool(true),
                },
            }],
            ..Default::default()
        };
        // Mount delta stays neutral because bindings target individual parts
        assert_eq!(clock_cfg.evaluate_mount_delta(&snap).rotation_deg, 0.0);
        let parts = clock_cfg.evaluate_part_samples(&snap);
        let hour = parts.iter().find(|(n, _)| n == "hour_hand").unwrap().1;
        let minute = parts.iter().find(|(n, _)| n == "minute_hand").unwrap().1;
        let bolt = parts.iter().find(|(n, _)| n == "charging_bolt").unwrap().1;
        assert!((hour.rotate_deg - 75.125).abs() < 0.05);
        assert!((minute.rotate_deg - 181.5).abs() < 0.05);
        assert_eq!(bolt.opacity, 1.0);

        snap.battery.charging = false;
        let parts2 = clock_cfg.evaluate_part_samples(&snap);
        let bolt2 = parts2.iter().find(|(n, _)| n == "charging_bolt").unwrap().1;
        assert_eq!(bolt2.opacity, 0.0);

        // Single IME badge switches text & color via variants
        let ime_cfg = AttachmentSignalConfig {
            variants: vec![
                SignalStateVariant {
                    when: SignalCondition::Eq {
                        signal: SignalKey::ImeCapsLock,
                        value: SignalValue::Bool(true),
                    },
                    text: Some(SignalTextOverlay {
                        template: "A".to_owned(),
                        offset: [0.0, 0.0],
                        size: 7.0,
                        color: ColorRef::Rgb([255, 255, 255]),
                        bg_color: Some(ColorRef::Rgb([217, 119, 6])),
                        padding: 2.0,
                        radius: 3.0,
                        bold: true,
                    }),
                },
                SignalStateVariant {
                    when: SignalCondition::Eq {
                        signal: SignalKey::ImeMode,
                        value: SignalValue::Text("ascii".to_owned()),
                    },
                    text: Some(SignalTextOverlay {
                        template: "EN".to_owned(),
                        offset: [0.0, 0.0],
                        size: 6.5,
                        color: ColorRef::Rgb([255, 255, 255]),
                        bg_color: Some(ColorRef::Rgb([71, 85, 105])),
                        padding: 2.0,
                        radius: 3.0,
                        bold: true,
                    }),
                },
            ],
            text: Some(SignalTextOverlay {
                template: "{ime.badge}".to_owned(),
                offset: [0.0, 0.0],
                size: 7.5,
                color: ColorRef::Rgb([255, 255, 255]),
                bg_color: Some(ColorRef::Rgb([103, 80, 164])),
                padding: 2.0,
                radius: 3.0,
                bold: true,
            }),
            ..Default::default()
        };
        assert_eq!(
            ime_cfg
                .resolve_text_overlay(&snap)
                .unwrap()
                .resolve_text(&snap),
            "中"
        );
        snap.ime = ImeSignal::new("en", ImeMode::Ascii, false);
        assert_eq!(
            ime_cfg
                .resolve_text_overlay(&snap)
                .unwrap()
                .resolve_text(&snap),
            "EN"
        );
        snap.ime = ImeSignal::new("zh", ImeMode::Native, true);
        assert_eq!(
            ime_cfg
                .resolve_text_overlay(&snap)
                .unwrap()
                .resolve_text(&snap),
            "A"
        );
    }
}
