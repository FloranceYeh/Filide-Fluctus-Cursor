use super::*;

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
