use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeVariant {
    #[default]
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ButtonAction {
    Primary,
    Squeeze,
    Secondary,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InertiaConfig {
    pub enabled: bool,
    pub strength: f32,
    pub response_speed: f32,
    pub max_drag_px: f32,
}

impl Default for InertiaConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            strength: 1.0,
            response_speed: 22.0,
            max_drag_px: 12.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClickFeedbackConfig {
    pub left: ButtonAction,
    pub middle: ButtonAction,
    pub right: ButtonAction,
    pub rebound_energy: f32,
}

impl Default for ClickFeedbackConfig {
    fn default() -> Self {
        Self {
            left: ButtonAction::Primary,
            middle: ButtonAction::Squeeze,
            right: ButtonAction::Secondary,
            rebound_energy: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinderConfig {
    pub enabled: bool,
    pub max_scale: f32,
    pub window_ms: u64,
    pub required_reversals: usize,
}

impl Default for FinderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_scale: 4.0,
            window_ms: 560,
            required_reversals: 4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub schema_version: u32,
    pub pack_path: Option<String>,
    pub theme: ThemeVariant,
    pub hide_native_cursor: bool,
    pub shell_cursor_fallback: bool,
    pub yield_on_fullscreen: bool,
    pub yield_on_elevated: bool,
    pub max_fps: u32,
    pub idle_sleep_after_ms: u64,
    pub inertia: InertiaConfig,
    pub click_feedback: ClickFeedbackConfig,
    pub finder: FinderConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 1,
            pack_path: None,
            theme: ThemeVariant::Light,
            hide_native_cursor: true,
            shell_cursor_fallback: true,
            yield_on_fullscreen: true,
            yield_on_elevated: true,
            max_fps: 144,
            idle_sleep_after_ms: 120,
            inertia: InertiaConfig::default(),
            click_feedback: ClickFeedbackConfig::default(),
            finder: FinderConfig::default(),
        }
    }
}
