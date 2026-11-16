//! One connected client.
//!
//! Reads run on the connection thread; admitted operations run on the daemon
//! executor and writes are serialized through a dedicated writer thread, so
//! responses stay interleaved correctly without blocking the reader.
use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use octarium_api::{ErrorCode, SubscriptionPoll, events::BackendEvent};
use octarium_protocol::{
    CHUNK_REASSEMBLY_TIMEOUT, CancelRequest, ChannelId, ChunkAssembler, ChunkError, ChunkTarget,
    CodecError, FrameKind, Limits, OperationRequest, OperationResult, Outcome, RequestId,
    decode_payload, deserialize, encode, encode_payload, serialize, split_borrowed,
};
use octarium_sync::PoisonExt;
use octarium_transport::{Session, Transport, TransportError, UnixTransport};
use octarium_wire::{
    MIN_WIRE_SCHEMA_VERSION, OPERATION_COMMAND, OPERATION_QUERY, OPERATION_REQUEST_CANCEL,
    OPERATION_SUBSCRIBE, OPERATION_UNSUBSCRIBE, WIRE_SCHEMA_VERSION, WireBackendError,
    WireErrorCode, WireRegistrySnapshot, WireRequestCancelRequest, WireResync, WireServiceId,
    WireSessionKey, WireSubscribeReply, WireSubscribeRequest, WireSubscribeResult,
    WireSubscriptionEvent, WireSubscriptionEventBody, WireSubscriptionResource,
    WireSubscriptionSnapshot, WireTerminalAgentSnapshot, WireUnsubscribeRequest, WireUnsubscribed,
    WireWorkspaceKey,
};

use super::{
    dispatch,
    ledger::{ATTACH_TIMEOUT, Admission, WorkKind},
};
use crate::backend::state::DaemonState;

mod session_updates;
mod writer;
use session_updates::SessionUpdates;
use writer::{PongQueue, writer_loop};

/// Distinguishes connections that both number their requests from one.
static NEXT_ORIGIN: AtomicU64 = AtomicU64::new(1);
/// Frames queued for one client before a slow consumer is told to resync.
const WRITER_QUEUE: usize = 512;
/// Bytes queued for one client; a slow consumer cannot pin hundreds of large
/// result or event frames even when the slot count is still available.
const WRITER_QUEUE_BYTES: usize = 8 * 1024 * 1024;
/// How long a subscription poller waits between empty polls.
const SUBSCRIPTION_POLL: Duration = Duration::from_millis(15);
/// Concurrent duplicate waiters across this daemon.
const MAX_ATTACH_WAITERS: usize = 64;
static ATTACH_WAITERS: AtomicUsize = AtomicUsize::new(0);
/// Subscriptions one lane may hold before the daemon reports backpressure.
const MAX_SUBSCRIPTIONS: usize = 16;
/// How long a terminal result may wait for room in the writer queue before the
/// daemon closes the lane instead of pinning an executor thread indefinitely.
const RESULT_DELIVERY_TIMEOUT: Duration = Duration::from_secs(2);

type FrameSender = mpsc::SyncSender<Vec<u8>>;

#[derive(Clone)]
struct Writer {
    sender: FrameSender,
    pongs: Arc<PongQueue>,
    channel: ChannelId,
    limits: Limits,
    closed: Arc<AtomicBool>,
    shutdown: Arc<Mutex<Option<Box<dyn Transport>>>>,
    queued_bytes: Arc<AtomicUsize>,
    next_transfer: Arc<AtomicU64>,
}

/// Keep the serialized object when it needs chunking instead of serializing
/// the same full snapshot again after discovering the frame limit.
enum PreparedPayload {
    Frame(Vec<u8>),
    Chunked(Vec<u8>),
}

#[derive(Debug)]
enum ChunkSendError {
    Oversized,
    Delivery,
}

/// Serialize large bootstrap replies without first cloning them into a JSON
/// value. These private types preserve the public OperationResult wire shape.
#[derive(serde::Serialize)]
struct CompletedResult<T> {
    id: RequestId,
    outcome: CompletedOutcome<T>,
}

#[derive(serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum CompletedOutcome<T> {
    Completed { body: T },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CloseReason {
    PeerStoppedReading,
    SerializeResult,
    EncodeResult,
    WriterGone,
    EndOfStream,
    SubscriptionLoss,
    #[cfg(test)]
    ResyncBarrier,
    ReadTransport,
    WriteTransport,
    Protocol,
}

impl CloseReason {
    const fn label(self) -> &'static str {
        match self {
            Self::PeerStoppedReading => "peer_stopped_reading",
            Self::SerializeResult => "serialize_result",
            Self::EncodeResult => "encode_result",
            Self::WriterGone => "writer_gone",
            Self::EndOfStream => "end_of_stream",
            Self::SubscriptionLoss => "subscription_loss",
            #[cfg(test)]
            Self::ResyncBarrier => "resync_barrier",
            Self::ReadTransport => "read_transport",
            Self::WriteTransport => "write_transport",
            Self::Protocol => "protocol",
        }
    }
}

impl Writer {
    fn send_result(&self, result: OperationResult) {
        self.deliver_result(result);
    }

    /// Whether the original result was queued, rather than an Oversized
    /// replacement. Subscription ownership is committed only after this succeeds.
    fn deliver_result(&self, result: OperationResult) -> bool {
        let id = result.id.clone();
        self.deliver_prepared_result(id, self.prepare_payload(FrameKind::Result, result))
    }

