use super::*;
use std::collections::HashSet;

#[test]
fn standard_cursor_slots_have_unique_kinds_and_ocr_ids() {
    let mut kinds = HashSet::new();
    let mut ids = HashSet::new();
    for slot in STANDARD_CURSOR_SLOTS {
        assert!(kinds.insert(slot.kind), "duplicate kind {:?}", slot.kind);
        assert!(ids.insert(slot.ocr_id), "duplicate ocr_id {}", slot.ocr_id);
        assert_eq!(ocr_id_for_kind(slot.kind), Some(slot.ocr_id));
    }
    assert_eq!(ocr_id_for_kind(CursorKind::Pen), None);
    assert_eq!(ocr_id_for_kind(CursorKind::Grab), None);
}
