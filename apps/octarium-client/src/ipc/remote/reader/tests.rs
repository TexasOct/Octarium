use super::*;

#[test]
fn history_fragments_require_a_contiguous_matching_reply() {
    let server = ServerIdentity {
        hostname: None,
        backend_id: "history-test".into(),
        epoch: octarium_protocol::Epoch(1),
    };
    let id = RequestId::new(&server.backend_id, server.epoch, 7);
    let (sender, receiver) = mpsc::channel();
    let pending = Mutex::new(HashMap::from([(
        id.clone(),
        PendingCall {
            sender,
            history: Some(Vec::new()),
        },
    )]));
    let send = |sequence, offset, bytes| {
        let mut payload = Vec::new();
        payload.extend_from_slice(&u64::to_le_bytes(sequence));
        payload.extend_from_slice(&u64::to_le_bytes(offset));
        payload.extend_from_slice(bytes);
        receive_history(&payload, &server, &pending)
    };
    assert_eq!(send(7, 0, b""), None, "empty stream");
    assert_eq!(send(8, 0, b"ignored"), Some(()), "unsolicited stream");
    assert_eq!(send(7, 1, b"out of order"), None);
    assert_eq!(send(7, 0, b"abc"), Some(()));
    assert_eq!(send(7, 0, b"duplicate"), None);
    assert!(matches!(
        receiver.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    assert_eq!(send(7, 3, b""), Some(()));
    assert!(matches!(receiver.try_recv(), Ok(Reply::History(bytes)) if bytes == b"abc"));
    assert!(!pending.lock_or_recover().contains_key(&id));
}

#[cfg(unix)]
#[test]
fn malformed_control_payloads_fail_closed_before_followup_eof() {
    use std::os::unix::net::UnixStream;

    use octarium_protocol::{Epoch, Limits, WireSchemaRange, encode_payload};
    use octarium_transport::{
        DuplexTransport, FrameLane, UnixTransport, accept_with, connect_with,
    };

    for kind in [
        FrameKind::Result,
        FrameKind::Event,
        FrameKind::Resync,
        FrameKind::Chunk,
        FrameKind::HistoryData,
    ] {
        let (client, server) = UnixStream::pair().unwrap();
        let server = thread::spawn(move || {
            let (session, mut lane) = accept_with(
                UnixTransport::from_stream(server),
                ServerIdentity {
                    hostname: None,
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
        let mut lane = UnixTransport::from_stream(client)
            .into_lane(Duration::from_secs(2))
            .unwrap();
        let (session, _) = connect_with(&mut lane, &hello("malformed-test", "test")).unwrap();
        let FrameLane { reader, cancel, .. } = lane;
        let server_identity = session.server.clone();
        let connection = Connection::from_parts(reader, session);
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (sender, receiver) = mpsc::channel();
        pending.lock_or_recover().insert(
            RequestId::new("malformed-test", Epoch(1), 1),
            PendingCall {
                sender,
                history: None,
            },
        );
        let closed = Arc::new(Mutex::new(None));
        let invalidation = Arc::new(Mutex::new(None));
        let subscriptions = Arc::new(Mutex::new(HashMap::new()));
        let queue = Arc::new(SubscriptionQueue::new(1));
        subscriptions.lock_or_recover().insert(1, queue.clone());
        reader_loop(
            connection,
            ReaderState {
                pending,
                server: server_identity,
                closed,
                invalidation: invalidation.clone(),
                subscriptions,
                outputs: Arc::new(crate::ipc::pty::output::OutputScopes::default()),
                heartbeat: Arc::new(Mutex::new(heartbeat::Heartbeat::new(Instant::now()))),
                cancel: Arc::new(Mutex::new(cancel)),
            },
        );
        server.join().unwrap();
        assert_eq!(
            invalidation.lock_or_recover().as_ref().unwrap().reason,
            InvalidationReason::Protocol,
            "{kind:?}"
        );
        assert!(matches!(
            receiver.recv_timeout(Duration::from_millis(100)).unwrap(),
            Reply::Result(OperationResult {
                outcome: Outcome::Unknown { .. },
                ..
            })
        ));
        assert!(matches!(queue.pop(), Some(SubscriptionFrame::Closed(_))));
    }
}
