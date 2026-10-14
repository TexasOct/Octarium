//! SessionId-scoped command, response and lifecycle coordinator.
//!
//! `AppView` owns window and workspace orchestration. Each open identity has
//! one controller entry: GPUI resource and panel entities beside a headless
//! `SessionRuntimeHost` for command receipts and lifecycle reservations.
//! The controller adapts those decisions to the Pi supervisor and GPUI.
//!
//! Threading contract:
//!
//! - the UI thread only ever `try_lock`s the shared runtime. A busy mutex
//!   reports [`CommandFeedback::Busy`] instead of stalling a frame;
//! - command delivery is a bounded, non-blocking `try_send` inside the runtime.
//!   A full or disconnected queue becomes typed feedback, and a failed send
//!   neither registers a pending request nor clears a draft;
//! - runtime polling and bounded process shutdown run on worker jobs
//!   ([`WorkerSpawner`]), never on the UI thread;
//! - one drain bounds both worker intake and projection under a best-effort
//!   [`EVENT_BUDGET`] window. A retained poll batch is consumed across frames;
//!   one expensive projection can still exceed the deadline.
//!
//! Stop uses Pi's established `abort` verb. End/close releases an idle runtime
//! without prompting, or asks for Stop and Close vs. Cancel while work is live.
//! Neither operation invents a new RPC verb.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::{AppContext, Entity, Window};
use serde_json::{Value, json};

use crate::domain::{
    ActivityState, ConversationPhase, DiagnosticOrigin, HistoryApplyMode, HistoryEffect,
    RuntimeState, SessionId, SessionSummary,
};
use crate::pi::history::entry::decode_history_batch;
use crate::pi::protocol::{DecodedRecord, PiEvent, RpcResponse};
#[cfg(test)]
use crate::pi::runtime::EventReadyWake;
use crate::pi::runtime::{
    RuntimeCommandError, RuntimeEvent, RuntimeEventKind, RuntimeStatus, RuntimeStopOutcome,
    RuntimeSupervisor,
};
use crate::ui::sessions::panel::SessionPanel;
use crate::ui::sessions::resource::{
    ClosePhase, CloseRequest, ComposerMode, RoutedEvent, SessionResource, StopDirective,
    WorkspaceSwitchCommit, WorkspaceSwitchError, WorkspaceSwitchPrepare,
};

/// Maximum UI-thread time spent projecting a batch. Excess events stay queued.
const EVENT_BUDGET: Duration = Duration::from_millis(4);
/// Maximum events moved from a retained poll batch or projected per drain.
const EVENT_QUOTA: usize = 64;
/// Reserve lifecycle progress independently of a busy event stream.
const LIFECYCLE_QUOTA: usize = 2;

/// Upper bound for one off-thread graceful stop before the runtime forces a kill.
const STOP_TIMEOUT: Duration = Duration::from_millis(750);
/// A start worker may be delayed by filesystem I/O or another session's stop.
/// The UI does not wait indefinitely for either operation.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a command or lifecycle request was refused. Session-scoped so the shell
/// can show a notice on the owning tab without disturbing another session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::ui) enum CommandFeedback {
    /// No tab is open for this session identity.
    NotOpen,
    /// No live runtime is registered for the session.
    NotRunning,
    /// A runtime start request is already in flight (for direct commands).
    Starting,
    /// A prompt or rename was not sent yet. The controller retries bounded
    /// transient refusals on attachment or idle ticks; this is not acceptance.
    Deferred,
    /// Shutdown is in progress; commands must not reach the old process.
    Stopping,
    /// Another thread holds the runtime mutex. The UI thread must not wait.
    Busy,
    /// The runtime command queue is full; nothing was delivered.
    Backpressure,
    /// The runtime's process worker is gone.
    Disconnected,
    /// The command was not a JSON object.
    InvalidCommand,
    /// The extension dialog's deadline already elapsed.
    ExpiredExtension,
    /// There is no pending extension request to answer.
    NoExtensionRequest,
    /// The process could not be started.
    StartFailed(String),
}

