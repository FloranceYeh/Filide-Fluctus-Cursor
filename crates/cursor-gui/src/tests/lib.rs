use super::*;
use crate::md3_theme::install_filide_font;

#[test]
fn extra_import_activates_and_replaces_the_same_motion_pack() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("ffc_extra_test_{}", std::process::id()));
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/packs/fluctus-extra.ffmpack");
    let mut config = Config::default();
    config.enabled_motion_packs.push("existing.ffmpack".into());
    let (dest, _) = import_motion_pack_file(&source, &dir)?;
    let path = dest.to_string_lossy().into_owned();
    enable_motion_pack(&mut config, path.clone());
    enable_motion_pack(&mut config, path.clone());
    assert_eq!(
        config.active_motion_pack_paths(),
        ["existing.ffmpack", &path]
    );
    let registry = MotionRegistry::with_optional_pack_path(Some(&path))?;
    assert_eq!(registry.source_of("extra-comet"), Some("Fluctus Extra"));
    assert_eq!(registry.motions_for(MotionEventKind::Move).len(), 6);
    fs::remove_file(dest).map_err(|e| e.to_string())?;
    fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
#[allow(clippy::expect_used)]
fn import_and_scan_packs_dir_round_trip() {
    let base = std::env::temp_dir().join(format!("ffc_pack_ui_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let src_dir = base.join("src");
    let packs_dir = base.join("packs");
    fs::create_dir_all(&src_dir).expect("create src dir");

    let src_file = src_dir.join("sample.ffcpack");
    let sample_json = include_str!("../../../../assets/packs/filide-cursor.ffcpack");
    fs::write(&src_file, sample_json).expect("write sample pack");

    let (dest, pack) = import_pack_file(&src_file, &packs_dir).expect("import succeeds");
    assert_eq!(dest, packs_dir.join("sample.ffcpack"));
    assert_eq!(pack.name, "Filide Cursor");

    let list = scan_packs_dir(&packs_dir);
    assert_eq!(list.len(), 1);
    assert!(list[0].error.is_none());
    assert_eq!(list[0].name, "Filide Cursor");
    assert!(list[0].capabilities.supports_seed);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn percent_encode_query_value_encodes_reserved_and_utf8() {
    let encoded = percent_encode_query_value(
        "a-z_0.9~ 问题
&b=c#d?e+f",
    );
    assert_eq!(
        encoded,
        "a-z_0.9~%20%E9%97%AE%E9%A2%98%0A%26b%3Dc%23d%3Fe%2Bf"
    );
}

#[test]
fn build_issue_template_strips_full_pack_paths_and_includes_env() {
    let config = Config {
        pack_path: Some(r"C:\Users\Alice\AppData\Roaming\packs\filide-cursor.ffcpack".into()),
        motion_pack_path: Some("/home/alice/.config/packs/fluctus-extra.ffmpack".into()),
        exclude_from_capture: false,
        supersample_2x: true,
        ..Config::default()
    };

    let template = build_issue_template(
        IssueTemplate::BugReport,
        &config,
        "Windows 11 (10.0.26100)",
        Some(true),
        Some(144),
    );
    assert!(template.contains("## 问题描述"));
    assert!(template.contains("## 复现步骤"));
    assert!(template.contains(&format!("v{}", env!("CARGO_PKG_VERSION"))));
    assert!(template.contains("系统版本: Windows 11 (10.0.26100)"));
    assert!(template.contains("管理员权限: 是"));
    assert!(template.contains("系统 DPI: 144 (150%)"));
    assert!(template.contains("exclude_from_capture): false"));
    assert!(template.contains("remote_control_compat): allow-capture"));
    assert!(template.contains("supersample_2x): true"));
    assert!(!template.contains("主题 (theme)"));
    assert!(template.contains("Filide Cursor（内置底包） + filide-cursor.ffcpack"));
    assert!(template.contains("Fluctus Motion（内置底包） + fluctus-extra.ffmpack"));
    let default_diag =
        build_diagnostics_text(&Config::default(), "Windows 11", Some(false), Some(96));
    assert!(default_diag.contains("光标包 (.ffcpack): Filide Cursor（内置底包）"));
    assert!(default_diag.contains("动效包 (.ffmpack): Fluctus Motion（内置底包）"));
    let feat = build_issue_template(
        IssueTemplate::FeatureRequest,
        &config,
        "Windows 11",
        Some(false),
        Some(96),
    );
    assert!(feat.contains("## 功能描述"));
    let question = build_issue_template(
        IssueTemplate::Question,
        &config,
        "Windows 11",
        Some(false),
        Some(96),
    );
    assert!(question.contains("## 想咨询的问题"));
    let url = build_issue_url("[Bug] 光标闪烁", "内容");
    assert_eq!(
        url,
        "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues/new?title=%5BBug%5D%20%E5%85%89%E6%A0%87%E9%97%AA%E7%83%81&body=%E5%86%85%E5%AE%B9"
    );
    let url_no_title = build_issue_url("   ", "内容");
    assert_eq!(
        url_no_title,
        "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/issues/new?body=%E5%86%85%E5%AE%B9"
    );
    assert!(template.contains("fluctus-extra.ffmpack"));
    assert!(!template.contains("Alice"));
    assert!(!template.contains("alice"));
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn about_page_renders_without_panic() {
    let config_path =
        std::env::temp_dir().join(format!("ffc_about_render_test_{}.json", std::process::id()));
    let mut app = SettingsApp::new(config_path).expect("SettingsApp::new");
    app.page = NavPage::Playground;
    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);
    let states = vec![
        updater::UpdateStatus::Idle,
        updater::UpdateStatus::Checking { manual: true },
        updater::UpdateStatus::UpToDate {
            checked_version: "1.6.1".to_owned(),
        },
        updater::UpdateStatus::Available {
            release: updater::ReleaseInfo {
                tag: "v1.7.0".to_owned(),
                name: "v1.7.0".to_owned(),
                published_at: Some("2026-12-28".to_owned()),
                notes: (0..20)
                    .map(|i| format!("- 更新条目 #{i}: 优化光标渲染与更新体验"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                html_url:
                    "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/tag/v1.7.0"
                        .to_owned(),
                asset: Some(updater::ReleaseAsset {
                    name: "Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip".to_owned(),
                    download_url: "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip".to_owned(),
                    size_bytes: 8 * 1024 * 1024,
                    sha256: Some("a".repeat(64)),
                    sha256_url: None,
                }),
            },
            manual: true,
        },
        updater::UpdateStatus::Installing {
            tag: "v1.7.0".to_owned(),
            stage: "正在下载发布包并校验 SHA-256…".to_owned(),
        },
        updater::UpdateStatus::ReadyManual {
            tag: "v1.7.0".to_owned(),
            message: "需要管理员权限，请打开更新目录手动替换。".to_owned(),
            folder: std::env::temp_dir(),
            html_url: "https://github.com/FloranceYeh/Filide-Fluctus-Cursor/releases/tag/v1.7.0"
                .to_owned(),
        },
        updater::UpdateStatus::Error {
            message: "检查更新失败：网络超时".to_owned(),
            retryable: true,
        },
    ];
    for state in states {
        app.updater.status = state;
        for (w, h) in [(760.0, 560.0), (1000.0, 720.0), (1280.0, 860.0)] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.render_playground(ui, tokens);
                });
            });
        }
    }
}

