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

#[test]
fn capture_affinity_retries_after_first_failure_and_recovers() {
    let mut sync = CaptureAffinitySync::new(false);
    let mut attempts = 0usize;

    let first = sync.sync(0.0, true, true, |_| {
        attempts += 1;
        Err::<(), &str>("transient error")
    });
    assert!(matches!(first, Some(Err(_))));
    assert!(!sync.applied());
    assert!(sync.should_warn(0.0));
    assert!(!sync.should_warn(1.0));

    // Inside initial 250ms backoff window -> no retry yet.
    assert!(sync
        .sync(0.10, true, false, |_| Ok::<(), &str>(()))
        .is_none());
    assert_eq!(attempts, 1);

    // After backoff expires -> retries and recovers automatically.
    let recovered = sync.sync(0.26, true, false, |_| {
        attempts += 1;
        Ok::<(), &str>(())
    });
    assert!(matches!(recovered, Some(Ok(()))));
    assert!(sync.applied());
    assert_eq!(attempts, 2);

    // Once applied matches desired, subsequent frames do zero syscalls.
    assert!(sync
        .sync(1.0, true, false, |_| {
            attempts += 1;
            Ok::<(), &str>(())
        })
        .is_none());
    assert_eq!(attempts, 2);
}

#[test]
fn capture_affinity_backs_off_on_persistent_failure_and_handles_target_reversal() {
    let mut sync = CaptureAffinitySync::new(false);
    let mut attempts = 0usize;
    let mut warnings = 0usize;

    // Simulate 600 frames (10s at 60fps) of persistent failure.
    for frame in 0..600 {
        let t = frame as f64 / 60.0;
        if let Some(Err(())) = sync.sync(t, true, false, |_| {
            attempts += 1;
            Err::<(), ()>(())
        }) {
            if sync.should_warn(t) {
                warnings += 1;
            }
        }
    }
    // Exponential backoff (0, 0.25, 0.75, 1.75, 3.75, 7.75) keeps attempts bounded and logs rate-limited.
    assert!(attempts <= 7, "expected bounded retries, got {attempts}");
    assert_eq!(warnings, 1);
    assert!(!sync.applied());

    // Target reverses back to `false` (already matches actual applied state) -> clears pending immediately.
    assert!(sync
        .sync(10.01, false, false, |_| {
            attempts += 1;
            Ok::<(), ()>(())
        })
        .is_none());

    // Target switches to `true` again -> immediately attempts without waiting for stale backoff.
    let retry_now = sync.sync(10.02, true, false, |_| {
        attempts += 1;
        Ok::<(), ()>(())
    });
    assert!(matches!(retry_now, Some(Ok(()))));
    assert!(sync.applied());
}
