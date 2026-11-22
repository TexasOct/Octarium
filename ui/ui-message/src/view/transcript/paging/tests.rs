use super::*;

fn demand(jump_epoch: u64, direction_revision: u64) -> DemandFence {
    DemandFence {
        jump_epoch,
        local_jump_epoch: 2,
        request: 5,
        cache_revision: 6,
        reader_revision: Some(9),
        direction_revision,
    }
}

#[test]
fn a_full_local_mailbox_gets_one_retry() {
    use octarium_api::ErrorCode;

    assert!(may_retry_admission(0, ErrorCode::QueueFull));
    assert!(!may_retry_admission(1, ErrorCode::QueueFull));
    for terminal in [
        ErrorCode::Closed,
        ErrorCode::StaleGeneration,
        ErrorCode::Busy,
    ] {
        assert!(!may_retry_admission(0, terminal));
    }
}

#[test]
fn a_local_retry_cannot_cross_a_reader_or_dispatch_change() {
    let original = demand(7, 3);
    let changes = [
        DemandFence {
            local_jump_epoch: 3,
            ..original
        },
        DemandFence {
            request: 6,
            ..original
        },
        DemandFence {
            cache_revision: 7,
            ..original
        },
        DemandFence {
            reader_revision: Some(10),
            ..original
        },
    ];
    for explicit in [false, true] {
        for changed in changes {
            assert!(!demand_accepted(
                original,
                changed,
                true,
                explicit,
                true,
                true,
                Some(HistoryLoad::Idle),
            ));
        }
    }
}

#[test]
fn local_failure_only_blocks_automatic_demand_in_its_own_scope() {
    let scope = FailureScope {
        request: 5,
        cache_revision: 6,
        reader_revision: Some(9),
        jump_epoch: 7,
        local_jump_epoch: 2,
    };
    assert!(locally_failed(Some(scope), scope, false));
    assert!(!locally_failed(Some(scope), scope, true));
    assert!(!locally_failed(None, scope, false));
    for new_scope in [
        FailureScope {
            request: 6,
            ..scope
        },
        FailureScope {
            cache_revision: 7,
            ..scope
        },
        FailureScope {
            reader_revision: Some(10),
            ..scope
        },
        FailureScope {
            jump_epoch: 8,
            ..scope
        },
        FailureScope {
            local_jump_epoch: 3,
            ..scope
        },
    ] {
        assert!(!locally_failed(Some(scope), new_scope, false));
    }
}

