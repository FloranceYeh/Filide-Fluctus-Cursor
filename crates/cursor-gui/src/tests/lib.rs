use super::*;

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
