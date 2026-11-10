//! Correlated request/response exchange over one split transport.
//!
//! Reads run on a dedicated thread so results for concurrent operations arrive
//! even while another caller is waiting; every request is keyed by its protocol
//! id and only the matching result releases the waiter.
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use octarium_api::{BackendError, ErrorCode};
use octarium_protocol::{
    CHUNK_REASSEMBLY_TIMEOUT, ChannelId, ChunkAssembler, ChunkFrame, ChunkTarget, CodecError,
    ErrorBody, FrameKind, Hello, OperationName, OperationRequest, OperationResult, Outcome,
    RequestId, ServerIdentity, deserialize, encode, serialize, split,
};
use octarium_transport::{HandshakeError, Transport, TransportError};
use octarium_wire::{
    OPERATION_BOOTSTRAP, OPERATION_SUBSCRIBE, OPERATION_UNSUBSCRIBE, OPERATION_WORKSPACE_ACQUIRE,
    OPERATION_WORKSPACE_POLL, OPERATION_WORKSPACE_RESOLVE, OPERATION_WORKSPACE_RETIRE,
    WIRE_SCHEMA_VERSION, WireBackendError, WireBootstrap, WireErrorCode, WireResync,
    WireSubscribeReply, WireSubscribeResult, WireSubscriptionEvent, WireSubscriptionResource,
    WireUnsubscribed, WireWorkspaceDefinition, WireWorkspaceKey, WireWorkspacePoll,
};

use super::connection::{Connection, ConnectionError};

/// Longest a client waits for a single operation result.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(130);
/// How often workspace composition is polled while the client waits.
const ACQUIRE_POLL: Duration = Duration::from_millis(10);
/// Longest a client waits for a workspace slot to compose.
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(60);
/// A client refuses new calls instead of retaining an unbounded waiter map.
const MAX_PENDING: usize = 256;
/// Control traffic starts above this base so its connection-scoped sequence
/// space stays disjoint from `Backend` request ids, which are sent verbatim and
/// therefore must be addressable by `request.cancel` / `request.outcome`.
const CONTROL_SEQUENCE_BASE: u64 = 1 << 40;
/// Events buffered per subscription before the caller is told to resync.
pub const MAX_SUBSCRIPTION_EVENTS: usize = 64;

/// One frame delivered to a subscription consumer.
#[derive(Clone, Debug)]
pub enum SubscriptionFrame {
    Event(WireSubscriptionEvent),
    Resync(WireResync),
    Closed(String),
}

struct SubscriptionQueueState {
    frames: VecDeque<SubscriptionFrame>,
    last_event_revision: u64,
    resync_barrier: Option<u64>,
}

struct SubscriptionQueue {
    id: u64,
    state: Mutex<SubscriptionQueueState>,
}

impl SubscriptionQueue {
    fn new(id: u64) -> Self {
        Self {
            id,
            state: Mutex::new(SubscriptionQueueState {
                frames: VecDeque::new(),
                last_event_revision: 0,
                resync_barrier: None,
            }),
        }
    }

    fn push(&self, frame: SubscriptionFrame) {
        let mut state = self.state.lock().expect("subscription mutex poisoned");
        match frame {
            SubscriptionFrame::Event(event) => {
                state.last_event_revision = state.last_event_revision.max(event.revision);
                if state
                    .resync_barrier
                    .is_some_and(|revision| event.revision <= revision)
                {
                    return;
                }
                if state.frames.len() >= MAX_SUBSCRIPTION_EVENTS {
                    state.frames.clear();
                    let revision = state.last_event_revision;
                    state.resync_barrier = Some(revision);
                    state
                        .frames
                        .push_back(SubscriptionFrame::Resync(WireResync {
                            subscription: self.id,
                            revision,
                            reason: "the client buffer overflowed; resnapshot this subscription"
                                .to_owned(),
                        }));
                    // The event that overflowed the queue is represented by
                    // the resnapshot at or after this revision. Delivering it
                    // after the barrier would contradict the barrier.
                    return;
                }
                state.frames.push_back(SubscriptionFrame::Event(event));
            }
            SubscriptionFrame::Resync(resync) => {
                state.last_event_revision = state.last_event_revision.max(resync.revision);
                state.resync_barrier = Some(resync.revision);
                state.frames.retain(|frame| match frame {
                    SubscriptionFrame::Event(event) => event.revision > resync.revision,
                    SubscriptionFrame::Resync(_) | SubscriptionFrame::Closed(_) => true,
                });
                state.frames.push_back(SubscriptionFrame::Resync(resync));
            }
            SubscriptionFrame::Closed(reason) => {
                state.frames.clear();
                state.resync_barrier = None;
                state.frames.push_back(SubscriptionFrame::Closed(reason));
            }
        }
    }

