use super::{cursor_card_meta_parts, motion_card_meta_parts};
use crate::marketplace::{CommunityPackEntry, CommunityPackKind};
use cursor_core::PackCapabilities;

#[allow(clippy::expect_used)]
fn cursor_entry(min_version: Option<&str>) -> CommunityPackEntry {
    let raw = serde_json::json!({
        "type": "cursor",
        "name": "Example",
        "version": "1.0.0",
        "light_count": 30,
        "dark_count": 30,
        "supports_seed": true,
        "supports_path_invert": true,
        "min_ffc_version": min_version,
    });
    serde_json::from_value(raw).expect("parse cursor entry")
}

#[test]
fn compatible_version_hides_requirement_and_shows_capabilities() {
    let parts = cursor_card_meta_parts(
        cursor_core::Language::ZhCn,
        &cursor_entry(Some("1.0.0")),
        None,
    );
    assert!(parts.contains(&"亮色 30 + 暗色 30".to_owned()));
    assert!(parts.contains(&"支持种子色".to_owned()));
    assert!(parts.contains(&"支持反色".to_owned()));
    assert!(!parts.iter().any(|p| p.contains("要求")));
}

#[test]
fn incompatible_version_shows_requirement() {
    let parts = cursor_card_meta_parts(
        cursor_core::Language::ZhCn,
        &cursor_entry(Some("99.0.0")),
        None,
    );
    assert!(parts.contains(&"要求 ≥ v99.0.0".to_owned()));
}

#[test]
fn fixed_palette_without_invert_shows_fixed_colors() {
    let mut entry = cursor_entry(None);
    entry.supports_seed = Some(false);
    entry.supports_path_invert = Some(false);
    let parts = cursor_card_meta_parts(cursor_core::Language::ZhCn, &entry, None);
    assert!(parts.contains(&"固定配色".to_owned()));
    assert!(!parts.contains(&"支持种子色".to_owned()));
    assert!(!parts.contains(&"支持反色".to_owned()));
}

#[test]
fn falls_back_to_installed_stats_when_index_fields_missing() {
    let mut entry = cursor_entry(None);
    entry.light_count = None;
    entry.dark_count = None;
    entry.supports_seed = None;
    entry.supports_path_invert = None;
    let caps = PackCapabilities {
        supports_seed: true,
        supports_path_invert: true,
    };
    let parts = cursor_card_meta_parts(cursor_core::Language::ZhCn, &entry, Some((30, 30, caps)));
    assert!(parts.contains(&"亮色 30 + 暗色 30".to_owned()));
    assert!(parts.contains(&"支持种子色".to_owned()));
    assert!(parts.contains(&"支持反色".to_owned()));
}

#[test]
#[allow(clippy::expect_used)]
fn motion_entries_do_not_get_cursor_metadata() {
    let raw = serde_json::json!({
        "type": "motion",
        "name": "Motion",
        "version": "1.0.0",
        "min_ffc_version": "99.0.0",
    });
    let entry: CommunityPackEntry = serde_json::from_value(raw).expect("parse motion entry");
    assert_eq!(entry.kind, CommunityPackKind::Motion);
    assert!(cursor_card_meta_parts(cursor_core::Language::ZhCn, &entry, None).is_empty());
}

#[test]
#[allow(clippy::expect_used)]
fn motion_capabilities_and_events_render_compact_labels() {
    let raw = serde_json::json!({
        "type": "motion",
        "name": "Motion V2",
        "version": "2.0.0",
        "events": ["move", "click", "context"],
        "uses_declarative_waves": true,
        "uses_physical_inputs": true,
        "uses_effects": true,
        "uses_operators": false,
        "min_ffc_version": "99.0.0",
    });
    let entry: CommunityPackEntry = serde_json::from_value(raw).expect("parse motion entry");
    let parts = motion_card_meta_parts(cursor_core::Language::ZhCn, &entry);
    assert!(parts.contains(&"覆盖：移动/点击/状态".to_owned()));
    assert!(parts.contains(&"声明式波形".to_owned()));
    assert!(parts.contains(&"物理输入".to_owned()));
    assert!(parts.contains(&"特效通道".to_owned()));
    assert!(!parts.contains(&"内置算子".to_owned()));
    assert!(parts.contains(&"要求 ≥ v99.0.0".to_owned()));
}

