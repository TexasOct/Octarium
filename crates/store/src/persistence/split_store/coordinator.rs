use std::{
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use super::finalization::{AsyncWorkerHandle, WorkerHandle};

use crate::persistence::{
    ClientPreferenceStore, ClientPreferences, UiMetadataStore, UiStateV3,
    preferences::client_store::ClientStateUpdate,
};
#[cfg(any(test, feature = "test-support"))]
use crate::workspaces::dock::WorkspaceSnapshot;

pub const DEFAULT_PERSISTENCE_DEBOUNCE: Duration = Duration::from_millis(300);
pub const DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PersistenceEvent {
    Persisted {
        revision: u64,
        path: PathBuf,
    },
    Failed {
        revision: u64,
        path: PathBuf,
        error: String,
    },
}

impl PersistenceEvent {
    pub fn revision(&self) -> u64 {
        match self {
            Self::Persisted { revision, .. } | Self::Failed { revision, .. } => *revision,
        }
    }
}

enum WorkerCommand {
    #[cfg(test)]
    Pause {
        entered: Sender<()>,
        resume: Receiver<()>,
    },
    Schedule {
        revision: u64,
        state: Box<UiStateV3>,
    },
    Flush(Sender<Result<u64, String>>),
    Shutdown(Sender<Result<u64, String>>),
}

#[derive(Clone)]
pub(super) struct WriterEvidence {
    pub(super) logger: Option<octarium_logging::Logger>,
    owner: u64,
    persisted_revision: u64,
}
impl Default for WriterEvidence {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            logger: None,
            owner: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            persisted_revision: 0,
        }
    }
}
impl WriterEvidence {
    pub(super) fn context(
        &self,
        logger: &octarium_logging::Logger,
    ) -> octarium_logging::LogContext {
        let reference = logger
            .reference(
                octarium_logging::IdentityKind::Operation,
                None,
                &format!("preference-writer:{}", self.owner),
            )
            .expect("bounded writer");
        octarium_logging::LogContext::new()
            .with_reference(octarium_logging::IdentityKind::Operation, reference)
    }
}
pub struct PersistenceCoordinator {
    logger: std::sync::Arc<std::sync::Mutex<WriterEvidence>>,
    commands: Option<Sender<WorkerCommand>>,
    events: Receiver<PersistenceEvent>,
    worker: Option<JoinHandle<()>>,
    next_revision: u64,
    shutdown_reply: Option<Receiver<Result<u64, String>>>,
    shutdown_result: Option<Result<u64, String>>,
}

/// Final result of consuming a persistence coordinator during application close.
///
/// `begin_finalization` retains the original worker through terminal delivery.
/// Its successful result requires physical join within the captured deadline;
/// timeout and failure remain immutable through late cleanup. The legacy
/// consuming `finalize` API retains its acknowledgement-only behavior and must
/// not be used for native-close physical retirement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PersistenceFinalizeOutcome {
    Persisted { revision: u64 },
    Failed { error: String },
    TimedOut,
}