    fn pop(&self) -> Option<SubscriptionFrame> {
        let mut state = self.state.lock().expect("subscription mutex poisoned");
        let frame = state.frames.pop_front();
        if matches!(frame, Some(SubscriptionFrame::Resync(_))) {
            state.resync_barrier = None;
        }
        frame
    }
}

/// A live server subscription whose events are demultiplexed by the reader.
pub struct RemoteSubscription {
    client: Arc<RemoteClient>,
    id: u64,
    queue: Arc<SubscriptionQueue>,
    stopped: AtomicBool,
}

impl RemoteSubscription {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn try_next(&self) -> Option<SubscriptionFrame> {
        self.queue.pop()
    }

    /// Ask the daemon to stop the subscription and wait for its acknowledgement.
    pub fn unsubscribe(&mut self) -> Result<WireUnsubscribed, RemoteError> {
        self.stopped.store(true, Ordering::Release);
        self.client
            .subscriptions
            .lock()
            .expect("subscriptions mutex poisoned")
            .remove(&self.id);
        self.client.unsubscribe(self.id)
    }
}

impl Drop for RemoteSubscription {
    fn drop(&mut self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        self.client
            .subscriptions
            .lock()
            .expect("subscriptions mutex poisoned")
            .remove(&self.id);
        // Best effort: the server also drops the subscription when the
        // connection closes, so a lost acknowledgement cannot leak it forever.
        let _ = self.client.send_without_wait(
            OPERATION_UNSUBSCRIBE,
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "subscription": self.id }),
        );
    }
}

/// Why a live daemon connection stopped being usable.
///
/// This is deliberately neutral: desktop code can choose to reconnect, show
/// the reason, or keep an uncertain in-flight result unresolved. The client
/// never replays a command on its behalf.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InvalidationReason {
    /// The daemon closed the socket or the operating system reported EOF.
    EndOfStream,
    /// The daemon sent bytes this client could not accept.
    Protocol,
    /// The daemon epoch changed; the old service identity is no longer valid.
    StaleEpoch,
    /// The transport failed for a reason other than an orderly EOF.
    Transport,
    /// A workspace observation bridge failed while the transport may be live.
    ObservationFailed,
}

impl InvalidationReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EndOfStream => "end-of-stream",
            Self::Protocol => "protocol",
            Self::StaleEpoch => "stale-epoch",
            Self::Transport => "transport",
            Self::ObservationFailed => "observation-failed",
        }
    }
}

/// A surfaced invalidation with the reason and the daemon's detail text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invalidation {
    pub reason: InvalidationReason,
    pub detail: String,
}

/// Why a remote client could not complete an exchange.
#[derive(Debug)]
pub enum RemoteError {
    Transport(TransportError),
    Protocol(CodecError),
    Handshake(HandshakeError),
    Operation(BackendError),
    Decode(serde_json::Error),
    Timeout,
    ComposeTimeout { workspace: String, seconds: u64 },
    Startup(String),
    Management(octarium_daemon_manager::ManagementError),
    Unauthorized(String),
    PendingFull { limit: usize },
    Oversized { limit: u64 },
    Unsupported(String),
    Closed(String),
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(error) => write!(formatter, "the daemon lane failed: {error}"),
            Self::Protocol(error) => write!(formatter, "the daemon frame was refused: {error}"),
            Self::Handshake(error) => write!(formatter, "the daemon handshake failed: {error}"),
            Self::Operation(error) => {
                write!(formatter, "the daemon refused the operation: {error}")
            }
            Self::Decode(error) => {
                write!(formatter, "the daemon answer could not be read: {error}")
            }
            Self::Timeout => {
                formatter.write_str("the daemon did not answer before the client deadline")
            }
            Self::ComposeTimeout { workspace, seconds } => write!(
                formatter,
                "workspace {workspace} did not compose within {seconds}s"
            ),
            Self::Startup(detail) => {
                write!(formatter, "starting the local daemon failed: {detail}")
            }
            Self::Management(error) => error.fmt(formatter),
            Self::Unauthorized(detail) => formatter.write_str(detail),
            Self::PendingFull { limit } => write!(
                formatter,
                "the client already waits for {limit} daemon answers; finish or drop one first"
            ),
            Self::Oversized { limit } => write!(
                formatter,
                "the request is larger than the {limit}-byte chunked-operation limit"
            ),
            Self::Unsupported(detail) => formatter.write_str(detail),
            Self::Closed(detail) => formatter.write_str(detail),
        }
    }
}