    fn deliver_completed<T: serde::Serialize>(&self, id: RequestId, body: T) -> bool {
        let result = CompletedResult {
            id: id.clone(),
            outcome: CompletedOutcome::Completed { body },
        };
        match self.prepare_payload(FrameKind::Result, result) {
            Err(CodecError::Encode(error)) => {
                self.send_result(OperationResult::new(
                    id,
                    Outcome::failed(octarium_protocol::ErrorBody::new(
                        "encode_failed",
                        format!("the daemon could not encode its answer: {error}"),
                    )),
                ));
                // Delivering a replacement failure does not commit ownership of
                // the subscription whose snapshot could not be serialized.
                false
            }
            prepared => self.deliver_prepared_result(id, prepared),
        }
    }

    fn deliver_prepared_result(
        &self,
        id: RequestId,
        prepared: std::result::Result<PreparedPayload, CodecError>,
    ) -> bool {
        match prepared {
            Ok(PreparedPayload::Frame(frame)) => {
                let sent = self.enqueue(frame, RESULT_DELIVERY_TIMEOUT);
                if !sent {
                    self.close(CloseReason::PeerStoppedReading);
                }
                sent
            }
            Ok(PreparedPayload::Chunked(bytes)) => {
                match self.send_chunked(ChunkTarget::Result(id.clone()), &bytes) {
                    Ok(()) => true,
                    Err(ChunkSendError::Oversized) => {
                        self.send_failed(
                            id,
                            WireBackendError::new(
                                WireErrorCode::Oversized,
                                format!(
                                    "result of {} bytes exceeds the {} byte chunk limit",
                                    bytes.len(),
                                    self.limits.max_chunked_bytes
                                ),
                            ),
                        );
                        false
                    }
                    // Delivery may have sent an arbitrary prefix. Closing
                    // discards the peer's partial assembly and preserves Unknown.
                    Err(ChunkSendError::Delivery) => false,
                }
            }
            Err(error) => {
                eprintln!("encoding result for {}: {error}", id.sequence);
                self.close(if matches!(error, CodecError::Encode(_)) {
                    CloseReason::SerializeResult
                } else {
                    CloseReason::EncodeResult
                });
                false
            }
        }
    }

    /// Serialize once and release the owned wire snapshot before allocating a
    /// complete frame or waiting for any chunk to enter the writer queue.
    fn prepare_payload<T: serde::Serialize>(
        &self,
        kind: FrameKind,
        payload: T,
    ) -> std::result::Result<PreparedPayload, CodecError> {
        let serialized = serialize(&payload);
        drop(payload);
        let bytes = serialized?;
        match encode_payload(kind, self.channel, &bytes, &self.limits) {
            Ok(frame) => Ok(PreparedPayload::Frame(frame)),
            Err(CodecError::FrameTooLarge { .. }) => {
                // A large snapshot can sit just over a Vec growth boundary.
                // Do not retain up to twice its JSON length for every chunk
                // and every queue wait throughout the transfer.
                Ok(PreparedPayload::Chunked(
                    bytes.into_boxed_slice().into_vec(),
                ))
            }
            Err(error) => Err(error),
        }
    }

