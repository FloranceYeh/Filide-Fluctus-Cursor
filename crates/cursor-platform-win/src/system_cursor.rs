use cursor_core::CursorKind;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::PlatformError;

/// Standard Windows registry cursor value names persisted in `CursorSchemeBackup`.
pub const REGISTRY_CURSOR_NAMES: &[&str] = &[
    "Arrow",
    "Help",
    "AppStarting",
    "Wait",
    "Crosshair",
    "IBeam",
    "NWPen",
    "No",
    "SizeNS",
    "SizeWE",
    "SizeNWSE",
    "SizeNESW",
    "SizeAll",
    "UpArrow",
    "Hand",
    "Pin",
    "Person",
];

/// Persisted snapshot of the user's original Windows cursor scheme for crash recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CursorSchemeBackup {
    pub session_id: String,
    pub saved_at_unix: u64,
    pub registry_entries: Vec<(String, Option<String>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub registry_types: Vec<(String, u32)>,
}

impl CursorSchemeBackup {
    pub fn capture_current(session_id: String) -> Result<Self, PlatformError> {
        let saved_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        #[cfg(windows)]
        let (registry_entries, registry_types) = capture_registry_cursors()?;
        #[cfg(not(windows))]
        let (registry_entries, registry_types) = (Vec::new(), Vec::new());

        Ok(Self {
            session_id,
            saved_at_unix,
            registry_entries,
            registry_types,
        })
    }

    pub fn write_to(&self, path: impl AsRef<Path>) -> Result<(), PlatformError> {
        let p = path.as_ref();
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(p, json)?;
        Ok(())
    }

    pub fn read_from(path: impl AsRef<Path>) -> Result<Self, PlatformError> {
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Restores saved registry entries (if any) and asks Windows to reload system cursors.
    pub fn apply_restore(&self) -> Result<(), PlatformError> {
        #[cfg(windows)]
        {
            restore_registry_cursors(&self.registry_entries, &self.registry_types)?;
            reload_system_cursors()?;
            Ok(())
        }
        #[cfg(not(windows))]
        {
            Ok(())
        }
    }
}

/// Convenience helper used by `cursor-guard` to restore and clean up a backup file.
pub fn restore_from_backup_file(
    path: impl AsRef<Path>,
    expected_session: Option<&str>,
) -> Result<bool, PlatformError> {
    let p = path.as_ref();
    if !p.exists() {
        return Ok(false);
    }
    let backup = CursorSchemeBackup::read_from(p)?;
    if let Some(expected) = expected_session {
        if backup.session_id != expected {
            tracing::warn!(
                expected,
                actual = %backup.session_id,
                "skipping restore because backup belongs to a different session"
            );
            return Ok(false);
        }
    }
    backup.apply_restore()?;
    let _ = fs::remove_file(p);
    Ok(true)
}

/// RAII handle that restores original OS cursors on normal drop.
#[derive(Debug)]
pub struct SystemCursorLease {
    backup_path: PathBuf,
    session_id: String,
    active: bool,
    blank: bool,
}

impl SystemCursorLease {
    pub fn new(backup_path: PathBuf, session_id: String) -> Self {
        Self {
            backup_path,
            session_id,
            active: false,
            blank: false,
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.active
    }

    pub fn is_blank(&self) -> bool {
        self.blank
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn backup_path(&self) -> &Path {
        &self.backup_path
    }

    /// Saves the current cursor scheme backup to disk (if not already active), then replaces
    /// standard system cursors with transparent 1bpp cursors matching OS cursor metrics.
    pub fn hide_native(&mut self) -> Result<(), PlatformError> {
        // Returning from OS-hidden mode must not reinstall the transparent scheme.
        if self.blank {
            return Ok(());
        }
        if !self.active {
            let backup = CursorSchemeBackup::capture_current(self.session_id.clone())?;
            backup.write_to(&self.backup_path)?;
            self.active = true;
        }

        #[cfg(windows)]
        replace_standard_cursors_with_blank()?;
        self.blank = true;

        Ok(())
    }

    /// Re-applies blank system cursors across all standard slots without overwriting
    /// the pre-session cursor scheme backup on disk.
    pub fn rehide_native(&mut self) -> Result<(), PlatformError> {
        self.blank = false;
        self.hide_native()
    }

    /// Saves the current cursor scheme backup (if not already active) and replaces matching
    /// standard Windows cursors with in-memory rendered RGBA `HCURSOR`s.
    pub fn apply_static_cursors(
        &mut self,
        cursors: &[StaticCursorImage],
    ) -> Result<(), PlatformError> {
        if !self.active {
            let backup = CursorSchemeBackup::capture_current(self.session_id.clone())?;
            backup.write_to(&self.backup_path)?;
            self.active = true;
        }

        #[cfg(windows)]
        replace_standard_cursors_with_rgba(cursors)?;

        #[cfg(not(windows))]
        let _ = cursors;
        self.blank = false;

        Ok(())
    }

    /// Restores the original Windows cursor scheme from backup and removes the backup file.
    pub fn restore(&mut self) -> Result<(), PlatformError> {
        if !self.active {
            return Ok(());
        }
        tracing::info!(backup = %self.backup_path.display(), "restoring system cursor scheme");
        let restored = restore_from_backup_file(&self.backup_path, Some(&self.session_id))?;
        if !restored {
            return Err(PlatformError::Win32(
                "cursor backup was missing or belonged to another session".to_owned(),
            ));
        }
        self.blank = false;
        self.active = false;
        Ok(())
    }
}

impl Drop for SystemCursorLease {
    fn drop(&mut self) {
        if let Err(err) = self.restore() {
            tracing::error!(?err, "failed to restore system cursor scheme on drop");
        }
    }
}

/// Returns the WORD-aligned scanline byte stride for a 1bpp cursor plane of `width` pixels.
#[cfg(any(windows, test))]
pub(crate) fn blank_cursor_row_bytes(width: usize) -> usize {
    width.div_ceil(16) * 2
}

#[cfg(windows)]
fn blank_cursor_dimensions() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXCURSOR, SM_CYCURSOR};