impl std::error::Error for RemoteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(error) => Some(error),
            Self::Protocol(error) => Some(error),
            Self::Handshake(error) => Some(error),
            Self::Operation(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Management(error) => Some(error),
            Self::Timeout
            | Self::ComposeTimeout { .. }
            | Self::Startup(_)
            | Self::Unauthorized(_)
            | Self::PendingFull { .. }
            | Self::Oversized { .. }
            | Self::Unsupported(_)
            | Self::Closed(_) => None,
        }
    }
}

impl From<TransportError> for RemoteError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}
impl From<CodecError> for RemoteError {
    fn from(error: CodecError) -> Self {
        Self::Protocol(error)
    }
}
impl From<HandshakeError> for RemoteError {
    fn from(error: HandshakeError) -> Self {
        Self::Handshake(error)
    }
}
impl From<serde_json::Error> for RemoteError {
    fn from(error: serde_json::Error) -> Self {
        Self::Decode(error)
    }
}
impl From<WireBackendError> for RemoteError {
    fn from(error: WireBackendError) -> Self {
        Self::Operation(error.to_api())
    }
}

/// One live connection to a daemon, shared by every remote backend it serves.
pub struct RemoteClient {
    writer: Mutex<Box<dyn Transport>>,
    session: octarium_transport::Session,
    next_sequence: AtomicU64,
    next_subscription: AtomicU64,
    pending: Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
    closed: Arc<Mutex<Option<String>>>,
    invalidation: Arc<Mutex<Option<Invalidation>>>,
    subscriptions: Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
}

impl RemoteClient {
    /// Complete the handshake, start the reader and fetch the served catalog.
    pub fn connect(
        transport: impl Transport + 'static,
        hello: &Hello,
    ) -> Result<(Arc<Self>, WireBootstrap), RemoteError> {
        let connection = Connection::open(transport, hello)?;
        let writer = connection.try_clone_transport().ok_or_else(|| {
            RemoteError::Unsupported(
                "this transport cannot be split into read and write halves".to_owned(),
            )
        })?;
        let session = connection.session().clone();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(Mutex::new(None));
        let invalidation = Arc::new(Mutex::new(None));
        let subscriptions = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let reader_closed = closed.clone();
        let reader_invalidation = invalidation.clone();
        let reader_subscriptions = subscriptions.clone();
        thread::Builder::new()
            .name("octarium-client-reader".to_owned())
            .spawn(move || {
                reader_loop(
                    connection,
                    reader_pending,
                    reader_closed,
                    reader_invalidation,
                    reader_subscriptions,
                )
            })
            .map_err(|error| RemoteError::Closed(format!("starting the reader failed: {error}")))?;
        let client = Arc::new(Self {
            writer: Mutex::new(writer),
            session,
            next_sequence: AtomicU64::new(CONTROL_SEQUENCE_BASE),
            next_subscription: AtomicU64::new(0),
            pending,
            closed,
            invalidation,
            subscriptions,
        });
        let bootstrap = (|| {
            let bootstrap: WireBootstrap =
                client.call(OPERATION_BOOTSTRAP, serde_json::json!({}))?;
            bootstrap.check_schema()?;
            Ok::<_, RemoteError>(bootstrap)
        })();
        match bootstrap {
            Ok(bootstrap) => Ok((client, bootstrap)),
            Err(error) => {
                // The detached reader owns another socket clone. Dropping just
                // this writer cannot terminate it after bootstrap refusal.
                client.disconnect("backend bootstrap was refused");
                Err(error)
            }
        }
    }

