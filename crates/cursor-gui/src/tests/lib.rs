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
    assert_eq!(registry.motions_for(MotionEventKind::Move).len(), 7);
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
        language: cursor_core::Language::ZhCn,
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
    let default_diag = build_diagnostics_text(
        &Config {
            language: cursor_core::Language::ZhCn,
            ..Config::default()
        },
        "Windows 11",
        Some(false),
        Some(96),
    );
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
    let url = build_issue_url("[Bug] 光标闪烁", "内容", &["bug"]);
    assert_eq!(
        url,
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?title=%5BBug%5D%20%E5%85%89%E6%A0%87%E9%97%AA%E7%83%81&body=%E5%86%85%E5%AE%B9&labels=bug"
    );
    let url_no_title = build_issue_url("   ", "内容", &["bug"]);
    assert_eq!(
        url_no_title,
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?body=%E5%86%85%E5%AE%B9&labels=bug"
    );
    let url_no_labels = build_issue_url("[Bug] 光标闪烁", "内容", &[]);
    assert_eq!(
        url_no_labels,
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?title=%5BBug%5D%20%E5%85%89%E6%A0%87%E9%97%AA%E7%83%81&body=%E5%86%85%E5%AE%B9"
    );
    assert!(template.contains("fluctus-extra.ffmpack"));
    assert!(!template.contains("Alice"));
    assert!(!template.contains("alice"));
    let portuguese_config = Config {
        language: cursor_core::Language::PtBr,
        ..config
    };
    let pt = build_issue_template(
        IssueTemplate::BugReport,
        &portuguese_config,
        "Windows 11",
        Some(true),
        Some(144),
    );
    assert!(pt.contains("## Descrição do problema"));
    assert!(pt.contains("## Passos para reproduzir"));
    assert!(!pt.contains("Alice"));
    assert!(!pt.contains("alice"));
}

