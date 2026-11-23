//! Reader dispatch, stream demultiplexing and lane invalidation.
use octarium_protocol::Limits;

use super::*;

#[cfg(test)]
mod tests;

fn deliver_result(result: OperationResult, pending: &Mutex<PendingCalls>) {
    if let Some(call) = pending.lock_or_recover().remove(&result.id) {
        call.deliver(Reply::Result(result));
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
        let mut call = pending.remove(&id)?;
        let bytes = call.history.take()?;
        call.deliver(Reply::History(bytes));
    } else {
        bytes.try_reserve(fragment.bytes.len()).ok()?;
        bytes.extend_from_slice(fragment.bytes);
    }
    Some(())
}

fn deliver_event(
    event: WireSubscriptionEvent,
    subscriptions: &Mutex<HashMap<u64, Arc<SubscriptionQueue>>>,
) {
    if let Some(queue) = subscriptions.lock_or_recover().get(&event.subscription) {
        queue.push(SubscriptionFrame::Event(event));
    }
}

fn fail_chunked_target(
    target: &ChunkTarget,
    detail: String,
    pending: &Mutex<PendingCalls>,
    subscriptions: &Mutex<HashMap<u64, Arc<SubscriptionQueue>>>,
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
    pub control_lane: Arc<ControlLane>,
    pub server: ServerIdentity,
    pub heartbeat: Arc<Mutex<heartbeat::Heartbeat>>,
    pub cancel: Arc<Mutex<Box<dyn Transport>>>,
}

// Chunk assembly bounds partial objects while decoding directly on the reader.
const READ_POLL: Duration = Duration::from_millis(200);

pub(super) fn spawn_reader(connection: Connection, state: ReaderState) -> Result<(), RemoteError> {
    #[cfg(unix)]
    if connection.raw_fd().is_some() {
        crate::async_runtime::spawn(reader_task(connection, state));
        return Ok(());
    }
    thread::Builder::new()
        .name("octarium-client-reader".to_owned())
        .spawn(move || reader_loop(connection, state))
        .map(|_| ())
        .map_err(|error| RemoteError::Closed(format!("starting the reader failed: {error}")))
}

#[cfg(unix)]
struct FdHandle(std::os::fd::RawFd);

#[cfg(unix)]
impl std::os::fd::AsRawFd for FdHandle {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.0
    }
}

#[cfg(unix)]
async fn reader_task(mut connection: Connection, state: ReaderState) {
    let limits = *connection.limits();
    let failure = decode_frames_async(&mut connection, &limits, &state).await;
    drop(connection);
    state.control_lane.invalidate(failure);
    let _ = state.cancel.lock_or_recover().shutdown();
}

#[cfg(unix)]
async fn decode_frames_async(
    connection: &mut Connection,
    limits: &Limits,
    state: &ReaderState,
) -> Invalidation {
    let Some(fd) = connection.raw_fd() else {
        return decode_frames(connection, limits, state);
    };
    let async_fd = match tokio::io::unix::AsyncFd::with_interest(
        FdHandle(fd),
        tokio::io::Interest::READABLE,
    ) {
        Ok(fd) => fd,
        Err(error) => {
            return Invalidation {
                reason: InvalidationReason::Transport,
                error_code: None,
                detail: format!("registering the reader socket failed: {error}"),
            };
        }
    };
    let mut chunks = ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, limits);
    loop {
        loop {
            let now = Instant::now();
            expire_chunks(&mut chunks, now, state);
            match connection.try_receive() {
                Ok(Some((header, payload))) => {
                    if let Err(failure) =
                        dispatch_frame(header.kind, &payload, limits, state, &mut chunks, now)
                    {
                        return failure;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    return Invalidation {
                        reason: invalidation_reason(&error),
                        error_code: None,
                        detail: format!("the daemon connection ended: {error}"),
                    };
                }
            }
        }
        if chunks.is_empty() {
            match async_fd.readable().await {
                Ok(mut guard) => guard.clear_ready(),
                Err(error) => {
                    return Invalidation {
                        reason: InvalidationReason::Transport,
                        error_code: None,
                        detail: format!("waiting on the reader socket failed: {error}"),
                    };
                }
            }
        } else {
            tokio::select! {
                ready = async_fd.readable() => match ready {
                    Ok(mut guard) => guard.clear_ready(),
                    Err(error) => {
                        return Invalidation {
                            reason: InvalidationReason::Transport,
                            error_code: None,
                            detail: format!("waiting on the reader socket failed: {error}"),
                        };
                    }
                },
                _ = tokio::time::sleep(READ_POLL) => {
                    expire_chunks(&mut chunks, Instant::now(), state);
                }
            }
        }
    }
}

