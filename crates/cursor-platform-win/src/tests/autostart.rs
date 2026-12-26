use super::*;

#[test]
fn formats_quoted_startup_command_with_spaces() {
    let exe = Path::new(r"C:\Program Files\Filide Fluctus Cursor\ffc.exe");
    let cfg = Path::new(r"C:\Users\Alice Smith\AppData\Roaming\ffc\config.json");
    let cmd = format_startup_command(exe, cfg);
    assert_eq!(
        cmd,
        r#""C:\Program Files\Filide Fluctus Cursor\ffc.exe" --config "C:\Users\Alice Smith\AppData\Roaming\ffc\config.json""#
    );
}
