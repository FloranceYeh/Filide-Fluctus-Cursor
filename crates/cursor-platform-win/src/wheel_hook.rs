//! Keep the synchronous low-level hook independent of rendering and frame pacing.
use std::cell::RefCell;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, MsgWaitForMultipleObjectsEx, PeekMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    WH_MOUSE_LL, WM_MOUSEWHEEL, WM_QUIT,
};

thread_local! {
    // Only the hook installer receives its callbacks. No lock and no allocation in the callback.
    static WHEEL: RefCell<Option<Arc<AtomicI32>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
        // SAFETY: for HC_ACTION, Windows supplies an MSLLHOOKSTRUCT for this callback.
        let data = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).mouseData };
        WHEEL.with(|slot| {
            if let Some(accumulator) = slot.borrow().as_ref() {
                accumulator.fetch_add(wheel_delta(data), Ordering::Relaxed);
            }
        });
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
    delta: Arc<AtomicI32>,
    #[cfg(test)]
    thread_id: u32,
}

impl WheelHook {
    pub(super) fn start() -> Option<Self> {
        // SAFETY: unnamed manual-reset event with default security and initially nonsignaled.
        let stop = unsafe { CreateEventW(None, true, false, None) }.ok()?.0 as usize;
        let (ready, started) = mpsc::sync_channel::<Result<u32, ()>>(1);
        let delta = Arc::new(AtomicI32::new(0));
        let counter = Arc::clone(&delta);
        let thread = thread::Builder::new()
            .name("cursor-wheel".into())
            .spawn(move || {
                WHEEL.with(|slot| slot.replace(Some(counter)));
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
                    delta,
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
        self.delta.swap(0, Ordering::Relaxed)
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
