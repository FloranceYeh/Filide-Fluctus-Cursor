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
    let parts = cursor_card_meta_parts(&cursor_entry(Some("1.0.0")), None);
    assert!(parts.contains(&"亮色 30 + 暗色 30".to_owned()));
    assert!(parts.contains(&"支持种子色".to_owned()));
    assert!(parts.contains(&"支持反色".to_owned()));
    assert!(!parts.iter().any(|p| p.contains("要求")));
}

#[test]
fn incompatible_version_shows_requirement() {
    let parts = cursor_card_meta_parts(&cursor_entry(Some("99.0.0")), None);
    assert!(parts.contains(&"要求 ≥ v99.0.0".to_owned()));
}

#[test]
fn fixed_palette_without_invert_shows_fixed_colors() {
    let mut entry = cursor_entry(None);
    entry.supports_seed = Some(false);
    entry.supports_path_invert = Some(false);
    let parts = cursor_card_meta_parts(&entry, None);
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
    let parts = cursor_card_meta_parts(&entry, Some((30, 30, caps)));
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
    assert!(cursor_card_meta_parts(&entry, None).is_empty());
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
    let parts = motion_card_meta_parts(&entry);
    assert!(parts.contains(&"覆盖：移动/点击/状态".to_owned()));
    assert!(parts.contains(&"声明式波形".to_owned()));
    assert!(parts.contains(&"物理输入".to_owned()));
    assert!(parts.contains(&"特效通道".to_owned()));
    assert!(!parts.contains(&"内置算子".to_owned()));
    assert!(parts.contains(&"要求 ≥ v99.0.0".to_owned()));
}
