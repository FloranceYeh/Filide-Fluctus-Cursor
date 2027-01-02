use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{EasingFn, ParamValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    ZhCn,
    En,
    #[default]
    PtBr,
}

impl Language {
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
            Self::PtBr => "pt-BR",
        }
    }

    pub const fn short_label(self) -> &'static str {
        match self {
            Self::ZhCn => "中",
            Self::En => "EN",
            Self::PtBr => "PT-BR",
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::ZhCn => Self::PtBr,
            Self::En => Self::ZhCn,
            Self::PtBr => Self::En,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeVariant {
    #[default]
    Light,
    Dark,
}

/// Deformation style applied while the pointer is moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionStyle {
    /// Hotspot stays locked; tail trails behind with anti-collapse drag.
    #[default]
    AnchoredDrag,
    /// Stronger spine bend and slight velocity stretch for an elastic feel.
    ElasticBend,
    /// Crisp, subtle rigid-body tilt aligned to movement direction.
    GlideTilt,
    /// Rotates the cursor around its hotspot to point along the movement vector.
    FollowHeading,
    /// Disable moving deformation (keeps exact static vector shape).
    Off,
}

impl MotionStyle {
    /// Maps this preset to its built-in `.ffmpack` motion ID (`None` for `Off`).
    pub fn motion_id(self) -> Option<&'static str> {
        match self {
            Self::AnchoredDrag => Some("anchored-drag"),
            Self::ElasticBend => Some("elastic-bend"),
            Self::GlideTilt => Some("glide-tilt"),
            Self::FollowHeading => Some("follow-heading"),
            Self::Off => None,
        }
    }
}

/// Response curve preset selectable for both moving inertia and click feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MotionCurve {
    Linear,
    #[default]
    EaseOutCubic,
    EaseInOutQuad,
    SpringSnappy,
    SpringBouncy,
}

impl MotionCurve {
    pub const ALL: [Self; 5] = [
        Self::Linear,
        Self::EaseOutCubic,
        Self::EaseInOutQuad,
        Self::SpringSnappy,
        Self::SpringBouncy,
    ];

    /// Maps the curve preset to an analytical `EasingFn`.
    pub fn easing(self) -> EasingFn {
        match self {
            Self::Linear => EasingFn::Linear,
            Self::EaseOutCubic => EasingFn::EaseOutCubic,
            Self::EaseInOutQuad => EasingFn::EaseInOutQuad,
            Self::SpringSnappy => EasingFn::Spring {
                omega: 14.0,
                damping: 0.78,
            },
            Self::SpringBouncy => EasingFn::Spring {
                omega: 16.0,
                damping: 0.45,
            },
        }
    }

