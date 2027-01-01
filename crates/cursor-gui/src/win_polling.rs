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
                app.set_status(trimmed.to_owned());
                got_status_signal = true;
            }
        }
        let _ = fs::remove_file(&status_signal);
    }
    if (got_status_signal || app.page == NavPage::Fingerprints) && !app.fp_dirty {
        let current_mtime = fs::metadata(&app.fp_path)
            .ok()
            .and_then(|m| m.modified().ok());
        if !got_status_signal && current_mtime == app.last_fp_mtime {
            return;
        }
        // Only apply a validly parsed file so transient partial writes never wipe rules.
        if let Ok(Some(latest)) = FingerprintConfigFile::try_load(&app.fp_path) {
            app.last_fp_mtime = current_mtime;
            if latest != app.fp_config {
                if !got_status_signal && latest.custom.len() > app.fp_config.custom.len() {
                    app.set_status(crate::i18n::t_fmt(
                        app.config.language,
                        "performance.win_polling.loaded_new_fingerprints",
                        &[(
                            "count",
                            &(latest.custom.len() - app.fp_config.custom.len()).to_string(),
                        )],
                    ));
                }
                app.fp_config = latest;
            }
        }
    }
}
