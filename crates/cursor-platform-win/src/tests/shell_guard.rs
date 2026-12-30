use super::*;

#[cfg(windows)]
#[test]
#[ignore = "requires an interactive Windows desktop"]
#[allow(clippy::unwrap_used)]
fn detects_inactive_desktop_and_recovers_on_return() {
    std::thread::spawn(|| {
        use windows::core::PCWSTR;
        use windows::Win32::System::StationsAndDesktops::{
            CloseDesktop, CreateDesktopW, GetThreadDesktop, SetThreadDesktop,
            DESKTOP_CONTROL_FLAGS, DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS, DESKTOP_WRITEOBJECTS,
        };
        use windows::Win32::System::Threading::GetCurrentThreadId;

        assert!(is_input_desktop());
        // SAFETY: This fresh worker owns no windows or hooks. Its original desktop
        // is borrowed, and the new desktop is never made visible to the user.
        unsafe {
            let original = GetThreadDesktop(GetCurrentThreadId()).unwrap();
            let name: Vec<u16> = format!("FfcDesktopTest-{}\0", std::process::id())
                .encode_utf16()
                .collect();
            let desktop = CreateDesktopW(
                PCWSTR(name.as_ptr()),
                PCWSTR::null(),
                None,
                DESKTOP_CONTROL_FLAGS(0),
                DESKTOP_CREATEWINDOW.0 | DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0,
                None,
            )
            .unwrap();
            let switched = SetThreadDesktop(desktop);
            if let Err(err) = switched {
                CloseDesktop(desktop).unwrap();
                panic!("failed to attach test desktop: {err}");
            }
            let inactive = !is_input_desktop();
            SetThreadDesktop(original).unwrap();
            CloseDesktop(desktop).unwrap();
            assert!(inactive);
            assert!(is_input_desktop());
        }
    })
    .join()
    .unwrap();
}

#[test]
fn detects_win11_xaml_popups_and_respects_overrides() {
    let mut guard = ShellGuard::new();
    for cls in [
        "#32768",
        "Xaml_WindowedPopupClass",
        "TopLevelWindowForXamlIsland",
        "Windows.UI.Composition.DesktopWindowContentBridge",
        "PopupHost",
        "ControlCenterWindow",
        "TaskSwitcherWnd",
        "TaskSwitcherOverlayWnd",
        "MultitaskingViewFrame",
        "XamlExplorerHostIslandWindow",
        "ThumbnailDeviceHelperWnd",
        "ForegroundStaging",
        "#32771",
    ] {
        assert!(
            guard.is_protected_class(cls),
            "expected {cls} to be protected"
        );
    }
    assert!(!guard.is_protected_class("CabinetWClass"));
    assert!(!guard.is_protected_class("MyCustomPopup"));
    assert!(!guard.is_protected_class("Microsoft.UI.Content.DesktopChildSiteBridge"));

    guard.set_class_overrides(
        &["  MyCustomPopup  ".to_owned(), "   ".to_owned()],
        &[
            "ControlCenterWindow".to_owned(),
            "XamlExplorerHostIslandWindow".to_owned(),
        ],
    );
    assert!(guard.is_protected_class("MyCustomPopup"));
    assert!(!guard.is_protected_class("ControlCenterWindow"));
    assert!(!guard.is_protected_class("XamlExplorerHostIslandWindow"));
    assert!(guard.is_class_disabled("XamlExplorerHostIslandWindow"));
    assert!(guard.is_protected_class("Xaml_WindowedPopupClass"));
}

#[test]
fn task_switcher_classes_respect_user_disable() {
    let mut guard = ShellGuard::new();
    for cls in [
        "#32771",
        "TaskSwitcherWnd",
        "TaskSwitcherOverlayWnd",
        "MultitaskingViewFrame",
        "XamlExplorerHostIslandWindow",
        "ForegroundStaging",
    ] {
        assert!(
            guard.is_active_task_switcher_class(cls),
            "expected {cls} to count as active task switcher"
        );
    }
    assert!(!guard.is_active_task_switcher_class("Shell_TrayWnd"));
    assert!(!guard.is_active_task_switcher_class("CabinetWClass"));
    assert!(!guard.is_active_task_switcher_class("Chrome_WidgetWin_1"));

    guard.set_class_overrides(&[], &["XamlExplorerHostIslandWindow".to_owned()]);
    assert!(!guard.is_active_task_switcher_class("XamlExplorerHostIslandWindow"));
    assert!(guard.is_active_task_switcher_class("TaskSwitcherWnd"));
}