impl From<RuntimeCommandError> for CommandFeedback {
    fn from(error: RuntimeCommandError) -> Self {
        match error {
            RuntimeCommandError::NotRunning { .. } => Self::NotRunning,
            RuntimeCommandError::Stopping { .. } => Self::Stopping,
            RuntimeCommandError::Backpressure { .. } => Self::Backpressure,
            RuntimeCommandError::Disconnected { .. } => Self::Disconnected,
            RuntimeCommandError::InvalidCommand => Self::InvalidCommand,
        }
    }
}

/// Whether [`SessionController::open_or_focus`] built a tab or reused one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum OpenResult {
    Opened,
    Focused,
}

/// Outcome of one bounded UI-thread drain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) struct DrainResult {
    /// Events projected onto their owner resources in this call.
    pub processed: usize,
    /// Events still queued for projection or retained in a poll batch.
    pub deferred: usize,
    /// A runtime poll is in flight; its batch arrives on a later drain.
    pub poll_scheduled: bool,
    /// The shell should arrange another frame now for deferred intake,
    /// projection, or lifecycle completions handled in this drain. This is
    /// deliberately *not* set merely because a poll is outstanding: doing so
    /// would spin frames while the worker is quiet. Install
    /// [`SessionController::set_worker_wake`] to wake the UI for a later batch
    /// or lifecycle acknowledgement.
    pub needs_frame: bool,
}

/// Whether a command may be delivered now or the session's runtime start is
/// still pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuntimeReady {
    /// A generation is attached; commands may be delivered.
    Attached,
    /// A start request is scheduled or already in flight. The caller must
    /// retry on a later frame; nothing was spawned or queued twice.
    Starting,
}

/// One completed off-thread runtime start request.
///
/// `token` matches a single [`SessionController::ensure_runtime`] call. Only the
/// outcome whose token still equals the session's in-flight token may attach a
/// generation, so a superseded or post-close result can never revive a runtime.
struct StartOutcome {
    session_id: SessionId,
    token: u64,
    /// The supervisor generation, or the reason the start failed.
    result: Result<u64, String>,
}

/// A closed tab's start request may still create a process on its worker. Keep
/// its identity reserved across close/reopen until that exact generation is
/// reaped, so a new tab cannot attach to it or start a replacement too early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RetiringStart {
    Pending(u64),
    Stopping(u64),
}

use crate::sessions::{DeferredIntent, PromptReceipt, SessionRuntimeHost};
mod settings;

/// Retry only unsent work. The shell's idle tick is 80 ms.
const MAX_INTENT_ATTEMPTS: u8 = 120;
const MAX_START_RETRIES: u8 = 120;

/// Retained state for one open session identity.
///
/// `pending` only receives commands that reached the process worker. A prompt
/// response means *accepted*, not settled; the terminal signal stays the typed
/// `AgentSettled` event routed through the resource.
struct OwnedSession {
    resource: Entity<SessionResource>,
    panel: Entity<SessionPanel>,
    host: SessionRuntimeHost<CommandFeedback>,
    #[cfg(test)]
    pending_rename: Option<PendingRename>,
    open_token: u64,
    catalog_token: u64,
    history_loading: bool,
    history_loaded: bool,
}

#[cfg(test)]
struct PendingRename {
    name: String,
    attempts: u8,
    version: u64,
}

/// Typed result for one workspace-switch preparation request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum WorkspacePrepareOutcome {
    Missing,
    Prepared(WorkspaceSwitchPrepare),
    Stale,
}

/// Typed result for one workspace-switch commit request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum WorkspaceCommitOutcome {
    Missing,
    Stale,
    DecisionRequired,
    Released,
    StopScheduled { generation: u64 },
}

/// Progress of the exact committed session, queried after lifecycle drains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum WorkspaceReleaseProgress {
    Released,
    Stopping { generation: u64 },
    TimedOut { generation: u64 },
    RetiringStart,
    Missing,
    Stale,
    Failed { generation: u64 },
}

