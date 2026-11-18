//! End-to-end checks that subscription lifecycle records stay behind the
//! delivery decisions they describe.
use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use octarium_api::{
    BackendId, ServiceId, WorkspaceKey,
    events::{BackendEvent, EventHub},
};
use octarium_domain::workspace::WorkspaceId;
use octarium_logging::{LoggingGuard, LoggingOptions};
use octarium_protocol::{ChannelId, FrameHeader, FrameKind, HEADER_BYTES, Limits};
use octarium_wire::lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionResource};
use serde_json::Value;

use super::{
    super::{
        subscription_patch::SubscriptionPatchState,
        writer::{CloseReason, PongQueue, Writer},
    },
    poll_subscription_updates, resync_or_close,
};
use crate::logging::subscription::{ResyncReason, SubscriptionLog};

fn start(directory: &Path) -> LoggingGuard {
    octarium_logging::start(
        LoggingOptions::new()
            .with_directory(directory)
            .unwrap()
            .with_stderr(false)
            .with_filter("octarium=debug")
            .unwrap(),
    )
    .unwrap()
}

fn records(directory: &Path, event: &str) -> Vec<Value> {
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    paths.sort();
    let mut records = Vec::new();
    for path in paths {
        let json = std::fs::read_to_string(path).unwrap();
        records.extend(
            json.lines()
                .map(|line| serde_json::from_str::<Value>(line).unwrap())
                .filter(|record| record["event"] == event),
        );
    }
    records
}

fn service() -> ServiceId {
    ServiceId {
        backend: BackendId::parse("test").unwrap(),
        epoch: 1,
    }
}

fn workspace() -> WorkspaceKey {
    WorkspaceKey {
        backend: BackendId::parse("test").unwrap(),
        workspace: WorkspaceId::parse("test").unwrap(),
    }
}

fn writer(sender: mpsc::SyncSender<Vec<u8>>) -> Writer {
    Writer {
        sender,
        pongs: Arc::new(PongQueue::new()),
        channel: ChannelId::CONTROL,
        limits: Limits::default(),
        closed: Arc::new(AtomicBool::new(false)),
        shutdown: Arc::new(Mutex::new(None)),
        queued_bytes: Arc::new(AtomicUsize::new(0)),
        next_transfer: Arc::new(AtomicU64::new(1)),
    }
}

fn decoded(bytes: &[u8]) -> (FrameKind, Vec<u8>) {
    let header = FrameHeader::decode(&bytes[..HEADER_BYTES]).expect("a frame header");
    (header.kind, bytes[HEADER_BYTES..].to_vec())
}

#[test]
fn hub_lag_logs_one_barrier_without_masking_the_resync() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let service = service();
    let workspace = workspace();
    let hub = EventHub::<(), BackendEvent>::new(service.clone(), ());
    let bootstrap = hub
        .snapshot_subscribe(NonZeroUsize::new(1).expect("capacity"), None)
        .expect("subscription");
    for _ in 0..2 {
        hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
            .expect("publication");
    }

    let (sender, receiver) = mpsc::sync_channel(16);
    let writer = writer(sender);
    let stop = Arc::new(AtomicBool::new(false));
    let observer = SubscriptionLog::new(Some(logger.clone()), &service, &workspace, 33, 9);
    let (finished, completion) = mpsc::channel();
    let poller = {
        let writer = writer.clone();
        let stop = stop.clone();
        thread::spawn(move || {
            poll_subscription_updates(
                bootstrap.subscription,
                9,
                observer,
                stop,
                writer,
                Limits::default(),
                vec![WireSubscriptionResource::QueueRecoveries],
                SubscriptionPatchState::default(),
            );
            finished.send(()).expect("completion observer");
        })
    };

    let frame = receiver
        .recv_timeout(Duration::from_secs(1))
        .expect("a resync barrier");
    let completed = completion.recv_timeout(Duration::from_secs(1)).is_ok();
    stop.store(true, Ordering::Release);
    poller.join().expect("poller");
    assert!(completed, "hub lag must end the obsolete poller");
    assert!(receiver.try_recv().is_err(), "exactly one barrier is sent");
    assert!(!writer.is_closed(), "the same lane accepts a replacement");

    let (kind, bytes) = decoded(&frame);
    assert_eq!(kind, FrameKind::Resync);
    let barrier: WireResync = serde_json::from_slice(&bytes).expect("resync");
    assert_eq!(barrier.subscription, 9);
    assert_eq!(barrier.revision, 2);
    assert_eq!(
        barrier.reason,
        "the daemon subscription lagged; caller must resnapshot"
    );

    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let requested = records(&directory, "daemon.subscription.resync.requested");
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0]["level"], "WARN");
    assert_eq!(requested[0]["fields"]["reason"], "hub_lagged");
    assert_eq!(requested[0]["fields"]["revision"], 2);
    let delivered = records(&directory, "daemon.subscription.resync.delivered");
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0]["level"], "INFO");
    assert_eq!(delivered[0]["fields"]["reason"], "hub_lagged");
    assert!(records(&directory, "daemon.subscription.resync.failed").is_empty());
    assert!(records(&directory, "daemon.subscription.resync.cancelled").is_empty());
    assert!(records(&directory, "daemon.subscription.snapshot_failed").is_empty());
}

