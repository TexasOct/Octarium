use super::*;

fn geometry(offset: f32) -> Geometry {
    Geometry {
        offset,
        content: 2000.0,
        viewport: 500.0,
        width: 1000.0,
    }
}

#[test]
fn old_geometry_cannot_match_a_command_even_at_same_offset() {
    let mut driver = Driver::new(1);
    driver.observe(geometry(0.0), Duration::ZERO);
    assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
    assert_eq!(driver.tick(SETTLE * 2), Action::Wait);
    assert_eq!(
        driver.tick(STEP_TIMEOUT + SETTLE),
        Action::Fail("matching native scroll observation timed out")
    );
}

#[test]
fn full_protocol_has_two_warmups_and_bounded_fixed_sweeps() {
    let mut driver = Driver::new(3);
    let mut now = Duration::ZERO;
    driver.observe(geometry(1500.0), now);
    let mut cycles = Vec::new();
    for _ in 0..1000 {
        now += SETTLE;
        match driver.tick(now) {
            Action::Scroll(target) => driver.observe(geometry(target), now),
            Action::Cycle { index, warmup } => cycles.push((index, warmup)),
            Action::Complete => break,
            Action::Wait => {}
            Action::Fail(reason) => panic!("{reason}"),
        }
    }
    assert_eq!(
        cycles,
        vec![(0, true), (1, true), (2, false), (3, false), (4, false)]
    );
    assert_eq!(driver.commands, 5 * 17);
    assert_eq!(driver.commands, driver.matched_observations);
    assert_eq!(driver.tick(now + SETTLE), Action::Wait);
}

#[test]
fn missing_layout_and_resize_fail_instead_of_reporting_pass() {
    let mut driver = Driver::new(1);
    assert_eq!(
        driver.tick(STEP_TIMEOUT),
        Action::Fail("no native scroll geometry")
    );
    let mut driver = Driver::new(1);
    driver.observe(geometry(0.0), Duration::ZERO);
    assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
    let mut resized = geometry(0.0);
    resized.width -= 10.0;
    driver.observe(resized, SETTLE);
    assert_eq!(
        driver.tick(SETTLE * 2),
        Action::Fail("fixed fixture geometry changed (resize or pending layout)")
    );
}

#[test]
fn zero_range_content_is_not_a_scroll_workload() {
    let mut driver = Driver::new(1);
    driver.observe(
        Geometry {
            content: 100.0,
            ..geometry(0.0)
        },
        Duration::ZERO,
    );
    assert_eq!(
        driver.tick(SETTLE),
        Action::Fail("fixture has no positive scroll range")
    );
}

#[test]
fn positive_range_cannot_collapse_during_warmup() {
    for layout_only in [false, true] {
        let mut driver = Driver::new(1);
        driver.observe(geometry(0.0), Duration::ZERO);
        driver.observe_layout(geometry(0.0), Duration::ZERO);
        assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
        let collapsed = Geometry {
            content: 500.0,
            ..geometry(0.0)
        };
        if layout_only {
            driver.observe_layout(collapsed, SETTLE);
        } else {
            driver.observe(collapsed, SETTLE);
        }
        assert_eq!(
            driver.tick(SETTLE * 2),
            Action::Fail("fixture has no positive scroll range")
        );
        assert_eq!(driver.matched_observations, 0);
    }
}

#[test]
fn seeded_layout_requires_real_feedback_and_cannot_match_subsequent_commands() {
    let mut driver = Driver::new(1);
    driver.observe_layout(geometry(0.0), Duration::ZERO);
    assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
    driver.observe_layout(geometry(0.0), SETTLE * 2);
    assert_eq!(driver.tick(SETTLE * 2), Action::Wait);
    assert_eq!(driver.matched_observations, 0);
    driver.observe(geometry(0.0), SETTLE * 2);
    assert_eq!(driver.tick(SETTLE * 3), Action::Scroll(187.5));
    assert_eq!(driver.matched_observations, 1);
    driver.observe_layout(geometry(187.5), SETTLE * 3);
    assert_eq!(driver.tick(SETTLE * 4), Action::Wait);
    assert_eq!(driver.matched_observations, 1);
}

#[test]
fn warmup_text_sizing_may_refine_but_measured_geometry_is_frozen() {
    let mut driver = Driver::new(1);
    let mut current = geometry(0.0);
    let mut now = Duration::ZERO;
    driver.observe(current, now);
    let mut reached_measured = false;
    for _ in 0..150 {
        now += SETTLE;
        match driver.tick(now) {
            Action::Scroll(target) => {
                if driver.cycle == 0 && driver.step == 4 {
                    current.content -= 28.0;
                }
                if driver.cycle == WARMUPS {
                    current.content -= 28.0;
                    current.offset = target;
                    driver.observe(current, now);
                    reached_measured = true;
                    assert_eq!(
                        driver.tick(now + SETTLE),
                        Action::Fail("fixed fixture geometry changed (resize or pending layout)")
                    );
                    break;
                }
                current.offset = target.min(current.max_offset());
                driver.observe(current, now);
            }
            Action::Wait | Action::Cycle { .. } => {}
            action => panic!("unexpected {action:?}"),
        }
    }
    assert!(reached_measured);
}

