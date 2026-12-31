use super::{Config, RemoteControlCompat};

#[test]
fn comet_color_is_opt_in_and_preserves_the_theme() -> serde_json::Result<()> {
    let mut cfg: Config = serde_json::from_str(r#"{"cursor_seed_color":[30,40,50]}"#)?;
    assert!(!cfg.custom_comet_trail);
    cfg.comet_trail_color = [10, 120, 230];
    for enabled in [true, false] {
        cfg.custom_comet_trail = enabled;
        let loaded: Config = serde_json::from_str(&serde_json::to_string(&cfg)?)?;
        assert_eq!(loaded.custom_comet_trail, enabled);
        assert_eq!(loaded.comet_trail_color, [10, 120, 230]);
        assert_eq!(loaded.cursor_seed_color, [30, 40, 50]);
    }
    Ok(())
}

#[test]
fn path_invert_threshold_preserves_old_configs_and_round_trips() -> serde_json::Result<()> {
    let mut cfg: Config = serde_json::from_str(r#"{"invert_cursor_paths":true}"#)?;
    assert!(cfg.invert_cursor_paths);
    assert_eq!(cfg.invert_cursor_threshold, 255);
    for threshold in [0, 40, 255] {
        cfg.invert_cursor_threshold = threshold;
        let restored: Config = serde_json::from_str(&serde_json::to_string(&cfg)?)?;
        assert_eq!(restored.invert_cursor_threshold, threshold);
    }
    Ok(())
}

#[test]
fn older_config_defaults_startup_to_disabled() {
    let cfg = serde_json::from_str::<Config>(r#"{"schema_version":2}"#);
    assert!(matches!(
        cfg,
        Ok(Config {
            launch_on_startup: false,
            exclude_from_capture: false,
            remote_control_compat: None,
            associate_ffcpack: true,
            associate_ffmpack: true,
            associate_ffapack: true,
            auto_check_updates: true,
            ignored_update_version: None,
            cursor_size_scale: 1.0,
            ..
        })
    ));
    if let Ok(cfg) = cfg {
        assert_eq!(
            cfg.resolved_remote_control_compat(),
            RemoteControlCompat::AllowCapture
        );
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn legacy_config_with_capture_exclusion_preserves_strict_behavior() {
    let legacy_strict: Config =
        serde_json::from_str(r#"{"schema_version":2,"exclude_from_capture":true}"#).unwrap();
    assert_eq!(legacy_strict.remote_control_compat, None);
    assert_eq!(
        legacy_strict.resolved_remote_control_compat(),
        RemoteControlCompat::Off
    );

    let explicit: Config = serde_json::from_str(
        r#"{"schema_version":2,"exclude_from_capture":true,"remote_control_compat":"allow-capture"}"#,
    )
    .unwrap();
    assert_eq!(
        explicit.resolved_remote_control_compat(),
        RemoteControlCompat::AllowCapture
    );

    let fresh = Config::default();
    assert_eq!(
        fresh.remote_control_compat,
        Some(RemoteControlCompat::AllowCapture)
    );
    assert_eq!(
        fresh.resolved_remote_control_compat(),
        RemoteControlCompat::AllowCapture
    );
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::unwrap_used)]
fn monitor_refresh_migration_and_manual_cap() {
    let old_144: super::Config = serde_json::from_str(r#"{"max_fps":144}"#).unwrap();
    let factory = super::Config::default();
    let old_cap: super::Config = serde_json::from_str(r#"{"max_fps":90}"#).unwrap();
    let explicit: super::Config =
        serde_json::from_str(r#"{"max_fps":144,"follow_display_refresh":false}"#).unwrap();
    let period = |hz| std::time::Duration::from_secs_f64(1.0 / hz);
    assert_eq!(factory.active_frame_period(540.0), period(540.0));
    assert_eq!(old_144.active_frame_period(540.0), period(144.0));
    assert_eq!(old_cap.active_frame_period(360.0), period(90.0));
    assert_eq!(old_cap.active_frame_period(59.94), period(90.0));
    assert_eq!(factory.active_frame_period(59.94), period(59.94));
    assert_eq!(explicit.active_frame_period(240.0), period(144.0));
    let too_low: super::Config =
        serde_json::from_str(r#"{"max_fps":1,"follow_display_refresh":false}"#).unwrap();
    assert_eq!(too_low.active_frame_period(165.0), period(30.0));
    assert_eq!(explicit.active_frame_period(5.0), period(144.0));
    assert_eq!(factory.active_frame_period(5.0), period(5.0));
    assert!((factory.active_update_period(5.0).as_secs_f64() - 1.0 / 60.0).abs() < 1e-9);
    assert!((too_low.active_update_period(165.0).as_secs_f64() - 1.0 / 60.0).abs() < 1e-9);
    assert!((factory.active_update_period(24.0).as_secs_f64() - 1.0 / 72.0).abs() < 1e-9);
    assert!((factory.active_update_period(32.0).as_secs_f64() - 1.0 / 64.0).abs() < 1e-9);
    assert!((factory.active_update_period(59.94).as_secs_f64() - 1.0 / 119.88).abs() < 1e-9);
    assert_eq!(factory.active_update_period(360.0), period(360.0));
    let mut toggled = old_cap.clone();
    toggled.follow_display_refresh = Some(true);
    assert_eq!(toggled.active_frame_period(360.0), period(360.0));
    let restored: super::Config =
        serde_json::from_str(&serde_json::to_string(&toggled).unwrap()).unwrap();
    assert_eq!(restored.max_fps, 90);
    let mut restored = restored;
    restored.follow_display_refresh = Some(false);
    assert_eq!(restored.active_frame_period(360.0), period(90.0));
}

#[test]
#[allow(clippy::unwrap_used)]
fn gui_window_size_defaults_clamps_and_round_trips() {
    let mut cfg = Config::default();
    assert_eq!(cfg.gui_window_size, None);
    assert_eq!(
        cfg.resolved_gui_window_size(),
        Config::DEFAULT_GUI_WINDOW_SIZE
    );
    cfg.gui_window_size = Some([300.0, 200.0]);
    assert_eq!(cfg.resolved_gui_window_size(), Config::MIN_GUI_WINDOW_SIZE);
    cfg.gui_window_size = Some([9999.0, 9999.0]);
    assert_eq!(cfg.resolved_gui_window_size(), Config::MAX_GUI_WINDOW_SIZE);
    cfg.gui_window_size = Some([f32::NAN, 800.0]);
    assert_eq!(
        cfg.resolved_gui_window_size(),
        Config::DEFAULT_GUI_WINDOW_SIZE
    );
    cfg.gui_window_size = Some([1200.0, 800.0]);
    let json = serde_json::to_string(&cfg).unwrap();
    let decoded: Config = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.gui_window_size, Some([1200.0, 800.0]));
}
