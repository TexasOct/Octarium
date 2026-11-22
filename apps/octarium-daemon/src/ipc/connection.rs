//! One connected client.
//!
//! Reads run on the connection thread; admitted operations run on the daemon
//! executor and writes are serialized through a dedicated writer thread, so
//! responses stay interleaved correctly without blocking the reader.
//!
//! Protocol phases live next to each other: `serve` owns the read/route loop,
//! `subscription` owns polling and resync barriers, `upload` owns chunk
//! reassembly, and `writer` owns everything that reaches the transport.
use std::sync::atomic::{AtomicU64, AtomicUsize};

mod files_tree;
mod member_summaries;
mod serve;
mod session_detail;
mod subscription;
mod subscription_patch;
mod upload;
mod writer;

pub use serve::serve;

/// Distinguishes connections that both number their requests from one.
static NEXT_ORIGIN: AtomicU64 = AtomicU64::new(1);
/// Concurrent duplicate waiters across this daemon.
const MAX_ATTACH_WAITERS: usize = 64;
static ATTACH_WAITERS: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
mod tests {
    mod payload;
    mod resync;
    mod writer;

    use std::{
        num::NonZeroUsize,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
            mpsc::{self, RecvTimeoutError},
        },
        thread,
        time::{Duration, Instant},
    };

    use octarium_api::{
        BackendId, ServiceId,
        events::{BackendEvent, EventHub},
    };
    use octarium_protocol::{ChannelId, FrameHeader, FrameKind, HEADER_BYTES, Limits};
    use octarium_wire::{
        ids::WireWorkspaceKey,
        lifecycle::{WireResync, WireSubscriptionEvent, WireSubscriptionResource},
    };

    use super::{
        subscription::{diagnostic_requested, poll_subscription},
        writer::{PriorityFrames, Writer},
    };

    fn decoded(bytes: &[u8]) -> (FrameKind, Vec<u8>) {
        let header = FrameHeader::decode(&bytes[..HEADER_BYTES]).expect("a frame header");
        (header.kind, bytes[HEADER_BYTES..].to_vec())
    }

    #[test]
    fn a_full_writer_queue_requires_a_fresh_subscription_after_the_resync_barrier() {
        let hub = EventHub::<(), BackendEvent>::new(
            ServiceId {
                backend: BackendId::parse("test").expect("a backend identity"),
                epoch: 1,
            },
            (),
        );
        let bootstrap = hub
            .snapshot_subscribe(NonZeroUsize::new(64).expect("a queue capacity"), None)
            .expect("a subscription");
        for _ in 0..3 {
            hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
                .expect("a published event");
        }

        let (sender, receiver) = mpsc::sync_channel(1);
        let writer = Writer {
            sender,
            priority: Arc::new(PriorityFrames::default()),
            channel: ChannelId::CONTROL,
            limits: Limits::default(),
            closed: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(Mutex::new(None)),
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            next_transfer: Arc::new(AtomicU64::new(1)),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let poller = {
            let writer = writer.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                poll_subscription(
                    bootstrap.subscription,
                    9,
                    WireWorkspaceKey {
                        backend: "test".into(),
                        workspace: "test".into(),
                    },
                    stop,
                    writer,
                    Limits::default(),
                    vec![WireSubscriptionResource::QueueRecoveries],
                )
            })
        };

        // Keep the queue full while the poller catches up, then publish more
        // events so the overflow (and not a scheduling accident) forces lag.
        thread::sleep(Duration::from_millis(20));
        for _ in 0..10 {
            hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
                .expect("a published event");
        }
        thread::sleep(Duration::from_millis(20));

        let mut last_seen = 0_u64;
        let resync = loop {
            let bytes = receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("the resync barrier after the full queue");
            let (kind, payload) = decoded(&bytes);
            match kind {
                FrameKind::Event => {
                    let event: WireSubscriptionEvent =
                        serde_json::from_slice(&payload).expect("a subscription event");
                    assert!(
                        event.revision > last_seen,
                        "subscription events must stay monotonic"
                    );
                    last_seen = event.revision;
                }
                FrameKind::Resync => {
                    let resync: WireResync =
                        serde_json::from_slice(&payload).expect("a resync barrier");
                    break resync;
                }
                other => panic!("unexpected frame {other:?} before the resync barrier"),
            }
        };
        assert_eq!(resync.subscription, 9);
        assert_eq!(
            resync.revision, last_seen,
            "the barrier must name every event already delivered"
        );

        // Delivery loss now retires the old delta stream. It must not emit
        // updates against a baseline that the client never received.
        let deadline = Instant::now() + Duration::from_secs(1);
        while !poller.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        let retired = poller.is_finished();
        stop.store(true, Ordering::Release);
        poller.join().expect("the subscription poller");
        assert!(retired, "a resync barrier retires the old subscription");
        hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
            .expect("an event after old subscription retirement");
        assert!(
            receiver.try_recv().is_err(),
            "no stale-stream event after resync"
        );

        // A fresh atomic snapshot/subscription restores delivery on the same
        // healthy lane, with a new subscription id and baseline.
        let fresh = hub
            .snapshot_subscribe(NonZeroUsize::new(64).unwrap(), None)
            .expect("a replacement subscription");
        let fresh_revision = fresh.cursor.revision;
        let stop = Arc::new(AtomicBool::new(false));
        let poller = {
            let writer = writer.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                poll_subscription(
                    fresh.subscription,
                    10,
                    WireWorkspaceKey {
                        backend: "test".into(),
                        workspace: "test".into(),
                    },
                    stop,
                    writer,
                    Limits::default(),
                    vec![WireSubscriptionResource::QueueRecoveries],
                )
            })
        };
        hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
            .expect("the replacement stream event");
        let bytes = receiver.recv_timeout(Duration::from_secs(1));
        stop.store(true, Ordering::Release);
        poller.join().expect("the replacement poller");
        let (kind, payload) = decoded(&bytes.expect("the replacement stream delivery"));
        assert_eq!(kind, FrameKind::Event);
        let event: WireSubscriptionEvent = serde_json::from_slice(&payload).unwrap();
        assert_eq!(event.subscription, 10);
        assert!(event.revision > fresh_revision && event.revision > resync.revision);
        assert!(
            !writer.is_closed(),
            "resnapshot does not close a healthy lane"
        );
        assert!(matches!(
            receiver.recv_timeout(Duration::from_millis(10)),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected)
        ));
    }

    #[test]
    fn subscription_busy_is_retried_as_backpressure_not_terminal_loss() {
        let hub = EventHub::<(), BackendEvent>::new(
            ServiceId {
                backend: BackendId::parse("test").expect("a backend identity"),
                epoch: 1,
            },
            (),
        );
        let bootstrap = hub
            .snapshot_subscribe(NonZeroUsize::new(64).expect("a queue capacity"), None)
            .expect("a subscription");
        let (sender, receiver) = mpsc::sync_channel(1);
        let writer = Writer {
            sender,
            priority: Arc::new(PriorityFrames::default()),
            channel: ChannelId::CONTROL,
            limits: Limits::default(),
            closed: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(Mutex::new(None)),
            queued_bytes: Arc::new(AtomicUsize::new(0)),
            next_transfer: Arc::new(AtomicU64::new(1)),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let poller = {
            let writer = writer.clone();
            let stop = stop.clone();
            thread::spawn(move || {
                poll_subscription(
                    bootstrap.subscription,
                    9,
                    WireWorkspaceKey {
                        backend: "test".into(),
                        workspace: "test".into(),
                    },
                    stop,
                    writer,
                    Limits::default(),
                    vec![WireSubscriptionResource::QueueRecoveries],
                )
            })
        };

        let (entered, entered_reader) = mpsc::channel();
        let (release, release_reader) = mpsc::channel();
        let publisher = thread::spawn(move || {
            hub.publish(|_| {
                entered.send(()).expect("the publisher entered");
                release_reader.recv().expect("the publisher release");
                BackendEvent::QueueRecoveriesChanged
            })
        });
        entered_reader
            .recv_timeout(Duration::from_secs(1))
            .expect("the publisher holds the hub lock");
        // The subscription's observation lock reports Busy while the publisher
        // holds the hub. A healthy poller must retry rather than announce loss.
        thread::sleep(Duration::from_millis(250));
        release.send(()).expect("release the publisher");
        publisher
            .join()
            .expect("the publisher")
            .expect("the published event");

        let decoded = loop {
            let bytes = receiver
                .recv_timeout(Duration::from_secs(1))
                .expect("the event after observation contention");
            let frame = decoded(&bytes);
            if matches!(frame.0, FrameKind::Event) {
                break frame;
            }
        };
        let event: WireSubscriptionEvent =
            serde_json::from_slice(&decoded.1).expect("the delivered subscription event");
        assert_eq!(event.subscription, 9);
        assert_eq!(event.revision, 1);

        stop.store(true, Ordering::Release);
        poller.join().expect("the subscription poller");
    }

    #[test]
    fn a_diagnostic_reaches_only_subscriptions_whose_scope_contains_its_resource() {
        let workspace = octarium_wire::ids::WireWorkspaceKey {
            backend: "test".into(),
            workspace: "workspace".into(),
        };
        let other_workspace = octarium_wire::ids::WireWorkspaceKey {
            backend: "test".into(),
            workspace: "other".into(),
        };
        let session = octarium_wire::ids::WireSessionKey {
            workspace: workspace.clone(),
            session: "session".into(),
        };
        let other_session = octarium_wire::ids::WireSessionKey {
            workspace: other_workspace.clone(),
            session: "other".into(),
        };
        let file = octarium_wire::ids::WireFileKey {
            workspace: workspace.clone(),
            file: octarium_wire::ids::WireWorkspaceFileId::new("notes.txt").expect("a file id"),
        };
        let other_file = octarium_wire::ids::WireFileKey {
            workspace: other_workspace.clone(),
            file: octarium_wire::ids::WireWorkspaceFileId::new("notes.txt").expect("a file id"),
        };

        let workspace_sub = [WireSubscriptionResource::Workspace(workspace.clone())];
        let session_sub = [WireSubscriptionResource::Session(session.clone())];
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::ids::WireResourceKey::Workspace {
                workspace: workspace.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &session_sub,
            &octarium_wire::ids::WireResourceKey::Workspace {
                workspace: workspace.clone(),
            }
        ));
        assert!(!diagnostic_requested(
            &session_sub,
            &octarium_wire::ids::WireResourceKey::Workspace {
                workspace: other_workspace.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &session_sub,
            &octarium_wire::ids::WireResourceKey::Session {
                session: session.clone(),
            }
        ));
        assert!(!diagnostic_requested(
            &workspace_sub,
            &octarium_wire::ids::WireResourceKey::Session {
                session: other_session.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::ids::WireResourceKey::File { file: file.clone() }
        ));
        assert!(!diagnostic_requested(
            &workspace_sub,
            &octarium_wire::ids::WireResourceKey::File {
                file: other_file.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::ids::WireResourceKey::Backend {
                backend: octarium_wire::ids::WireBackendId {
                    value: "test".into(),
                },
            }
        ));
    }
}
