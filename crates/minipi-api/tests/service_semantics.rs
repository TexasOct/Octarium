use minipi_api::{
    events::EventHub,
    requests::{RequestPhase, RequestQueue},
    *,
};
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

fn service(epoch: u128) -> ServiceId {
    ServiceId {
        backend: BackendId::parse("local-test").unwrap(),
        epoch,
    }
}
fn capacity(n: usize) -> NonZeroUsize {
    NonZeroUsize::new(n).unwrap()
}

#[test]
fn admission_rejection_is_not_an_operation_and_closed_is_explicit() {
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let first = queue.submit("first").unwrap();
    assert_eq!(
        queue.submit("full").err().unwrap().code,
        ErrorCode::QueueFull
    );
    let request = receiver.try_recv().unwrap();
    assert_eq!(request.payload, "first");
    assert_eq!(request.completion.id(), first.id());
    let second = queue.submit("second").unwrap();
    assert_eq!(second.id().sequence, first.id().sequence + 1);
    drop(receiver);
    assert_eq!(
        queue.submit("closed").err().unwrap().code,
        ErrorCode::Closed
    );
}

#[test]
fn pre_execution_cancellation_prevents_effects_and_cannot_be_overwritten() {
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let (handle, control) = queue.admit("mutation").unwrap();
    assert_eq!(
        control.cancel().unwrap(),
        Cancellation::CancelledBeforeExecution
    );
    let request = receiver.try_recv().unwrap();
    let mut effects = 0;
    if request.completion.begin_execution().unwrap() {
        effects += 1;
    }
    assert_eq!(effects, 0);
    assert!(!request.completion.complete(Ok(42)).unwrap());
    assert!(
        matches!(handle.try_poll().unwrap(),RequestPoll::Ready(Err(e)) if e.code == ErrorCode::Cancelled)
    );
}

#[test]
fn executing_and_accepted_cancellation_do_not_claim_to_undo_mutations() {
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let handle = queue.submit(()).unwrap();
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    assert!(!request.completion.begin_execution().unwrap());
    assert_eq!(
        request.completion.cancel().unwrap(),
        Cancellation::OutcomeUncertain
    );
    request.completion.downstream_accepted().unwrap();
    assert_eq!(request.completion.cancel().unwrap(), Cancellation::TooLate);
    assert!(request.completion.complete(Ok(7)).unwrap());
    assert!(!request.completion.complete(Ok(8)).unwrap());
    assert_eq!(
        request.completion.cancel().unwrap(),
        Cancellation::AlreadyCompleted
    );
    assert!(matches!(
        handle.try_poll().unwrap(),
        RequestPoll::Ready(Ok(7))
    ));
}

#[test]
fn dropping_a_ticket_keeps_admitted_work_and_retained_outcome() {
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let (handle, retained) = queue.admit(41).unwrap();
    drop(handle);
    let request = receiver.try_recv().unwrap();
    assert!(request.completion.begin_execution().unwrap());
    request
        .completion
        .complete(Ok(request.payload + 1))
        .unwrap();
    assert!(matches!(
        retained.handle().try_poll().unwrap(),
        RequestPoll::Ready(Ok(42))
    ));
    assert!(
        receiver.try_recv().is_err(),
        "accepted mutation must not replay"
    );
}

#[test]
fn result_wait_timeout_does_not_cancel_and_worker_completion_wakes_waiter() {
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let handle = queue.submit(()).unwrap();
    assert!(matches!(
        handle.wait_timeout(Duration::ZERO).unwrap(),
        RequestPoll::Pending
    ));
    let request = receiver.try_recv().unwrap();
    assert_eq!(request.completion.phase().unwrap(), RequestPhase::Queued);
    let worker = std::thread::spawn(move || {
        assert!(request.completion.begin_execution().unwrap());
        request.completion.complete(Ok(9)).unwrap();
    });
    assert!(matches!(
        handle.wait_timeout(Duration::from_secs(2)).unwrap(),
        RequestPoll::Ready(Ok(9))
    ));
    worker.join().unwrap();
}

