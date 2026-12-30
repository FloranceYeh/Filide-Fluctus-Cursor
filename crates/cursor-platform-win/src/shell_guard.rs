use std::collections::HashSet;
#[cfg(windows)]
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

use cursor_core::VisibilityContext;
#[cfg(windows)]
use cursor_core::{CursorKind, CursorSnapshot};

#[cfg(windows)]
mod explorer_edits;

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
        }
        .is_ok()
            && active.as_bool()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Built-in Windows shell, XAML flyout, and IME window classes that yield to the native cursor.
pub const BUILTIN_PROTECTED_SHELL_CLASSES: &[&str] = &[
    "#32768",
    "#32771",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "TrayNotifyWnd",
    "NotifyIconOverflowWindow",
    "TaskListThumbnailWnd",
    "ThumbnailDeviceHelperWnd",
    "TopLevelWindowForOverflowXamlIsland",
    "TopLevelWindowForXamlIsland",
    "XamlExplorerHostIslandWindow",
    "Xaml_WindowedPopupClass",
    "PopupHost",
    "ControlCenterWindow",
    "TaskSwitcherWnd",
    "TaskSwitcherOverlayWnd",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "Windows.UI.Core.CoreWindow",
    "Windows.UI.Input.InputSite.WindowClass",
    "Windows.UI.Composition.DesktopWindowContentBridge",
    "Microsoft.UI.Content.PopupWindowSiteBridge",
    "MSCTFIME UI",
    "CandidateWindow",
    "IME",
];

/// Foreground window classes representing an active Alt+Tab or Task View switcher overlay.
const ACTIVE_TASK_SWITCHER_CLASSES: &[&str] = &[
    "#32771",
    "TaskSwitcherWnd",
    "TaskSwitcherOverlayWnd",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "ForegroundStaging",
];

#[cfg(windows)]
const MAX_ZORDER_WALK: usize = 256;

#[cfg(any(windows, test))]
const ZBID_DESKTOP: u32 = 1;
#[cfg(any(windows, test))]
const ZBID_UIACCESS: u32 = 2;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_IHM: u32 = 3;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_NOTIFICATION: u32 = 4;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_APPCHROME: u32 = 5;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_MOGO: u32 = 6;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_EDGY: u32 = 7;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_INACTIVEMOBODY: u32 = 8;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_INACTIVEDOCK: u32 = 9;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_ACTIVEMOBODY: u32 = 10;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_ACTIVEDOCK: u32 = 11;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_BACKGROUND: u32 = 12;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_SEARCH: u32 = 13;
#[cfg(any(windows, test))]
const ZBID_GENUINE_WINDOWS: u32 = 14;
#[cfg(any(windows, test))]
const ZBID_IMMERSIVE_RESTRICTED: u32 = 15;
#[cfg(any(windows, test))]
const ZBID_SYSTEM_TOOLS: u32 = 16;
#[cfg(any(windows, test))]
const ZBID_LOCK: u32 = 17;
#[cfg(any(windows, test))]
const ZBID_ABOVELOCK_UX: u32 = 18;

#[cfg(any(windows, test))]
const EX_STYLE_LAYERED: u32 = 0x0008_0000;
#[cfg(any(windows, test))]
const EX_STYLE_TRANSPARENT: u32 = 0x0000_0020;
#[cfg(any(windows, test))]
const STYLE_MAXIMIZE: u32 = 0x0100_0000;
#[cfg(any(windows, test))]
const STYLE_CAPTION: u32 = 0x00C0_0000;
#[cfg(any(windows, test))]
const STYLE_THICKFRAME: u32 = 0x0004_0000;

/// Result of inspecting the shell surfaces and Z-order stack around the pointer.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShellInspection {
    pub visibility: VisibilityContext,
    /// Opaque identity for debouncing same-band occlusion. Never use as a live handle.
    pub topmost_blocker: Option<isize>,
    /// Opaque identity for a click-through `SysDragImage` thumbnail stacked above the overlay
    /// in the same Z-band so the runtime can raise the cursor above it without degrading.
    pub drag_image_above: Option<isize>,
    #[cfg(windows)]
    explorer_host: Option<windows::Win32::Foundation::HWND>,
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, Default)]
struct AboveOverlayScan {
    protected_shell: bool,
    elevated_window: bool,
    same_band_blocker: Option<isize>,
    drag_image_above: Option<isize>,
}

