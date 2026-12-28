#![allow(clippy::unwrap_used)]

use super::*;
use CursorKind::{Normal, Text};

fn rect(left: i32, right: i32) -> RECT {
    RECT {
        left,
        top: 10,
        right,
        bottom: 40,
    }
}

fn layout() -> Layout {
    Layout {
        fields: vec![rect(-300, -110), rect(-100, 0)],
        buttons: vec![rect(-300, -180), rect(-25, 0)],
    }
}

fn fixture() -> (EditCache, Receiver<Request>, Host) {
    let (worker, requests) = mpsc::channel();
    let cache = EditCache {
        worker: Some(worker),
        ..Default::default()
    };
    let host = Host {
        id: 1,
        bounds: rect(-300, 0),
    };
    (cache, requests, host)
}

#[test]
fn text_state_waits_for_layout_then_tracks_both_edit_fields() {
    let (mut cache, requests, host) = fixture();
    let now = Instant::now();
    let mut sample = |x, kind| cache.lookup(host, POINT { x, y: 20 }, now, kind);
    assert_eq!(sample(-90, Text), Text);
    for x in -89..-50 {
        assert_eq!(sample(x, Normal), Text);
    }
    requests.try_recv().unwrap().1.send(layout()).unwrap();
    assert_eq!(sample(-25, Normal), Normal);
    assert_eq!(sample(-26, Normal), Text);
    assert_eq!(sample(-100, Normal), Text);
    assert_eq!(sample(-101, Normal), Normal);
    assert_eq!(sample(-111, Normal), Text);
    assert_eq!(sample(-181, Normal), Normal);
    assert!(requests.try_recv().is_err());
}

#[test]
fn cached_layout_corrects_arrow_and_invalidates_when_host_resizes() {
    let (mut cache, requests, host) = fixture();
    let now = Instant::now();
    let point = POINT { x: -90, y: 10 };
    assert_eq!(cache.lookup(host, point, now, Normal), Normal);
    requests.try_recv().unwrap().1.send(layout()).unwrap();
    assert_eq!(cache.lookup(host, point, now, Normal), Text);
    let later = now + LAYOUT_REFRESH;
    assert_eq!(cache.lookup(host, point, later, Normal), Text);
    let refresh = requests.try_recv().unwrap().1;
    let resized = Host {
        bounds: rect(-320, 0),
        ..host
    };
    assert_eq!(cache.lookup(resized, point, later, Normal), Normal);
    refresh.send(layout()).unwrap();
    assert_eq!(cache.lookup(resized, point, later, Normal), Normal);
    assert!(requests.try_recv().is_ok());
}

#[test]
fn pending_text_ends_on_exit_custom_cursor_or_timeout() {
    let (mut cache, _, host) = fixture();
    let now = Instant::now();
    let point = POINT { x: -90, y: 10 };
    assert_eq!(cache.lookup(host, point, now, Text), Text);
    let pending = cache.pending.as_mut().unwrap();
    pending.saw_text = false;
    assert_eq!(cache.lookup(host, point, now, Normal), Normal);
    assert_eq!(cache.lookup(host, point, now, Text), Text);
    let later = now + LAYOUT_REFRESH;
    assert_eq!(cache.lookup(host, point, later, Normal), Normal);
}

#[cfg(test)]
#[path = "../tests/explorer_edits.rs"]
mod tests;
