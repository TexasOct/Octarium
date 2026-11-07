use std::{
    cell::Cell,
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::{EventHub, SubscriptionPoll};
use crate::{BackendId, ErrorCode, ServiceId, identity::EventCursor};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    installed_at: Option<EventCursor>,
    entries: Vec<&'static str>,
}

fn hub() -> EventHub<Snapshot, u8> {
    EventHub::new(
        ServiceId {
            backend: BackendId::parse("snapshot-replacement").unwrap(),
            epoch: 1,
        },
        Snapshot {
            installed_at: None,
            entries: vec!["old session"],
        },
    )
}

fn capacity(value: usize) -> NonZeroUsize {
    NonZeroUsize::new(value).unwrap()
}

#[test]
fn replacement_resyncs_queued_empty_and_lagged_readers_without_replaying_events() {
    let hub = Arc::new(hub());
    let queued = hub.snapshot_subscribe(capacity(4), None).unwrap();
    let lagged = hub.snapshot_subscribe(capacity(1), None).unwrap();
    for value in [1, 2] {
        hub.publish(|snapshot| {
            snapshot.entries.push("old event");
            value
        })
        .unwrap();
    }
    assert!(matches!(
        lagged.subscription.try_poll().unwrap(),
        SubscriptionPoll::ResyncRequired { cursor } if cursor.revision == 2
    ));
    let wakes = Arc::new(AtomicUsize::new(0));
    let weak = Arc::downgrade(&hub);
    let calls = wakes.clone();
    let empty = hub
        .snapshot_subscribe(
            capacity(4),
            Some(Arc::new(move || {
                let bootstrap = weak
                    .upgrade()
                    .unwrap()
                    .snapshot_subscribe(capacity(1), None)
                    .expect("wake can re-enter the unlocked hub");
                assert_eq!(bootstrap.snapshot.entries[0], "replacement session");
                assert_eq!(
                    bootstrap.snapshot.installed_at.as_ref().unwrap().service,
                    bootstrap.cursor.service
                );
                calls.fetch_add(1, Ordering::SeqCst);
            })),
        )
        .unwrap();
    assert!(matches!(
        empty.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
    let replacement = hub
        .replace_snapshot_and_require_resync(|cursor| Snapshot {
            installed_at: Some(cursor.clone()),
            entries: vec!["replacement session"],
        })
        .unwrap();
    assert_eq!(replacement.revision, 3);
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    for reader in [
        &queued.subscription,
        &lagged.subscription,
        &empty.subscription,
    ] {
        for _ in 0..2 {
            assert!(matches!(
                reader.try_poll().unwrap(),
                SubscriptionPoll::ResyncRequired { cursor } if cursor == replacement
            ));
        }
        assert!(reader.listener.lock().unwrap().queue.is_empty());
    }
    let fresh = hub.snapshot_subscribe(capacity(1), None).unwrap();
    assert_eq!(fresh.cursor, replacement);
    assert_eq!(fresh.snapshot.installed_at, Some(replacement));
    assert_eq!(fresh.snapshot.entries, vec!["replacement session"]);
    assert!(matches!(
        fresh.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
    let next = hub
        .publish(|snapshot| {
            snapshot.entries.push("new event");
            9
        })
        .unwrap();
    assert_eq!(next.revision, 4);
    assert!(matches!(
        fresh.subscription.try_poll().unwrap(),
        SubscriptionPoll::Event(event) if event.cursor == next && event.value == 9
    ));
    assert!(matches!(
        queued.subscription.try_poll().unwrap(),
        SubscriptionPoll::ResyncRequired { cursor } if cursor == next
    ));
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
}

#[test]
fn replacement_serializes_with_publication_and_atomic_bootstrap() {
    let hub = Arc::new(hub());
    let reader = hub.snapshot_subscribe(capacity(4), None).unwrap();
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let replacing = hub.clone();
    let replacement = std::thread::spawn(move || {
        replacing.replace_snapshot_and_require_resync(|cursor| {
            entered_tx.send(()).unwrap();
            release_rx.recv().unwrap();
            Snapshot {
                installed_at: Some(cursor.clone()),
                entries: vec!["replacement session"],
            }
        })
    });
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(
        hub.snapshot_subscribe(capacity(1), None),
        Err(error) if error.code == ErrorCode::Busy
    ));
    let (publishing_tx, publishing_rx) = mpsc::channel();
    let publishing = hub.clone();
    let publisher = std::thread::spawn(move || {
        publishing_tx.send(()).unwrap();
        publishing.publish(|snapshot| {
            snapshot.entries.push("later event");
            7
        })
    });
    publishing_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    release_tx.send(()).unwrap();
    let replaced = replacement.join().unwrap().unwrap();
    let published = publisher.join().unwrap().unwrap();
    assert_eq!(replaced.revision, 1);
    assert_eq!(published.revision, 2);
    assert!(matches!(
        reader.subscription.try_poll().unwrap(),
        SubscriptionPoll::ResyncRequired { cursor } if cursor == published
    ));
    let fresh = hub.snapshot_subscribe(capacity(1), None).unwrap();
    assert_eq!(fresh.cursor, published);
    assert_eq!(fresh.snapshot.installed_at, Some(replaced));
    assert_eq!(
        fresh.snapshot.entries,
        vec!["replacement session", "later event"]
    );
    assert!(matches!(
        fresh.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
}

#[test]
fn closed_or_exhausted_replacement_preserves_state_queues_and_builder() {
    for closed in [true, false] {
        let hub = hub();
        let reader = hub.snapshot_subscribe(capacity(2), None).unwrap();
        hub.publish(|snapshot| {
            snapshot.entries.push("retained event");
            4
        })
        .unwrap();
        if closed {
            hub.close().unwrap();
        } else {
            hub.inner.lock().unwrap().cursor.revision = u64::MAX;
        }
        let (before, cursor) = {
            let state = hub.inner.lock().unwrap();
            (state.snapshot.clone(), state.cursor.clone())
        };
        let built = Cell::new(false);
        let error = hub
            .replace_snapshot_and_require_resync(|_| {
                built.set(true);
                Snapshot {
                    installed_at: None,
                    entries: vec!["must not replace"],
                }
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Closed);
        assert_eq!(
            error.detail,
            if closed {
                "event service is closed"
            } else {
                "event revision exhausted"
            }
        );
        assert!(!built.get());
        let state = hub.inner.lock().unwrap();
        assert_eq!(state.snapshot, before);
        assert_eq!(state.cursor, cursor);
        drop(state);
        assert!(matches!(
            reader.subscription.try_poll().unwrap(),
            SubscriptionPoll::Event(event) if event.value == 4 && event.cursor.revision == 1
        ));
        assert!(matches!(
            (reader.subscription.try_poll().unwrap(), closed),
            (SubscriptionPoll::Closed, true) | (SubscriptionPoll::Empty, false)
        ));
    }
}

#[test]
fn deferred_source_notifications_allow_reentrant_bootstrap_after_commit() {
    for resync in [false, true] {
        let service = ServiceId {
            backend: BackendId::parse("deferred-source").unwrap(),
            epoch: 1,
        };
        let source = Arc::new(super::SubscriptionSource::new(EventCursor {
            service: service.clone(),
            revision: 0,
        }));
        let adapter_revision = Arc::new(std::sync::Mutex::new(0));
        let calls = Arc::new(AtomicUsize::new(0));
        let wake_source = source.clone();
        let wake_revision = adapter_revision.clone();
        let wake_calls = calls.clone();
        let reader = source
            .subscribe(
                capacity(4),
                Some(Arc::new(move || {
                    let revision = wake_revision
                        .try_lock()
                        .expect("wake must run outside the adapter commit lock");
                    assert_eq!(*revision, 1);
                    let fresh = wake_source
                        .subscribe(capacity(1), None)
                        .expect("wake can re-enter the event source");
                    assert!(matches!(fresh.try_poll().unwrap(), SubscriptionPoll::Empty));
                    wake_calls.fetch_add(1, Ordering::SeqCst);
                })),
            )
            .unwrap();
        let cursor = EventCursor {
            service,
            revision: 1,
        };
        let notifications = {
            let mut revision = adapter_revision.lock().unwrap();
            *revision = 1;
            let notifications = if resync {
                source.require_resync_deferred(cursor.clone()).unwrap()
            } else {
                source.publish_deferred(cursor.clone(), 7_u8).unwrap()
            };
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            match reader.try_poll().unwrap() {
                SubscriptionPoll::ResyncRequired { cursor: actual } if resync => {
                    assert_eq!(actual, cursor);
                }
                SubscriptionPoll::Event(event) if !resync => {
                    assert_eq!(event.cursor, cursor);
                    assert_eq!(event.value, 7);
                }
                other => panic!("expected committed data before notification, got {other:?}"),
            }
            notifications
        };
        notifications.notify();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn a_filtered_listener_never_lags_on_rejected_events() {
    let hub = hub();
    let subscription = hub.snapshot_subscribe(capacity(1), None).unwrap();
    subscription.subscription.set_filter(|value| *value == 7);
    for _ in 0..100 {
        hub.publish(|snapshot| {
            snapshot.entries.push("unrelated");
            1
        })
        .unwrap();
    }
    assert!(matches!(
        subscription.subscription.try_poll().unwrap(),
        SubscriptionPoll::Empty
    ));
    hub.publish(|snapshot| {
        snapshot.entries.push("wanted");
        7
    })
    .unwrap();
    assert!(matches!(
        subscription.subscription.try_poll().unwrap(),
        SubscriptionPoll::Event(event) if event.value == 7
    ));
}
