/// Active/idle scheduling state for lowering CPU usage when the pointer settles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaceMode {
    /// High-resolution loop active (request OS 1ms timer).
    Active,
    /// Low-frequency polling with zero redraws (release OS 1ms timer).
    Idle,
    /// Explicitly paused by user hotkey; timer completely stopped.
    Paused,
}

#[derive(Debug, Clone, Copy)]
pub struct FramePacer {
    idle_after_sec: f64,
    last_activity_sec: f64,
    mode: PaceMode,
}

impl FramePacer {
    pub fn new(idle_after_ms: u64) -> Self {
        Self {
            idle_after_sec: idle_after_ms as f64 / 1000.0,
            last_activity_sec: 0.0,
            mode: PaceMode::Active,
        }
    }

    pub fn mode(&self) -> PaceMode {
        self.mode
    }

    pub fn update(&mut self, now_sec: f64, has_activity: bool, paused: bool) -> PaceMode {
        if paused {
            self.mode = PaceMode::Paused;
            return self.mode;
        }
        if has_activity {
            self.last_activity_sec = now_sec;
            self.mode = PaceMode::Active;
        } else if now_sec - self.last_activity_sec >= self.idle_after_sec {
            self.mode = PaceMode::Idle;
        }
        self.mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enters_idle_after_threshold() {
        let mut p = FramePacer::new(120);
        assert_eq!(p.update(1.0, true, false), PaceMode::Active);
        assert_eq!(p.update(1.08, false, false), PaceMode::Active);
        assert_eq!(p.update(1.13, false, false), PaceMode::Idle);
        assert_eq!(p.update(1.20, false, true), PaceMode::Paused);
    }
}
