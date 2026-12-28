//! WinUI can leave IDC_ARROW set over Explorer's search and address fields. Query
//! geometry off the render thread so a slow UI Automation provider cannot stall it.
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use cursor_core::{CursorKind, CursorSnapshot};
use windows::core::{Result, VARIANT};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
    UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_EditControlTypeId,
    UIA_IsEnabledPropertyId, UIA_IsOffscreenPropertyId, UIA_SplitButtonControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

const LAYOUT_REFRESH: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Host {
    id: isize,
    bounds: RECT,
}

#[derive(Debug, Default)]
struct Layout {
    fields: Vec<RECT>,
    buttons: Vec<RECT>,
}

impl Layout {
    fn contains(&self, point: POINT) -> bool {
        let hit =
            |r: &RECT| (r.left..r.right).contains(&point.x) && (r.top..r.bottom).contains(&point.y);
        self.fields.iter().any(hit) && !self.buttons.iter().any(hit)
    }
}

#[derive(Debug, Default)]
pub(super) struct EditCache {
    worker: Option<Sender<Request>>,
    pending: Option<Pending>,
    cached: Option<(Host, Instant, Layout)>,
}

#[derive(Debug)]
struct Pending {
    host: Host,
    since: Instant,
    result: Receiver<Layout>,
    saw_text: bool,
}

impl EditCache {
    pub(super) fn resolve(
        &mut self,
        hwnd: Option<HWND>,
        snap: &CursorSnapshot,
        custom: bool,
    ) -> CursorKind {
        let Some(hwnd) =
            hwnd.filter(|_| !custom && matches!(snap.kind, CursorKind::Normal | CursorKind::Text))
        else {
            if let Some(pending) = &mut self.pending {
                pending.saw_text = false;
            }
            return snap.kind;
        };
        let mut bounds = RECT::default();
        // SAFETY: This HWND came from the current hit test. A closed host is a miss.
        if unsafe { GetWindowRect(hwnd, &mut bounds) }.is_err() {
            return snap.kind;
        }
        let host = Host {
            id: hwnd.0 as isize,
            bounds,
        };
        let point = POINT {
            x: snap.position.x as i32,
            y: snap.position.y as i32,
        };
        self.lookup(host, point, Instant::now(), snap.kind)
    }

    fn lookup(&mut self, host: Host, point: POINT, now: Instant, kind: CursorKind) -> CursorKind {
        if let Some(request) = self.pending.take() {
            match request.result.try_recv() {
                Ok(layout) if request.host == host => {
                    self.cached = Some((host, request.since, layout))
                }
                Ok(_) => {}
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.cached = Some((request.host, now, Layout::default()));
                }
                Err(TryRecvError::Empty) => self.pending = Some(request),
            }
        }
        let current = self.cached.as_ref().filter(|(key, _, _)| *key == host);
        let hit = current.map(|(_, _, layout)| layout.contains(point));
        if self.pending.is_none()
            && !current.is_some_and(|(_, at, _)| now.duration_since(*at) < LAYOUT_REFRESH)
        {
            self.request(host, now);
        }
        if let Some(inside) = hit {
            return if inside { CursorKind::Text } else { kind };
        }
        if let Some(query) = &mut self.pending {
            query.saw_text = query.host == host
                && now.duration_since(query.since) < LAYOUT_REFRESH
                && (query.saw_text || kind == CursorKind::Text);
            if query.saw_text {
                return CursorKind::Text;
            }
        }
        kind
    }

    fn request(&mut self, host: Host, now: Instant) {
        if self.worker.is_none() {
            self.worker = start_worker();
        }
        let (reply, result) = mpsc::channel();
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.send((host.id, reply)).is_ok())
        {
            self.pending = Some(Pending {
                host,
                since: now,
                result,
                saw_text: false,
            });
        } else {
            self.worker = None;
            self.cached = Some((host, now, Layout::default()));
        }
    }
}

type Request = (isize, Sender<Layout>);

fn start_worker() -> Option<Sender<Request>> {
    let (requests, incoming) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("explorer-edits".into())
        .spawn(move || {
            // SAFETY: This worker owns and releases its COM apartment and interfaces.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                if let Ok(ui) =
                    CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                {
                    for (id, reply) in incoming {
                        let layout = read_layout(&ui, HWND(id as *mut _)).unwrap_or_default();
                        let _ = reply.send(layout);
                    }
                }
                CoUninitialize();
            }
        })
        .ok()?;
    Some(requests)
}

fn read_layout(ui: &IUIAutomation, hwnd: HWND) -> Result<Layout> {
    // SAFETY: UIA validates the HWND and all interfaces stay on the COM worker.
    unsafe {
        let host = ui.ElementFromHandle(hwnd)?;
        let control =
            |id: i32| ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(id));
        let roles = ui.CreateOrConditionFromNativeArray(&[
            Some(control(UIA_EditControlTypeId.0)?),
            Some(control(UIA_ButtonControlTypeId.0)?),
            Some(control(UIA_SplitButtonControlTypeId.0)?),
        ])?;
        let cache = ui.CreateCacheRequest()?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.AddProperty(UIA_IsEnabledPropertyId)?;
        cache.AddProperty(UIA_IsOffscreenPropertyId)?;
        let items = host.FindAllBuildCache(TreeScope_Descendants, &roles, &cache)?;
        let mut layout = Layout::default();
        for index in 0..items.Length()? {
            let item = items.GetElement(index)?;
            if item.CachedIsOffscreen()?.as_bool() {
                continue;
            }
            let bounds = item.CachedBoundingRectangle()?;
            if item.CachedControlType()? != UIA_EditControlTypeId {
                layout.buttons.push(bounds);
            } else if item.CachedIsEnabled()?.as_bool() {
                layout.fields.push(bounds);
            }
        }
        Ok(layout)
    }
}