#[test]
fn snapshot_and_subscription_share_one_revision_barrier() {
    let hub = EventHub::<u64, u64>::new(service(1), 0);
    hub.publish(|state| {
        *state += 1;
        *state
    })
    .unwrap();
    let bootstrap = hub.snapshot_subscribe(capacity(3), None).unwrap();
    assert_eq!(bootstrap.snapshot, 1);
    assert_eq!(bootstrap.cursor.revision, 1);
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
    hub.publish(|state| {
        *state += 1;
        *state
    })
    .unwrap();
    assert!(
        matches!(bootstrap.subscription.try_poll().unwrap(),SubscriptionPoll::Event(e) if e.cursor.revision == 2 && e.value == 2)
    );
}

#[test]
fn overflow_is_sticky_resync_and_does_not_erase_request_outcomes() {
    let hub = EventHub::<u64, u64>::new(service(1), 0);
    let slow = hub.snapshot_subscribe(capacity(1), None).unwrap();
    let fast = hub.snapshot_subscribe(capacity(3), None).unwrap();
    for n in 1..=3 {
        hub.publish(|s| {
            *s = n;
            n
        })
        .unwrap();
    }
    for _ in 0..2 {
        assert!(
            matches!(slow.subscription.try_poll().unwrap(),SubscriptionPoll::ResyncRequired { cursor } if cursor.revision == 3)
        );
    }
    for n in 1..=3 {
        assert!(
            matches!(fast.subscription.try_poll().unwrap(),SubscriptionPoll::Event(e) if e.value == n)
        );
    }
    let fresh = hub.snapshot_subscribe(capacity(1), None).unwrap();
    assert_eq!(fresh.snapshot, 3);
    assert_eq!(fresh.cursor.revision, 3);
    let (queue, receiver) = RequestQueue::<_, u64>::bounded(service(1), capacity(1));
    let ticket = queue.submit(()).unwrap();
    let stop = receiver.try_recv().unwrap();
    assert!(stop.completion.begin_execution().unwrap());
    stop.completion.complete(Ok(10)).unwrap();
    assert!(matches!(
        ticket.try_poll().unwrap(),
        RequestPoll::Ready(Ok(10))
    ));
}

#[test]
fn wake_runs_outside_locks_and_unsubscription_has_no_state_effect() {
    let hub = Arc::new(EventHub::<u64, u64>::new(service(1), 0));
    let wakes = Arc::new(AtomicUsize::new(0));
    let weak = Arc::downgrade(&hub);
    let count = wakes.clone();
    let bootstrap = hub
        .snapshot_subscribe(
            capacity(1),
            Some(Arc::new(move || {
                let hub = weak.upgrade().unwrap();
                assert!(
                    hub.snapshot_subscribe(capacity(1), None).is_ok(),
                    "wake must not hold hub lock"
                );
                count.fetch_add(1, Ordering::SeqCst);
            })),
        )
        .unwrap();
    hub.publish(|s| {
        *s = 1;
        1
    })
    .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    drop(bootstrap);
    hub.publish(|s| {
        *s += 1;
        *s
    })
    .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    assert_eq!(
        hub.snapshot_subscribe(capacity(1), None).unwrap().snapshot,
        2
    );
}

#[test]
fn service_epochs_and_backend_scopes_disambiguate_equal_resource_names() {
    let workspace = minipi_domain::workspace::WorkspaceId::parse("ws-test").unwrap();
    let first = WorkspaceKey {
        backend: BackendId::parse("a").unwrap(),
        workspace: workspace.clone(),
    };
    let second = WorkspaceKey {
        backend: BackendId::parse("b").unwrap(),
        workspace,
    };
    assert_ne!(first, second);
    let (one, _receiver_one) = RequestQueue::<(), u64>::bounded(service(1), capacity(1));
    let (two, _receiver_two) = RequestQueue::<(), u64>::bounded(service(2), capacity(1));
    let one = one.submit(()).unwrap();
    let two = two.submit(()).unwrap();
    assert_eq!(one.id().sequence, two.id().sequence);
    assert_ne!(one.id(), two.id());
}

