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
