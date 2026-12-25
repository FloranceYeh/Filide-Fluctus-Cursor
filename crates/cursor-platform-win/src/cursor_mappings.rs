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
    BuiltinFingerprintDef {
        kind: CursorKind::Grab,
        label: "win-chromium-grab",
        fingerprint: CursorFingerprint {
            exact_hash: 0xdec6645d5f3539f5,
            silhouette: [
                0x001e0000001e0000,
                0x01ffbc00001e0000,
                0x0fffff000fffff00,
                0x0fffff000fffff00,
                0x7fffff007fffff00,
                0xfffffc00fffffc00,
                0xfffffc00fffffc00,
                0xfffffcf8fffffc00,
                0x7ffffffffffffcf8,
                0x7fffffff7fffffff,
                0x7ffffff87fffffff,
                0x1ffffff01ffffff0,
                0x0fffff001fffffc0,
                0x0fffff000fffff00,
                0x01fffc000ffffc00,
                0x00fff80001fffc00,
            ],
            luma_mask: [
                0x001e0000001e0000,
                0x01e1bc00001e0000,
                0x0ee1c3000ee1c300,
                0x0e21c3000e21c300,
                0x7e21c7007e21c700,
                0x8e2184009e218400,
                0x8e2184008e218400,
                0xee0004f88e218400,
                0x600007c7ee0004f8,
                0x6000040760000407,
                0x7000380860000407,
                0x1000003010000030,
                0x0e000300100000c0,
                0x0e0003000e000300,
                0x010004000e000400,
                0x00fff80001000400,
            ],
            active_bits: 662,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5926, 0.5926),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Grabbing,
        label: "win-chromium-grabbing",
        fingerprint: CursorFingerprint {
            exact_hash: 0x768f9de90c60b47f,
            silhouette: [
                0x0007c0000007c000,
                0x0007c0000007c000,
                0x0fffffe001ffff80,
                0x0fffffe00fffffe0,
                0x1fffffe01fffffe0,
                0xffffffe0ffffffe0,
                0xfffffffcffffffe0,
                0xffffffffffffffff,
                0xffffffffffffffff,
                0x1fffffffffffffff,
                0x1fffffff1fffffff,
                0x0ffffffc1fffffff,
                0x0ffffffc0ffffffc,
                0x0fffffe00fffffe0,
                0x01ffffe001ffffe0,
                0x007fff8001ffffe0,
            ],
            luma_mask: [
                0x0007c0000007c000,
                0x0007c0000007c000,
                0x0e08386001f83f80,
                0x0e0838600e083860,
                0x1e0838601e083860,
                0xee000060ee000060,
                0xe000007cee000060,
                0xe0000063e0000063,
                0xf0000383e0000063,
                0x10000003f0000383,
                0x1000000310000003,
                0x0e00001c10000003,
                0x0e00001c0e00001c,
                0x0e0000600e000060,
                0x0180006001800060,
                0x007fff8001800060,
            ],
            active_bits: 742,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5238, 0.4762),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Copy,
        label: "win-chromium-copy",
        fingerprint: CursorFingerprint {
            exact_hash: 0xb07abba1ab16db5b,
            silhouette: [
                0x0300000003000000,
                0x3ff0007f0fe0001f,
                0xfffe01ff3ff0007f,
                0x3ff00fff3ff00fff,
                0x0300ffff0fe01fff,
                0x0001ffff0300ffff,
                0x000fffff000fffff,
                0x00ffffff001fffff,
                0x03ffffff00ffffff,
                0x0001ffff0001ffff,
                0x000ffe7f0001ffff,
                0x000ff01f000ffe7f,
                0x001fe007001fe007,
                0x00ff0000001fe000,
                0x00ff000000ff0000,
                0x001e0000001e0000,
            ],
            luma_mask: [
                0x0000000000000000,
                0x030000670300001f,
                0x3ff0018703000067,
                0x03000e0703000e07,
                0x0000e00703001007,
                0x000100070000e007,
                0x000e0007000e0007,
                0x00e0000700100007,
                0x03ff000700e00007,
                0x00010e0700010e07,
                0x000e1e6700010f87,
                0x000e101f000e1e67,
                0x0010e0070010e007,
                0x00e100000010e000,
                0x00e1000000e10000,
                0x001e0000001e0000,
            ],
            active_bits: 488,
            aspect_ratio: 0.7188,
            hotspot_norm: (0.0435, 0.0625),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Alias,
        label: "win-chromium-alias",
        fingerprint: CursorFingerprint {
            exact_hash: 0xcede71fb66c039c9,
            silhouette: [
                0xfff00000fff00000,
                0xffe0001ffff00000,
                0xfff0007ffff0007f,
                0xf3fe0ffffffe01ff,
                0x00fe1ffff3fe0fff,
                0x03f0ffff03f0ffff,
                0x000fffff03e1ffff,
                0x001fffff000fffff,
                0x00ffffff00ffffff,
                0x0001ffff03ffffff,
                0x0001ffff0001ffff,
                0x000ffe7f000ffe7f,
                0x001fe007000ff01f,
                0x001fe000001fe007,
                0x00ff000000ff0000,
                0x001e000000ff0000,
            ],
            luma_mask: [
                0x3fe0000000000000,
                0x3f00001f3fe00000,
                0x3fe000673fe00067,
                0x00f00e0733f00187,
                0x0010100700f00e07,
                0x00e0e00700e0e007,
                0x000e000700010007,
                0x00100007000e0007,
                0x00e0000700e00007,
                0x00010e0703ff0007,
                0x00010f8700010e07,
                0x000e1e67000e1e67,
                0x0010e007000e101f,
                0x0010e0000010e007,
                0x00e1000000e10000,
                0x001e000000e10000,
            ],
            active_bits: 543,
            aspect_ratio: 0.6970,
            hotspot_norm: (0.0435, 0.0909),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::ColResize,
        label: "win-chromium-col-resize",
        fingerprint: CursorFingerprint {
            exact_hash: 0xe006101ef85beefa,
            silhouette: [
                0x0006c0000006c000,
                0x0006c0000006c000,
                0x0006c0000006c000,
                0x0006c0000006c000,
                0x0c06c0600006c000,
                0x0c06c0600c06c060,
                0x7006c01c1c06c070,
                0x7006c01c7006c01c,
                0x7006c01cffc6c7ff,
                0x7006c01c7006c01c,
                0x0c06c0601c06c070,
                0x0c06c0600c06c060,
                0x0006c0000006c000,
                0x0006c0000006c000,
                0x0006c0000006c000,
                0x0006c0000006c000,
            ],
            luma_mask: [
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
            ],
            active_bits: 221,
            aspect_ratio: 1.2400,
            hotspot_norm: (0.4839, 0.4800),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::ZoomOut,
        label: "win-chromium-zoom-out",
        fingerprint: CursorFingerprint {
            exact_hash: 0x9ed4516f1b18f3cf,
            silhouette: [
                0x0000ff000000ff00,
                0x000ffff0000ffff0,
                0x003ffffc003ffffc,
                0x003ffffc003ffffc,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x003ffffc003ffffc,
                0x003ffffc003ffffc,
                0x00fffff000fffff0,
                0x03f0ff0003f0ff00,
                0x0fc000000fc00000,
                0x3f0000003f000000,
                0xfc000000fc000000,
                0x3000000030000000,
            ],
            luma_mask: [
                0x0000ff000000ff00,
                0x000f00f0000f00f0,
                0x0030000c0030000c,
                0x0030000c0030000c,
                0x00c0000300c00003,
                0x00c3ffc300c3ffc3,
                0x00c3ffc300c3ffc3,
                0x00c0000300c00003,
                0x0030000c0030000c,
                0x0030000c0030000c,
                0x00ff00f000ff00f0,
                0x03f0ff0003f0ff00,
                0x0fc000000fc00000,
                0x3f0000003f000000,
                0xfc000000fc000000,
                0x3000000030000000,
            ],
            active_bits: 508,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.3750, 0.3750),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::ZoomIn,
        label: "win-chromium-zoom-in",
        fingerprint: CursorFingerprint {
            exact_hash: 0x5a1b28d7c045f31f,
            silhouette: [
                0x0000ff000000ff00,
                0x000ffff0000ffff0,
                0x003ffffc003ffffc,
                0x003ffffc003ffffc,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x00ffffff00ffffff,
                0x003ffffc003ffffc,
                0x003ffffc003ffffc,
                0x00fffff000fffff0,
                0x03f0ff0003f0ff00,
                0x0fc000000fc00000,
                0x3f0000003f000000,
                0xfc000000fc000000,
                0x3000000030000000,
            ],
            luma_mask: [
                0x0000ff000000ff00,
                0x000f00f0000f00f0,
                0x0030000c0030000c,
                0x00303c0c00303c0c,
                0x00c03c0300c03c03,
                0x00c3ffc300c3ffc3,
                0x00c3ffc300c3ffc3,
                0x00c03c0300c03c03,
                0x00303c0c00303c0c,
                0x0030000c0030000c,
                0x00ff00f000ff00f0,
                0x03f0ff0003f0ff00,
                0x0fc000000fc00000,
                0x3f0000003f000000,
                0xfc000000fc000000,
                0x3000000030000000,
            ],
            active_bits: 508,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.3750, 0.3750),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::Cell,
        label: "win-chromium-cell",
        fingerprint: CursorFingerprint {
            exact_hash: 0xaa0290d318ebb05f,
            silhouette: [
                0x003ffe00003ffe00,
                0x00fffe0000fffe00,
                0x00fffe0000fffe00,
                0x00fffe0000fffe00,
                0x7fffffff00fffe00,
                0xffffffff7fffffff,
                0xffffffffffffffff,
                0xffffffffffffffff,
                0xffffffffffffffff,
                0xffffffffffffffff,
                0xffffffffffffffff,
                0xfffffffcfffffffc,
                0x00fffe0000fffe00,
                0x00fffe0000fffe00,
                0x00fffe0000fffe00,
                0x00fff80000fffe00,
            ],
            luma_mask: [
                0x003ffe00003ffe00,
                0x00f8060000f80600,
                0x00f8060000f80600,
                0x00f8060000f80600,
                0x7ff807ff00f80600,
                0xf00000037ff807ff,
                0xf0000003f0000003,
                0xf0000003f0000003,
                0xf0000003f0000003,
                0xfff807fff0000003,
                0xfff807fffff807ff,
                0xfff807fcfff807fc,
                0x00f8060000f80600,
                0x00f8060000f80600,
                0x00fffe0000fffe00,
                0x00fff80000fffe00,
            ],
            active_bits: 723,
            aspect_ratio: 1.0000,
            hotspot_norm: (0.5000, 0.5000),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::VerticalText,
        label: "win-chromium-vertical-text",
        fingerprint: CursorFingerprint {
            exact_hash: 0xeefbb8c14d46bf42,
            silhouette: [
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0x3ffffffcc0000003,
                0x3ffffffc3ffffffc,
                0x3ffffffc3ffffffc,
                0x3ffffffc3ffffffc,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
                0xc0000003c0000003,
            ],
            luma_mask: [
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
            ],
            active_bits: 296,
            aspect_ratio: 2.7000,
            hotspot_norm: (0.5185, 0.5000),
        },
    },
    BuiltinFingerprintDef {
        kind: CursorKind::RowResize,
        label: "win-chromium-row-resize",
        fingerprint: CursorFingerprint {
            exact_hash: 0xfcd7c6190bc9121c,
            silhouette: [
                0x0001000000010000,
                0x000fe000000fe000,
                0x00f11e00001ff000,
                0x0001000000f11e00,
                0x0001000000010000,
                0x0000000000010000,
                0x0000000000000000,
                0xffffffffffffffff,
                0xffffffff00000000,
                0x00000000ffffffff,
                0x0000000000000000,
                0x0001000000010000,
                0x0001000000010000,
                0x00f11e0000f11e00,
                0x000fe000001ff000,
                0x00010000000fe000,
            ],
            luma_mask: [
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
                0x0000000000000000,
            ],
            active_bits: 221,
            aspect_ratio: 0.8065,
            hotspot_norm: (0.5600, 0.4839),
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