    // SAFETY: `GetSystemMetrics` reads integer metrics without taking pointers.
    let raw_w = unsafe { GetSystemMetrics(SM_CXCURSOR) };
    let raw_h = unsafe { GetSystemMetrics(SM_CYCURSOR) };
    let width = if raw_w > 0 { raw_w } else { 32 }.clamp(16, 256);
    let height = if raw_h > 0 { raw_h } else { 32 }.clamp(16, 256);
    (width, height)
}

#[cfg(windows)]
fn create_blank_cursor(
    width: i32,
    height: i32,
) -> Result<windows::Win32::UI::WindowsAndMessaging::HCURSOR, PlatformError> {
    use windows::Win32::UI::WindowsAndMessaging::CreateCursor;

    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let byte_len = blank_cursor_row_bytes(w)
        .checked_mul(h)
        .ok_or_else(|| PlatformError::Win32("blank cursor dimensions overflow".to_owned()))?;
    // 1bpp monochrome masks: AND = all 1s, XOR = all 0s => fully transparent cursor.
    let and_mask = vec![0xFFu8; byte_len];
    let xor_mask = vec![0x00u8; byte_len];

    // SAFETY: Both masks hold `byte_len` bytes matching the WORD-aligned 1bpp plane size.
    unsafe {
        CreateCursor(
            None,
            0,
            0,
            width,
            height,
            and_mask.as_ptr().cast(),
            xor_mask.as_ptr().cast(),
        )
    }
    .map_err(|err| PlatformError::Win32(format!("CreateCursor({width}x{height}) failed: {err}")))
}

#[cfg(windows)]
fn replace_standard_cursors_with_blank() -> Result<(), PlatformError> {
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyCursor, SetSystemCursor, SYSTEM_CURSOR_ID,
    };

    let (width, height) = blank_cursor_dimensions();
    let total = crate::cursor_mappings::STANDARD_CURSOR_SLOTS.len();
    let mut replaced = 0usize;
    let mut last_err = String::new();

    for slot in crate::cursor_mappings::STANDARD_CURSOR_SLOTS {
        let cursor_id = slot.ocr_id;
        let cursor = match create_blank_cursor(width, height) {
            Ok(c) => c,
            Err(err) => {
                last_err = format!("{err} (slot {} / {cursor_id})", slot.registry_name);
                tracing::warn!(
                    ocr_id = cursor_id,
                    slot = slot.registry_name,
                    width,
                    height,
                    %err,
                    "failed to create blank cursor for slot"
                );
                continue;
            }
        };

        // SAFETY: `SetSystemCursor` takes ownership of `cursor` on success.
        if let Err(err) = unsafe { SetSystemCursor(cursor, SYSTEM_CURSOR_ID(cursor_id)) } {
            // SAFETY: Only destroy if `SetSystemCursor` did not take ownership.
            let _ = unsafe { DestroyCursor(cursor) };
            last_err = format!(
                "SetSystemCursor({} / {cursor_id}) failed: {err}",
                slot.registry_name
            );
            tracing::warn!(
                ocr_id = cursor_id,
                slot = slot.registry_name,
                width,
                height,
                ?err,
                "failed to replace system cursor with blank"
            );
        } else {
            replaced += 1;
        }
    }

