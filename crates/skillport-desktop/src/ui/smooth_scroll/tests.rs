use super::*;

#[test]
fn discrete_wheel_syncs_from_handle_and_damps_to_target_then_stops() {
    let mut physics = SmoothScrollPhysics::new();
    assert!(!physics.is_scrolling());
    assert_eq!(physics.tick(0.016, 1000.0, false), None);

    // External offset was at -100; wheel down 3 lines (-120 px) -> target -220.
    let immediate = physics.on_wheel_lines(-100.0, -3.0, 40.0, 1000.0, false);
    assert_eq!(immediate, -100.0);
    assert_eq!(physics.target_y(), -220.0);
    assert!(physics.is_scrolling());

    // Step at 60 Hz until settled.
    let mut prev = immediate;
    let mut steps = 0;
    while let Some(next) = physics.tick(1.0 / 60.0, 1000.0, false) {
        assert!(next < prev, "must advance monotonically downward");
        assert!(next >= -220.0, "must not overshoot target");
        prev = next;
        steps += 1;
        assert!(steps < 60, "must settle quickly without drifting forever");
    }
    assert!(!physics.is_scrolling());
    assert_eq!(physics.current_y(), -220.0);
    assert!(
        (5..=30).contains(&steps),
        "expected smooth settle, got {steps}"
    );
    assert_eq!(physics.tick(0.016, 1000.0, false), None);
}

#[test]
fn rapid_discrete_notches_accumulate_target_without_resetting_to_handle() {
    let mut physics = SmoothScrollPhysics::new();
    physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, false);
    let after_first = physics.tick(0.016, 1000.0, false).unwrap();
    assert!(after_first < 0.0 && after_first > -120.0);

    // Second notch arrives mid-animation; handle is at `after_first`, target must add to -120 -> -240.
    physics.on_wheel_lines(after_first, -3.0, 40.0, 1000.0, false);
    assert_eq!(physics.target_y(), -240.0);
    assert!(physics.is_scrolling());
}

#[test]
fn wheel_clamps_to_bounds_and_stays_idle_when_already_at_edge() {
    let mut physics = SmoothScrollPhysics::new();
    // Scroll up at top -> stays at 0, inactive.
    let y = physics.on_wheel_lines(0.0, 3.0, 40.0, 500.0, false);
    assert_eq!(y, 0.0);
    assert!(!physics.is_scrolling());

    // Overshoot bottom -> clamps to -500.
    physics.on_wheel_lines(-450.0, -5.0, 40.0, 500.0, false);
    assert_eq!(physics.target_y(), -500.0);
    assert!(physics.is_scrolling());

    // Already at bottom -> stays inactive.
    physics.sync(-500.0, 500.0);
    let y = physics.on_wheel_lines(-500.0, -3.0, 40.0, 500.0, false);
    assert_eq!(y, -500.0);
    assert!(!physics.is_scrolling());

    // Non-scrollable content (max_y <= 0) -> stays at 0, inactive.
    let y = physics.on_wheel_lines(0.0, -3.0, 40.0, 0.0, false);
    assert_eq!(y, 0.0);
    assert!(!physics.is_scrolling());
}

#[test]
fn reduce_motion_snaps_immediately_with_no_animation() {
    let mut physics = SmoothScrollPhysics::new();
    let y = physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, true);
    assert_eq!(y, -120.0);
    assert_eq!(physics.current_y(), -120.0);
    assert_eq!(physics.target_y(), -120.0);
    assert!(!physics.is_scrolling());
    assert_eq!(physics.tick(0.016, 1000.0, true), None);

    // If reduce_motion turns on mid-animation, next tick snaps and stops.
    physics.on_wheel_lines(-120.0, -3.0, 40.0, 1000.0, false);
    assert!(physics.is_scrolling());
    let snapped = physics.tick(0.016, 1000.0, true);
    assert_eq!(snapped, Some(-240.0));
    assert!(!physics.is_scrolling());
}

#[test]
fn precise_pixel_events_bypass_interpolation_and_cancel_active_motion() {
    let mut physics = SmoothScrollPhysics::new();
    physics.on_wheel_lines(0.0, -3.0, 40.0, 1000.0, false);
    assert!(physics.is_scrolling());

    let next = physics.on_wheel_pixels(-30.0, -18.5, 1000.0);
    assert_eq!(next, -48.5);
    assert_eq!(physics.current_y(), -48.5);
    assert_eq!(physics.target_y(), -48.5);
    assert!(!physics.is_scrolling());
    assert_eq!(physics.tick(0.016, 1000.0, false), None);
}

#[test]
fn tick_clamps_extreme_dt_and_shrinking_max_y() {
    let mut physics = SmoothScrollPhysics::new();
    physics.on_wheel_lines(0.0, -10.0, 40.0, 1000.0, false);

    // Huge stall dt (10s) must clamp to MAX_DT_SECS, not jump to target in 1 frame.
    let after_stall = physics.tick(10.0, 1000.0, false).unwrap();
    assert!(after_stall > -400.0 && after_stall < 0.0);
    assert!(physics.is_scrolling());

    // Zero/negative dt must clamp to MIN_DT_SECS and still make slight progress.
    let after_tiny = physics.tick(0.0, 1000.0, false).unwrap();
    assert!(after_tiny < after_stall);

    // Shrinking max_y clamps target and current immediately.
    let clamped = physics.tick(0.016, 100.0, false).unwrap();
    assert!(clamped >= -100.0);
    assert_eq!(physics.target_y(), -100.0);
}
