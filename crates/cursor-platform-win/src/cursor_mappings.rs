//! Centralized cursor slot & runtime fingerprint mappings for Windows.
//!
//! Keep all `OCR_*` / `IDC_*` / registry slot mappings and built-in custom
//! `HCURSOR` silhouette templates in this single module so adding, tuning, or
//! removing a cursor only touches one table.

use cursor_core::CursorKind;

use crate::fingerprint::{CursorFingerprint, FingerprintRegistry};

/// Declarative mapping for one Windows standard cursor slot.
#[derive(Debug, Clone, Copy)]
pub struct StandardCursorSlot {
    pub kind: CursorKind,
    /// Win32 `OCR_*` / `MAKEINTRESOURCE(id)` identifier used by both
    /// `LoadCursorW` and `SetSystemCursor`.
    pub ocr_id: u32,
    /// Value name under `HKCU\Control Panel\Cursors`.
    pub registry_name: &'static str,
}

/// All 16 Windows standard cursor slots supported by `LoadCursorW` and `SetSystemCursor`.
///
/// Note: `NWPen` exists in the registry backup list (`REGISTRY_ONLY_CURSOR_NAMES`)
/// but has no public `OCR_NWPEN` constant for `SetSystemCursor`.
pub const STANDARD_CURSOR_SLOTS: &[StandardCursorSlot] = &[
    StandardCursorSlot {
        kind: CursorKind::Normal,
        ocr_id: 32512,
        registry_name: "Arrow",
    },
    StandardCursorSlot {
        kind: CursorKind::Text,
        ocr_id: 32513,
        registry_name: "IBeam",
    },
    StandardCursorSlot {
        kind: CursorKind::Wait,
        ocr_id: 32514,
        registry_name: "Wait",
    },
    StandardCursorSlot {
        kind: CursorKind::Crosshair,
        ocr_id: 32515,
        registry_name: "Crosshair",
    },
    StandardCursorSlot {
        kind: CursorKind::Alternate,
        ocr_id: 32516,
        registry_name: "UpArrow",
    },
    StandardCursorSlot {
        kind: CursorKind::NwseResize,
        ocr_id: 32642,
        registry_name: "SizeNWSE",
    },
    StandardCursorSlot {
        kind: CursorKind::NeswResize,
        ocr_id: 32643,
        registry_name: "SizeNESW",
    },
    StandardCursorSlot {
        kind: CursorKind::EwResize,
        ocr_id: 32644,
        registry_name: "SizeWE",
    },
    StandardCursorSlot {
        kind: CursorKind::NsResize,
        ocr_id: 32645,
        registry_name: "SizeNS",
    },
    StandardCursorSlot {
        kind: CursorKind::Move,
        ocr_id: 32646,
        registry_name: "SizeAll",
    },
    StandardCursorSlot {
        kind: CursorKind::NotAllowed,
        ocr_id: 32648,
        registry_name: "No",
    },
    StandardCursorSlot {
        kind: CursorKind::Pointer,
        ocr_id: 32649,
        registry_name: "Hand",
    },
    StandardCursorSlot {
        kind: CursorKind::Progress,
        ocr_id: 32650,
        registry_name: "AppStarting",
    },
    StandardCursorSlot {
        kind: CursorKind::Help,
        ocr_id: 32651,
        registry_name: "Help",
    },
    StandardCursorSlot {
        kind: CursorKind::Location,
        ocr_id: 32671,
        registry_name: "Pin",
    },
    StandardCursorSlot {
        kind: CursorKind::Person,
        ocr_id: 32672,
        registry_name: "Person",
    },
];

/// Extra registry cursor value names backed up/restored even without an `OCR_*` ID.
pub const REGISTRY_ONLY_CURSOR_NAMES: &[&str] = &["NWPen"];

/// Looks up the Win32 `OCR_*` cursor ID for a semantic [`CursorKind`].
pub fn ocr_id_for_kind(kind: CursorKind) -> Option<u32> {
    STANDARD_CURSOR_SLOTS
        .iter()
        .find(|slot| slot.kind == kind)
        .map(|slot| slot.ocr_id)
}

/// Declarative definition for a built-in custom `HCURSOR` silhouette template.
#[derive(Debug, Clone, Copy)]
pub struct BuiltinFingerprintDef {
    pub kind: CursorKind,
    pub label: &'static str,
    pub fingerprint: CursorFingerprint,
}

