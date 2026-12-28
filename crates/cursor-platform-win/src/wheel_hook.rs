//! Keep the synchronous low-level hook independent of rendering and frame pacing.
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    WH_MOUSE_LL, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN,
};

use crate::remote::{
    is_any_injected_flags, is_remote_injected_flags, PointerActivityBuffer, PointerActivityDelta,
};

#[derive(Debug, Default)]
struct HookCounters {
    wheel_delta: AtomicI32,
    track_remote: AtomicBool,
    watch_physical: AtomicBool,
    tracking_epoch: AtomicU32,
    activity: PointerActivityBuffer,
}

impl HookCounters {
    fn set_track_remote(&self, enabled: bool) {
        if self.track_remote.load(Ordering::Acquire) == enabled {
            return;
        }
        if enabled {
            self.activity.clear();
            self.tracking_epoch.fetch_add(1, Ordering::Release);
            self.track_remote.store(true, Ordering::Release);
        } else {
            self.track_remote.store(false, Ordering::Release);
            self.watch_physical.store(false, Ordering::Release);
            self.activity.clear();
        }
    }

    fn set_watch_physical(&self, watch: bool) {
        if self.watch_physical.load(Ordering::Acquire) != watch {
            self.watch_physical.store(watch, Ordering::Release);
        }
    }

    fn take_pointer_activity(&self) -> PointerActivityDelta {
        self.activity.take_delta()
    }
}

#[derive(Debug, Default)]
struct HookThreadState {
    last_pt: Option<(i32, i32)>,
    tracking_active: bool,
    last_epoch: u32,
}

thread_local! {
    // Only the hook installer receives its callbacks. No lock and no allocation in the callback.
    static COUNTERS: RefCell<Option<Arc<HookCounters>>> = const { RefCell::new(None) };
    static HOOK_STATE: RefCell<HookThreadState> = const {
        RefCell::new(HookThreadState {
            last_pt: None,
            tracking_active: false,
            last_epoch: 0,
        })
    };
}

