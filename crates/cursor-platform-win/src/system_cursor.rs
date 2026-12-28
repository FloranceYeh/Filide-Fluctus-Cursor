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
    /// standard system cursors with a 1x1-hotspot transparent 32x32 cursor.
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

#[cfg(windows)]
fn replace_standard_cursors_with_blank() -> Result<(), PlatformError> {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateCursor, DestroyCursor, SetSystemCursor, SYSTEM_CURSOR_ID,
    };

    // 32x32 1bpp masks: AND = all 1s, XOR = all 0s => fully transparent cursor.
    let and_mask = [0xFFu8; 128];
    let xor_mask = [0x00u8; 128];
    let mut replaced = 0usize;
    let mut last_err = String::new();

    for slot in crate::cursor_mappings::STANDARD_CURSOR_SLOTS {
        let cursor_id = slot.ocr_id;
        // SAFETY: Both masks are 32x32/8 = 128 bytes and valid for the duration of `CreateCursor`.
        let cursor = match unsafe {
            CreateCursor(
                None,
                0,
                0,
                32,
                32,
                and_mask.as_ptr().cast(),
                xor_mask.as_ptr().cast(),
            )
        } {
            Ok(c) => c,
            Err(err) => {
                last_err = format!("CreateCursor({cursor_id}) failed: {err}");
                tracing::warn!("{last_err}");
                continue;
            }
        };

        // SAFETY: `SetSystemCursor` takes ownership of `cursor` on success.
        if let Err(err) = unsafe { SetSystemCursor(cursor, SYSTEM_CURSOR_ID(cursor_id)) } {
            // SAFETY: Only destroy if `SetSystemCursor` did not take ownership.
            let _ = unsafe { DestroyCursor(cursor) };
            last_err = format!("SetSystemCursor({cursor_id}) failed: {err}");
            tracing::warn!("{last_err}");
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
    tracing::info!(
        replaced,
        total = crate::cursor_mappings::STANDARD_CURSOR_SLOTS.len(),
        "replaced system cursors with blank"
    );
    Ok(())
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
