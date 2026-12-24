/// RAII guard for Windows `timeBeginPeriod(1)` / `timeEndPeriod(1)`.
#[derive(Debug, Default)]
pub struct HighResTimerGuard {
    active: bool,
}

impl HighResTimerGuard {
    pub fn set_active(&mut self, enable: bool) {
        if self.active == enable {
            return;
        }
        // TODO(win32): Call timeBeginPeriod(1) / timeEndPeriod(1).
        self.active = enable;
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}