fn process_mouse_event(
    counters: &HookCounters,
    state: &mut HookThreadState,
    msg: u32,
    pt: (i32, i32),
    mouse_data: u32,
    flags: u32,
    extra_info: usize,
) {
    match msg {
        WM_MOUSEWHEEL => {
            counters
                .wheel_delta
                .fetch_add(wheel_delta(mouse_data), Ordering::Relaxed);
        }
        WM_MOUSEMOVE => {
            if !counters.track_remote.load(Ordering::Acquire) {
                if state.tracking_active {
                    state.tracking_active = false;
                    state.last_pt = None;
                }
                return;
            }
            let is_remote = is_remote_injected_flags(flags, extra_info);
            let is_physical = !is_any_injected_flags(flags);
            if !is_remote && !(is_physical && counters.watch_physical.load(Ordering::Acquire)) {
                if is_physical && state.tracking_active {
                    // Hot path for local physical mice: zero atomic writes and no
                    // TLS writes once tracking has settled back to inactive.
                    state.tracking_active = false;
                    state.last_pt = None;
                }
                return;
            }
            let epoch = counters.tracking_epoch.load(Ordering::Acquire);
            if state.last_epoch != epoch {
                state.last_epoch = epoch;
                state.tracking_active = false;
                state.last_pt = None;
            }
            let dist = if !state.tracking_active {
                state.tracking_active = true;
                state.last_pt = Some(pt);
                0
            } else {
                let prev = state.last_pt.replace(pt);
                prev.map_or(0, |(px, py)| {
                    pt.0.saturating_sub(px)
                        .unsigned_abs()
                        .saturating_add(pt.1.saturating_sub(py).unsigned_abs())
                        .min(10_000)
                })
            };
            if dist > 0 {
                if is_remote {
                    counters.activity.record_injected_move(dist);
                } else if is_physical {
                    counters.activity.record_physical_move(dist);
                }
            }
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            if !counters.track_remote.load(Ordering::Acquire) {
                return;
            }
            if is_remote_injected_flags(flags, extra_info) {
                counters.activity.record_injected_click();
            } else if !is_any_injected_flags(flags)
                && counters.watch_physical.load(Ordering::Acquire)
            {
                counters.activity.record_physical_click();
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if matches!(
            msg,
            WM_MOUSEWHEEL | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
        ) {
            // SAFETY: for HC_ACTION, Windows supplies an MSLLHOOKSTRUCT for this callback.
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            COUNTERS.with(|slot| {
                let borrow = slot.borrow();
                let Some(counters) = borrow.as_ref() else {
                    return;
                };
                HOOK_STATE.with(|state_cell| {
                    let mut state = state_cell.borrow_mut();
                    process_mouse_event(
                        counters,
                        &mut state,
                        msg,
                        (info.pt.x, info.pt.y),
                        info.mouseData,
                        info.flags,
                        info.dwExtraInfo,
                    );
                });
            });
        }
    }
    // Never suppress input, including motion and non-client dragging.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn wheel_delta(data: u32) -> i32 {
    ((data >> 16) as i16) as i32
}

/// Event, worker and accumulator belong to one tracker. The worker blocks indefinitely when idle.
#[derive(Debug)]
pub(super) struct WheelHook {
    // HANDLE cannot be sent directly. Both threads share this event; only Drop closes it,
    // after the worker has exited. Nothing outside this type receives the handle.
    stop: usize,
    thread: Option<JoinHandle<()>>,
    counters: Arc<HookCounters>,
    #[cfg(test)]
    thread_id: u32,
}

impl WheelHook {
    pub(super) fn start() -> Option<Self> {
        // SAFETY: unnamed manual-reset event with default security and initially nonsignaled.
        let stop = unsafe { CreateEventW(None, true, false, None) }.ok()?.0 as usize;
        let (ready, started) = mpsc::sync_channel::<Result<u32, ()>>(1);
        let counters = Arc::new(HookCounters::default());
        let worker_counters = Arc::clone(&counters);
        let thread = thread::Builder::new()
            .name("cursor-wheel".into())
            .spawn(move || {
                HOOK_STATE.with(|cell| *cell.borrow_mut() = HookThreadState::default());
                COUNTERS.with(|slot| slot.replace(Some(worker_counters)));
                // SAFETY: non-injected low-level hook whose callback lives for the entire program.
                let Ok(hook) = (unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(callback), None, 0) })
                else {
                    // Always notify the creator. A failed hook registration must not leave
                    // startup blocked forever on started.recv().
                    let _ = ready.send(Err(()));
                    return;
                };
                // SAFETY: PeekMessage creates a message queue before the caller can use the worker.
                let mut msg = MSG::default();
                unsafe {
                    let _ = PeekMessageW(
                        &mut msg,
                        None,
                        0,
                        0,
                        windows::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
                    );
                }
                let id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
                if ready.send(Ok(id)).is_ok() {
                    let events = [HANDLE(stop as *mut _)];
                    'pump: loop {
                        let wake = unsafe {
                            MsgWaitForMultipleObjectsEx(
                                Some(&events),
                                INFINITE,
                                QS_ALLINPUT,
                                MWMO_INPUTAVAILABLE,
                            )
                        };
                        if wake != windows::Win32::Foundation::WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                            break; // stop signaled, or wait failed
                        }
                        // Bound posted-message work so a continuously busy queue cannot starve shutdown.
                        for _ in 0..32 {
                            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                                break;
                            }
                            if msg.message == WM_QUIT {
                                break 'pump;
                            }
                            #[cfg(test)]
                            if msg.message == TEST_PING {
                                TEST_PONG.store(id, Ordering::Release);
                            }
                            unsafe {
                                DispatchMessageW(&msg);
                            }
                        }
                    }
                }
                // SAFETY: this thread owns the registration and is done processing callbacks.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            });
        if let Ok(thread) = thread {
            if let Ok(Ok(_id)) = started.recv() {
                return Some(Self {
                    stop,
                    thread: Some(thread),
                    counters,
                    #[cfg(test)]
                    thread_id: _id,
                });
            }
            let _ = thread.join();
        }
        let _ = unsafe { CloseHandle(HANDLE(stop as *mut _)) };
        None
    }

    pub(super) fn take_delta(&self) -> i32 {
        self.counters.wheel_delta.swap(0, Ordering::Relaxed)
    }

    pub(super) fn set_track_remote(&self, enabled: bool) {
        self.counters.set_track_remote(enabled);
    }

    pub(super) fn set_watch_physical(&self, watch: bool) {
        self.counters.set_watch_physical(watch);
    }

    pub(super) fn take_pointer_activity(&self) -> PointerActivityDelta {
        self.counters.take_pointer_activity()
    }
}

impl Drop for WheelHook {
    fn drop(&mut self) {
        let event = HANDLE(self.stop as *mut _);
        // SAFETY: event remains valid until the worker has stopped.
        let _ = unsafe { SetEvent(event) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let _ = unsafe { CloseHandle(event) };
    }
}

#[cfg(test)]
const TEST_PING: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 57;
#[cfg(test)]
static TEST_PONG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW;

