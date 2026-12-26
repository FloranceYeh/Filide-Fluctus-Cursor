use super::*;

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
    assert_eq!(pack.name, "FIlide Cursor");

    let list = scan_packs_dir(&packs_dir);
    assert_eq!(list.len(), 1);
    assert!(list[0].error.is_none());
    assert_eq!(list[0].name, "FIlide Cursor");
    assert!(list[0].supports_seed);

    let _ = fs::remove_dir_all(&base);
}
