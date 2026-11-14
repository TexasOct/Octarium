use super::*;

#[test]
fn sticky_hub_overflow_sends_one_barrier_and_releases_the_listener() {
    let hub = EventHub::<(), BackendEvent>::new(
        ServiceId {
            backend: BackendId::parse("test").expect("backend"),
            epoch: 1,
        },
        (),
    );
    let bootstrap = hub
        .snapshot_subscribe(NonZeroUsize::new(1).expect("capacity"), None)
        .expect("subscription");
    for _ in 0..2 {
        hub.publish(|_| BackendEvent::QueueRecoveriesChanged)
            .expect("publication");
    }

    let (sender, receiver) = mpsc::sync_channel(16);
    let writer = Writer {
        sender,
        channel: ChannelId::CONTROL,
        limits: Limits::default(),
        closed: Arc::new(AtomicBool::new(false)),
        shutdown: Arc::new(Mutex::new(None)),
        queued_bytes: Arc::new(AtomicUsize::new(0)),
        next_transfer: Arc::new(AtomicU64::new(1)),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (finished, completion) = mpsc::channel();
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
            );
            finished.send(()).expect("completion observer");
        })
    };

    let completed = completion.recv_timeout(Duration::from_secs(1)).is_ok();
    // Also clean up the old busy-loop implementation when this regression
    // fails, rather than abandoning a live worker thread in the test process.
    stop.store(true, Ordering::Release);
    poller.join().expect("poller");
    assert!(completed, "sticky overflow must end the obsolete poller");

    let frame = receiver.try_recv().expect("resync barrier");
    let (kind, bytes) = decoded(&frame);
    assert_eq!(kind, FrameKind::Resync);
    let barrier: WireResync = serde_json::from_slice(&bytes).expect("resync");
    assert_eq!(barrier.subscription, 9);
    assert_eq!(barrier.revision, 2);
    assert!(receiver.try_recv().is_err(), "exactly one barrier is sent");
    assert!(
        !writer.is_closed(),
        "the replacement uses this same connection"
    );
}
