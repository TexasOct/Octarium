use super::*;

#[cfg(unix)]
#[test]
fn malformed_control_payloads_fail_closed_before_followup_eof() {
    use std::os::unix::net::UnixStream;

    use octarium_protocol::{Epoch, Limits, WireSchemaRange, encode_payload};
    use octarium_transport::{UnixTransport, accept_with};

    for kind in [
        FrameKind::Result,
        FrameKind::Event,
        FrameKind::Resync,
        FrameKind::Chunk,
    ] {
        let (client, server) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let (session, mut lane) = accept_with(
                UnixTransport::from_stream(server),
                ServerIdentity {
                    backend_id: "malformed-test".into(),
                    epoch: Epoch(1),
                },
                Limits::default(),
                WireSchemaRange::new(octarium_wire::MIN_WIRE_SCHEMA_VERSION, WIRE_SCHEMA_VERSION),
                |hello| hello.check(),
            )
            .unwrap();
            lane.send(&encode_payload(kind, ChannelId::CONTROL, b"{", &session.limits).unwrap())
                .unwrap();
            // EOF must not overwrite the preceding protocol failure.
        });
        let connection = Connection::open(
            UnixTransport::from_stream(client),
            &hello("malformed-test", "test"),
        )
        .unwrap();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (sender, receiver) = mpsc::channel();
        pending
            .lock_or_recover()
            .insert(RequestId::new("malformed-test", Epoch(1), 1), sender);
        let closed = Arc::new(Mutex::new(None));
        let invalidation = Arc::new(Mutex::new(None));
        let subscriptions = Arc::new(Mutex::new(HashMap::new()));
        let queue = Arc::new(SubscriptionQueue::new(1));
        subscriptions.lock_or_recover().insert(1, queue.clone());
        reader_loop(
            connection,
            pending,
            closed,
            invalidation.clone(),
            subscriptions,
            Arc::new(crate::ipc::pty::output::OutputScopes::default()),
            Arc::new(Mutex::new(heartbeat::Heartbeat::new(Instant::now()))),
        );
        server.join().unwrap();
        assert_eq!(
            invalidation.lock_or_recover().as_ref().unwrap().reason,
            InvalidationReason::Protocol,
            "{kind:?}"
        );
        assert!(matches!(
            receiver
                .recv_timeout(Duration::from_millis(100))
                .unwrap()
                .outcome,
            Outcome::Unknown { .. }
        ));
        assert!(matches!(queue.pop(), Some(SubscriptionFrame::Closed(_))));
    }
}