#[test]
#[allow(clippy::expect_used)]
fn marketplace_page_renders_with_stats_and_sort_modes_without_panic() {
    use crate::marketplace::{CommunityIndex, CommunityStats, MarketSort};
    use crate::md3_theme::{install_filide_font, Md3Tokens};
    use crate::{NavPage, SettingsApp};
    use cursor_core::ThemeVariant;
    use eframe::egui;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let config_path = std::env::temp_dir().join(format!("ffc_market_render_test_{stamp}.json"));
    let mut app = SettingsApp::new(config_path.clone()).expect("SettingsApp::new");
    app.page = NavPage::Marketplace;

    let index: CommunityIndex = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "packs": [
            {
                "type": "cursor",
                "name": "Alpha",
                "version": "1.0.0",
                "author": "alice",
                "directory": "cursor-packs/alice-alpha",
                "file": "cursor-packs/alice-alpha/alpha.ffcpack",
                "size_bytes": 10240
            },
            {
                "type": "motion",
                "name": "Beta",
                "version": "2.0.0",
                "author": "bob",
                "directory": "motion-packs/bob-beta",
                "file": "motion-packs/bob-beta/beta.ffmpack",
                "size_bytes": 20480
            }
        ]
    }))
    .expect("index");
    let stats: CommunityStats = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "release_tag": "packs-dist",
        "app": {
            "repo": "FloranceYeh/Filide-Fluctus-Cursor",
            "total_downloads": 1234,
            "latest_tag": "v2.3.0",
            "latest_downloads": 321
        },
        "packs": {
            "cursor-packs/alice-alpha": { "downloads": 12 },
            "motion-packs/bob-beta": { "downloads": 1500 }
        }
    }))
    .expect("stats");
    app.marketplace.set_index_for_test(index);
    app.marketplace.set_stats_for_test(stats);

    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    let tokens = Md3Tokens::for_theme(ThemeVariant::Light, app.config.cursor_seed_color);

    for sort in [MarketSort::Default, MarketSort::Downloads] {
        app.marketplace.sort = sort;
        for (w, h) in [(760.0, 560.0), (1280.0, 860.0)] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.render_marketplace(ui, tokens);
                });
            });
        }
    }
    let _ = std::fs::remove_file(config_path);
}

