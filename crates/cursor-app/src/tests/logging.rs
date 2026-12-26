use super::*;
use std::path::Path;

#[test]
fn log_file_path_ends_with_expected_suffix() {
    let path = log_file_path();
    assert!(path.ends_with(Path::new("FilideFluctusCursor").join("app.log")));
}