#[test]
fn issue_title_is_required_and_never_auto_filled_from_description() {
    // The issue title is required: a blank title or a bare template prefix is
    // rejected by `has_issue_title`, and `resolve_issue_title` only trims.
    for template in [
        IssueTemplate::BugReport,
        IssueTemplate::FeatureRequest,
        IssueTemplate::Question,
    ] {
        for title in [
            "",
            "   ",
            default_issue_title(template),
            default_issue_title(template).trim(),
        ] {
            assert!(
                !has_issue_title(template, title),
                "{template:?} title {title:?} should be rejected as missing"
            );
            assert_eq!(resolve_issue_title(title), title.trim());
        }
    }

    // Real title text (with or without template prefix) passes the required check.
    for title in ["[Bug] 光标闪烁", "自定义标题", "[Bug] 光标闪烁 "] {
        assert!(
            has_issue_title(IssueTemplate::BugReport, title),
            "{title:?} should count as a valid title"
        );
        assert_eq!(resolve_issue_title(title), title.trim());
    }

    // Fallback title-only URL omits query when title is empty and no labels are requested.
    assert_eq!(
        build_issue_title_only_url("[Bug] 光标闪烁", &[]),
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?title=%5BBug%5D%20%E5%85%89%E6%A0%87%E9%97%AA%E7%83%81"
    );
    assert_eq!(build_issue_title_only_url("   ", &[]), ISSUES_NEW_URL);

    // The template label is appended so GitHub pre-selects it on the new-issue page.
    assert_eq!(
        build_issue_title_only_url("[Bug] 光标闪烁", &[default_issue_label(IssueTemplate::BugReport)]),
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?title=%5BBug%5D%20%E5%85%89%E6%A0%87%E9%97%AA%E7%83%81&labels=bug"
    );
    assert_eq!(
        build_issue_title_only_url("   ", &[default_issue_label(IssueTemplate::BugReport)]),
        "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/issues/new?labels=bug"
    );
    assert_eq!(default_issue_label(IssueTemplate::BugReport), "bug");
    assert_eq!(
        default_issue_label(IssueTemplate::FeatureRequest),
        "enhancement"
    );
    assert_eq!(default_issue_label(IssueTemplate::Question), "question");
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
                    "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v1.7.0"
                        .to_owned(),
                asset: Some(updater::ReleaseAsset {
                    name: "Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip".to_owned(),
                    download_url: "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/download/v1.7.0/Filide-Fluctus-Cursor-v1.7.0-windows-x64.zip".to_owned(),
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
            html_url: "https://github.com/AdrianoHG/Filide-Fluctus-Cursor/releases/tag/v1.7.0"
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
    if let Ok(stats) =
        serde_json::from_value::<crate::marketplace::CommunityStats>(serde_json::json!({
            "schema_version": 1,
            "app": {
                "repo": "AdrianoHG/Filide-Fluctus-Cursor",
                "total_downloads": 12345,
                "latest_tag": "v2.3.0",
                "latest_downloads": 678
            }
        }))
    {
        app.marketplace.set_stats_for_test(stats);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 720.0),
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

#[test]
#[allow(clippy::expect_used)]
fn attachment_profile_chips_wrap_within_top_card() {
    let config_path = std::env::temp_dir().join(format!(
        "ffc_attachment_chip_render_test_{}.json",
        std::process::id()
    ));
    let mut app = SettingsApp::new(config_path).expect("SettingsApp::new");
    let long_name = "Nome muito longo de perfil de acessórios".repeat(40);
    app.config.attachment_profiles = (0..24)
        .map(|index| {
            let mut profile = cursor_core::AttachmentProfile::empty_default();
            profile.id = format!("profile_{index}");
            profile.name = format!("Perfil de acessórios {index}");
            profile
        })
        .collect();
    let mut long_profile = cursor_core::AttachmentProfile::empty_default();
    long_profile.id = "long_profile".to_owned();
    long_profile.name = long_name.clone();
    app.config.attachment_profiles.push(long_profile);

    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    for (theme, width) in [(ThemeVariant::Light, 520.0), (ThemeVariant::Dark, 760.0)] {
        let tokens = crate::md3_theme::apply_md3_theme(&ctx, theme, app.config.cursor_seed_color);
        for tab in [AttachmentPageTab::Configure, AttachmentPageTab::Apply] {
            app.attachment_page_tab = tab;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1000.0),
                )),
                ..Default::default()
            };
            let mut content_right = 0.0;
            let output = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    content_right = ui.max_rect().right();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        app.render_attachments(ui, tokens);
                    });
                });
            });
            let card = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect) if rect.fill == tokens.surface_container_low => {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .expect("top profile card");
            assert!(card.right() <= content_right);
            let mut profile_rows = Vec::new();
            let mut add_y = None;
            for clipped in output.shapes {
                let egui::Shape::Text(text) = clipped.shape else {
                    continue;
                };
                if !card.contains(text.pos) {
                    continue;
                }
                let label = text.galley.text();
                if label.starts_with("Perfil de acessórios ") || label == long_name {
                    assert_eq!(text.galley.rows.len(), 1, "{tab:?} at {width}");
                    assert!(card.contains_rect(text.visual_bounding_rect()));
                    assert_eq!(text.galley.elided, label == long_name);
                    profile_rows.push(text.pos.y);
                } else if label == "Novo perfil" {
                    assert_eq!(text.galley.rows.len(), 1);
                    assert!(card.contains_rect(text.visual_bounding_rect()));
                    add_y = Some(text.pos.y);
                }
            }
            assert_eq!(profile_rows.len(), app.config.attachment_profiles.len());
            let first_y = profile_rows[0];
            let last_y = profile_rows[profile_rows.len() - 1];
            assert!(last_y > first_y);
            if tab == AttachmentPageTab::Configure {
                assert!(add_y.expect("new profile button") > last_y);
            }
        }
    }
}

