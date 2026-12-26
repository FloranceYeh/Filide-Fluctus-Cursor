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
                .encode_utf16().collect();
            let desktop = CreateDesktopW(
                PCWSTR(name.as_ptr()), PCWSTR::null(), None, DESKTOP_CONTROL_FLAGS(0),
                DESKTOP_CREATEWINDOW.0 | DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0, None,
            ).unwrap();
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
    }).join().unwrap();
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
    assert_eq!(query_window_band(hwnd), Some(ZBID_DESKTOP));
    assert_eq!(guard.overlay_band, ZBID_DESKTOP);
    guard.set_overlay_hwnd(0);
    assert!(guard.overlay_hwnd.is_none());
    assert_eq!(guard.overlay_band, ZBID_DESKTOP);
}

#[cfg(windows)]
#[test]
fn only_native_move_size_uses_the_drag_owner() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GUI_INMOVESIZE};
    let owner = HWND(1_usize as *mut _); // identifier only; no OS call or pointer dereference
    let mut info = GUITHREADINFO { hwndCapture: owner, ..Default::default() };
    assert_eq!(move_size_target(&info), None);
    info.flags = GUI_INMOVESIZE;
    assert_eq!(move_size_target(&info), None);
    info.hwndMoveSize = owner;
    assert_eq!(move_size_target(&info), Some(owner));
}
