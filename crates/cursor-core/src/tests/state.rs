use super::*;

#[test]
fn canonical_ids_round_trip_for_all_known_kinds() {
    for kind in CursorKind::ALL_KNOWN {
        assert_eq!(CursorKind::from_id(kind.id()), Some(kind));
        if let Some(slot) = kind.windows_slot() {
            assert_eq!(CursorKind::from_id(slot), Some(kind));
        }
    }
    assert_eq!(CursorKind::from_id("openhand"), Some(CursorKind::Grab));
    assert_eq!(
        CursorKind::from_id("closedhand"),
        Some(CursorKind::Grabbing)
    );
    assert_eq!(CursorKind::from_id("nwpen"), Some(CursorKind::Pen));
    assert_eq!(CursorKind::from_id("nonexistent-cursor"), None);
}

#[test]
fn standard_and_extended_counts_match_all_known() {
    assert_eq!(
        CursorKind::ALL_STANDARD.len() + CursorKind::ALL_EXTENDED.len(),
        CursorKind::ALL_KNOWN.len()
    );
    assert!(CursorKind::ALL_EXTENDED.iter().all(|k| k.is_extended()));
    assert!(CursorKind::ALL_STANDARD.iter().all(|k| !k.is_extended()));
}