    pub fn session(&self) -> &octarium_transport::Session {
        &self.session
    }

    pub fn server(&self) -> &ServerIdentity {
        &self.session.server
    }

    /// Highest payload schema both peers can decode.
    pub fn schema(&self) -> u32 {
        self.session.wire_schema
    }

    /// Send one operation and return its completed body.
    pub fn call<T: serde::de::DeserializeOwned>(
        &self,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<T, RemoteError> {
        let value = self.call_value(operation, arguments)?;
        Ok(serde_json::from_value(value)?)
    }

    /// Send one operation using the caller's sequence. The `Backend` adapter
    /// passes its request-id sequence so `cancel` and retained outcomes address
    /// exactly the operation the observer holds.
    pub fn call_at<T: serde::de::DeserializeOwned>(
        &self,
        sequence: u64,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<T, RemoteError> {
        let value = self.call_value_at(sequence, operation, arguments)?;
        Ok(serde_json::from_value(value)?)
    }

    /// Send one operation and return its completed body without interpreting it.
    pub fn call_value(
        &self,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, RemoteError> {
        let sequence = self.next_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        self.call_value_at(sequence, operation, arguments)
    }

    fn call_value_at(
        &self,
        sequence: u64,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, RemoteError> {
        if let Some(reason) = self.closed_reason() {
            return Err(RemoteError::Closed(reason));
        }
        let name = OperationName::new(operation)
            .map_err(|error| RemoteError::Unsupported(error.to_string()))?;
        let id = RequestId::new(
            self.session.server.backend_id.clone(),
            self.session.server.epoch,
            sequence,
        );
        let request = OperationRequest {
            id: id.clone(),
            name,
            arguments,
        };
        let frames = request_frames(&request, &self.session.limits)?;
        let (sender, receiver) = mpsc::channel();
        {
            let mut pending = self.pending.lock().expect("pending mutex poisoned");
            if pending.len() >= MAX_PENDING {
                return Err(RemoteError::PendingFull { limit: MAX_PENDING });
            }
            pending.insert(id.clone(), sender);
        }
        if let Some(reason) = self.closed_reason() {
            self.pending
                .lock()
                .expect("pending mutex poisoned")
                .remove(&id);
            return Err(RemoteError::Closed(reason));
        }
        let mut writer = self.writer.lock().expect("writer mutex poisoned");
        for frame in frames {
            if let Err(error) = writer.send(&frame) {
                drop(writer);
                self.pending
                    .lock()
                    .expect("pending mutex poisoned")
                    .remove(&id);
                return Err(RemoteError::Transport(error));
            }
        }
        drop(writer);
        let result = match receiver.recv_timeout(CALL_TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                self.pending
                    .lock()
                    .expect("pending mutex poisoned")
                    .remove(&id);
                return Err(RemoteError::Timeout);
            }
        };
        let result = completed_body(result);
        if let Err(RemoteError::Operation(error)) = &result
            && error.code == ErrorCode::StaleService
        {
            let reason = format!(
                "the daemon no longer serves this client epoch; reconnect and resnapshot: {}",
                error.detail
            );
            self.mark_invalidated(InvalidationReason::StaleEpoch, reason.clone());
            return Err(RemoteError::Closed(reason));
        }
        result
    }

    /// Resolve a registered project root to its workspace identity.
    pub fn resolve_workspace(
        &self,
        root: &std::path::Path,
    ) -> Result<WireWorkspaceDefinition, RemoteError> {
        let arguments = serde_json::json!({
            "root": root.to_string_lossy(),
        });
        self.call(OPERATION_WORKSPACE_RESOLVE, arguments)
    }

    /// Retain a workspace slot and return the identity that owns its service.
    pub fn acquire_workspace(
        &self,
        workspace: &WireWorkspaceKey,
    ) -> Result<octarium_api::ServiceId, RemoteError> {
        let mut poll = self.call::<WireWorkspacePoll>(
            OPERATION_WORKSPACE_ACQUIRE,
            serde_json::json!({ "workspace": workspace }),
        )?;
        let started = std::time::Instant::now();
        loop {
            match poll {
                WireWorkspacePoll::Ready { service, .. } => return Ok(service.to_api()?),
                WireWorkspacePoll::Pending { ticket } => {
                    if started.elapsed() >= ACQUIRE_TIMEOUT {
                        return Err(RemoteError::ComposeTimeout {
                            workspace: workspace.workspace.clone(),
                            seconds: ACQUIRE_TIMEOUT.as_secs(),
                        });
                    }
                    thread::sleep(ACQUIRE_POLL);
                    poll = self.call(
                        OPERATION_WORKSPACE_POLL,
                        serde_json::json!({ "ticket": ticket }),
                    )?;
                }
                WireWorkspacePoll::Failed { error, .. } => {
                    return Err(RemoteError::Operation(error.to_api()));
                }
            }
        }
    }

    /// Open a bounded stream subscription for one acquired workspace.
    ///
    /// Events are demultiplexed by the reader thread, so a subscription never
    /// steals another operation's result. The daemon sends a snapshot in the
    /// reply and revisioned events after it; a resync asks the caller to
    /// resnapshot because events were dropped.
    pub fn subscribe(
        self: &Arc<Self>,
        workspace: &WireWorkspaceKey,
        resources: Vec<WireSubscriptionResource>,
    ) -> Result<(WireSubscribeReply, RemoteSubscription), RemoteError> {
        let id = self.next_subscription.fetch_add(1, Ordering::Relaxed) + 1;
        let queue = Arc::new(SubscriptionQueue::new(id));
        self.subscriptions
            .lock()
            .expect("subscriptions mutex poisoned")
            .insert(id, queue.clone());
        let arguments = serde_json::json!({
            "schema": WIRE_SCHEMA_VERSION,
            "workspace": workspace,
            "subscription": id,
            "resources": resources,
        });
        let reply: WireSubscribeReply = match self.call(OPERATION_SUBSCRIBE, arguments) {
            Ok(reply) => reply,
            Err(error) => {
                self.subscriptions
                    .lock()
                    .expect("subscriptions mutex poisoned")
                    .remove(&id);
                return Err(error);
            }
        };
        if let WireSubscribeResult::Failed { error } = &reply.result {
            self.subscriptions
                .lock()
                .expect("subscriptions mutex poisoned")
                .remove(&id);
            return Err(RemoteError::Operation(error.to_api()));
        }
        if let WireSubscribeResult::Snapshot { snapshot } = &reply.result
            && snapshot.subscription != id
        {
            self.subscriptions
                .lock()
                .expect("subscriptions mutex poisoned")
                .remove(&id);
            return Err(RemoteError::Unsupported(
                "the daemon answered a different subscription id".to_owned(),
            ));
        }
        Ok((
            reply,
            RemoteSubscription {
                client: self.clone(),
                id,
                queue,
                stopped: AtomicBool::new(false),
            },
        ))
    }

    fn unsubscribe(&self, id: u64) -> Result<WireUnsubscribed, RemoteError> {
        self.call(
            OPERATION_UNSUBSCRIBE,
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "subscription": id }),
        )
    }

    /// Send a request without registering a pending reply. Payloads that do
    /// not fit one control frame use the same adaptive chunking as
    /// [`Self::call_value_at`].
    pub(crate) fn send_without_wait(
        &self,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<(), RemoteError> {
        if let Some(reason) = self.closed_reason() {
            return Err(RemoteError::Closed(reason));
        }
        let name = OperationName::new(operation)
            .map_err(|error| RemoteError::Unsupported(error.to_string()))?;
        let sequence = self.next_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let id = RequestId::new(
            self.session.server.backend_id.clone(),
            self.session.server.epoch,
            sequence,
        );
        let request = OperationRequest {
            id,
            name,
            arguments,
        };
        let frames = request_frames(&request, &self.session.limits)?;
        let mut writer = self.writer.lock().expect("writer mutex poisoned");
        for frame in frames {
            writer.send(&frame).map_err(RemoteError::Transport)?;
        }
        Ok(())
    }

    /// Fail closed after an uncertain resource registration or withdrawal.
    /// The daemon reclaims connection-owned interests on EOF; accepted business
    /// work is not cancelled or replayed.
    pub(crate) fn disconnect(&self, reason: &str) {
        self.mark_invalidated(InvalidationReason::Transport, reason.to_owned());
        let _ = self
            .writer
            .lock()
            .expect("writer mutex poisoned")
            .shutdown();
    }

    pub fn closed_reason(&self) -> Option<String> {
        self.closed.lock().expect("closed mutex poisoned").clone()
    }

    /// The typed reason this connection became unusable, if it has.
    pub fn invalidation(&self) -> Option<Invalidation> {
        self.invalidation
            .lock()
            .expect("invalidation mutex poisoned")
            .clone()
    }

    fn mark_closed(&self, reason: &str) {
        let mut closed = self.closed.lock().expect("closed mutex poisoned");
        if closed.is_none() {
            *closed = Some(reason.to_owned());
        }
    }

    fn mark_invalidated(&self, reason: InvalidationReason, detail: String) {
        self.mark_closed(&detail);
        let mut invalidation = self
            .invalidation
            .lock()
            .expect("invalidation mutex poisoned");
        if invalidation.is_none() {
            *invalidation = Some(Invalidation { reason, detail });
        }
    }

    /// Drop one observation lease without stopping daemon-owned execution.
    pub fn release_workspace(&self, workspace: &WireWorkspaceKey) -> Result<(), RemoteError> {
        self.call::<octarium_wire::WireRetired>(
            octarium_wire::OPERATION_WORKSPACE_RELEASE,
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "workspace": workspace }),
        )?;
        Ok(())
    }