#[test]
#[allow(clippy::expect_used)]
fn injected_desktop_services_preserve_cancellation_and_report_errors() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join("ffc-gui-service-test");
    let mut app = SettingsApp::with_services(
        root.join("settings.json"),
        Arc::new(TestServices::new(root.clone())),
    )
    .expect("injected GUI");
    app.status_text = "unchanged".into();
    assert!(app.pick_file(FileDialogKind::CursorPack).is_none());
    assert_eq!(app.status_text, "unchanged");
    let mut failing = TestServices::new(root.clone());
    failing.fail_dialog = true;
    app.services = Arc::new(failing);
    assert!(app.pick_file(FileDialogKind::MotionPack).is_none());
    assert!(app.status_text.contains("test file dialog"));
    app.open_packs_folder();
    assert!(app.status_text.contains("test folder"));
    let facts = app.services.diagnostics();
    let text = build_diagnostics_text(
        &app.config,
        &facts.os_version,
        facts.elevated,
        facts.system_dpi,
    );
    assert!(text.contains("test backend"));
    assert!(text.contains("管理员权限: 不适用"));
    assert!(text.contains("系统 DPI: 不适用"));
    assert!(!text.contains(root.to_string_lossy().as_ref()));
}

#[test]
#[allow(clippy::expect_used)]
fn shared_settings_pages_render_with_an_injected_backend() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join("ffc-shared-pages-test");
    let mut app =
        SettingsApp::with_services(root.join("config.json"), Arc::new(TestServices::new(root)))
            .expect("injected GUI");
    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 700.0),
        )),
        ..Default::default()
    };
    let _ = ctx.run(raw.clone(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            app.render_appearance(ui, tokens);
            app.render_motion(ui, tokens);
            app.render_buttons(ui, tokens);
            app.render_performance(ui, tokens);
        });
    });
    for mode in [
        cursor_core::RemoteControlCompat::AllowCapture,
        cursor_core::RemoteControlCompat::StaticCursor,
        cursor_core::RemoteControlCompat::Off,
    ] {
        app.config.hide_native_cursor = true;
        app.config.exclude_from_capture = true;
        app.config.remote_control_compat = Some(mode);
        let _ = ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    app.render_performance(ui, tokens);
                });
            });
        });
    }
}

