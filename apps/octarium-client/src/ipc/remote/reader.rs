//! Reader dispatch, stream demultiplexing and lane invalidation.
use super::*;

fn deliver_result(
    result: OperationResult,
    pending: &Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
) {
    if let Some(sender) = pending.lock_or_recover().remove(&result.id) {
        let _ = sender.send(result);
    }
}

fn deliver_event(
    event: WireSubscriptionEvent,
    subscriptions: &Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
) {
    if let Some(queue) = subscriptions.lock_or_recover().get(&event.subscription) {
        queue.push(SubscriptionFrame::Event(event));
    }
}

fn fail_chunked_target(
    target: &ChunkTarget,
    detail: String,
    pending: &Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
    subscriptions: &Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
) {
    match target {
        ChunkTarget::Result(id) => {
            if let Some(sender) = pending.lock_or_recover().remove(id) {
                let _ = sender.send(OperationResult::new(id.clone(), Outcome::unknown(detail)));
            }
        }
        ChunkTarget::Request(id) => {
            eprintln!("discarding an abandoned request upload {}", id.sequence);
        }
        ChunkTarget::Event(subscription) => {
            if let Some(queue) = subscriptions.lock_or_recover().get(subscription) {
                queue.push(SubscriptionFrame::Resync(WireResync {
                    subscription: *subscription,
                    revision: 0,
                    reason: detail,
                }));
            }
        }
    }
}

pub(super) fn invalidation_reason(error: &ConnectionError) -> InvalidationReason {
    match error {
        ConnectionError::Transport(TransportError::Closed) => InvalidationReason::EndOfStream,
        ConnectionError::Protocol(_) | ConnectionError::UnexpectedFrame { .. } => {
            InvalidationReason::Protocol
        }
        ConnectionError::Transport(_) => InvalidationReason::Transport,
    }
}

pub(super) fn reader_loop(
    mut connection: Connection,
    pending: Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
    closed: Arc<Mutex<Option<String>>>,
    invalidation: Arc<Mutex<Option<Invalidation>>>,
    subscriptions: Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
    outputs: Arc<super::super::pty::output::OutputScopes>,
) {
    let mut chunks =
        ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, connection.limits());
    loop {
        for target in chunks.expire(Instant::now()) {
            fail_chunked_target(
                &target,
                "chunked object exceeded its reassembly deadline".to_owned(),
                &pending,
                &subscriptions,
            );
        }
        match connection.receive_timeout(Duration::from_millis(200)) {
            Ok((header, payload)) => match header.kind {
                FrameKind::Result => match deserialize::<OperationResult>(&payload) {
                    Ok(result) => deliver_result(result, &pending),
                    Err(error) => eprintln!("discarding an unreadable result: {error}"),
                },
                FrameKind::Chunk => match deserialize::<ChunkFrame>(&payload) {
                    Ok(frame) => {
                        let target = frame.target.clone();
                        match chunks.push(frame, Instant::now()) {
                            Ok(Some(done)) => match done.target {
                                ChunkTarget::Result(_) => {
                                    match deserialize::<OperationResult>(&done.bytes) {
                                        Ok(result) => deliver_result(result, &pending),
                                        Err(error) => fail_chunked_target(
                                            &done.target,
                                            format!("chunked result could not be decoded: {error}"),
                                            &pending,
                                            &subscriptions,
                                        ),
                                    }
                                }
                                ChunkTarget::Request(id) => {
                                    eprintln!(
                                        "discarding an unsolicited request upload {}",
                                        id.sequence
                                    );
                                }
                                ChunkTarget::Event(_) => {
                                    match deserialize::<WireSubscriptionEvent>(&done.bytes) {
                                        Ok(event) => deliver_event(event, &subscriptions),
                                        Err(error) => fail_chunked_target(
                                            &done.target,
                                            format!("chunked event could not be decoded: {error}"),
                                            &pending,
                                            &subscriptions,
                                        ),
                                    }
                                }
                            },
                            Ok(None) => {}
                            Err(error) => fail_chunked_target(
                                &target,
                                format!("chunked object was rejected: {error}"),
                                &pending,
                                &subscriptions,
                            ),
                        }
                    }
                    Err(error) => eprintln!("discarding an unreadable chunk: {error}"),
                },
                FrameKind::Event => match deserialize::<WireSubscriptionEvent>(&payload) {
                    Ok(event) => deliver_event(event, &subscriptions),
                    Err(error) => eprintln!("discarding an unreadable event: {error}"),
                },
                FrameKind::Resync => match deserialize::<WireResync>(&payload) {
                    Ok(resync) => {
                        if let Some(queue) =
                            subscriptions.lock_or_recover().get(&resync.subscription)
                        {
                            queue.push(SubscriptionFrame::Resync(resync));
                        }
                    }
                    Err(error) => eprintln!("discarding an unreadable resync: {error}"),
                },
                FrameKind::Pong => {}
                FrameKind::Snapshot => {
                    // Subscription snapshots arrive inside the subscribe reply.
                }
                kind => eprintln!("ignoring unexpected {kind:?} from the daemon"),
            },
            Err(ConnectionError::Transport(TransportError::Timeout)) => {
                continue;
            }
            Err(error) => {
                let reason = format!("the daemon connection ended: {error}");
                let invalidated = invalidation_reason(&error);
                outputs.revoke_all(&reason);
                *closed.lock_or_recover() = Some(reason.clone());
                *invalidation.lock_or_recover() = Some(Invalidation {
                    reason: invalidated,
                    detail: reason.clone(),
                });
                let waiters: Vec<_> = pending.lock_or_recover().drain().collect();
                for (id, sender) in waiters {
                    let _ = sender.send(OperationResult::new(id, Outcome::unknown(reason.clone())));
                }
                let queues: Vec<_> = subscriptions
                    .lock_or_recover()
                    .drain()
                    .map(|(_, queue)| queue)
                    .collect();
                for queue in queues {
                    queue.push(SubscriptionFrame::Closed(reason.clone()));
                }
                return;
            }
        }
    }
}