    fn enqueue_pong(&self, frame: Vec<u8>) -> bool {
        let deadline = Instant::now() + Duration::from_millis(20);
        let mut frame = frame;
        loop {
            if self.is_closed() {
                return false;
            }
            frame = match self.pongs.push(frame) {
                Ok(()) => return true,
                Err(frame) => frame,
            };
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Encode and queue one frame, waiting for a bounded writer-queue slot.
    fn enqueue(&self, frame: Vec<u8>, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut pending = frame;
        loop {
            if self.closed.load(Ordering::Acquire) {
                return false;
            }
            let length = pending.len();
            let reserved = self.queued_bytes.fetch_add(length, Ordering::AcqRel) + length;
            if reserved > WRITER_QUEUE_BYTES {
                self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                if Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(2));
                    continue;
                }
                return false;
            }
            match self.sender.try_send(pending) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => {
                    self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                    self.close(CloseReason::WriterGone);
                    return false;
                }
                Err(TrySendError::Full(returned)) => {
                    self.queued_bytes.fetch_sub(length, Ordering::AcqRel);
                    if Instant::now() >= deadline {
                        return false;
                    }
                    pending = returned;
                    thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    /// Distinguish a preflight object refusal from delivery failure. Once a
    /// transfer may have started, never reuse the lane with a partial assembly.
    fn send_chunked(
        &self,
        target: ChunkTarget,
        bytes: &[u8],
    ) -> std::result::Result<(), ChunkSendError> {
        if bytes.len() as u64 > u64::from(self.limits.max_chunked_bytes) {
            return Err(ChunkSendError::Oversized);
        }
        let transfer = self.next_transfer.fetch_add(1, Ordering::Relaxed);
        let frames = match split_borrowed(&target, transfer, bytes) {
            Ok(frames) => frames,
            Err(error) => {
                eprintln!("cannot chunk a daemon payload: {error}");
                self.close(CloseReason::EncodeResult);
                return Err(ChunkSendError::Delivery);
            }
        };
        for chunk in frames {
            let frame = match octarium_protocol::encode_chunk(&chunk, &self.limits) {
                Ok(frame) => frame,
                Err(error) => {
                    eprintln!("encoding a daemon chunk: {error}");
                    self.close(CloseReason::EncodeResult);
                    return Err(ChunkSendError::Delivery);
                }
            };
            if !self.enqueue(frame, RESULT_DELIVERY_TIMEOUT) {
                self.close(CloseReason::PeerStoppedReading);
                return Err(ChunkSendError::Delivery);
            }
        }
        Ok(())
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    fn send_failed(&self, id: octarium_protocol::RequestId, error: WireBackendError) {
        self.send_result(OperationResult::new(id, dispatch::failed(error)));
    }

    fn try_frame<T: serde::Serialize>(&self, kind: FrameKind, payload: &T) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        match encode(kind, self.channel, payload, &self.limits) {
            Ok(frame) => self.enqueue(frame, Duration::ZERO),
            Err(error) => {
                eprintln!("encoding a daemon frame: {error}");
                false
            }
        }
    }

    /// Send one incremental event, fragmenting it when it exceeds the frame
    /// limit. A false result means the event was not queued and the caller must
    /// publish a resync barrier instead of silently losing it.
    fn send_event(&self, event: WireSubscriptionEvent) -> bool {
        if self.closed.load(Ordering::Acquire) {
            return false;
        }
        let subscription = event.subscription;
        match self.prepare_payload(FrameKind::Event, event) {
            Ok(PreparedPayload::Frame(frame)) => self.enqueue(frame, Duration::from_millis(20)),
            Ok(PreparedPayload::Chunked(bytes)) => self
                .send_chunked(ChunkTarget::Event(subscription), &bytes)
                .is_ok(),
            Err(error) => {
                eprintln!("encoding a daemon event: {error}");
                false
            }
        }
    }

    /// Close both directions. A result that could not be delivered leaves the
    /// operation's outcome unknown to the peer; the client discovers that from
    /// the closed lane and must reconcile instead of receiving a made-up result.
    fn close(&self, reason: CloseReason) {
        close_lane(&self.closed, &self.shutdown, reason, None);
    }
}

struct SubscriptionHandle {
    stop: Arc<AtomicBool>,
}

type Subscriptions = Arc<Mutex<HashMap<u64, SubscriptionHandle>>>;

/// Serve one completed handshake until the peer closes the lane.
pub fn serve(lane: UnixTransport, session: Session, state: Arc<DaemonState>) -> Result<()> {
    let mut owned = false;
    let result = serve_inner(lane, session, state, &mut owned);
    if result.is_err() && !owned {
        crate::logging::connection_failed(crate::logging::Lane::Business, "setup", None);
    }
    result
}

fn serve_inner(
    lane: UnixTransport,
    session: Session,
    state: Arc<DaemonState>,
    owned: &mut bool,
) -> Result<()> {
    let origin = NEXT_ORIGIN.fetch_add(1, Ordering::Relaxed);
    let writer_lane = lane.try_clone().ok_or_else(|| {
        anyhow!("the daemon cannot split this connection into read and write halves")
    })?;
    let shutdown_lane = lane
        .try_clone()
        .ok_or_else(|| anyhow!("the daemon cannot retain a shutdown half for this connection"))?;
    let (sender, receiver) = mpsc::sync_channel::<Vec<u8>>(WRITER_QUEUE);
    let closed = Arc::new(AtomicBool::new(false));
    let shutdown = Arc::new(Mutex::new(Some(shutdown_lane)));
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let pongs = Arc::new(PongQueue::new());
    let writer = Writer {
        sender,
        pongs: pongs.clone(),
        channel: ChannelId::CONTROL,
        limits: session.limits,
        closed: closed.clone(),
        shutdown: shutdown.clone(),
        queued_bytes: queued_bytes.clone(),
        next_transfer: Arc::new(AtomicU64::new(1)),
    };
    thread::Builder::new()
        .name("octarium-daemon-writer".to_owned())
        .spawn(move || writer_loop(writer_lane, receiver, closed, shutdown, queued_bytes, pongs))
        .context("spawning the connection writer")?;
    *owned = true;
    let subscriptions: Subscriptions = Arc::new(Mutex::new(HashMap::new()));

    state.register_close_owner(origin);
    state.files.register_origin(origin);
    let served = (|| -> Result<()> {
        let mut lane = lane;
        let mut chunks =
            ChunkAssembler::for_connection(8, CHUNK_REASSEMBLY_TIMEOUT, &session.limits);
        loop {
            for target in chunks.expire(Instant::now()) {
                fail_abandoned_upload(
                    &target,
                    "request upload exceeded its reassembly deadline",
                    &writer,
                );
            }
            let frame = match lane.receive_timeout(Duration::from_millis(200)) {
                Ok(frame) => frame,
                Err(TransportError::Timeout) => continue,
                Err(TransportError::Closed) => return Ok(()),
                Err(error) => {
                    close_lane(
                        &writer.closed,
                        &writer.shutdown,
                        CloseReason::ReadTransport,
                        Some(&error),
                    );
                    return Err(error).context("receiving a frame");
                }
            };
            let (header, payload) = decode_payload(&frame, &session.limits)?;
            match header.kind {
                FrameKind::Ping => {
                    let reply =
                        encode_payload(FrameKind::Pong, header.channel, payload, &session.limits)?;
                    if !writer.enqueue_pong(reply) && !writer.is_closed() {
                        crate::logging::heartbeat_delayed();
                    }
                }
                FrameKind::Request => {
                    let request: OperationRequest = deserialize(payload)?;
                    route_request(
                        &state,
                        origin,
                        request,
                        &writer,
                        &session.limits,
                        &subscriptions,
                        &mut chunks,
                    );
                }
                FrameKind::Chunk => {
                    let chunk = octarium_protocol::decode_chunk(payload, &session.limits)?;
                    let target = chunk.target.clone();
                    match chunks.push(chunk, Instant::now()) {
                        Ok(Some(done)) => match done.target {
                            ChunkTarget::Request(id) => {
                                let request: OperationRequest = deserialize(&done.bytes)?;
                                if request.id != id {
                                    writer.send_failed(
                                        id,
                                        WireBackendError::new(
                                            WireErrorCode::InvalidInput,
                                            "the uploaded request id does not match its target",
                                        ),
                                    );
                                    continue;
                                }
                                route_request(
                                    &state,
                                    origin,
                                    request,
                                    &writer,
                                    &session.limits,
                                    &subscriptions,
                                    &mut chunks,
                                );
                            }
                            ChunkTarget::Result(id) => {
                                writer.send_failed(
                                    id,
                                    WireBackendError::new(
                                        WireErrorCode::InvalidInput,
                                        "a request upload used a result chunk target",
                                    ),
                                );
                            }
                            ChunkTarget::Event(_) => {
                                return Err(anyhow!(
                                    "a client request upload used an event chunk target"
                                ));
                            }
                        },
                        Ok(None) => {}
                        Err(error) => match &target {
                            ChunkTarget::Request(id) => {
                                writer.send_failed(id.clone(), chunk_failure(&error));
                            }
                            ChunkTarget::Result(_) | ChunkTarget::Event(_) => {
                                return Err(error).context("invalid client chunk target");
                            }
                        },
                    }
                }
                FrameKind::Cancel => {
                    let cancel: CancelRequest = deserialize(payload)?;
                    chunks.discard_target(&ChunkTarget::Request(cancel.id));
                }
                kind => eprintln!(
                    "ignoring {kind:?} from {} on channel {}",
                    session.server.backend_id,
                    header.channel.get()
                ),
            }
        }
    })();

    state.release_origin(origin);
    if let Ok(mut subscriptions) = subscriptions.lock() {
        for (_, handle) in subscriptions.drain() {
            handle.stop.store(true, Ordering::Release);
        }
    }
    writer.close(if served.is_ok() {
        CloseReason::EndOfStream
    } else {
        CloseReason::Protocol
    });
    served
}

fn route_request(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    limits: &Limits,
    subscriptions: &Subscriptions,
    chunks: &mut ChunkAssembler,
) {
    discard_cancelled_upload(&request, chunks);
    match request.name.as_str() {
        OPERATION_SUBSCRIBE => subscribe(state, origin, request, writer, limits, subscriptions),
        OPERATION_UNSUBSCRIBE => unsubscribe(request, writer, subscriptions),
        _ => admit(state, origin, request, writer.clone()),
    }
}

fn discard_cancelled_upload(request: &OperationRequest, chunks: &mut ChunkAssembler) {
    if request.name.as_str() != OPERATION_REQUEST_CANCEL {
        return;
    }
    let Ok(payload) = serde_json::from_value::<WireRequestCancelRequest>(request.arguments.clone())
    else {
        return;
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return;
    }
    chunks.discard_target(&ChunkTarget::Request(RequestId::new(
        request.id.backend.clone(),
        request.id.epoch,
        payload.sequence,
    )));
}

fn chunk_failure(error: &ChunkError) -> WireBackendError {
    match error {
        ChunkError::Oversized { total_bytes, limit } => WireBackendError::new(
            WireErrorCode::Oversized,
            format!("the {total_bytes}-byte request exceeds the {limit}-byte chunk ceiling"),
        ),
        ChunkError::Backlog | ChunkError::Memory => WireBackendError::new(
            WireErrorCode::Backpressure,
            "too many partial request uploads; finish one before starting another",
        ),
        ChunkError::TimedOut => WireBackendError::new(
            WireErrorCode::DeadlineExceeded,
            "the request upload exceeded its reassembly deadline",
        ),
        other => WireBackendError::new(
            WireErrorCode::InvalidInput,
            format!("the request upload was malformed: {other}"),
        ),
    }
}

fn fail_abandoned_upload(target: &ChunkTarget, detail: &str, writer: &Writer) {
    if let ChunkTarget::Request(id) = target {
        writer.send_failed(
            id.clone(),
            WireBackendError::new(WireErrorCode::DeadlineExceeded, detail),
        );
    }
}

fn subscribe(
    state: &Arc<DaemonState>,
    origin: u64,
    request: OperationRequest,
    writer: &Writer,
    limits: &Limits,
    subscriptions: &Subscriptions,
) {
    let id = request.id.clone();
    let payload: WireSubscribeRequest = match serde_json::from_value(request.arguments) {
        Ok(payload) => payload,
        Err(error) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid(format!("subscribe request: {error}")),
            );
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return writer.send_failed(id, schema_mismatch(payload.schema));
    }
    if payload.subscription == 0 {
        return writer.send_failed(
            id,
            WireBackendError::invalid("subscription ids start at one"),
        );
    }
    {
        let subscriptions = subscriptions.lock_or_recover();
        if subscriptions.len() >= MAX_SUBSCRIPTIONS {
            return writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::Backpressure,
                    format!("this connection already holds {MAX_SUBSCRIPTIONS} subscriptions"),
                ),
            );
        }
        if subscriptions.contains_key(&payload.subscription) {
            return writer.send_failed(
                id,
                WireBackendError::invalid("this subscription id is already open"),
            );
        }
    }
    let workspace = match payload.workspace.to_api() {
        Ok(workspace) => workspace,
        Err(error) => return writer.send_failed(id, error),
    };
    let handle = match state.handle(origin, &workspace) {
        Ok(handle) => handle,
        Err(error) => return writer.send_failed(id, error),
    };
    let subscribed = match handle.snapshot_subscribe(Vec::new(), None) {
        Ok(subscribed) => subscribed,
        Err(error) => return writer.send_failed(id, WireBackendError::from(&error)),
    };
    let filter_resources = payload.resources.clone();
    subscribed
        .subscription
        .set_filter(move |event| backend_event_requested(&filter_resources, event));
    let updates = SessionUpdates::new(&subscribed.snapshot);
    let snapshot = &subscribed.snapshot;
    let terminal_agents = match snapshot
        .terminal_agents
        .iter()
        .map(|agent| WireTerminalAgentSnapshot::from_api(agent))
        .collect::<Result<Vec<_>, _>>()
    {
        Ok(agents) => agents,
        Err(error) => return writer.send_failed(id, error),
    };
    let snapshot = WireSubscriptionSnapshot {
        subscription: payload.subscription,
        workspace: payload.workspace.clone(),
        service: WireServiceId::from(&snapshot.cursor.service),
        revision: snapshot.cursor.revision,
        registry: WireRegistrySnapshot::from(&snapshot.registry),
        terminal_agents,
        queue_recoveries: {
            let mut encoded = Vec::with_capacity(snapshot.queue_recoveries.len());
            for recovery in &snapshot.queue_recoveries {
                match octarium_wire::WireQueueRecoverySnapshot::try_from(recovery) {
                    Ok(recovery) => encoded.push(recovery),
                    Err(error) => return writer.send_failed(id, error),
                }
            }
            encoded
        },
        sessions: {
            let mut encoded = Vec::with_capacity(snapshot.sessions.len());
            for session in &snapshot.sessions {
                match octarium_wire::WireSessionSnapshot::try_from(session.as_ref()) {
                    Ok(session) => encoded.push(session),
                    Err(error) => return writer.send_failed(id, error),
                }
            }
            encoded
        },
    };
    // The wire DTO owns its data. Do not pin the original snapshot collection
    // throughout serialization or a slow client's chunk/queue waits.
    drop(subscribed.snapshot);
    let subscription_id = payload.subscription;
    // The backend subscription already retains events after the snapshot cursor.
    // Do not spawn/register its poller until the initial snapshot is deliverable:
    // otherwise an oversized reply leaks an unseen subscription and keeps
    // serializing/rejecting every subsequent session event.
    if !writer.deliver_completed(
        id,
        WireSubscribeReply {
            subscription: subscription_id,
            result: WireSubscribeResult::Snapshot {
                snapshot: Box::new(snapshot),
            },
        },
    ) {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    subscriptions.lock_or_recover().insert(
        payload.subscription,
        SubscriptionHandle { stop: stop.clone() },
    );
    let poller_writer = writer.clone();
    let poller_limits = *limits;
    let resources = payload.resources.clone();
    let subscription = subscribed.subscription;
    thread::Builder::new()
        .name(format!("octarium-daemon-subscription-{subscription_id}"))
        .spawn(move || {
            poll_subscription_updates(
                subscription,
                subscription_id,
                payload.workspace.clone(),
                stop,
                poller_writer,
                poller_limits,
                resources,
                updates,
            );
        })
        .expect("spawning a subscription poller");
}

fn unsubscribe(request: OperationRequest, writer: &Writer, subscriptions: &Subscriptions) {
    let id = request.id.clone();
    let payload: WireUnsubscribeRequest = match serde_json::from_value(request.arguments) {
        Ok(payload) => payload,
        Err(error) => {
            return writer.send_failed(
                id,
                WireBackendError::invalid(format!("unsubscribe: {error}")),
            );
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return writer.send_failed(id, schema_mismatch(payload.schema));
    }
    let removed = subscriptions
        .lock_or_recover()
        .remove(&payload.subscription)
        .map(|handle| handle.stop.store(true, Ordering::Release))
        .is_some();
    writer.send_result(OperationResult::new(
        id,
        dispatch::completed(&WireUnsubscribed {
            subscription: payload.subscription,
            removed,
        }),
    ));
}

#[cfg(test)]
fn poll_subscription(
    subscription: octarium_api::Subscription<BackendEvent>,
    id: u64,
    workspace: WireWorkspaceKey,
    stop: Arc<AtomicBool>,
    writer: Writer,
    limits: Limits,
    resources: Vec<WireSubscriptionResource>,
) {
    poll_subscription_updates(
        subscription,
        id,
        workspace,
        stop,
        writer,
        limits,
        resources,
        SessionUpdates::default(),
    );
}

#[allow(clippy::too_many_arguments)]
fn poll_subscription_updates(
    subscription: octarium_api::Subscription<BackendEvent>,
    id: u64,
    _workspace: WireWorkspaceKey,
    stop: Arc<AtomicBool>,
    writer: Writer,
    _limits: Limits,
    resources: Vec<WireSubscriptionResource>,
    mut updates: SessionUpdates,
) {
    let mut last_delivered = updates.revision;
    while !stop.load(Ordering::Acquire) {
        let polled = match subscription.try_poll() {
            Ok(polled) => polled,
            Err(error) if error.code == ErrorCode::Busy => {
                // Listener observation uses a non-blocking lock. Contention is
                // backpressure, not loss: retry without disturbing the lag
                // barrier or ending a healthy subscription.
                thread::sleep(SUBSCRIPTION_POLL);
                continue;
            }
            Err(error) => {
                // A poller that cannot read its subscription must still make
                // the loss explicit. Keep retrying the barrier for the same
                // bounded window as a result write before ending the poller.
                let reason = format!("the subscription cannot be read: {error}");
                if wait_for_resync(&writer, id, last_delivered, &reason, &stop)
                    == ResyncDelivery::Failed
                {
                    writer.close(CloseReason::SubscriptionLoss);
                }
                return;
            }
        };
        match polled {
            SubscriptionPoll::Empty => {
                if writer.is_closed() {
                    return;
                }
                thread::sleep(SUBSCRIPTION_POLL);
            }
            SubscriptionPoll::Event(event) => {
                let revision = event.cursor.revision;
                let body = match updates.encode(&event.value) {
                    Ok(body) => body,
                    Err(_) => {
                        // Never patch across an unrepresentable state.
                        if wait_for_resync(
                            &writer,
                            id,
                            last_delivered,
                            "session update cannot be represented",
                            &stop,
                        ) == ResyncDelivery::Failed
                        {
                            writer.close(CloseReason::SubscriptionLoss);
                        }
                        return;
                    }
                };
                if !event_requested(&resources, &body) {
                    continue;
                }
                let wire = WireSubscriptionEvent {
                    subscription: id,
                    revision,
                    event: body,
                };
                if writer.send_event(wire) {
                    updates.commit(event.value, revision);
                    last_delivered = revision;
                } else {
                    // Never resume a delta stream across a dropped event.
                    if wait_for_resync(
                        &writer,
                        id,
                        last_delivered,
                        "subscription delivery lost; caller must resnapshot",
                        &stop,
                    ) == ResyncDelivery::Failed
                    {
                        writer.close(CloseReason::SubscriptionLoss);
                    }
                    return;
                }
            }
            SubscriptionPoll::ResyncRequired { cursor } => {
                let reason = "the daemon subscription lagged; caller must resnapshot";
                if wait_for_resync(&writer, id, cursor.revision, reason, &stop)
                    == ResyncDelivery::Failed
                {
                    writer.close(CloseReason::SubscriptionLoss);
                }
                // Hub overflow is sticky: this subscription cannot deliver
                // events again. One barrier hands recovery to the client's
                // atomic resubscribe; dropping it releases the old listener.
                return;
            }
            SubscriptionPoll::Closed => return,
        }
    }
}

/// Start the bounded window in which a dropped subscription must publish its
/// resync barrier. A lane that cannot accept the barrier is closed when the
/// window expires, so a consumer never mistakes the silence for a live stream.
#[cfg(test)]
fn describe_resync_wait(deadline: &mut Option<Instant>) {
    deadline.get_or_insert_with(|| Instant::now() + RESULT_DELIVERY_TIMEOUT);
}

#[cfg(test)]
fn retry_resync(
    writer: &Writer,
    id: u64,
    revision: u64,
    deadline: &mut Option<Instant>,
    stop: &AtomicBool,
) -> bool {
    if stop.load(Ordering::Acquire) {
        return false;
    }
    describe_resync_wait(deadline);
    if send_resync(writer, id, revision) {
        *deadline = None;
        return true;
    }
    if !stop.load(Ordering::Acquire) && deadline.is_some_and(|deadline| Instant::now() >= deadline)
    {
        writer.close(CloseReason::ResyncBarrier);
    }
    false
}

#[cfg(test)]
fn send_resync(writer: &Writer, id: u64, revision: u64) -> bool {
    writer.try_frame(
        FrameKind::Resync,
        &WireResync {
            subscription: id,
            revision,
            reason: "the client fell behind and lost subscription events".to_owned(),
        },
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ResyncDelivery {
    Delivered,
    Cancelled,
    Failed,
}

fn wait_for_resync(
    writer: &Writer,
    id: u64,
    revision: u64,
    reason: &str,
    stop: &AtomicBool,
) -> ResyncDelivery {
    let deadline = Instant::now() + RESULT_DELIVERY_TIMEOUT;
    loop {
        if stop.load(Ordering::Acquire) {
            return ResyncDelivery::Cancelled;
        }
        if writer.try_frame(
            FrameKind::Resync,
            &WireResync {
                subscription: id,
                revision,
                reason: reason.to_owned(),
            },
        ) {
            return ResyncDelivery::Delivered;
        }
        if stop.load(Ordering::Acquire) {
            return ResyncDelivery::Cancelled;
        }
        if writer.is_closed() || Instant::now() >= deadline {
            return ResyncDelivery::Failed;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn event_requested(
    resources: &[WireSubscriptionResource],
    body: &WireSubscriptionEventBody,
) -> bool {
    match body {
        WireSubscriptionEventBody::RegistryChanged { .. } => {
            resources.contains(&WireSubscriptionResource::Registry)
        }
        WireSubscriptionEventBody::TerminalAgentsChanged { .. } => {
            resources.contains(&WireSubscriptionResource::TerminalAgents)
        }
        WireSubscriptionEventBody::QueueRecoveriesChanged => {
            resources.contains(&WireSubscriptionResource::QueueRecoveries)
        }
        WireSubscriptionEventBody::SessionChanged { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &session.key.workspace
                }
                WireSubscriptionResource::Session(key) => key == &session.key,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionUpdated { update } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &update.key.workspace
                }
                WireSubscriptionResource::Session(key) => key == &update.key,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionRemoved { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => workspace == &session.workspace,
                WireSubscriptionResource::Session(key) => key == session,
                _ => false,
            })
        }
        WireSubscriptionEventBody::SessionReleased { lease } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(workspace) => {
                    workspace == &lease.session.workspace
                }
                WireSubscriptionResource::Session(key) => key == &lease.session,
                _ => false,
            })
        }
        WireSubscriptionEventBody::WorkspaceReleased { workspace } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == workspace,
                WireSubscriptionResource::Session(key) => &key.workspace == workspace,
                _ => false,
            })
        }
        WireSubscriptionEventBody::Diagnostic { resource, .. } => {
            diagnostic_requested(resources, resource)
        }
    }
}