#[test]
fn upward_reading_prefetches_before_the_hard_top() {
    assert!(should_prefetch(
        true,
        700.0,
        550.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!should_prefetch(
        true,
        900.0,
        700.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(should_prefetch(true, 80.0, 60.0, 40.0, true, None));
}

#[test]
fn layout_prepend_idle_and_downward_scroll_do_not_fetch() {
    assert!(!should_prefetch(
        false,
        300.0,
        100.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!should_prefetch(
        true,
        100.0,
        100.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!should_prefetch(
        true,
        50.0,
        100.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!should_prefetch(
        true,
        100.0,
        50.0,
        800.0,
        false,
        Some(HistoryLoad::Idle)
    ));
}

#[test]
fn failed_refresh_accepts_explicit_retry_without_background_retry() {
    let failed = Some(HistoryLoad::Failed(octarium_api::ErrorCode::Backpressure));
    assert!(can_request(true, failed, true));
    assert!(!can_request(true, failed, false));
    assert!(!can_request(false, Some(HistoryLoad::Idle), true));
    assert!(!can_request(true, Some(HistoryLoad::Loading), true));
}

#[test]
fn one_measurement_at_a_time_blocks_overlapping_demands() {
    let measuring = std::rc::Rc::new(std::cell::Cell::new(false));
    let first = MeasurementGuard::acquire(measuring.clone()).expect("first measurement");
    assert!(MeasurementGuard::acquire(measuring.clone()).is_none());
    drop(first);
    assert!(MeasurementGuard::acquire(measuring.clone()).is_some());
}

#[test]
fn tail_append_keeps_the_measured_row_and_a_replaced_row_invalidates_it() {
    let measured = [11_u64, 12, 13];
    let appended = [11_u64, 12, 13, 14];
    assert!(anchor_row_preserved(&measured, &appended, 1));
    let replaced = [11_u64, 99, 13];
    assert!(!anchor_row_preserved(&measured, &replaced, 1));
    let shrunk = [11_u64, 12];
    assert!(!anchor_row_preserved(&measured, &shrunk, 2));
    assert!(!anchor_row_preserved::<u64>(&measured, &appended, 9));
}

#[test]
fn continuous_upward_input_stays_consumed_until_an_idle_gap_or_reversal() {
    use std::time::{Duration, Instant};

    let start = Instant::now();
    let mut burst = UpwardBurst::default();
    assert!(!burst.available());
    burst.observe(start);
    assert!(burst.available());
    burst.consume_current();
    for tick in [100, 200, 300, 400] {
        burst.observe(start + Duration::from_millis(tick));
        assert!(!burst.available());
    }
    burst.observe(start + Duration::from_millis(650));
    assert!(burst.available());
    burst.consume_current();
    burst.reverse();
    burst.observe(start + Duration::from_millis(651));
    assert!(burst.available());
}

#[test]
fn reaching_the_hard_top_allows_one_bounded_remeasurement() {
    assert!(needs_remeasurement(60.0, 0.0, false));
    assert!(!needs_remeasurement(60.0, 0.0, true));
    assert!(!needs_remeasurement(0.0, 0.0, false));
    assert!(!needs_remeasurement(60.0, 30.0, false));
}

#[test]
fn live_row_churn_and_continued_upward_motion_keep_automatic_demand() {
    // Row publication is not a demand input, and continued upward motion
    // leaves the direction revision alone; only the reader's reversal counts.
    assert!(demand_accepted(
        demand(7, 3),
        demand(7, 3),
        true,
        false,
        true,
        true,
        Some(HistoryLoad::Idle)
    ));
}

#[test]
fn downward_reversal_or_leaving_the_edge_cancels_automatic_demand() {
    assert!(!demand_accepted(
        demand(7, 3),
        demand(7, 4),
        true,
        false,
        true,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!demand_accepted(
        demand(7, 3),
        demand(7, 3),
        true,
        false,
        false,
        true,
        Some(HistoryLoad::Idle)
    ));
}

#[test]
fn source_and_jumplatest_changes_cancel_demand_including_explicit_retry() {
    assert!(!demand_accepted(
        demand(7, 3),
        demand(7, 3),
        false,
        false,
        true,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!demand_accepted(
        demand(7, 3),
        demand(8, 3),
        true,
        false,
        true,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(!demand_accepted(
        demand(7, 3),
        demand(8, 3),
        true,
        true,
        false,
        true,
        Some(HistoryLoad::Idle)
    ));
}

#[test]
fn stale_loading_exhaustion_and_failed_automatic_attempts_do_not_send() {
    for load in [HistoryLoad::Loading, HistoryLoad::Loading] {
        assert!(!demand_accepted(
            demand(1, 0),
            demand(1, 0),
            true,
            false,
            true,
            true,
            Some(load)
        ));
    }
    assert!(!demand_accepted(
        demand(1, 0),
        demand(1, 0),
        true,
        false,
        true,
        false,
        Some(HistoryLoad::Idle)
    ));
    assert!(!demand_accepted(
        demand(1, 0),
        demand(1, 0),
        true,
        false,
        true,
        true,
        Some(HistoryLoad::Failed(octarium_api::ErrorCode::Backpressure))
    ));
    assert!(demand_accepted(
        demand(1, 0),
        demand(1, 0),
        true,
        false,
        true,
        true,
        Some(HistoryLoad::Idle)
    ));
}

#[test]
fn explicit_retry_repeats_away_from_the_edge_and_through_failure() {
    let failed = Some(HistoryLoad::Failed(octarium_api::ErrorCode::Backpressure));
    // A reversal, distance from the edge and the failed load are all bypassed,
    // but the same source and JumpLatest epoch still fence the retry.
    assert!(demand_accepted(
        demand(7, 3),
        demand(7, 5),
        true,
        true,
        false,
        true,
        failed
    ));
    assert!(!demand_accepted(
        demand(7, 3),
        demand(7, 5),
        false,
        true,
        false,
        true,
        failed
    ));
}

#[test]
fn pending_reads_coalesce_and_failure_requires_explicit_retry() {
    for load in [
        HistoryLoad::Loading,
        HistoryLoad::Failed(octarium_api::ErrorCode::ReadFailed),
    ] {
        assert!(!should_prefetch(true, 100.0, 50.0, 800.0, true, Some(load)));
    }
    assert!(should_prefetch(
        true,
        100.0,
        50.0,
        800.0,
        true,
        Some(HistoryLoad::Idle)
    ));
    assert!(HistoryLoad::Loading.is_loading());
    assert!(!HistoryLoad::Idle.is_loading());
}