    if replaced == 0 {
        return Err(PlatformError::Win32(if last_err.is_empty() {
            "no system cursors could be replaced".to_owned()
        } else {
            last_err
        }));
    }
    if replaced < total {
        tracing::warn!(
            replaced,
            total,
            width,
            height,
            "only partially replaced system cursors with blank"
        );
    } else {
        tracing::info!(
            replaced,
            total,
            width,
            height,
            "replaced system cursors with blank"
        );
    }
    Ok(())
}

/// Inspects a live Win32 `HCURSOR` handle to determine whether it is completely transparent.
///
/// Returns `Some(true)` if every pixel is transparent (no visible color/alpha pixel, no opaque
/// AND=0 bit, and no inverted XOR=1 bit), `Some(false)` if any visible or inverted pixel is
/// present, and `None` when the handle is null or cannot be inspected.
#[cfg(windows)]
pub fn is_hcursor_blank(raw: isize) -> Option<bool> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HCURSOR, ICONINFO};

    if raw == 0 {
        return None;
    }

    let mut info = ICONINFO::default();
    // SAFETY: Querying icon/cursor bitmaps from a raw live HCURSOR handle.
    if unsafe { GetIconInfo(HCURSOR(raw as *mut c_void), &mut info) }.is_err() {
        return None;
    }

    let query_bitmap = |bmp: HBITMAP| -> Option<(usize, usize)> {
        let mut bm = BITMAP::default();
        // SAFETY: Querying dimensions of a bitmap returned by `GetIconInfo`.
        if unsafe {
            GetObjectW(
                bmp,
                size_of::<BITMAP>() as i32,
                Some((&mut bm as *mut BITMAP).cast::<c_void>()),
            )
        } == 0
        {
            return None;
        }
        Some((bm.bmWidth.max(0) as usize, bm.bmHeight.max(0) as usize))
    };

    let read_bitmap_bgra =
        |hdc: HDC, bmp: HBITMAP, width: usize, height: usize| -> Option<Vec<u8>> {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let len = width.checked_mul(height)?.checked_mul(4)?;
            let mut buf = vec![0u8; len];
            // SAFETY: `buf` is allocated for `width * height` 32bpp top-down BGRA pixels.
            let rows = unsafe {
                GetDIBits(
                    hdc,
                    bmp,
                    0,
                    height as u32,
                    Some(buf.as_mut_ptr().cast()),
                    &mut bmi,
                    DIB_RGB_COLORS,
                )
            };
            (rows != 0).then_some(buf)
        };

    let result = (|| {
        // SAFETY: Temporary memory DC used only for `GetDIBits`.
        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return None;
        }

        let blank = (|| {
            if !info.hbmColor.is_invalid() {
                let (w, h) = query_bitmap(info.hbmColor)?;
                if w == 0 || h == 0 || w > 512 || h > 512 {
                    return None;
                }
                let color = read_bitmap_bgra(hdc, info.hbmColor, w, h)?;
                if color
                    .chunks_exact(4)
                    .any(|px| px[3] != 0 || (px[0] | px[1] | px[2]) != 0)
                {
                    return Some(false);
                }
                if !info.hbmMask.is_invalid() {
                    let (mask_w, mask_full_h) = query_bitmap(info.hbmMask)?;
                    if mask_w != w || mask_full_h < h || mask_full_h > 1024 {
                        return None;
                    }
                    let mask = read_bitmap_bgra(hdc, info.hbmMask, w, mask_full_h)?;
                    if mask[..w * h * 4].chunks_exact(4).any(|px| px[0] < 128) {
                        return Some(false);
                    }
                    if mask_full_h >= h * 2
                        && mask[w * h * 4..w * h * 2 * 4]
                            .chunks_exact(4)
                            .any(|px| px[0] >= 128)
                    {
                        return Some(false);
                    }
                }
                Some(true)
            } else {
                if info.hbmMask.is_invalid() {
                    return None;
                }
                let (w, mask_full_h) = query_bitmap(info.hbmMask)?;
                let h = mask_full_h / 2;
                if w == 0
                    || h == 0
                    || w > 512
                    || h > 512
                    || mask_full_h < h * 2
                    || mask_full_h > 1024
                {
                    return None;
                }
                let mask = read_bitmap_bgra(hdc, info.hbmMask, w, mask_full_h)?;
                let plane_bytes = w * h * 4;
                let has_visible_and = mask[..plane_bytes].chunks_exact(4).any(|px| px[0] < 128);
                let has_inverted_xor = mask[plane_bytes..plane_bytes * 2]
                    .chunks_exact(4)
                    .any(|px| px[0] >= 128);
                Some(!(has_visible_and || has_inverted_xor))
            }
        })();

        // SAFETY: Releases the temporary memory DC created above.
        unsafe {
            let _ = DeleteDC(hdc);
        }
        blank
    })();

    // SAFETY: `GetIconInfo` returns bitmap copies that the caller must delete.
    unsafe {
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }
    }

    result
}