    #[test]
    fn signed_wheel_data_keeps_negative_and_partial_detents() {
        assert_eq!(wheel_delta(0x0078_ff00), 120);
        assert_eq!(wheel_delta(0xff88_0000), -120);
        assert_eq!(wheel_delta(0x001e_0001), 30);
    }

    #[test]
    fn hook_pump_remains_responsive_without_pumping_the_render_thread(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let hook = WheelHook::start().ok_or("Windows hook registration failed")?;
        assert_ne!(hook.thread_id, unsafe {
            windows::Win32::System::Threading::GetCurrentThreadId()
        });
        // No fake input, cursor movements, keystrokes or changes to the user's desktop.
        unsafe { PostThreadMessageW(hook.thread_id, TEST_PING, WPARAM(0), LPARAM(0)) }?;
        let until = Instant::now() + Duration::from_secs(2);
        while TEST_PONG.load(Ordering::Acquire) != hook.thread_id {
            assert!(Instant::now() < until, "hook pump blocked on UI thread");
            thread::sleep(Duration::from_millis(2));
        }
        drop(hook); // releases and joins the worker without needing a UI message pump
        Ok(())
    }

    #[test]
    fn hook_event_processor_preserves_order_filters_touch_and_clears_residue_on_toggle() {
        use crate::remote::LLMHF_INJECTED;

        let counters = HookCounters::default();
        let mut state = HookThreadState::default();

        // Disabled fast path ignores all injected and physical moves/clicks.
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (0, 0),
            0,
            LLMHF_INJECTED,
            0,
        );
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (50, 0),
            0,
            LLMHF_INJECTED,
            0,
        );
        process_mouse_event(
            &counters,
            &mut state,
            WM_LBUTTONDOWN,
            (50, 0),
            0,
            LLMHF_INJECTED,
            0,
        );
        assert_eq!(
            counters.take_pointer_activity(),
            PointerActivityDelta::default()
        );

        // Enable remote tracking: first move seeds anchor, second records injected distance.
        counters.set_track_remote(true);
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (100, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (112, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        // Touch/pen synthesized event (MI_WP_SIGNATURE) must be completely ignored.
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (250, 100),
            0,
            LLMHF_INJECTED,
            0xFF51_5700,
        );
        // Physical move while `watch_physical == false` hits fast path and records nothing.
        process_mouse_event(&counters, &mut state, WM_MOUSEMOVE, (260, 100), 0, 0, 0);
        let d1 = counters.take_pointer_activity();
        assert_eq!(d1.injected_move_events, 1);
        assert_eq!(d1.injected_px, 12);
        assert_eq!(d1.physical_events, 0);

        // Enable physical watching: injected move followed by physical moves in the same frame
        // preserves the trailing physical takeover distance.
        counters.set_watch_physical(true);
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (100, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (102, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        process_mouse_event(&counters, &mut state, WM_MOUSEMOVE, (132, 100), 0, 0, 0);
        process_mouse_event(&counters, &mut state, WM_MOUSEMOVE, (162, 100), 0, 0, 0);
        process_mouse_event(
            &counters,
            &mut state,
            WM_LBUTTONDOWN,
            (162, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        let d2 = counters.take_pointer_activity();
        assert_eq!(d2.injected_move_events, 1);
        assert_eq!(d2.injected_px, 2);
        assert_eq!(d2.physical_events, 2);
        assert_eq!(d2.physical_px, 60);
        assert_eq!(d2.injected_click_events, 1);

        // Disabling remote tracking must flush any undrained residual activity and reset anchor.
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (200, 100),
            0,
            LLMHF_INJECTED,
            0,
        );
        counters.set_track_remote(false);
        assert_eq!(
            counters.take_pointer_activity(),
            PointerActivityDelta::default()
        );
        assert!(!counters.watch_physical.load(Ordering::Acquire));

        // Re-enabling starts a fresh epoch so the first move re-seeds `last_pt` (zero stale jump).
        counters.set_track_remote(true);
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (900, 900),
            0,
            LLMHF_INJECTED,
            0,
        );
        assert_eq!(
            counters.take_pointer_activity(),
            PointerActivityDelta::default()
        );
        process_mouse_event(
            &counters,
            &mut state,
            WM_MOUSEMOVE,
            (915, 900),
            0,
            LLMHF_INJECTED,
            0,
        );
        let d3 = counters.take_pointer_activity();
        assert_eq!(d3.injected_move_events, 1);
        assert_eq!(d3.injected_px, 15);
    }
}
