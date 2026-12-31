use cursor_platform::SystemSignalSource;

/// macOS implementation stub of [`SystemSignalSource`].
/// Defaults to UTC wall-clock time; battery, perf, and TIS IME hooks can be layered in cleanly.
#[derive(Debug, Default)]
pub struct MacosSystemSignalSource;

impl MacosSystemSignalSource {
    pub fn new() -> Self {
        Self
    }
}

impl SystemSignalSource for MacosSystemSignalSource {}
