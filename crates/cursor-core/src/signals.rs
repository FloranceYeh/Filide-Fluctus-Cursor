use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::ColorRef;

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
    pub fn text_value<'a>(&'a self, key: SignalKey) -> Option<&'a str> {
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
            Self::Gt { signal, value } => snapshot
                .numeric_value(*signal)
                .is_some_and(|v| v > *value),
            Self::Gte { signal, value } => snapshot
                .numeric_value(*signal)
                .is_some_and(|v| v >= *value),
            Self::Lt { signal, value } => snapshot
                .numeric_value(*signal)
                .is_some_and(|v| v < *value),
            Self::Lte { signal, value } => snapshot
                .numeric_value(*signal)
                .is_some_and(|v| v <= *value),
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

/// Mount property driven by a continuous [`SignalBinding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignalTarget {
    RotationDeg,
    Scale,
    Opacity,
    OffsetX,
    OffsetY,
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

/// Optional declarative system-signal behavior attached to an [`AttachmentDef`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AttachmentSignalConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<SignalCondition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<SignalBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SignalTextOverlay>,
}

impl AttachmentSignalConfig {
    #[must_use]
    pub fn interest(&self) -> SignalInterest {
        let mut out = self
            .when
            .as_ref()
            .map_or(SignalInterest::NONE, SignalCondition::interest);
        for binding in &self.bindings {
            out = out.union(binding.signal.interest());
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
            .is_none_or(|cond| cond.evaluate(snapshot))
    }

    #[must_use]
    pub fn evaluate_mount_delta(&self, snapshot: &SystemSignalSnapshot) -> MountSignalDelta {
        let mut delta = MountSignalDelta::default();
        for binding in &self.bindings {
            let Some(val) = binding.evaluate(snapshot) else {
                continue;
            };
            match binding.target {
                SignalTarget::RotationDeg => delta.rotation_deg += val,
                SignalTarget::Scale => delta.scale_mul *= val.max(0.05),
                SignalTarget::Opacity => delta.opacity_mul *= val.clamp(0.0, 1.0),
                SignalTarget::OffsetX => delta.offset.x += val,
                SignalTarget::OffsetY => delta.offset.y += val,
            }
        }
        delta
    }

    pub fn validate(&self, attachment_id: &str) -> Result<(), String> {
        if let Some(when) = &self.when {
            when.validate(attachment_id)?;
        }
        for binding in &self.bindings {
            binding.validate(attachment_id)?;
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
                    target: SignalTarget::RotationDeg,
                    in_range: [0.0, 1.0],
                    out_range: [0.0, 360.0],
                    clamp: true,
                },
                SignalBinding {
                    signal: SignalKey::BatteryPercent,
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
}
