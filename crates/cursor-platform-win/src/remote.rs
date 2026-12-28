//! Universal remote-control session detection (Windows RDP + heuristic injected pointer activity).

use std::sync::atomic::{AtomicU64, Ordering};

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

/// Pointer activity drained atomically from the low-level mouse hook since the last frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PointerActivityDelta {
    pub injected_move_events: u32,
    pub injected_px: u32,
    pub injected_click_events: u32,
    /// Physical pointer events observed *after* the last injected movement in this frame
    /// (or all physical pointer events in this frame when `injected_move_events == 0`).
    pub physical_events: u32,
    /// Physical pointer distance (Manhattan px) paired atomically with `physical_events`.
    pub physical_px: u32,
    /// `true` when at least one physical event occurred *before* the last injected movement
    /// within this sampling frame (used to clear any incomplete pre-activation injected window).
    pub physical_before_injected_move: bool,
}

const INJ_EVENTS_SHIFT: u32 = 0;
const INJ_EVENTS_MAX: u32 = (1 << 12) - 1;
const INJ_PX_SHIFT: u32 = 12;
const INJ_PX_MAX: u32 = (1 << 17) - 1;
const PHYS_EVENTS_SHIFT: u32 = 29;
const PHYS_EVENTS_MAX: u32 = (1 << 12) - 1;
const PHYS_PX_SHIFT: u32 = 41;
const PHYS_PX_MAX: u32 = (1 << 17) - 1;
const INJ_CLICKS_SHIFT: u32 = 58;
const INJ_CLICKS_MAX: u32 = (1 << 5) - 1;
const PHYS_BEFORE_INJ_BIT: u64 = 1 << 63;

/// Lock-free, zero-allocation single-word atomic accumulator shared between the `WH_MOUSE_LL`
/// callback thread and the runtime sampling thread.
///
/// Packing all fields into a single `AtomicU64` guarantees two invariants:
/// 1. **Transactional per-event & per-frame atomicity**: event count and pixel displacement are
///    updated via a single CAS and drained via a single `swap(0)`, so a single input event can
///    never be split across two sampling frames.
/// 2. **Intra-frame ordering preservation**: physical activity occurring *after* an injected
///    movement is preserved in `physical_events`/`physical_px`, whereas an injected movement
///    occurring *after* physical activity supersedes the earlier physical counts and records
///    `physical_before_injected_move = true`.
#[derive(Debug, Default)]
pub struct PointerActivityBuffer {
    packed: AtomicU64,
}

impl PointerActivityBuffer {
    #[inline]
    fn encode(delta: PointerActivityDelta) -> u64 {
        let mut raw = 0u64;
        raw |= u64::from(delta.injected_move_events.min(INJ_EVENTS_MAX)) << INJ_EVENTS_SHIFT;
        raw |= u64::from(delta.injected_px.min(INJ_PX_MAX)) << INJ_PX_SHIFT;
        raw |= u64::from(delta.physical_events.min(PHYS_EVENTS_MAX)) << PHYS_EVENTS_SHIFT;
        raw |= u64::from(delta.physical_px.min(PHYS_PX_MAX)) << PHYS_PX_SHIFT;
        raw |= u64::from(delta.injected_click_events.min(INJ_CLICKS_MAX)) << INJ_CLICKS_SHIFT;
        if delta.physical_before_injected_move {
            raw |= PHYS_BEFORE_INJ_BIT;
        }
        raw
    }

    #[inline]
    fn decode(raw: u64) -> PointerActivityDelta {
        PointerActivityDelta {
            injected_move_events: ((raw >> INJ_EVENTS_SHIFT) as u32) & INJ_EVENTS_MAX,
            injected_px: ((raw >> INJ_PX_SHIFT) as u32) & INJ_PX_MAX,
            physical_events: ((raw >> PHYS_EVENTS_SHIFT) as u32) & PHYS_EVENTS_MAX,
            physical_px: ((raw >> PHYS_PX_SHIFT) as u32) & PHYS_PX_MAX,
            injected_click_events: ((raw >> INJ_CLICKS_SHIFT) as u32) & INJ_CLICKS_MAX,
            physical_before_injected_move: (raw & PHYS_BEFORE_INJ_BIT) != 0,
        }
    }

