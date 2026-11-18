//! Saved opening workers and retained request completions owned by the backend.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
};

use octarium_agent_protocol::{ModelCatalog as OfflineSettings, SavedOpening};
use octarium_api::{
    BackendError, ErrorCode, QueryResult,
    identity::{SessionKey, WorkspaceKey},
};

use crate::{
    backend::{CommandCompletion, QueryCompletion},
    domain::SessionId,
};
pub(in crate::backend) struct OpeningState {
    next: u64,
    tx: Sender<OpeningResult>,
    rx: Receiver<OpeningResult>,
    producers: Arc<Mutex<OpeningProducers>>,
    pending: HashMap<u64, Pending>,
    previews: HashMap<u64, PreviewPending>,
    preview_finished: std::collections::VecDeque<PreviewPending>,
    preview_retired: bool,
    preview_fatal: Option<BackendError>,
    preview_ids: std::collections::HashSet<octarium_api::RequestId>,
    discovery: u64,
    pub(in crate::backend) native: HashMap<SessionId, octarium_agent_protocol::NativeSessionRef>,
    pub(in crate::backend) discovered: HashMap<SessionId, octarium_agent_protocol::SavedSession>,
    pub(in crate::backend) sessions: HashMap<SessionId, RetainedOpening>,
    pub(in crate::backend) open_epochs: HashMap<SessionId, u64>,
    history_queries: Vec<(SessionKey, u64, Option<String>, QueryCompletion)>,
    #[cfg(test)]
    hold_next_saved_registration: bool,
}

pub(in crate::backend) struct RetainedOpening {
    pub(in crate::backend) incarnation: u64,
    /// Set only on explicit creation and consumed by the first runtime intent.
    pub(in crate::backend) draft_agent_editable: bool,
    catalog: u64,
    catalog_context: u64,
    pub(in crate::backend) source_revision: u64,
    history_loading: bool,
    transitioned: bool,
    pub(in crate::backend) history_error: Option<BackendError>,
    deferred_catalog_diagnostics: Vec<String>,
}

enum Pending {
    Open(SessionKey, u64, CommandCompletion),
    Discover(WorkspaceKey, QueryCompletion),
    Project(QueryCompletion),
    Catalog(SessionKey, Option<CommandCompletion>),
}

enum Outcome {
    PageCleanup,
    Preview(u64, Result<QueryResult, BackendError>),
    Project(u64, Result<QueryResult, BackendError>),
    Discovery(
        u64,
        Result<Vec<octarium_agent_protocol::SavedSession>, String>,
    ),
    History(
        SessionKey,
        u64,
        u64,
        Box<Result<SavedOpening, BackendError>>,
        Arc<dyn octarium_agent_protocol::AgentCatalog>,
    ),
    Catalog(SessionKey, u64, u64, Result<OfflineSettings, String>),
}

struct PreviewPending {
    key: SessionKey,
    page_fence: Option<crate::backend::history::pages::Fence>,
    completion: QueryCompletion,
    // An original terminal request can be observed without proposing any new
    // result. Active readers instead fill this when their accounted job returns.
    result: Option<Result<QueryResult, BackendError>>,
}

#[derive(Default)]
struct OpeningProducers {
    next: u64,
    running: std::collections::HashSet<u64>,
    unclaimed: std::collections::HashSet<u64>,
    broken: bool,
}
struct OpeningResult {
    id: u64,
    outcome: Outcome,
}
struct OpeningProducer {
    id: u64,
    state: Arc<Mutex<OpeningProducers>>,
    submitted: bool,
    preview_failure: Option<Sender<OpeningResult>>,
}
fn opening_producer_lock_error<T>(error: std::sync::TryLockError<T>) -> BackendError {
    match error {
        std::sync::TryLockError::WouldBlock => {
            BackendError::new(ErrorCode::Busy, "opening producer accounting is busy")
        }
        std::sync::TryLockError::Poisoned(_) => BackendError::new(
            ErrorCode::WorkerFailed,
            "opening producer accounting is poisoned",
        ),
    }
}
impl Drop for OpeningProducer {
    fn drop(&mut self) {
        if (!self.submitted || std::thread::panicking())
            && let Some(tx) = &self.preview_failure
        {
            let error = BackendError::new(
                ErrorCode::WorkerFailed,
                "history preview producer did not deliver a result",
            );
            let _ = tx.send(OpeningResult {
                id: self.id,
                outcome: Outcome::Preview(self.id, Err(error)),
            });
        }
        if let Ok(mut state) = self.state.lock()
            && (!state.running.remove(&self.id) || !self.submitted || std::thread::panicking())
        {
            state.broken = true;
        }
    }
}

