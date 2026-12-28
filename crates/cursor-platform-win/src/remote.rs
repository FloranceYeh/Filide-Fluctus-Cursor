//! Universal remote-control session detection (Windows RDP + heuristic injected pointer activity).

/// Win32 `MSLLHOOKSTRUCT.flags` bit set for `SendInput` / `mouse_event` injected input.
pub const LLMHF_INJECTED: u32 = 0x0000_0001;
/// Win32 `MSLLHOOKSTRUCT.flags` bit set for input injected from a lower integrity level.
pub const LLMHF_LOWER_IL_INJECTED: u32 = 0x0000_0002;

const INJECTED_MASK: u32 = LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED;
/// Microsoft-documented signature (`MI_WP_SIGNATURE`) on `dwExtraInfo` for mouse events
/// synthesized by local touchscreens or styluses.
const MI_WP_SIGNATURE_MASK: usize = 0xFFFF_FF00;
const MI_WP_SIGNATURE: usize = 0xFF51_5700;

/// Returns `true` when `dwExtraInfo` indicates a Windows touch/pen synthesized mouse event.
pub fn is_touch_or_pen_synthesized(extra_info: usize) -> bool {
    (extra_info & MI_WP_SIGNATURE_MASK) == MI_WP_SIGNATURE
}

/// Returns `true` when low-level mouse hook flags indicate non-touch injected input
/// (used by Sunshine, UU Remote, ToDesk, Sunlogin, RustDesk, Parsec, AnyDesk, TeamViewer, etc.).
pub fn is_remote_injected_flags(flags: u32, extra_info: usize) -> bool {
    (flags & INJECTED_MASK) != 0 && !is_touch_or_pen_synthesized(extra_info)
}

/// Returns `true` when `MSLLHOOKSTRUCT.flags` indicate any injected mouse event.
pub fn is_any_injected_flags(flags: u32) -> bool {
    (flags & INJECTED_MASK) != 0
}

/// Returns `true` when the current process runs inside a Windows Remote Desktop (RDP) session.
pub fn is_remote_desktop_session() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
        // SAFETY: `GetSystemMetrics` is a read-only query taking a constant metric index.
        unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Distinguishes OS-confirmed remote sessions from heuristic injected-input detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteSessionSource {
    None,
    /// Confirmed by Windows `GetSystemMetrics(SM_REMOTESESSION)`.
    RdpConfirmed,
    /// Inferred heuristically from sustained non-touch injected pointer motion.
    InjectedHeuristic,
}

impl RemoteSessionSource {
    pub fn is_active(self) -> bool {
        self != Self::None
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::RdpConfirmed => "rdp",
            Self::InjectedHeuristic => "injected-heuristic",
        }
    }
}

/// Pointer activity counters drained from the low-level mouse hook since the last frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PointerActivityDelta {
    pub injected_move_events: u32,
    pub injected_px: u32,
    pub injected_click_events: u32,
    pub physical_events: u32,
    pub physical_px: u32,
}

/// Hysteresis state machine that turns raw injected vs. physical pointer deltas into a stable
/// heuristic "remote control active" signal without reacting to auto-clickers, tiny jitter macros,
/// tight-loop synthetic scripts, or idle background remote services.
#[derive(Debug, Default)]
pub struct RemoteInputDetector {
    active: bool,
    window_start_sec: f64,
    injected_move_events: u32,
    injected_px: u32,
    /// Last timestamp of injected pointer *movement* (governs the short grace window and clears
    /// pending physical exit counters).
    last_injected_move_sec: f64,
    /// Last timestamp of any injected pointer activity including clicks while active
    /// (governs idle timeout only; clicks never suppress physical mouse exit).
    last_injected_activity_sec: f64,
    physical_window_start_sec: f64,
    last_physical_sec: f64,
    physical_events: u32,
    physical_px: u32,
}