#[test]
fn cancelled_resync_is_debug_and_does_not_close_the_lane() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let (sender, _receiver) = mpsc::sync_channel(1);
    let writer = writer(sender);
    let observer = SubscriptionLog::new(Some(logger.clone()), &service(), &workspace(), 33, 9);
    let stop = AtomicBool::new(true);

    resync_or_close(
        &writer,
        9,
        2,
        ResyncReason::PollFailed,
        "the subscription cannot be read: test",
        &stop,
        &observer,
    );

    assert!(!writer.is_closed());
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let requested = records(&directory, "daemon.subscription.resync.requested");
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0]["fields"]["reason"], "poll_failed");
    let cancelled = records(&directory, "daemon.subscription.resync.cancelled");
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0]["level"], "DEBUG");
    assert_eq!(cancelled[0]["fields"]["reason"], "poll_failed");
    assert!(records(&directory, "daemon.subscription.resync.delivered").is_empty());
    assert!(records(&directory, "daemon.subscription.resync.failed").is_empty());
}

#[test]
fn undeliverable_resync_logs_error_before_owning_the_close() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let (sender, _receiver) = mpsc::sync_channel(1);
    let writer = writer(sender);
    writer.close(CloseReason::WriteTransport);
    let observer = SubscriptionLog::new(Some(logger.clone()), &service(), &workspace(), 33, 9);
    let stop = AtomicBool::new(false);

    resync_or_close(
        &writer,
        9,
        2,
        ResyncReason::DeliveryLost,
        "subscription delivery lost; caller must resnapshot",
        &stop,
        &observer,
    );

    assert!(writer.is_closed());
    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let requested = records(&directory, "daemon.subscription.resync.requested");
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0]["fields"]["reason"], "delivery_lost");
    let failed = records(&directory, "daemon.subscription.resync.failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0]["level"], "ERROR");
    assert_eq!(failed[0]["fields"]["reason"], "delivery_lost");
    assert!(records(&directory, "daemon.subscription.resync.delivered").is_empty());
    assert!(records(&directory, "daemon.subscription.resync.cancelled").is_empty());
}

#[test]
fn delivered_update_is_logged_without_a_resync() {
    let root = tempfile::tempdir().unwrap();
    let guard = start(root.path());
    let logger = guard.logger().clone();
    let directory = logger.directory().expect("file logger").to_owned();
    let service = service();
    let workspace = workspace();
    let hub = EventHub::<(), BackendEvent>::new(service.clone(), ());
    let bootstrap = hub
        .snapshot_subscribe(NonZeroUsize::new(8).expect("capacity"), None)
        .expect("subscription");
    hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
        .expect("publication");

    let (sender, receiver) = mpsc::sync_channel(16);
    let writer = writer(sender);
    let stop = Arc::new(AtomicBool::new(false));
    let observer = SubscriptionLog::new(Some(logger.clone()), &service, &workspace, 33, 9);
    let poller = {
        let writer = writer.clone();
        let stop = stop.clone();
        thread::spawn(move || {
            poll_subscription_updates(
                bootstrap.subscription,
                9,
                observer,
                stop,
                writer,
                Limits::default(),
                vec![WireSubscriptionResource::QueueRecoveries],
                SubscriptionPatchState::default(),
            );
        })
    };

    let frame = receiver
        .recv_timeout(Duration::from_secs(1))
        .expect("an event frame");
    stop.store(true, Ordering::Release);
    poller.join().expect("poller");
    let (kind, bytes) = decoded(&frame);
    assert_eq!(kind, FrameKind::Event);
    let event: WireSubscriptionEvent = serde_json::from_slice(&bytes).expect("event");
    assert_eq!(event.subscription, 9);
    assert_eq!(event.revision, 1);
    assert!(matches!(
        event.event,
        octarium_wire::lifecycle::WireSubscriptionEventBody::QueueRecoveriesChanged
    ));

    assert_eq!(logger.health().invalid_fields(), 0);
    assert!(guard.shutdown(Duration::from_secs(2)).is_completed());
    let updates = records(&directory, "daemon.subscription.update.delivered");
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0]["level"], "DEBUG");
    assert_eq!(updates[0]["fields"]["updates"], 1);
    assert_eq!(updates[0]["fields"]["revision"], 1);
    assert_eq!(updates[0]["fields"]["kind"], "queue_recoveries");
    assert!(records(&directory, "daemon.subscription.snapshot_failed").is_empty());
    assert!(records(&directory, "daemon.subscription.resync.requested").is_empty());
}