#[test]
#[allow(clippy::expect_used)]
fn appearance_warns_when_windows_cursor_base_size_exceeds_default() {
    use crate::test_services::TestServices;
    let warning = "O ponteiro do Windows está maior que o tamanho padrão.";
    let root =
        std::env::temp_dir().join(format!("ffc-cursor-base-size-test-{}", std::process::id()));
    let ctx = egui::Context::default();
    install_filide_font(&ctx);

    let render = |app: &mut SettingsApp, tokens: Md3Tokens| -> String {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_appearance(ui, tokens);
            });
        });
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let has_warning_stroke = |app: &mut SettingsApp, tokens: Md3Tokens| -> bool {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_appearance(ui, tokens);
            });
        });
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(rect) => {
                rect.stroke.color == tokens.error && rect.stroke.width > 0.0
            }
            _ => false,
        })
    };

    let mut elevated = TestServices::new(root.clone());
    elevated.static_cursor_install = true;
    elevated.cursor_base_size = Some(48);
    let mut app =
        SettingsApp::with_services(root.join("a.json"), Arc::new(elevated)).expect("injected GUI");
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);
    app.config.shell_cursor_fallback = true;
    assert!(
        render(&mut app, tokens).contains(warning),
        "warning should render when CursorBaseSize > 32 and fallback mode is enabled"
    );
    assert!(
        has_warning_stroke(&mut app, tokens),
        "warning should be drawn as the same red-bordered notice box as the remote compatibility warning"
    );
    app.config.shell_cursor_fallback = false;
    assert!(!render(&mut app, tokens).contains(warning));

    let mut default_size = TestServices::new(root.clone());
    default_size.static_cursor_install = true;
    default_size.cursor_base_size = Some(32);
    let mut app = SettingsApp::with_services(root.join("b.json"), Arc::new(default_size))
        .expect("injected GUI");
    app.config.shell_cursor_fallback = true;
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);
    assert!(!render(&mut app, tokens).contains(warning));

    let mut unsupported = TestServices::new(root.clone());
    unsupported.static_cursor_install = true;
    unsupported.cursor_base_size = None;
    let mut app = SettingsApp::with_services(root.join("c.json"), Arc::new(unsupported))
        .expect("injected GUI");
    app.config.shell_cursor_fallback = true;
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);
    assert!(!render(&mut app, tokens).contains(warning));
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
    assert!(text.contains("Privilégios elevados: N/D"));
    assert!(text.contains("DPI do sistema: N/D"));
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
    app.config.invert_cursor_paths = true;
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
    for (slot, id) in [
        ("click_left", "click-sparks"),
        ("move", "kinetic-ink"),
        ("idle", "context-breathe"),
        ("busy", "context-pulse"),
    ] {
        app.config.motion_bindings.insert(slot.into(), id.into());
    }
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