#[test]
#[allow(clippy::expect_used)]
fn gui_resize_and_save_preserve_external_tray_config_changes() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-tray-merge-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");

    let initial = Config {
        exclude_from_capture: true,
        max_fps: 144,
        ..Config::default()
    };
    save_config(&cfg_path, &initial).expect("write initial config");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("injected GUI");
    assert!(app.config.exclude_from_capture);

    // Simulate tray toggling capture exclusion to false while GUI stays open.
    let tray_updated = Config {
        exclude_from_capture: false,
        ..initial
    };
    save_config(&cfg_path, &tray_updated).expect("write tray update");

    // 1. Resizing GUI window must only update `gui_window_size` and preserve tray's toggle.
    assert!(app.save_window_size([1120.0, 760.0]));
    let after_resize = load_config(&cfg_path).expect("reload after resize");
    assert!(!after_resize.exclude_from_capture);
    assert_eq!(after_resize.gui_window_size, Some([1120.0, 760.0]));
    assert!(!app.config.exclude_from_capture);

    // 2. Simulate another external tray toggle while GUI concurrently edits a different field.
    let tray_toggled_again = Config {
        exclude_from_capture: true,
        launch_on_startup: true,
        ..after_resize
    };
    save_config(&cfg_path, &tray_toggled_again).expect("write second tray update");

    app.config.max_fps = 120;
    app.dirty = true;
    app.save();

    let after_merge = load_config(&cfg_path).expect("reload after gui save");
    assert_eq!(after_merge.max_fps, 120);
    assert!(after_merge.exclude_from_capture);
    assert!(after_merge.launch_on_startup);
    assert!(app.config.exclude_from_capture);
    assert!(app.config.launch_on_startup);

    // 3. When disk config is corrupted JSON, GUI save fails cleanly, keeps `dirty = true`,
    //    schedules an automatic repaint retry without user input, and recovers once fixed.
    let ctx = egui::Context::default();
    fs::write(&cfg_path, "{broken json").expect("write corrupted json");
    app.config.max_fps = 90;
    app.dirty = true;
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        app.flush_pending_config_saves(ctx);
    });
    assert!(app.dirty);
    assert!(app.config_save_retry_after.is_some());
    assert_eq!(
        fs::read_to_string(&cfg_path).expect("read corrupted"),
        "{broken json"
    );
    let repaint_delay = out
        .viewport_output
        .values()
        .map(|vp| vp.repaint_delay)
        .min()
        .unwrap_or(std::time::Duration::MAX);
    assert!(
        repaint_delay <= std::time::Duration::from_secs(1),
        "expected finite automatic retry repaint, got {repaint_delay:?}"
    );

    // Restore valid config and simulate retry deadline expiring with zero user input.
    save_config(&cfg_path, &after_merge).expect("restore valid config");
    app.config_save_retry_after = Some(Instant::now() - std::time::Duration::from_millis(10));
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.flush_pending_config_saves(ctx);
    });
    assert!(!app.dirty);
    assert!(app.config_save_retry_after.is_none());
    let recovered = load_config(&cfg_path).expect("reload recovered");
    assert_eq!(recovered.max_fps, 90);

    // 4. `on_exit` flushes pending window resize and dirty config edits.
    app.pending_window_size = Some(([1240.0, 820.0], Instant::now()));
    app.config.max_fps = 165;
    app.dirty = true;
    <SettingsApp as eframe::App>::on_exit(&mut app, None);
    let on_exit_cfg = load_config(&cfg_path).expect("reload after on_exit");
    assert!(!app.dirty);
    assert_eq!(on_exit_cfg.gui_window_size, Some([1240.0, 820.0]));
    assert_eq!(on_exit_cfg.max_fps, 165);

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_persist_merged_config_does_not_miss_runtime_update_after_lock_release() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-toctou-save-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");

    let initial = Config {
        max_fps: 144,
        exclude_from_capture: false,
        ..Config::default()
    };
    save_config(&cfg_path, &initial).expect("write initial");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("injected GUI");
    assert_eq!(app.config.max_fps, 144);
    assert!(!app.config.exclude_from_capture);

    // Exact P2-3 repro:
    // 1. GUI edits FPS -> 120 and commits Config A.
    // 2. Immediately after `update_config_with_signature` releases the cross-process lock (and
    //    before GUI caches `last_config_sig` / applies Config A), Runtime toggles
    //    `exclude_from_capture = true` and commits Config B.
    app.config.max_fps = 120;
    app.dirty = true;
    let runtime_path = cfg_path.clone();
    app.persist_merged_config_with_hook(|| {
        let rt_saved = update_config(&runtime_path, |disk| {
            let mut next = disk.expect("config A on disk");
            next.exclude_from_capture = true;
            next
        })
        .expect("runtime save B");
        assert_eq!(rt_saved.max_fps, 120);
        assert!(rt_saved.exclude_from_capture);
    })
    .expect("gui persist A");

    // GUI momentarily holds Config A with Config A's locked signature (NOT Config B's signature).
    assert_eq!(app.config.max_fps, 120);
    assert!(!app.config.exclude_from_capture);

    // Next external poll must detect Config B, sync `exclude_from_capture = true`, AND keep
    // GUI's `max_fps = 120`.
    app.last_config_poll = Instant::now() - std::time::Duration::from_secs(1);
    app.poll_external_config_reload();
    assert!(app.config.exclude_from_capture);
    assert_eq!(app.config.max_fps, 120);
    assert!(app.last_saved_config.exclude_from_capture);
    assert_eq!(app.last_saved_config.max_fps, 120);

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_save_window_size_does_not_miss_runtime_update_after_lock_release() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-toctou-resize-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");

    let initial = Config {
        max_fps: 144,
        exclude_from_capture: false,
        ..Config::default()
    };
    save_config(&cfg_path, &initial).expect("write initial");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("injected GUI");

    // GUI saves window size (Config A); Runtime preempts immediately after lock release and
    // writes Config B (`exclude_from_capture = true`).
    let runtime_path = cfg_path.clone();
    assert!(app.save_window_size_with_hook([1160.0, 760.0], || {
        let rt_saved = update_config(&runtime_path, |disk| {
            let mut next = disk.expect("config A on disk");
            next.exclude_from_capture = true;
            next
        })
        .expect("runtime save B");
        assert_eq!(rt_saved.gui_window_size, Some([1160.0, 760.0]));
        assert!(rt_saved.exclude_from_capture);
    }));

    assert_eq!(app.config.gui_window_size, Some([1160.0, 760.0]));
    assert!(!app.config.exclude_from_capture);

    // Poll detects Config B and syncs `exclude_from_capture = true` while keeping window size.
    app.last_config_poll = Instant::now() - std::time::Duration::from_secs(1);
    app.poll_external_config_reload();
    assert!(app.config.exclude_from_capture);
    assert_eq!(app.config.gui_window_size, Some([1160.0, 760.0]));

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_startup_and_missing_signature_reverify_on_next_poll() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-missing-sig-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");

    // 1. Startup with missing config file -> `last_config_sig` must be `None`, not a stale value.
    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("injected GUI on missing file");
    assert!(app.last_config_sig.is_none());

    // Once external process writes the config file, the next poll must reload it cleanly.
    let external = Config {
        max_fps: 165,
        exclude_from_capture: true,
        ..Config::default()
    };
    save_config(&cfg_path, &external).expect("write external config");
    app.last_config_poll = Instant::now() - std::time::Duration::from_secs(1);
    app.poll_external_config_reload();
    assert_eq!(app.config.max_fps, 165);
    assert!(app.config.exclude_from_capture);
    assert!(app.last_config_sig.is_some());

    // 2. If signature capture ever fails (`last_config_sig == None`), subsequent poll must
    //    re-verify and reload any external changes rather than skipping them.
    let external2 = Config {
        max_fps: 90,
        exclude_from_capture: false,
        ..external
    };
    save_config(&cfg_path, &external2).expect("write external config 2");
    app.last_config_sig = None;
    app.last_config_poll = Instant::now() - std::time::Duration::from_secs(1);
    app.poll_external_config_reload();
    assert_eq!(app.config.max_fps, 90);
    assert!(!app.config.exclude_from_capture);
    assert_eq!(app.last_config_sig, config_file_signature(&cfg_path));

    let _ = fs::remove_dir_all(&root);
}
