pub(crate) mod about;
mod appearance;
mod attachments;
mod buttons;
#[cfg(windows)]
mod fingerprints;
mod marketplace;
mod motion;
mod performance;
#[cfg(target_os = "macos")]
mod performance_macos;
#[cfg(windows)]
mod performance_win;
