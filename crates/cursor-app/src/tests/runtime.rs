use super::*;

#[test]
fn topmost_requires_the_same_blocker_and_respects_global_cooldown() {
    use RecoveryAction::*;
    let mut recovery = TopmostRecovery::default();
    assert_eq!(recovery.update(0.0, Some(1)), Wait);
    assert_eq!(recovery.update(0.04, Some(2)), Wait);
    assert_eq!(recovery.update(0.08, Some(2)), Wait);
    assert_eq!(recovery.update(0.11, Some(2)), Raise);
    assert_eq!(recovery.update(0.12, None), Wait);
    assert_eq!(recovery.update(0.13, Some(3)), Wait);
    assert_eq!(recovery.update(0.21, Some(3)), Fallback);
    assert_eq!(recovery.update(0.62, Some(3)), Raise);
}

#[test]
fn persistent_or_reclaiming_peers_eventually_yield_to_static() {
    use RecoveryAction::*;
    for gap in [None, Some(1)] {
        let mut recovery = TopmostRecovery::default();
        assert_eq!(recovery.update(0.0, Some(1)), Wait);
        assert_eq!(recovery.update(0.07, Some(1)), Raise);
        assert_eq!(recovery.update(0.08, gap), Wait);
        recovery.update(0.10, Some(1));
        assert_eq!(recovery.update(0.60, Some(1)), Raise);
        assert_eq!(recovery.update(0.61, gap), Wait);
        recovery.update(0.62, Some(1));
        assert_eq!(recovery.update(0.70, Some(1)), Fallback);
        assert_eq!(recovery.update(2.00, Some(1)), Fallback);
        assert_eq!(recovery.update(2.01, None), Wait);
        assert_eq!(recovery.update(2.02, Some(1)), Wait);
        assert_eq!(recovery.update(2.10, Some(1)), Raise);
    }
}

#[test]
fn desktop_frame_failures_are_retried() {
    let err = anyhow::Error::from(PlatformError::Win32("GetCursorInfo failed".to_owned()))
        .context("sampling cursor");
    assert!(retryable_frame_error(&err));
    assert!(!retryable_frame_error(
        &PlatformError::UnsupportedPlatform.into()
    ));
    assert!(!retryable_frame_error(&anyhow::anyhow!(
        "invalid cursor geometry"
    )));
}

#[test]
fn drag_image_raise_lifts_immediately_and_bounds_retries() {
    let mut raise = DragImageRaise::default();
    assert!(!raise.should_raise(0.0, None));
    assert!(raise.should_raise(0.05, Some(10)));
    assert!(!raise.should_raise(0.20, Some(10)));
    assert!(raise.should_raise(0.56, Some(10)));
    assert!(!raise.should_raise(1.20, Some(10)));
    // Leaving drag image resets attempt count once cooldown expires.
    assert!(!raise.should_raise(1.25, None));
    assert!(raise.should_raise(1.60, Some(20)));
    assert!(!raise.should_raise(1.70, Some(10)));
    assert!(raise.should_raise(2.70, Some(10)));
}
