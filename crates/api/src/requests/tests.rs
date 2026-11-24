use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

mod asynchronous;

fn request() -> (RequestHandle<u8>, Completion<u8>) {
    let service = ServiceId {
        backend: crate::BackendId::parse("completion-wake").unwrap(),
        epoch: 1,
    };
    let (queue, receiver) = RequestQueue::bounded(service, NonZeroUsize::new(1).unwrap());
    let handle = queue.submit(()).unwrap();
    (handle, receiver.try_recv().unwrap().completion)
}

fn counter(calls: &Arc<AtomicUsize>) -> Wake {
    let calls = calls.clone();
    Arc::new(move || {
        calls.fetch_add(1, Ordering::SeqCst);
    })
}

#[test]
fn original_completion_wakes_once_and_duplicate_registration_does_not_replay() {
    let (handle, completion) = request();
    let calls = Arc::new(AtomicUsize::new(0));
    let wake = counter(&calls);
    handle.notify_when_complete(wake.clone()).unwrap();
    handle.clone().notify_when_complete(wake).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(completion.begin_execution().unwrap());
    assert!(completion.complete(Ok(7)).unwrap());
    assert!(!completion.complete(Ok(9)).unwrap());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(7))
    ));
}

#[test]
fn queued_cancellation_wakes_once_and_cannot_be_overwritten() {
    let (handle, completion) = request();
    let calls = Arc::new(AtomicUsize::new(0));
    handle.notify_when_complete(counter(&calls)).unwrap();
    assert_eq!(
        completion.cancel().unwrap(),
        Cancellation::CancelledBeforeExecution
    );
    assert_eq!(completion.cancel().unwrap(), Cancellation::AlreadyCompleted);
    assert!(!completion.begin_execution().unwrap());
    assert!(!completion.complete(Ok(7)).unwrap());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(
        matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == ErrorCode::Cancelled)
    );
}

#[test]
fn queued_refusal_wakes_once_without_execution_and_preserves_cancel_winner() {
    for cancel in [false, true] {
        let (handle, completion) = request();
        let calls = Arc::new(AtomicUsize::new(0));
        handle.notify_when_complete(counter(&calls)).unwrap();
        if cancel {
            assert_eq!(
                completion.cancel().unwrap(),
                Cancellation::CancelledBeforeExecution
            );
        }
        assert_eq!(
            completion
                .refuse_before_execution(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "bounded admission expired"
                ))
                .unwrap(),
            !cancel
        );
        assert!(!completion.begin_execution().unwrap());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(
            matches!(handle.try_poll().unwrap(), RequestPoll::Ready(Err(error)) if error.code == if cancel { ErrorCode::Cancelled } else { ErrorCode::DeadlineExceeded })
        );
    }
}

#[test]
fn nonterminal_cancellation_does_not_wake_before_the_original_outcome() {
    for downstream in [false, true] {
        let (handle, completion) = request();
        let calls = Arc::new(AtomicUsize::new(0));
        handle.notify_when_complete(counter(&calls)).unwrap();
        completion.begin_execution().unwrap();
        if downstream {
            completion.downstream_accepted().unwrap();
        }
        assert_eq!(
            completion.cancel().unwrap(),
            if downstream {
                Cancellation::TooLate
            } else {
                Cancellation::OutcomeUncertain
            }
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        completion.complete(Ok(7)).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn registration_after_completion_wakes_outside_the_lock() {
    let (handle, completion) = request();
    completion.begin_execution().unwrap();
    completion.complete(Ok(7)).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let signal = calls.clone();
    let original = handle.clone();
    handle
        .notify_when_complete(Arc::new(move || {
            assert!(matches!(
                original.try_poll().unwrap(),
                RequestPoll::Ready(Ok(7))
            ));
            signal.fetch_add(1, Ordering::SeqCst);
        }))
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn observer_capacity_does_not_change_the_original_request_or_outcome() {
    let (handle, completion) = request();
    let calls = Arc::new(AtomicUsize::new(0));
    for _ in 0..MAX_COMPLETION_OBSERVERS {
        handle.notify_when_complete(counter(&calls)).unwrap();
    }
    assert_eq!(
        handle
            .notify_when_complete(counter(&calls))
            .unwrap_err()
            .code,
        ErrorCode::Backpressure
    );
    assert!(matches!(handle.try_poll().unwrap(), RequestPoll::Pending));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    completion.begin_execution().unwrap();
    completion.complete(Ok(7)).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), MAX_COMPLETION_OBSERVERS);
    handle.notify_when_complete(counter(&calls)).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), MAX_COMPLETION_OBSERVERS + 1);
}

#[test]
fn busy_registration_keeps_the_original_handle_for_later_observation() {
    let (handle, completion) = request();
    let calls = Arc::new(AtomicUsize::new(0));
    let guard = handle.shared.state.lock().unwrap();
    assert_eq!(
        handle
            .notify_when_complete(counter(&calls))
            .unwrap_err()
            .code,
        ErrorCode::Busy
    );
    drop(guard);
    handle.notify_when_complete(counter(&calls)).unwrap();
    completion.begin_execution().unwrap();
    completion.complete(Ok(7)).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_failed_observer_cannot_strand_other_clients_or_change_the_outcome() {
    let (handle, completion) = request();
    let calls = Arc::new(AtomicUsize::new(0));
    handle
        .notify_when_complete(Arc::new(|| panic!("observer failure")))
        .unwrap();
    handle.notify_when_complete(counter(&calls)).unwrap();
    completion.begin_execution().unwrap();
    assert!(completion.complete(Ok(7)).unwrap());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(7))
    ));
}

fn scheduling_sequence() -> RequestSequence {
    RequestSequence::new(ServiceId {
        backend: crate::BackendId::parse("admission-wake").unwrap(),
        epoch: 1,
    })
}

#[test]
fn admission_wakes_the_owner_and_a_refused_admission_does_not() {
    let sequence = scheduling_sequence();
    let calls = Arc::new(AtomicUsize::new(0));
    sequence.set_wake(Some(counter(&calls)));
    let (queue, receiver) = RequestQueue::<u8, u8>::bounded_with_sequence(
        sequence.clone(),
        NonZeroUsize::new(1).unwrap(),
    );
    queue.submit(7_u8).unwrap();
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "admission must wake the owner"
    );
    // A full queue refuses without admitting anything, so it must not wake.
    assert!(queue.submit(8_u8).is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(receiver.try_recv().unwrap().payload, 7);
    queue.submit(9_u8).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn removing_the_wake_stops_admission_notifications() {
    let sequence = scheduling_sequence();
    let calls = Arc::new(AtomicUsize::new(0));
    sequence.set_wake(Some(counter(&calls)));
    let (queue, receiver) = RequestQueue::<u8, u8>::bounded_with_sequence(
        sequence.clone(),
        NonZeroUsize::new(2).unwrap(),
    );
    queue.submit(1_u8).unwrap();
    sequence.set_wake(None);
    queue.submit(2_u8).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(receiver.try_recv().unwrap().payload, 1);
    assert_eq!(receiver.try_recv().unwrap().payload, 2);
}