#[cfg(windows)]
impl AboveOverlayScan {
    fn inspection(self, visibility: VisibilityContext) -> ShellInspection {
        ShellInspection {
            visibility,
            topmost_blocker: if visibility.protected_shell || visibility.elevated_window {
                None
            } else {
                self.same_band_blocker
            },
            drag_image_above: if visibility.protected_shell || visibility.elevated_window {
                None
            } else {
                self.drag_image_above
            },
            explorer_host: None,
        }
    }
}

#[cfg(windows)]
type Bounds = (i32, i32, i32, i32);

#[cfg(windows)]
const SCAN_TTL: Duration = Duration::from_millis(32);

/// Record each geometric decision, including misses. A one-pixel move across
/// a window edge invalidates the result even within the refresh interval.
#[cfg(windows)]
#[derive(Debug, Default)]
struct ScanCache {
    sampled: Option<Instant>,
    foreground: isize,
    bounds: Vec<(Bounds, bool)>,
    result: AboveOverlayScan,
}

#[cfg(windows)]
impl ScanCache {
    fn matches(&self, now: Instant, foreground: isize, cursor: Bounds) -> bool {
        self.foreground == foreground
            && self
                .sampled
                .is_some_and(|at| now.duration_since(at) < SCAN_TTL)
            && self
                .bounds
                .iter()
                .all(|&(rect, hit)| rects_overlap(rect, cursor) == hit)
    }

    fn overlaps(&mut self, rect: Bounds, cursor: Bounds) -> bool {
        let hit = rects_overlap(rect, cursor);
        self.bounds.push((rect, hit));
        hit
    }
}