    /// Explicitly retire a workspace. Not a connection-close operation.
    pub fn retire_workspace(&self, workspace: &WireWorkspaceKey) -> Result<(), RemoteError> {
        self.call::<octarium_wire::WireRetired>(
            OPERATION_WORKSPACE_RETIRE,
            serde_json::json!({ "workspace": workspace }),
        )?;
        Ok(())
    }
}

fn request_frames(
    request: &OperationRequest,
    limits: &octarium_protocol::Limits,
) -> Result<Vec<Vec<u8>>, RemoteError> {
    match encode(FrameKind::Request, ChannelId::CONTROL, request, limits) {
        Ok(frame) => Ok(vec![frame]),
        Err(CodecError::FrameTooLarge { .. }) => {
            let bytes = serialize(request)?;
            if bytes.len() as u64 > u64::from(limits.max_chunked_bytes) {
                return Err(RemoteError::Oversized {
                    limit: u64::from(limits.max_chunked_bytes),
                });
            }
            let chunks = split(
                ChunkTarget::Request(request.id.clone()),
                request.id.sequence,
                &bytes,
            )
            .map_err(|error| match error {
                octarium_protocol::ChunkError::Oversized { limit, .. } => {
                    RemoteError::Oversized { limit }
                }
                other => {
                    RemoteError::Unsupported(format!("the request could not be chunked: {other}"))
                }
            })?;
            chunks
                .into_iter()
                .map(|chunk| {
                    encode(FrameKind::Chunk, ChannelId::CONTROL, &chunk, limits)
                        .map_err(RemoteError::Protocol)
                })
                .collect()
        }
        Err(error) => Err(RemoteError::Protocol(error)),
    }
}