impl PersistenceCoordinator {
    pub fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.logger.lock().unwrap_or_else(|p| p.into_inner()).logger = logger;
    }
    /// Transfer the original writer and any already-issued shutdown to one
    /// nonblocking owner. The caller's absolute deadline is never renewed.
    pub fn begin_finalization(
        mut self,
        deadline: Instant,
    ) -> super::finalization::PersistenceFinalization {
        if self.shutdown_reply.is_none()
            && self.shutdown_result.is_none()
            && let Some(commands) = self.commands.take()
        {
            let (sender, receiver) = mpsc::channel();
            if commands.send(WorkerCommand::Shutdown(sender)).is_ok() {
                self.shutdown_reply = Some(receiver);
            } else {
                self.shutdown_result = Some(Err("persistence worker is unavailable".into()));
            }
        }
        self.commands = None;
        super::finalization::PersistenceFinalization(
            super::finalization::WriterRetirement::new(
                self.worker.take(),
                self.shutdown_reply.take(),
                self.shutdown_result.take(),
                deadline,
                self.next_revision.saturating_sub(1),
                "persistence",
            )
            .with_writer_evidence(
                self.logger
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
        )
    }

    #[cfg(test)]
    fn test_fixture(
        commands: Option<Sender<WorkerCommand>>,
        events: Receiver<PersistenceEvent>,
        worker: Option<JoinHandle<()>>,
        next_revision: u64,
    ) -> Self {
        Self {
            logger: Default::default(),
            commands,
            events,
            worker,
            next_revision,
            shutdown_reply: None,
            shutdown_result: None,
        }
    }

    pub fn new(store: UiMetadataStore) -> Self {
        Self::with_debounce(store, DEFAULT_PERSISTENCE_DEBOUNCE)
    }

    pub fn with_debounce(store: UiMetadataStore, debounce: Duration) -> Self {
        let logger = std::sync::Arc::new(std::sync::Mutex::new(WriterEvidence::default()));
        let worker_logger = logger.clone();
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("octarium-ui-persistence".into())
            .spawn(move || {
                drop(worker_logger);
                persistence_worker(store, debounce, command_rx, event_tx)
            })
            .expect("persistence worker thread must start");
        Self {
            logger,
            commands: Some(command_tx),
            events: event_rx,
            worker: Some(worker),
            next_revision: 1,
            shutdown_reply: None,
            shutdown_result: None,
        }
    }

    pub fn schedule(&mut self, state: UiStateV3) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "persistence worker has already shut down".to_owned())?
            .send(WorkerCommand::Schedule {
                revision,
                state: Box::new(state),
            })
            .map_err(|_| "persistence worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    pub fn try_recv(&self) -> Option<PersistenceEvent> {
        self.events.try_recv().ok()
    }

    #[cfg(test)]
    pub(in crate::persistence) fn pause_worker(&self) -> Sender<()> {
        let (entered, ready) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        self.commands
            .as_ref()
            .unwrap()
            .send(WorkerCommand::Pause {
                entered,
                resume: paused,
            })
            .unwrap();
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        resume
    }

    #[cfg(test)]
    pub(in crate::persistence) fn wait_for_event(
        &self,
        timeout: Duration,
    ) -> Result<PersistenceEvent, RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }

    pub fn flush(&self, timeout: Duration) -> Result<u64, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(|| "persistence worker has already shut down".to_owned())?
            .send(WorkerCommand::Flush(reply_tx))
            .map_err(|_| "persistence worker is unavailable".to_owned())?;
        reply_rx
            .recv_timeout(timeout)
            .map_err(|_| "timed out waiting for GUI metadata flush".to_owned())?
    }

    /// Consumes the coordinator and requests one final worker flush with one
    /// total deadline.
    ///
    /// The worker owns serialization and file I/O. This call only sends the
    /// shutdown request and waits for its result. If the deadline expires, the
    /// worker handle is detached and `Drop` cannot retry or extend the wait.
    pub fn finalize(mut self, timeout: Duration) -> PersistenceFinalizeOutcome {
        let Some(commands) = self.commands.take() else {
            return match self.shutdown_result.take() {
                Some(Ok(revision)) => PersistenceFinalizeOutcome::Persisted { revision },
                Some(Err(error)) => PersistenceFinalizeOutcome::Failed { error },
                None => PersistenceFinalizeOutcome::Failed {
                    error: "persistence worker is unavailable".to_owned(),
                },
            };
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        if commands.send(WorkerCommand::Shutdown(reply_tx)).is_err() {
            self.worker = None;
            return PersistenceFinalizeOutcome::Failed {
                error: "persistence worker is unavailable".to_owned(),
            };
        }
        drop(commands);

        match reply_rx.recv_timeout(timeout) {
            Ok(Ok(revision)) => {
                // Sending the reply is the worker's last action. Detaching the
                // finished handle avoids an additional unbounded join after the
                // caller's single deadline has been satisfied.
                self.worker = None;
                PersistenceFinalizeOutcome::Persisted { revision }
            }
            Ok(Err(error)) => {
                self.worker = None;
                PersistenceFinalizeOutcome::Failed { error }
            }
            Err(RecvTimeoutError::Timeout) => {
                // Dropping a JoinHandle detaches the worker. Clear every owned
                // handle first so Drop cannot send or await another shutdown.
                self.worker = None;
                self.shutdown_reply = None;
                PersistenceFinalizeOutcome::TimedOut
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.worker = None;
                PersistenceFinalizeOutcome::Failed {
                    error: "persistence worker stopped without reporting shutdown".to_owned(),
                }
            }
        }
    }

    pub fn shutdown(&mut self, timeout: Duration) -> Result<u64, String> {
        if let Some(result) = &self.shutdown_result {
            return result.clone();
        }
        if self.shutdown_reply.is_none() {
            let Some(commands) = self.commands.take() else {
                return Err("persistence worker is unavailable".to_owned());
            };
            let (reply_tx, reply_rx) = mpsc::channel();
            if commands.send(WorkerCommand::Shutdown(reply_tx)).is_err() {
                let result = Err("persistence worker is unavailable".to_owned());
                self.shutdown_result = Some(result.clone());
                self.join_worker()?;
                return result;
            }
            drop(commands);
            self.shutdown_reply = Some(reply_rx);
        }

        let result = match self
            .shutdown_reply
            .as_ref()
            .expect("shutdown receiver was initialized")
            .recv_timeout(timeout)
        {
            Ok(result) => {
                self.shutdown_reply = None;
                self.join_worker()?;
                result
            }
            Err(RecvTimeoutError::Timeout) => {
                return Err("timed out waiting for GUI metadata shutdown".to_owned());
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.shutdown_reply = None;
                self.join_worker()?;
                Err("persistence worker stopped without reporting shutdown".to_owned())
            }
        };
        self.shutdown_result = Some(result.clone());
        result
    }

    fn join_worker(&mut self) -> Result<(), String> {
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "persistence worker panicked during shutdown".to_owned())?;
        }
        Ok(())
    }
}

impl Drop for PersistenceCoordinator {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.shutdown(DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT);
        }
    }
}