/// Detects Start menu, taskbar, Alt+Tab switcher, ShellHost quick settings, IME candidate windows,
/// elevated (UIPI) windows, higher Z-order bands, and fullscreen apps so the overlay yields cleanly.
#[derive(Debug)]
pub struct ShellGuard {
    #[cfg(windows)]
    current_integrity_rid: u32,
    #[cfg(windows)]
    overlay_hwnd: Option<windows::Win32::Foundation::HWND>,
    #[cfg(windows)]
    overlay_band: u32,
    #[cfg(windows)]
    window_band: Option<GetWindowBandFn>,
    #[cfg(windows)]
    last_band: Cell<Option<(isize, Instant, u32)>>,
    #[cfg(windows)]
    scan: RefCell<ScanCache>,
    #[cfg(windows)]
    explorer_edits: explorer_edits::EditCache,
    #[cfg(windows)]
    last_integrity: Cell<Option<(u32, Instant, bool)>>,
    cursor_margin_px: i32,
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
            #[cfg(windows)]
            overlay_hwnd: None,
            #[cfg(windows)]
            overlay_band: ZBID_DESKTOP,
            #[cfg(windows)]
            window_band: load_window_band(),
            #[cfg(windows)]
            last_band: Cell::default(),
            #[cfg(windows)]
            scan: RefCell::default(),
            #[cfg(windows)]
            explorer_edits: explorer_edits::EditCache::default(),
            #[cfg(windows)]
            last_integrity: Cell::default(),
            cursor_margin_px: cursor_margin_for_scale(1.0),
            extra_classes: HashSet::new(),
            disabled_classes: HashSet::new(),
        }
    }

    /// Registers the dynamic overlay HWND so Z-order occlusion above it can be inspected.
    pub fn set_overlay_hwnd(&mut self, raw_hwnd: isize) {
        self.invalidate_z_order();
        #[cfg(windows)]
        {
            use windows::Win32::Foundation::HWND;

            if raw_hwnd == 0 {
                self.overlay_hwnd = None;
                self.overlay_band = ZBID_DESKTOP;
            } else {
                let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
                self.overlay_hwnd = Some(hwnd);
                self.overlay_band = self.query_window_band(hwnd).unwrap_or(ZBID_DESKTOP);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = raw_hwnd;
        }
    }

    /// Updates the visual cursor bounding-box margin used during Z-order overlap checks.
    pub fn set_cursor_scale(&mut self, scale: f32) {
        self.invalidate_z_order();
        self.cursor_margin_px = cursor_margin_for_scale(scale);
    }

    /// Replaces user-configured shell class additions and exclusions (trimmed, ignoring empty items).
    pub fn set_class_overrides(&mut self, extra: &[String], disabled: &[String]) {
        self.invalidate_z_order();
        self.extra_classes = normalize_class_set(extra);
        self.disabled_classes = normalize_class_set(disabled);
    }

    /// Recheck the stack on the next frame after repositioning in Z-order or switching desktops.
    pub fn invalidate_z_order(&mut self) {
        #[cfg(windows)]
        {
            self.scan.get_mut().sampled = None;
            self.last_band.set(None);
            self.last_integrity.set(None);
        }
    }

    pub fn is_protected_class(&self, class: &str) -> bool {
        is_protected_shell_class(class, &self.extra_classes, &self.disabled_classes)
    }

    pub fn is_class_disabled(&self, class: &str) -> bool {
        self.disabled_classes.contains(class)
    }

    pub fn is_active_task_switcher_class(&self, class: &str) -> bool {
        !self.disabled_classes.contains(class) && ACTIVE_TASK_SWITCHER_CLASSES.contains(&class)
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

    #[cfg(windows)]
    pub fn inspect_at(
        &self,
        animation_enabled: bool,
        x: i32,
        y: i32,
        button_down: bool,
    ) -> VisibilityContext {
        self.inspect_detailed_at(animation_enabled, x, y, button_down)
            .visibility
    }

    /// Inspects the foreground task switcher, windows stacked above the overlay, and the pointer target.
    ///
    /// During a *native* move/size operation, input belongs to the moving window, not
    /// to whatever happens to be under the cursor from the preceding compositor frame.
    /// Ordinary capture (painting, text selection, sliders, etc.) must retain normal hit-testing.
    #[cfg(windows)]
    pub fn inspect_detailed_at(
        &self,
        animation_enabled: bool,
        x: i32,
        y: i32,
        button_down: bool,
    ) -> ShellInspection {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetAncestor, GetForegroundWindow, GetGUIThreadInfo, WindowFromPoint, GA_ROOT,
            GUITHREADINFO,
        };

        // Layer A: foreground Alt+Tab / Task View switcher yields immediately regardless of pointer hover.
        // SAFETY: `GetForegroundWindow` takes no pointers and returns null if none.
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() {
            // SAFETY: Resolves the top-level root owner window of `fg`.
            let fg_root = unsafe { GetAncestor(fg, GA_ROOT) };
            let fg_target = if fg_root.0.is_null() { fg } else { fg_root };
            let fg_hit = self.is_active_task_switcher_class(&read_window_class(fg_target))
                || (fg != fg_target && self.is_active_task_switcher_class(&read_window_class(fg)));
            if fg_hit && is_window_effectively_visible(fg_target) {
                self.scan.borrow_mut().sampled = None;
                return ShellInspection {
                    visibility: VisibilityContext {
                        animation_enabled,
                        protected_shell: true,
                        ..Default::default()
                    },
                    ..Default::default()
                };
            }
        }

        // Layer B: scan windows stacked above our overlay in Z-order overlapping the cursor bounding box.
        let now = Instant::now();
        let above = self
            .overlay_hwnd
            .map(|overlay| self.inspect_above_overlay(overlay, fg.0 as isize, x, y, now))
            .unwrap_or_default();

        // Layer C: inspect the native move/size owner or window under the pointer hotspot.
        let pt = POINT { x, y };
        let moving = if button_down {
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            // Zero selects the foreground GUI thread; never attach input queues or message a foreign HWND.
            unsafe { GetGUIThreadInfo(0, &mut info) }
                .ok()
                .and_then(|_| move_size_target(&info))
        } else {
            None
        };
        let hwnd = moving.unwrap_or_else(|| unsafe { WindowFromPoint(pt) });
        if hwnd.0.is_null() {
            return above.inspection(VisibilityContext {
                animation_enabled,
                protected_shell: above.protected_shell,
                elevated_window: above.elevated_window,
                ..Default::default()
            });
        }

        // SAFETY: Resolves the top-level root owner window of `hwnd`.
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };

        let class_name = read_window_class(hwnd);
        let root_name = (hwnd != target).then(|| read_window_class(target));
        let root_class = root_name.as_deref().unwrap_or(&class_name);
        let protected_shell = above.protected_shell
            || self.is_protected_class(&class_name)
            || self.is_protected_class(root_class)
            || (!self.is_class_disabled(&class_name)
                && !self.is_class_disabled(root_class)
                && self.higher_band(target, now));

        let mut inspection = above.inspection(VisibilityContext {
            animation_enabled,
            protected_shell,
            elevated_window: above.elevated_window || self.higher_integrity(target, now),
            fullscreen_app: is_fullscreen_window(target, pt, root_class),
            ..Default::default()
        });
        if root_class == "CabinetWClass"
            && class_name == "Microsoft.UI.Content.DesktopChildSiteBridge"
        {
            inspection.explorer_host = Some(hwnd);
        }
        inspection
    }

    /// Correct the cursor passed to the animated overlay after resolving visibility.
    #[cfg(windows)]
    pub fn overlay_cursor_kind(
        &mut self,
        inspection: &ShellInspection,
        snap: &CursorSnapshot,
        custom: bool,
    ) -> CursorKind {
        self.explorer_edits
            .resolve(inspection.explorer_host, snap, custom)
    }

    #[cfg(windows)]
    fn query_window_band(&self, hwnd: windows::Win32::Foundation::HWND) -> Option<u32> {
        let func = self.window_band?;
        let mut band = 0;
        // SAFETY: The optional user32 export writes a DWORD into a local u32.
        unsafe { func(hwnd, &mut band) }
            .as_bool()
            .then_some(band)
            .filter(|&b| b != 0)
    }

    #[cfg(windows)]
    fn higher_band(&self, hwnd: windows::Win32::Foundation::HWND, now: Instant) -> bool {
        let id = hwnd.0 as isize;
        if let Some((last_id, sampled, band)) = self.last_band.get() {
            if id == last_id && now.duration_since(sampled) < SCAN_TTL {
                return is_higher_z_band(band, self.overlay_band);
            }
        }
        let Some(band) = self.query_window_band(hwnd) else {
            return false;
        };
        self.last_band.set(Some((id, now, band)));
        is_higher_z_band(band, self.overlay_band)
    }

    #[cfg(windows)]
    fn higher_integrity(&self, hwnd: windows::Win32::Foundation::HWND, now: Instant) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

        let mut pid = 0;
        // SAFETY: The process ID is written to a local u32. Check ownership even on cache hits.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 {
            return false;
        }
        if let Some((last_pid, sampled, higher)) = self.last_integrity.get() {
            if last_pid == pid && now.duration_since(sampled) < Duration::from_secs(1) {
                return higher;
            }
        }
        let higher = is_higher_integrity(pid, self.current_integrity_rid);
        self.last_integrity.set(Some((pid, now, higher)));
        higher
    }

    #[cfg(windows)]
    fn inspect_above_overlay(
        &self,
        overlay_hwnd: windows::Win32::Foundation::HWND,
        foreground: isize,
        x: i32,
        y: i32,
        now: Instant,
    ) -> AboveOverlayScan {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, GWL_EXSTYLE,
            GW_HWNDPREV,
        };

        let margin = self.cursor_margin_px;
        let cursor_rect = (
            x.saturating_sub(margin),
            y.saturating_sub(margin),
            x.saturating_add(margin),
            y.saturating_add(margin),
        );
        let mut cache = self.scan.borrow_mut();
        if cache.matches(now, foreground, cursor_rect) {
            return cache.result;
        }
        cache.bounds.clear();
        let mut above = AboveOverlayScan::default();
        let mut cur = overlay_hwnd;

        for _ in 0..MAX_ZORDER_WALK {
            // SAFETY: Walks upward through top-level sibling HWNDs in Z-order.
            let Ok(next) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
                break;
            };
            if next.0.is_null() || next == overlay_hwnd {
                break;
            }
            cur = next;

            // SAFETY: Read-only window visibility and minimized state checks.
            if !unsafe { IsWindowVisible(next) }.as_bool() || unsafe { IsIconic(next) }.as_bool() {
                continue;
            }

            let mut rect = RECT::default();
            // SAFETY: `rect` is a valid stack out-parameter.
            if unsafe { GetWindowRect(next, &mut rect) }.is_err() {
                continue;
            }
            let rect_tuple = (rect.left, rect.top, rect.right, rect.bottom);
            if is_trivial_rect(rect_tuple) || !cache.overlaps(rect_tuple, cursor_rect) {
                continue;
            }

            let mut ext_rect = RECT::default();
            // SAFETY: Queries DWM extended frame bounds matching `size_of::<RECT>()`.
            let has_ext = unsafe {
                DwmGetWindowAttribute(
                    next,
                    DWMWA_EXTENDED_FRAME_BOUNDS,
                    (&mut ext_rect as *mut RECT).cast::<c_void>(),
                    size_of::<RECT>() as u32,
                )
            }
            .is_ok();
            if has_ext {
                let ext_tuple = (ext_rect.left, ext_rect.top, ext_rect.right, ext_rect.bottom);
                if !is_trivial_rect(ext_tuple) && !cache.overlaps(ext_tuple, cursor_rect) {
                    continue;
                }
            }

            if is_window_cloaked(next) {
                continue;
            }

            // SAFETY: Reads the window's extended style flags.
            let ex_style = unsafe { GetWindowLongW(next, GWL_EXSTYLE) } as u32;
            if is_zero_alpha_layered(next, ex_style) {
                continue;
            }

            let cls = read_window_class(next);
            if self.is_protected_class(&cls) {
                above.protected_shell = true;
                break;
            }

            // Keep the cursor overlay above the translucent Shell drag thumbnail (`SysDragImage`)
            // when it shares our Z-order band, without ever treating it as a fallback blocker.
            if cls == "SysDragImage" {
                if !self.higher_band(next, now) {
                    above.drag_image_above.get_or_insert(next.0 as isize);
                }
                continue;
            }

            // Skip click-through layered HUD overlays (e.g. AMD/NVIDIA/RTSS/handwriting canvas)
            // when they are not protected shell classes.
            if is_click_through_ex_style(ex_style) {
                continue;
            }

            if self.higher_band(next, now) {
                if !self.is_class_disabled(&cls) {
                    above.protected_shell = true;
                    break;
                }
                continue;
            }

            if self.higher_integrity(next, now) {
                above.elevated_window = true;
            } else {
                above.same_band_blocker.get_or_insert(next.0 as isize);
            }
        }

        cache.sampled = Some(now);
        cache.foreground = foreground;
        cache.result = above;
        above
    }

    #[cfg(not(windows))]
    pub fn inspect_detailed_at(
        &self,
        animation_enabled: bool,
        _x: i32,
        _y: i32,
        _button_down: bool,
    ) -> ShellInspection {
        ShellInspection {
            visibility: self.inspect_under_pointer(animation_enabled),
            ..Default::default()
        }
    }

    #[cfg(not(windows))]
    pub fn inspect_at(
        &self,
        animation_enabled: bool,
        _x: i32,
        _y: i32,
        _button_down: bool,
    ) -> VisibilityContext {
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

#[cfg(any(windows, test))]
fn z_band_rank(band: u32) -> Option<u8> {
    match band {
        ZBID_DESKTOP => Some(0),
        ZBID_IMMERSIVE_BACKGROUND => Some(1),
        ZBID_IMMERSIVE_APPCHROME => Some(2),
        ZBID_IMMERSIVE_MOGO => Some(3),
        ZBID_IMMERSIVE_INACTIVEMOBODY => Some(4),
        ZBID_IMMERSIVE_INACTIVEDOCK => Some(5),
        ZBID_IMMERSIVE_ACTIVEMOBODY => Some(6),
        ZBID_IMMERSIVE_ACTIVEDOCK => Some(7),
        ZBID_IMMERSIVE_NOTIFICATION => Some(8),
        ZBID_IMMERSIVE_EDGY => Some(9),
        ZBID_IMMERSIVE_SEARCH => Some(10),
        ZBID_IMMERSIVE_RESTRICTED => Some(11),
        ZBID_SYSTEM_TOOLS => Some(12),
        ZBID_LOCK => Some(13),
        ZBID_ABOVELOCK_UX => Some(14),
        ZBID_IMMERSIVE_IHM => Some(15),
        ZBID_GENUINE_WINDOWS => Some(16),
        ZBID_UIACCESS => Some(17),
        _ => None,
    }
}

#[cfg(any(windows, test))]
fn is_higher_z_band(target_band: u32, self_band: u32) -> bool {
    if target_band == 0 || target_band == self_band {
        return false;
    }
    if self_band == ZBID_DESKTOP {
        return true;
    }
    matches!(
        (z_band_rank(target_band), z_band_rank(self_band)),
        (Some(target_rank), Some(self_rank)) if target_rank > self_rank
    )
}

fn cursor_margin_for_scale(scale: f32) -> i32 {
    let clamped = if scale.is_finite() {
        scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    (36.0 * clamped).round() as i32
}

#[cfg(any(windows, test))]
fn rects_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && a.2 > b.0 && a.1 < b.3 && a.3 > b.1
}

#[cfg(any(windows, test))]
fn is_trivial_rect(rect: (i32, i32, i32, i32)) -> bool {
    rect.2.saturating_sub(rect.0) <= 1 || rect.3.saturating_sub(rect.1) <= 1
}

#[cfg(any(windows, test))]
fn is_click_through_ex_style(ex_style: u32) -> bool {
    (ex_style & EX_STYLE_LAYERED) != 0 && (ex_style & EX_STYLE_TRANSPARENT) != 0
}

#[cfg(windows)]
fn is_window_cloaked(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};

    let mut cloaked: u32 = 0;
    // SAFETY: Queries DWM cloaked flag matching `size_of::<u32>()`.
    let ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok();
    ok && cloaked != 0
}

