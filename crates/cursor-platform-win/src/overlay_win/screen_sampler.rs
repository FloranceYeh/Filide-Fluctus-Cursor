//! Desktop BitBlt can block for several refresh periods. Only the worker owns
//! capture DCs. Keep one pending location and swap buffers outside GDI calls.
use super::BackingSurface;
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::Graphics::Gdi::{BitBlt, GdiFlush, GetDC, ReleaseDC, CAPTUREBLT, SRCCOPY};

// Cover ordinary motion during a slow readback without translating stale pixels.
const MARGIN: u32 = 128;
const MAX_AGE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy)]
struct Region {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
}

impl Region {
    fn offset(self, target: Self) -> Option<usize> {
        let x = u32::try_from(target.x.checked_sub(self.x)?).ok()?;
        let y = u32::try_from(target.y.checked_sub(self.y)?).ok()?;
        if x.checked_add(target.w)? > self.w || y.checked_add(target.h)? > self.h {
            return None;
        }
        Some((y as usize * self.w as usize + x as usize) * 4)
    }
}

#[derive(Default, Debug)]
struct Frame {
    valid: Option<(Region, Instant)>,
    bytes: Vec<u8>,
}

#[derive(Default, Debug)]
struct Mailbox {
    pending: Option<Region>,
    ready: bool,
    frame: Frame,
    stop: bool,
}

#[derive(Debug)]
pub(super) struct Sampler {
    shared: Arc<Mutex<Mailbox>>,
    worker: thread::Thread,
    current: Frame,
}

impl Sampler {
    pub(super) fn start(excluded: bool) -> Option<Self> {
        let shared = Arc::new(Mutex::new(Mailbox::default()));
        let inbox = shared.clone();
        let handle = thread::Builder::new()
            .name("cursor-sampler".into())
            .spawn(move || {
                let mut scratch = None;
                let mut frame = Frame::default();
                loop {
                    let target = {
                        let mut state = inbox
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if state.stop {
                            return;
                        }
                        state.pending.take()
                    };
                    let Some(target) = target else {
                        thread::park();
                        continue;
                    };
                    let started = Instant::now();
                    frame.valid = capture(&mut scratch, target, excluded, &mut frame.bytes)
                        .map(|region| (region, started));
                    let mut state = inbox
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    std::mem::swap(&mut state.frame, &mut frame);
                    state.ready = true;
                }
            })
            .ok()?;
        Some(Self {
            shared,
            worker: handle.thread().clone(),
            current: Frame::default(),
        })
    }

    pub(super) fn request(&mut self, x: i32, y: i32, w: u32, h: u32) -> Option<(&[u8], u32)> {
        let target = Region { x, y, w, h };
        {
            let mut state = self
                .shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.pending = Some(target);
            if state.ready {
                std::mem::swap(&mut self.current, &mut state.frame);
                state.ready = false;
            }
        }
        self.worker.unpark();
        let (region, started) = self.current.valid?;
        if started.elapsed() > MAX_AGE {
            return None;
        }
        Some((self.current.bytes.get(region.offset(target)?..)?, region.w))
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        // No join on the render thread. The worker retains only its own DIB and mailbox.
        self.shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .stop = true;
        self.worker.unpark();
    }
}

fn capture(
    scratch: &mut Option<Box<BackingSurface>>,
    target: Region,
    excluded: bool,
    bytes: &mut Vec<u8>,
) -> Option<Region> {
    let w = target.w.checked_add(2 * MARGIN)?;
    let h = target.h.checked_add(2 * MARGIN)?;
    if scratch
        .as_ref()
        .map_or(true, |s| s.width < w || s.height < h)
    {
        *scratch = Some(BackingSurface::new(w, h).ok()?);
    }
    let dib = scratch.as_ref()?;
    let region = Region {
        x: target.x.saturating_sub(MARGIN as i32),
        y: target.y.saturating_sub(MARGIN as i32),
        w: dib.width,
        h: dib.height,
    };
    let rop = if excluded {
        SRCCOPY | CAPTUREBLT
    } else {
        SRCCOPY
    };
    // SAFETY: All DCs and the DIB belong to this worker. Flush before CPU access.
    unsafe {
        let dc = GetDC(None);
        if dc.0.is_null() {
            return None;
        }
        let result = BitBlt(
            dib.mem_dc,
            0,
            0,
            region.w as i32,
            region.h as i32,
            dc,
            region.x,
            region.y,
            rop,
        );
        let flushed = GdiFlush().as_bool();
        ReleaseDC(None, dc);
        if result.is_err() || !flushed {
            return None;
        }
        bytes.clear();
        bytes.extend_from_slice(std::slice::from_raw_parts(dib.bits, dib.byte_len()));
    }
    Some(region)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_use_absolute_coordinates_and_reject_partial_coverage() {
        let area = Region {
            x: -200,
            y: -100,
            w: 300,
            h: 250,
        };
        let target = Region {
            x: 90,
            y: 130,
            w: 10,
            h: 20,
        };
        assert_eq!(area.offset(target), Some((230 * 300 + 290) * 4));
        assert_eq!(area.offset(Region { x: 91, ..target }), None);
        assert_eq!(area.offset(Region { y: -101, ..target }), None);
        assert_eq!(
            area.offset(Region {
                x: i32::MAX,
                ..target
            }),
            None
        );
    }
}
