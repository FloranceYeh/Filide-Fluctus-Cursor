use super::*;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn opens_settings(args: &[String]) -> bool {
    should_open_gui(args, parse_import_path(args).is_some())
}

#[test]
fn parse_arg_extracts_flag_value_and_handles_missing_cases() {
    let list = args(&["app.exe", "--config", "cfg.json", "--pid", "1234", "--once"]);
    assert_eq!(parse_arg(&list, "--config").as_deref(), Some("cfg.json"));
    assert_eq!(parse_arg(&list, "--pid").as_deref(), Some("1234"));
    assert_eq!(parse_arg(&list, "--missing"), None);
    // Trailing flag without value must return None.
    assert_eq!(parse_arg(&list, "--once"), None);
}

#[test]
fn debug_flag_is_removed_before_launch_mode_parsing() {
    let (debug, filtered) =
        filter_debug_flag(&args(&["app", "--debug", "--gui", "--config", "cfg.json"]));
    assert!(debug);
    assert!(matches!(
        parse_launch_mode(&filtered),
        Ok(LaunchMode::Gui {
            config: Some(path),
            import: None,
            daemon_pid: None,
        }) if path == "cfg.json"
    ));
}

#[test]
fn debug_flag_alone_preserves_platform_default_launch() {
    let (debug, filtered) = filter_debug_flag(&args(&["app", "--debug"]));
    assert!(debug);
    assert_eq!(filtered, args(&["app"]));
    #[cfg(target_os = "macos")]
    assert!(matches!(
        parse_launch_mode(&filtered),
        Ok(LaunchMode::MacMenu { config: None })
    ));
    #[cfg(windows)]
    assert!(matches!(
        parse_launch_mode(&filtered),
        Ok(LaunchMode::Windows { import: None })
    ));
}

#[test]
fn parse_import_path_supports_flag_and_bare_pack_extensions() {
    assert_eq!(
        parse_import_path(&args(&["app.exe", "--import", "  theme.ffcpack  "])),
        Some(PathBuf::from("theme.ffcpack"))
    );
    assert_eq!(
        parse_import_path(&args(&["app.exe", "--import", "   "])),
        None
    );
    assert_eq!(
        parse_import_path(&args(&["app.exe", "custom.FFMPACK"])),
        Some(PathBuf::from("custom.FFMPACK"))
    );
    assert_eq!(
        parse_import_path(&args(&["app.exe", "--gui", "notes.txt"])),
        None
    );
    assert_eq!(
        parse_import_path(&args(&["app.exe", "-theme.ffcpack"])),
        None
    );
}

#[test]
fn resolve_config_path_uses_explicit_value_when_provided() {
    assert_eq!(
        resolve_config_path(Some("custom/path.json".to_string())),
        PathBuf::from("custom/path.json")
    );
}

#[test]
fn settings_requires_an_explicit_launch() {
    for launch in [args(&["app"]), args(&["app", "-psn_0_123"])] {
        assert!(!opens_settings(&launch));
        #[cfg(target_os = "macos")]
        assert!(menu_launch(&launch));
    }
    assert!(opens_settings(&args(&[
        "app", "--gui", "--config", "cfg.json"
    ])));
    for flag in [
        "--macos-prototype",
        "--macos-hide-helper",
        "--capabilities",
        "--unknown",
    ] {
        assert!(!opens_settings(&args(&["app", flag])));
    }
}

#[test]
fn launch_mode_keeps_capabilities_and_gui_routing_explicit() {
    assert!(matches!(
        parse_launch_mode(&args(&["app", "--capabilities"])),
        Ok(LaunchMode::Capabilities)
    ));
    assert!(matches!(
        parse_launch_mode(&args(&["app", "--gui", "--config", "cfg.json"])),
        Ok(LaunchMode::Gui {
            config: Some(_),
            import: None,
            daemon_pid: None,
        })
    ));
    assert!(matches!(
        parse_launch_mode(&args(&[
            "app",
            "--gui",
            "--config",
            "cfg.json",
            "--daemon-pid",
            "4242"
        ])),
        Ok(LaunchMode::Gui {
            config: Some(_),
            import: None,
            daemon_pid: Some(4242),
        })
    ));
    assert!(matches!(
        parse_launch_mode(&args(&[
            "app",
            "--apply-update",
            "--source",
            "new.exe",
            "--target",
            "old.exe",
            "--wait-pid",
            "11",
            "--wait-pid",
            "22",
            "--relaunch-gui"
        ])),
        Ok(LaunchMode::ApplyUpdate(ref update))
            if update.source == std::path::Path::new("new.exe")
                && update.target == std::path::Path::new("old.exe")
                && update.wait_pids == vec![11, 22]
                && update.relaunch_gui
    ));
    assert!(parse_launch_mode(&args(&["app", "--apply-update", "--source", "only.exe"])).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn launch_mode_preserves_macos_priority_and_cli_compatibility() {
    assert!(matches!(
        parse_launch_mode(&args(&["app", "--macos-hide-helper", "--capabilities"])),
        Ok(LaunchMode::Capabilities)
    ));
    assert!(matches!(
        parse_launch_mode(&args(&["app", "--macos-prototype", "--seconds", "15"])),
        Ok(LaunchMode::MacPrototype { .. })
    ));
    assert!(matches!(
        parse_launch_mode(&args(&["app", "--macos-runtime", "--config", "cfg.json"])),
        Ok(LaunchMode::MacRuntime { config }) if config.as_os_str() == "cfg.json"
    ));
    assert!(parse_launch_mode(&args(&["app", "--macos-runtime"])).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn menu_launch_accepts_config_but_not_other_modes() {
    assert!(menu_launch(&args(&["app", "--config", "cfg.json"])));
    for mode in [
        "--once",
        "--gui",
        "--macos-runtime",
        "--config",
        "--unknown",
    ] {
        assert!(!menu_launch(&args(&["app", mode])));
    }
    assert!(opens_settings(&args(&["app", "pack.ffcpack"])));
    assert!(!opens_settings(&args(&[
        "app",
        "--config",
        "custom.ffcpack"
    ])));
}
