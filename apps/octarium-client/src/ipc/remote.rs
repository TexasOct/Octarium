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
    CHUNK_REASSEMBLY_TIMEOUT, ChannelId, ChunkAssembler, ChunkTarget, CodecError, ErrorBody,
    FrameKind, Hello, HistoryData, OperationName, OperationRequest, OperationResult, Outcome,
    RequestId, ServerIdentity, deserialize, encode, serialize, split_borrowed,
};
use octarium_sync::PoisonExt;
use octarium_transport::{
    DuplexTransport, FrameLane, HandshakeError, Transport, TransportError, connect_with, send_frame,
};
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    catalog::{
        OPERATION_BOOTSTRAP, OPERATION_WORKSPACE_ACQUIRE, OPERATION_WORKSPACE_POLL,
        OPERATION_WORKSPACE_RESOLVE, OPERATION_WORKSPACE_RETIRE, WireBootstrap,
        WireWorkspaceDefinition, WireWorkspacePoll,
    },
    error::{WireBackendError, WireErrorCode},
    ids::WireWorkspaceKey,
    lifecycle::{
        OPERATION_SUBSCRIBE, OPERATION_UNSUBSCRIBE, WireResync, WireSubscribeReply,
        WireSubscribeResult, WireSubscriptionEvent, WireSubscriptionResource, WireUnsubscribed,
    },
};

use super::dial::connection::{Connection, ConnectionError};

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

mod heartbeat;
mod reader;
mod subscription;
pub use heartbeat::{LinkHealth, LinkHealthSnapshot};
#[cfg(test)]
use reader::invalidation_reason;
use reader::reader_loop;
use subscription::SubscriptionQueue;
pub use subscription::{RemoteSubscription, SubscriptionFrame};

#[cfg(test)]
mod tests;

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
    /// Typed API cause when an observation or operation supplied one. Detail
    /// remains presentation-only and must never be parsed or durably logged.
    pub error_code: Option<ErrorCode>,
    pub detail: String,
}

/// First terminal cause wins, including when a later socket EOF is merely the
/// consequence of an earlier epoch refusal or explicit disconnect.
fn record_invalidation(
    invalidation: &Mutex<Option<Invalidation>>,
    closed: &Mutex<Option<String>>,
    failure: Invalidation,
) -> Invalidation {
    let failure = invalidation
        .lock_or_recover()
        .get_or_insert(failure)
        .clone();
    closed
        .lock_or_recover()
        .get_or_insert_with(|| failure.detail.clone());
    failure
}

