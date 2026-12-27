use super::*;

#[test]
fn custom_rule_overrides_builtin_and_disable_works() {
    let Some(zoom_def) = BUILTIN_FINGERPRINTS.first() else {
        return;
    };
    let mut cfg = FingerprintConfigFile::default();

    // Default built-in matches ZoomIn.
    let reg = cfg.build_registry();
    assert_eq!(
        reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
        Some(zoom_def.kind)
    );

    // Override built-in target kind to Copy.
    cfg.upsert_override(BuiltinFingerprintOverride {
        exact_hash: zoom_def.fingerprint.exact_hash,
        target_kind: Some(CursorKind::Copy.id().to_owned()),
        enabled: Some(true),
        min_similarity: None,
    });
    let reg = cfg.build_registry();
    assert_eq!(
        reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
        Some(CursorKind::Copy)
    );

    // Disable built-in entirely.
    cfg.upsert_override(BuiltinFingerprintOverride {
        exact_hash: zoom_def.fingerprint.exact_hash,
        target_kind: None,
        enabled: Some(false),
        min_similarity: None,
    });
    let reg = cfg.build_registry();
    assert_eq!(reg.match_fingerprint(&zoom_def.fingerprint), None);

    // Custom rule takes precedence even over built-in.
    cfg.remove_override(zoom_def.fingerprint.exact_hash);
    cfg.custom.push(CustomFingerprintEntry::from_captured(
        "custom-test",
        CursorKind::ColResize,
        zoom_def.fingerprint,
    ));
    let reg = cfg.build_registry();
    assert_eq!(
        reg.match_fingerprint(&zoom_def.fingerprint).map(|(k, _)| k),
        Some(CursorKind::ColResize)
    );
}

#[test]
// Fixture creation and required values are assertions in this test.
#[allow(clippy::expect_used)]
fn json_round_trip_preserves_custom_and_overrides() {
    let tmp = std::env::temp_dir().join(format!("ffc-fp-store-test-{}.json", std::process::id()));
    let _ = fs::remove_file(&tmp);

    let Some(zoom_def) = BUILTIN_FINGERPRINTS.first() else {
        return;
    };
    let mut cfg = FingerprintConfigFile::default();
    cfg.custom.push(CustomFingerprintEntry::from_captured(
        "figma-pen",
        CursorKind::Pen,
        zoom_def.fingerprint,
    ));
    cfg.upsert_override(BuiltinFingerprintOverride {
        exact_hash: zoom_def.fingerprint.exact_hash,
        target_kind: Some(CursorKind::Grab.id().to_owned()),
        enabled: Some(true),
        min_similarity: Some(0.92),
    });

    cfg.save(&tmp).expect("save should succeed");
    let loaded = FingerprintConfigFile::load(&tmp);
    assert_eq!(loaded, cfg);

    let _ = fs::remove_file(&tmp);
}