/// A diagnostic follows the resource it names: a backend-wide failure reaches
/// every subscription, while workspace, session and file failures reach only
/// the subscriptions whose scope contains that resource.
fn diagnostic_requested(
    resources: &[WireSubscriptionResource],
    resource: &octarium_wire::WireResourceKey,
) -> bool {
    match resource {
        octarium_wire::WireResourceKey::Backend { .. } => true,
        octarium_wire::WireResourceKey::Workspace { workspace } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == workspace,
                WireSubscriptionResource::Session(key) => &key.workspace == workspace,
                _ => false,
            })
        }
        octarium_wire::WireResourceKey::Session { session } => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => key == &session.workspace,
                WireSubscriptionResource::Session(key) => key == session,
                _ => false,
            })
        }
        octarium_wire::WireResourceKey::File { file } => {
            let workspace = octarium_wire::WireResourceKey::Workspace {
                workspace: file.workspace.clone(),
            };
            diagnostic_requested(resources, &workspace)
        }
    }
}

/// The same policy applied before the API event hub enqueues a subscriber's
/// event. A filtered listener never accumulates unrelated churn.
fn backend_event_requested(resources: &[WireSubscriptionResource], event: &BackendEvent) -> bool {
    match event {
        BackendEvent::RegistryChanged(_) => resources.contains(&WireSubscriptionResource::Registry),
        BackendEvent::TerminalAgentsChanged(_) => {
            resources.contains(&WireSubscriptionResource::TerminalAgents)
        }
        BackendEvent::QueueRecoveriesChanged => {
            resources.contains(&WireSubscriptionResource::QueueRecoveries)
        }
        BackendEvent::SessionChanged(snapshot) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&snapshot.key.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(&snapshot.key),
            _ => false,
        }),
        BackendEvent::SessionRemoved(session) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&session.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(session),
            _ => false,
        }),
        BackendEvent::SessionReleased(lease) => resources.iter().any(|resource| match resource {
            WireSubscriptionResource::Workspace(workspace) => {
                workspace == &WireWorkspaceKey::from(&lease.session.workspace)
            }
            WireSubscriptionResource::Session(key) => key == &WireSessionKey::from(&lease.session),
            _ => false,
        }),
        BackendEvent::WorkspaceReleased(workspace) => {
            resources.iter().any(|resource| match resource {
                WireSubscriptionResource::Workspace(key) => {
                    key == &WireWorkspaceKey::from(workspace)
                }
                WireSubscriptionResource::Session(key) => {
                    key.workspace == WireWorkspaceKey::from(workspace)
                }
                _ => false,
            })
        }
        BackendEvent::Diagnostic { resource, .. } => {
            diagnostic_requested(resources, &octarium_wire::WireResourceKey::from(resource))
        }
    }
}