#[test]
#[allow(clippy::expect_used)]
fn gui_startup_lock_timeout_auto_recovers_without_user_input_and_syncs_derived_state() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-lock-recover-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let packs_dir = root.join("packs");
    fs::create_dir_all(&packs_dir).expect("create packs dir");

    let pack_a = packs_dir.join("A.ffcpack");
    fs::write(
        &pack_a,
        include_str!("../../../../assets/packs/filide-cursor.ffcpack"),
    )
    .expect("write pack A");
    let motion_extra = packs_dir.join("fluctus-extra.ffmpack");
    fs::write(
        &motion_extra,
        include_str!("../../../../assets/packs/fluctus-extra.ffmpack"),
    )
    .expect("write extra motion pack");

    let pack_a_str = pack_a.to_string_lossy().into_owned();
    let motion_extra_str = motion_extra.to_string_lossy().into_owned();
    let cfg_path = root.join("config.json");
    let mut disk_cfg = Config {
        theme: ThemeVariant::Dark,
        cursor_seed_color: [12, 34, 56],
        cursor_size_scale: 1.5,
        max_fps: 165,
        exclude_from_capture: true,
        auto_check_updates: false,
        pack_path: Some(pack_a_str.clone()),
        enabled_cursor_packs: vec![pack_a_str.clone()],
        motion_pack_path: Some(motion_extra_str.clone()),
        enabled_motion_packs: vec![motion_extra_str.clone()],
        extra_protected_shell_classes: vec!["CustomShellClass".to_owned()],
        disabled_protected_shell_classes: vec!["TaskListThumbnailWnd".to_owned()],
        ..Config::default()
    };
    disk_cfg.hotkeys.toggle_pause = "Ctrl+Alt+F9".to_owned();
    disk_cfg
        .motion_bindings
        .insert("move".to_owned(), "extra-comet".to_owned());
    save_config(&cfg_path, &disk_cfg).expect("write initial disk config");

    // Hold the real OS cross-process lock so GUI startup hits `TimedOut`.
    let lock_guard = cursor_platform::config_store::acquire_config_lock(
        &cfg_path,
        std::time::Duration::from_secs(1),
    )
    .expect("acquire real OS config lock");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("GUI starts cleanly in PendingRetry state");
    assert!(!app.is_config_ready());
    assert!(matches!(
        app.config_load_state,
        ConfigLoadState::PendingRetry { .. }
    ));
    assert!(app.last_config_sig.is_none());

    // Without user input, a headless frame must schedule a finite automatic repaint and
    // render the banner/disabled UI cleanly with no layout panic.
    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    let tokens = Md3Tokens::for_theme(app.config.theme, app.config.cursor_seed_color);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(960.0, 680.0),
        )),
        ..Default::default()
    };
    let out = ctx.run(raw.clone(), |ctx| {
        app.poll_config_load_recovery(ctx);
        shell::draw(&mut app, ctx, tokens);
    });
    let repaint_delay = out
        .viewport_output
        .values()
        .map(|vp| vp.repaint_delay)
        .min()
        .unwrap_or(std::time::Duration::MAX);
    assert!(
        repaint_delay <= std::time::Duration::from_secs(1),
        "expected automatic wakeup repaint while waiting for lock, got {repaint_delay:?}"
    );
    assert!(!app.is_config_ready());
    // While unloaded, UI-thread retry uses a short lock timeout so frames stay responsive.
    app.retry_config_load_now();
    let retry_started = Instant::now();
    let _ = ctx.run(raw.clone(), |ctx| {
        app.poll_config_load_recovery(ctx);
    });
    assert!(
        retry_started.elapsed() < std::time::Duration::from_millis(150),
        "UI-thread config recovery retry blocked too long: {:?}",
        retry_started.elapsed()
    );
    assert!(!app.is_config_ready());
    // Unloaded default (`auto_check_updates = true`) must not trigger update checks early.
    assert!(!app.updater.auto_check_triggered);

    // Release the OS lock and trigger the scheduled recovery frame with zero user input.
    drop(lock_guard);
    app.retry_config_load_now();
    let _ = ctx.run(raw, |ctx| {
        app.poll_config_load_recovery(ctx);
    });

    assert!(app.is_config_ready());
    assert!(!app.config.auto_check_updates);
    assert!(!app.updater.auto_check_triggered);
    assert_eq!(app.config.theme, ThemeVariant::Dark);
    assert_eq!(app.config.cursor_seed_color, [12, 34, 56]);
    assert!((app.config.cursor_size_scale - 1.5).abs() < f32::EPSILON);
    assert_eq!(app.config.max_fps, 165);
    assert!(app.config.exclude_from_capture);
    assert_eq!(app.config.enabled_cursor_packs, vec![pack_a_str.clone()]);
    assert_eq!(app.config.enabled_motion_packs, vec![motion_extra_str]);
    assert_eq!(app.config.hotkeys.toggle_pause, "Ctrl+Alt+F9");
    assert_eq!(
        app.config.motion_bindings.get("move").map(String::as_str),
        Some("extra-comet")
    );
    assert_eq!(
        app.config.extra_protected_shell_classes,
        vec!["CustomShellClass".to_owned()]
    );
    assert_eq!(
        app.config.disabled_protected_shell_classes,
        vec!["TaskListThumbnailWnd".to_owned()]
    );
    assert_eq!(
        serde_json::to_value(&app.last_saved_config).expect("serialize baseline"),
        serde_json::to_value(&app.config).expect("serialize loaded config")
    );
    assert_eq!(app.last_config_sig, config_file_signature(&cfg_path));
    assert_eq!(
        app.motion_registry.source_of("extra-comet"),
        Some("Fluctus Extra")
    );
    assert_eq!(app.last_seen_static, app.current_static_key());
    assert!(!app.static_sync_prompt_visible);

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_startup_lock_timeout_preserves_existing_pack_a_when_user_attempts_enabling_b() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-lock-pack-ab-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let packs_dir = root.join("packs");
    fs::create_dir_all(&packs_dir).expect("create packs dir");

    let pack_a = packs_dir.join("A.ffcpack");
    let pack_b = packs_dir.join("B.ffcpack");
    let sample_pack = include_str!("../../../../assets/packs/filide-cursor.ffcpack");
    fs::write(&pack_a, sample_pack).expect("write A.ffcpack");
    fs::write(&pack_b, sample_pack).expect("write B.ffcpack");
    let pack_a_str = pack_a.to_string_lossy().into_owned();
    let pack_b_str = pack_b.to_string_lossy().into_owned();

    let cfg_path = root.join("config.json");
    let disk_cfg = Config {
        pack_path: Some(pack_a_str.clone()),
        enabled_cursor_packs: vec![pack_a_str.clone()],
        ..Config::default()
    };
    save_config(&cfg_path, &disk_cfg).expect("write disk config with A");

    let lock_guard = cursor_platform::config_store::acquire_config_lock(
        &cfg_path,
        std::time::Duration::from_secs(1),
    )
    .expect("acquire lock");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("GUI starts in PendingRetry");
    assert!(!app.is_config_ready());

    // Even if code attempts to enable B or flush dirty edits before real config is loaded,
    // both helper guards and `persist_merged_config` refuse to write a default-based snapshot.
    app.toggle_local_marketplace_pack(
        marketplace::CommunityPackKind::Cursor,
        pack_b_str.clone(),
        "B",
        true,
    );
    app.import_and_activate_pack(&pack_b);
    app.config.enabled_cursor_packs = vec![pack_b_str.clone()];
    app.dirty = true;
    assert!(app.persist_merged_config().is_err());

    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.flush_pending_config_saves(ctx);
    });
    assert!(!app.dirty);

    // Release lock: disk must still have ONLY `[A]`, never overwritten by `[B]`.
    drop(lock_guard);
    let untouched = load_config(&cfg_path).expect("load untouched disk");
    assert_eq!(untouched.enabled_cursor_packs, vec![pack_a_str.clone()]);

    // Recover real config automatically, then enable B cleanly -> disk has `[A, B]`.
    app.retry_config_load_now();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.poll_config_load_recovery(ctx);
    });
    assert!(app.is_config_ready());
    assert_eq!(app.config.enabled_cursor_packs, vec![pack_a_str.clone()]);

    app.toggle_local_marketplace_pack(
        marketplace::CommunityPackKind::Cursor,
        pack_b_str.clone(),
        "B",
        true,
    );
    app.save();

    let final_disk = load_config(&cfg_path).expect("load final disk");
    assert_eq!(
        final_disk.enabled_cursor_packs,
        vec![pack_a_str.clone(), pack_b_str.clone()]
    );
    assert_eq!(
        app.config.enabled_cursor_packs,
        vec![pack_a_str, pack_b_str]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_startup_lock_timeout_blocks_resize_and_exit_flush_from_overwriting_disk() {
    use crate::test_services::TestServices;
    let root =
        std::env::temp_dir().join(format!("ffc-gui-lock-resize-exit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");

    let disk_cfg = Config {
        max_fps: 165,
        gui_window_size: Some([1200.0, 800.0]),
        enabled_cursor_packs: vec!["A.ffcpack".to_owned()],
        pack_path: Some("A.ffcpack".to_owned()),
        ..Config::default()
    };
    save_config(&cfg_path, &disk_cfg).expect("write disk config");

    let lock_guard = cursor_platform::config_store::acquire_config_lock(
        &cfg_path,
        std::time::Duration::from_secs(1),
    )
    .expect("acquire lock");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("GUI starts in PendingRetry");
    assert!(!app.is_config_ready());

    // Simulate resizing and closing the window before config load recovers.
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.track_window_resize(egui::vec2(1050.0, 720.0), false, ctx);
    });
    assert!(app.pending_window_size.is_none());
    assert!(!app.save_window_size([1050.0, 720.0]));

    // Even if `pending_window_size` / `dirty` were set and the lock releases before `on_exit`,
    // `on_exit` must still refuse to write while `!is_config_ready()`.
    app.pending_window_size = Some(([1050.0, 720.0], Instant::now()));
    app.config.max_fps = 60;
    app.dirty = true;
    drop(lock_guard);
    <SettingsApp as eframe::App>::on_exit(&mut app, None);

    let after_exit = load_config(&cfg_path).expect("reload disk after blocked exit");
    assert_eq!(after_exit.max_fps, 165);
    assert_eq!(after_exit.gui_window_size, Some([1200.0, 800.0]));
    assert_eq!(
        after_exit.enabled_cursor_packs,
        vec!["A.ffcpack".to_owned()]
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_missing_config_allows_first_launch_and_normal_save() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-missing-first-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cfg_path = root.join("config.json");
    assert!(!cfg_path.exists());

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("GUI starts Ready when config file truly does not exist");
    assert!(app.is_config_ready());
    assert!(app.last_config_sig.is_none());

    app.config.max_fps = 120;
    app.config.enabled_cursor_packs = vec!["First.ffcpack".to_owned()];
    app.dirty = true;
    app.save();
    assert!(!app.dirty);
    assert_eq!(app.last_config_sig, config_file_signature(&cfg_path));

    let saved = load_config(&cfg_path).expect("reload newly created config");
    assert_eq!(saved.max_fps, 120);
    assert_eq!(saved.enabled_cursor_packs, vec!["First.ffcpack".to_owned()]);

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn gui_corrupted_json_enters_load_failed_protects_file_and_recovers_once_repaired() {
    use crate::test_services::TestServices;
    let root = std::env::temp_dir().join(format!("ffc-gui-corrupt-json-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create root");
    let cfg_path = root.join("config.json");
    let corrupted = "{ corrupted json !!!";
    fs::write(&cfg_path, corrupted).expect("write corrupted json");

    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("GUI starts cleanly in LoadFailed state");
    assert!(!app.is_config_ready());
    assert!(matches!(
        app.config_load_state,
        ConfigLoadState::LoadFailed { .. }
    ));
    assert!(app.status_text.contains("proteger o original"));

    // Rendering the error banner (even with a very long reason string) and disabled page
    // must wrap cleanly without panicking.
    app.config_load_state = ConfigLoadState::LoadFailed {
        reason: format!(
            "Arquivo de configuração corrompido (gravação pausada para proteger o original): {}",
            "x".repeat(240)
        ),
        next_check_after: Instant::now() + std::time::Duration::from_secs(1),
    };
    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    let tokens = Md3Tokens::for_theme(app.config.theme, app.config.cursor_seed_color);
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(960.0, 680.0),
        )),
        ..Default::default()
    };
    let _ = ctx.run(raw.clone(), |ctx| {
        shell::draw(&mut app, ctx, tokens);
    });

    // Save / resize / exit must NEVER overwrite the corrupted file with defaults.
    app.config.max_fps = 60;
    app.dirty = true;
    app.save();
    assert!(!app.save_window_size([1100.0, 740.0]));
    <SettingsApp as eframe::App>::on_exit(&mut app, None);
    assert_eq!(
        fs::read_to_string(&cfg_path).expect("read corrupted file"),
        corrupted
    );

    // Once repaired externally, recovery reloads the real config and returns to Ready.
    let repaired = Config {
        max_fps: 144,
        enabled_cursor_packs: vec!["Recovered.ffcpack".to_owned()],
        pack_path: Some("Recovered.ffcpack".to_owned()),
        ..Config::default()
    };
    save_config(&cfg_path, &repaired).expect("write repaired config");
    app.retry_config_load_now();
    let _ = ctx.run(raw, |ctx| {
        app.poll_config_load_recovery(ctx);
    });
    assert!(app.is_config_ready());
    assert_eq!(app.config.max_fps, 144);
    assert_eq!(
        app.config.enabled_cursor_packs,
        vec!["Recovered.ffcpack".to_owned()]
    );
    assert_eq!(app.last_config_sig, config_file_signature(&cfg_path));

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn context_state_test_strip_renders_all_tabs_without_panic_and_maps_preview_kinds() {
    use crate::test_services::TestServices;

    assert!(!ContextStateTab::Idle.needs_test_strip());
    assert!(ContextStateTab::Dragging.needs_test_strip());
    assert!(ContextStateTab::TextSelecting.needs_test_strip());
    assert!(ContextStateTab::HoverLink.needs_test_strip());
    assert!(ContextStateTab::Busy.needs_test_strip());

    assert_eq!(
        ContextStateTab::Idle.preview_cursor_kind(),
        CursorKind::Normal
    );
    assert_eq!(
        ContextStateTab::Dragging.preview_cursor_kind(),
        CursorKind::Grabbing
    );
    assert_eq!(
        ContextStateTab::TextSelecting.preview_cursor_kind(),
        CursorKind::Text
    );
    assert_eq!(
        ContextStateTab::HoverLink.preview_cursor_kind(),
        CursorKind::Pointer
    );
    assert_eq!(
        ContextStateTab::Busy.preview_cursor_kind(),
        CursorKind::Wait
    );

    let root = std::env::temp_dir().join(format!("ffc-context-strip-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let services = Arc::new(TestServices::new(root.clone()));
    let mut app =
        SettingsApp::with_services(root.join("config.json"), services).expect("injected GUI");
    let ctx = egui::Context::default();
    install_filide_font(&ctx);

    let context_motion_id = app
        .motion_registry
        .motions_for(MotionEventKind::Context)
        .first()
        .map(|m| m.id.clone())
        .expect("at least one built-in context motion");

    for tab in [
        ContextStateTab::Idle,
        ContextStateTab::Dragging,
        ContextStateTab::TextSelecting,
        ContextStateTab::HoverLink,
        ContextStateTab::Busy,
    ] {
        app.config
            .motion_bindings
            .insert(tab.slot().to_owned(), context_motion_id.clone());
    }
    app.button_tab = ButtonAnimTab::Context;

    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let tokens = Md3Tokens::for_theme(theme, app.config.cursor_seed_color);
        for size in [egui::vec2(900.0, 700.0), egui::vec2(680.0, 560.0)] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            for tab in [
                ContextStateTab::Idle,
                ContextStateTab::Dragging,
                ContextStateTab::TextSelecting,
                ContextStateTab::HoverLink,
                ContextStateTab::Busy,
            ] {
                app.context_state_tab = tab;
                let _ = ctx.run(raw.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            app.render_buttons(ui, tokens);
                        });
                    });
                });
            }
        }
    }

    let _ = fs::remove_dir_all(&root);
}