fn completed_body(result: OperationResult) -> Result<serde_json::Value, RemoteError> {
    match result.outcome {
        Outcome::Completed { body } => Ok(body),
        Outcome::Failed { error } => Err(RemoteError::Operation(operation_error(error))),
        Outcome::Cancelled => Err(RemoteError::Operation(BackendError::new(
            ErrorCode::Cancelled,
            "the daemon cancelled this operation",
        ))),
        Outcome::Unknown { reason } => Err(RemoteError::Operation(BackendError::new(
            ErrorCode::UnknownOutcome,
            reason,
        ))),
    }
}

fn operation_error(error: ErrorBody) -> BackendError {
    let raw = error.code.as_str();
    let (code, detail) = match WireErrorCode::from_name(raw) {
        Some(code) => (code, error.message),
        None => (
            WireErrorCode::SynchronizationFailed,
            format!(
                "the daemon returned an unknown wire error code {raw:?}: {}",
                error.message
            ),
        ),
    };
    WireBackendError::new(code, detail).to_api()
}

fn deliver_result(
    result: OperationResult,
    pending: &Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
) {
    if let Some(sender) = pending
        .lock()
        .expect("pending mutex poisoned")
        .remove(&result.id)
    {
        let _ = sender.send(result);
    }
}

fn deliver_event(
    event: WireSubscriptionEvent,
    subscriptions: &Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
) {
    if let Some(queue) = subscriptions
        .lock()
        .expect("subscriptions mutex poisoned")
        .get(&event.subscription)
    {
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
            if let Some(sender) = pending.lock().expect("pending mutex poisoned").remove(id) {
                let _ = sender.send(OperationResult::new(id.clone(), Outcome::unknown(detail)));
            }
        }
        ChunkTarget::Request(id) => {
            eprintln!("discarding an abandoned request upload {}", id.sequence);
        }
        ChunkTarget::Event(subscription) => {
            if let Some(queue) = subscriptions
                .lock()
                .expect("subscriptions mutex poisoned")
                .get(subscription)
            {
                queue.push(SubscriptionFrame::Resync(WireResync {
                    subscription: *subscription,
                    revision: 0,
                    reason: detail,
                }));
            }
        }
    }
}

