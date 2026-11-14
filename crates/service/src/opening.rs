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
    BackendError, Command, CommandResult, ErrorCode, Query, QueryResult,
    identity::{SessionKey, WorkspaceKey},
    requests::RequestPhase,
};

use super::{CommandCompletion, LocalBackendWorker, QueryCompletion, RetainedOutcome};
use crate::{
    domain::{HistoryApplyMode, HistoryEffect, SessionId},
    sessions::{SettingsFailureKind, SettingsStage, service::RuntimeAdapter},
};
pub(super) struct OpeningState {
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
    pub(super) native: HashMap<SessionId, octarium_agent_protocol::NativeSessionRef>,
    pub(super) discovered: HashMap<SessionId, octarium_agent_protocol::SavedSession>,
    pub(super) sessions: HashMap<SessionId, RetainedOpening>,
    pub(super) open_epochs: HashMap<SessionId, u64>,
    history_queries: Vec<(SessionKey, u64, Option<String>, QueryCompletion)>,
    #[cfg(test)]
    hold_next_saved_registration: bool,
}

pub(super) struct RetainedOpening {
    incarnation: u64,
    catalog: u64,
    catalog_context: u64,
    pub(super) source_revision: u64,
    history_loading: bool,
    transitioned: bool,
    pub(super) history_error: Option<BackendError>,
    deferred_catalog_diagnostics: Vec<String>,
}

enum Pending {
    Open(SessionKey, u64, CommandCompletion),
    Discover(WorkspaceKey, QueryCompletion),
    Project(QueryCompletion),
    Catalog(SessionKey, Option<CommandCompletion>),
}

