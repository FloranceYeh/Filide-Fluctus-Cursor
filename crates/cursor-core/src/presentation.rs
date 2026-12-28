//! Shared image submission cadence, independent of native message loops.
use std::time::Duration;

/// Conservative half-open [left, top, right, bottom] output pixel bounds.
/// Only the dot can contribute to the inversion mask.
#[derive(Debug, Clone, Copy)]
pub struct CometBounds {
    pub frame: [u32; 4],
    pub dot: [u32; 4],
}

/// Below the safe input/animation update rate, rate-limit only image submission.
#[derive(Debug, Default)]
pub struct PresentationGate {
    next: Option<(f64, Duration)>,
    pending: bool,
}
impl PresentationGate {
    pub fn present(
        &mut self,
        now: f64,
        period: Duration,
        update: Duration,
        active: bool,
        overlay: bool,
    ) -> bool {
        if !overlay {
            *self = Self::default();
            return false;
        }
        if !active {
            // Publish the final settled pose if an active simulation tick was skipped.
            let pending = self.pending;
            *self = Self::default();
            return pending;
        }
        if period <= update {
            *self = Self::default();
            return true;
        }
        let seconds = period.as_secs_f64();
        match self.next {
            Some((due, old)) if old == period => {
                if now + 0.0001 < due {
                    self.pending = true;
                    return false;
                }
                let periods = ((now - due) / seconds).floor().max(0.) + 1.;
                self.next = Some((due + periods * seconds, period));
            }
            _ => self.next = Some((now + seconds, period)),
        }
        self.pending = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    #[test]
    fn low_display_mode_does_not_throttle_simulation_or_submit_every_update() {
        let config = Config::default();
        let hz = 5.0;
        let output = config.active_frame_period(hz);
        let update = config.active_update_period(hz);
        assert!(update.as_secs_f64() < 0.05);
        let mut gate = PresentationGate::default();
        let count = (0..60)
            .filter(|i| gate.present(*i as f64 * update.as_secs_f64(), output, update, true, true))
            .count();
        assert_eq!(count, 5);
        assert!(gate.present(1.0, output, update, false, true)); // final skipped pose is flushed
        assert!(!gate.present(1.1, output, update, false, true));
        assert!(gate.present(1.2, output, update, true, true)); // restart
        assert!(!gate.present(1.21, output, update, true, false)); // native fallback
        assert!(gate.present(1.22, output, update, true, true)); // immediate new overlay
        for hz in [30.0, 32.0, 59.94, 144.0] {
            let output = config.active_frame_period(hz);
            let update = config.active_update_period(hz);
            let steps = (1.0 / update.as_secs_f64()).round() as usize;
            let mut gate = PresentationGate::default();
            let count = (0..steps)
                .filter(|i| {
                    gate.present(*i as f64 * update.as_secs_f64(), output, update, true, true)
                })
                .count();
            assert!((count as f64 - hz).abs() < 1.1);
            assert!(update.as_secs_f64() <= 1.0 / 60.0 + 1e-9);
        }
    }
}
