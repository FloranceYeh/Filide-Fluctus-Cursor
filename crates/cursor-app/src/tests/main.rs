use super::*;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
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