#[test]
#[allow(clippy::expect_used)]
fn apply_motion_pack_presets_binds_all_slots_and_enables_switches() {
    const FIXTURE: &str = r#"{
      "format_version": 3,
      "name": "Preset Fixture",
      "version": "3.1.0",
      "motions": [
        { "id": "fx-move", "name": "Move", "applies_to": ["move"], "overlay_paths": [{ "shape": "arc", "radius": 16.0, "start_deg": 0.0, "sweep_deg": 90.0 }] },
        { "id": "fx-switch", "name": "Switch", "applies_to": ["switch"], "overlay_paths": [{ "shape": "arc", "radius": 14.0, "start_deg": 0.0, "sweep_deg": 360.0 }] },
        { "id": "fx-click", "name": "Click", "applies_to": ["click"], "overlay_paths": [{ "shape": "arc", "radius": 12.0, "start_deg": 0.0, "sweep_deg": 180.0 }] },
        { "id": "fx-dbl", "name": "Double", "applies_to": ["double_click"], "overlay_paths": [{ "shape": "arc", "radius": 18.0, "start_deg": 0.0, "sweep_deg": 360.0 }] },
        { "id": "fx-hold", "name": "Hold", "applies_to": ["long_press"], "overlay_paths": [{ "shape": "arc", "radius": 20.0, "start_deg": 0.0, "sweep_deg": 240.0 }] },
        { "id": "fx-scroll", "name": "Scroll", "applies_to": ["scroll"], "overlay_paths": [{ "shape": "arc", "radius": 16.0, "start_deg": 0.0, "sweep_deg": 120.0 }] },
        { "id": "fx-finder", "name": "Finder", "applies_to": ["finder"], "overlay_paths": [{ "shape": "arc", "radius": 22.0, "start_deg": 0.0, "sweep_deg": 360.0 }] },
        { "id": "fx-ctx", "name": "Context", "applies_to": ["context"], "overlay_paths": [{ "shape": "arc", "radius": 15.0, "start_deg": 0.0, "sweep_deg": 360.0 }] }
      ],
      "presets": {
        "move": { "motion": "fx-move" },
        "switch": { "motion": "fx-switch", "duration_ms": 260 },
        "click_left": { "motion": "fx-click" },
        "click_right": { "motion": "fx-click" },
        "click_middle": { "motion": "fx-click" },
        "double_click_left": { "motion": "fx-dbl" },
        "double_click_right": { "motion": "fx-dbl" },
        "double_click_middle": { "motion": "fx-dbl" },
        "long_press_left": { "motion": "fx-hold" },
        "long_press_right": { "motion": "fx-hold" },
        "long_press_middle": { "motion": "fx-hold" },
        "scroll": { "motion": "fx-scroll" },
        "finder": { "motion": "fx-finder" },
        "hover-link": { "motion": "fx-ctx" },
        "busy": { "motion": "fx-ctx" },
        "dragging": { "motion": "fx-ctx" },
        "text-selecting": { "motion": "fx-ctx" }
      }
    }"#;
    let pack = cursor_core::MotionPack::from_json_str(FIXTURE).expect("valid fixture pack");
    let mut cfg = Config::default();
    cfg.inertia.enabled = false;
    cfg.transition.enabled = false;
    cfg.scroll.enabled = false;
    cfg.finder.enabled = false;
    cfg.click_feedback.left = cursor_core::ButtonAction::None;
    let applied = crate::pack_io::apply_motion_pack_presets(&mut cfg, &pack);
    assert_eq!(applied, 17);
    assert_eq!(cfg.bound_motion_id("idle"), None);
    assert!(cfg.inertia.enabled);
    assert!(cfg.transition.enabled);
    assert!(cfg.scroll.enabled);
    assert!(cfg.finder.enabled);
    assert_ne!(cfg.click_feedback.left, cursor_core::ButtonAction::None);
    assert!(cfg.gestures.double_click_enabled_left);
    assert!(cfg.gestures.double_click_enabled_right);
    assert!(cfg.gestures.double_click_enabled_middle);
    assert!(cfg.gestures.long_press_enabled_left);
    assert!(cfg.gestures.long_press_enabled_right);
    assert!(cfg.gestures.long_press_enabled_middle);
    assert_eq!(cfg.bound_motion_id("move"), Some("fx-move"));
    assert_eq!(cfg.bound_motion_id("scroll"), Some("fx-scroll"));
    assert_eq!(cfg.bound_motion_id("finder"), Some("fx-finder"));
    assert_eq!(cfg.bound_motion_id("hover-link"), Some("fx-ctx"));
    assert_eq!(cfg.bound_motion_id("busy"), Some("fx-ctx"));
}