/// Publish the terminal cause before waking any consumer. Both writer and
/// reader failures use this path: adapters may not provide a shutdown wakeup,
/// and pending originals must become Unknown even before the reader sees EOF.
fn invalidate_lane(
    pending: &Mutex<PendingCalls>,
    closed: &Mutex<Option<String>>,
    invalidation: &Mutex<Option<Invalidation>>,
    subscriptions: &Mutex<HashMap<u64, Arc<SubscriptionQueue>>>,
    outputs: &super::pty::output::OutputScopes,
    failure: Invalidation,
) {
    let failure = record_invalidation(invalidation, closed, failure);
    // Serialize concurrent reader/writer terminal transitions until all inboxes
    // are revoked and original receipts settled. No output callback runs while
    // holding these locks, and no closed subscriber can pull stale PTY bytes.
    let mut pending = pending.lock_or_recover();
    let wakes = outputs.revoke_all_deferred(&failure.detail);
    for (id, call) in pending.drain() {
        let _ = call.sender.send(Reply::Result(OperationResult::new(
            id,
            Outcome::unknown(failure.detail.clone()),
        )));
    }
    let queues: Vec<_> = subscriptions
        .lock_or_recover()
        .drain()
        .map(|(_, queue)| queue)
        .collect();
    for queue in queues {
        queue.push(SubscriptionFrame::Closed(failure.detail.clone()));
    }
    drop(pending);
    for wake in wakes {
        wake();
    }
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

enum Reply {
    Result(OperationResult),
    History(Vec<u8>),
}

struct PendingCall {
    sender: mpsc::Sender<Reply>,
    // Only a solicited history query may assemble a stream; timeout or lane
    // invalidation drops the partial page along with its waiter.
    history: Option<Vec<u8>>,
}

type PendingCalls = HashMap<RequestId, PendingCall>;

/// One live connection to a daemon, shared by every remote backend it serves.
pub struct RemoteClient {
    writer: Mutex<Box<dyn Transport>>,
    cancel: Arc<Mutex<Box<dyn Transport>>>,
    heartbeat: Arc<Mutex<heartbeat::Heartbeat>>,
    pub(super) output_connector: Option<Arc<dyn octarium_transport::OutputConnector>>,
    pub(super) output_sequence: Mutex<u64>,
    pub(super) output_scopes: Arc<super::pty::output::OutputScopes>,
    session: octarium_transport::Session,
    next_sequence: AtomicU64,
    next_subscription: AtomicU64,
    stream_delta: AtomicBool,
    pending: Arc<Mutex<PendingCalls>>,
    closed: Arc<Mutex<Option<String>>>,
    invalidation: Arc<Mutex<Option<Invalidation>>>,
    subscriptions: Arc<Mutex<HashMap<u64, Arc<SubscriptionQueue>>>>,
}

impl RemoteClient {
    /// Complete the handshake, start the reader and fetch the served catalog.
    pub fn connect(
        transport: impl DuplexTransport,
        hello: &Hello,
    ) -> Result<(Arc<Self>, WireBootstrap), RemoteError> {
        Self::connect_with_output(transport, hello, None)
    }

    pub(super) fn connect_with_output(
        transport: impl DuplexTransport,
        hello: &Hello,
        output_connector: Option<Arc<dyn octarium_transport::OutputConnector>>,
    ) -> Result<(Arc<Self>, WireBootstrap), RemoteError> {
        Self::connect_lane(
            transport.into_lane(Duration::from_secs(2))?,
            hello,
            output_connector,
        )
    }

    /// Run the application protocol over native, independently owned I/O.
    /// No socket cloning or transport-specific addressing is required here.
    pub fn connect_lane(
        mut lane: FrameLane,
        hello: &Hello,
        output_connector: Option<Arc<dyn octarium_transport::OutputConnector>>,
    ) -> Result<(Arc<Self>, WireBootstrap), RemoteError> {
        let session = match connect_with(&mut lane, hello) {
            Ok((session, _)) => session,
            Err(error) => {
                let _ = lane.shutdown();
                return Err(error.into());
            }
        };
        let FrameLane {
            reader,
            writer,
            cancel,
        } = lane;
        let connection = Connection::from_parts(reader, session.clone());
        let cancel = Arc::new(Mutex::new(cancel));
        let reader_cancel = cancel.clone();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(Mutex::new(None));
        let invalidation = Arc::new(Mutex::new(None));
        let subscriptions = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let reader_server = session.server.clone();
        let reader_closed = closed.clone();
        let reader_invalidation = invalidation.clone();
        let reader_subscriptions = subscriptions.clone();
        let output_scopes = Arc::new(super::pty::output::OutputScopes::default());
        let reader_outputs = output_scopes.clone();
        let heartbeat = Arc::new(Mutex::new(heartbeat::Heartbeat::new(Instant::now())));
        let reader_heartbeat = heartbeat.clone();
        thread::Builder::new()
            .name("octarium-client-reader".to_owned())
            .spawn(move || {
                reader_loop(
                    connection,
                    reader::ReaderState {
                        pending: reader_pending,
                        server: reader_server,
                        closed: reader_closed,
                        invalidation: reader_invalidation,
                        subscriptions: reader_subscriptions,
                        outputs: reader_outputs,
                        heartbeat: reader_heartbeat,
                        cancel: reader_cancel,
                    },
                )
            })
            .map_err(|error| {
                let _ = cancel.lock_or_recover().shutdown();
                RemoteError::Closed(format!("starting the reader failed: {error}"))
            })?;
        let client = Arc::new(Self {
            writer: Mutex::new(writer),
            cancel,
            heartbeat,
            output_connector,
            output_sequence: Mutex::new(0),
            output_scopes,
            session,
            next_sequence: AtomicU64::new(CONTROL_SEQUENCE_BASE),
            next_subscription: AtomicU64::new(0),
            stream_delta: AtomicBool::new(false),
            pending,
            closed,
            invalidation,
            subscriptions,
        });
        if let Err(error) = heartbeat::spawn(&client) {
            client.disconnect("heartbeat monitor could not start");
            return Err(error);
        }
        let bootstrap = (|| {
            let bootstrap: WireBootstrap =
                client.call(OPERATION_BOOTSTRAP, serde_json::json!({}))?;
            bootstrap.check_schema()?;
            Ok::<_, RemoteError>(bootstrap)
        })();
        match bootstrap {
            Ok(bootstrap) => {
                client.stream_delta.store(
                    bootstrap
                        .capabilities
                        .features
                        .iter()
                        .any(|feature| feature == octarium_wire::session::FEATURE_STREAM_DELTA),
                    Ordering::Relaxed,
                );
                Ok((client, bootstrap))
            }
            Err(error) => {
                // A detached reader owns independent native I/O. Dropping just
                // the writer need not terminate it after bootstrap refusal.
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
        let sequence = self.next_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        self.call_at(sequence, operation, arguments)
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
        match self.call_reply_at(sequence, operation, arguments)? {
            Reply::Result(result) => Ok(serde_json::from_value(self.checked_body(result)?)?),
            Reply::History(bytes) => Ok(serde_json::from_slice(&bytes)?),
        }
    }

    /// Send one operation and return its completed body without interpreting it.
    pub fn call_value(
        &self,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, RemoteError> {
        let sequence = self.next_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        self.call_at(sequence, operation, arguments)
    }

    fn call_reply_at(
        &self,
        sequence: u64,
        operation: &str,
        arguments: serde_json::Value,
    ) -> Result<Reply, RemoteError> {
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
        let history = operation == octarium_wire::catalog::OPERATION_QUERY
            && arguments["query"]["kind"].as_str() == Some("session_history_page");
        let request = OperationRequest {
            id: id.clone(),
            name,
            arguments,
        };
        let frames = request_frames(&request, &self.session.limits)?;
        let (sender, receiver) = mpsc::channel();
        {
            let mut pending = self.pending.lock_or_recover();
            if pending.len() >= MAX_PENDING {
                return Err(RemoteError::PendingFull { limit: MAX_PENDING });
            }
            if pending.contains_key(&id) {
                return Err(RemoteError::Unsupported(
                    "request sequence is already in flight".into(),
                ));
            }
            pending.insert(
                id.clone(),
                PendingCall {
                    sender,
                    history: history.then(Vec::new),
                },
            );
        }
        if let Some(reason) = self.closed_reason() {
            self.pending.lock_or_recover().remove(&id);
            return Err(RemoteError::Closed(reason));
        }
        if let Err(error) = self.send_frames(frames) {
            self.pending.lock_or_recover().remove(&id);
            return Err(error);
        }
        let result = match receiver.recv_timeout(CALL_TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                self.pending.lock_or_recover().remove(&id);
                return Err(RemoteError::Timeout);
            }
        };
        Ok(result)
    }

    fn checked_body(&self, result: OperationResult) -> Result<serde_json::Value, RemoteError> {
        let result = completed_body(result);
        if let Err(RemoteError::Operation(error)) = &result
            && error.code == ErrorCode::StaleService
        {
            let reason = format!(
                "the daemon no longer serves this client epoch; reconnect and resnapshot: {}",
                error.detail
            );
            self.mark_invalidated(
                InvalidationReason::StaleEpoch,
                Some(error.code),
                reason.clone(),
            );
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
                WireWorkspacePoll::Ready { service, .. } => {
                    let service = service.to_api()?;
                    self.output_scopes
                        .acquired(workspace.to_api().map_err(RemoteError::from)?);
                    return Ok(service);
                }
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
        self.subscribe_mode(
            workspace,
            resources,
            octarium_wire::lifecycle::WireSubscriptionMode::Full,
        )
    }

    /// Independent observation facts, not a canonical backend snapshot.
    pub fn subscribe_windowed(
        self: &Arc<Self>,
        workspace: &WireWorkspaceKey,
        resources: Vec<WireSubscriptionResource>,
    ) -> Result<(WireSubscribeReply, RemoteSubscription), RemoteError> {
        self.subscribe_mode(
            workspace,
            resources,
            octarium_wire::lifecycle::WireSubscriptionMode::Windowed,
        )
    }

    pub fn subscribe_metadata(
        self: &Arc<Self>,
        workspace: &WireWorkspaceKey,
        resources: Vec<WireSubscriptionResource>,
    ) -> Result<(WireSubscribeReply, RemoteSubscription), RemoteError> {
        self.subscribe_mode(
            workspace,
            resources,
            octarium_wire::lifecycle::WireSubscriptionMode::Metadata,
        )
    }

    fn subscribe_mode(
        self: &Arc<Self>,
        workspace: &WireWorkspaceKey,
        resources: Vec<WireSubscriptionResource>,
        mode: octarium_wire::lifecycle::WireSubscriptionMode,
    ) -> Result<(WireSubscribeReply, RemoteSubscription), RemoteError> {
        let id = self.next_subscription.fetch_add(1, Ordering::Relaxed) + 1;
        let queue = Arc::new(SubscriptionQueue::new(id));
        self.subscriptions
            .lock_or_recover()
            .insert(id, queue.clone());
        let arguments = serde_json::to_value(octarium_wire::lifecycle::WireSubscribeRequest {
            schema: WIRE_SCHEMA_VERSION,
            workspace: workspace.clone(),
            subscription: id,
            resources,
            mode,
            stream_delta: mode == octarium_wire::lifecycle::WireSubscriptionMode::Windowed
                && self.stream_delta.load(Ordering::Relaxed),
        })
        .expect("subscribe request contains only serializable values");
        let reply: WireSubscribeReply = match self.call(OPERATION_SUBSCRIBE, arguments) {
            Ok(reply) => reply,
            Err(error) => {
                self.subscriptions.lock_or_recover().remove(&id);
                return Err(error);
            }
        };
        if let WireSubscribeResult::Failed { error } = &reply.result {
            self.subscriptions.lock_or_recover().remove(&id);
            return Err(RemoteError::Operation(error.to_api()));
        }
        let valid = reply.subscription == id
            && match &reply.result {
                WireSubscribeResult::Snapshot { snapshot } => {
                    matches!(
                        mode,
                        octarium_wire::lifecycle::WireSubscriptionMode::Full
                            | octarium_wire::lifecycle::WireSubscriptionMode::Windowed
                    ) && snapshot.subscription == id
                        && &snapshot.workspace == workspace
                }
                WireSubscribeResult::MetadataSnapshot { snapshot } => {
                    mode == octarium_wire::lifecycle::WireSubscriptionMode::Metadata
                        && snapshot.subscription == id
                        && &snapshot.workspace == workspace
                }
                WireSubscribeResult::Failed { .. } => false,
            };
        if !valid {
            self.subscriptions.lock_or_recover().remove(&id);
            return Err(RemoteError::Unsupported(
                "the daemon answered a different subscription identity, scope, or mode".to_owned(),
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
    /// [`Self::call_at`].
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
        self.send_frames(frames)
    }

    fn send_frames(&self, frames: Vec<Vec<u8>>) -> Result<(), RemoteError> {
        // Keep business batch admission ordered. Only the single pending
        // heartbeat may use a complete-frame boundary; another request cannot
        // interleave its chunks by racing for this mutex.
        let mut writer = self.writer.lock_or_recover();
        for frame in frames {
            if let Some(reason) = self.closed_reason() {
                return Err(RemoteError::Closed(reason));
            }
            let sent = (|| {
                self.send_pending_probe(writer.as_mut())
                    .map_err(RemoteError::Transport)?;
                // Ping IO can race the reader's terminal transition. Never
                // start another business frame after that observed fence.
                if let Some(reason) = self.closed_reason() {
                    return Err(RemoteError::Closed(reason));
                }
                send_frame(
                    writer.as_mut(),
                    &frame,
                    octarium_transport::FRAME_WRITE_TIMEOUT,
                )
                .map_err(RemoteError::Transport)
            })();
            match sent {
                Err(RemoteError::Transport(error)) => {
                    // Fence before releasing the writer, but run consumer
                    // wakeups only after unlocking it: callbacks may reenter.
                    self.record_write_failure();
                    drop(writer);
                    self.disconnect("request or heartbeat frame write failed");
                    return Err(RemoteError::Transport(error));
                }
                Err(error) => return Err(error),
                Ok(()) => {}
            }
            // Once the final frame has been sent, the original reply owns its
            // outcome even if a following EOF has already fenced this lane.
        }
        Ok(())
    }

    fn record_write_failure(&self) {
        record_invalidation(
            &self.invalidation,
            &self.closed,
            Invalidation {
                reason: InvalidationReason::Transport,
                error_code: None,
                detail: "request frame write failed".into(),
            },
        );
    }

    /// Fail closed after an uncertain resource registration or withdrawal.
    /// The daemon reclaims connection-owned interests on EOF; accepted business
    /// work is not cancelled or replayed.
    pub(crate) fn disconnect(&self, reason: &str) {
        self.mark_invalidated(InvalidationReason::Transport, None, reason.to_owned());
    }

    pub fn closed_reason(&self) -> Option<String> {
        self.closed.lock_or_recover().clone()
    }

    /// The typed reason this connection became unusable, if it has.
    pub fn invalidation(&self) -> Option<Invalidation> {
        self.invalidation.lock_or_recover().clone()
    }

    fn mark_invalidated(
        &self,
        reason: InvalidationReason,
        error_code: Option<ErrorCode>,
        detail: String,
    ) {
        invalidate_lane(
            &self.pending,
            &self.closed,
            &self.invalidation,
            &self.subscriptions,
            &self.output_scopes,
            Invalidation {
                reason,
                error_code,
                detail,
            },
        );
        // Publishing an unusable lane must also release native connection custody,
        // including a stale-epoch refusal from a peer that keeps its I/O open.
        let _ = self.cancel.lock_or_recover().shutdown();
    }

    /// Drop one observation lease without stopping daemon-owned execution.
    pub fn release_workspace(&self, workspace: &WireWorkspaceKey) -> Result<(), RemoteError> {
        if let Ok(key) = workspace.to_api() {
            self.output_scopes
                .revoke_workspace(&key, "workspace observation released");
        }
        self.call::<octarium_wire::catalog::WireRetired>(
            octarium_wire::catalog::OPERATION_WORKSPACE_RELEASE,
            serde_json::json!({ "schema": WIRE_SCHEMA_VERSION, "workspace": workspace }),
        )?;
        Ok(())
    }

    /// Explicitly retire a workspace. Not a connection-close operation.
    pub fn retire_workspace(&self, workspace: &WireWorkspaceKey) -> Result<(), RemoteError> {
        if let Ok(key) = workspace.to_api() {
            self.output_scopes
                .revoke_workspace(&key, "workspace observation retired");
        }
        self.call::<octarium_wire::catalog::WireRetired>(
            OPERATION_WORKSPACE_RETIRE,
            serde_json::json!({ "workspace": workspace }),
        )?;
        Ok(())
    }
}

impl Drop for RemoteClient {
    fn drop(&mut self) {
        self.output_scopes
            .revoke_all("daemon connection owner dropped");
        let _ = self.cancel.lock_or_recover().shutdown();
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
            let target = ChunkTarget::Request(request.id.clone());
            let chunks =
                split_borrowed(&target, request.id.sequence, &bytes).map_err(
                    |error| match error {
                        octarium_protocol::ChunkError::Oversized { limit, .. } => {
                            RemoteError::Oversized { limit }
                        }
                        other => RemoteError::Unsupported(format!(
                            "the request could not be chunked: {other}"
                        )),
                    },
                )?;
            chunks
                .into_iter()
                .map(|chunk| {
                    octarium_protocol::encode_chunk(&chunk, limits).map_err(RemoteError::Protocol)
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
