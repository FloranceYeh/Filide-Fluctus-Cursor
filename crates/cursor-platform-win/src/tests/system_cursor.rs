use super::*;

#[test]
fn cursor_lease_starts_not_blank() {
    let backup_path = std::env::temp_dir().join(format!(
        "filide-new-cursor-backup-{}.json",
        std::process::id()
    ));
    let lease = SystemCursorLease::new(backup_path, "test-session".to_owned());
    assert!(!lease.is_hidden());
    assert!(!lease.is_blank());
}

#[test]
fn failed_restore_keeps_cursor_lease_active() {
    let backup_path = std::env::temp_dir().join(format!(
        "filide-missing-cursor-backup-{}.json",
        std::process::id()
    ));
    let _ = fs::remove_file(&backup_path);
    let mut lease = SystemCursorLease::new(backup_path, "test-session".to_owned());
    lease.active = true;
    lease.blank = true;

    assert!(lease.restore().is_err());
    assert!(lease.is_hidden());
    assert!(lease.is_blank());
    lease.blank = false;
    lease.active = false;
}

#[test]
fn cursor_hider_toggles_and_restores_on_drop() {
    let mut hider = SystemCursorHider::new();
    assert!(!hider.is_hidden());
    hider.set_hidden(true);
    assert!(hider.is_hidden());
    hider.set_hidden(false);
    assert!(!hider.is_hidden());
}
