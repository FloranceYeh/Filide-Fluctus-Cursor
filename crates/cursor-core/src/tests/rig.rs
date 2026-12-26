use super::*;

#[test]
fn easing_endpoints_match() {
    for e in [
        EasingFn::Linear,
        EasingFn::EaseOutCubic,
        EasingFn::EaseInOutQuad,
    ] {
        assert!((e.sample(0.0) - 0.0).abs() < 1e-5);
        assert!((e.sample(1.0) - 1.0).abs() < 1e-5);
    }
}

#[test]
fn rig_axis_is_normalized() {
    let rig = CursorRig::for_kind(CursorKind::Normal);
    assert!((rig.axis.length() - 1.0).abs() < 1e-5);
}

#[test]
fn symmetric_resize_defaults_use_expected_axes() {
    let nwse = CursorRig::for_kind(CursorKind::NwseResize).axis;
    assert!((nwse.length() - 1.0).abs() < 1e-5);
    assert!((nwse.x - nwse.y).abs() < 1e-5);

    let nesw = CursorRig::for_kind(CursorKind::NeswResize).axis;
    assert!((nesw.length() - 1.0).abs() < 1e-5);
    assert!((nesw.x + nesw.y).abs() < 1e-5);

    let ew = CursorRig::for_kind(CursorKind::EwResize).axis;
    assert!(ew.x.abs() > 0.99 && ew.y.abs() < 1e-5);

    let ns = CursorRig::for_kind(CursorKind::NsResize).axis;
    assert!(ns.x.abs() < 1e-5 && ns.y.abs() > 0.99);
}
