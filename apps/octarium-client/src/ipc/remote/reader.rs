//! Reader dispatch, stream demultiplexing and lane invalidation.
use octarium_protocol::{FrameHeader, Limits};

use super::*;

#[cfg(test)]
mod tests;

fn deliver_result(result: OperationResult, pending: &Mutex<PendingCalls>) {
    if let Some(call) = pending.lock_or_recover().remove(&result.id) {
        let _ = call.sender.send(Reply::Result(result));
    }
}

fn receive_history(
    payload: &[u8],
    server: &ServerIdentity,
    pending: &Mutex<PendingCalls>,
) -> Option<()> {
    let fragment = HistoryData::decode(payload)?;
    let id = RequestId::new(&server.backend_id, server.epoch, fragment.sequence);
    let mut pending = pending.lock_or_recover();
    let Some(call) = pending.get_mut(&id) else {
        // The caller may have timed out during transfer.
        return Some(());
    };
    let bytes = call.history.as_mut()?;
    if bytes.len() as u64 != fragment.offset {
        return None;
    }
    if fragment.bytes.is_empty() {
        if bytes.is_empty() {
            return None;
        }
        let call = pending.remove(&id)?;
        let _ = call.sender.send(Reply::History(call.history?));
    } else {
        bytes.try_reserve(fragment.bytes.len()).ok()?;
        bytes.extend_from_slice(fragment.bytes);
    }
    Some(())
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
    pending: &Mutex<PendingCalls>,
    subscriptions: &Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
) {
    match target {
        ChunkTarget::Result(id) => {
            deliver_result(
                OperationResult::new(id.clone(), Outcome::unknown(detail)),
                pending,
            );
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

fn malformed_payload(kind: FrameKind) -> Invalidation {
    Invalidation {
        reason: InvalidationReason::Protocol,
        error_code: Some(ErrorCode::SynchronizationFailed),
        // Never include rejected payload bytes or decoder text here.
        detail: format!("the daemon sent an unreadable {kind:?} payload"),
    }
}

pub(super) struct ReaderState {
    pub pending: Arc<Mutex<PendingCalls>>,
    pub server: ServerIdentity,
    pub closed: Arc<Mutex<Option<String>>>,
    pub invalidation: Arc<Mutex<Option<Invalidation>>>,
    pub subscriptions: Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
    pub outputs: Arc<super::super::pty::output::OutputScopes>,
    pub heartbeat: Arc<Mutex<heartbeat::Heartbeat>>,
    pub cancel: Arc<Mutex<Box<dyn Transport>>>,
}

// At most four negotiated frames wait for decoding. The socket thread and
// decoder each own at most one more frame. Chunk assembly has its own budget.
const READ_AHEAD_FRAMES: usize = 4;
const READ_POLL: Duration = Duration::from_millis(200);

enum Incoming {
    Frame(FrameHeader, Vec<u8>, Instant),
    End(ConnectionError),
}

fn read_frames(mut connection: Connection, tx: mpsc::SyncSender<Incoming>) {
    loop {
        let frame = match connection.receive_timeout(READ_POLL) {
            Ok((header, payload)) => Incoming::Frame(header, payload, Instant::now()),
            Err(ConnectionError::Transport(TransportError::Timeout)) => continue,
            Err(error) => {
                // Deliver EOF in order so a final result or malformed payload
                // already in the queue settles before the lane is invalidated.
                let _ = tx.send(Incoming::End(error));
                return;
            }
        };
        if tx.send(frame).is_err() {
            return;
        }
    }
}

pub(super) fn reader_loop(connection: Connection, state: ReaderState) {
    let limits = *connection.limits();
    let (tx, rx) = mpsc::sync_channel(READ_AHEAD_FRAMES);
    let failure = match thread::Builder::new()
        .name("octarium-client-socket".into())
        .spawn(move || read_frames(connection, tx))
    {
        Ok(_) => decode_frames(&rx, &limits, &state),
        Err(error) => Invalidation {
            reason: InvalidationReason::Transport,
            error_code: None,
            detail: format!("starting the socket reader failed: {error}"),
        },
    };
    // Release a producer blocked on a full queue before cancelling native IO.
    drop(rx);
    invalidate_lane(
        &state.pending,
        &state.closed,
        &state.invalidation,
        &state.subscriptions,
        &state.outputs,
        failure,
    );
    let _ = state.cancel.lock_or_recover().shutdown();
}

fn decode_frames(
    rx: &mpsc::Receiver<Incoming>,
    limits: &Limits,
    state: &ReaderState,
) -> Invalidation {
    let ReaderState {
        pending,
        subscriptions,
        heartbeat,
        ..
    } = state;
    let mut chunks = ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, limits);
    loop {
        let incoming = rx.recv_timeout(READ_POLL);
        let now = match &incoming {
            Ok(Incoming::Frame(_, _, arrived)) => *arrived,
            _ => Instant::now(),
        };
        for target in chunks.expire(now) {
            fail_chunked_target(
                &target,
                "chunked object exceeded its reassembly deadline".to_owned(),
                pending,
                subscriptions,
            );
        }
        match incoming {
            Ok(Incoming::Frame(header, payload, _)) => match header.kind {
                FrameKind::Result => match deserialize::<OperationResult>(&payload) {
                    Ok(result) => {
                        heartbeat.lock_or_recover().received(Instant::now());
                        deliver_result(result, pending);
                    }
                    Err(_) => break malformed_payload(FrameKind::Result),
                },
                FrameKind::HistoryData => {
                    if receive_history(&payload, &state.server, pending).is_none() {
                        break malformed_payload(FrameKind::HistoryData);
                    }
                    heartbeat.lock_or_recover().received(Instant::now());
                }
                FrameKind::Chunk => match octarium_protocol::decode_chunk(&payload, limits) {
                    Ok(frame) => {
                        let target = frame.target.clone();
                        match chunks.push(frame, now) {
                            Ok(Some(done)) => match done.target {
                                ChunkTarget::Result(_) => {
                                    match deserialize::<OperationResult>(&done.bytes) {
                                        Ok(result) => {
                                            heartbeat.lock_or_recover().received(Instant::now());
                                            deliver_result(result, pending);
                                        }
                                        Err(error) => fail_chunked_target(
                                            &done.target,
                                            format!("chunked result could not be decoded: {error}"),
                                            pending,
                                            subscriptions,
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
                                        Ok(event) => {
                                            heartbeat.lock_or_recover().received(Instant::now());
                                            deliver_event(event, subscriptions);
                                        }
                                        Err(error) => fail_chunked_target(
                                            &done.target,
                                            format!("chunked event could not be decoded: {error}"),
                                            pending,
                                            subscriptions,
                                        ),
                                    }
                                }
                            },
                            Ok(None) => {
                                heartbeat.lock_or_recover().received(Instant::now());
                            }
                            Err(error) => fail_chunked_target(
                                &target,
                                format!("chunked object was rejected: {error}"),
                                pending,
                                subscriptions,
                            ),
                        }
                    }
                    Err(_) => break malformed_payload(FrameKind::Chunk),
                },
                FrameKind::Event => match deserialize::<WireSubscriptionEvent>(&payload) {
                    Ok(event) => {
                        heartbeat.lock_or_recover().received(Instant::now());
                        deliver_event(event, subscriptions);
                    }
                    Err(_) => break malformed_payload(FrameKind::Event),
                },
                FrameKind::Resync => match deserialize::<WireResync>(&payload) {
                    Ok(resync) => {
                        heartbeat.lock_or_recover().received(Instant::now());
                        if let Some(queue) =
                            subscriptions.lock_or_recover().get(&resync.subscription)
                        {
                            queue.push(SubscriptionFrame::Resync(resync));
                        }
                    }
                    Err(_) => break malformed_payload(FrameKind::Resync),
                },
                FrameKind::Pong => {
                    heartbeat.lock_or_recover().pong(&payload, Instant::now());
                }
                FrameKind::Snapshot => {
                    // Subscription snapshots arrive inside the subscribe reply.
                }
                kind => eprintln!("ignoring unexpected {kind:?} from the daemon"),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Ok(Incoming::End(error)) => {
                break Invalidation {
                    reason: invalidation_reason(&error),
                    error_code: None,
                    detail: format!("the daemon connection ended: {error}"),
                };
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Invalidation {
                    reason: InvalidationReason::Transport,
                    error_code: None,
                    detail: "the socket reader stopped".into(),
                };
            }
        }
    }
}