#[test]
fn closed_stream_drains_queued_events_then_reports_closed() {
    let hub = EventHub::<(), u64>::new(service(1), ());
    let bootstrap = hub.snapshot_subscribe(capacity(2), None).unwrap();
    hub.publish(|_| 1).unwrap();
    hub.close().unwrap();
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        SubscriptionPoll::Event(_)
    ));
    assert!(matches!(
        bootstrap.subscription.try_poll().unwrap(),
        SubscriptionPoll::Closed
    ));
    assert_eq!(
        hub.snapshot_subscribe(capacity(1), None)
            .err()
            .unwrap()
            .code,
        ErrorCode::Closed
    );
    assert_eq!(hub.publish(|_| 2).err().unwrap().code, ErrorCode::Closed);
}

#[test]
fn concurrent_bootstrap_cannot_lose_a_committed_update() {
    let hub = Arc::new(EventHub::<u64, u64>::new(service(1), 0));
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let publisher = hub.clone();
    let ready = barrier.clone();
    let worker = std::thread::spawn(move || {
        ready.wait();
        for n in 1..=100 {
            publisher
                .publish(|s| {
                    *s = n;
                    n
                })
                .unwrap();
        }
    });
    barrier.wait();
    let bootstrap = loop {
        match hub.snapshot_subscribe(capacity(101), None) {
            Ok(bootstrap) => break bootstrap,
            Err(error) if error.code == ErrorCode::Busy => std::thread::yield_now(),
            Err(error) => panic!("unexpected bootstrap error: {error}"),
        }
    };
    worker.join().unwrap();
    assert_eq!(bootstrap.snapshot, bootstrap.cursor.revision);
    let mut expected = bootstrap.snapshot + 1;
    while let SubscriptionPoll::Event(event) = bootstrap.subscription.try_poll().unwrap() {
        assert_eq!(event.value, expected);
        assert_eq!(event.cursor.revision, expected);
        expected += 1;
    }
    assert_eq!(expected, 101, "every post-barrier update must be delivered");
}

#[test]
fn authoritative_projection_keeps_history_and_queue_without_client_drafts() {
    use minipi_domain::session::event::SessionEvent;
    use minipi_domain::{ConversationSnapshot, ConversationState};
    let mut state = ConversationState::default();
    state.drafts.prompt = "private unsubmitted client text".into();
    // Drive the existing reducer, not a manufactured API backend state.
    state.apply(SessionEvent::ThinkingLevelChanged {
        level: "future-level".into(),
    });
    let snapshot = ConversationSnapshot::from(&state);
    assert_eq!(
        snapshot.current_thinking_level.as_deref(),
        Some("future-level")
    );
    assert_eq!(snapshot.timeline.len(), state.timeline.len());
    assert_eq!(state.drafts.prompt, "private unsubmitted client text");
    assert!(!format!("{snapshot:?}").contains("private unsubmitted client text"));
}

#[test]
fn desktop_policy_preserves_existing_deadlines() {
    let policy = LocalLifetimePolicy::desktop();
    assert_eq!(policy.idle_grace, Duration::from_secs(5));
    assert_eq!(policy.stop_timeout, Duration::from_millis(750));
    assert_eq!(policy.settings_deadline, Duration::from_secs(30));
    assert_eq!(policy.persistence_coalescing, Duration::from_millis(300));
    assert_eq!(policy.finalization_deadline, Duration::from_secs(2));
}

#[test]
fn exact_release_validation_rejects_old_lifetimes_generations_and_owners() {
    use minipi_api::identity::RuntimeLease;
    let current = RuntimeLease {
        service: service(2),
        session: SessionKey {
            workspace: WorkspaceKey {
                backend: service(2).backend,
                workspace: minipi_domain::workspace::WorkspaceId::parse("ws").unwrap(),
            },
            session: minipi_domain::SessionId::new("session"),
        },
        generation: 7,
    };
    assert!(current.validate_current(&current).is_ok());
    let mut stale = current.clone();
    stale.service.epoch = 1;
    assert_eq!(
        stale.validate_current(&current).unwrap_err().code,
        ErrorCode::StaleService
    );
    stale = current.clone();
    stale.generation = 6;
    assert_eq!(
        stale.validate_current(&current).unwrap_err().code,
        ErrorCode::StaleGeneration
    );
    stale = current.clone();
    stale.session.workspace.backend = BackendId::parse("other").unwrap();
    assert_eq!(
        stale.validate_current(&current).unwrap_err().code,
        ErrorCode::WrongBackend
    );
}