#[cfg(not(windows))]
pub fn is_hcursor_blank(_raw: isize) -> Option<bool> {
    None
}

#[cfg(windows)]
fn reload_system_cursors() -> Result<(), PlatformError> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    // SAFETY: `SPI_SETCURSORS` requires `uiParam = 0` and `pvParam = None`.
    unsafe {
        SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_err(|err| {
        PlatformError::Win32(format!(
            "SystemParametersInfoW(SPI_SETCURSORS) failed: {err}"
        ))
    })
}

#[cfg(windows)]
#[allow(clippy::type_complexity)]
fn capture_registry_cursors(
) -> Result<(Vec<(String, Option<String>)>, Vec<(String, u32)>), PlatformError> {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let mut hkey = HKEY::default();
    // SAFETY: Opening HKCU\Control Panel\Cursors with read-only access.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Cursors"),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status.is_err() {
        if status == ERROR_FILE_NOT_FOUND {
            return Ok((Vec::new(), Vec::new()));
        }
        return Err(PlatformError::Win32(format!(
            "RegOpenKeyExW(Control Panel\\Cursors) failed: {status:?}"
        )));
    }

    let total_names = crate::cursor_mappings::STANDARD_CURSOR_SLOTS.len()
        + crate::cursor_mappings::REGISTRY_ONLY_CURSOR_NAMES.len();
    let mut entries = Vec::with_capacity(total_names);
    let mut types = Vec::with_capacity(total_names);
    for name in crate::cursor_mappings::STANDARD_CURSOR_SLOTS
        .iter()
        .map(|s| s.registry_name)
        .chain(
            crate::cursor_mappings::REGISTRY_ONLY_CURSOR_NAMES
                .iter()
                .copied(),
        )
    {
        match read_reg_string(hkey, name) {
            Ok(Some((value, reg_type))) => {
                entries.push((name.to_owned(), Some(value)));
                types.push((name.to_owned(), reg_type));
            }
            Ok(None) => {
                entries.push((name.to_owned(), None));
            }
            Err(err) => {
                // SAFETY: The opened cursor registry key is closed before propagating the error.
                let _ = unsafe { RegCloseKey(hkey) };
                return Err(err);
            }
        }
    }

    // SAFETY: `hkey` was successfully opened by `RegOpenKeyExW`.
    let _ = unsafe { RegCloseKey(hkey) };
    Ok((entries, types))
}

#[cfg(windows)]
fn read_reg_string(
    hkey: windows::Win32::System::Registry::HKEY,
    name: &str,
) -> Result<Option<(String, u32)>, PlatformError> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{RegQueryValueExW, REG_VALUE_TYPE};

    let value_name = HSTRING::from(name);
    let mut reg_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;

    // SAFETY: First call queries the required buffer size.
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            &value_name,
            None,
            Some(&mut reg_type),
            None,
            Some(&mut byte_len),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegQueryValueExW({name}) size query failed: {status:?}"
        )));
    }
    if byte_len == 0 {
        return Ok(Some((String::new(), reg_type.0)));
    }

    let mut buf = vec![0u8; byte_len as usize];
    // SAFETY: `buf` is allocated to exactly `byte_len` bytes.
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            &value_name,
            None,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegQueryValueExW({name}) read failed: {status:?}"
        )));
    }

    let valid_len = (byte_len as usize).min(buf.len());
    let u16_slice: Vec<u16> = buf[..valid_len]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    Ok(Some((String::from_utf16_lossy(&u16_slice), reg_type.0)))
}

