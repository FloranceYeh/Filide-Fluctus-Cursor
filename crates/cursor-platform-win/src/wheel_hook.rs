//! Keep the synchronous low-level hook independent of rendering and frame pacing.
use std::cell::{Cell, RefCell};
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

use crate::remote::{is_any_injected_flags, is_remote_injected_flags, PointerActivityDelta};

#[derive(Debug, Default)]
struct HookCounters {
    wheel_delta: AtomicI32,
    track_remote: AtomicBool,
    watch_physical: AtomicBool,
    injected_move_events: AtomicU32,
    injected_px: AtomicU32,
    injected_click_events: AtomicU32,
    physical_events: AtomicU32,
    physical_px: AtomicU32,
}

thread_local! {
    // Only the hook installer receives its callbacks. No lock and no allocation in the callback.
    static COUNTERS: RefCell<Option<Arc<HookCounters>>> = const { RefCell::new(None) };
    static LAST_PT: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static TRACKING_ACTIVE: Cell<bool> = const { Cell::new(false) };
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
                match msg {
                    WM_MOUSEWHEEL => {
                        counters
                            .wheel_delta
                            .fetch_add(wheel_delta(info.mouseData), Ordering::Relaxed);
                    }
                    WM_MOUSEMOVE => {
                        if !counters.track_remote.load(Ordering::Relaxed) {
                            TRACKING_ACTIVE.with(|active| {
                                if active.get() {
                                    active.set(false);
                                    LAST_PT.with(|cell| cell.set(None));
                                }
                            });
                            return;
                        }
                        let is_remote = is_remote_injected_flags(info.flags, info.dwExtraInfo);
                        let is_physical = !is_any_injected_flags(info.flags);
                        if !is_remote
                            && !(is_physical && counters.watch_physical.load(Ordering::Relaxed))
                        {
                            if is_physical {
                                // Hot path for local physical mice: zero atomic writes and no
                                // TLS writes once tracking has settled back to inactive.
                                TRACKING_ACTIVE.with(|active| {
                                    if active.get() {
                                        active.set(false);
                                        LAST_PT.with(|cell| cell.set(None));
                                    }
                                });
                            }
                            return;
                        }
                        let cur = (info.pt.x, info.pt.y);
                        let dist = TRACKING_ACTIVE.with(|active| {
                            if !active.get() {
                                active.set(true);
                                LAST_PT.with(|cell| cell.set(Some(cur)));
                                return 0;
                            }
                            LAST_PT.with(|cell| {
                                let prev = cell.replace(Some(cur));
                                prev.map_or(0, |(px, py)| {
                                    cur.0
                                        .saturating_sub(px)
                                        .unsigned_abs()
                                        .saturating_add(cur.1.saturating_sub(py).unsigned_abs())
                                        .min(10_000)
                                })
                            })
                        });
                        if dist > 0 {
                            if is_remote {
                                counters
                                    .injected_move_events
                                    .fetch_add(1, Ordering::Relaxed);
                                counters.injected_px.fetch_add(dist, Ordering::Relaxed);
                            } else if is_physical {
                                counters.physical_events.fetch_add(1, Ordering::Relaxed);
                                counters.physical_px.fetch_add(dist, Ordering::Relaxed);
                            }
                        }
                    }
                    WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                        if !counters.track_remote.load(Ordering::Relaxed) {
                            return;
                        }
                        if is_remote_injected_flags(info.flags, info.dwExtraInfo) {
                            counters
                                .injected_click_events
                                .fetch_add(1, Ordering::Relaxed);
                        } else if !is_any_injected_flags(info.flags)
                            && counters.watch_physical.load(Ordering::Relaxed)
                        {
                            counters.physical_events.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    _ => {}
                }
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
                LAST_PT.with(|cell| cell.set(None));
                TRACKING_ACTIVE.with(|active| active.set(false));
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
        if self.counters.track_remote.load(Ordering::Relaxed) != enabled {
            self.counters.track_remote.store(enabled, Ordering::Relaxed);
        }
    }

    pub(super) fn set_watch_physical(&self, watch: bool) {
        if self.counters.watch_physical.load(Ordering::Relaxed) != watch {
            self.counters.watch_physical.store(watch, Ordering::Relaxed);
        }
    }

    pub(super) fn take_pointer_activity(&self) -> PointerActivityDelta {
        if !self.counters.watch_physical.load(Ordering::Relaxed)
            && self.counters.injected_move_events.load(Ordering::Relaxed) == 0
            && self.counters.injected_click_events.load(Ordering::Relaxed) == 0
        {
            return PointerActivityDelta::default();
        }
        PointerActivityDelta {
            injected_move_events: self
                .counters
                .injected_move_events
                .swap(0, Ordering::Relaxed),
            injected_px: self.counters.injected_px.swap(0, Ordering::Relaxed),
            injected_click_events: self
                .counters
                .injected_click_events
                .swap(0, Ordering::Relaxed),
            physical_events: self.counters.physical_events.swap(0, Ordering::Relaxed),
            physical_px: self.counters.physical_px.swap(0, Ordering::Relaxed),
        }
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
}
