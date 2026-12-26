use std::collections::HashSet;

use cursor_core::VisibilityContext;

/// Whether this thread belongs to the desktop currently receiving input. UAC,
/// the lock screen and session switches temporarily make our desktop inactive.
/// Query our own desktop so no access to the secure desktop is required.
pub fn is_input_desktop() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{BOOL, HANDLE};
        use windows::Win32::System::StationsAndDesktops::{
            GetThreadDesktop, GetUserObjectInformationW, UOI_IO,
        };
        use windows::Win32::System::Threading::GetCurrentThreadId;

        // SAFETY: The returned desktop is borrowed from this live thread.
        let Ok(desktop) = (unsafe { GetThreadDesktop(GetCurrentThreadId()) }) else {
            return false;
        };
        let mut active = BOOL::default();
        // SAFETY: UOI_IO writes a BOOL into a correctly sized stack buffer.
        unsafe {
            GetUserObjectInformationW(
                HANDLE(desktop.0),
                UOI_IO,
                Some((&mut active as *mut BOOL).cast()),
                std::mem::size_of::<BOOL>() as u32,
                None,
            )
        }.is_ok() && active.as_bool()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Built-in Windows shell, XAML flyout, and IME window classes that yield to the native cursor.
pub const BUILTIN_PROTECTED_SHELL_CLASSES: &[&str] = &[
    "#32768",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "TrayNotifyWnd",
    "NotifyIconOverflowWindow",
    "TaskListThumbnailWnd",
    "TopLevelWindowForOverflowXamlIsland",
    "TopLevelWindowForXamlIsland",
    "Xaml_WindowedPopupClass",
    "PopupHost",
    "ControlCenterWindow",
    "TaskSwitcherWnd",
    "MultitaskingViewFrame",
    "Windows.UI.Core.CoreWindow",
    "Windows.UI.Input.InputSite.WindowClass",
    "Windows.UI.Composition.DesktopWindowContentBridge",
    "Microsoft.UI.Content.PopupWindowSiteBridge",
    "MSCTFIME UI",
    "CandidateWindow",
    "IME",
];

/// Detects Start menu, taskbar, ShellHost quick settings, IME candidate windows,
/// elevated (UIPI) windows, and fullscreen apps so the overlay yields cleanly.
#[derive(Debug)]
pub struct ShellGuard {
    #[cfg(windows)]
    current_integrity_rid: u32,
    extra_classes: HashSet<String>,
    disabled_classes: HashSet<String>,
}

impl Default for ShellGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ShellGuard {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            current_integrity_rid: query_current_process_integrity_rid(),
            extra_classes: HashSet::new(),
            disabled_classes: HashSet::new(),
        }
    }

    /// Replaces user-configured shell class additions and exclusions (trimmed, ignoring empty items).
    pub fn set_class_overrides(&mut self, extra: &[String], disabled: &[String]) {
        self.extra_classes = normalize_class_set(extra);
        self.disabled_classes = normalize_class_set(disabled);
    }

    pub fn is_protected_class(&self, class: &str) -> bool {
        is_protected_shell_class(class, &self.extra_classes, &self.disabled_classes)
    }

    #[cfg(windows)]
    pub fn inspect_under_pointer(&self, animation_enabled: bool) -> VisibilityContext {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid mutable stack value.
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return VisibilityContext {
                animation_enabled,
                ..Default::default()
            };
        }

        self.inspect_at(animation_enabled, pt.x, pt.y, true)
    }

    /// During a *native* move/size operation, input belongs to the moving window, not
    /// to whatever happens to be under the cursor from the preceding compositor frame.
    /// Ordinary capture (painting, text selection, sliders, etc.) must retain normal hit-testing.
    #[cfg(windows)]
    pub fn inspect_at(&self, animation_enabled: bool, x: i32, y: i32, button_down: bool) -> VisibilityContext {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetGUIThreadInfo, WindowFromPoint, GUITHREADINFO, GA_ROOT};
        let pt = POINT { x, y };
        let moving = if button_down {
            let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            // Zero selects the foreground GUI thread; never attach input queues or message a foreign HWND.
            unsafe { GetGUIThreadInfo(0, &mut info) }.ok().and_then(|_| move_size_target(&info))
        } else { None };
        let hwnd = moving.unwrap_or_else(|| unsafe { WindowFromPoint(pt) });
        if hwnd.0.is_null() {
            return VisibilityContext {
                animation_enabled,
                ..Default::default()
            };
        }

        // SAFETY: Resolves the top-level root owner window of `hwnd`.
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };

        let class_name = read_window_class(hwnd);
        let root_class = read_window_class(target);
        let protected_shell =
            self.is_protected_class(&class_name) || self.is_protected_class(&root_class);
        let elevated_window = is_higher_integrity(target, self.current_integrity_rid);
        let fullscreen_app = is_fullscreen_window(target, pt, &root_class);

        VisibilityContext {
            animation_enabled,
            secure_desktop: false,
            protected_shell,
            elevated_window,
            fullscreen_app,
            ..Default::default()
        }
    }

    #[cfg(not(windows))]
    pub fn inspect_at(&self, animation_enabled: bool, _x: i32, _y: i32, _button_down: bool) -> VisibilityContext {
        self.inspect_under_pointer(animation_enabled)
    }

    #[cfg(not(windows))]
    pub fn inspect_under_pointer(&self, animation_enabled: bool) -> VisibilityContext {
        VisibilityContext {
            animation_enabled,
            ..Default::default()
        }
    }
}