/// Built-in Windows Chromium silhouette fingerprints collected via
/// `Filide-Fluctus-Cursor.exe --dump-fingerprints`.
pub const BUILTIN_FINGERPRINTS: &[BuiltinFingerprintDef] = &[
    // Zoom lens (zoom-in / zoom-out share the same outer alpha silhouette;
    // interior +/- disambiguation runs in `fingerprint::classify_zoom_from_bgra`).
    BuiltinFingerprintDef {
        kind: CursorKind::ZoomIn,
        label: "win-chromium-zoom",
        fingerprint: CursorFingerprint {
            exact_hash: 0x2d334c13a1700eb7,
            silhouette: [
                0x07fe07fe03fc00f0,
                0x0fff0fff0fff0fff,
                0x1cf00ffc07fe07fe,
                0x4000e00070003800,
            ],
            active_bits: 127,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.3750, 0.3750),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Grab,
        label: "win-chromium-grab",
        fingerprint: CursorFingerprint {
            exact_hash: 0x748b785b6a80cf89,
            silhouette: [
                0x1bf01bf01b300700,
                0xffe0ffe0dfe0fbe0,
                0x3ffc7ffe7fff7ff7,
                0x0fe01fe01ff03ff8,
            ],
            active_bits: 157,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5833, 0.5833),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Grabbing,
        label: "win-chromium-grabbing",
        fingerprint: CursorFingerprint {
            exact_hash: 0x2c42d930158d3414,
            silhouette: [
                0xfff83ff83ff803c0,
                0xfffffffcfff8fff8,
                0xffffffffffffffff,
                0x1ff83ff83ffc3ffc,
            ],
            active_bits: 204,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5556, 0.4444),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Copy,
        label: "win-chromium-copy",
        fingerprint: CursorFingerprint {
            exact_hash: 0xbad07e1787a2eb5a,
            silhouette: [
                0x7c3ffe0f7c0f1000,
                0x0fff03ff11ff38ff,
                0x03ef03ff01ff1fff,
                0x06000f000f8007c3,
            ],
            active_bits: 134,
            aspect_ratio: 0.7188,
            hotspot_norm: (0.0435, 0.0625),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Alias,
        label: "win-chromium-alias",
        fingerprint: CursorFingerprint {
            exact_hash: 0xa2da378230a5b230,
            silhouette: [
                0xfe3ffc0ffc03fc00,
                0x07ff1bff1cffde3f,
                0x03ff01ff1fff0fff,
                0x06000f0007c307c3,
            ],
            active_bits: 147,
            aspect_ratio: 0.6970,
            hotspot_norm: (0.0435, 0.0909),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Cell,
        label: "win-chromium-cell",
        fingerprint: CursorFingerprint {
            exact_hash: 0x9a3e1c6028588539,
            silhouette: [
                0x0fe00fe00fe007e0,
                0xffffffffffff0fe0,
                0xfffeffffffffffff,
                0x0fe00fe00fe00fe0,
            ],
            active_bits: 173,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5000, 0.5000),
        },
    },

    BuiltinFingerprintDef {
        kind: CursorKind::ColResize,
        label: "win-chromium-col-resize",
        fingerprint: CursorFingerprint {
            exact_hash: 0x3f4a2033ab549196,
            silhouette: [
                0x0380038003800380,
                0xc386638c238c0380,
                0x238c238cc386fb9f,
                0x0380038003800380,
            ],
            active_bits: 79,
            aspect_ratio: 1.2400,
            hotspot_norm: (0.4839, 0.4800),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::RowResize,
        label: "win-chromium-row-resize",
        fingerprint: CursorFingerprint {
            exact_hash: 0xa266ab18e211989b,
            silhouette: [
                0x0d600fe003800100,
                0xffff000000000100,
                0x01000000ffffffff,
                0x038003c00d600100,
            ],
            active_bits: 79,
            aspect_ratio: 0.8065,
            hotspot_norm: (0.5600, 0.4839),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::VerticalText,
        label: "win-chromium-vertical-text",
        fingerprint: CursorFingerprint {
            exact_hash: 0xf48be278b378e3cc,
            silhouette: [
                0x8001800180018001,
                0x7ffe800180018001,
                0x800180017ffe7ffe,
                0x8001800180018001,
            ],
            active_bits: 68,
            aspect_ratio: 2.7000,
            hotspot_norm: (0.5185, 0.5000),
        },
    },
];

/// Registers every entry in [`BUILTIN_FINGERPRINTS`] into `reg`.
pub fn register_builtin_fingerprints(reg: &mut FingerprintRegistry) {
    for def in BUILTIN_FINGERPRINTS {
        reg.register(def.kind, def.label, def.fingerprint);
    }
}

#[cfg(test)]
mod tests {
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
}
