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
        "MultitaskingViewFrame",
    ] {
        assert!(
            guard.is_protected_class(cls),
            "expected {cls} to be protected"
        );
    }
    assert!(!guard.is_protected_class("CabinetWClass"));
    assert!(!guard.is_protected_class("MyCustomPopup"));

    guard.set_class_overrides(
        &["  MyCustomPopup  ".to_owned(), "   ".to_owned()],
        &["ControlCenterWindow".to_owned()],
    );
    assert!(guard.is_protected_class("MyCustomPopup"));
    assert!(!guard.is_protected_class("ControlCenterWindow"));
    assert!(guard.is_protected_class("Xaml_WindowedPopupClass"));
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