fn invalidation_reason(error: &ConnectionError) -> InvalidationReason {
    match error {
        ConnectionError::Transport(TransportError::Closed) => InvalidationReason::EndOfStream,
        ConnectionError::Protocol(_) | ConnectionError::UnexpectedFrame { .. } => {
            InvalidationReason::Protocol
        }
        ConnectionError::Transport(_) => InvalidationReason::Transport,
    }
}

fn reader_loop(
    mut connection: Connection,
    pending: Arc<Mutex<HashMap<RequestId, mpsc::Sender<OperationResult>>>>,
    closed: Arc<Mutex<Option<String>>>,
    invalidation: Arc<Mutex<Option<Invalidation>>>,
    subscriptions: Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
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
                        if let Some(queue) = subscriptions
                            .lock()
                            .expect("subscriptions mutex poisoned")
                            .get(&resync.subscription)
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
                *closed.lock().expect("closed mutex poisoned") = Some(reason.clone());
                *invalidation.lock().expect("invalidation mutex poisoned") = Some(Invalidation {
                    reason: invalidated,
                    detail: reason.clone(),
                });
                let waiters: Vec<_> = pending
                    .lock()
                    .expect("pending mutex poisoned")
                    .drain()
                    .collect();
                for (id, sender) in waiters {
                    let _ = sender.send(OperationResult::new(id, Outcome::unknown(reason.clone())));
                }
                let queues: Vec<_> = subscriptions
                    .lock()
                    .expect("subscriptions mutex poisoned")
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

/// Build the default hello a local desktop client sends.
pub fn hello(client_name: &str, client_version: &str) -> Hello {
    Hello {
        version: octarium_protocol::PROTOCOL_VERSION,
        wire_schema_min: octarium_wire::MIN_WIRE_SCHEMA_VERSION,
        wire_schema_max: octarium_wire::WIRE_SCHEMA_VERSION,
        client: octarium_protocol::ClientIdentity {
            name: client_name.to_owned(),
            version: client_version.to_owned(),
        },
        limits: octarium_protocol::Limits::default(),
        credential: None,
    }
}

/// Build a hello carrying the user token beside `socket`. Missing or insecure
/// token files surface as a typed unauthorized error before any connection is
/// made; this helper never falls back to an unauthenticated hello.
pub fn hello_for_socket(
    socket: &std::path::Path,
    client_name: &str,
    client_version: &str,
) -> Result<Hello, RemoteError> {
    let credential = octarium_bootstrap::read_token(socket).map_err(|error| {
        RemoteError::Unauthorized(format!(
            "cannot read the daemon token beside {}: {error}; start the daemon or remove a stale socket",
            socket.display()
        ))
    })?;
    let mut hello = hello(client_name, client_version);
    hello.credential = Some(credential);
    Ok(hello)
}

#[cfg(test)]
mod tests {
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
            wire_schema: 8,
        };
        let client = RemoteClient {
            writer: Mutex::new(Box::new(CapturedFrames(frames.clone()))),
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
}