    #[inline]
    fn update_packed(&self, mut f: impl FnMut(PointerActivityDelta) -> PointerActivityDelta) {
        let mut current = self.packed.load(Ordering::Acquire);
        loop {
            let next = Self::encode(f(Self::decode(current)));
            match self.packed.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(observed) => current = observed,
            }
        }
    }

    pub fn record_injected_move(&self, dist: u32) {
        if dist == 0 {
            return;
        }
        self.update_packed(|mut delta| {
            if delta.physical_events > 0 {
                // An injected move after physical input supersedes the earlier physical input
                // and starts a fresh post-physical injected sequence within this frame.
                delta.physical_before_injected_move = true;
                delta.physical_events = 0;
                delta.physical_px = 0;
                delta.injected_move_events = 0;
                delta.injected_px = 0;
            }
            delta.injected_move_events = delta
                .injected_move_events
                .saturating_add(1)
                .min(INJ_EVENTS_MAX);
            delta.injected_px = delta.injected_px.saturating_add(dist).min(INJ_PX_MAX);
            delta
        });
    }

    pub fn record_physical_move(&self, dist: u32) {
        if dist == 0 {
            return;
        }
        self.update_packed(|mut delta| {
            delta.physical_events = delta.physical_events.saturating_add(1).min(PHYS_EVENTS_MAX);
            delta.physical_px = delta.physical_px.saturating_add(dist).min(PHYS_PX_MAX);
            delta
        });
    }

    pub fn record_physical_click(&self) {
        self.update_packed(|mut delta| {
            delta.physical_events = delta.physical_events.saturating_add(1).min(PHYS_EVENTS_MAX);
            delta
        });
    }

    pub fn record_injected_click(&self) {
        self.update_packed(|mut delta| {
            delta.injected_click_events = delta
                .injected_click_events
                .saturating_add(1)
                .min(INJ_CLICKS_MAX);
            delta
        });
    }

    pub fn take_delta(&self) -> PointerActivityDelta {
        if self.packed.load(Ordering::Relaxed) == 0 {
            return PointerActivityDelta::default();
        }
        Self::decode(self.packed.swap(0, Ordering::AcqRel))
    }

    pub fn clear(&self) {
        self.packed.store(0, Ordering::Release);
    }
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

        // Physical input that occurred *before* the last injected move in this frame clears
        // any incomplete pre-activation injected window from earlier frames.
        if delta.physical_before_injected_move && !self.active {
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
        }

        if delta.injected_click_events > 0 && self.active {
            // Pure injected clicks keep an already-active remote session from timing out when
            // no physical mouse is moving, but NEVER extend the move grace window or clear
            // accumulated physical mouse movement (prevents auto-clickers from trapping state).
            self.last_injected_activity_sec = now_sec;
        }

        // `delta.physical_events`/`delta.physical_px` only contain physical activity observed
        // *after* the last injected movement in this frame (or all physical activity when no
        // injected move occurred), so same-frame takeover after an injected move is preserved.
        if delta.physical_events > 0 {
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

    #[test]
    fn same_frame_injected_move_then_physical_move_exits_after_grace() {
        let mut det = RemoteInputDetector::default();
        let buf = PointerActivityBuffer::default();
        activate_remote(&mut det, 1.0);

        // Exact P2-1 repro: remote sends a final 2px injected move, then local user moves
        // physical mouse 150px across 5 events, all drained in the same sampling frame.
        buf.record_injected_move(2);
        for _ in 0..5 {
            buf.record_physical_move(30);
        }
        let delta = buf.take_delta();
        assert_eq!(delta.injected_move_events, 1);
        assert_eq!(delta.injected_px, 2);
        assert_eq!(delta.physical_events, 5);
        assert_eq!(delta.physical_px, 150);
        assert!(!delta.physical_before_injected_move);

        // Inside grace period -> remains active.
        assert!(det.update(1.10, delta));
        assert!(det.update(1.40, PointerActivityDelta::default()));
        // Once the 0.35s grace period elapses -> exits automatically with zero further input.
        assert!(!det.update(1.46, PointerActivityDelta::default()));
        assert!(!det.is_active());
        assert!(!det.needs_physical_tracking());
    }

    #[test]
    fn same_frame_physical_move_then_injected_move_keeps_remote_active() {
        let mut det = RemoteInputDetector::default();
        let buf = PointerActivityBuffer::default();
        activate_remote(&mut det, 1.0);

        // Reverse order: local physical move happens first, then remote user moves cursor.
        for _ in 0..5 {
            buf.record_physical_move(30);
        }
        buf.record_injected_move(10);
        let delta = buf.take_delta();
        assert_eq!(delta.injected_move_events, 1);
        assert_eq!(delta.injected_px, 10);
        assert_eq!(delta.physical_events, 0);
        assert_eq!(delta.physical_px, 0);
        assert!(delta.physical_before_injected_move);

        assert!(det.update(1.10, delta));
        // Even after grace period expires, remote stays active because remote moved last.
        assert!(det.update(1.60, PointerActivityDelta::default()));
        assert!(det.update(10.0, PointerActivityDelta::default()));
        assert!(det.is_active());
    }

    #[test]
    fn same_frame_alternating_moves_preserve_only_trailing_physical_displacement() {
        let mut det = RemoteInputDetector::default();
        let buf = PointerActivityBuffer::default();
        activate_remote(&mut det, 1.0);

        // Alternating sequence ending in a small physical move (15px): earlier 150px must be
        // superseded by the intermediate injected move so remote does not exit prematurely.
        for _ in 0..5 {
            buf.record_physical_move(30);
        }
        buf.record_injected_move(4);
        buf.record_physical_move(15);
        let small_tail = buf.take_delta();
        assert_eq!(small_tail.injected_move_events, 1);
        assert_eq!(small_tail.physical_events, 1);
        assert_eq!(small_tail.physical_px, 15);
        assert!(small_tail.physical_before_injected_move);

        assert!(det.update(1.10, small_tail));
        assert!(det.update(1.50, PointerActivityDelta::default()));
        assert!(det.is_active());

        // Alternating sequence ending in a large physical sweep (120px) after the last injected
        // move must exit cleanly once grace elapses.
        buf.record_physical_move(40);
        buf.record_injected_move(2);
        buf.record_physical_move(60);
        buf.record_physical_move(60);
        let large_tail = buf.take_delta();
        assert_eq!(large_tail.injected_move_events, 1);
        assert_eq!(large_tail.physical_events, 2);
        assert_eq!(large_tail.physical_px, 120);
        assert!(det.update(2.00, large_tail));
        assert!(!det.update(2.36, PointerActivityDelta::default()));
        assert!(!det.is_active());
    }

    #[test]
    fn same_frame_pre_activation_physical_move_resets_incomplete_injected_window() {
        let mut det = RemoteInputDetector::default();
        let buf = PointerActivityBuffer::default();

        // Start an incomplete activation window at t=1.00.
        assert!(!det.update(
            1.00,
            PointerActivityDelta {
                injected_move_events: 3,
                injected_px: 30,
                ..Default::default()
            }
        ));
        assert!(det.needs_physical_tracking());

        // In the next frame at t=1.05, local physical motion precedes an injected move:
        // must clear the prior t=1.00 window instead of activating immediately.
        buf.record_physical_move(25);
        buf.record_injected_move(10);
        let delta = buf.take_delta();
        assert!(delta.physical_before_injected_move);
        assert!(!det.update(1.05, delta));
        assert!(!det.is_active());
    }

    #[test]
    fn grace_period_accumulates_physical_displacement_across_same_and_follow_up_frames() {
        let mut det = RemoteInputDetector::default();
        let buf = PointerActivityBuffer::default();
        activate_remote(&mut det, 1.0);

        // Frame 1: final injected move + initial 2x10px physical move in the same frame.
        buf.record_injected_move(3);
        buf.record_physical_move(10);
        buf.record_physical_move(10);
        assert!(det.update(1.10, buf.take_delta()));

        // Frame 2 (inside 0.35s grace): 2 more 10px physical moves bring total to 4 events / 40px.
        buf.record_physical_move(10);
        buf.record_physical_move(10);
        assert!(det.update(1.25, buf.take_delta()));
        assert!(det.is_active());

        // Frame 3: once grace elapses, cumulative displacement exits remote mode.
        assert!(!det.update(1.46, PointerActivityDelta::default()));
        assert!(!det.is_active());
    }

    #[test]
    fn buffer_saturation_never_wraps_or_corrupts_adjacent_fields() {
        let buf = PointerActivityBuffer::default();
        for _ in 0..5_000 {
            buf.record_injected_move(10_000);
            buf.record_injected_click();
        }
        for _ in 0..5_000 {
            buf.record_physical_move(10_000);
        }
        let delta = buf.take_delta();
        assert_eq!(delta.injected_move_events, INJ_EVENTS_MAX);
        assert_eq!(delta.injected_px, INJ_PX_MAX);
        assert_eq!(delta.injected_click_events, INJ_CLICKS_MAX);
        assert_eq!(delta.physical_events, PHYS_EVENTS_MAX);
        assert_eq!(delta.physical_px, PHYS_PX_MAX);
        assert!(!delta.physical_before_injected_move);
        assert_eq!(buf.take_delta(), PointerActivityDelta::default());
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn concurrent_producer_consumer_never_splits_event_count_from_displacement() {
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Barrier};
        use std::thread;

        let buf = Arc::new(PointerActivityBuffer::default());
        let done = Arc::new(AtomicBool::new(false));
        let start = Arc::new(Barrier::new(2));

        // 1. Physical move stress: 2_000 moves of 32px each (total 64_000px <= PHYS_PX_MAX = 131_071),
        //    so even if the consumer is delayed until the producer finishes, exact totals never saturate.
        const PHYS_STRESS_EVENTS: u32 = 2_000;
        const PHYS_STRESS_PX_PER_EVENT: u32 = 32;
        const {
            assert!(PHYS_STRESS_EVENTS <= PHYS_EVENTS_MAX);
            assert!(PHYS_STRESS_EVENTS * PHYS_STRESS_PX_PER_EVENT <= PHYS_PX_MAX);
        }

        let p_buf = Arc::clone(&buf);
        let p_done = Arc::clone(&done);
        let p_start = Arc::clone(&start);
        let producer = thread::spawn(move || {
            p_start.wait();
            for _ in 0..PHYS_STRESS_EVENTS {
                p_buf.record_physical_move(PHYS_STRESS_PX_PER_EVENT);
                thread::yield_now();
            }
            p_done.store(true, Ordering::Release);
        });

        start.wait();
        let mut total_events: u64 = 0;
        let mut total_px: u64 = 0;
        loop {
            let finished = done.load(Ordering::Acquire);
            let d = buf.take_delta();
            // Invariant: px and event count must never be split across frames.
            assert_eq!(
                d.physical_events > 0,
                d.physical_px > 0,
                "split physical frame detected: {d:?}"
            );
            assert_eq!(
                d.physical_px,
                d.physical_events * PHYS_STRESS_PX_PER_EVENT,
                "mismatched physical count/px ratio: {d:?}"
            );
            total_events += u64::from(d.physical_events);
            total_px += u64::from(d.physical_px);
            if finished {
                // Final drain after producer finishes.
                let tail = buf.take_delta();
                assert_eq!(tail.physical_events > 0, tail.physical_px > 0);
                assert_eq!(
                    tail.physical_px,
                    tail.physical_events * PHYS_STRESS_PX_PER_EVENT
                );
                total_events += u64::from(tail.physical_events);
                total_px += u64::from(tail.physical_px);
                break;
            }
        }
        producer.join().expect("physical producer join");
        assert_eq!(total_events, u64::from(PHYS_STRESS_EVENTS));
        assert_eq!(
            total_px,
            u64::from(PHYS_STRESS_EVENTS) * u64::from(PHYS_STRESS_PX_PER_EVENT)
        );

        // 2. Single 150px physical move under concurrent sampling always triggers remote exit.
        for _ in 0..200 {
            let mut det = RemoteInputDetector::default();
            activate_remote(&mut det, 1.0);
            let b = Arc::new(PointerActivityBuffer::default());
            let gate = Arc::new(Barrier::new(2));
            let b_prod = Arc::clone(&b);
            let g_prod = Arc::clone(&gate);
            let t = thread::spawn(move || {
                g_prod.wait();
                b_prod.record_physical_move(150);
            });
            gate.wait();
            let d1 = b.take_delta();
            t.join().expect("single-move producer join");
            let d2 = b.take_delta();
            assert_eq!(d1.physical_events > 0, d1.physical_px > 0);
            assert_eq!(d2.physical_events > 0, d2.physical_px > 0);
            assert_eq!(d1.physical_events + d2.physical_events, 1);
            assert_eq!(d1.physical_px + d2.physical_px, 150);
            det.update(1.10, d1);
            det.update(1.12, d2);
            assert!(
                !det.update(1.50, PointerActivityDelta::default()),
                "remote mode failed to exit after concurrent 150px physical move"
            );
        }

        // 3. Injected move stress: 2_000 moves of 12px each (total 24_000px <= INJ_PX_MAX)
        //    never split count and px even under delayed consumer scheduling.
        const INJ_STRESS_EVENTS: u32 = 2_000;
        const INJ_STRESS_PX_PER_EVENT: u32 = 12;
        const {
            assert!(INJ_STRESS_EVENTS <= INJ_EVENTS_MAX);
            assert!(INJ_STRESS_EVENTS * INJ_STRESS_PX_PER_EVENT <= INJ_PX_MAX);
        }

        let done_inj = Arc::new(AtomicBool::new(false));
        let start_inj = Arc::new(Barrier::new(2));
        let i_buf = Arc::clone(&buf);
        let i_done = Arc::clone(&done_inj);
        let i_start = Arc::clone(&start_inj);
        let inj_producer = thread::spawn(move || {
            i_start.wait();
            for _ in 0..INJ_STRESS_EVENTS {
                i_buf.record_injected_move(INJ_STRESS_PX_PER_EVENT);
                thread::yield_now();
            }
            i_done.store(true, Ordering::Release);
        });

        start_inj.wait();
        let mut inj_events: u64 = 0;
        let mut inj_px: u64 = 0;
        loop {
            let finished = done_inj.load(Ordering::Acquire);
            let d = buf.take_delta();
            assert_eq!(
                d.injected_move_events > 0,
                d.injected_px > 0,
                "split injected frame detected: {d:?}"
            );
            assert_eq!(
                d.injected_px,
                d.injected_move_events * INJ_STRESS_PX_PER_EVENT
            );
            inj_events += u64::from(d.injected_move_events);
            inj_px += u64::from(d.injected_px);
            if finished {
                let tail = buf.take_delta();
                assert_eq!(tail.injected_move_events > 0, tail.injected_px > 0);
                assert_eq!(
                    tail.injected_px,
                    tail.injected_move_events * INJ_STRESS_PX_PER_EVENT
                );
                inj_events += u64::from(tail.injected_move_events);
                inj_px += u64::from(tail.injected_px);
                break;
            }
        }
        inj_producer.join().expect("injected producer join");
        assert_eq!(inj_events, u64::from(INJ_STRESS_EVENTS));
        assert_eq!(
            inj_px,
            u64::from(INJ_STRESS_EVENTS) * u64::from(INJ_STRESS_PX_PER_EVENT)
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn delayed_consumer_is_deterministic_within_capacity_and_saturates_cleanly_above_capacity() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        // 1. Consumer does not run until producer finishes all 2_000 x 32px physical moves:
        //    must observe exact totals with zero scheduling assumptions.
        let buf = Arc::new(PointerActivityBuffer::default());
        let p_buf = Arc::clone(&buf);
        let producer = thread::spawn(move || {
            for _ in 0..2_000 {
                p_buf.record_physical_move(32);
            }
        });
        producer.join().expect("join delayed physical producer");
        let drained = buf.take_delta();
        assert_eq!(drained.physical_events, 2_000);
        assert_eq!(drained.physical_px, 2_000 * 32);
        assert_eq!(buf.take_delta(), PointerActivityDelta::default());

        // 2. Consumer delayed until producer finishes 2_000 x 150px (300_000px > PHYS_PX_MAX):
        //    displacement saturates cleanly at PHYS_PX_MAX without wrapping or corrupting other
        //    fields, and still exits remote mode promptly once grace elapses.
        let p_buf_sat = Arc::clone(&buf);
        let sat_producer = thread::spawn(move || {
            for _ in 0..2_000 {
                p_buf_sat.record_physical_move(150);
            }
        });
        sat_producer.join().expect("join saturating producer");
        let saturated = buf.take_delta();
        assert_eq!(saturated.physical_events, 2_000);
        assert_eq!(saturated.physical_px, PHYS_PX_MAX);
        assert_eq!(saturated.injected_move_events, 0);
        assert_eq!(saturated.injected_px, 0);
        assert_eq!(saturated.injected_click_events, 0);
        assert!(!saturated.physical_before_injected_move);

        let mut det = RemoteInputDetector::default();
        activate_remote(&mut det, 1.0);
        assert!(det.update(1.10, saturated));
        assert!(!det.update(1.46, PointerActivityDelta::default()));

        // 3. Batched concurrent 150px stress bounded by Barriers (100 x 150px = 15_000px per batch
        //    << PHYS_PX_MAX): verifies exact 2_000 x 150px conservation under concurrency with zero
        //    saturation risk.
        const BATCHES: u32 = 20;
        const EVENTS_PER_BATCH: u32 = 100;
        let batch_start = Arc::new(Barrier::new(2));
        let batch_end = Arc::new(Barrier::new(2));
        let b_buf = Arc::clone(&buf);
        let b_start = Arc::clone(&batch_start);
        let b_end = Arc::clone(&batch_end);
        let batched_producer = thread::spawn(move || {
            for _ in 0..BATCHES {
                b_start.wait();
                for _ in 0..EVENTS_PER_BATCH {
                    b_buf.record_physical_move(150);
                }
                b_end.wait();
            }
        });

        let mut total_events: u64 = 0;
        let mut total_px: u64 = 0;
        for _ in 0..BATCHES {
            batch_start.wait();
            let mid = buf.take_delta();
            assert_eq!(mid.physical_events > 0, mid.physical_px > 0);
            assert_eq!(mid.physical_px, mid.physical_events * 150);
            total_events += u64::from(mid.physical_events);
            total_px += u64::from(mid.physical_px);

            batch_end.wait();
            let tail = buf.take_delta();
            assert_eq!(tail.physical_events > 0, tail.physical_px > 0);
            assert_eq!(tail.physical_px, tail.physical_events * 150);
            total_events += u64::from(tail.physical_events);
            total_px += u64::from(tail.physical_px);
        }
        batched_producer.join().expect("join batched producer");
        assert_eq!(total_events, u64::from(BATCHES * EVENTS_PER_BATCH));
        assert_eq!(total_px, u64::from(BATCHES * EVENTS_PER_BATCH) * 150);
    }
}