pub(super) fn reader_loop(mut connection: Connection, state: ReaderState) {
    let limits = *connection.limits();
    let failure = decode_frames(&mut connection, &limits, &state);
    state.control_lane.invalidate(failure);
    let _ = state.cancel.lock_or_recover().shutdown();
}

fn expire_chunks(chunks: &mut ChunkAssembler, now: Instant, state: &ReaderState) {
    for target in chunks.expire(now) {
        fail_chunked_target(
            &target,
            "chunked object exceeded its reassembly deadline".to_owned(),
            &state.control_lane.pending_calls,
            &state.control_lane.subscriptions,
        );
    }
}

fn decode_frames(
    connection: &mut Connection,
    limits: &Limits,
    state: &ReaderState,
) -> Invalidation {
    let mut chunks = ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, limits);
    loop {
        let received = connection.receive_timeout(READ_POLL);
        let now = Instant::now();
        expire_chunks(&mut chunks, now, state);
        match received {
            Ok((header, payload)) => {
                if let Err(failure) =
                    dispatch_frame(header.kind, &payload, limits, state, &mut chunks, now)
                {
                    return failure;
                }
            }
            Err(ConnectionError::Transport(TransportError::Timeout)) => continue,
            Err(error) => {
                return Invalidation {
                    reason: invalidation_reason(&error),
                    error_code: None,
                    detail: format!("the daemon connection ended: {error}"),
                };
            }
        }
    }
}

fn dispatch_frame(
    kind: FrameKind,
    payload: &[u8],
    limits: &Limits,
    state: &ReaderState,
    chunks: &mut ChunkAssembler,
    now: Instant,
) -> Result<(), Invalidation> {
    let pending = &state.control_lane.pending_calls;
    let subscriptions = &state.control_lane.subscriptions;
    let heartbeat = &state.heartbeat;
    match kind {
        FrameKind::Result => match deserialize::<OperationResult>(payload) {
            Ok(result) => {
                heartbeat.lock_or_recover().received(Instant::now());
                deliver_result(result, pending);
            }
            Err(_) => return Err(malformed_payload(FrameKind::Result)),
        },
        FrameKind::HistoryData => {
            if receive_history(payload, &state.server, pending).is_none() {
                return Err(malformed_payload(FrameKind::HistoryData));
            }
            heartbeat.lock_or_recover().received(Instant::now());
        }
        FrameKind::Chunk => match octarium_protocol::decode_chunk(payload, limits) {
            Ok(frame) => {
                let target = frame.target.clone();
                match chunks.push(frame, now) {
                    Ok(Some(done)) => match done.target {
                        ChunkTarget::Result(_) => match deserialize::<OperationResult>(&done.bytes)
                        {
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
                        },
                        ChunkTarget::Request(id) => {
                            eprintln!("discarding an unsolicited request upload {}", id.sequence);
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
            Err(_) => return Err(malformed_payload(FrameKind::Chunk)),
        },
        FrameKind::Event => match deserialize::<WireSubscriptionEvent>(payload) {
            Ok(event) => {
                heartbeat.lock_or_recover().received(Instant::now());
                deliver_event(event, subscriptions);
            }
            Err(_) => return Err(malformed_payload(FrameKind::Event)),
        },
        FrameKind::Resync => match deserialize::<WireResync>(payload) {
            Ok(resync) => {
                chunks.discard_target(&ChunkTarget::Event(resync.subscription));
                heartbeat.lock_or_recover().received(Instant::now());
                if let Some(queue) = subscriptions.lock_or_recover().get(&resync.subscription) {
                    queue.push(SubscriptionFrame::Resync(resync));
                }
            }
            Err(_) => return Err(malformed_payload(FrameKind::Resync)),
        },
        FrameKind::Pong => {
            heartbeat.lock_or_recover().pong(payload, Instant::now());
        }
        FrameKind::Snapshot => {
            // Subscription snapshots arrive inside the subscribe reply.
        }
        kind => eprintln!("ignoring unexpected {kind:?} from the daemon"),
    }
    Ok(())
}