impl OpeningState {
    #[cfg(test)]
    pub(in crate::backend) fn test_producer_sequence(&mut self, next: u64) {
        let mut state = self
            .producers
            .try_lock()
            .expect("isolated opening accounting");
        assert!(!state.broken && state.running.is_empty() && state.unclaimed.is_empty());
        assert!(next >= state.next);
        state.next = next;
    }
    #[cfg(test)]
    pub(in crate::backend) fn test_unowned_result(
        &self,
        workspace: WorkspaceKey,
    ) -> Result<(), BackendError> {
        let _ = workspace;
        self.tx
            .send(OpeningResult {
                id: 0,
                outcome: Outcome::Discovery(0, Ok(Vec::new())),
            })
            .map_err(|_| BackendError::new(ErrorCode::Closed, "opening result receiver closed"))
    }
    pub(in crate::backend) fn retirement_ready(&self) -> Result<bool, BackendError> {
        if let Some(error) = &self.preview_fatal {
            return Err(error.clone());
        }
        let state = self
            .producers
            .try_lock()
            .map_err(opening_producer_lock_error)?;
        if !state.running.is_empty() {
            return Ok(false);
        }
        if state.broken {
            return Err(BackendError::new(
                ErrorCode::WorkerFailed,
                "opening producer accounting failed",
            ));
        }
        Ok(state.unclaimed.is_empty()
            && self.previews.is_empty()
            && self.preview_finished.is_empty()
            && self.pending.is_empty()
            && self.history_queries.is_empty()
            && self
                .sessions
                .values()
                .all(|opening| !opening.history_loading))
    }
    pub(in crate::backend) fn retirement_producers_running(&self) -> Result<bool, BackendError> {
        Ok(!self
            .producers
            .try_lock()
            .map_err(opening_producer_lock_error)?
            .running
            .is_empty())
    }
    fn producer(&self) -> Result<OpeningProducer, BackendError> {
        let mut state = self.producers.try_lock().map_err(|error| match error {
            std::sync::TryLockError::WouldBlock => {
                BackendError::new(ErrorCode::Busy, "opening producer accounting is busy")
            }
            std::sync::TryLockError::Poisoned(_) => BackendError::new(
                ErrorCode::WorkerFailed,
                "opening producer accounting is poisoned",
            ),
        })?;
        let Some(id) = state.next.checked_add(1) else {
            state.broken = true;
            return Err(BackendError::new(
                ErrorCode::Closed,
                "opening producer sequence exhausted",
            ));
        };
        state.next = id;
        state.running.insert(id);
        state.unclaimed.insert(id);
        Ok(OpeningProducer {
            id,
            state: Arc::clone(&self.producers),
            submitted: false,
            preview_failure: None,
        })
    }
    fn claim_producer(&self, id: u64) -> bool {
        self.producers
            .lock()
            .is_ok_and(|mut state| state.unclaimed.remove(&id))
    }
    pub(in crate::backend) fn snapshot(
        &self,
        id: &SessionId,
    ) -> Option<octarium_api::snapshots::OpeningSnapshot> {
        self.sessions
            .get(id)
            .map(|opening| octarium_api::snapshots::OpeningSnapshot {
                incarnation: opening.incarnation,
                history_loading: opening.history_loading,
                history_error: opening.history_error.clone(),
                source_revision: opening.source_revision,
            })
    }

    pub(in crate::backend) fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            producers: Arc::new(Mutex::new(OpeningProducers::default())),
            next: 0,
            tx,
            rx,
            pending: HashMap::new(),
            previews: HashMap::new(),
            preview_finished: std::collections::VecDeque::new(),
            preview_retired: false,
            preview_fatal: None,
            preview_ids: Default::default(),
            discovery: 0,
            native: HashMap::new(),
            discovered: HashMap::new(),
            sessions: HashMap::new(),
            open_epochs: HashMap::new(),
            history_queries: Vec::new(),
            #[cfg(test)]
            hold_next_saved_registration: false,
        }
    }
    fn token(&mut self) -> u64 {
        self.next = self.next.checked_add(1).expect("opening token exhausted");
        self.next
    }
}

pub(in crate::backend) fn session_error(
    key: &SessionKey,
    code: ErrorCode,
    detail: impl Into<String>,
) -> BackendError {
    let mut error = BackendError::new(code, detail);
    error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Session(
        key.clone(),
    )));
    error
}

mod complete;
mod history;
mod pages;
mod preview;
mod start;
mod wait;
