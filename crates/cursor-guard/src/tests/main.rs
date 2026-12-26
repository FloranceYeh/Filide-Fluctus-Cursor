use super::*;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn parse_arg_extracts_guard_flags_and_handles_missing_values() {
    let list = args(&[
        "cursor-guard.exe",
        "--pid",
        "4242",
        "--backup",
        "backup.json",
        "--session",
        "sess-1",
        "--dangling",
    ]);
    assert_eq!(parse_arg(&list, "--pid").as_deref(), Some("4242"));
    assert_eq!(parse_arg(&list, "--backup").as_deref(), Some("backup.json"));
    assert_eq!(parse_arg(&list, "--session").as_deref(), Some("sess-1"));
    assert_eq!(parse_arg(&list, "--missing"), None);
    assert_eq!(parse_arg(&list, "--dangling"), None);
}