fn persistence_worker(
    store: UiMetadataStore,
    debounce: Duration,
    commands: Receiver<WorkerCommand>,
    events: Sender<PersistenceEvent>,
) {
    let mut pending: Option<(u64, UiStateV3)> = None;
    let mut last_persisted = 0;
    let mut deadline: Option<Instant> = None;
    loop {
        let command = match deadline {
            Some(at) => match commands.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match commands.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            },
        };
        match command {
            #[cfg(test)]
            Some(WorkerCommand::Pause { entered, resume }) => {
                let _ = entered.send(());
                let _ = resume.recv_timeout(Duration::from_secs(5));
            }
            Some(WorkerCommand::Schedule { revision, state }) => {
                pending = Some((revision, *state));
                deadline = Some(Instant::now() + debounce);
            }
            Some(WorkerCommand::Flush(reply)) => {
                deadline = None;
                let result = persist_pending(&store, &events, &mut pending, &mut last_persisted);
                let _ = reply.send(result);
            }
            Some(WorkerCommand::Shutdown(reply)) => {
                let result = persist_pending(&store, &events, &mut pending, &mut last_persisted);
                let _ = reply.send(result);
                break;
            }
            None => {
                deadline = None;
                let _ = persist_pending(&store, &events, &mut pending, &mut last_persisted);
            }
        }
    }
}

fn persist_pending(
    store: &UiMetadataStore,
    events: &Sender<PersistenceEvent>,
    pending: &mut Option<(u64, UiStateV3)>,
    last_persisted: &mut u64,
) -> Result<u64, String> {
    let Some((revision, state)) = pending.as_ref() else {
        return Ok(*last_persisted);
    };
    let revision = *revision;
    match store.save(state) {
        Ok(()) => {
            *pending = None;
            *last_persisted = revision;
            let _ = events.send(PersistenceEvent::Persisted {
                revision,
                path: store.path().to_path_buf(),
            });
            Ok(revision)
        }
        Err(error) => {
            let error = error.to_string();
            let _ = events.send(PersistenceEvent::Failed {
                revision,
                path: store.path().to_path_buf(),
                error: error.clone(),
            });
            Err(error)
        }
    }
}

/// Final result of consuming a [`ClientPreferenceCoordinator`] during close.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClientPreferenceFinalizeOutcome {
    Persisted { revision: u64 },
    Failed { error: String },
    TimedOut,
}

enum ClientPreferenceCommand {
    CapturedWorkspaceRemoval {
        revision: u64,
        removal: crate::persistence::CapturedClientWorkspaceRemoval,
        reply: Sender<Result<u64, crate::persistence::ClientRemovalFailure>>,
    },
    ScheduleWorkspaceRemoval {
        revision: u64,
        removal: crate::persistence::ClientWorkspaceRemoval,
    },
    ScheduleSyntaxTheme {
        revision: u64,
        patch: octarium_domain::settings::syntax::SyntaxThemePatch,
    },
    ScheduleMaterials {
        revision: u64,
        materials: octarium_domain::settings::material::MaterialPreferences,
    },
    ScheduleFileTree {
        revision: u64,
        preferences: octarium_domain::settings::file_tree::FileTreePreferences,
    },
    ScheduleShortcutPatch {
        revision: u64,
        patch: octarium_domain::settings::shortcuts::ShortcutPatch,
    },
    ScheduleFonts {
        revision: u64,
        fonts: octarium_domain::settings::fonts::FontPreferences,
    },
    ScheduleFileLanguage {
        revision: u64,
        patch: crate::persistence::FileLanguagePatch,
    },
    Schedule {
        revision: u64,
        preferences: Box<ClientPreferences>,
    },
    #[cfg(any(test, feature = "test-support"))]
    ScheduleSnapshot {
        revision: u64,
        snapshot: Box<WorkspaceSnapshot>,
        owned_sessions: Vec<octarium_domain::SessionId>,
        authority: Option<octarium_api::commands::CapturedRegistryAuthority>,
        registry: Option<crate::workspaces::WorkspaceRegistryAdapter>,
    },
    ScheduleNavigation {
        revision: u64,
        navigation: Box<crate::persistence::ClientNavigation>,
    },
    ScheduleActiveWorkspace {
        revision: u64,
        key: octarium_api::WorkspaceKey,
    },
    Flush(Sender<Result<u64, String>>),
    Shutdown(Sender<Result<u64, String>>),
}

/// Coalescing writer for the activated client-state preferences.
///
/// Appearance, theme preset and locale override are written to the activated
/// `client-state-v4.json`, not to the legacy `ui-state.json`. This coordinator
/// keeps the same 300 ms coalescing and bounded final-flush discipline as
/// [`PersistenceCoordinator`]: schedule coalesces the newest preferences, and
/// every encode/write/fsync/rename runs on the worker thread rather than the
/// GPUI thread.
enum ClientCommandSender {
    #[cfg(test)]
    Sync(Sender<ClientPreferenceCommand>),
    Async(tokio::sync::mpsc::UnboundedSender<ClientPreferenceCommand>),
}

impl ClientCommandSender {
    fn send(&self, command: ClientPreferenceCommand) -> Result<(), ()> {
        match self {
            #[cfg(test)]
            Self::Sync(sender) => sender.send(command).map_err(|_| ()),
            Self::Async(sender) => sender.send(command).map_err(|_| ()),
        }
    }
}

pub struct ClientPreferenceCoordinator {
    #[cfg(any(test, feature = "test-support"))]
    snapshot_registry: Option<crate::workspaces::WorkspaceRegistryAdapter>,
    logger: std::sync::Arc<std::sync::Mutex<WriterEvidence>>,
    commands: Option<ClientCommandSender>,
    events: Receiver<PersistenceEvent>,
    worker: Option<WorkerHandle>,
    wake: tokio::sync::watch::Sender<u64>,
    next_revision: u64,
    shutdown_reply: Option<Receiver<Result<u64, String>>>,
    shutdown_result: Option<Result<u64, String>>,
}