#[cfg(windows)]
fn is_window_effectively_visible(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    // SAFETY: Read-only window state queries on a non-null HWND.
    unsafe { IsWindowVisible(hwnd) }.as_bool()
        && !unsafe { IsIconic(hwnd) }.as_bool()
        && !is_window_cloaked(hwnd)
}

#[cfg(windows)]
fn is_zero_alpha_layered(hwnd: windows::Win32::Foundation::HWND, ex_style: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetLayeredWindowAttributes, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA,
    };

    if (ex_style & EX_STYLE_LAYERED) == 0 {
        return false;
    }
    let mut alpha: u8 = 255;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS::default();
    // SAFETY: `alpha` and `flags` are valid writable stack values.
    if unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)) }
        .is_err()
    {
        return false;
    }
    (flags & LWA_ALPHA).0 != 0 && alpha == 0
}

#[cfg(windows)]
type GetWindowBandFn = unsafe extern "system" fn(
    windows::Win32::Foundation::HWND,
    *mut u32,
) -> windows::Win32::Foundation::BOOL;

#[cfg(windows)]
fn load_window_band() -> Option<GetWindowBandFn> {
    use std::mem::transmute;
    use std::sync::OnceLock;
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    static GET_WINDOW_BAND: OnceLock<Option<GetWindowBandFn>> = OnceLock::new();
    *GET_WINDOW_BAND.get_or_init(|| {
        // SAFETY: `user32.dll` is loaded for the lifetime of GUI/Win32 processes;
        // `GetModuleHandleW` does not increment the module reference count.
        let module = unsafe { GetModuleHandleW(w!("user32.dll")) }.ok()?;
        let Some(proc_addr) = (unsafe { GetProcAddress(module, s!("GetWindowBand")) }) else {
            tracing::debug!("GetWindowBand unavailable, using shell classes and Z-order checks");
            return None;
        };
        // SAFETY: Signature matches Windows' `BOOL WINAPI GetWindowBand(HWND, PDWORD)`.
        Some(unsafe {
            transmute::<unsafe extern "system" fn() -> isize, GetWindowBandFn>(proc_addr)
        })
    })
}