fn wire_event(event: BackendEvent) -> Result<WireSubscriptionEventBody, WireBackendError> {
    Ok(match event {
        BackendEvent::RegistryChanged(registry) => WireSubscriptionEventBody::RegistryChanged {
            registry: WireRegistrySnapshot::from(&registry),
        },
        BackendEvent::TerminalAgentsChanged(agents) => {
            WireSubscriptionEventBody::TerminalAgentsChanged {
                agents: agents
                    .iter()
                    .map(|agent| WireTerminalAgentSnapshot::from_api(agent))
                    .collect::<Result<Vec<_>, _>>()?,
            }
        }
        BackendEvent::QueueRecoveriesChanged => WireSubscriptionEventBody::QueueRecoveriesChanged,
        BackendEvent::SessionChanged(snapshot) => WireSubscriptionEventBody::SessionChanged {
            session: Box::new(octarium_wire::WireSessionSnapshot::try_from(
                snapshot.as_ref(),
            )?),
        },
        BackendEvent::SessionRemoved(session) => WireSubscriptionEventBody::SessionRemoved {
            session: WireSessionKey::from(&session),
        },
        BackendEvent::SessionReleased(lease) => WireSubscriptionEventBody::SessionReleased {
            lease: octarium_wire::WireRuntimeLease::from(&lease),
        },
        BackendEvent::WorkspaceReleased(workspace) => {
            WireSubscriptionEventBody::WorkspaceReleased {
                workspace: octarium_wire::WireWorkspaceKey::from(&workspace),
            }
        }
        BackendEvent::Diagnostic { resource, error } => WireSubscriptionEventBody::Diagnostic {
            resource: octarium_wire::WireResourceKey::from(&resource),
            error: octarium_wire::WireBackendError::from(&error),
        },
    })
}