/// The original FIFO flush observer, bound to the last admitted patch revision.
pub struct ClientFlushReceipt {
    revision: u64,
    receiver: Receiver<Result<u64, String>>,
    result: Option<Result<u64, String>>,
}

pub struct ClientRemovalReceipt {
    revision: u64,
    deadline: Instant,
    receiver: Receiver<Result<u64, crate::persistence::ClientRemovalFailure>>,
    result: Option<Result<u64, crate::persistence::ClientRemovalFailure>>,
}

impl ClientRemovalReceipt {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn effect_uncertain(&self) -> bool {
        matches!(&self.result, Some(Err(error)) if error.effect_uncertain)
    }
    pub fn try_poll(&mut self) -> Option<Result<u64, String>> {
        if self.result.is_none() {
            if Instant::now() >= self.deadline {
                self.result = Some(Err(crate::persistence::ClientRemovalFailure {
                    error: "Original client removal deadline exceeded".into(),
                    effect_uncertain: true,
                }));
            } else {
                self.result = match self.receiver.try_recv() {
                    Ok(Ok(revision)) if revision == self.revision => Some(Ok(revision)),
                    Ok(Ok(_)) => Some(Err(crate::persistence::ClientRemovalFailure {
                        error: "Original removal receipt revision mismatch".into(),
                        effect_uncertain: true,
                    })),
                    Ok(Err(error)) => Some(Err(error)),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        Some(Err(crate::persistence::ClientRemovalFailure {
                            error: "Original removal producer disconnected".into(),
                            effect_uncertain: true,
                        }))
                    }
                };
            }
        }
        self.result
            .as_ref()
            .map(|result| result.clone().map_err(|error| error.error))
    }
}

impl ClientFlushReceipt {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn try_poll(&mut self) -> Option<Result<u64, String>> {
        if let Some(result) = &self.result {
            return Some(result.clone());
        }
        let result = match self.receiver.try_recv() {
            Ok(Ok(revision)) if revision == self.revision => Ok(revision),
            Ok(Ok(_)) => {
                Err("client flush receipt revision disagrees with admitted patches".into())
            }
            Ok(Err(error)) => Err(error),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("client flush worker disconnected without a receipt".into())
            }
        };
        self.result = Some(result.clone());
        Some(result)
    }
}

impl ClientPreferenceCoordinator {
    /// Capture dormant-session admission authority before the asynchronous write.
    #[cfg(any(test, feature = "test-support"))]
    pub fn set_snapshot_registry(&mut self, registry: crate::workspaces::WorkspaceRegistryAdapter) {
        self.snapshot_registry = Some(registry);
    }

    /// Memory-only admitted/receipt state, not a new persistence request.
    pub fn log_diagnostic_snapshot(
        &self,
        logger: &octarium_logging::Logger,
        context: &octarium_logging::LogContext,
    ) {
        let evidence = self
            .logger
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        logger.emit(
            &crate::persistence::instrumentation::WRITER_SNAPSHOT,
            context,
            |f| {
                f.unsigned("admitted_revision", self.next_revision.saturating_sub(1));
                f.unsigned("persisted_revision", evidence.persisted_revision);
                f.boolean(
                    "pending",
                    self.next_revision.saturating_sub(1) > evidence.persisted_revision,
                );
                f.label(
                    "retirement_phase",
                    if self.shutdown_result.is_some() {
                        "terminal"
                    } else if self.shutdown_reply.is_some() || self.commands.is_none() {
                        "retiring"
                    } else {
                        "active"
                    },
                );
            },
        );
    }

    pub fn set_logger(&mut self, logger: Option<octarium_logging::Logger>) {
        self.logger.lock().unwrap_or_else(|p| p.into_inner()).logger = logger;
    }
    /// FIFO, single execution, separate exact outcome. Never joins the retryable
    /// legacy/coalesced patch; later flushes cannot erase or replay this result.
    pub fn schedule_captured_workspace_removal(
        &mut self,
        removal: crate::persistence::CapturedClientWorkspaceRemoval,
    ) -> Result<ClientRemovalReceipt, String> {
        let revision = self.next_revision;
        let next = revision
            .checked_add(1)
            .ok_or_else(|| "Client removal revision exhausted".to_string())?;
        let deadline = removal.deadline;
        let (reply, receiver) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(|| "Client writer shut down".to_string())?
            .send(ClientPreferenceCommand::CapturedWorkspaceRemoval {
                revision,
                removal,
                reply,
            })
            .map_err(|_| "Client writer unavailable".to_string())?;
        self.next_revision = next;
        Ok(ClientRemovalReceipt {
            revision,
            deadline,
            receiver,
            result: None,
        })
    }

