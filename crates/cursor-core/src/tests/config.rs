use super::Config;

#[test]
fn older_config_defaults_startup_to_disabled() {
    assert!(matches!(
        serde_json::from_str::<Config>(r#"{"schema_version":2}"#),
        Ok(Config {
            launch_on_startup: false,
            exclude_from_capture: true,
            associate_ffcpack: true,
            associate_ffmpack: true,
            cursor_size_scale: 1.0,
            ..
        })
    ));
}