#[cfg(windows)]
fn restore_registry_cursors(
    entries: &[(String, Option<String>)],
    types: &[(String, u32)],
) -> Result<(), PlatformError> {
    use windows::core::{w, HSTRING};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_EXPAND_SZ, REG_VALUE_TYPE,
    };

    if entries.is_empty() {
        return Ok(());
    }

    let mut hkey = HKEY::default();
    // SAFETY: Opening HKCU\Control Panel\Cursors to restore backed-up values.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Cursors"),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status.is_err() {
        return Err(PlatformError::Win32(format!(
            "RegOpenKeyExW(KEY_SET_VALUE) failed: {status:?}"
        )));
    }

    for (name, val) in entries {
        let value_name = HSTRING::from(name.as_str());
        match val {
            Some(s) => {
                let mut wide: Vec<u16> = s.encode_utf16().collect();
                wide.push(0);
                let byte_slice: &[u8] =
                    // SAFETY: Reinterpreting initialized `u16` slice as bytes with matching length.
                    unsafe { std::slice::from_raw_parts(wide.as_ptr().cast(), wide.len() * 2) };
                let reg_type = types
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, t)| REG_VALUE_TYPE(*t))
                    .unwrap_or(REG_EXPAND_SZ);
                // SAFETY: `hkey` is open with KEY_SET_VALUE and `byte_slice` is null-terminated UTF-16.
                let _ = unsafe { RegSetValueExW(hkey, &value_name, 0, reg_type, Some(byte_slice)) };
            }
            None => {
                // SAFETY: Removing value only if it did not exist in the original backup.
                let _ = unsafe { RegDeleteValueW(hkey, &value_name) };
            }
        }
    }

    // SAFETY: `hkey` was opened by `RegOpenKeyExW`.
    let _ = unsafe { RegCloseKey(hkey) };
    Ok(())
}

/// Returns Windows's configured base cursor size (`HKCU\Control Panel\Cursors\CursorBaseSize`),
/// defaulting to `32` if unset, unreadable, or running on a non-Windows platform.
pub fn system_cursor_base_size() -> u32 {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
            REG_DWORD, REG_VALUE_TYPE,
        };

        let mut hkey = HKEY::default();
        // SAFETY: Opening HKCU\Control Panel\Cursors with read-only access.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Control Panel\\Cursors"),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if status.is_err() {
            return 32;
        }

        let mut value: u32 = 32;
        let mut byte_len = std::mem::size_of::<u32>() as u32;
        let mut reg_type = REG_VALUE_TYPE::default();
        // SAFETY: `value` is a writable 4-byte buffer matching `byte_len`.
        let query = unsafe {
            RegQueryValueExW(
                hkey,
                w!("CursorBaseSize"),
                None,
                Some(&mut reg_type),
                Some((&mut value as *mut u32).cast::<u8>()),
                Some(&mut byte_len),
            )
        };
        // SAFETY: `hkey` was successfully opened by `RegOpenKeyExW`.
        let _ = unsafe { RegCloseKey(hkey) };

        if query.is_ok() && reg_type == REG_DWORD && byte_len == 4 {
            value.clamp(32, 256)
        } else {
            32
        }
    }
    #[cfg(not(windows))]
    {
        32
    }
}

const MIN_STATIC_CURSOR_SIZE: u32 = 32;
const MAX_STATIC_CURSOR_SIZE: u32 = 256;

/// Rendered RGBA static cursor image used to synchronize Windows fallback cursors in memory.
#[derive(Debug, Clone)]
pub struct StaticCursorImage {
    pub kind: CursorKind,
    pub width: u32,
    pub height: u32,
    pub hotspot_x: u32,
    pub hotspot_y: u32,
    pub rgba: Vec<u8>,
}