    /// Maps the curve preset to `(omega_scale, damping_ratio)` for real-time springs.
    pub fn spring_tuning(self) -> (f32, f32) {
        match self {
            Self::Linear => (0.85, 1.0),
            Self::EaseOutCubic => (1.0, 0.88),
            Self::EaseInOutQuad => (0.9, 0.76),
            Self::SpringSnappy => (1.22, 0.62),
            Self::SpringBouncy => (1.3, 0.38),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ButtonAction {
    #[default]
    Primary,
    Squeeze,
    Secondary,
    RotateTap,
    None,
}

impl ButtonAction {
    pub const ALL: [Self; 5] = [
        Self::Primary,
        Self::Squeeze,
        Self::Secondary,
        Self::RotateTap,
        Self::None,
    ];

    /// Maps this action to its built-in `.ffmpack` motion ID (`None` for `None`).
    pub fn motion_id(self) -> Option<&'static str> {
        match self {
            Self::Primary => Some("primary-press"),
            Self::Squeeze => Some("squeeze"),
            Self::Secondary => Some("secondary-wing"),
            Self::RotateTap => Some("rotate-tap"),
            Self::None => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InertiaConfig {
    pub enabled: bool,
    pub style: MotionStyle,
    pub curve: MotionCurve,
    pub strength: f32,
    pub response_speed: f32,
    pub max_drag_px: f32,
    pub heading_hold: bool,
}

impl Default for InertiaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: MotionStyle::AnchoredDrag,
            curve: MotionCurve::EaseOutCubic,
            strength: 1.0,
            response_speed: 22.0,
            max_drag_px: 12.0,
            heading_hold: false,
        }
    }
}

fn default_button_strength() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_gesture_double_click_ms() -> u32 {
    450
}

fn default_gesture_long_press_ms() -> u32 {
    450
}

fn default_gesture_drag_cancel_px() -> f32 {
    6.0
}

/// Configurable thresholds and per-button hold modes for double-click and long-press gestures.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GestureConfig {
    /// Use the OS double-click interval when available (falls back to `double_click_ms`).
    #[serde(default = "default_true")]
    pub double_click_follow_system: bool,
    /// Custom double-click window in milliseconds (`150..=1000`).
    #[serde(default = "default_gesture_double_click_ms")]
    pub double_click_ms: u32,
    /// Hold duration before long-press fires in milliseconds (`200..=1500`).
    #[serde(default = "default_gesture_long_press_ms")]
    pub long_press_ms: u32,
    /// Pointer travel tolerance in logical pixels before canceling long-press or double-click (`2.0..=32.0`).
    #[serde(default = "default_gesture_drag_cancel_px")]
    pub drag_cancel_px: f32,
    /// Per-button double-click animation switches (disabled by default).
    #[serde(default)]
    pub double_click_enabled_left: bool,
    #[serde(default)]
    pub double_click_enabled_right: bool,
    #[serde(default)]
    pub double_click_enabled_middle: bool,
    /// Per-button long-press animation switches (disabled by default).
    #[serde(default)]
    pub long_press_enabled_left: bool,
    pub long_press_enabled_right: bool,
    pub long_press_enabled_middle: bool,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            double_click_follow_system: true,
            double_click_ms: default_gesture_double_click_ms(),
            long_press_ms: default_gesture_long_press_ms(),
            drag_cancel_px: default_gesture_drag_cancel_px(),
            double_click_enabled_left: false,
            double_click_enabled_right: false,
            double_click_enabled_middle: false,
            long_press_enabled_left: false,
            long_press_enabled_right: false,
            long_press_enabled_middle: false,
        }
    }
}

impl GestureConfig {
    pub fn effective_double_click_ms(&self, system_double_click_ms: Option<u32>) -> u32 {
        let raw = if self.double_click_follow_system {
            system_double_click_ms.unwrap_or(self.double_click_ms)
        } else {
            self.double_click_ms
        };
        raw.clamp(150, 1000)
    }

    pub fn effective_long_press_ms(&self) -> u32 {
        self.long_press_ms.clamp(200, 1500)
    }

    pub fn effective_drag_cancel_px(&self) -> f32 {
        self.drag_cancel_px.clamp(2.0, 32.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClickFeedbackConfig {
    pub left: ButtonAction,
    pub middle: ButtonAction,
    pub right: ButtonAction,
    pub left_curve: MotionCurve,
    pub middle_curve: MotionCurve,
    pub right_curve: MotionCurve,
    #[serde(default = "default_button_strength")]
    pub left_strength: f32,
    #[serde(default = "default_button_strength")]
    pub middle_strength: f32,
    #[serde(default = "default_button_strength")]
    pub right_strength: f32,
    pub rebound_energy: f32,
}

impl Default for ClickFeedbackConfig {
    fn default() -> Self {
        Self {
            left: ButtonAction::Primary,
            middle: ButtonAction::Squeeze,
            right: ButtonAction::Secondary,
            left_curve: MotionCurve::SpringSnappy,
            middle_curve: MotionCurve::EaseOutCubic,
            right_curve: MotionCurve::SpringBouncy,
            left_strength: 1.0,
            middle_strength: 1.0,
            right_strength: 1.0,
            rebound_energy: 1.0,
        }
    }
}

fn default_finder_sensitivity() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FinderConfig {
    pub enabled: bool,
    pub max_scale: f32,
    /// Trigger sensitivity multiplier (`0.5` = harder, `2.0` = easier).
    #[serde(default = "default_finder_sensitivity")]
    pub sensitivity: f32,
    pub window_ms: u64,
    pub required_reversals: usize,
}

impl Default for FinderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_scale: 4.0,
            sensitivity: 1.0,
            window_ms: 560,
            required_reversals: 4,
        }
    }
}

