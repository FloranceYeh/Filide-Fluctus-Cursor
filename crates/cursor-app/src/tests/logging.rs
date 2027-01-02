use super::*;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_log_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "fluctus-log-test-{label}-{}-{nanos}",
        std::process::id()
    ));
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn log_file_path_ends_with_expected_suffix() {
    let path = log_file_path();
    assert!(path.ends_with(Path::new("FilideFluctusCursor").join("app.log")));
}

#[test]
fn rotating_writer_rotates_and_caps_files() {
    let dir = temp_log_dir("rotate");
    let log_path = dir.join("app.log");
    let backup_path = dir.join("app.log.1");

    {
        let mut writer = RotatingFileWriter::open(log_path.clone(), 64).expect("open writer");
        let chunk_a = b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n"; // 41 bytes
        let chunk_b = b"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n"; // 41 bytes
        writer.write_all(chunk_a).expect("write a");
        writer.write_all(chunk_b).expect("write b");
        writer.flush().expect("flush");
    }

    assert!(
        backup_path.exists(),
        "expected rotated backup file app.log.1"
    );
    let backup = fs::read_to_string(&backup_path).expect("read backup");
    let current = fs::read_to_string(&log_path).expect("read current");
    assert!(backup.contains("aaaa"));
    assert!(current.contains("bbbb"));
    assert!(current.len() <= 64);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn startup_rotation_moves_oversized_existing_log() {
    let dir = temp_log_dir("startup");
    let log_path = dir.join("app.log");
    let backup_path = dir.join("app.log.1");

    fs::write(&log_path, vec![b'x'; 128]).expect("seed oversized log");
    {
        let mut writer = RotatingFileWriter::open(log_path.clone(), 64).expect("open writer");
        writer.write_all(b"fresh start\n").expect("write fresh");
        writer.flush().expect("flush");
    }

    assert!(
        backup_path.exists(),
        "expected startup backup file app.log.1"
    );
    let backup = fs::read(&backup_path).expect("read backup");
    let current = fs::read_to_string(&log_path).expect("read current");
    assert_eq!(backup.len(), 128);
    assert_eq!(current, "fresh start\n");

    let _ = fs::remove_dir_all(&dir);
}
