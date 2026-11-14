use super::*;

fn event(revision: u64) -> SubscriptionFrame {
    SubscriptionFrame::Event(WireSubscriptionEvent {
        subscription: 1,
        revision,
        event: octarium_wire::WireSubscriptionEventBody::Diagnostic {
            resource: octarium_wire::WireResourceKey::Backend {
                backend: octarium_wire::WireBackendId {
                    value: "test".to_owned(),
                },
            },
            error: octarium_wire::WireBackendError::invalid(format!("revision {revision}")),
        },
    })
}

struct CapturedFrames(Arc<Mutex<Vec<Vec<u8>>>>);

impl Transport for CapturedFrames {
    fn send(&mut self, frame: &[u8]) -> Result<(), TransportError> {
        self.0
            .lock()
            .expect("captured frames mutex poisoned")
            .push(frame.to_vec());
        Ok(())
    }

    fn receive(&mut self) -> Result<Vec<u8>, TransportError> {
        Err(TransportError::Closed)
    }
}

#[test]
fn a_full_subscription_queue_emits_an_honest_resync_barrier_before_new_events() {
    let queue = SubscriptionQueue::new(1);
    for revision in 1..=MAX_SUBSCRIPTION_EVENTS as u64 {
        queue.push(event(revision));
    }
    queue.push(event(MAX_SUBSCRIPTION_EVENTS as u64 + 1));

    match queue.pop() {
        Some(SubscriptionFrame::Resync(resync)) => {
            assert_eq!(resync.revision, MAX_SUBSCRIPTION_EVENTS as u64 + 1);
            assert_ne!(resync.revision, 0);
        }
        other => panic!("expected the overflow resync barrier, got {other:?}"),
    }
    queue.push(event(MAX_SUBSCRIPTION_EVENTS as u64 + 2));
    match queue.pop() {
        Some(SubscriptionFrame::Event(event)) => {
            assert_eq!(event.revision, MAX_SUBSCRIPTION_EVENTS as u64 + 2);
        }
        other => panic!("expected the event after the barrier, got {other:?}"),
    }
    assert!(queue.pop().is_none(), "obsolete events must be discarded");
}

#[test]
fn a_server_resync_discards_obsolete_queued_events() {
    let queue = SubscriptionQueue::new(1);
    queue.push(event(2));
    queue.push(SubscriptionFrame::Resync(WireResync {
        subscription: 1,
        revision: 5,
        reason: "test barrier".to_owned(),
    }));
    queue.push(event(5));
    queue.push(event(6));

    match queue.pop() {
        Some(SubscriptionFrame::Resync(resync)) => assert_eq!(resync.revision, 5),
        other => panic!("expected the resync barrier, got {other:?}"),
    }
    match queue.pop() {
        Some(SubscriptionFrame::Event(event)) => assert_eq!(event.revision, 6),
        other => panic!("expected only the event after the barrier, got {other:?}"),
    }
    assert!(queue.pop().is_none());
}

#[test]
fn an_oversized_request_round_trips_through_chunk_frames() {
    let limits = octarium_protocol::Limits::default();
    let request = OperationRequest::new(
        RequestId::new("backend", octarium_protocol::Epoch(1), 7),
        OperationName::new(octarium_wire::OPERATION_QUERY).expect("a valid operation"),
    )
    .with_arguments(serde_json::json!({ "text": "x".repeat(1_100_000) }));
    let frames = request_frames(&request, &limits).expect("the chunked request frames");
    assert!(frames.len() > 1, "the request must span several chunks");
    let mut assembler =
        octarium_protocol::ChunkAssembler::new(1, octarium_protocol::CHUNK_REASSEMBLY_TIMEOUT);
    let mut reassembled = None;
    for frame in frames {
        let (header, payload) =
            octarium_protocol::decode_payload(&frame, &limits).expect("a chunk frame");
        assert_eq!(header.kind, FrameKind::Chunk);
        let chunk: octarium_protocol::ChunkFrame =
            octarium_protocol::deserialize(payload).expect("a chunk payload");
        assert_eq!(chunk.target, ChunkTarget::Request(request.id.clone()));
        if let Some(done) = assembler
            .push(chunk, std::time::Instant::now())
            .expect("a valid chunk")
        {
            reassembled = Some(done.bytes);
        }
    }
    let bytes = reassembled.expect("the completed upload");
    let decoded: OperationRequest =
        octarium_protocol::deserialize(&bytes).expect("the reassembled request");
    assert_eq!(decoded, request);
}