/// Style used when morphing between different `CursorKind` shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransitionStyle {
    /// GSAP MorphSVG-style seamless vector contour interpolation between icons.
    #[default]
    PathMorph,
    /// Compresses and rebounds strictly along the cursor's spine axis.
    AxialSquash,
    /// Compresses and rebounds perpendicular to the cursor's spine axis.
    PerpSquash,
    /// Quick shrink-and-pop cross transition.
    ScalePop,
    /// Instant swap with no transition animation.
    Off,
}

impl TransitionStyle {
    pub fn from_motion_id(id: &str) -> Option<Self> {
        match id {
            "path-morph" => Some(Self::PathMorph),
            "axial-squash" => Some(Self::AxialSquash),
            "perp-squash" => Some(Self::PerpSquash),
            "scale-pop" => Some(Self::ScalePop),
            _ => None,
        }
    }

    /// Maps this preset to its built-in `.ffmpack` motion ID (`None` for `Off`).
    pub fn motion_id(self) -> Option<&'static str> {
        match self {
            Self::PathMorph => Some("path-morph"),
            Self::AxialSquash => Some("axial-squash"),
            Self::PerpSquash => Some("perp-squash"),
            Self::ScalePop => Some("scale-pop"),
            Self::Off => None,
        }
    }
}

/// Placement of the cursor visual center during a shape switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransitionCenterMode {
    #[default]
    Hotspot,
    Synchronized,
    AfterMorph,
}

fn deserialize_transition_center_mode<'de, D>(
    deserializer: D,
) -> Result<TransitionCenterMode, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Mode(TransitionCenterMode),
        Legacy(bool),
    }
    Ok(match Value::deserialize(deserializer)? {
        Value::Mode(mode) => mode,
        Value::Legacy(true) => TransitionCenterMode::AfterMorph,
        Value::Legacy(false) => TransitionCenterMode::Hotspot,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TransitionConfig {
    pub enabled: bool,
    pub style: TransitionStyle,
    pub curve: MotionCurve,
    pub duration_ms: u32,
    #[serde(
        alias = "morph_by_center",
        deserialize_with = "deserialize_transition_center_mode"
    )]
    pub center_mode: TransitionCenterMode,
    /// Additional time after the shape phase. Zero snaps directly to the new hotspot.
    pub hotspot_return_ms: u32,
}

impl TransitionConfig {
    pub const DURATION_RANGE: std::ops::RangeInclusive<u32> = 60..=500;
    pub const RETURN_RANGE: std::ops::RangeInclusive<u32> = 0..=450;

    pub fn shape_duration_ms(&self) -> u32 {
        self.duration_ms
            .clamp(*Self::DURATION_RANGE.start(), *Self::DURATION_RANGE.end())
    }

    pub fn return_duration_ms(&self) -> u32 {
        if self.center_mode == TransitionCenterMode::AfterMorph {
            self.hotspot_return_ms.min(*Self::RETURN_RANGE.end())
        } else {
            0
        }
    }

    /// Fit the spring's first peak (snappy) or second peak (bouncy) to the full
    /// contour duration. Both endpoints then have zero velocity and exact geometry.
    pub fn contour_progress(&self, t: f32) -> f32 {
        let easing = self.curve.easing();
        let EasingFn::Spring { omega, damping } = easing else {
            return easing.sample(t);
        };
        let half_cycles = if self.curve == MotionCurve::SpringBouncy {
            3.0
        } else {
            1.0
        };
        let end = half_cycles * std::f32::consts::PI / (omega * (1.0 - damping * damping).sqrt());
        easing.sample(t.clamp(0.0, 1.0) * end) / easing.sample(end)
    }
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            style: TransitionStyle::PathMorph,
            curve: MotionCurve::SpringSnappy,
            duration_ms: 220,
            center_mode: TransitionCenterMode::Hotspot,
            hotspot_return_ms: 80,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrollAnimConfig {
    pub enabled: bool,
    pub curve: MotionCurve,
    /// Rotation impulse in degrees per standard wheel notch (`120`).
    pub step_deg: f32,
    /// Maximum accumulated CW/CCW tilt angle in degrees.
    pub max_deg: f32,
    /// Swap clockwise / counter-clockwise direction.
    pub invert: bool,
    /// Automatically relax back to 0 degrees after scrolling stops.
    pub auto_return: bool,
    /// Allow unbounded multi-turn wheel rotation instead of clamping to `max_deg`.
    pub unlimited: bool,
    /// When returning from multi-turn spins, unwind all turns backward instead of taking the shortest arc.
    pub unwind_turns: bool,
}

impl Default for ScrollAnimConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            curve: MotionCurve::SpringSnappy,
            step_deg: 20.0,
            max_deg: 48.0,
            invert: false,
            auto_return: true,
            unlimited: false,
            unwind_turns: true,
        }
    }
}