impl StaticCursorImage {
    /// Crops a rendered RGBA frame around its non-transparent pixels and hotspot so
    /// off-center hotspots (such as top-left pointer packs) are never clipped by a
    /// fixed center-anchored canvas, while preserving exact pixel-relative hotspot alignment.
    pub fn from_rendered_frame(
        kind: CursorKind,
        src_w: u32,
        src_h: u32,
        src_rgba: &[u8],
        src_hotspot_x: u32,
        src_hotspot_y: u32,
    ) -> Self {
        let empty = || Self {
            kind,
            width: MIN_STATIC_CURSOR_SIZE,
            height: MIN_STATIC_CURSOR_SIZE,
            hotspot_x: MIN_STATIC_CURSOR_SIZE / 2,
            hotspot_y: MIN_STATIC_CURSOR_SIZE / 2,
            rgba: vec![
                0u8;
                (MIN_STATIC_CURSOR_SIZE as usize) * (MIN_STATIC_CURSOR_SIZE as usize) * 4
            ],
        };

        let Some(expected_len) = (src_w as usize)
            .checked_mul(src_h as usize)
            .and_then(|pixels| pixels.checked_mul(4))
        else {
            return empty();
        };
        if src_w == 0 || src_h == 0 || src_rgba.len() < expected_len {
            return empty();
        }

        let hx = src_hotspot_x.min(src_w - 1);
        let hy = src_hotspot_y.min(src_h - 1);

        let mut min_x = src_w;
        let mut min_y = src_h;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut found = false;

        let stride = (src_w as usize) * 4;
        for y in 0..src_h {
            let row = &src_rgba[(y as usize) * stride..(y as usize + 1) * stride];
            for x in 0..src_w {
                if row[(x as usize) * 4 + 3] > 0 {
                    if x < min_x {
                        min_x = x;
                    }
                    if x > max_x {
                        max_x = x;
                    }
                    if y < min_y {
                        min_y = y;
                    }
                    if y > max_y {
                        max_y = y;
                    }
                    found = true;
                }
            }
        }

        if !found {
            return empty();
        }

        // Keep the hotspot inside the cropped image even when the visible ink is offset from it.
        min_x = min_x.min(hx).saturating_sub(1);
        min_y = min_y.min(hy).saturating_sub(1);
        max_x = max_x.max(hx).saturating_add(1).min(src_w - 1);
        max_y = max_y.max(hy).saturating_add(1).min(src_h - 1);

        let content_w = max_x - min_x + 1;
        let content_h = max_y - min_y + 1;
        let max_dim = content_w.max(content_h);

        if max_dim <= MAX_STATIC_CURSOR_SIZE {
            let side = max_dim.max(MIN_STATIC_CURSOR_SIZE);
            let pad_x = (side - content_w) / 2;
            let pad_y = (side - content_h) / 2;
            let dst_stride = (side as usize) * 4;
            let copy_bytes = (content_w as usize) * 4;
            let mut rgba = vec![0u8; dst_stride * (side as usize)];

            for row_idx in 0..content_h {
                let src_off = ((min_y + row_idx) as usize) * stride + (min_x as usize) * 4;
                let dst_off = ((pad_y + row_idx) as usize) * dst_stride + (pad_x as usize) * 4;
                rgba[dst_off..dst_off + copy_bytes]
                    .copy_from_slice(&src_rgba[src_off..src_off + copy_bytes]);
            }

            Self {
                kind,
                width: side,
                height: side,
                hotspot_x: pad_x + (hx - min_x),
                hotspot_y: pad_y + (hy - min_y),
                rgba,
            }
        } else {
            let side = MAX_STATIC_CURSOR_SIZE;
            let scale = side as f32 / max_dim as f32;
            let dst_w = ((content_w as f32) * scale).round().clamp(1.0, side as f32) as u32;
            let dst_h = ((content_h as f32) * scale).round().clamp(1.0, side as f32) as u32;
            let pad_x = (side - dst_w) / 2;
            let pad_y = (side - dst_h) / 2;
            let dst_stride = (side as usize) * 4;
            let mut rgba = vec![0u8; dst_stride * (side as usize)];

            let sample_px = |sx: u32, sy: u32| -> [f32; 4] {
                let off = (sy as usize) * stride + (sx as usize) * 4;
                [
                    src_rgba[off] as f32,
                    src_rgba[off + 1] as f32,
                    src_rgba[off + 2] as f32,
                    src_rgba[off + 3] as f32,
                ]
            };

            for dy in 0..dst_h {
                let fy = ((dy as f32 + 0.5) / scale - 0.5).clamp(0.0, (content_h - 1) as f32);
                let y0 = fy.floor() as u32;
                let y1 = (y0 + 1).min(content_h - 1);
                let wy = fy - y0 as f32;
                for dx in 0..dst_w {
                    let fx = ((dx as f32 + 0.5) / scale - 0.5).clamp(0.0, (content_w - 1) as f32);
                    let x0 = fx.floor() as u32;
                    let x1 = (x0 + 1).min(content_w - 1);
                    let wx = fx - x0 as f32;

                    let p00 = sample_px(min_x + x0, min_y + y0);
                    let p10 = sample_px(min_x + x1, min_y + y0);
                    let p01 = sample_px(min_x + x0, min_y + y1);
                    let p11 = sample_px(min_x + x1, min_y + y1);

                    let dst_off =
                        ((pad_y + dy) as usize) * dst_stride + ((pad_x + dx) as usize) * 4;
                    for c in 0..4 {
                        let top = p00[c] + (p10[c] - p00[c]) * wx;
                        let bot = p01[c] + (p11[c] - p01[c]) * wx;
                        let val = top + (bot - top) * wy;
                        rgba[dst_off + c] = val.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }

            let hotspot_x = (pad_x as f32 + ((hx - min_x) as f32) * scale)
                .round()
                .clamp(0.0, (side - 1) as f32) as u32;
            let hotspot_y = (pad_y as f32 + ((hy - min_y) as f32) * scale)
                .round()
                .clamp(0.0, (side - 1) as f32) as u32;

            Self {
                kind,
                width: side,
                height: side,
                hotspot_x,
                hotspot_y,
                rgba,
            }
        }
    }
}

#[cfg(windows)]
fn cursor_kind_to_ocr_id(kind: CursorKind) -> Option<u32> {
    crate::cursor_mappings::ocr_id_for_kind(kind)
}

#[cfg(windows)]
fn replace_standard_cursors_with_rgba(cursors: &[StaticCursorImage]) -> Result<(), PlatformError> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyCursor, SetSystemCursor, HCURSOR, ICONINFO, SYSTEM_CURSOR_ID,
    };