fn schema_mismatch(schema: u32) -> WireBackendError {
    WireBackendError::new(
        WireErrorCode::Unsupported,
        format!(
            "wire schema {schema} is not served; this daemon speaks {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}"
        ),
    )
}

fn work_kind(name: &str) -> WorkKind {
    match name {
        OPERATION_QUERY => WorkKind::Query,
        OPERATION_COMMAND => WorkKind::Command,
        _ => WorkKind::Control,
    }
}

fn admit(state: &Arc<DaemonState>, origin: u64, request: OperationRequest, writer: Writer) {
    let id = request.id.clone();
    if id.backend != state.info().backend_id || id.epoch != state.info().epoch {
        writer.send_result(OperationResult::new(
            id,
            dispatch::failed(WireBackendError::new(
                WireErrorCode::StaleEpoch,
                "this request names another backend or daemon epoch; reconnect before retrying",
            )),
        ));
        return;
    }
    if request.name.as_str() == octarium_wire::OPERATION_PTY_OUTPUT_ATTACH {
        let outcome =
            match serde_json::from_value::<octarium_wire::WirePtyOutputAttach>(request.arguments) {
                Ok(payload) => match state.attach_pty_output(origin, &id, payload) {
                    Ok(grant) => Outcome::completed(
                        serde_json::to_value(grant).expect("output grant serializes"),
                    ),
                    Err(error) => dispatch::failed(error),
                },
                Err(_) => dispatch::failed(WireBackendError::invalid("invalid PTY output attach")),
            };
        // The original response is the only serialization of this secret.
        writer.send_result(OperationResult::new(id, outcome));
        return;
    }
    match state
        .ledger()
        .begin(origin, &id, work_kind(request.name.as_str()))
    {
        Admission::TransientCompleted => writer.send_failed(
            id,
            WireBackendError::new(
                WireErrorCode::ResultNotRetained,
                "transient result is not retained",
            ),
        ),
        Admission::Completed(outcome) => {
            writer.send_result(replay(id, outcome));
        }
        Admission::Attached(receiver) => {
            if ATTACH_WAITERS.fetch_add(1, Ordering::AcqRel) >= MAX_ATTACH_WAITERS {
                ATTACH_WAITERS.fetch_sub(1, Ordering::AcqRel);
                writer.send_result(OperationResult::new(
                    id,
                    Outcome::unknown("too many duplicate waiters; retry after the operation ends"),
                ));
                return;
            }
            thread::spawn(move || {
                let result = match receiver.recv_timeout(ATTACH_TIMEOUT) {
                    Ok(outcome) => replay(id, outcome),
                    Err(_) => OperationResult::new(
                        id,
                        Outcome::unknown(
                            "the original operation is still running; its outcome is not yet known",
                        ),
                    ),
                };
                ATTACH_WAITERS.fetch_sub(1, Ordering::AcqRel);
                writer.send_result(result);
            });
        }
        Admission::Full => {
            writer.send_failed(
                id,
                WireBackendError::new(
                    WireErrorCode::QueueFull,
                    "the daemon request ledger is full; retry after retained outcomes expire",
                ),
            );
        }
        Admission::Fresh if request.name.as_str() == octarium_wire::OPERATION_GIT_CANCEL => {
            // This is a bounded in-memory flag update. Keep it out of the
            // process executor so a saturated set of Git jobs can be stopped.
            let outcome = dispatch::answer(state, origin, &request);
            let retained =
                serde_json::to_value(&outcome).expect("serializable Git cancellation outcome");
            state.ledger().finish(origin, &id, retained);
            writer.send_result(OperationResult::new(id, outcome));
        }
        Admission::Fresh => {
            let job_state = state.clone();
            let job_id = id.clone();
            let job_writer = writer.clone();
            let job = Box::new(move || {
                let outcome = match catch_unwind(AssertUnwindSafe(|| {
                    dispatch::answer(&job_state, origin, &request)
                })) {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        eprintln!(
                            "operation {} panicked; reporting an unknown outcome",
                            job_id.sequence
                        );
                        Outcome::unknown("the daemon operation panicked; its effects are unknown")
                    }
                };
                let retained = match serde_json::to_value(&outcome) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("retaining outcome for {}: {error}", job_id.sequence);
                        serde_json::to_value(Outcome::unknown(format!(
                            "the daemon could not encode its outcome: {error}"
                        )))
                        .unwrap_or(serde_json::Value::Null)
                    }
                };
                job_state.ledger().finish(origin, &job_id, retained);
                job_state.finish_one();
                job_writer.send_result(OperationResult::new(job_id, outcome));
            });
            if let Err(error) = state.execute(job) {
                state.ledger().abandon(origin, &id);
                writer.send_failed(id, error);
            }
        }
    }
}