/// Preflight for one captured workspace session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum WorkspaceValidateOutcome {
    Ready,
    Missing,
    Stale,
    DecisionRequired,
}

#[derive(Clone, Copy)]
struct WorkspaceCommitRecord {
    generation: Option<u64>,
    progress: WorkspaceReleaseProgress,
}

/// UI-side per-session coordinator.
///
/// `R` is the runtime backend: [`RuntimeSupervisor`] in production, a
/// deterministic fake in tests.
pub(in crate::ui) struct SessionController<R = RuntimeSupervisor> {
    inspections: HashMap<(SessionId, String), inspection::PendingInspection>,
    typed_client: Option<typed_client::TypedSessionClient>,
    backend_authority: Option<authority::BackendAuthority>,
    sessions: HashMap<SessionId, OwnedSession>,
    /// Unsent creation titles survive dormant tab removal in this workspace.
    focused: Option<SessionId>,
    runtime: Arc<Mutex<R>>,
    session_root: PathBuf,
    events: VecDeque<RuntimeEvent>,
    /// One worker batch, retained without copying or projecting it all in one
    /// frame. The poll slot stays occupied until this batch is consumed.
    poll_batch: VecDeque<RuntimeEvent>,
    poll_tx: Sender<(u64, Vec<RuntimeEvent>)>,
    poll_rx: Receiver<(u64, Vec<RuntimeEvent>)>,
    poll_in_flight: bool,
    /// Producer notifications are counted independently of frame tokens. A
    /// token may be consumed while a poll is still in flight; its epoch lets
    /// the empty-poll receiver schedule a replacement without a slow tick.
    event_wake_epoch: Arc<AtomicU64>,
    stop_tx: Sender<RuntimeStopOutcome>,
    stop_rx: Receiver<RuntimeStopOutcome>,
    deferred_stops: VecDeque<RuntimeStopOutcome>,
    start_tx: Sender<StartOutcome>,
    start_rx: Receiver<StartOutcome>,
    deferred_starts: VecDeque<StartOutcome>,
    /// Monotonically increasing start-request token. Every request gets a value
    /// no earlier request shares, so an outcome is matched by identity rather
    /// than by arrival order.
    next_start_token: u64,
    next_load_token: u64,
    load_tx: Sender<opening::LoadOutcome>,
    load_rx: Receiver<opening::LoadOutcome>,
    offline_reader: Option<crate::pi::offline::OfflineReader>,
    retiring_starts: HashMap<SessionId, RetiringStart>,
    /// Only explicit workspace commits may be reported released by the switch
    /// progress API. A missing ID without a matching record is never success.
    workspace_commits: HashMap<SessionId, WorkspaceCommitRecord>,
    workspace_stop_failure_tx: Sender<(SessionId, u64)>,
    workspace_stop_failure_rx: Receiver<(SessionId, u64)>,
    workers: WorkerSpawner,
    /// Off-thread wake that only schedules a future UI drain. It must never
    /// access a GPUI entity or call a frame handler from the worker itself.
    worker_wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Weakly captured by runtime producers, so a late callback after teardown
    /// cannot retain the UI's wake channel or entity.
    #[cfg(test)]
    event_ready_wake: Arc<Mutex<Option<EventReadyWake>>>,
    #[cfg(test)]
    performance: ControllerPerformance,
}

#[cfg(test)]
#[derive(Default)]
struct ControllerPerformance {
    batches: Vec<(usize, Duration)>,
    peak_queue: usize,
    peak_runtime_queue: usize,
}

#[cfg(test)]
pub(in crate::ui) type OpeningJobs = Arc<Mutex<VecDeque<backend::WorkerJob>>>;