#[test]
fn request_chunking_respects_a_smaller_negotiated_object_limit() {
    let limits = octarium_protocol::Limits {
        max_chunked_bytes: 1 << 20,
        ..Default::default()
    };
    let request = OperationRequest::new(
        RequestId::new("backend", octarium_protocol::Epoch(1), 7),
        OperationName::new(octarium_wire::OPERATION_QUERY).expect("a valid operation"),
    )
    .with_arguments(serde_json::json!({ "text": "x".repeat(1_100_000) }));
    assert!(matches!(
        request_frames(&request, &limits),
        Err(RemoteError::Oversized { limit }) if limit == 1 << 20
    ));
}

#[test]
fn send_without_wait_chunks_a_large_supported_request() {
    let frames = Arc::new(Mutex::new(Vec::new()));
    let session = octarium_transport::Session {
        server: ServerIdentity {
            backend_id: "capture".to_owned(),
            epoch: octarium_protocol::Epoch(1),
        },
        limits: octarium_protocol::Limits::default(),
        wire_schema: octarium_wire::WIRE_SCHEMA_VERSION,
    };
    let client = RemoteClient {
        writer: Mutex::new(Box::new(CapturedFrames(frames.clone()))),
        output_connector: None,
        output_sequence: Mutex::new(0),
        output_scopes: Arc::new(super::super::pty::output::OutputScopes::default()),
        session,
        next_sequence: AtomicU64::new(0),
        next_subscription: AtomicU64::new(0),
        pending: Arc::new(Mutex::new(HashMap::new())),
        closed: Arc::new(Mutex::new(None)),
        invalidation: Arc::new(Mutex::new(None)),
        subscriptions: Arc::new(Mutex::new(HashMap::new())),
    };
    let text = "x".repeat(1_100_000);
    client
        .send_without_wait(
            octarium_wire::OPERATION_QUERY,
            serde_json::json!({ "text": text.clone() }),
        )
        .expect("the supported large send entry");

    let frames = frames.lock().expect("captured frames mutex poisoned");
    assert!(frames.len() > 1, "the request must span several chunks");
    let mut assembler =
        octarium_protocol::ChunkAssembler::new(1, octarium_protocol::CHUNK_REASSEMBLY_TIMEOUT);
    let mut reassembled = None;
    for frame in frames.iter() {
        let (header, payload) =
            octarium_protocol::decode_payload(frame, &octarium_protocol::Limits::default())
                .expect("a chunk frame");
        assert_eq!(header.kind, FrameKind::Chunk);
        let chunk: ChunkFrame = deserialize(payload).expect("a chunk payload");
        assert!(matches!(chunk.target, ChunkTarget::Request(_)));
        if let Some(done) = assembler
            .push(chunk, Instant::now())
            .expect("a valid chunk")
        {
            reassembled = Some(done.bytes);
        }
    }
    let request: OperationRequest =
        deserialize(&reassembled.expect("the completed send_without_wait upload"))
            .expect("the reassembled request");
    assert_eq!(request.name.as_str(), octarium_wire::OPERATION_QUERY);
    assert_eq!(
        request.arguments["text"].as_str().expect("the echoed text"),
        text
    );
}

#[test]
fn unknown_wire_error_codes_are_protocol_incompatibility() {
    let error = operation_error(ErrorBody::new("future_error", "new daemon"));
    assert_eq!(error.code, ErrorCode::SynchronizationFailed);
    assert!(error.detail.contains("future_error"));
}

#[test]
fn connection_failures_classify_into_typed_invalidation_reasons() {
    use octarium_protocol::CodecError;

    assert_eq!(
        invalidation_reason(&ConnectionError::Transport(TransportError::Closed)),
        InvalidationReason::EndOfStream
    );
    assert_eq!(
        invalidation_reason(&ConnectionError::Protocol(CodecError::ShortHeader {
            received: 0
        })),
        InvalidationReason::Protocol
    );
    assert_eq!(
        invalidation_reason(&ConnectionError::UnexpectedFrame {
            expected: FrameKind::Result,
            received: FrameKind::Event,
        }),
        InvalidationReason::Protocol
    );
    assert_eq!(
        invalidation_reason(&ConnectionError::Transport(TransportError::Backpressure)),
        InvalidationReason::Transport
    );
    assert_eq!(InvalidationReason::StaleEpoch.as_str(), "stale-epoch");
}

#[test]
fn a_stale_epoch_wire_code_maps_to_the_typed_stale_service_error() {
    let error = operation_error(ErrorBody::new("stale_epoch", "restarted"));
    assert_eq!(error.code, ErrorCode::StaleService);
}