#[cfg(windows)]
fn move_size_target(info: &windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::GUI_INMOVESIZE;
    (info.flags.contains(GUI_INMOVESIZE) && !info.hwndMoveSize.is_invalid()).then_some(info.hwndMoveSize)
}

fn normalize_class_set(items: &[String]) -> HashSet<String> {
    items
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn is_protected_shell_class(
    class: &str,
    extra: &HashSet<String>,
    disabled: &HashSet<String>,
) -> bool {
    if disabled.contains(class) {
        return false;
    }
    extra.contains(class) || BUILTIN_PROTECTED_SHELL_CLASSES.contains(&class)
}

#[cfg(windows)]
fn read_window_class(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut buf = [0u16; 128];
    // SAFETY: `buf` is valid and its length is passed to `GetClassNameW`.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

#[cfg(windows)]
fn is_fullscreen_window(
    root: windows::Win32::Foundation::HWND,
    pt: windows::Win32::Foundation::POINT,
    root_class: &str,
) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    if matches!(
        root_class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return false;
    }

    let mut rect = RECT::default();
    // SAFETY: `root` is a valid HWND and `rect` is writable.
    if unsafe { GetWindowRect(root, &mut rect) }.is_err() {
        return false;
    }

    // SAFETY: Retrieves the monitor containing `pt`.
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if monitor.0.is_null() {
        return false;
    }

    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is initialized and `monitor` is valid.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return false;
    }

    let m = info.rcMonitor;
    rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
}

#[cfg(windows)]
fn query_current_process_integrity_rid() -> u32 {
    use windows::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that does not need to be closed.
    let proc_handle = unsafe { GetCurrentProcess() };
    query_process_integrity_rid(proc_handle).unwrap_or(0x2000) // default Medium integrity
}

#[cfg(windows)]
fn is_higher_integrity(hwnd: windows::Win32::Foundation::HWND, self_rid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    let mut pid: u32 = 0;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return false;
    }

    // SAFETY: Requesting minimal query-limited access to read the target token integrity level.
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(handle) => {
            let rid = query_process_integrity_rid(handle);
            // SAFETY: `handle` was opened by `OpenProcess`.
            let _ = unsafe { CloseHandle(handle) };
            rid.map(|r| r > self_rid).unwrap_or(false)
        }
        Err(err) => err.code() == ERROR_ACCESS_DENIED.to_hresult() && self_rid < 0x3000,
    }
}

#[cfg(windows)]
fn query_process_integrity_rid(process: windows::Win32::Foundation::HANDLE) -> Option<u32> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
        TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::OpenProcessToken;

    let mut token = HANDLE::default();
    // SAFETY: Opening the process token for read-only `TOKEN_QUERY`.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.is_err() {
        return None;
    }

    let mut needed: u32 = 0;
    // SAFETY: First call queries required buffer size.
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed == 0 {
        let _ = unsafe { CloseHandle(token) };
        return None;
    }

    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` is allocated to `needed` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .is_ok();

    let rid = if ok {
        // SAFETY: `GetTokenInformation(TokenIntegrityLevel)` writes a `TOKEN_MANDATORY_LABEL` at offset 0.
        let label = unsafe { &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL) };
        let sid = label.Label.Sid;
        // SAFETY: `sid` points inside `buf` and is valid for the lifetime of `buf`.
        let count = unsafe { *GetSidSubAuthorityCount(sid) } as u32;
        if count > 0 {
            // SAFETY: `count - 1` is a valid sub-authority index.
            Some(unsafe { *GetSidSubAuthority(sid, count - 1) })
        } else {
            None
        }
    } else {
        None
    };

    // SAFETY: `token` was opened by `OpenProcessToken`.
    let _ = unsafe { CloseHandle(token) };
    rid
}

#[cfg(test)]
#[path = "tests/shell_guard.rs"]
mod tests;