impl SessionController<RuntimeSupervisor> {
    /// Bind execution ownership before installing wakes or restoring panels.
    pub(in crate::ui) fn from_backend(
        backend: minipi_api::BackendHandle,
        workspace: minipi_api::WorkspaceKey,
        session_root: PathBuf,
        wake: Option<minipi_api::Wake>,
    ) -> Result<Self, minipi_api::BackendError> {
        let mut controller = Self::with_runtime(
            RuntimeSupervisor::new(RuntimeSupervisor::default_pi_path()),
            WorkerSpawner::threaded(),
            session_root,
        );
        controller.bind_backend_authority(backend, workspace, wake)?;
        Ok(controller)
    }

    /// Controls only worker scheduling and catalog I/O in app integration tests.
    /// Jobs still run the production reader, result channel and runtime owner.
    #[cfg(test)]
    pub(in crate::ui) fn with_opening_io(
        supervisor: RuntimeSupervisor,
        session_root: PathBuf,
        reader: crate::pi::offline::OfflineReader,
        jobs: OpeningJobs,
    ) -> Self {
        let mut controller =
            Self::with_runtime(supervisor, WorkerSpawner::queued(jobs), session_root);
        controller.offline_reader = Some(reader);
        controller
    }

    /// Production constructor. `session_root` is the Pi session directory used
    /// for sessions this controller starts itself.
    #[cfg(test)]
    pub(in crate::ui) fn new(supervisor: RuntimeSupervisor, session_root: PathBuf) -> Self {
        let mut controller =
            Self::with_runtime(supervisor, WorkerSpawner::threaded(), session_root);
        // Test runtimes use injected catalogs, never the developer's SDK stores.
        controller.offline_reader = (!cfg!(test)).then(|| {
            Arc::new(crate::pi::offline::read_settings) as crate::pi::offline::OfflineReader
        });
        controller
    }
}

mod authority;
pub(in crate::ui) use authority::{CloseDecisionStatus, CloseIntentKey};
mod backend;
mod commands;
mod inspection;
pub(in crate::ui) use inspection::{InspectionDispatchState, SubagentInspectionSink};
mod lifecycle;
mod opening;
mod projection;
mod runtime;
pub(in crate::ui) mod typed_client;
use backend::{SessionRuntime, WorkerSpawner};
pub(in crate::ui) use typed_client::TypedCatalogOutcome;

