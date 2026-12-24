/// RAII guard for Windows `timeBeginPeriod(1)` / `timeEndPeriod(1)`.
#[derive(Debug, Default)]
pub struct HighResTimerGuard {
    active: bool,
}

impl HighResTimerGuard {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, enable: bool) {
        if self.active == enable {
            return;
        }
        #[cfg(windows)]
        {
            use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
            if enable {
                // SAFETY: Calling `timeBeginPeriod(1)` with a matching `timeEndPeriod(1)` on disable/drop.
                if unsafe { timeBeginPeriod(1) } == 0 {
                    self.active = true;
                }
            } else {
                // SAFETY: Only called when a previous `timeBeginPeriod(1)` succeeded.
                let _ = unsafe { timeEndPeriod(1) };
                self.active = false;
            }
        }
        #[cfg(not(windows))]
        {
            self.active = enable;
        }
    }
}

impl Drop for HighResTimerGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}