enum Outcome {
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
    pub(super) fn test_producer_sequence(&mut self, next: u64) {
        let mut state = self
            .producers
            .try_lock()
            .expect("isolated opening accounting");
        assert!(!state.broken && state.running.is_empty() && state.unclaimed.is_empty());
        assert!(next >= state.next);
        state.next = next;
    }
    #[cfg(test)]
    pub(super) fn test_unowned_result(&self, workspace: WorkspaceKey) -> Result<(), BackendError> {
        let _ = workspace;
        self.tx
            .send(OpeningResult {
                id: 0,
                outcome: Outcome::Discovery(0, Ok(Vec::new())),
            })
            .map_err(|_| BackendError::new(ErrorCode::Closed, "opening result receiver closed"))
    }
    pub(super) fn retirement_ready(&self) -> Result<bool, BackendError> {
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
    pub(super) fn retirement_producers_running(&self) -> Result<bool, BackendError> {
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
    pub(super) fn snapshot(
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

    pub(super) fn new() -> Self {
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

pub(super) fn session_error(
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

impl<A: RuntimeAdapter + 'static> LocalBackendWorker<A> {
    #[cfg(test)]
    pub(super) fn test_with_opening_producers_held<R>(
        &mut self,
        callback: impl FnOnce(&mut Self) -> R,
    ) -> R {
        use octarium_sync::PoisonExt;

        let producers = Arc::clone(&self.state.opening.producers);
        let _guard = producers.lock_or_recover();
        callback(self)
    }

    #[cfg(test)]
    pub(super) fn test_hold_next_saved_opening_registration(&mut self) {
        self.state.opening.hold_next_saved_registration = true;
    }

    pub(super) fn prompt_opening_guard(&self, id: &SessionId) -> Option<(u64, u64)> {
        let opening = self.state.opening.sessions.get(id)?;
        Some((
            self.state.opening.open_epochs.get(id).copied()?,
            opening.catalog,
        ))
    }

    pub(super) fn prompt_reads_ready(&self, key: &SessionKey) -> Result<bool, BackendError> {
        let opening = self
            .state
            .opening
            .sessions
            .get(&key.session)
            .ok_or_else(|| session_error(key, ErrorCode::NotOpen, "opening is not retained"))?;
        let settings = &self.state.sessions[&key.session].settings;
        if let Some(error) = &opening.history_error {
            return Err(error.clone());
        }
        if let Some(detail) = &settings.catalog_error {
            return Err(session_error(key, ErrorCode::ReadFailed, detail.clone()));
        }
        if opening.history_loading || settings.catalog_loading {
            return Ok(false);
        }
        if let Some(failure) = &settings.failure
            && failure.kind == SettingsFailureKind::Read
        {
            return Err(session_error(
                key,
                ErrorCode::ReadFailed,
                failure.detail.clone(),
            ));
        }
        if !settings.catalog_loaded {
            return Err(session_error(
                key,
                ErrorCode::ReadFailed,
                "Settings catalog is unavailable; Retry before submitting",
            ));
        }
        Ok(true)
    }

    pub(super) fn runtime_intent_reads_ready(
        &self,
        key: &SessionKey,
    ) -> Result<bool, BackendError> {
        let opening = self
            .state
            .opening
            .sessions
            .get(&key.session)
            .ok_or_else(|| session_error(key, ErrorCode::NotOpen, "opening is not retained"))?;
        if let Some(error) = &opening.history_error {
            return Err(error.clone());
        }
        Ok(!opening.history_loading && !self.state.sessions[&key.session].settings.catalog_loading)
    }

    pub(super) fn opening_workspace_prepared(&self, workspace: &WorkspaceKey) -> bool {
        self.state
            .workspace_releases
            .values()
            .any(|preparation| preparation.workspace == *workspace)
    }

    pub(super) fn ensure_opening_workspace(
        &self,
        workspace: &WorkspaceKey,
    ) -> Result<(), BackendError> {
        if self.opening_workspace_prepared(workspace) {
            let mut error = BackendError::new(ErrorCode::Busy, "Workspace release is prepared");
            error.resource = Some(Box::new(octarium_api::identity::ResourceKey::Workspace(
                workspace.clone(),
            )));
            return Err(error);
        }
        Ok(())
    }

    /// Admission of preparation permanently retires pre-transition workers,
    /// even when cancellation is admitted before the next pump.
    pub(super) fn invalidate_workspace_opening(&mut self, workspace: &WorkspaceKey) {
        let detail = "Opening interrupted by workspace preparation; retry after cancellation";
        self.state.opening.discovery = self.state.opening.token();
        self.state.opening.open_epochs.clear();
        let ids: Vec<_> = self.state.opening.sessions.keys().cloned().collect();
        for id in ids {
            let incarnation = self.state.opening.token();
            let opening = self.state.opening.sessions.get_mut(&id).expect("opening");
            opening.incarnation = incarnation;
            opening.transitioned = true;
            self.state
                .opening
                .open_epochs
                .insert(id.clone(), incarnation);
            let key = SessionKey {
                workspace: workspace.clone(),
                session: id.clone(),
            };
            let history_pending = opening.history_loading;
            opening.history_loading = false;
            if history_pending {
                opening.history_error = Some(session_error(&key, ErrorCode::ReadFailed, detail));
            }
            let resource = self.state.sessions.get_mut(&id).expect("retained opening");
            if self.state.runtime.generation(&id).is_none()
                && (history_pending
                    || (resource.settings.catalog_loading
                        && resource.settings.context == opening.catalog_context))
            {
                resource.settings.catalog_error = Some(detail.to_owned());
                resource.settings.fail(SettingsFailureKind::Read, detail);
            }
            self.flush_catalog_diagnostics(&id);
            let _ = self.publish_session(&id);
        }
        for (_, pending) in std::mem::take(&mut self.state.opening.pending) {
            match pending {
                Pending::Open(key, _, completion) => self.complete_opening_command(
                    completion,
                    Err(session_error(&key, ErrorCode::Rejected, detail)),
                ),
                Pending::Catalog(key, Some(completion)) => self.complete_opening_command(
                    completion,
                    Err(session_error(&key, ErrorCode::Rejected, detail)),
                ),
                Pending::Catalog(_, None) => {}
                Pending::Project(completion) => self.complete_opening_query(
                    completion,
                    Err(BackendError::new(ErrorCode::Rejected, detail)),
                ),
                Pending::Discover(key, completion) => {
                    let mut error = BackendError::new(ErrorCode::Rejected, detail);
                    error.resource = Some(Box::new(
                        octarium_api::identity::ResourceKey::Workspace(key),
                    ));
                    self.complete_opening_query(completion, Err(error));
                }
            }
        }
        for (key, _, _, completion) in std::mem::take(&mut self.state.opening.history_queries) {
            self.complete_opening_query(
                completion,
                Err(session_error(&key, ErrorCode::Rejected, detail)),
            );
        }
    }
    #[cfg(test)]
    pub(super) fn has_opening_work(&self) -> bool {
        !self.state.opening.pending.is_empty()
            || self
                .state
                .opening
                .sessions
                .values()
                .any(|opening| opening.history_loading)
    }
    fn complete_opening_command(
        &mut self,
        completion: CommandCompletion,
        result: Result<CommandResult, BackendError>,
    ) {
        let won = matches!(completion.complete(result.clone()), Ok(true));
        self.log_command_result(completion.id(), &result, "command", false, won);
        self.state.retain(
            completion.id().clone(),
            RetainedOutcome::Command(result.map(Box::new)),
        );
    }
    fn complete_opening_query(
        &mut self,
        completion: QueryCompletion,
        result: Result<QueryResult, BackendError>,
    ) {
        let _ = completion.complete(result.clone());
        self.state.retain(
            completion.id().clone(),
            RetainedOutcome::Query(result.map(Box::new)),
        );
    }
    pub(super) fn merge_catalog_sessions(
        &mut self,
        sessions: Vec<octarium_agent_protocol::SavedSession>,
    ) -> Result<(), BackendError> {
        // Stage provenance only. Enumeration is not durable ownership and may
        // contain more candidates than the workspace can retain.
        let mut staged = self.state.opening.discovered.clone();
        let mut seen = std::collections::HashSet::new();
        let mut published = Vec::with_capacity(sessions.len());
        for mut saved in sessions {
            if let Some(binding) = &saved.binding {
                if saved.native != binding.native.locator
                    || !seen.insert((binding.agent.clone(), binding.native.session_id.clone()))
                {
                    return Err(BackendError::new(
                        ErrorCode::InvalidInput,
                        "conflicting discovery provenance",
                    ));
                }
                if let Some(previous) = staged.values().find(|previous| {
                    previous.binding.as_ref().is_some_and(|old| {
                        old.agent == binding.agent
                            && old.native.session_id == binding.native.session_id
                    })
                }) {
                    if previous.binding != saved.binding || previous.native != saved.native {
                        return Err(BackendError::new(
                            ErrorCode::InvalidInput,
                            "native locator changed during discovery",
                        ));
                    }
                    // A confirmed identity wins over stale provisional metadata.
                    if self
                        .state
                        .runtime
                        .agent_catalog()
                        .confirmed_identity(&saved.summary.id)
                        .is_none()
                    {
                        saved.summary.id = previous.summary.id.clone();
                    }
                }
            }
            if staged
                .get(&saved.summary.id)
                .is_some_and(|old| old.binding != saved.binding || old.native != saved.native)
            {
                return Err(BackendError::new(
                    ErrorCode::InvalidInput,
                    "local discovery identity changed",
                ));
            }
            staged.insert(saved.summary.id.clone(), saved.clone());
            published.push(saved.summary);
        }
        self.state.opening.discovered = staged;
        self.state.catalog.merge_discovered(published);
        Ok(())
    }
    fn discover_opening(
        &mut self,
        workspace: &WorkspaceKey,
        pending: Pending,
    ) -> Result<(), BackendError> {
        self.validate_workspace(workspace)?;
        self.ensure_opening_workspace(workspace)?;
        let root = self.workspace_root(workspace)?;
        let session_root = self.state.runtime.session_root().to_path_buf();
        let catalog = self.state.runtime.agent_catalog();
        let tx = self.state.opening.tx.clone();
        let mut producer = self.state.opening.producer()?;
        let token = self.state.opening.token();
        self.state.opening.discovery = token;
        self.state.opening.pending.insert(token, pending);
        self.state
            .runtime
            .discovery_workers()
            .spawn(Box::new(move || {
                let result = catalog
                    .saved_sessions(&root, &session_root)
                    .map_err(|e| e.to_string());
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::Discovery(token, result),
                    })
                    .is_ok();
                drop(producer);
            }));
        Ok(())
    }
    pub(super) fn defer_opening_command(
        &mut self,
        command: &Command,
        completion: CommandCompletion,
    ) -> bool {
        match command {
            Command::OpenSession { session }
                if !self.state.sessions.contains_key(&session.session)
                    && self
                        .state
                        .runtime
                        .agent_catalog()
                        .confirmed_identity(&session.session)
                        .is_none() =>
            {
                if let Err(error) = self.validate_session(session).and_then(|()| {
                    let incarnation = match self.state.opening.open_epochs.get(&session.session) {
                        Some(incarnation) => *incarnation,
                        None => {
                            let incarnation = self.state.opening.token();
                            self.state
                                .opening
                                .open_epochs
                                .insert(session.session.clone(), incarnation);
                            incarnation
                        }
                    };
                    self.discover_opening(
                        &session.workspace,
                        Pending::Open(session.clone(), incarnation, completion.clone()),
                    )
                }) {
                    self.complete_opening_command(completion, Err(error));
                } else {
                    self.state.retain(
                        completion.id().clone(),
                        RetainedOutcome::Pending(RequestPhase::Executing),
                    );
                }
                true
            }
            Command::Settings { session, intent }
                if matches!(
                    intent,
                    octarium_api::commands::SettingsIntent::Refresh
                        | octarium_api::commands::SettingsIntent::Retry
                ) && self.state.runtime.generation(&session.session).is_none() =>
            {
                match self.settings(session.clone(), intent.clone()) {
                    Ok(_) => {
                        let token = self.state.opening.sessions[&session.session].catalog;
                        self.state.opening.pending.insert(
                            token,
                            Pending::Catalog(session.clone(), Some(completion.clone())),
                        );
                        self.state.retain(
                            completion.id().clone(),
                            RetainedOutcome::Pending(RequestPhase::Executing),
                        );
                    }
                    Err(error) => self.complete_opening_command(completion, Err(error)),
                }
                true
            }
            _ => false,
        }
    }
    fn admit_history_preview(
        &mut self,
        key: SessionKey,
        source: std::path::PathBuf,
        completion: QueryCompletion,
    ) -> Result<(), BackendError> {
        self.validate_session(&key)?;
        if self.state.runtime.retirement_started()
            || self
                .inner
                .admission
                .try_lock()
                .map_err(super::retirement::lock_error)?
                .retiring
        {
            return Err(super::retirement::closed());
        }
        if !self.inner.identity.capabilities.sessions {
            return Err(BackendError::new(
                ErrorCode::Unsupported,
                "sessions capability is unavailable",
            ));
        }
        self.ensure_opening_workspace(&key.workspace)?;
        if self.state.opening.previews.len() >= super::REQUEST_CAPACITY {
            return Err(BackendError::new(
                ErrorCode::QueueFull,
                "history preview capacity exhausted",
            ));
        }
        let root = self.workspace_root(&key.workspace)?;
        let session_root = self
            .state
            .runtime
            .session_storage_root(&key.session, &root)
            .map_err(|error| session_error(&key, ErrorCode::Unsupported, error.to_string()))?;
        let policy = self.state.runtime.history_preview_policy();
        let catalog = self
            .state
            .runtime
            .session_catalog(&key.session)
            .map_err(|error| session_error(&key, ErrorCode::Unsupported, error.to_string()))?;
        let mut producer = self.state.opening.producer()?;
        let token = producer.id;
        producer.preview_failure = Some(self.state.opening.tx.clone());
        self.state.retain(
            completion.id().clone(),
            RetainedOutcome::Pending(RequestPhase::Executing),
        );
        self.state.opening.previews.insert(
            token,
            PreviewPending {
                key: key.clone(),
                completion,
                result: None,
            },
        );
        let tx = self.state.opening.tx.clone();
        self.state
            .runtime
            .opening_workers()
            .spawn(Box::new(move || {
                let result = super::history_preview::read_preview(
                    key,
                    source,
                    session_root,
                    root,
                    catalog,
                    policy,
                );
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::Preview(token, result),
                    })
                    .is_ok();
                drop(producer);
            }));
        Ok(())
    }

    pub(super) fn retire_history_previews(&mut self) {
        self.state.opening.preview_retired = true;
        for pending in self.state.opening.previews.values_mut() {
            pending.result = Some(Err(super::retirement::closed()));
        }
        self.settle_history_previews();
    }

    fn settle_history_previews(&mut self) {
        if let Err(std::sync::TryLockError::Poisoned(_)) = self.state.opening.producers.try_lock() {
            for pending in self.state.opening.previews.values_mut() {
                if pending.result.is_none() {
                    pending.result = Some(Err(BackendError::new(
                        ErrorCode::WorkerFailed,
                        "history preview producer did not deliver a result",
                    )));
                }
            }
        }
        if self.state.runtime.retirement_started() || self.state.opening.preview_retired {
            for pending in self.state.opening.previews.values_mut() {
                pending.result = Some(Err(super::retirement::closed()));
            }
        }
        let ids: Vec<_> = self.state.opening.previews.keys().copied().collect();
        for token in ids {
            let pending = &self.state.opening.previews[&token];
            let Some(result) = pending.result.clone() else {
                continue;
            };
            let result = self.validate_session(&pending.key).and(result);
            let completion = pending.completion.clone();
            let actual = match self.complete_preview_fenced(&completion, result.clone()) {
                Ok((true, written)) => written,
                Ok((false, _)) => {
                    let Ok(octarium_api::RequestPoll::Ready(actual)) =
                        self.observe_preview(&completion)
                    else {
                        let pending = self
                            .state
                            .opening
                            .previews
                            .remove(&token)
                            .expect("retained preview");
                        self.state.opening.preview_finished.push_back(pending);
                        continue;
                    };
                    actual
                }
                Err(_) => {
                    let pending = self
                        .state
                        .opening
                        .previews
                        .remove(&token)
                        .expect("retained preview");
                    self.state.opening.preview_finished.push_back(pending);
                    continue;
                }
            };
            let id = completion.id().clone();
            self.state.opening.previews.remove(&token);
            self.state.outcomes.remove(&id);
            self.state.order.retain(|entry| entry != &id);
            self.state
                .retain(id, RetainedOutcome::Query(actual.map(Box::new)));
        }
        let finished = std::mem::take(&mut self.state.opening.preview_finished);
        for pending in finished {
            let actual = if let Some(candidate) = pending.result.clone() {
                match self.complete_preview_fenced(&pending.completion, candidate) {
                    Ok((true, written)) => Some(written),
                    Ok((false, _)) => match self.observe_preview(&pending.completion) {
                        Ok(octarium_api::RequestPoll::Ready(actual)) => Some(actual),
                        _ => None,
                    },
                    Err(_) => None,
                }
            } else {
                match self.observe_preview(&pending.completion) {
                    Ok(octarium_api::RequestPoll::Ready(actual)) => Some(actual),
                    _ => None,
                }
            };
            if let Some(actual) = actual {
                self.state.outcomes.remove(pending.completion.id());
                self.state.order.retain(|id| id != pending.completion.id());
                self.state.retain(
                    pending.completion.id().clone(),
                    RetainedOutcome::Query(actual.map(Box::new)),
                );
            } else {
                self.state.opening.preview_finished.push_back(pending);
            }
        }
        while self.state.opening.preview_finished.len() > super::OUTCOME_CAPACITY {
            if let Some(expired) = self.state.opening.preview_finished.pop_front() {
                self.state
                    .outcomes
                    .insert(expired.completion.id().clone(), RetainedOutcome::Expired);
            }
        }
        if let Ok(mut registry) = self.inner.query_completions.try_lock() {
            let expired: Vec<_> = self
                .state
                .opening
                .preview_ids
                .iter()
                .filter(|id| {
                    !self
                        .state
                        .opening
                        .previews
                        .values()
                        .any(|p| p.completion.id() == *id)
                        && !self
                            .state
                            .opening
                            .preview_finished
                            .iter()
                            .any(|p| p.completion.id() == *id)
                        && matches!(
                            self.state.outcomes.get(*id),
                            None | Some(RetainedOutcome::Expired)
                        )
                })
                .cloned()
                .collect();
            for id in expired {
                registry.remove(&id);
                self.state.opening.preview_ids.remove(&id);
            }
        }
    }

    fn complete_preview_fenced(
        &mut self,
        completion: &QueryCompletion,
        candidate: Result<QueryResult, BackendError>,
    ) -> Result<(bool, Result<QueryResult, BackendError>), BackendError> {
        if self.state.opening.preview_retired || self.state.runtime.retirement_started() {
            let written = Err(super::retirement::closed());
            return self.write_preview(completion, written);
        }
        let inner = Arc::clone(&self.inner);
        let guard = match inner.admission.try_lock() {
            Ok(guard) => guard,
            Err(error) => {
                let error = super::retirement::lock_error(error);
                if error.code == ErrorCode::Busy {
                    return Err(error);
                }
                self.state
                    .opening
                    .preview_fatal
                    .get_or_insert(error.clone());
                return self.write_preview(completion, Err(error));
            }
        };
        if guard.retiring {
            self.state.opening.preview_retired = true;
        }
        let written = if guard.retiring {
            Err(super::retirement::closed())
        } else {
            candidate
        };
        self.write_preview(completion, written)
    }

    fn write_preview(
        &mut self,
        completion: &QueryCompletion,
        written: Result<QueryResult, BackendError>,
    ) -> Result<(bool, Result<QueryResult, BackendError>), BackendError> {
        match completion.complete(written.clone()) {
            Ok(changed) => Ok((changed, written)),
            Err(error) => {
                if error.code != ErrorCode::Busy {
                    self.state
                        .opening
                        .preview_fatal
                        .get_or_insert(error.clone());
                }
                Err(error)
            }
        }
    }

    fn observe_preview(
        &mut self,
        completion: &QueryCompletion,
    ) -> Result<octarium_api::RequestPoll<QueryResult>, BackendError> {
        let observed = completion.handle().try_poll();
        if let Err(error) = &observed
            && error.code != ErrorCode::Busy
        {
            self.state
                .opening
                .preview_fatal
                .get_or_insert(error.clone());
        }
        observed
    }

    pub(super) fn preview_request_outcome(
        &self,
        request: &octarium_api::RequestId,
    ) -> Result<Option<RetainedOutcome>, BackendError> {
        let pending = self
            .state
            .opening
            .previews
            .values()
            .chain(self.state.opening.preview_finished.iter())
            .find(|pending| pending.completion.id() == request);
        let Some(pending) = pending else {
            return Ok(None);
        };
        Ok(Some(match pending.completion.handle().try_poll()? {
            octarium_api::RequestPoll::Ready(actual) => {
                RetainedOutcome::Query(actual.map(Box::new))
            }
            octarium_api::RequestPoll::Pending => RetainedOutcome::Pending(RequestPhase::Executing),
        }))
    }

    /// Preserve a winning original terminal (normally queued cancellation)
    /// without admitting execution, producing a candidate or replaying IO.
    pub(super) fn observe_unexecuted_preview(
        &mut self,
        key: SessionKey,
        completion: QueryCompletion,
    ) {
        self.state
            .opening
            .preview_ids
            .insert(completion.id().clone());
        self.state
            .opening
            .preview_finished
            .push_back(PreviewPending {
                key,
                completion,
                result: None,
            });
        self.settle_history_previews();
    }

    pub(super) fn defer_opening_query(
        &mut self,
        query: &Query,
        completion: QueryCompletion,
    ) -> bool {
        match query {
            Query::ProjectAgentSettings { project, agent } => {
                let result = (|| {
                    let directory = self.state.runtime.agent_directory().ok_or_else(|| {
                        BackendError::new(ErrorCode::Unsupported, "Agent directory is unavailable")
                    })?;
                    if self.state.opening.pending.len() >= 256 {
                        return Err(BackendError::new(
                            ErrorCode::Backpressure,
                            "Opening readers are full",
                        ));
                    }
                    let registry = self.state.registry.clone();
                    let project = project.clone();
                    let agent = agent.clone();
                    let mut producer = self.state.opening.producer()?;
                    let token = self.state.opening.token();
                    self.state
                        .opening
                        .pending
                        .insert(token, Pending::Project(completion.clone()));
                    let tx = self.state.opening.tx.clone();
                    self.state
                        .runtime
                        .opening_workers()
                        .spawn(Box::new(move || {
                            let result = directory
                                .project_settings(&registry, &project, agent.as_deref())
                                .map(|settings| {
                                    QueryResult::ProjectAgentSettings(Box::new(settings))
                                })
                                .map_err(|detail| BackendError::new(ErrorCode::ReadFailed, detail));
                            producer.submitted = tx
                                .send(OpeningResult {
                                    id: producer.id,
                                    outcome: Outcome::Project(token, result),
                                })
                                .is_ok();
                            drop(producer);
                        }));
                    Ok(())
                })();
                if let Err(error) = result {
                    self.complete_opening_query(completion, Err(error));
                }
                true
            }
            Query::PreviewSessionHistory { session, source } => {
                self.state
                    .opening
                    .preview_ids
                    .insert(completion.id().clone());
                if let Err(error) =
                    self.admit_history_preview(session.clone(), source.clone(), completion.clone())
                {
                    self.state
                        .opening
                        .preview_finished
                        .push_back(PreviewPending {
                            key: session.clone(),
                            completion,
                            result: Some(Err(error)),
                        });
                }
                self.settle_history_previews();
                true
            }
            Query::DiscoverSessions { workspace } => {
                if let Err(error) = self.discover_opening(
                    workspace,
                    Pending::Discover(workspace.clone(), completion.clone()),
                ) {
                    self.complete_opening_query(completion, Err(error));
                } else {
                    self.state.retain(
                        completion.id().clone(),
                        RetainedOutcome::Pending(RequestPhase::Executing),
                    );
                }
                true
            }
            Query::History { session, since }
                if self
                    .state
                    .opening
                    .sessions
                    .get(&session.session)
                    .is_some_and(|opening| opening.history_loading) =>
            {
                if let Err(error) = self.validate_session(session) {
                    self.complete_opening_query(completion, Err(error));
                } else {
                    self.state.retain(
                        completion.id().clone(),
                        RetainedOutcome::Pending(RequestPhase::Executing),
                    );
                    let incarnation = self.state.opening.sessions[&session.session].incarnation;
                    self.state.opening.history_queries.push((
                        session.clone(),
                        incarnation,
                        since.clone(),
                        completion,
                    ));
                }
                true
            }
            _ => false,
        }
    }
    pub(super) fn register_opening(&mut self, key: &SessionKey) {
        let incarnation = match self.state.opening.open_epochs.get(&key.session) {
            Some(incarnation) => *incarnation,
            None => {
                let incarnation = self.state.opening.token();
                self.state
                    .opening
                    .open_epochs
                    .insert(key.session.clone(), incarnation);
                incarnation
            }
        };
        let resource = self
            .state
            .sessions
            .get(&key.session)
            .expect("retained resource");
        let native = self
            .state
            .runtime
            .session_catalog(&key.session)
            .ok()
            .and_then(|catalog| catalog.confirmed_identity(&key.session))
            .map(|identity| identity.locator)
            .or_else(|| self.state.opening.native.get(&key.session).cloned())
            .or_else(|| {
                resource.summary().session_file.as_ref().and_then(|path| {
                    self.state
                        .runtime
                        .session_catalog(&key.session)
                        .ok()?
                        .native_ref(&resource.summary().workspace_root, path)
                })
            });
        let native_session_id = self.state.runtime.native_session_id(&key.session).cloned();
        let revision = resource.transcript_revision().sources;
        let root = resource.summary().workspace_root.clone();
        if let Some(native_session_id) = native_session_id {
            self.state
                .sessions
                .get_mut(&key.session)
                .expect("resource")
                .adopt_native_session_id(native_session_id);
        }
        self.state.opening.sessions.insert(
            key.session.clone(),
            RetainedOpening {
                incarnation,
                catalog: 0,
                catalog_context: 0,
                source_revision: revision,
                history_loading: false,
                transitioned: false,
                history_error: None,
                deferred_catalog_diagnostics: Vec::new(),
            },
        );
        let runtime_history = self
            .state
            .runtime
            .session_catalog(&key.session)
            .is_ok_and(|catalog| catalog.requires_runtime_history(&key.session));
        if let Some(native) = native.filter(|_| !runtime_history) {
            let catalog = match self.state.runtime.session_catalog(&key.session) {
                Ok(catalog) => catalog,
                Err(error) => {
                    self.opening_history_refused(
                        key,
                        session_error(key, ErrorCode::Unsupported, error.to_string()),
                    );
                    return;
                }
            };
            let job_key = key.clone();
            let tx = self.state.opening.tx.clone();
            match self.state.opening.producer() {
                Ok(mut producer) => {
                    self.state
                        .opening
                        .sessions
                        .get_mut(&key.session)
                        .expect("opening")
                        .history_loading = true;
                    self.state
                        .runtime
                        .opening_workers()
                        .spawn(Box::new(move || {
                            let result = read_catalog_history(
                                catalog.as_ref(),
                                &root,
                                &job_key.session,
                                &native,
                            );
                            producer.submitted = tx
                                .send(OpeningResult {
                                    id: producer.id,
                                    outcome: Outcome::History(
                                        job_key,
                                        incarnation,
                                        revision,
                                        Box::new(result),
                                        catalog,
                                    ),
                                })
                                .is_ok();
                            drop(producer);
                        }));
                }
                Err(error) => self.opening_history_refused(key, error),
            }
        }
        if let Err(error) = self.start_opening_catalog(key) {
            let resource = self.state.sessions.get_mut(&key.session).expect("resource");
            resource.settings.catalog_error = Some(error.detail.clone());
            resource
                .settings
                .fail(SettingsFailureKind::Read, error.detail);
        }
    }
    pub(super) fn start_opening_catalog(
        &mut self,
        key: &SessionKey,
    ) -> Result<CommandResult, BackendError> {
        self.ensure_opening_workspace(&key.workspace)?;
        let root = self.workspace_root(&key.workspace)?;
        let incarnation = self
            .state
            .opening
            .sessions
            .get(&key.session)
            .ok_or_else(|| session_error(key, ErrorCode::NotOpen, "session is not open"))?
            .incarnation;
        let revision = self.state.sessions[&key.session]
            .transcript_revision()
            .sources;
        let reader = if self.state.runtime.agent_directory().is_some() {
            let catalog = self
                .state
                .runtime
                .session_catalog(&key.session)
                .map_err(|error| session_error(key, ErrorCode::Unsupported, error.to_string()))?;
            std::sync::Arc::new(move |workspace: &std::path::Path| {
                catalog
                    .model_catalog(workspace)
                    .map_err(|error| error.to_string())
            }) as octarium_agent_protocol::ModelCatalogReader
        } else {
            self.state.offline_reader.clone()
        };
        let tx = self.state.opening.tx.clone();
        self.retry_opening_history(key);
        let mut producer = self.state.opening.producer()?;
        let token = self.state.opening.token();
        let opening = self
            .state
            .opening
            .sessions
            .get_mut(&key.session)
            .expect("validated opening");
        opening.catalog = token;
        opening.transitioned = false;
        opening.source_revision = revision;
        let resource = self.state.sessions.get_mut(&key.session).expect("resource");
        opening.catalog_context = resource
            .settings
            .begin(SettingsStage::Loading, std::time::Instant::now());
        resource.settings.catalog_loading = true;
        resource.settings.catalog_error = None;
        self.state
            .opening
            .pending
            .insert(token, Pending::Catalog(key.clone(), None));
        let job_key = key.clone();
        self.state
            .runtime
            .opening_workers()
            .spawn(Box::new(move || {
                let result = reader(&root);
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::Catalog(job_key, incarnation, token, result),
                    })
                    .is_ok();
                drop(producer);
            }));
        self.publish_session(&key.session)?;
        Ok(CommandResult::Applied { revision: 0 })
    }
    fn opening_history_refused(&mut self, key: &SessionKey, error: BackendError) {
        let opening = self
            .state
            .opening
            .sessions
            .get_mut(&key.session)
            .expect("opening");
        opening.history_loading = false;
        opening.history_error = Some(session_error(key, error.code, error.detail.clone()));
        let resource = self.state.sessions.get_mut(&key.session).expect("resource");
        let loading = resource.settings.catalog_loading;
        let operation = resource.settings.operation.clone();
        resource
            .settings
            .fail(SettingsFailureKind::Read, error.detail);
        resource.settings.catalog_loading = loading;
        if loading {
            resource.settings.operation = operation;
        }
        self.flush_catalog_diagnostics(&key.session);
    }

    /// Diagnostics belong to the accepted catalog attempt, independently of a
    /// later Retry clearing its displayed error. Publish after history settles.
    fn flush_catalog_diagnostics(&mut self, id: &SessionId) {
        let opening = self.state.opening.sessions.get_mut(id).expect("opening");
        if opening.history_loading || opening.deferred_catalog_diagnostics.is_empty() {
            return;
        }
        let resource = self.state.sessions.get_mut(id).expect("resource");
        let current = resource.transcript_revision().sources;
        let current_catalog = opening.source_revision == current;
        for message in std::mem::take(&mut opening.deferred_catalog_diagnostics) {
            resource.apply_session_event(
                octarium_domain::session::event::SessionEvent::Diagnostic {
                    message,
                    origin: crate::domain::DiagnosticOrigin::ModelDiscovery,
                },
            );
        }
        // Account only for our own diagnostic mutation; never rehabilitate a
        // catalog that was already stale because authoritative sources changed.
        if current_catalog {
            opening.source_revision = resource.transcript_revision().sources;
        }
    }
    fn retry_opening_history(&mut self, key: &SessionKey) {
        if self
            .state
            .runtime
            .session_catalog(&key.session)
            .is_ok_and(|catalog| catalog.requires_runtime_history(&key.session))
        {
            return;
        }
        let Some(opening) = self.state.opening.sessions.get(&key.session) else {
            return;
        };
        if opening.history_loading || opening.history_error.is_none() {
            return;
        }
        let resource = &self.state.sessions[&key.session];
        let Some(native) = self
            .state
            .runtime
            .session_catalog(&key.session)
            .ok()
            .and_then(|catalog| catalog.confirmed_identity(&key.session))
            .map(|identity| identity.locator)
            .or_else(|| self.state.opening.native.get(&key.session).cloned())
            .or_else(|| {
                resource.summary().session_file.as_ref().and_then(|path| {
                    self.state
                        .runtime
                        .session_catalog(&key.session)
                        .ok()?
                        .native_ref(&resource.summary().workspace_root, path)
                })
            })
        else {
            return;
        };
        let incarnation = opening.incarnation;
        let catalog = match self.state.runtime.session_catalog(&key.session) {
            Ok(catalog) => catalog,
            Err(_) => return,
        };
        let root = resource.summary().workspace_root.clone();
        let revision = resource.transcript_revision().sources;
        let tx = self.state.opening.tx.clone();
        let mut producer = match self.state.opening.producer() {
            Ok(producer) => producer,
            Err(error) => {
                self.opening_history_refused(key, error);
                return;
            }
        };
        let opening = self
            .state
            .opening
            .sessions
            .get_mut(&key.session)
            .expect("opening");
        opening.source_revision = revision;
        opening.history_loading = true;
        opening.history_error = None;
        let key = key.clone();
        self.state
            .runtime
            .opening_workers()
            .spawn(Box::new(move || {
                let result = read_catalog_history(catalog.as_ref(), &root, &key.session, &native);
                producer.submitted = tx
                    .send(OpeningResult {
                        id: producer.id,
                        outcome: Outcome::History(
                            key,
                            incarnation,
                            revision,
                            Box::new(result),
                            catalog,
                        ),
                    })
                    .is_ok();
                drop(producer);
            }));
    }
    fn check_opening_selection(&mut self, key: &SessionKey) {
        // Session-discovered choices are opaque until attachment. An empty
        // offline catalog cannot invalidate cached display values or authorize
        // replaying them into a different native conversation.
        if self
            .state
            .runtime
            .session_profile(&key.session)
            .is_some_and(|profile| {
                profile.settings_discovery() == octarium_agent_protocol::SettingsDiscovery::Session
            })
        {
            return;
        }
        let opening = &self.state.opening.sessions[&key.session];
        let resource = self.state.sessions.get_mut(&key.session).expect("resource");
        if opening.history_loading
            || opening.history_error.is_some()
            || resource.settings.catalog_loading
            || resource.settings.catalog_error.is_some()
            || !resource.settings.catalog_loaded
        {
            return;
        }
        if resource
            .settings
            .recorded
            .as_ref()
            .is_some_and(|selection| selection.model.is_some())
            && resource
                .settings
                .local
                .as_ref()
                .and_then(|selection| selection.model.as_ref())
                .is_none()
        {
            resource.settings.fail(
                SettingsFailureKind::Read,
                "Saved model is unavailable; select an available model",
            );
        } else if resource
            .settings
            .local
            .as_ref()
            .and_then(|selection| selection.model.as_ref())
            .is_some_and(|selected| {
                !resource
                    .settings
                    .models
                    .iter()
                    .any(|model| model.identity() == selected.identity())
            })
        {
            resource.settings.fail(
                SettingsFailureKind::Read,
                "Selected model is unavailable; select an available model",
            );
        }
    }
    fn opening_eligible(&self, key: &SessionKey, incarnation: u64) -> bool {
        self.state.workspace == key.workspace
            && !self.opening_workspace_prepared(&key.workspace)
            && self
                .state
                .opening
                .sessions
                .get(&key.session)
                .is_some_and(|opening| opening.incarnation == incarnation)
            && !self.state.runtime.is_starting(&key.session)
            && self.state.runtime.generation(&key.session).is_none()
            && self
                .state
                .sessions
                .get(&key.session)
                .is_some_and(|resource| {
                    matches!(
                        resource.close_phase(),
                        crate::sessions::resource::ClosePhase::Open
                    ) && !resource.workspace_switch_prepared()
                })
    }
    pub(super) fn invalidate_opening_transitions(&mut self, changed: &mut Vec<SessionId>) {
        let ids: Vec<_> = self.state.opening.sessions.keys().cloned().collect();
        for id in ids {
            if self.invalidate_opening_transition(&id) {
                changed.push(id);
            }
        }
    }

    /// Finalizes an opening fence before publishing the transition it protects.
    pub(super) fn invalidate_opening_transition(&mut self, id: &SessionId) -> bool {
        let Some(opening) = self.state.opening.sessions.get(id) else {
            return false;
        };
        let transitioning = self.state.runtime.is_starting(id)
            || self.opening_workspace_prepared(&self.state.workspace)
            || self.state.runtime.generation(id).is_some()
            || self.state.sessions.get(id).is_some_and(|resource| {
                !matches!(
                    resource.close_phase(),
                    crate::sessions::resource::ClosePhase::Open
                ) || resource.workspace_switch_prepared()
            });
        if !transitioning || opening.transitioned {
            return false;
        }
        let incarnation = self.state.opening.token();
        let opening = self.state.opening.sessions.get_mut(id).expect("opening");
        opening.incarnation = incarnation;
        self.state
            .opening
            .open_epochs
            .insert(id.clone(), incarnation);
        opening.transitioned = true;
        if opening.history_loading {
            opening.history_loading = false;
            opening.history_error = Some(session_error(
                &SessionKey {
                    workspace: self.state.workspace.clone(),
                    session: id.clone(),
                },
                ErrorCode::ReadFailed,
                "History load interrupted by session transition; Retry after returning to the session",
            ));
        }
        self.flush_catalog_diagnostics(id);
        true
    }
    pub(super) fn receive_opening(&mut self, changed: &mut Vec<SessionId>) {
        self.settle_history_previews();
        for _ in 0..crate::sessions::service::EVENT_QUOTA {
            let Ok(outcome) = self.state.opening.rx.try_recv() else {
                break;
            };
            if !self.state.opening.claim_producer(outcome.id) {
                continue;
            }
            match outcome.outcome {
                Outcome::Project(token, result) => {
                    if let Some(Pending::Project(completion)) =
                        self.state.opening.pending.remove(&token)
                    {
                        self.complete_opening_query(completion, result);
                    }
                }
                Outcome::Preview(token, result) => {
                    if let Some(pending) = self.state.opening.previews.get_mut(&token)
                        && pending.result.is_none()
                    {
                        pending.result = Some(result);
                    }
                    self.settle_history_previews();
                }
                Outcome::Discovery(token, result) => {
                    let Some(pending) = self.state.opening.pending.remove(&token) else {
                        continue;
                    };
                    match pending {
                        Pending::Open(key, incarnation, completion) => {
                            let result = result
                                .map_err(|detail| {
                                    session_error(&key, ErrorCode::ReadFailed, detail)
                                })
                                .and_then(|summaries| {
                                    self.validate_session(&key)?;
                                    if self.state.opening.open_epochs.get(&key.session)
                                        != Some(&incarnation)
                                    {
                                        return Err(session_error(
                                            &key,
                                            ErrorCode::Rejected,
                                            "Session opening was replaced",
                                        ));
                                    }
                                    if token == self.state.opening.discovery {
                                        self.merge_catalog_sessions(summaries)?;
                                    } else if !self.state.sessions.contains_key(&key.session) {
                                        self.merge_catalog_sessions(
                                            summaries
                                                .into_iter()
                                                .filter(|saved| saved.summary.id == key.session)
                                                .collect(),
                                        )?;
                                    }
                                    #[cfg(test)]
                                    if std::mem::take(
                                        &mut self.state.opening.hold_next_saved_registration,
                                    ) {
                                        return self.test_with_opening_producers_held(|worker| {
                                            worker.open_session(key)
                                        });
                                    }
                                    self.open_session(key)
                                });
                            self.complete_opening_command(completion, result);
                        }
                        Pending::Discover(workspace, completion) => {
                            let result = result
                                .map_err(|detail| BackendError::new(ErrorCode::ReadFailed, detail))
                                .and_then(|summaries| {
                                    self.validate_workspace(&workspace)?;
                                    if token != self.state.opening.discovery {
                                        return Err(BackendError::new(
                                            ErrorCode::Rejected,
                                            "Session discovery was superseded",
                                        ));
                                    }
                                    self.merge_catalog_sessions(summaries)?;
                                    self.discover_sessions(workspace)
                                });
                            self.complete_opening_query(completion, result);
                        }
                        Pending::Catalog(_, _) | Pending::Project(_) => {
                            unreachable!("discovery token belongs to discovery")
                        }
                    }
                }
                Outcome::History(key, incarnation, revision, result, catalog) => {
                    if !self
                        .state
                        .opening
                        .sessions
                        .get(&key.session)
                        .is_some_and(|opening| opening.incarnation == incarnation)
                    {
                        continue;
                    }
                    self.state
                        .opening
                        .sessions
                        .get_mut(&key.session)
                        .expect("opening")
                        .history_loading = false;
                    changed.push(key.session.clone());
                    if !self.opening_eligible(&key, incarnation)
                        || self.state.sessions[&key.session]
                            .transcript_revision()
                            .sources
                            != revision
                    {
                        let detail = "History load interrupted by session transition; Retry after returning to the session";
                        self.state
                            .opening
                            .sessions
                            .get_mut(&key.session)
                            .expect("opening")
                            .history_error =
                            Some(session_error(&key, ErrorCode::ReadFailed, detail));
                        if self.state.runtime.generation(&key.session).is_none() {
                            let resource =
                                self.state.sessions.get_mut(&key.session).expect("resource");
                            let loading = resource.settings.catalog_loading;
                            let operation = resource.settings.operation.clone();
                            resource.settings.fail(SettingsFailureKind::Read, detail);
                            resource.settings.catalog_loading = loading;
                            if loading {
                                resource.settings.operation = operation;
                            }
                            changed.push(key.session.clone());
                        }
                        self.flush_catalog_diagnostics(&key.session);
                        continue;
                    }
                    let result = (*result).and_then(|opening| {
                        catalog.admit_opening(opening).map_err(|error| {
                            BackendError::new(ErrorCode::ReadFailed, error.to_string())
                        })
                    });
                    let native = if result.is_ok() {
                        self.state.runtime.refresh_native_identity(&key.session)
                    } else {
                        None
                    };
                    let resource = self.state.sessions.get_mut(&key.session).expect("resource");
                    if let Some(native) = native {
                        resource.adopt_native_session_id(native);
                    }
                    match result {
                        Ok(opening) => {
                            let saved = opening.history;
                            resource
                                .conversation_mut()
                                .subagent_observation
                                .restore(*saved.observation);
                            for entry in &saved.batch.entries {
                                if let crate::domain::session::history::SessionEntryKind::Message(
                                    message,
                                ) = &entry.kind
                                {
                                    resource.cache_first_message(message);
                                }
                            }
                            for effect in resource
                                .apply_labeled_history_batch(saved.batch, HistoryApplyMode::Full)
                            {
                                match effect {
                                    HistoryEffect::SessionName(name) => resource.set_name(name),
                                }
                            }
                            let selection = saved.selection;
                            let conversation = resource.conversation_mut();
                            conversation.current_provider =
                                selection.model.as_ref().map(|m| m.provider.clone());
                            conversation.current_model =
                                selection.model.as_ref().map(|m| m.id.clone());
                            conversation.current_thinking_level = selection
                                .thinking
                                .as_ref()
                                .map(|level| level.as_str().to_owned());
                            resource.settings.recorded = Some(selection);
                            if !resource.settings.local_explicit
                                && !resource.settings.catalog_loading
                                && resource.settings.catalog_loaded
                                && resource.settings.catalog_error.is_none()
                                && let Some(default) = &resource.settings.local_default
                            {
                                resource.settings.local = Some(OfflineSettings::selection(
                                    &resource.settings.models,
                                    &resource.settings.local_capabilities,
                                    default,
                                    resource.settings.recorded.as_ref(),
                                    &key.session.0,
                                ));
                                resource.settings.sync_local_levels();
                            }
                            if !resource.settings.catalog_loading {
                                resource.settings.operation = None;
                            }
                            self.state
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .source_revision = resource.transcript_revision().sources;
                        }
                        Err(error) => {
                            let detail = error.detail.clone();
                            let loading = resource.settings.catalog_loading;
                            let operation = resource.settings.operation.clone();
                            resource
                                .settings
                                .fail(SettingsFailureKind::Read, detail.clone());
                            resource.settings.catalog_loading = loading;
                            if loading {
                                resource.settings.operation = operation;
                            }
                            self.state
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .history_error = Some(session_error(&key, error.code, detail));
                        }
                    }
                    self.flush_catalog_diagnostics(&key.session);
                    self.check_opening_selection(&key);
                    changed.push(key.session);
                }
                Outcome::Catalog(key, incarnation, token, result) => {
                    let Some(Pending::Catalog(pending_key, completion)) =
                        self.state.opening.pending.remove(&token)
                    else {
                        continue;
                    };
                    let eligible = pending_key == key
                        && self.opening_eligible(&key, incarnation)
                        && self
                            .state
                            .opening
                            .sessions
                            .get(&key.session)
                            .is_some_and(|opening| {
                                opening.catalog == token
                                    && self.state.sessions[&key.session].settings.catalog_loading
                                    && self.state.sessions[&key.session]
                                        .transcript_revision()
                                        .sources
                                        == opening.source_revision
                                    && self.state.sessions[&key.session].settings.context
                                        == opening.catalog_context
                            });
                    if !eligible {
                        if self
                            .state
                            .opening
                            .sessions
                            .get(&key.session)
                            .is_some_and(|opening| {
                                opening.incarnation == incarnation
                                    && opening.catalog == token
                                    && self.state.sessions[&key.session].settings.context
                                        == opening.catalog_context
                            })
                            && self.state.runtime.generation(&key.session).is_none()
                        {
                            self.state.sessions.get_mut(&key.session).expect("resource").settings.fail(SettingsFailureKind::Read, "Settings load interrupted by session transition; Retry after returning to the session");
                            changed.push(key.session.clone());
                        }
                        if let Some(completion) = completion {
                            self.complete_opening_command(completion, Err(session_error(&key, ErrorCode::Rejected, "Settings load interrupted by session transition; Retry after returning to the session")));
                        }
                        continue;
                    }
                    let history_pending = self.state.opening.sessions[&key.session].history_loading;
                    let history_failed = self.state.opening.sessions[&key.session]
                        .history_error
                        .is_some();
                    let resource = self.state.sessions.get_mut(&key.session).expect("resource");
                    resource.settings.catalog_loading = false;
                    let result = match result {
                        Ok(data) => {
                            if !resource.settings.local_explicit
                                && !history_pending
                                && !history_failed
                            {
                                resource.settings.local = Some(OfflineSettings::selection(
                                    &data.models,
                                    &data.capabilities,
                                    &data.default,
                                    resource.settings.recorded.as_ref(),
                                    &key.session.0,
                                ));
                            }
                            resource.settings.models = data.models;
                            resource.settings.local_capabilities = data.capabilities;
                            resource.settings.local_default = Some(data.default);
                            resource.settings.catalog_loaded = true;
                            resource.settings.catalog_error = None;
                            resource.settings.sync_local_levels();
                            resource.settings.finish_explicit_recovery();
                            resource.settings.operation = None;
                            Ok(CommandResult::Applied { revision: 0 })
                        }
                        Err(detail) => {
                            resource.settings.catalog_error = Some(detail.clone());
                            self.state
                                .opening
                                .sessions
                                .get_mut(&key.session)
                                .expect("opening")
                                .deferred_catalog_diagnostics
                                .push(detail.clone());
                            resource
                                .settings
                                .fail(SettingsFailureKind::Read, detail.clone());
                            Err(session_error(&key, ErrorCode::ReadFailed, detail))
                        }
                    };
                    self.flush_catalog_diagnostics(&key.session);
                    if let Some(completion) = completion {
                        self.complete_opening_command(completion, result);
                    }
                    self.check_opening_selection(&key);
                    changed.push(key.session);
                }
            }
        }
        let queries = std::mem::take(&mut self.state.opening.history_queries);
        for (key, incarnation, since, completion) in queries {
            if !self
                .state
                .opening
                .sessions
                .get(&key.session)
                .is_some_and(|opening| opening.incarnation == incarnation)
            {
                self.complete_opening_query(
                    completion,
                    Err(session_error(
                        &key,
                        ErrorCode::Rejected,
                        "Session opening was replaced",
                    )),
                );
            } else if self.state.opening.sessions[&key.session].history_loading {
                self.state
                    .opening
                    .history_queries
                    .push((key, incarnation, since, completion));
            } else {
                let result = self.session_history(key, since);
                self.complete_opening_query(completion, result);
            }
        }
    }
}

fn read_catalog_history(
    catalog: &dyn octarium_agent_protocol::AgentCatalog,
    workspace: &std::path::Path,
    expected: &SessionId,
    native: &octarium_agent_protocol::NativeSessionRef,
) -> Result<SavedOpening, BackendError> {
    let opening = catalog
        .open_saved(workspace, expected, native)
        .map_err(|error| {
            let code = if matches!(
                &error,
                octarium_agent_protocol::AgentCatalogError::SourceMissing { .. }
            ) {
                ErrorCode::SourceMissing
            } else {
                ErrorCode::ReadFailed
            };
            BackendError::new(code, error.to_string())
        })?;
    if &opening.session != expected || &opening.native != native {
        return Err(BackendError::new(
            ErrorCode::ReadFailed,
            "Saved session identity changed during opening",
        ));
    }
    Ok(opening)
}