#[test]
fn zorder_band_and_geometry_helpers_behave_as_expected() {
    assert!(!is_higher_z_band(0, ZBID_DESKTOP));
    assert!(!is_higher_z_band(ZBID_DESKTOP, ZBID_DESKTOP));
    assert!(is_higher_z_band(ZBID_SYSTEM_TOOLS, ZBID_DESKTOP));
    assert!(is_higher_z_band(ZBID_UIACCESS, ZBID_DESKTOP));
    assert!(is_higher_z_band(99, ZBID_DESKTOP));
    assert!(is_higher_z_band(ZBID_UIACCESS, ZBID_SYSTEM_TOOLS));
    assert!(!is_higher_z_band(ZBID_DESKTOP, ZBID_SYSTEM_TOOLS));
    assert!(is_higher_z_band(ZBID_SYSTEM_TOOLS, ZBID_IMMERSIVE_MOGO));
    assert!(!is_higher_z_band(ZBID_IMMERSIVE_MOGO, ZBID_SYSTEM_TOOLS));

    assert_eq!(cursor_margin_for_scale(1.0), 36);
    assert_eq!(cursor_margin_for_scale(2.0), 72);
    assert_eq!(cursor_margin_for_scale(0.1), 18);
    assert_eq!(cursor_margin_for_scale(10.0), 144);
    assert_eq!(cursor_margin_for_scale(f32::NAN), 36);

    assert!(rects_overlap((0, 0, 100, 100), (50, 50, 150, 150)));
    assert!(!rects_overlap((0, 0, 100, 100), (100, 0, 200, 100)));
    assert!(!rects_overlap((0, 0, 100, 100), (0, 100, 100, 200)));

    assert!(is_trivial_rect((0, 0, 0, 0)));
    assert!(is_trivial_rect((0, 0, 1, 1)));
    assert!(is_trivial_rect((10, 10, 11, 50)));
    assert!(!is_trivial_rect((0, 0, 2, 2)));

    // Windows 11 observed ex-styles:
    // 0x0020_0088 (XamlExplorerHostIslandWindow), 0x0828_0088 (ThumbnailDeviceHelperWnd)
    assert!(!is_click_through_ex_style(0x0020_0088));
    assert!(!is_click_through_ex_style(0x0828_0088));
    // 0x0808_00A8 / 0x0A08_00A8 (click-through layered HUD / ShellHandwritingCanvas)
    assert!(is_click_through_ex_style(0x0808_00A8));
    assert!(is_click_through_ex_style(0x0A08_00A8));
}

#[cfg(windows)]
#[test]
fn overlay_window_reports_desktop_band() {
    let Ok(overlay) = crate::overlay_win::OverlayWindow::new(32, 32) else {
        panic!("OverlayWindow::new failed");
    };
    let mut guard = ShellGuard::new();
    guard.set_overlay_hwnd(overlay.hwnd_raw());
    let hwnd = windows::Win32::Foundation::HWND(overlay.hwnd_raw() as *mut std::ffi::c_void);
    if guard.window_band.is_some() {
        assert_eq!(guard.query_window_band(hwnd), Some(ZBID_DESKTOP));
    }
    assert_eq!(guard.overlay_band, ZBID_DESKTOP);
    guard.set_overlay_hwnd(0);
    assert!(guard.overlay_hwnd.is_none());
    assert_eq!(guard.overlay_band, ZBID_DESKTOP);
}

#[cfg(windows)]
#[test]
fn missing_window_band_keeps_class_and_geometry_fallbacks() {
    let mut guard = ShellGuard::new();
    guard.window_band = None;
    guard.set_overlay_hwnd(1);
    let hwnd = windows::Win32::Foundation::HWND(2_usize as *mut _);
    assert_eq!(guard.overlay_band, ZBID_DESKTOP);
    assert!(!guard.higher_band(hwnd, Instant::now()));
    assert!(guard.is_active_task_switcher_class("TaskSwitcherWnd"));
    let above = AboveOverlayScan {
        same_band_blocker: Some(2),
        ..Default::default()
    };
    let mut visibility = VisibilityContext::default();
    assert_eq!(above.inspection(visibility).topmost_blocker, Some(2));
    visibility.protected_shell = guard.is_protected_class("CandidateWindow");
    assert_eq!(above.inspection(visibility).topmost_blocker, None);
    visibility.protected_shell = false;
    visibility.elevated_window = true;
    assert_eq!(above.inspection(visibility).topmost_blocker, None);
}

#[cfg(windows)]
#[test]
fn cached_scan_expires_on_edge_crossing_foreground_change_or_timeout() {
    let now = Instant::now();
    let mut cache = ScanCache {
        sampled: Some(now),
        foreground: 1,
        ..Default::default()
    };
    let cursor = (-20, 10, 0, 30);
    assert!(cache.overlaps((-50, 0, -19, 40), cursor));
    assert!(!cache.overlaps((0, 20, 10, 40), cursor));
    assert!(cache.matches(now, 1, (-20, 11, 0, 31)));
    assert!(!cache.matches(now, 1, (-20, 10, 1, 30)));
    assert!(!cache.matches(now, 1, (-19, 0, 1, 20)));
    assert!(!cache.matches(now, 2, cursor));
    assert!(!cache.matches(now + SCAN_TTL, 1, cursor));
}