#[test]
#[allow(clippy::expect_used)]
fn reset_motion_and_full_defaults_update_state_and_render_cleanly() {
    use crate::test_services::TestServices;
    use cursor_core::{MotionStyle, ParamValue, TransitionStyle};

    let root = std::env::temp_dir().join(format!("ffc-gui-reset-defaults-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create root");
    let cfg_path = root.join("config.json");
    let mut app =
        SettingsApp::with_services(cfg_path.clone(), Arc::new(TestServices::new(root.clone())))
            .expect("create app");

    app.config
        .motion_bindings
        .insert("move".to_owned(), "custom-move".to_owned());
    app.config
        .motion_bindings
        .insert("scroll".to_owned(), "custom-scroll".to_owned());
    app.config
        .motion_bindings
        .insert("idle".to_owned(), "custom-idle".to_owned());
    app.config
        .motion_param_overrides
        .entry("custom-move".to_owned())
        .or_default()
        .insert("strength".to_owned(), ParamValue::Float(1.4));
    app.config.gestures.double_click_enabled_left = true;
    app.config.gestures.long_press_enabled_left = true;
    app.config.inertia.style = MotionStyle::FollowHeading;
    app.config.transition.style = TransitionStyle::ScalePop;
    app.config.theme = ThemeVariant::Dark;
    app.config.cursor_size_scale = 1.5;
    app.config.max_fps = 90;
    app.config.gui_window_size = Some([1100.0, 740.0]);
    app.config.static_sync_revision = 7;
    app.config.enabled_cursor_packs = vec!["x.ffcpack".to_owned()];
    app.config.enabled_motion_packs = vec!["y.ffmpack".to_owned()];

    app.apply_motion_default_reset();
    assert!(app.config.motion_bindings.is_empty());
    assert!(app.config.motion_param_overrides.is_empty());
    assert!(!app.config.gestures.double_click_enabled_left);
    assert!(!app.config.gestures.long_press_enabled_left);
    assert_eq!(app.config.inertia.style, MotionStyle::AnchoredDrag);
    assert_eq!(app.config.transition.style, TransitionStyle::PathMorph);
    // Appearance, scaling, performance, and enabled packs stay intact.
    assert_eq!(app.config.theme, ThemeVariant::Dark);
    assert_eq!(app.config.cursor_size_scale, 1.5);
    assert_eq!(app.config.max_fps, 90);
    assert_eq!(
        app.config.enabled_motion_packs,
        vec!["y.ffmpack".to_owned()]
    );

    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let tokens = Md3Tokens::for_theme(theme, app.config.cursor_seed_color);
        for size in [egui::vec2(680.0, 560.0), egui::vec2(960.0, 700.0)] {
            let raw_input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            for confirm in [false, true] {
                app.confirm_reset_all_config = confirm;
                let _ = ctx.run(raw_input.clone(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            app.render_appearance(ui, tokens);
                            app.render_performance(ui, tokens);
                        });
                    });
                });
            }
        }
    }

    app.apply_full_default_reset();
    assert_eq!(app.config.theme, ThemeVariant::Light);
    assert_eq!(app.config.cursor_size_scale, 1.0);
    assert_eq!(app.config.max_fps, 144);
    assert!(app.config.enabled_cursor_packs.is_empty());
    assert!(app.config.enabled_motion_packs.is_empty());
    assert!(app.config.motion_bindings.is_empty());
    assert!(!app.confirm_reset_all_config);
    // Window size and static sync revision survive full reset.
    assert_eq!(app.config.gui_window_size, Some([1100.0, 740.0]));
    assert_eq!(app.config.static_sync_revision, 7);

    let disk_cfg: Config =
        serde_json::from_str(&fs::read_to_string(&cfg_path).expect("read saved config"))
            .expect("parse saved config");
    assert_eq!(disk_cfg.theme, ThemeVariant::Light);
    assert_eq!(disk_cfg.cursor_size_scale, 1.0);
    assert_eq!(disk_cfg.max_fps, 144);
    assert!(disk_cfg.enabled_cursor_packs.is_empty());
    assert!(disk_cfg.enabled_motion_packs.is_empty());
    assert!(disk_cfg.motion_bindings.is_empty());
    assert_eq!(disk_cfg.gui_window_size, Some([1100.0, 740.0]));
    assert_eq!(disk_cfg.static_sync_revision, 7);

    let _ = fs::remove_dir_all(&root);
}