    /// Transfer the original writer, including an existing shutdown receipt,
    /// without resubmission or a destructor wait after terminal delivery.
    pub fn begin_finalization(
        mut self,
        deadline: Instant,
    ) -> super::finalization::ClientPreferenceFinalization {
        if self.shutdown_reply.is_none()
            && self.shutdown_result.is_none()
            && let Some(commands) = self.commands.take()
        {
            let (sender, receiver) = mpsc::channel();
            if commands
                .send(ClientPreferenceCommand::Shutdown(sender))
                .is_ok()
            {
                self.shutdown_reply = Some(receiver);
            } else {
                self.shutdown_result = Some(Err("client preference worker is unavailable".into()));
            }
        }
        self.commands = None;
        super::finalization::ClientPreferenceFinalization(
            super::finalization::WriterRetirement::new_with_handle(
                self.worker.take(),
                self.shutdown_reply.take(),
                self.shutdown_result.take(),
                deadline,
                self.next_revision.saturating_sub(1),
                "client preference",
                Some(self.wake.clone()),
            )
            .with_writer_evidence(
                self.logger
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone(),
            ),
        )
    }

    pub fn schedule_workspace_removal(
        &mut self,
        removal: crate::persistence::ClientWorkspaceRemoval,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleWorkspaceRemoval { revision, removal })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    /// Enqueue on the existing writer; callers poll rather than wait on the UI.
    pub fn begin_flush(&self) -> Result<ClientFlushReceipt, String> {
        let (sender, receiver) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::Flush(sender))
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        Ok(ClientFlushReceipt {
            revision: self.next_revision.saturating_sub(1),
            receiver,
            result: None,
        })
    }
    /// Independent appearance patch on the existing coalesced client writer.
    pub fn schedule_syntax_theme(
        &mut self,
        patch: octarium_domain::settings::syntax::SyntaxThemePatch,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleSyntaxTheme { revision, patch })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    /// Retain the latest choice per canonical workspace/file independently of
    /// appearance, locale, navigation, snapshots and other file choices.
    pub fn schedule_file_language(
        &mut self,
        patch: crate::persistence::FileLanguagePatch,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleFileLanguage { revision, patch })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    #[cfg(test)]
    fn test_fixture(
        commands: Option<Sender<ClientPreferenceCommand>>,
        events: Receiver<PersistenceEvent>,
        worker: Option<JoinHandle<()>>,
        next_revision: u64,
    ) -> Self {
        let (wake, _) = tokio::sync::watch::channel(0u64);
        Self {
            #[cfg(any(test, feature = "test-support"))]
            snapshot_registry: None,
            logger: Default::default(),
            commands: commands.map(ClientCommandSender::Sync),
            events,
            worker: worker.map(WorkerHandle::Thread),
            wake,
            next_revision,
            shutdown_reply: None,
            shutdown_result: None,
        }
    }

    pub fn new(store: ClientPreferenceStore) -> Self {
        Self::with_debounce(store, DEFAULT_PERSISTENCE_DEBOUNCE)
    }

    pub fn new_on(store: ClientPreferenceStore, runtime: &tokio::runtime::Handle) -> Self {
        Self::with_debounce_on(store, DEFAULT_PERSISTENCE_DEBOUNCE, runtime)
    }

    pub fn with_debounce(store: ClientPreferenceStore, debounce: Duration) -> Self {
        Self::with_debounce_on(
            store,
            debounce,
            crate::persistence::standalone_runtime().expect("client preference runtime must start"),
        )
    }

    pub fn with_debounce_on(
        store: ClientPreferenceStore,
        debounce: Duration,
        runtime: &tokio::runtime::Handle,
    ) -> Self {
        let logger = std::sync::Arc::new(std::sync::Mutex::new(WriterEvidence::default()));
        let worker_logger = logger.clone();
        let (command_tx, command_rx) = tokio::sync::mpsc::unbounded_channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (wake, _) = tokio::sync::watch::channel(0u64);
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let handle = runtime.spawn(client_preference_worker_async(
            store,
            debounce,
            command_rx,
            event_tx,
            worker_logger,
            wake.clone(),
            runtime.clone(),
            done.clone(),
        ));
        Self {
            #[cfg(any(test, feature = "test-support"))]
            snapshot_registry: None,
            logger,
            commands: Some(ClientCommandSender::Async(command_tx)),
            events: event_rx,
            worker: Some(WorkerHandle::Task(AsyncWorkerHandle { handle, done })),
            wake,
            next_revision: 1,
            shutdown_reply: None,
            shutdown_result: None,
        }
    }

    /// Subscribe to coalesced event/flush/retirement readiness notifications.
    pub fn subscribe_wake(&self) -> tokio::sync::watch::Receiver<u64> {
        self.wake.subscribe()
    }

    pub fn schedule(&mut self, preferences: ClientPreferences) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::Schedule {
                revision,
                preferences: Box::new(preferences),
            })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    pub fn schedule_materials(
        &mut self,
        materials: octarium_domain::settings::material::MaterialPreferences,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        let next = revision
            .checked_add(1)
            .ok_or("Client material revision exhausted")?;
        self.commands
            .as_ref()
            .ok_or("Client preference worker has shut down")?
            .send(ClientPreferenceCommand::ScheduleMaterials {
                revision,
                materials,
            })
            .map_err(|_| "Client preference worker is unavailable")?;
        self.next_revision = next;
        Ok(revision)
    }

    pub fn schedule_file_tree(
        &mut self,
        preferences: octarium_domain::settings::file_tree::FileTreePreferences,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        let next = revision
            .checked_add(1)
            .ok_or("Client file-tree revision exhausted")?;
        self.commands
            .as_ref()
            .ok_or("Client preference worker has shut down")?
            .send(ClientPreferenceCommand::ScheduleFileTree {
                revision,
                preferences,
            })
            .map_err(|_| "Client preference worker is unavailable")?;
        self.next_revision = next;
        Ok(revision)
    }

    pub fn schedule_shortcut_patch(
        &mut self,
        patch: octarium_domain::settings::shortcuts::ShortcutPatch,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        let next = revision
            .checked_add(1)
            .ok_or("Client shortcut revision exhausted")?;
        self.commands
            .as_ref()
            .ok_or("Client preference worker has shut down")?
            .send(ClientPreferenceCommand::ScheduleShortcutPatch { revision, patch })
            .map_err(|_| "Client preference worker is unavailable")?;
        self.next_revision = next;
        Ok(revision)
    }

    pub fn schedule_fonts(
        &mut self,
        fonts: octarium_domain::settings::fonts::FontPreferences,
    ) -> Result<u64, String> {
        if !fonts.is_valid() {
            return Err("Invalid font preferences".into());
        }
        let revision = self.next_revision;
        let next = revision
            .checked_add(1)
            .ok_or("Client font revision exhausted")?;
        self.commands
            .as_ref()
            .ok_or("Client preference worker has shut down")?
            .send(ClientPreferenceCommand::ScheduleFonts { revision, fonts })
            .map_err(|_| "Client preference worker is unavailable")?;
        self.next_revision = next;
        Ok(revision)
    }

    /// Save backend-scoped ordering and selection alongside pending preferences
    /// and workspace snapshots.
    pub fn schedule_navigation(
        &mut self,
        navigation: crate::persistence::ClientNavigation,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleNavigation {
                revision,
                navigation: Box::new(navigation),
            })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    /// Save a selection without replacing the current project or workspace order.
    pub fn schedule_active_workspace(
        &mut self,
        key: octarium_api::WorkspaceKey,
    ) -> Result<u64, String> {
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleActiveWorkspace { revision, key })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    /// Save a workspace's neutral dock/navigator snapshot in the activated
    /// client document, retaining pending preferences and other workspaces.
    #[cfg(any(test, feature = "test-support"))]
    pub fn schedule_workspace_snapshot(
        &mut self,
        snapshot: WorkspaceSnapshot,
        owned_sessions: Vec<octarium_domain::SessionId>,
    ) -> Result<u64, String> {
        let authority = self
            .snapshot_registry
            .as_ref()
            .map(|registry| {
                registry
                    .capture_current_authority()
                    .map_err(|error| error.to_string())
            })
            .transpose()?;
        let revision = self.next_revision;
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::ScheduleSnapshot {
                revision,
                snapshot: Box::new(snapshot),
                owned_sessions,
                authority,
                registry: self.snapshot_registry.clone(),
            })
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        self.next_revision = self.next_revision.saturating_add(1);
        Ok(revision)
    }

    pub fn try_recv(&self) -> Option<PersistenceEvent> {
        self.events.try_recv().ok()
    }

    /// Synchronously flush the newest scheduled preferences and wait for the
    /// worker's result, bounded by `timeout`.
    pub fn flush(&self, timeout: Duration) -> Result<u64, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.commands
            .as_ref()
            .ok_or_else(|| "client preference worker has already shut down".to_owned())?
            .send(ClientPreferenceCommand::Flush(reply_tx))
            .map_err(|_| "client preference worker is unavailable".to_owned())?;
        reply_rx
            .recv_timeout(timeout)
            .map_err(|_| "timed out waiting for client preference flush".to_owned())?
    }

    /// Consumes the coordinator and requests one final worker flush with one
    /// total deadline. A timeout reports `TimedOut` and detaches the worker so
    /// no destructor performs another bounded wait.
    pub fn finalize(mut self, timeout: Duration) -> ClientPreferenceFinalizeOutcome {
        let Some(commands) = self.commands.take() else {
            return match self.shutdown_result.take() {
                Some(Ok(revision)) => ClientPreferenceFinalizeOutcome::Persisted { revision },
                Some(Err(error)) => ClientPreferenceFinalizeOutcome::Failed { error },
                None => ClientPreferenceFinalizeOutcome::Failed {
                    error: "client preference worker is unavailable".to_owned(),
                },
            };
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        if commands
            .send(ClientPreferenceCommand::Shutdown(reply_tx))
            .is_err()
        {
            self.worker = None;
            return ClientPreferenceFinalizeOutcome::Failed {
                error: "client preference worker is unavailable".to_owned(),
            };
        }
        drop(commands);

        match reply_rx.recv_timeout(timeout) {
            Ok(Ok(revision)) => {
                self.worker = None;
                ClientPreferenceFinalizeOutcome::Persisted { revision }
            }
            Ok(Err(error)) => {
                self.worker = None;
                ClientPreferenceFinalizeOutcome::Failed { error }
            }
            Err(RecvTimeoutError::Timeout) => {
                self.worker = None;
                self.shutdown_reply = None;
                ClientPreferenceFinalizeOutcome::TimedOut
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.worker = None;
                ClientPreferenceFinalizeOutcome::Failed {
                    error: "client preference worker stopped without reporting shutdown".to_owned(),
                }
            }
        }
    }

    pub fn shutdown(&mut self, timeout: Duration) -> Result<u64, String> {
        if let Some(result) = &self.shutdown_result {
            return result.clone();
        }
        if self.shutdown_reply.is_none() {
            let Some(commands) = self.commands.take() else {
                return Err("client preference worker is unavailable".to_owned());
            };
            let (reply_tx, reply_rx) = mpsc::channel();
            if commands
                .send(ClientPreferenceCommand::Shutdown(reply_tx))
                .is_err()
            {
                let result = Err("client preference worker is unavailable".to_owned());
                self.shutdown_result = Some(result.clone());
                self.join_worker()?;
                return result;
            }
            drop(commands);
            self.shutdown_reply = Some(reply_rx);
        }

        let result = match self
            .shutdown_reply
            .as_ref()
            .expect("shutdown receiver was initialized")
            .recv_timeout(timeout)
        {
            Ok(result) => {
                self.shutdown_reply = None;
                self.join_worker()?;
                result
            }
            Err(RecvTimeoutError::Timeout) => {
                return Err("timed out waiting for client preference shutdown".to_owned());
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.shutdown_reply = None;
                self.join_worker()?;
                Err("client preference worker stopped without reporting shutdown".to_owned())
            }
        };
        self.shutdown_result = Some(result.clone());
        result
    }

    fn join_worker(&mut self) -> Result<(), String> {
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| "client preference worker panicked during shutdown".to_owned())?;
        }
        Ok(())
    }
}