    let mut replaced = 0usize;
    let mut last_err = String::new();

    for img in cursors {
        let Some(cursor_id) = cursor_kind_to_ocr_id(img.kind) else {
            continue;
        };
        let expected = (img.width as usize) * (img.height as usize) * 4;
        if img.width == 0 || img.height == 0 || img.rgba.len() < expected {
            continue;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: img.width as i32,
                biHeight: -(img.height as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: Creating a temporary 32bpp top-down DIB section for `CreateIconIndirect`.
        let color_bmp: HBITMAP =
            match unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) } {
                Ok(bmp) => bmp,
                Err(err) => {
                    last_err = format!("CreateDIBSection({cursor_id}) failed: {err}");
                    tracing::warn!("{last_err}");
                    continue;
                }
            };

        if !bits.is_null() {
            // SAFETY: `bits` points to `expected` writable bytes allocated by `CreateDIBSection`.
            let dst = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), expected) };
            for (d, s) in dst
                .chunks_exact_mut(4)
                .zip(img.rgba[..expected].chunks_exact(4))
            {
                d[0] = s[2]; // B
                d[1] = s[1]; // G
                d[2] = s[0]; // R
                d[3] = s[3]; // A
            }
        }

        // SAFETY: Empty monochrome mask bitmap; alpha comes from `color_bmp`.
        let mask_bmp = unsafe { CreateBitmap(img.width as i32, img.height as i32, 1, 1, None) };
        let icon_info = ICONINFO {
            fIcon: BOOL(0),
            xHotspot: img.hotspot_x,
            yHotspot: img.hotspot_y,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };

        // SAFETY: Both bitmaps are valid and cleaned up immediately after creating the cursor.
        let hicon = unsafe { CreateIconIndirect(&icon_info) };
        unsafe {
            let _ = DeleteObject(color_bmp);
            let _ = DeleteObject(mask_bmp);
        }

        let hicon = match hicon {
            Ok(h) => h,
            Err(err) => {
                last_err = format!("CreateIconIndirect({cursor_id}) failed: {err}");
                tracing::warn!("{last_err}");
                continue;
            }
        };

        let cursor = HCURSOR(hicon.0);
        // SAFETY: `SetSystemCursor` takes ownership of `cursor` on success.
        if let Err(err) = unsafe { SetSystemCursor(cursor, SYSTEM_CURSOR_ID(cursor_id)) } {
            let _ = unsafe { DestroyCursor(cursor) };
            last_err = format!("SetSystemCursor({cursor_id}) failed: {err}");
            tracing::warn!("{last_err}");
        } else {
            replaced += 1;
        }
    }

    if replaced == 0 {
        return Err(PlatformError::Win32(if last_err.is_empty() {
            "no static cursors could be replaced".to_owned()
        } else {
            last_err
        }));
    }
    tracing::info!(
        replaced,
        total = cursors.len(),
        "synced static fallback system cursors"
    );
    Ok(())
}