impl<R: SessionRuntime + 'static> SessionController<R> {
    fn with_runtime(runtime: R, workers: WorkerSpawner, session_root: PathBuf) -> Self {
        let (poll_tx, poll_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let (start_tx, start_rx) = mpsc::channel();
        let (load_tx, load_rx) = mpsc::channel();
        let (workspace_stop_failure_tx, workspace_stop_failure_rx) = mpsc::channel();
        Self {
            inspections: HashMap::new(),
            typed_client: None,
            backend_authority: None,
            sessions: HashMap::new(),
            focused: None,
            runtime: Arc::new(Mutex::new(runtime)),
            session_root,
            events: VecDeque::new(),
            poll_batch: VecDeque::new(),
            poll_tx,
            poll_rx,
            poll_in_flight: false,
            event_wake_epoch: Arc::new(AtomicU64::new(0)),
            stop_tx,
            stop_rx,
            deferred_stops: VecDeque::new(),
            start_tx,
            start_rx,
            deferred_starts: VecDeque::new(),
            next_start_token: 0,
            next_load_token: 0,
            load_tx,
            load_rx,
            offline_reader: None,
            retiring_starts: HashMap::new(),
            workspace_commits: HashMap::new(),
            workspace_stop_failure_tx,
            workspace_stop_failure_rx,
            workers,
            worker_wake: None,
            #[cfg(test)]
            event_ready_wake: Arc::new(Mutex::new(None)),
            #[cfg(test)]
            performance: ControllerPerformance::default(),
        }
    }

    #[cfg(test)]
    pub(in crate::ui) fn bind_typed_client(
        &mut self,
        backend: minipi_api::BackendHandle,
        workspace: minipi_api::WorkspaceKey,
        wake: Option<minipi_api::Wake>,
    ) -> Result<(), minipi_api::BackendError> {
        if self.backend_authority.is_some() {
            return Err(minipi_api::BackendError::new(
                minipi_api::ErrorCode::Busy,
                "Backend command authority is already bound",
            ));
        }
        let mut client = typed_client::TypedSessionClient::new(backend, workspace, wake)?;
        match client.bootstrap() {
            Ok(_) => {}
            Err(error) if error.code == minipi_api::ErrorCode::Busy => {}
            Err(error) => return Err(error),
        }
        self.typed_client = Some(client);
        Ok(())
    }

    pub(in crate::ui) fn typed_client_scope(
        &self,
    ) -> Option<(&minipi_api::WorkspaceKey, &minipi_api::ServiceId)> {
        self.typed_client
            .as_ref()
            .map(|client| (client.workspace(), client.service()))
    }

    pub(in crate::ui) fn typed_backend_handle(&self) -> Option<minipi_api::BackendHandle> {
        self.typed_client.as_ref().map(|client| client.backend())
    }

    /// Initial session histories/settings have settled, including visible failures.
    /// The shell separately owns catalog discovery and saved-tab resolution.
    pub(in crate::ui) fn initial_sessions_ready(&self) -> bool {
        #[cfg(test)]
        if self.backend_authority.is_none() {
            // Explicit predecessor controllers derive readiness from their
            // real queued history jobs; backend startup keeps its stricter gate.
            return self.sessions.values().all(|owned| !owned.history_loading);
        }
        self.sessions
            .values()
            .all(|owned| owned.history_loaded && !owned.history_loading)
    }

    pub(in crate::ui) fn opening_binding<C: AppContext>(
        &self,
        id: &SessionId,
        cx: &C,
    ) -> Option<(u64, Option<minipi_api::identity::RuntimeLease>)> {
        self.resource(id)?.read_with(cx, |resource, _| {
            resource.typed_observation().and_then(|observation| {
                observation
                    .opening_incarnation
                    .map(|incarnation| (incarnation, observation.lease.clone()))
            })
        })
    }

    #[cfg(test)]
    pub(in crate::ui) fn readiness_diagnostic<C: AppContext>(&self, cx: &C) -> String {
        format!(
            "{:?}",
            self.sessions
                .iter()
                .map(|(id, owned)| (
                    id,
                    owned.history_loaded,
                    owned.history_loading,
                    &owned.host.last_feedback,
                    owned
                        .resource
                        .read_with(cx, |resource, _| resource.typed_observation().map(
                            |observation| (observation.cursor.clone(), observation.initial_ready)
                        ))
                ))
                .collect::<Vec<_>>()
        )
    }

    pub(in crate::ui) fn opening_binding_observed<C: AppContext>(
        &self,
        id: &SessionId,
        cx: &C,
    ) -> bool {
        self.resource(id).is_some_and(|resource| {
            resource.read_with(cx, |resource, _| resource.typed_observation().is_some())
        })
    }

    /// Observation loss cannot cancel original commands or runtime ownership.
    /// Returning bootstraps a current atomic snapshot without command replay.
    pub(in crate::ui) fn suspend_backend_observations(&mut self) {
        if let Some(client) = self.typed_client.as_mut() {
            client.refresh_observations();
        }
    }

    pub(in crate::ui) fn detach_typed_client(&mut self) {
        if self.backend_authority.is_some() {
            return;
        }
        self.typed_client = None;
    }

    pub(in crate::ui) fn discover_typed_catalog(
        &mut self,
        generation: u64,
    ) -> Result<(), minipi_api::BackendError> {
        self.typed_client
            .as_mut()
            .ok_or_else(|| {
                minipi_api::BackendError::new(
                    minipi_api::ErrorCode::NotFound,
                    "no typed catalog binding",
                )
            })?
            .start_catalog(generation)
    }

    pub(in crate::ui) fn poll_typed_catalog(&mut self) -> Option<TypedCatalogOutcome> {
        self.typed_client.as_mut()?.take_catalog()
    }

    /// Installs the same thread-safe wake for completed workers and newly
    /// enqueued runtime events. Installation takes the runtime lock on a worker,
    /// never on GPUI's thread (a stop/start may currently hold that lock).
    /// The callback must only schedule a future UI drain; it runs on the
    /// worker/producer and must not touch GPUI entities directly. The shell's
    /// capacity-one wake channel coalesces notifications. `DrainResult` reports
    /// deferred work that needs another frame; empty polls do not spin frames.
    #[cfg(test)]
    pub(in crate::ui) fn set_worker_wake(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.worker_wake = Some(Arc::clone(&wake));
        if self.backend_authority.is_some() {
            return;
        }
        *self
            .event_ready_wake
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = Some(wake);
        let weak_wake = Arc::downgrade(&self.event_ready_wake);
        let weak_epoch = Arc::downgrade(&self.event_wake_epoch);
        let event_wake: EventReadyWake = Arc::new(move || {
            let (Some(slot), Some(epoch)) = (weak_wake.upgrade(), weak_epoch.upgrade()) else {
                return;
            };
            // Record an enqueue even if its capacity-one frame token is
            // already pending. Never borrow the controller or touch GPUI here.
            epoch.fetch_add(1, Ordering::SeqCst);
            let wake = slot
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone();
            if let Some(wake) = wake {
                wake();
            }
        });
        // Fast path avoids an extra worker when the runtime is free, without
        // waiting for a slow poll/start/stop on GPUI's thread.
        if let Ok(mut runtime) = self.runtime.try_lock() {
            runtime.set_event_ready_wake(Some(event_wake));
            return;
        }
        let runtime = Arc::clone(&self.runtime);
        let weak_wake = Arc::downgrade(&self.event_ready_wake);
        self.workers.spawn(Box::new(move || {
            let Ok(mut runtime) = runtime.lock() else {
                return;
            };
            // Drop may have occurred while we waited for a slow stop/start.
            if weak_wake.upgrade().is_none() {
                runtime.set_event_ready_wake(None);
                return;
            }
            runtime.set_event_ready_wake(Some(event_wake));
        }));
    }

    /// Most recent programmatically selected session, independent of which
    /// dock groups currently mount their streams.
    pub(in crate::ui) fn focused(&self) -> Option<&SessionId> {
        self.focused.as_ref()
    }

    /// The retained resource for an open identity, if any.
    pub(in crate::ui) fn resource(&self, id: &SessionId) -> Option<&Entity<SessionResource>> {
        self.sessions.get(id).map(|owned| &owned.resource)
    }

    /// The retained dock adapter for an open identity, if any.
    pub(in crate::ui) fn panel(&self, id: &SessionId) -> Option<&Entity<SessionPanel>> {
        self.sessions.get(id).map(|owned| &owned.panel)
    }

    /// Most recent refusal for this session, cleared by a successful send.
    #[cfg(test)]
    pub(in crate::ui) fn feedback(&self, id: &SessionId) -> Option<&CommandFeedback> {
        self.sessions.get(id)?.host.last_feedback.as_ref()
    }

    /// Test inspection of the deferred prompt. The panel retains its composer
    /// draft; the controller owns the retry and only clears a matching slot.
    #[cfg(test)]
    pub(in crate::ui) fn pending_prompt(&self, id: &SessionId) -> Option<PromptReceipt> {
        let pending = self.sessions.get(id)?.host.pending_prompt.as_ref()?;
        let DeferredIntent::Prompt {
            text,
            images,
            queue,
            mode,
        } = &pending.intent;
        Some(PromptReceipt {
            version: pending.version,
            text: text.clone(),
            images: images.clone(),
            queue: *queue,
            mode: *mode,
            request_id: None,
        })
    }

    /// Test inspection of a transport-accepted retry. Production uses this
    /// receipt in `submit_prompt` to avoid resending the same deferred version;
    /// acceptance still does not mean the agent turn has settled.
    #[cfg(test)]
    pub(in crate::ui) fn last_prompt_delivery(&self, id: &SessionId) -> Option<&PromptReceipt> {
        self.sessions.get(id)?.host.last_prompt_delivery.as_ref()
    }

    /// True while a tab with this identity is open.
    pub(in crate::ui) fn is_open(&self, id: &SessionId) -> bool {
        self.sessions.contains_key(id)
    }

    /// Number of open session tabs.
    #[cfg(test)]
    pub(in crate::ui) fn open_count(&self) -> usize {
        self.sessions.len()
    }

    /// Identities retained by this controller, including sessions absent from
    /// the shell's catalog (for example, a restored or controller-only tab).
    pub(in crate::ui) fn open_ids(&self) -> Vec<SessionId> {
        self.sessions.keys().cloned().collect()
    }

    /// Opens a tab for `summary` or focuses the retained one.
    ///
    /// The caller owns pane selection and native focus. This method never
    /// builds a second resource, panel, or runtime for an existing identity.
    pub(in crate::ui) fn open_or_focus<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        let id = summary.id.clone();
        let result = self.open_retained(summary, window, cx);
        self.focus(&id, cx);
        result
    }

    /// Retains a dock-managed session without overriding its group's activation.
    pub(in crate::ui) fn open_retained<C: AppContext>(
        &mut self,
        summary: SessionSummary,
        window: &mut Window,
        cx: &mut C,
    ) -> OpenResult {
        let id = summary.id.clone();
        if self.sessions.contains_key(&id) {
            OpenResult::Focused
        } else {
            self.workspace_commits.remove(&id);
            self.next_load_token += 1;
            let open_token = self.next_load_token;
            let resource = cx.new(|_| SessionResource::new(summary));
            let panel = cx.new(|cx| SessionPanel::new(id.clone(), resource.clone(), window, cx));
            self.sessions.insert(
                id.clone(),
                OwnedSession {
                    resource,
                    panel,
                    host: SessionRuntimeHost::default(),
                    #[cfg(test)]
                    pending_rename: None,
                    open_token,
                    catalog_token: 0,
                    history_loading: false,
                    history_loaded: false,
                },
            );
            if self.backend_authority.is_some() {
                self.open_backend_session(&id, cx);
            } else {
                self.load_history(&id, cx);
                self.load_offline_settings(&id, cx);
            }
            OpenResult::Opened
        }
    }

    /// Records selection while the dock owns presentation activation. Other
    /// displayed sessions keep their resource and panel mount state.
    pub(in crate::ui) fn focus_docked(&mut self, id: &SessionId) -> bool {
        if !self.sessions.contains_key(id) {
            return false;
        }
        self.focused = Some(id.clone());
        true
    }

    pub(in crate::ui) fn observation_history_loading(&self, id: &SessionId) -> bool {
        self.sessions
            .get(id)
            .is_some_and(|owned| owned.history_loading)
    }

    /// Exclusively activates `id` for a host without a dock. Dock-managed panels
    /// receive independent activation from their tab groups instead.
    pub(in crate::ui) fn focus<C: AppContext>(&mut self, id: &SessionId, cx: &mut C) -> bool {
        if !self.sessions.contains_key(id) {
            return false;
        }
        if self.focused.as_ref() != Some(id)
            && let Some(previous) = self.focused.clone().and_then(|previous| {
                self.sessions
                    .get(&previous)
                    .map(|owned| owned.resource.clone())
            })
        {
            previous.update(cx, |resource, cx| {
                resource.set_active(false);
                cx.notify();
            });
        }
        self.focused = Some(id.clone());
        if let Some(resource) = self.sessions.get(id).map(|owned| owned.resource.clone()) {
            resource.update(cx, |resource, cx| {
                resource.set_active(true);
                cx.notify();
            });
        }
        true
    }

    fn lock_ui(&self) -> Result<std::sync::MutexGuard<'_, R>, CommandFeedback> {
        self.runtime.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => CommandFeedback::Busy,
            TryLockError::Poisoned(_) => CommandFeedback::Disconnected,
        })
    }
}

fn response_text_list(data: &Value, key: &str) -> String {
    data.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests;
