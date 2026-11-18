use super::*;
use crate::HistoryLoad;

#[test]
fn upward_reading_prefetches_before_the_hard_top() {
    assert!(should_prefetch(
        true,
        700.0,
        550.0,
        800.0,
        true,
        Some(HistoryLoad::Ready)
    ));
    assert!(!should_prefetch(
        true,
        900.0,
        700.0,
        800.0,
        true,
        Some(HistoryLoad::Ready)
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
        Some(HistoryLoad::Ready)
    ));
    assert!(!should_prefetch(
        true,
        100.0,
        100.0,
        800.0,
        true,
        Some(HistoryLoad::Ready)
    ));
    assert!(!should_prefetch(
        true,
        50.0,
        100.0,
        800.0,
        true,
        Some(HistoryLoad::Ready)
    ));
    assert!(!should_prefetch(
        true,
        100.0,
        50.0,
        800.0,
        false,
        Some(HistoryLoad::Ready)
    ));
}

#[test]
fn failed_refresh_accepts_explicit_retry_without_background_retry() {
    let failed = Some(HistoryLoad::Failed(octarium_api::ErrorCode::Backpressure));
    assert!(can_request(true, failed, true));
    assert!(!can_request(true, failed, false));
    assert!(!can_request(false, Some(HistoryLoad::Ready), true));
    assert!(!can_request(true, Some(HistoryLoad::LoadingTail), true));
}

#[test]
fn pending_reads_coalesce_and_failure_requires_explicit_retry() {
    for load in [
        HistoryLoad::LoadingTail,
        HistoryLoad::LoadingOlder,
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
        Some(HistoryLoad::NotLoaded)
    ));
    assert!(loading(HistoryLoad::LoadingTail));
    assert!(loading(HistoryLoad::LoadingOlder));
    assert!(!loading(HistoryLoad::Ready));
}