/// Automatic compatibility behavior when a remote control session (injected mouse
/// input such as Sunshine / UU Remote / ToDesk / Parsec / RustDesk, or Windows RDP)
/// is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteControlCompat {
    /// Never override capture exclusion or display mode for remote sessions.
    Off,
    /// Temporarily lift `WDA_EXCLUDEFROMCAPTURE` so remote viewers see the dynamic overlay.
    #[default]
    AllowCapture,
    /// Yield to visible static cursors (`StaticFallback`) for low-latency client-side rendering.
    StaticCursor,
}

impl RemoteControlCompat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::AllowCapture => "allow-capture",
            Self::StaticCursor => "static-cursor",
        }
    }
}

/// User-configurable global shortcuts (empty string disables the binding).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Toggle overlay animation pause/resume (default: `"Ctrl+Alt+M"`).
    pub toggle_pause: String,
    /// Capture the current OS cursor silhouette into `custom-fingerprints.json`.
    pub capture_fingerprint: String,
    /// Capture the current macOS cursor shape into the user mapping list.
    pub capture_cursor: String,
    /// Toggle `WDA_EXCLUDEFROMCAPTURE` (hide dynamic overlay from screenshots/screen capture).
    pub toggle_exclude_from_capture: String,
    /// Open or focus the settings GUI window (empty string disables the binding).
    pub open_gui: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            toggle_pause: "Ctrl+Alt+M".to_owned(),
            capture_fingerprint: String::new(),
            capture_cursor: "Ctrl+Alt+C".to_owned(),
            toggle_exclude_from_capture: String::new(),
            open_gui: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub pack_path: Option<String>,
    /// Optional external `.ffmpack` motion pack path overlaid onto the built-in pack (legacy single-pack field).
    #[serde(default)]
    pub motion_pack_path: Option<String>,
    /// Ordered list of enabled external `.ffcpack` cursor pack paths (later overrides earlier).
    #[serde(default)]
    pub enabled_cursor_packs: Vec<String>,
    /// Ordered list of enabled external `.ffmpack` motion pack paths (later overrides earlier).
    #[serde(default)]
    pub enabled_motion_packs: Vec<String>,
    /// Ordered list of enabled external `.ffapack` attachment asset pack paths.
    #[serde(default)]
    pub enabled_attachment_packs: Vec<String>,
    /// Reusable named attachment profiles (each can hold multiple attachments and motion bindings).
    #[serde(default)]
    pub attachment_profiles: Vec<crate::AttachmentProfile>,
    /// Target key (`"default"`, `CursorKind`, or `"fp:<hash>"`) -> `AttachmentProfile::id`.
    /// Empty string `""` explicitly disables attachments for that target.
    #[serde(default)]
    pub attachment_assignments: BTreeMap<String, String>,
    /// Unified transition toggle when switching between different attachment profiles.
    #[serde(default)]
    pub attachment_switch_enabled: bool,
    /// Optional `.ffmpack` motion ID used when switching between attachment profiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_switch_motion: Option<String>,
    /// Selected motion ID per event or context slot (`"move"`, `"switch"`, `"click_left"`, `"click_middle"`, `"click_right"`, `"scroll"`).
    #[serde(default)]
    pub motion_bindings: BTreeMap<String, String>,
    /// Per-motion parameter overrides keyed by `motion_id -> param_key -> ParamValue`.
    #[serde(default)]
    pub motion_param_overrides: BTreeMap<String, BTreeMap<String, ParamValue>>,
    #[serde(default)]
    pub language: Language,
    pub theme: ThemeVariant,
    pub cursor_seed_color: [u8; 3],
    /// Keep the last custom RGB even while the Extra comet follows the theme.
    pub custom_comet_trail: bool,
    pub comet_trail_color: [u8; 3],
    pub cursor_size_scale: f32,
    /// Incremented each time the user explicitly clicks the "sync static cursor" button.
    pub static_sync_revision: u64,
    pub hide_native_cursor: bool,
    pub shell_cursor_fallback: bool,
    /// Extra window class names that should always fall back to the native cursor.
    #[serde(default)]
    pub extra_protected_shell_classes: Vec<String>,
    /// Built-in protected shell window class names explicitly allowed to keep animations.
    #[serde(default)]
    pub disabled_protected_shell_classes: Vec<String>,
    /// Smoothly straighten the 4 resize arrows (`Ew/Ns/Nwse/Nesw`) back to upright even if hold/no-auto-return is enabled.
    pub resize_auto_upright: bool,
    /// Smoothly straighten the text I-beam cursor back to upright.
    pub text_auto_upright: bool,
    pub yield_on_fullscreen: bool,
    pub yield_on_elevated: bool,
    pub launch_on_startup: bool,
    /// Hide the system tray / menu-bar icon while keeping the background runtime running.
    #[serde(default)]
    pub hide_tray_icon: bool,
    #[serde(default = "default_true")]
    pub associate_ffcpack: bool,
    #[serde(default = "default_true")]
    pub associate_ffmpack: bool,
    #[serde(default = "default_true")]
    pub associate_ffapack: bool,
    /// Exclude the overlay window from screenshots and screen recordings via
    /// Win32 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`.
    #[serde(default)]
    pub exclude_from_capture: bool,
    /// Automatic compatibility mode when remote control input or an RDP session is active.
    /// `None` denotes a legacy config predating this field: legacy configs that already enabled
    /// `exclude_from_capture` preserve strict exclusion (`Off`), while others default to `AllowCapture`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_control_compat: Option<RemoteControlCompat>,
    /// Enable per-shape background pixel inversion for `.ffcpack` paths tagged with `invert`
    /// on supported backends (currently Windows).
    #[serde(default)]
    pub invert_cursor_paths: bool,
    /// Maximum path/background luma difference that triggers inversion (255 = always).
    pub invert_cursor_threshold: u8,
    /// Persisted custom settings window logical size `[width, height]` (`None` uses default `1000×720`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gui_window_size: Option<[f32; 2]>,
    /// Automatically check GitHub Releases for newer stable versions when opening settings.
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Release tag explicitly ignored by the user (e.g. `"v1.7.0"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_update_version: Option<String>,
    /// Render the cursor into a lazily allocated 2x supersampled buffer and box-downsample
    /// the cursor bounding box back to 1x to smooth edges on white backgrounds and fractional DPI.
    #[serde(default)]
    pub supersample_2x: bool,
    /// None denotes a legacy manual-cap configuration, including 144 Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_display_refresh: Option<bool>,
    pub max_fps: u32,
    pub idle_sleep_after_ms: u64,
    #[serde(default = "default_context_idle_after_sec")]
    pub context_idle_after_sec: f32,
    pub inertia: InertiaConfig,
    pub click_feedback: ClickFeedbackConfig,
    #[serde(default)]
    pub gestures: GestureConfig,
    pub finder: FinderConfig,
    pub transition: TransitionConfig,
    pub scroll: ScrollAnimConfig,
    pub hotkeys: HotkeyConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 2,
            pack_path: None,
            motion_pack_path: None,
            enabled_cursor_packs: Vec::new(),
            enabled_motion_packs: Vec::new(),
            enabled_attachment_packs: Vec::new(),
            attachment_profiles: Vec::new(),
            attachment_assignments: BTreeMap::new(),
            attachment_switch_enabled: false,
            attachment_switch_motion: None,
            motion_bindings: BTreeMap::new(),
            motion_param_overrides: BTreeMap::new(),
            language: Language::PtBr,
            theme: ThemeVariant::Light,
            cursor_seed_color: [5, 150, 105],
            custom_comet_trail: false,
            comet_trail_color: [5, 150, 105],
            cursor_size_scale: 1.0,
            static_sync_revision: 0,
            hide_native_cursor: true,
            shell_cursor_fallback: true,
            extra_protected_shell_classes: Vec::new(),
            disabled_protected_shell_classes: Vec::new(),
            resize_auto_upright: true,
            text_auto_upright: true,
            yield_on_fullscreen: true,
            yield_on_elevated: true,
            launch_on_startup: false,
            hide_tray_icon: false,
            associate_ffcpack: true,
            associate_ffmpack: true,
            associate_ffapack: true,
            exclude_from_capture: false,
            remote_control_compat: Some(RemoteControlCompat::AllowCapture),
            invert_cursor_paths: false,
            invert_cursor_threshold: u8::MAX,
            gui_window_size: None,
            auto_check_updates: true,
            ignored_update_version: None,
            supersample_2x: false,
            follow_display_refresh: Some(true),
            max_fps: 144,
            idle_sleep_after_ms: 120,
            context_idle_after_sec: default_context_idle_after_sec(),
            inertia: InertiaConfig::default(),
            click_feedback: ClickFeedbackConfig::default(),
            gestures: GestureConfig::default(),
            finder: FinderConfig::default(),
            transition: TransitionConfig::default(),
            scroll: ScrollAnimConfig::default(),
            hotkeys: HotkeyConfig::default(),
        }
    }
}

fn default_context_idle_after_sec() -> f32 {
    Config::DEFAULT_CONTEXT_IDLE_AFTER_SEC
}

impl Config {
    pub const DEFAULT_CONTEXT_IDLE_AFTER_SEC: f32 = 2.0;
    pub const MIN_CONTEXT_IDLE_AFTER_SEC: f32 = 0.5;
    pub const MAX_CONTEXT_IDLE_AFTER_SEC: f32 = 60.0;
    pub const DEFAULT_GUI_WINDOW_SIZE: [f32; 2] = [1000.0, 720.0];

    /// Delay before entering the `idle` context animation slot, in milliseconds.
    pub fn context_idle_after_ms(&self) -> u64 {
        let sec = if self.context_idle_after_sec.is_finite() {
            self.context_idle_after_sec.clamp(
                Self::MIN_CONTEXT_IDLE_AFTER_SEC,
                Self::MAX_CONTEXT_IDLE_AFTER_SEC,
            )
        } else {
            Self::DEFAULT_CONTEXT_IDLE_AFTER_SEC
        };
        (sec * 1000.0).round() as u64
    }
    pub const MIN_GUI_WINDOW_SIZE: [f32; 2] = [760.0, 560.0];
    pub const MAX_GUI_WINDOW_SIZE: [f32; 2] = [3840.0, 2160.0];

    pub fn clamp_gui_window_size(size: [f32; 2]) -> [f32; 2] {
        let [w, h] = size;
        if !w.is_finite() || !h.is_finite() {
            return Self::DEFAULT_GUI_WINDOW_SIZE;
        }
        [
            w.clamp(Self::MIN_GUI_WINDOW_SIZE[0], Self::MAX_GUI_WINDOW_SIZE[0]),
            h.clamp(Self::MIN_GUI_WINDOW_SIZE[1], Self::MAX_GUI_WINDOW_SIZE[1]),
        ]
    }

    pub fn resolved_gui_window_size(&self) -> [f32; 2] {
        self.gui_window_size
            .map(Self::clamp_gui_window_size)
            .unwrap_or(Self::DEFAULT_GUI_WINDOW_SIZE)
    }

    pub fn follows_display_refresh(&self) -> bool {
        self.follow_display_refresh.unwrap_or(false)
    }

    /// Resolves `remote_control_compat`, preserving strict capture exclusion (`Off`) for
    /// legacy configs that explicitly enabled `exclude_from_capture` before this field existed.
    pub fn resolved_remote_control_compat(&self) -> RemoteControlCompat {
        self.remote_control_compat
            .unwrap_or(if self.exclude_from_capture {
                RemoteControlCompat::Off
            } else {
                RemoteControlCompat::AllowCapture
            })
    }

    /// Performs one-time migration for legacy configs missing `remote_control_compat` so
    /// subsequent toggles of `exclude_from_capture` stay independent and the migrated choice
    /// is explicitly persisted on the next save.
    pub fn migrate_legacy_defaults(&mut self) {
        if self.remote_control_compat.is_none() {
            self.remote_control_compat = Some(self.resolved_remote_control_compat());
        }
    }

    /// Manual FPS retains the original cap; automatic mode uses the active monitor.
    pub fn active_frame_period(&self, screen_hz: f64) -> std::time::Duration {
        let hz = if self.follows_display_refresh() {
            screen_hz
        } else {
            self.max_fps.max(30) as f64
        };
        std::time::Duration::from_secs_f64(1.0 / hz)
    }

    /// Keep input sampling and simulation at least 60 Hz even when the reported display
    /// mode or manual cap is slow. Use a whole number of simulation steps per output period.
    pub fn active_update_period(&self, screen_hz: f64) -> std::time::Duration {
        let present = self.active_frame_period(screen_hz);
        let min_update = std::time::Duration::from_secs_f64(1.0 / 60.0);
        if present <= min_update {
            return present;
        }
        let subdivisions = (present.as_secs_f64() * 60.0 - 1e-6).ceil().max(1.0);
        present.div_f64(subdivisions)
    }

    /// Returns the persisted motion ID bound to an event slot, if non-empty.
    pub fn bound_motion_id(&self, slot: &str) -> Option<&str> {
        self.motion_bindings
            .get(slot)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Resolves the effective motion ID for an event slot, falling back to legacy preset
    /// enums only when `motion_bindings` has no explicit entry for that slot yet.
    pub fn effective_motion_id(&self, slot: &str) -> Option<&str> {
        if let Some(id) = self.bound_motion_id(slot) {
            return Some(id);
        }
        match slot {
            "move" => self.inertia.style.motion_id(),
            "switch" => self.transition.style.motion_id(),
            "click_left" => self.click_feedback.left.motion_id(),
            "click_middle" => self.click_feedback.middle.motion_id(),
            "click_right" => self.click_feedback.right.motion_id(),
            "double_click_left" if self.gestures.double_click_enabled_left => {
                Some("double-tap-pulse")
            }
            "double_click_right" if self.gestures.double_click_enabled_right => {
                Some("double-tap-pulse")
            }
            "double_click_middle" if self.gestures.double_click_enabled_middle => {
                Some("double-tap-pulse")
            }
            "long_press_left" if self.gestures.long_press_enabled_left => Some("long-press-charge"),
            "long_press_right" if self.gestures.long_press_enabled_right => {
                Some("long-press-charge")
            }
            "long_press_middle" if self.gestures.long_press_enabled_middle => {
                Some("long-press-charge")
            }
            "scroll" if self.scroll.enabled => Some("scroll-spinner"),
            "finder" if self.finder.enabled => Some("magnify-focus"),
            _ => None,
        }
    }

    /// Resolves effective parameters for a `MotionDef` using `motion_param_overrides`
    /// overlaid onto the motion's declared schema defaults.
    pub fn effective_motion_params(
        &self,
        motion: &crate::MotionDef,
    ) -> BTreeMap<String, ParamValue> {
        match self.motion_param_overrides.get(&motion.id) {
            Some(overrides) => motion.resolve_params(overrides),
            None => motion.resolve_params(&BTreeMap::new()),
        }
    }

    /// Returns the ordered list of enabled external `.ffcpack` paths, falling back to legacy `pack_path`.
    pub fn active_cursor_pack_paths(&self) -> Vec<String> {
        let multi: Vec<String> = self
            .enabled_cursor_packs
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if !multi.is_empty() {
            return multi;
        }
        self.pack_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| vec![s.to_owned()])
            .unwrap_or_default()
    }

    /// Returns the ordered list of enabled external `.ffmpack` paths, falling back to legacy `motion_pack_path`.
    pub fn active_motion_pack_paths(&self) -> Vec<String> {
        let multi: Vec<String> = self
            .enabled_motion_packs
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if !multi.is_empty() {
            return multi;
        }
        self.motion_pack_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| vec![s.to_owned()])
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
