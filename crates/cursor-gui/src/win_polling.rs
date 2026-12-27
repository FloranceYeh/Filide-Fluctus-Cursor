use super::{capture_status_signal_path, FingerprintConfigFile, NavPage, SettingsApp};
use std::fs;
use std::time::Instant;

pub(crate) fn poll_capture_status(app: &mut SettingsApp) {
    if app.last_fp_poll.elapsed().as_millis() < 250 {
        return;
    }
    app.last_fp_poll = Instant::now();
    let status_signal = capture_status_signal_path(&app.config_path);
    let mut got_status_signal = false;
    if status_signal.exists() {
        if let Ok(msg) = fs::read_to_string(&status_signal) {
            let trimmed = msg.trim();
            if !trimmed.is_empty() {
                app.status_text = trimmed.to_owned();
                got_status_signal = true;
            }
        }
        let _ = fs::remove_file(&status_signal);
    }
    if got_status_signal || app.page == NavPage::Fingerprints {
        let latest = FingerprintConfigFile::load(&app.fp_path);
        if latest != app.fp_config && !app.fp_dirty {
            if !got_status_signal && latest.custom.len() > app.fp_config.custom.len() {
                app.status_text = format!(
                    "已加载 {} 条新抓拍指纹，请在待处理列表中设置映射",
                    latest.custom.len() - app.fp_config.custom.len()
                );
            }
            app.fp_config = latest;
        }
    }
}