fn replay(id: octarium_protocol::RequestId, outcome: serde_json::Value) -> OperationResult {
    match serde_json::from_value::<Outcome>(outcome) {
        Ok(outcome) => OperationResult::new(id, outcome),
        Err(error) => OperationResult::new(
            id,
            Outcome::failed(octarium_protocol::ErrorBody::new(
                "decode_failed",
                format!("the retained outcome could not be decoded: {error}"),
            )),
        ),
    }
}

fn close_lane(
    closed: &AtomicBool,
    shutdown: &Mutex<Option<Box<dyn Transport>>>,
    reason: CloseReason,
    error: Option<&TransportError>,
) -> bool {
    if closed.swap(true, Ordering::AcqRel) {
        return false;
    }
    if reason == CloseReason::EndOfStream {
        crate::logging::client_disconnected(crate::logging::Lane::Business, reason.label());
    } else {
        crate::logging::connection_failed(crate::logging::Lane::Business, reason.label(), error);
    }
    if let Some(mut lane) = shutdown.lock_or_recover().take() {
        let _ = lane.shutdown();
    }
    true
}

#[cfg(test)]
mod tests {
    mod payload;
    mod resync;
    mod writer;

    use std::{num::NonZeroUsize, sync::mpsc::RecvTimeoutError};