#[test]
#[allow(clippy::expect_used)]
fn updating_packs_preserves_enable_state_and_layer_order() {
    use crate::marketplace::{CommunityPackEntry, InstalledPackOutcome};
    use crate::SettingsApp;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc_market_preserve_test_{stamp}"));
    let _ = std::fs::remove_dir_all(&dir);
    let packs_dir = dir.join("packs");
    std::fs::create_dir_all(&packs_dir).expect("create packs dir");
    let config_path = dir.join("config.json");
    let mut app = SettingsApp::new(config_path).expect("SettingsApp::new");
    app.packs_dir = packs_dir.clone();

    let cursor_a = packs_dir.join("a.ffcpack");
    let cursor_b = packs_dir.join("b.ffcpack");
    let motion_disabled = packs_dir.join("m.ffmpack");
    let attach_a = packs_dir.join("a.ffapack");
    let attach_b = packs_dir.join("b.ffapack");

    let cursor_a_str = cursor_a.to_string_lossy().into_owned();
    let cursor_b_str = cursor_b.to_string_lossy().into_owned();
    let attach_a_str = attach_a.to_string_lossy().into_owned();
    let attach_b_str = attach_b.to_string_lossy().into_owned();

    app.config.enabled_cursor_packs = vec![cursor_a_str.clone(), cursor_b_str.clone()];
    app.config.pack_path = Some(cursor_b_str.clone());
    app.config.enabled_motion_packs.clear();
    app.config.motion_pack_path = None;
    app.config.enabled_attachment_packs = vec![attach_a_str.clone(), attach_b_str.clone()];

    // Update bottom active cursor pack A -> order [A, B] must be preserved.
    let entry_ca: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "cursor", "name": "Cursor A", "version": "1.1.0",
        "file": "cursor-packs/a/a.ffcpack",
    }))
    .expect("cursor entry");
    app.dirty = false;
    app.apply_installed_marketplace_pack(InstalledPackOutcome {
        entry: entry_ca,
        path: cursor_a,
        preserve_activation: true,
    });
    assert_eq!(
        app.config.enabled_cursor_packs,
        vec![cursor_a_str.clone(), cursor_b_str.clone()]
    );
    assert_eq!(app.config.pack_path.as_deref(), Some(cursor_b_str.as_str()));
    assert!(app.dirty);

    // Update disabled motion pack M -> must stay disabled.
    let entry_m: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "motion", "name": "Motion M", "version": "2.0.0",
        "file": "motion-packs/m/m.ffmpack",
    }))
    .expect("motion entry");
    app.dirty = false;
    app.apply_installed_marketplace_pack(InstalledPackOutcome {
        entry: entry_m.clone(),
        path: motion_disabled.clone(),
        preserve_activation: true,
    });
    assert!(app.config.enabled_motion_packs.is_empty());
    assert!(app.config.motion_pack_path.is_none());
    assert!(!app.dirty);

    // Update bottom active attachment pack A -> order [A, B] must be preserved.
    let entry_aa: CommunityPackEntry = serde_json::from_value(serde_json::json!({
        "type": "attachment", "name": "Attach A", "version": "1.2.0",
        "file": "attachment-packs/a/a.ffapack",
    }))
    .expect("attachment entry");
    app.dirty = false;
    app.apply_installed_marketplace_pack(InstalledPackOutcome {
        entry: entry_aa,
        path: attach_a,
        preserve_activation: true,
    });
    assert_eq!(
        app.config.enabled_attachment_packs,
        vec![attach_a_str, attach_b_str]
    );
    assert!(app.dirty);

    // Fresh install (preserve_activation = false) still enables the pack at top.
    app.apply_installed_marketplace_pack(InstalledPackOutcome {
        entry: entry_m,
        path: motion_disabled.clone(),
        preserve_activation: false,
    });
    assert_eq!(
        app.config.enabled_motion_packs,
        vec![motion_disabled.to_string_lossy().into_owned()]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[allow(clippy::expect_used)]
fn marketplace_page_renders_update_all_and_ignores_locally_newer_packs() {
    use crate::marketplace::{CommunityIndex, MarketInstallFilter};
    use crate::md3_theme::{install_filide_font, Md3Tokens};
    use crate::pack_io::{MotionPackListEntry, PackListEntry};
    use crate::{NavPage, SettingsApp};
    use cursor_core::ThemeVariant;
    use eframe::egui;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ffc_market_update_ui_{stamp}"));
    let _ = std::fs::remove_dir_all(&dir);
    let packs_dir = dir.join("packs");
    std::fs::create_dir_all(&packs_dir).expect("packs dir");
    let config_path = dir.join("config.json");
    let mut app = SettingsApp::new(config_path).expect("SettingsApp::new");
    app.packs_dir = packs_dir.clone();
    app.page = NavPage::Marketplace;

    app.installed_packs = vec![
        PackListEntry {
            path: Some(packs_dir.join("outdated.ffcpack")),
            name: "Outdated".to_owned(),
            version: "1.0.0".to_owned(),
            capabilities: PackCapabilities::default(),
            light_count: 30,
            dark_count: 30,
            min_ffc_version: None,
            error: None,
        },
        PackListEntry {
            path: Some(packs_dir.join("equal.ffcpack")),
            name: "Equal".to_owned(),
            version: "2.0.0".to_owned(),
            capabilities: PackCapabilities::default(),
            light_count: 30,
            dark_count: 30,
            min_ffc_version: None,
            error: None,
        },
    ];
    app.installed_motion_packs = vec![MotionPackListEntry {
        path: Some(packs_dir.join("newer.ffmpack")),
        name: "Locally Newer".to_owned(),
        version: "4.0.1".to_owned(),
        motion_count: 1,
        preset_count: 0,
        min_ffc_version: None,
        error: None,
    }];

    let index: CommunityIndex = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "packs": [
            {
                "type": "cursor", "name": "Outdated", "version": "1.2.0",
                "directory": "cursor-packs/outdated", "file": "cursor-packs/outdated/outdated.ffcpack",
            },
            {
                "type": "cursor", "name": "Equal", "version": "2.0.0",
                "directory": "cursor-packs/equal", "file": "cursor-packs/equal/equal.ffcpack",
            },
            {
                "type": "motion", "name": "Locally Newer", "version": "4.0.0",
                "directory": "motion-packs/newer", "file": "motion-packs/newer/newer.ffmpack",
            }
        ]
    }))
    .expect("index");
    app.marketplace.set_index_for_test(index);

    // Ensure `is_newer_version` filters out equal and locally newer packs.
    let outdated = app.marketplace.index().expect("idx").packs[0].clone();
    let equal = app.marketplace.index().expect("idx").packs[1].clone();
    let locally_newer = app.marketplace.index().expect("idx").packs[2].clone();
    assert!(crate::marketplace::is_newer_version(
        &outdated.version,
        app.installed_version_for_entry(&outdated).expect("v")
    ));
    assert!(!crate::marketplace::is_newer_version(
        &equal.version,
        app.installed_version_for_entry(&equal).expect("v")
    ));
    assert!(!crate::marketplace::is_newer_version(
        &locally_newer.version,
        app.installed_version_for_entry(&locally_newer).expect("v")
    ));

    let ctx = egui::Context::default();
    install_filide_font(&ctx);
    for theme in [ThemeVariant::Light, ThemeVariant::Dark] {
        let tokens = Md3Tokens::for_theme(theme, app.config.cursor_seed_color);
        for filter in [MarketInstallFilter::All, MarketInstallFilter::HasUpdate] {
            app.marketplace.install_filter = filter;
            for (w, h) in [(680.0, 560.0), (1120.0, 760.0)] {
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.render_marketplace(ui, tokens);
                    });
                });
            }
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}