#[cfg(windows)]
fn move_size_target(
    info: &windows::Win32::UI::WindowsAndMessaging::GUITHREADINFO,
) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::GUI_INMOVESIZE;
    (info.flags.contains(GUI_INMOVESIZE) && !info.hwndMoveSize.is_invalid())
        .then_some(info.hwndMoveSize)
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

#[cfg(any(windows, test))]
fn is_ignored_fullscreen_class(root_class: &str) -> bool {
    matches!(
        root_class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

#[cfg(any(windows, test))]
fn is_maximized_decorated_window(style: u32, is_zoomed: bool) -> bool {
    let maximized = is_zoomed || (style & STYLE_MAXIMIZE) != 0;
    // `WS_CAPTION` is `WS_BORDER | WS_DLGFRAME`; require both bits so border-only popup windows stay eligible.
    let has_caption = (style & STYLE_CAPTION) == STYLE_CAPTION;
    let has_thickframe = (style & STYLE_THICKFRAME) != 0;
    maximized && (has_caption || has_thickframe)
}

#[cfg(any(windows, test))]
fn rect_covers_monitor(
    window_rect: (i32, i32, i32, i32),
    monitor_rect: (i32, i32, i32, i32),
) -> bool {
    window_rect.0 <= monitor_rect.0
        && window_rect.1 <= monitor_rect.1
        && window_rect.2 >= monitor_rect.2
        && window_rect.3 >= monitor_rect.3
}

#[cfg(any(windows, test))]
fn is_fullscreen_window_candidate(
    root_class: &str,
    style: u32,
    is_zoomed: bool,
    window_rect: (i32, i32, i32, i32),
    monitor_rect: (i32, i32, i32, i32),
) -> bool {
    if is_ignored_fullscreen_class(root_class) {
        return false;
    }
    if is_maximized_decorated_window(style, is_zoomed) {
        return false;
    }
    !is_trivial_rect(window_rect) && rect_covers_monitor(window_rect, monitor_rect)
}

#[cfg(windows)]
fn is_fullscreen_window(
    root: windows::Win32::Foundation::HWND,
    pt: windows::Win32::Foundation::POINT,
    root_class: &str,
) -> bool {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, GetWindowRect, IsZoomed, GWL_STYLE,
    };

    if is_ignored_fullscreen_class(root_class) {
        return false;
    }

    // SAFETY: Read-only style and maximization queries on a valid HWND.
    let style = unsafe { GetWindowLongW(root, GWL_STYLE) } as u32;
    // SAFETY: `IsZoomed` is a read-only state query on a valid HWND.
    let is_zoomed = unsafe { IsZoomed(root) }.as_bool();
    if is_maximized_decorated_window(style, is_zoomed) {
        return false;
    }

    let mut ext_rect = RECT::default();
    // SAFETY: Queries DWM extended frame bounds matching `size_of::<RECT>()`.
    let window_rect = if unsafe {
        DwmGetWindowAttribute(
            root,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut ext_rect as *mut RECT).cast::<c_void>(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok()
        && !is_trivial_rect((ext_rect.left, ext_rect.top, ext_rect.right, ext_rect.bottom))
    {
        (ext_rect.left, ext_rect.top, ext_rect.right, ext_rect.bottom)
    } else {
        let mut rect = RECT::default();
        // SAFETY: `root` is a valid HWND and `rect` is writable.
        if unsafe { GetWindowRect(root, &mut rect) }.is_err() {
            return false;
        }
        (rect.left, rect.top, rect.right, rect.bottom)
    };

    // SAFETY: Retrieves the monitor containing `pt`.
    let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if monitor.0.is_null() {
        return false;
    }

    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `cbSize` is initialized and `monitor` is valid.
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return false;
    }

    let m = info.rcMonitor;
    let monitor_rect = (m.left, m.top, m.right, m.bottom);
    is_fullscreen_window_candidate(root_class, style, is_zoomed, window_rect, monitor_rect)
}

#[cfg(windows)]
fn query_current_process_integrity_rid() -> u32 {
    use windows::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle that does not need to be closed.
    let proc_handle = unsafe { GetCurrentProcess() };
    query_process_integrity_rid(proc_handle).unwrap_or(0x2000) // default Medium integrity
}

#[cfg(windows)]
fn is_higher_integrity(pid: u32, self_rid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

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
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, IsValidSid,
        TokenIntegrityLevel, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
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
    if (needed as usize) < std::mem::size_of::<TOKEN_MANDATORY_LABEL>() {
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

    let rid = if ok && (needed as usize) >= std::mem::size_of::<TOKEN_MANDATORY_LABEL>() {
        // SAFETY: `read_unaligned` avoids UB from reading `TOKEN_MANDATORY_LABEL` out of a byte buffer.
        let label =
            unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()) };
        let sid = label.Label.Sid;
        // SAFETY: Validate SID pointer before querying sub-authorities.
        if !sid.0.is_null() && unsafe { IsValidSid(sid) }.as_bool() {
            let count = unsafe { *GetSidSubAuthorityCount(sid) } as u32;
            if count > 0 {
                // SAFETY: `count - 1` is a valid sub-authority index.
                Some(unsafe { *GetSidSubAuthority(sid, count - 1) })
            } else {
                None
            }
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
