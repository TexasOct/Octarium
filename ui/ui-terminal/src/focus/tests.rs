use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use super::{Handoff, PopupStatus, READY_TIMEOUT};

#[test]
fn popup_waits_unbounded_then_starts_ready_timeout_on_unblocked_exit() {
    let start = Instant::now();
    let exit = Cell::new(PopupStatus::Waiting);
    let status = |_: &u64| exit.get();
    let mut handoff = Handoff::after_popup(42, status).unwrap();
    let later = start + Duration::from_secs(60);
    handoff.update_blockers(true, || false, status);
    assert!(!handoff.poll(later, false, true, status));
    assert!(
        handoff.pending(),
        "its own popup is allowed to cover the host"
    );
    exit.set(PopupStatus::Released);
    assert!(!handoff.poll(later, true, true, status));
    assert!(handoff.pending(), "release waits for the blocker to clear");
    let ready = later + Duration::from_secs(1);
    assert!(handoff.poll(ready, true, false, status));
    let no_popup = |_: &u64| panic!("ready handoff must no longer consult the popup");
    assert!(handoff.poll(ready + READY_TIMEOUT, true, false, no_popup));
    assert!(!handoff.poll(
        ready + READY_TIMEOUT + Duration::from_nanos(1),
        true,
        false,
        no_popup
    ));
    assert!(!handoff.pending());
}

#[test]
fn canceled_witness_or_other_blocker_retires_popup_handoff() {
    let now = Instant::now();
    let waiting = |_: &()| PopupStatus::Waiting;
    let canceled = |_: &()| PopupStatus::Canceled;
    assert!(Handoff::after_popup((), canceled).is_none());

    let mut polling = Handoff::after_popup((), waiting).unwrap();
    assert!(!polling.poll(now, true, false, canceled));
    assert!(!polling.pending());

    let mut reactive = Handoff::after_popup((), waiting).unwrap();
    reactive.update_blockers(false, || false, canceled);
    assert!(!reactive.pending());

    let mut overlay = Handoff::after_popup((), waiting).unwrap();
    overlay.update_blockers(true, || true, waiting);
    assert!(!overlay.pending());
    assert!(!overlay.poll(now, true, false, |_| PopupStatus::Released));
}

#[test]
fn ready_retries_without_acknowledgement_and_finishes_once_observed() {
    let now = Instant::now();
    let no_popup = |_: &()| panic!("direct handoff has no popup");
    let mut handoff = Handoff::ready(now);
    assert!(handoff.poll(now, true, false, no_popup));
    handoff.acknowledge(false);
    assert!(handoff.pending());
    assert!(handoff.poll(now + Duration::from_secs(1), true, false, no_popup));
    handoff.acknowledge(true);
    assert!(!handoff.pending());
    assert!(!handoff.poll(now + Duration::from_secs(2), true, false, no_popup));
}

#[test]
fn ready_cancels_when_hidden_blocked_or_expired() {
    let now = Instant::now();
    let no_popup = |_: &()| panic!("direct handoff has no popup");
    for (at, visible, blocked) in [
        (now, false, false),
        (now, true, true),
        (now + READY_TIMEOUT + Duration::from_nanos(1), true, false),
    ] {
        let mut handoff = Handoff::ready(now);
        assert!(!handoff.poll(at, visible, blocked, no_popup));
        assert!(!handoff.pending());
    }
    let mut handoff = Handoff::ready(now);
    handoff.update_blockers(true, || panic!("only observed for popup"), no_popup);
    assert!(!handoff.pending());
}