impl Drop for ClientPreferenceCoordinator {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.shutdown(DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT);
        }
    }
}

#[expect(clippy::too_many_arguments)]
async fn client_preference_worker_async(
    mut store: ClientPreferenceStore,
    debounce: Duration,
    mut commands: tokio::sync::mpsc::UnboundedReceiver<ClientPreferenceCommand>,
    mut events: Sender<PersistenceEvent>,
    mut logger: Arc<Mutex<WriterEvidence>>,
    wake: tokio::sync::watch::Sender<u64>,
    runtime: tokio::runtime::Handle,
    done: Arc<(Mutex<bool>, Condvar)>,
) {
    struct CompletionGuard {
        done: Arc<(Mutex<bool>, Condvar)>,
        wake: tokio::sync::watch::Sender<u64>,
    }
    impl Drop for CompletionGuard {
        fn drop(&mut self) {
            *self.done.0.lock().unwrap_or_else(|p| p.into_inner()) = true;
            self.done.1.notify_all();
            self.wake.send_modify(|seq| *seq = seq.wrapping_add(1));
        }
    }
    let _guard = CompletionGuard {
        done,
        wake: wake.clone(),
    };
    let mut pending: Option<(u64, ClientStateUpdate)> = None;
    let mut last_persisted = 0;
    let mut deadline: Option<tokio::time::Instant> = None;
    loop {
        let command = match deadline {
            Some(at) => tokio::select! {
                maybe = commands.recv() => match maybe {
                    Some(command) => Some(command),
                    None => break,
                },
                _ = tokio::time::sleep_until(at) => None,
            },
            None => match commands.recv().await {
                Some(command) => Some(command),
                None => break,
            },
        };
        match command {
            Some(ClientPreferenceCommand::CapturedWorkspaceRemoval {
                revision,
                removal,
                reply,
            }) => {
                // Preserve earlier ordinary patch ordering. This removal itself
                // is not retained in pending on any failure and cannot replay.
                deadline = None;
                let Ok((s, e, p, lp, l, result)) = runtime
                    .spawn_blocking(move || {
                        let result = persist_client_preferences(
                            &store,
                            &events,
                            &mut pending,
                            &mut last_persisted,
                            &logger,
                        )
                        .map_err(|error| crate::persistence::ClientRemovalFailure {
                            error,
                            effect_uncertain: false,
                        })
                        .and_then(|_| store.apply_captured_removal(&removal))
                        .map(|()| {
                            last_persisted = revision;
                            logger
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .persisted_revision = revision;
                            revision
                        });
                        (store, events, pending, last_persisted, logger, result)
                    })
                    .await
                else {
                    return;
                };
                store = s;
                events = e;
                pending = p;
                last_persisted = lp;
                logger = l;
                let _ = reply.send(result);
                wake.send_modify(|seq| *seq = seq.wrapping_add(1));
            }
            Some(ClientPreferenceCommand::ScheduleWorkspaceRemoval { revision, removal }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.workspace_removals.push(removal);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleSyntaxTheme { revision, patch }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                match patch {
                    octarium_domain::settings::syntax::SyntaxThemePatch::Light(id) => {
                        update.syntax_light = Some(id)
                    }
                    octarium_domain::settings::syntax::SyntaxThemePatch::Dark(id) => {
                        update.syntax_dark = Some(id)
                    }
                }
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleMaterials {
                revision,
                materials,
            }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.materials = Some(materials);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleFileTree {
                revision,
                preferences,
            }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.file_tree = Some(preferences);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleShortcutPatch { revision, patch }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.shortcuts.extend(patch);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleFonts { revision, fonts }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.fonts = Some(fonts);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleFileLanguage { revision, patch }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update
                    .file_languages
                    .insert((patch.workspace_id.clone(), patch.file_id.clone()), patch);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::Schedule {
                revision,
                preferences,
            }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.preferences = Some(*preferences);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            #[cfg(any(test, feature = "test-support"))]
            Some(ClientPreferenceCommand::ScheduleSnapshot {
                revision,
                snapshot,
                owned_sessions,
                authority,
                registry,
            }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.snapshots.insert(
                    snapshot.workspace_id.clone(),
                    (*snapshot, owned_sessions, authority),
                );
                update.snapshot_registry = registry;
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleNavigation {
                revision,
                navigation,
            }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.navigation = Some(*navigation);
                update.active_workspace = None;
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::ScheduleActiveWorkspace { revision, key }) => {
                let (pending_revision, update) =
                    pending.get_or_insert_with(|| (revision, ClientStateUpdate::default()));
                *pending_revision = revision;
                update.active_workspace = Some(key);
                deadline = Some(tokio::time::Instant::now() + debounce);
            }
            Some(ClientPreferenceCommand::Flush(reply)) => {
                deadline = None;
                let Ok((s, e, p, lp, l, result)) = runtime
                    .spawn_blocking(move || {
                        let result = persist_client_preferences(
                            &store,
                            &events,
                            &mut pending,
                            &mut last_persisted,
                            &logger,
                        );
                        (store, events, pending, last_persisted, logger, result)
                    })
                    .await
                else {
                    return;
                };
                store = s;
                events = e;
                pending = p;
                last_persisted = lp;
                logger = l;
                let _ = reply.send(result);
                wake.send_modify(|seq| *seq = seq.wrapping_add(1));
            }
            Some(ClientPreferenceCommand::Shutdown(reply)) => {
                let Ok((_, _, _, _, _, result)) = runtime
                    .spawn_blocking(move || {
                        let result = persist_client_preferences(
                            &store,
                            &events,
                            &mut pending,
                            &mut last_persisted,
                            &logger,
                        );
                        (store, events, pending, last_persisted, logger, result)
                    })
                    .await
                else {
                    return;
                };
                let _ = reply.send(result);
                wake.send_modify(|seq| *seq = seq.wrapping_add(1));
                break;
            }
            None => {
                deadline = None;
                let Ok((s, e, p, lp, l, _)) = runtime
                    .spawn_blocking(move || {
                        let result = persist_client_preferences(
                            &store,
                            &events,
                            &mut pending,
                            &mut last_persisted,
                            &logger,
                        );
                        (store, events, pending, last_persisted, logger, result)
                    })
                    .await
                else {
                    return;
                };
                store = s;
                events = e;
                pending = p;
                last_persisted = lp;
                logger = l;
                wake.send_modify(|seq| *seq = seq.wrapping_add(1));
            }
        }
    }
}

fn persist_client_preferences(
    store: &ClientPreferenceStore,
    events: &Sender<PersistenceEvent>,
    pending: &mut Option<(u64, ClientStateUpdate)>,
    last_persisted: &mut u64,
    logger: &std::sync::Mutex<WriterEvidence>,
) -> Result<u64, String> {
    let Some((revision, preferences)) = pending.as_ref() else {
        return Ok(*last_persisted);
    };
    let revision = *revision;
    let path = store.client_state_path();
    let started = Instant::now();
    let result = if let Some(registry) = &preferences.snapshot_registry {
        registry
            .with_client_write(|| store.apply_update(preferences))
            .map_err(|error| crate::persistence::ClientPreferenceError::Encoding(error.to_string()))
            .and_then(|result| result)
    } else {
        store.apply_update(preferences)
    };
    let evidence = logger.lock().unwrap_or_else(|p| p.into_inner()).clone();
    if let Some(logger) = &evidence.logger {
        logger.emit(
            if result.is_ok() {
                &crate::persistence::instrumentation::PREFERENCES_FLUSHED
            } else {
                &crate::persistence::instrumentation::PREFERENCES_FAILED
            },
            &evidence.context(logger),
            |f| {
                f.unsigned("revision", revision);
                f.boolean("preferences_present", preferences.preferences.is_some());
                f.boolean(
                    "navigation_present",
                    preferences.navigation.is_some() || preferences.active_workspace.is_some(),
                );
                f.boolean("fonts_present", preferences.fonts.is_some());
                f.boolean(
                    "syntax_present",
                    preferences.syntax_light.is_some() || preferences.syntax_dark.is_some(),
                );
                f.unsigned("snapshot_count", preferences.snapshots.len() as u64);
                f.unsigned(
                    "file_language_count",
                    preferences.file_languages.len() as u64,
                );
                f.unsigned("removal_count", preferences.workspace_removals.len() as u64);
                f.unsigned(
                    "duration_ms",
                    started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                );
                if result.is_err() {
                    f.label(
                        "reason",
                        match result.as_ref().expect_err("failure") {
                            crate::persistence::ClientPreferenceError::NotActivated => {
                                "not_activated"
                            }
                            crate::persistence::ClientPreferenceError::Client(_) => "validation",
                            crate::persistence::ClientPreferenceError::Io(_) => "io",
                            crate::persistence::ClientPreferenceError::Encoding(_) => "encoding",
                        },
                    );
                    f.label("effect", "uncertain");
                }
            },
        );
    }
    match result {
        Ok(_) => {
            logger
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .persisted_revision = revision;
            *pending = None;
            *last_persisted = revision;
            let _ = events.send(PersistenceEvent::Persisted { revision, path });
            Ok(revision)
        }
        Err(error) => {
            let error = error.to_string();
            let _ = events.send(PersistenceEvent::Failed {
                revision,
                path,
                error: error.clone(),
            });
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
