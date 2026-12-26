use super::*;

#[test]
fn quotes_windows_arguments_with_spaces_and_backslashes() {
    let args = vec![
        "--config".to_owned(),
        r"C:\My Folder\config.json".to_owned(),
        "--wait-pid".to_owned(),
        "1234".to_owned(),
    ];
    assert_eq!(
        join_windows_args(&args),
        r#"--config "C:\My Folder\config.json" --wait-pid 1234"#
    );
}