/// Hides all OS cursors (including app-created custom `HCURSOR` handles such as
/// Chrome/Edge `grab`, `copy`, `alias`, `cell`, and `zoom-in`) via the official
/// `magnification.dll` `MagShowSystemCursor` API without DLL injection.
///
/// Lazy-loads `magnification.dll` on the first hide request and always restores
/// cursor visibility on drop.
#[derive(Debug, Default)]
pub struct SystemCursorHider {
    hidden: bool,
    #[cfg(windows)]
    mag: Option<MagnificationApi>,
    #[cfg(windows)]
    load_failed: bool,
}

impl SystemCursorHider {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Updates cursor visibility. No-op when `hide` matches the current state.
    pub fn set_hidden(&mut self, hide: bool) {
        if hide == self.hidden {
            return;
        }
        #[cfg(windows)]
        {
            if hide {
                if self.mag.is_none() && !self.load_failed {
                    match MagnificationApi::load() {
                        Some(api) => self.mag = Some(api),
                        None => {
                            self.load_failed = true;
                            tracing::warn!("magnification.dll unavailable; extended native cursors will remain visible");
                            return;
                        }
                    }
                }
                if let Some(api) = &self.mag {
                    if api.show_system_cursor(false) {
                        self.hidden = true;
                    }
                }
            } else if let Some(api) = &self.mag {
                if api.show_system_cursor(true) {
                    self.hidden = false;
                }
            }
        }
        #[cfg(not(windows))]
        {
            self.hidden = hide;
        }
    }
}

impl Drop for SystemCursorHider {
    fn drop(&mut self) {
        if self.hidden {
            self.set_hidden(false);
        }
    }
}

#[cfg(windows)]
struct MagnificationApi {
    module: windows::Win32::Foundation::HMODULE,
    uninitialize: unsafe extern "system" fn() -> windows::Win32::Foundation::BOOL,
    show_cursor: unsafe extern "system" fn(
        windows::Win32::Foundation::BOOL,
    ) -> windows::Win32::Foundation::BOOL,
}

#[cfg(windows)]
impl std::fmt::Debug for MagnificationApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MagnificationApi")
            .field("module", &self.module)
            .finish()
    }
}

#[cfg(windows)]
impl MagnificationApi {
    fn load() -> Option<Self> {
        use std::mem::transmute;
        use windows::core::{s, w};
        use windows::Win32::Foundation::{FreeLibrary, BOOL};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        // SAFETY: Loading the standard Windows system library `magnification.dll`.
        let module = unsafe { LoadLibraryW(w!("magnification.dll")) }.ok()?;
        let init_proc = unsafe { GetProcAddress(module, s!("MagInitialize")) };
        let uninit_proc = unsafe { GetProcAddress(module, s!("MagUninitialize")) };
        let show_proc = unsafe { GetProcAddress(module, s!("MagShowSystemCursor")) };

        let (Some(init_proc), Some(uninit_proc), Some(show_proc)) =
            (init_proc, uninit_proc, show_proc)
        else {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        };

        // SAFETY: Signatures match Microsoft's documented Magnification API exports.
        let initialize: unsafe extern "system" fn() -> BOOL = unsafe { transmute(init_proc) };
        let uninitialize: unsafe extern "system" fn() -> BOOL = unsafe { transmute(uninit_proc) };
        let show_cursor: unsafe extern "system" fn(BOOL) -> BOOL = unsafe { transmute(show_proc) };

        if !unsafe { initialize() }.as_bool() {
            unsafe {
                let _ = FreeLibrary(module);
            }
            return None;
        }

        Some(Self {
            module,
            uninitialize,
            show_cursor,
        })
    }

    fn show_system_cursor(&self, show: bool) -> bool {
        use windows::Win32::Foundation::BOOL;
        // SAFETY: `MagInitialize` succeeded in `load()`.
        unsafe { (self.show_cursor)(BOOL(i32::from(show))) }.as_bool()
    }
}

#[cfg(windows)]
impl Drop for MagnificationApi {
    fn drop(&mut self) {
        use windows::Win32::Foundation::FreeLibrary;
        // SAFETY: Always uninitialize and release `magnification.dll` loaded in `load()`.
        unsafe {
            let _ = (self.uninitialize)();
            let _ = FreeLibrary(self.module);
        }
    }
}

#[cfg(test)]
#[path = "tests/system_cursor.rs"]
mod tests;