impl RemoteInputDetector {
    const ENTER_WINDOW_SEC: f64 = 0.6;
    const ENTER_MIN_MOVE_EVENTS: u32 = 4;
    const ENTER_MIN_MOVE_PX: u32 = 32;
    /// Rejects tight-loop synthetic bursts emitted within a single frame while still allowing
    /// genuine remote pointer motion (typically 40–100 ms across 4+ frames) to activate promptly.
    const ENTER_MIN_SPAN_SEC: f64 = 0.04;
    const EXIT_PHYSICAL_WINDOW_SEC: f64 = 0.5;
    const EXIT_PHYSICAL_EVENTS: u32 = 4;
    const EXIT_PHYSICAL_PX: u32 = 32;
    /// A single large physical sweep (e.g. batched across fewer events) also exits cleanly
    /// once the brief grace window passes.
    const EXIT_PHYSICAL_SWEEP_PX: u32 = 96;
    const REMOTE_GRACE_SEC: f64 = 0.35;
    const IDLE_TIMEOUT_SEC: f64 = 120.0;

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Returns `true` when physical mouse activity should be tracked to either clear an
    /// in-progress injected motion window or exit active remote control mode.
    pub fn needs_physical_tracking(&self) -> bool {
        self.active || self.injected_move_events > 0
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update(&mut self, now_sec: f64, delta: PointerActivityDelta) -> bool {
        // Expire an incomplete activation window proactively so `needs_physical_tracking()`
        // returns `false` even when no further input arrives.
        if !self.active
            && self.injected_move_events > 0
            && now_sec - self.window_start_sec > Self::ENTER_WINDOW_SEC
        {
            self.injected_move_events = 0;
            self.injected_px = 0;
        }

        if delta.injected_move_events > 0 {
            self.last_injected_move_sec = now_sec;
            self.last_injected_activity_sec = now_sec;
            self.physical_events = 0;
            self.physical_px = 0;
            if !self.active {
                if self.injected_move_events == 0 {
                    self.window_start_sec = now_sec;
                }
                self.injected_move_events = self
                    .injected_move_events
                    .saturating_add(delta.injected_move_events);
                self.injected_px = self.injected_px.saturating_add(delta.injected_px);
                if self.injected_move_events >= Self::ENTER_MIN_MOVE_EVENTS
                    && self.injected_px >= Self::ENTER_MIN_MOVE_PX
                    && now_sec - self.window_start_sec >= Self::ENTER_MIN_SPAN_SEC
                {
                    self.active = true;
                    self.injected_move_events = 0;
                    self.injected_px = 0;
                }
            }
        } else if delta.injected_click_events > 0 && self.active {
            // Pure injected clicks keep an already-active remote session from timing out when
            // no physical mouse is moving, but NEVER extend the move grace window or clear
            // accumulated physical mouse movement (prevents auto-clickers from trapping state).
            self.last_injected_activity_sec = now_sec;
        }

        // Process physical mouse movement independently of injected clicks so same-frame
        // mixed input (physical move + injected click) is never discarded.
        if delta.physical_events > 0 && delta.injected_move_events == 0 {
            if self.active {
                if self.physical_events == 0
                    || now_sec - self.physical_window_start_sec > Self::EXIT_PHYSICAL_WINDOW_SEC
                {
                    self.physical_window_start_sec = now_sec;
                    self.physical_events = 0;
                    self.physical_px = 0;
                }
                self.last_physical_sec = now_sec;
                self.physical_events = self.physical_events.saturating_add(delta.physical_events);
                self.physical_px = self.physical_px.saturating_add(delta.physical_px);
            } else {
                self.injected_move_events = 0;
                self.injected_px = 0;
            }
        }

        if self.active {
            let move_grace_elapsed =
                now_sec - self.last_injected_move_sec >= Self::REMOTE_GRACE_SEC;
            let physical_exit_met = (self.physical_events >= Self::EXIT_PHYSICAL_EVENTS
                && self.physical_px >= Self::EXIT_PHYSICAL_PX)
                || self.physical_px >= Self::EXIT_PHYSICAL_SWEEP_PX;
            if move_grace_elapsed && physical_exit_met {
                self.active = false;
                self.physical_events = 0;
                self.physical_px = 0;
            } else if move_grace_elapsed
                && self.physical_events > 0
                && now_sec - self.last_physical_sec > Self::EXIT_PHYSICAL_WINDOW_SEC
            {
                self.physical_events = 0;
                self.physical_px = 0;
            } else if now_sec - self.last_injected_activity_sec >= Self::IDLE_TIMEOUT_SEC {
                self.active = false;
                self.physical_events = 0;
                self.physical_px = 0;
            }
        }

        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activate_remote(det: &mut RemoteInputDetector, start_sec: f64) {
        for i in 0..4 {
            det.update(
                start_sec + i as f64 * 0.02,
                PointerActivityDelta {
                    injected_move_events: 1,
                    injected_px: 10,
                    ..Default::default()
                },
            );
        }
        assert!(det.is_active());
    }

    #[test]
    fn touch_signature_is_excluded_from_remote_injection() {
        assert!(is_remote_injected_flags(LLMHF_INJECTED, 0));
        assert!(is_remote_injected_flags(LLMHF_LOWER_IL_INJECTED, 0x1234));
        assert!(!is_remote_injected_flags(LLMHF_INJECTED, 0xFF51_5700));
        assert!(!is_remote_injected_flags(LLMHF_INJECTED, 0xFF51_5780));
        assert!(!is_remote_injected_flags(0, 0));
    }

    #[test]
    fn auto_clicker_and_tiny_jitter_moves_do_not_activate_remote_mode() {
        let mut det = RemoteInputDetector::default();
        for i in 0..8 {
            assert!(!det.update(
                1.0 + i as f64 * 0.04,
                PointerActivityDelta {
                    injected_click_events: 1,
                    ..Default::default()
                }
            ));
        }
        assert!(!det.is_active());
        assert!(!det.needs_physical_tracking());

        for i in 0..6 {
            assert!(!det.update(
                2.0 + i as f64 * 0.03,
                PointerActivityDelta {
                    injected_move_events: 1,
                    injected_px: 1,
                    ..Default::default()
                }
            ));
        }
        assert!(!det.is_active());

        det.reset();
        assert!(!det.update(
            3.0,
            PointerActivityDelta {
                injected_move_events: 5,
                injected_px: 120,
                ..Default::default()
            }
        ));
        assert!(!det.is_active());
    }

    #[test]
    fn incomplete_injected_window_expires_without_further_input() {
        let mut det = RemoteInputDetector::default();
        assert!(!det.update(
            1.0,
            PointerActivityDelta {
                injected_move_events: 1,
                injected_px: 12,
                ..Default::default()
            }
        ));
        assert!(det.needs_physical_tracking());
        assert!(!det.update(1.4, PointerActivityDelta::default()));
        assert!(det.needs_physical_tracking());
        assert!(!det.update(1.7, PointerActivityDelta::default()));
        assert!(!det.needs_physical_tracking());
    }

    #[test]
    fn sustained_injected_motion_activates_and_grace_period_physical_motion_exits() {
        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 1.0);

        assert!(det.update(
            1.15,
            PointerActivityDelta {
                physical_events: 4,
                physical_px: 150,
                ..Default::default()
            }
        ));
        assert!(det.is_active());
        assert!(!det.update(1.42, PointerActivityDelta::default()));
        assert!(!det.is_active());
        assert!(!det.needs_physical_tracking());
    }

    #[test]
    fn same_frame_physical_move_and_injected_click_still_exits_after_grace() {
        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 1.0);

        // Same-frame mixed input: 150px physical move + 1 injected click.
        assert!(det.update(
            1.15,
            PointerActivityDelta {
                injected_click_events: 1,
                physical_events: 4,
                physical_px: 150,
                ..Default::default()
            }
        ));
        // Once grace after last injected move elapses, exits promptly.
        assert!(!det.update(1.42, PointerActivityDelta::default()));
        assert!(!det.is_active());
    }