#[cfg(windows)]
#[test]
fn stable_stack_at_240hz_refreshes_even_when_stationary() -> Result<(), crate::PlatformError> {
    let overlay = crate::overlay_win::OverlayWindow::new(32, 32)?;
    let mut guard = ShellGuard::new();
    guard.set_overlay_hwnd(overlay.hwnd_raw());
    let hwnd = windows::Win32::Foundation::HWND(overlay.hwnd_raw() as *mut _);
    let start = Instant::now();
    let mut scans = 0;
    for frame in 0..240 {
        let now = start + Duration::from_secs_f64(frame as f64 / 240.0);
        guard.inspect_above_overlay(hwnd, 0, 100, 100, now);
        if guard.scan.borrow().sampled == Some(now) {
            scans += 1;
        }
    }
    assert_eq!(scans, 30);
    guard.invalidate_z_order();
    assert!(guard.scan.borrow().sampled.is_none());
    Ok(())
}

#[cfg(windows)]
#[test]
fn only_native_move_size_uses_the_drag_owner() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GUI_INMOVESIZE};
    let owner = HWND(1_usize as *mut _); // identifier only; no OS call or pointer dereference
    let mut info = GUITHREADINFO {
        hwndCapture: owner,
        ..Default::default()
    };
    assert_eq!(move_size_target(&info), None);
    info.flags = GUI_INMOVESIZE;
    assert_eq!(move_size_target(&info), None);
    info.hwndMoveSize = owner;
    assert_eq!(move_size_target(&info), Some(owner));
}

#[test]
fn fullscreen_detection_excludes_maximized_decorated_windows() {
    let issue_monitor = (0, 0, 1707, 1067);
    let fhd_monitor = (0, 0, 1920, 1080);

    // Edge / Chrome maximized with auto-hidden taskbar (exact bounds and ±8px frame bounds).
    assert!(!is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        0x17CF_0000,
        true,
        issue_monitor,
        issue_monitor,
    ));
    assert!(!is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        0x17CF_0000,
        true,
        (-8, -8, 1928, 1088),
        fhd_monitor,
    ));
    // Electron / Codex custom title bar maximized window.
    assert!(!is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        0x15C7_0000,
        true,
        issue_monitor,
        issue_monitor,
    ));
    // Maximized resizable frameless window (`WS_MAXIMIZE | WS_THICKFRAME`).
    assert!(!is_fullscreen_window_candidate(
        "CustomWindow",
        STYLE_MAXIMIZE | STYLE_THICKFRAME,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
    // Maximized fixed-size window with caption (`WS_MAXIMIZE | WS_CAPTION`).
    assert!(!is_fullscreen_window_candidate(
        "CustomWindow",
        STYLE_MAXIMIZE | STYLE_CAPTION,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
    // `IsZoomed` alone without the `WS_MAXIMIZE` style bit on a captioned window.
    assert!(!is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        STYLE_CAPTION,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
    // Maximized UWP `ApplicationFrameWindow`.
    assert!(!is_fullscreen_window_candidate(
        "ApplicationFrameWindow",
        0x15CF_0000,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
}

#[test]
fn fullscreen_detection_preserves_true_fullscreen_windows() {
    let fhd_monitor = (0, 0, 1920, 1080);

    // Browser / Electron F11 fullscreen strips `WS_CAPTION` and `WS_THICKFRAME`.
    assert!(is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        0x1400_0000,
        false,
        fhd_monitor,
        fhd_monitor,
    ));
    // Borderless fullscreen game or screenshot overlay (`WS_POPUP | WS_VISIBLE`).
    assert!(is_fullscreen_window_candidate(
        "Qt51514QWindowIcon",
        0x9000_0000,
        false,
        fhd_monitor,
        fhd_monitor,
    ));
    // Borderless popup game carrying `WS_MAXIMIZE` without caption or thick frame.
    assert!(is_fullscreen_window_candidate(
        "GameWindowClass",
        0x9100_0000,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
    // Popup with `WS_BORDER` (0x0080_0000) only must not be confused with `WS_CAPTION` (0x00C0_0000).
    assert!(is_fullscreen_window_candidate(
        "GameWindowClass",
        0x9180_0000,
        true,
        fhd_monitor,
        fhd_monitor,
    ));
    // True fullscreen UWP `ApplicationFrameWindow`.
    assert!(is_fullscreen_window_candidate(
        "ApplicationFrameWindow",
        0x14CF_0000,
        false,
        fhd_monitor,
        fhd_monitor,
    ));
    // Desktop and taskbar classes remain ignored even when spanning the monitor.
    for cls in [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ] {
        assert!(!is_fullscreen_window_candidate(
            cls,
            0x9000_0000,
            false,
            fhd_monitor,
            fhd_monitor,
        ));
    }
    // Window leaving an auto-hide taskbar strip uncovered is not fullscreen.
    assert!(!is_fullscreen_window_candidate(
        "Chrome_WidgetWin_1",
        0x1400_0000,
        false,
        (0, 0, 1920, 1078),
        fhd_monitor,
    ));
    // Degenerate rectangles are ignored.
    assert!(!is_fullscreen_window_candidate(
        "GameWindowClass",
        0x9000_0000,
        false,
        (0, 0, 0, 0),
        fhd_monitor,
    ));
}