#[test]
fn layout_only_change_invalidates_settle_without_matching_native_feedback() {
    let mut driver = Driver::new(1);
    driver.observe(geometry(0.0), Duration::ZERO);
    driver.observe_layout(geometry(0.0), Duration::ZERO);
    assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
    driver.observe(geometry(0.0), SETTLE);
    let changed = Geometry {
        content: 1990.0,
        ..geometry(0.0)
    };
    driver.observe_layout(changed, SETTLE + Duration::from_millis(200));
    assert_eq!(driver.tick(SETTLE * 2), Action::Wait);
    assert_eq!(driver.matched_observations, 0);
    assert!(matches!(driver.tick(SETTLE * 3), Action::Scroll(_)));
    let native_count = driver.received;
    driver.observe_layout(
        Geometry {
            offset: 187.5,
            ..changed
        },
        SETTLE * 3,
    );
    assert_eq!(driver.received, native_count);
    assert_eq!(driver.tick(SETTLE * 4), Action::Wait);
}

#[test]
fn layout_only_resize_after_last_cycle_prevents_completion() {
    let mut driver = Driver::new(1);
    driver.observe(geometry(0.0), Duration::ZERO);
    driver.observe_layout(geometry(0.0), Duration::ZERO);
    let mut now = Duration::ZERO;
    for _ in 0..200 {
        now += SETTLE;
        match driver.tick(now) {
            Action::Scroll(target) => driver.observe(geometry(target), now),
            Action::Cycle { warmup: false, .. } => {
                driver.observe_layout(
                    Geometry {
                        width: 999.0 - 10.0,
                        ..geometry(0.0)
                    },
                    now,
                );
                assert_eq!(
                    driver.tick(now + SETTLE),
                    Action::Fail("measured engine layout geometry changed")
                );
                return;
            }
            Action::Wait | Action::Cycle { .. } => {}
            action => panic!("unexpected {action:?}"),
        }
    }
    panic!("never reached final cycle");
}

#[test]
fn final_sample_offset_change_requires_settle_and_final_target() {
    for layout_only in [false, true] {
        for offset in [0.5, 10.0] {
            let mut driver = Driver::new(1);
            driver.observe(geometry(0.0), Duration::ZERO);
            driver.observe_layout(geometry(0.0), Duration::ZERO);
            let mut now = Duration::ZERO;
            let mut reached_final_cycle = false;
            for _ in 0..200 {
                now += SETTLE;
                match driver.tick(now) {
                    Action::Scroll(target) => driver.observe(geometry(target), now),
                    Action::Cycle { warmup: false, .. } => {
                        reached_final_cycle = true;
                        break;
                    }
                    Action::Wait | Action::Cycle { .. } => {}
                    action => panic!("unexpected {action:?}"),
                }
            }
            assert!(reached_final_cycle);
            let changed_at = now + Duration::from_millis(100);
            if layout_only {
                driver.observe_layout(geometry(offset), changed_at);
            } else {
                driver.observe(geometry(offset), changed_at);
            }
            assert_eq!(driver.tick(now + Duration::from_millis(200)), Action::Wait);
            let settled = driver.tick(changed_at + SETTLE);
            assert_eq!(
                settled,
                if offset <= 1.0 {
                    Action::Complete
                } else {
                    Action::Fail("cycle did not remain at the final top target")
                }
            );
        }
    }
}

#[test]
fn delayed_same_target_feedback_is_only_an_observation_not_an_apply_ack() {
    let mut driver = Driver::new(1);
    driver.observe(geometry(0.0), Duration::ZERO);
    assert_eq!(driver.tick(SETTLE), Action::Scroll(0.0));
    // This may be an older callback delivered late. Public NSH has no watermark
    // to distinguish it, so the counter MUST NOT be named an application ACK.
    driver.observe(geometry(0.0), SETTLE);
    assert!(matches!(driver.tick(SETTLE * 2), Action::Scroll(_)));
    assert_eq!(driver.matched_observations, 1);
}

#[test]
fn nonfinite_geometry_and_global_deadline_are_failures() {
    let mut driver = Driver::new(1);
    driver.observe(geometry(f32::NAN), Duration::ZERO);
    assert_eq!(
        driver.tick(SETTLE),
        Action::Fail("invalid native scroll geometry")
    );
    assert_eq!(
        Driver::new(30).tick(RUN_TIMEOUT),
        Action::Fail("run deadline exceeded")
    );
}