    #[test]
    fn injected_click_after_physical_move_does_not_clear_physical_exit() {
        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 1.0);

        assert!(det.update(
            1.15,
            PointerActivityDelta {
                physical_events: 4,
                physical_px: 150,
                ..Default::default()
            }
        ));
        // Follow-up injected click must not erase the physical move or extend move grace.
        assert!(det.update(
            1.25,
            PointerActivityDelta {
                injected_click_events: 1,
                ..Default::default()
            }
        ));
        assert!(!det.update(1.42, PointerActivityDelta::default()));
        assert!(!det.is_active());
    }

    #[test]
    fn continuous_auto_clicker_cannot_trap_remote_mode_against_physical_mouse() {
        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 1.0);

        let mut exited_at = None;
        for step in 1..=100 {
            let t = 1.06 + step as f64 * 0.05;
            let active = det.update(
                t,
                PointerActivityDelta {
                    injected_click_events: 1,
                    physical_events: 2,
                    physical_px: 30,
                    ..Default::default()
                },
            );
            if !active {
                exited_at = Some(t);
                break;
            }
        }
        assert!(
            exited_at.is_some_and(|t| t <= 1.5),
            "expected prompt exit despite continuous auto-clicker, got {exited_at:?}"
        );
    }

    #[test]
    fn active_remote_session_stays_alive_across_clicks_and_reads_then_times_out() {
        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 10.0);

        // Clicking without moving refreshes the idle lease when no physical mouse is used.
        assert!(det.update(
            50.0,
            PointerActivityDelta {
                injected_click_events: 1,
                ..Default::default()
            }
        ));
        assert!(det.update(150.0, PointerActivityDelta::default()));
        assert!(!det.update(170.5, PointerActivityDelta::default()));
    }
}