    use octarium_api::{
        BackendId, ServiceId,
        events::{BackendEvent, EventHub},
    };
    use octarium_protocol::{FrameHeader, HEADER_BYTES};

    use super::*;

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
            pongs: Arc::new(PongQueue::new()),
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
            pongs: Arc::new(PongQueue::new()),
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
        let workspace = octarium_wire::WireWorkspaceKey {
            backend: "test".into(),
            workspace: "workspace".into(),
        };
        let other_workspace = octarium_wire::WireWorkspaceKey {
            backend: "test".into(),
            workspace: "other".into(),
        };
        let session = octarium_wire::WireSessionKey {
            workspace: workspace.clone(),
            session: "session".into(),
        };
        let other_session = octarium_wire::WireSessionKey {
            workspace: other_workspace.clone(),
            session: "other".into(),
        };
        let file = octarium_wire::WireFileKey {
            workspace: workspace.clone(),
            file: octarium_wire::WireWorkspaceFileId::new("notes.txt").expect("a file id"),
        };
        let other_file = octarium_wire::WireFileKey {
            workspace: other_workspace.clone(),
            file: octarium_wire::WireWorkspaceFileId::new("notes.txt").expect("a file id"),
        };

        let workspace_sub = [WireSubscriptionResource::Workspace(workspace.clone())];
        let session_sub = [WireSubscriptionResource::Session(session.clone())];
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::WireResourceKey::Workspace {
                workspace: workspace.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &session_sub,
            &octarium_wire::WireResourceKey::Workspace {
                workspace: workspace.clone(),
            }
        ));
        assert!(!diagnostic_requested(
            &session_sub,
            &octarium_wire::WireResourceKey::Workspace {
                workspace: other_workspace.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &session_sub,
            &octarium_wire::WireResourceKey::Session {
                session: session.clone(),
            }
        ));
        assert!(!diagnostic_requested(
            &workspace_sub,
            &octarium_wire::WireResourceKey::Session {
                session: other_session.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::WireResourceKey::File { file: file.clone() }
        ));
        assert!(!diagnostic_requested(
            &workspace_sub,
            &octarium_wire::WireResourceKey::File {
                file: other_file.clone(),
            }
        ));
        assert!(diagnostic_requested(
            &workspace_sub,
            &octarium_wire::WireResourceKey::Backend {
                backend: octarium_wire::WireBackendId {
                    value: "test".into(),
                },
            }
        ));
    }
}
