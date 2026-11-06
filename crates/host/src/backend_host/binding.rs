//! One desktop slot's staged Backend-owned workspace replacement.
use std::{
    sync::{Arc, mpsc},
    time::Instant,
};

use octarium_api::{
    Command, CommandResult, Query, QueryResult, RequestHandle, RequestPoll, ServiceId,
    WorkspaceKey, commands::ReleasePreparation, snapshots::ReleaseProgress,
};

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostBinding {
    owner: u64,
    revision: u64,
    backend: BackendId,
    workspace: Option<WorkspaceKey>,
    service: Option<ServiceId>,
}
impl HostBinding {
    pub fn backend(&self) -> &BackendId {
        &self.backend
    }
    pub fn workspace(&self) -> Option<&WorkspaceKey> {
        self.workspace.as_ref()
    }
    pub fn service(&self) -> Option<&ServiceId> {
        self.service.as_ref()
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostTransition {
    source: HostBinding,
    sequence: u64,
}
impl HostTransition {
    pub fn source(&self) -> &HostBinding {
        &self.source
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostRebindPhase {
    Preparing,
    Prepared,
    Approving,
    Approved,
    Validating,
    Releasing,
    Retiring,
    Publishing,
    Cancelling,
    Cancelled,
    Rebound,
    Failed,
}
#[derive(Clone, Debug)]
pub enum HostRebindPoll {
    Preparing,
    Prepared(Option<ReleasePreparation>),
    Approving,
    Approved(Option<ReleasePreparation>),
    Validating,
    Releasing {
        progress: Option<ReleaseProgress>,
    },
    Retiring,
    Rebound(HostBinding),
    Cancelled,
    Failed {
        phase: HostRebindPhase,
        detail: String,
        progress: Option<ReleaseProgress>,
    },
}
#[derive(Clone, Debug, PartialEq)]
struct TargetFacts {
    registry_state: crate::persistence::BackendStateV1,
    registry: Option<(
        crate::domain::workspace::WorkspaceDefinition,
        crate::domain::workspace::ProjectMetadata,
    )>,
    root: Option<PathBuf>,
    #[cfg(unix)]
    identity: Option<(u64, u64)>,
}
struct Validation {
    receive: mpsc::Receiver<Result<(), String>>,
    worker: JoinHandle<()>,
    finished_at: Arc<std::sync::Mutex<Option<Instant>>>,
}
enum CancellationProof {
    Unattempted,
    Pending(RequestHandle<QueryResult>),
    Finished(Result<(), String>),
}
pub(super) struct TransitionState {
    token: HostTransition,
    phase: HostRebindPhase,
    pub(super) candidate: Option<Box<LocalBackendHost>>,
    facts: TargetFacts,
    source_facts: TargetFacts,
    preparation: Option<ReleasePreparation>,
    command: Option<RequestHandle<CommandResult>>,
    validate: Option<RequestHandle<QueryResult>>,
    progress_query: Option<RequestHandle<QueryResult>>,
    progress: Option<ReleaseProgress>,
    validation: Option<Validation>,
    validation_retirement_error: Option<String>,
    failure: Option<(HostRebindPhase, String)>,
    cancel_requested: bool,
    committed: bool,
    released: bool,
    retirement_timeout: Duration,
    deadline: Option<Instant>,
    clock: HostClock,
    rebound: Option<HostBinding>,
    original_commands: Vec<RequestHandle<CommandResult>>,
    original_queries: Vec<RequestHandle<QueryResult>>,
    cancellation_proof: CancellationProof,
}
impl TransitionState {
    fn validation_failure(&mut self, detail: &str) -> HostError {
        error(
            self.validation_retirement_error
                .get_or_insert_with(|| detail.into())
                .clone(),
        )
    }
    fn poll_validation(&mut self, deadline: Option<Instant>) -> Result<bool, HostError> {
        let Some(validation) = self.validation.as_ref() else {
            return self
                .validation_retirement_error
                .as_ref()
                .map_or(Ok(true), |detail| Err(error(detail.clone())));
        };
        if !validation.worker.is_finished() {
            if let Some(detail) = &self.validation_retirement_error {
                return Err(error(detail.clone()));
            }
            if deadline.is_some_and(|deadline| self.clock.now() >= deadline) {
                return Err(self.validation_failure(
                    "target validation worker did not retire within the original deadline",
                ));
            }
            return Ok(false);
        }
        let validation = self.validation.take().expect("finished validation");
        if validation.worker.join().is_err() {
            return Err(self.validation_failure("target validation worker panicked"));
        }
        let at = match validation.finished_at.lock() {
            Ok(at) => *at,
            Err(_) => {
                return Err(self.validation_failure("validation completion clock poisoned"));
            }
        };
        if at.is_none()
            || (!self.clock.is_manual()
                && deadline.is_some_and(|deadline| at.is_some_and(|at| at > deadline)))
        {
            return Err(self.validation_failure(
                "target validation worker missed the original retirement deadline",
            ));
        }
        let result = match validation.receive.try_recv() {
            Ok(result) => result,
            Err(_) => {
                return Err(self.validation_failure("target validation worker lost its result"));
            }
        };
        if let Some(detail) = &self.validation_retirement_error {
            return Err(error(detail.clone()));
        }
        result.map_err(error)?;
        Ok(true)
    }
    pub(super) fn join_validation(&mut self, deadline: Instant) -> Result<(), HostError> {
        let deadline = self
            .deadline
            .map_or(deadline, |original| original.min(deadline));
        for _ in 0..20_000 {
            match self.poll_validation(Some(deadline)) {
                Ok(true) => return Ok(()),
                Ok(false) => thread::sleep(Duration::from_millis(2)),
                Err(error) if self.validation_retirement_error.is_some() => return Err(error),
                // A failed filesystem check is still a genuinely joined
                // worker; its semantic failure stays in the transition.
                Err(_) => return Ok(()),
            }
        }
        Err(self.validation_failure("validation join exceeded the retirement deadline"))
    }
}
#[cfg(test)]
pub(super) type ValidationHook = Arc<dyn Fn() + Send + Sync>;
#[cfg(test)]
pub(super) type TestFactory = Arc<
    dyn Fn(
            SplitStorePaths,
            AdoptedSplit,
            Option<WorkspaceKey>,
        ) -> Result<LocalBackendHost, HostError>
        + Send
        + Sync,
>;

pub(super) fn allocate_owner() -> Result<u64, HostError> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut current = COUNTER.load(Ordering::SeqCst);
    loop {
        let next = current
            .checked_add(1)
            .ok_or_else(|| error("host binding identity exhausted"))?;
        match COUNTER.compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return Ok(next),
            Err(actual) => current = actual,
        }
    }
}
fn error(detail: impl Into<String>) -> HostError {
    HostError::Backend(detail.into())
}
fn backend_error(error: octarium_api::BackendError) -> HostError {
    HostError::Backend(error.to_string())
}
fn poll<T: Clone>(request: &RequestHandle<T>) -> Result<Option<T>, HostError> {
    let observed = match request.try_poll() {
        Err(error) if error.code == octarium_api::ErrorCode::Busy => return Ok(None),
        result => result.map_err(backend_error)?,
    };
    match observed {
        RequestPoll::Pending => Ok(None),
        RequestPoll::Ready(result) => result.map(Some).map_err(backend_error),
    }
}
fn read_pair(
    paths: &SplitStorePaths,
    generation: &str,
    backend: &BackendId,
) -> Result<AdoptedSplit, HostError> {
    let activation = load_activation(paths)?.ok_or(HostError::NotActivated)?;
    if activation.generation != generation || &activation.backend_id != backend {
        return Err(error("adopted activation identity or generation changed"));
    }
    let published = read_generation(paths, &activation)?;
    Ok(AdoptedSplit {
        generation: generation.into(),
        backend_id: backend.clone(),
        published,
    })
}
fn target_facts(
    adopted: &AdoptedSplit,
    target: Option<&WorkspaceKey>,
) -> Result<TargetFacts, HostError> {
    let mut facts = TargetFacts {
        registry_state: adopted.published.backend_state.clone(),
        registry: None,
        root: None,
        #[cfg(unix)]
        identity: None,
    };
    let Some(target) = target else {
        return Ok(facts);
    };
    if target.backend != adopted.backend_id {
        return Err(error("target belongs to another backend"));
    }
    let definition = adopted
        .published
        .backend_state
        .workspaces
        .get(&target.workspace)
        .ok_or_else(|| error("target workspace is not registered"))?;
    let project = adopted
        .published
        .backend_state
        .projects
        .get(&definition.project_id)
        .ok_or_else(|| error("target project is not registered"))?;
    let service = WorkspaceService::for_workspace(project.id.as_path(), target.workspace.clone())
        .map_err(|e| HostError::Workspace(e.to_string()))?;
    facts.root = Some(service.root().to_path_buf());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let metadata = std::fs::metadata(service.root()).map_err(|e| error(e.to_string()))?;
        facts.identity = Some((metadata.dev(), metadata.ino()));
    }
    facts.registry = Some((definition.clone(), project.clone()));
    Ok(facts)
}
impl LocalBackendHost {
    pub(super) fn poll_candidate_cleanup(&mut self) -> Result<bool, HostError> {
        let Some(candidate) = self.candidate_cleanup.as_mut() else {
            return Ok(true);
        };
        let deadline = candidate
            .retirement_deadline
            .expect("original candidate cleanup deadline");
        if let Err(error) = candidate.start_retirement(deadline) {
            candidate.retirement_error.get_or_insert(error.to_string());
        }
        if !candidate.poll_retirement()? {
            return Ok(false);
        }
        self.candidate_cleanup = None;
        Ok(true)
    }
    pub fn binding(&self) -> HostBinding {
        HostBinding {
            owner: self.owner,
            revision: self.revision,
            backend: self.backend_id.clone(),
            workspace: self.workspace.clone(),
            service: self.service_id(),
        }
    }
    fn check_transition(&self, token: &HostTransition) -> Result<(), HostError> {
        if self.closed
            || self
                .transition
                .as_ref()
                .is_none_or(|state| &state.token != token)
        {
            return Err(error("host transition is stale or closed"));
        }
        let state = self.transition.as_ref().expect("checked transition");
        if state.phase != HostRebindPhase::Rebound && self.binding() != token.source {
            return Err(error("source binding changed"));
        }
        Ok(())
    }
    /// Performs filesystem preparation on a background/headless caller.
    /// The candidate is private until actual release and retirement complete.
    pub fn prepare_rebind(
        &mut self,
        expected: &HostBinding,
        target: Option<WorkspaceKey>,
    ) -> Result<HostTransition, HostError> {
        if self.shared_registry.is_some() {
            return Err(error("retained workspace hosts cannot use legacy rebind"));
        }
        if self.closed || &self.binding() != expected {
            return Err(error("source binding is stale or closed"));
        }
        if !self.poll_candidate_cleanup()? {
            return Err(error("previous candidate cleanup remains owned"));
        }
        self.revision
            .checked_add(1)
            .ok_or_else(|| error("binding revision exhausted"))?;
        if self.retirement_deadline.is_some() {
            return Err(error(
                "outgoing binding is retired; accepted teardown requires recovery",
            ));
        }
        if self.transition.as_ref().is_some_and(|state| {
            !matches!(
                state.phase,
                HostRebindPhase::Rebound | HostRebindPhase::Cancelled
            )
        }) {
            return Err(error("a host transition remains owned"));
        }
        if target == self.workspace {
            return Err(error("target is already bound"));
        }
        let sequence = self
            .next_transition
            .checked_add(1)
            .ok_or_else(|| error("host transition sequence exhausted"))?;
        self.next_transition = sequence;
        let adopted = read_pair(&self.paths, &self.generation, &self.backend_id)?;
        let source_facts = target_facts(&adopted, self.workspace.as_ref())?;
        let facts = target_facts(&adopted, target.as_ref())?;
        #[cfg(test)]
        let mut candidate = if let Some(factory) = &self.factory {
            factory(self.paths.clone(), adopted, target)?
        } else {
            Self::compose_configured(
                self.paths.clone(),
                adopted,
                target,
                self.session_root_override.clone(),
                self.runtime_dependencies.clone(),
            )?
        };
        #[cfg(not(test))]
        let mut candidate = Self::compose_configured(
            self.paths.clone(),
            adopted,
            target,
            self.session_root_override.clone(),
            self.runtime_dependencies.clone(),
        )?;
        candidate.session_root_override = self.session_root_override.clone();
        candidate.session_drafts = Arc::clone(&self.session_drafts);
        candidate.clock = self.clock.clone();
        self.candidate_cleanup = Some(Box::new(candidate));
        let command = match self
            .handle()
            .map(|handle| {
                handle.command(Command::PrepareWorkspaceRelease {
                    workspace: self.workspace.clone().expect("scoped handle"),
                })
            })
            .transpose()
        {
            Ok(command) => command,
            Err(refusal) => {
                let deadline = self.clock.now() + Duration::from_secs(2);
                let candidate = self.candidate_cleanup.as_mut().expect("owned candidate");
                if let Err(error) = candidate.start_retirement(deadline) {
                    candidate.retirement_error.get_or_insert(error.to_string());
                }
                let _ = self.poll_candidate_cleanup();
                return Err(backend_error(refusal));
            }
        };
        let token = HostTransition {
            source: expected.clone(),
            sequence,
        };
        let original_commands = command.iter().cloned().collect();
        self.transition = Some(TransitionState {
            token: token.clone(),
            phase: if command.is_some() {
                HostRebindPhase::Preparing
            } else {
                HostRebindPhase::Prepared
            },
            candidate: self.candidate_cleanup.take(),
            facts,
            source_facts,
            preparation: None,
            command,
            validate: None,
            progress_query: None,
            progress: None,
            validation: None,
            validation_retirement_error: None,
            failure: None,
            cancel_requested: false,
            committed: false,
            released: false,
            retirement_timeout: Duration::ZERO,
            deadline: None,
            clock: self.clock.clone(),
            rebound: None,
            original_commands,
            original_queries: Vec::new(),
            cancellation_proof: CancellationProof::Unattempted,
        });
        Ok(token)
    }
    pub fn approve_rebind(&mut self, token: &HostTransition) -> Result<(), HostError> {
        self.check_transition(token)?;
        let state = self.transition.as_mut().expect("checked transition");
        if state.phase != HostRebindPhase::Prepared || state.cancel_requested {
            return Err(error("transition is not awaiting approval"));
        }
        if let Some(preparation) = &state.preparation {
            state.command = Some(
                self.backend
                    .as_ref()
                    .expect("prepared backend")
                    .handle()
                    .command(Command::ApproveWorkspaceRelease {
                        token: preparation.token.clone(),
                        leases: preparation.leases.clone(),
                    })
                    .map_err(backend_error)?,
            );
            state
                .original_commands
                .push(state.command.as_ref().expect("admitted approval").clone());
            state.phase = HostRebindPhase::Approving;
        } else {
            state.phase = HostRebindPhase::Approved;
        }
        Ok(())
    }
    pub fn cancel_rebind(&mut self, token: &HostTransition) -> Result<(), HostError> {
        self.check_transition(token)?;
        let state = self.transition.as_mut().expect("checked transition");
        if state.committed
            || state.cancel_requested
            || matches!(
                state.phase,
                HostRebindPhase::Cancelled
                    | HostRebindPhase::Rebound
                    | HostRebindPhase::Retiring
                    | HostRebindPhase::Publishing
            )
        {
            if let CancellationProof::Finished(Err(detail)) = &state.cancellation_proof {
                return Err(error(format!("transition cannot be cancelled: {detail}")));
            }
            return Err(error("transition cannot be cancelled"));
        }
        state.cancel_requested = true;
        Ok(())
    }
    /// Admission only. Target filesystem validation runs on an owned thread
    /// after the original Validate query settles, immediately before commit.
    pub fn commit_rebind(
        &mut self,
        token: &HostTransition,
        retirement_timeout: Duration,
    ) -> Result<(), HostError> {
        self.check_transition(token)?;
        let state = self.transition.as_mut().expect("checked transition");
        if state.phase != HostRebindPhase::Approved || state.cancel_requested {
            return Err(error("transition is not approved"));
        }
        state.retirement_timeout = retirement_timeout;
        state.validate = state
            .preparation
            .as_ref()
            .map(|p| {
                self.backend
                    .as_ref()
                    .expect("prepared backend")
                    .handle()
                    .query(Query::ValidateWorkspaceRelease {
                        token: p.token.clone(),
                    })
            })
            .transpose()
            .map_err(backend_error)?;
        state
            .original_queries
            .extend(state.validate.iter().cloned());
        state.phase = HostRebindPhase::Validating;
        Ok(())
    }

    /// Prepare a new post-release target after publication validation failed.
    /// This background/headless method preserves the original release proof
    /// and never admits another release operation on the retired source.
    pub fn recover_rebind(
        &mut self,
        failed: &HostTransition,
        target: Option<WorkspaceKey>,
        retirement_timeout: Duration,
    ) -> Result<HostTransition, HostError> {
        if self.shared_registry.is_some() {
            return Err(error("retained workspace hosts cannot use legacy rebind"));
        }
        self.check_transition(failed)?;
        if !self.poll_candidate_cleanup()? {
            return Err(error("previous candidate cleanup remains owned"));
        }
        self.revision
            .checked_add(1)
            .ok_or_else(|| error("binding revision exhausted"))?;
        let state = self.transition.as_ref().expect("checked failed transition");
        if state.phase != HostRebindPhase::Failed
            || !state.released
            || self.worker.is_some()
            || self.retirement_error.is_some()
        {
            return Err(error(
                "transition does not own recoverable successful retirement",
            ));
        }
        if state.validation.is_some() {
            return Err(error("previous target validation has not been joined"));
        }
        if state.validation_retirement_error.is_some() {
            return Err(error("previous target validation retirement failed"));
        }
        if let Some(candidate) = &state.candidate
            && (candidate.worker.is_some() || candidate.retirement_error.is_some())
        {
            return Err(error(
                "previous candidate retirement is incomplete or failed",
            ));
        }
        match (&failed.source.workspace, &state.preparation, &state.command) {
            (Some(_), Some(preparation), Some(commit)) => {
                if !matches!(
                    commit.try_poll().map_err(backend_error)?,
                    RequestPoll::Ready(Ok(CommandResult::Applied { .. }))
                ) || state.progress.as_ref().is_none_or(|p| {
                    !p.pending.is_empty()
                        || !p.failures.is_empty()
                        || p.released.len() != preparation.leases.len()
                        || preparation
                            .leases
                            .iter()
                            .any(|lease| !p.released.contains(lease))
                }) {
                    return Err(error("original release evidence is incomplete"));
                }
            }
            (None, None, None) if failed.source.service.is_none() && self.backend.is_none() => {}
            _ => {
                return Err(error(
                    "original release provenance does not match source binding",
                ));
            }
        }
        let sequence = self
            .next_transition
            .checked_add(1)
            .ok_or_else(|| error("host transition sequence exhausted"))?;
        // Issuance is consumed even if later filesystem validation refuses it.
        self.next_transition = sequence;
        let adopted = read_pair(&self.paths, &self.generation, &self.backend_id)?;
        let facts = target_facts(&adopted, target.as_ref())?;
        #[cfg(test)]
        let mut candidate = if let Some(factory) = &self.factory {
            factory(self.paths.clone(), adopted, target)?
        } else {
            Self::compose_configured(
                self.paths.clone(),
                adopted,
                target,
                self.session_root_override.clone(),
                self.runtime_dependencies.clone(),
            )?
        };
        #[cfg(not(test))]
        let mut candidate = Self::compose_configured(
            self.paths.clone(),
            adopted,
            target,
            self.session_root_override.clone(),
            self.runtime_dependencies.clone(),
        )?;
        candidate.session_root_override = self.session_root_override.clone();
        candidate.session_drafts = Arc::clone(&self.session_drafts);
        candidate.clock = self.clock.clone();
        let mut state = self.transition.take().expect("validated recovery owner");
        let (phase, detail) = state.failure.clone().expect("failed transition");
        self.predecessor = Some((
            state.token.clone(),
            HostRebindPoll::Failed {
                phase,
                detail,
                progress: state.progress.clone(),
            },
        ));
        let token = HostTransition {
            source: self.binding(),
            sequence,
        };
        state.token = token.clone();
        state.candidate = Some(Box::new(candidate));
        state.facts = facts;
        state.failure = None;
        state.cancel_requested = false;
        state.phase = HostRebindPhase::Retiring;
        state.retirement_timeout = retirement_timeout;
        state.deadline = Some(self.clock.now() + retirement_timeout);
        self.transition = Some(state);
        Ok(token)
    }
    pub fn poll_rebind(&mut self, token: &HostTransition) -> Result<HostRebindPoll, HostError> {
        if !self.closed
            && let Some((previous, result)) = &self.predecessor
            && previous == token
        {
            return Ok(result.clone());
        }
        self.check_transition(token)?;
        let mut state = self.transition.take().expect("checked transition");
        let result = self.advance_transition(&mut state);
        if let Err(error) = result {
            // Contention does not consume ownership or replay an admission.
            state.failure = Some((state.phase, error.to_string()));
            state.phase = HostRebindPhase::Failed;
            if let Some(candidate) = state.candidate.as_mut() {
                let deadline = self.clock.now() + Duration::from_secs(2);
                let _ = candidate.start_retirement(deadline);
            }
        }
        let output = match state.phase {
            HostRebindPhase::Preparing => HostRebindPoll::Preparing,
            HostRebindPhase::Prepared => HostRebindPoll::Prepared(state.preparation.clone()),
            HostRebindPhase::Approving => HostRebindPoll::Approving,
            HostRebindPhase::Approved => HostRebindPoll::Approved(state.preparation.clone()),
            HostRebindPhase::Validating => HostRebindPoll::Validating,
            HostRebindPhase::Releasing => HostRebindPoll::Releasing {
                progress: state.progress.clone(),
            },
            HostRebindPhase::Retiring
            | HostRebindPhase::Publishing
            | HostRebindPhase::Cancelling => HostRebindPoll::Retiring,
            HostRebindPhase::Rebound => {
                HostRebindPoll::Rebound(state.rebound.clone().expect("published binding"))
            }
            HostRebindPhase::Cancelled => HostRebindPoll::Cancelled,
            HostRebindPhase::Failed => {
                let (phase, detail) = state.failure.clone().expect("retained failure");
                HostRebindPoll::Failed {
                    phase,
                    detail,
                    progress: state.progress.clone(),
                }
            }
        };
        self.transition = Some(state);
        Ok(output)
    }
    fn start_validation(&self, state: &mut TransitionState, source: bool) -> Result<(), HostError> {
        let paths = self.paths.clone();
        let generation = self.generation.clone();
        let backend = self.backend_id.clone();
        let candidate = state.candidate.as_ref().expect("private candidate");
        let target = candidate.workspace.clone();
        let facts = state.facts.clone();
        let outgoing = self.workspace.clone();
        let source_facts = state.source_facts.clone();
        let (send, receive) = mpsc::channel();
        let finished_at = Arc::new(std::sync::Mutex::new(None));
        let worker_finished_at = Arc::clone(&finished_at);
        #[cfg(test)]
        let validation_hook = self.validation_hook.clone();
        let worker = thread::Builder::new()
            .name("octarium-host-validation".into())
            .spawn(move || {
                #[cfg(test)]
                if let Some(hook) = &validation_hook {
                    hook();
                }
                let result = (|| {
                    let adopted = read_pair(&paths, &generation, &backend)?;
                    if source && target_facts(&adopted, outgoing.as_ref())? != source_facts {
                        return Err(error("outgoing registry or root changed"));
                    }
                    if target_facts(&adopted, target.as_ref())? != facts {
                        return Err(error("prepared target registry or root changed"));
                    }
                    Ok(())
                })()
                .map_err(|e: HostError| e.to_string());
                let _ = send.send(result);
                drop(paths);
                drop(generation);
                drop(backend);
                drop(target);
                drop(facts);
                drop(outgoing);
                drop(source_facts);
                #[cfg(test)]
                drop(validation_hook);
                *worker_finished_at
                    .lock()
                    .expect("validation completion clock") = Some(Instant::now());
            })
            .map_err(|e| error(e.to_string()))?;
        state.validation = Some(Validation {
            receive,
            worker,
            finished_at,
        });
        Ok(())
    }
    fn validation_result(state: &mut TransitionState) -> Result<bool, HostError> {
        state.poll_validation(state.deadline)
    }
    fn advance_transition(&mut self, state: &mut TransitionState) -> Result<(), HostError> {
        use HostRebindPhase::*;
        if !state.released && self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            self.poll_retirement()?;
            return Err(error(
                "outgoing backend worker ended before release completion",
            ));
        }
        if !matches!(state.phase, Failed | Cancelling | Cancelled)
            && let Some(candidate) = state.candidate.as_mut()
            && candidate.workspace.is_some()
            && candidate
                .worker
                .as_ref()
                .is_none_or(JoinHandle::is_finished)
        {
            candidate.poll_retirement()?;
            return Err(error("prepared backend worker ended before publication"));
        }
        if state.cancel_requested
            && !state.committed
            && state.validation_retirement_error.is_none()
            && !state
                .failure
                .as_ref()
                .is_some_and(|(phase, _)| *phase == Cancelling)
            && !matches!(state.phase, Preparing | Approving | Cancelling | Cancelled)
        {
            if let Some(p) = &state.preparation {
                state.command = Some(
                    self.handle()
                        .expect("outgoing backend")
                        .command(Command::CancelWorkspaceRelease {
                            token: p.token.clone(),
                        })
                        .map_err(backend_error)?,
                );
                state.original_commands.push(
                    state
                        .command
                        .as_ref()
                        .expect("admitted cancellation")
                        .clone(),
                );
            } else if state
                .command
                .as_ref()
                .is_some_and(|request| matches!(request.try_poll(), Ok(RequestPoll::Ready(Err(_)))))
            {
                // A refused original preparation owns no release token. Its
                // original handle stays retained while private cleanup runs.
                state.command = None;
            }
            state.phase = Cancelling;
        }
        match state.phase {
            Preparing => {
                if let Some(result) = poll(state.command.as_ref().expect("original prepare"))? {
                    let CommandResult::Prepared(p) = result else {
                        return Err(error("original prepare returned an unexpected result"));
                    };
                    if Some(&p.token.service) != self.service_id().as_ref() {
                        return Err(error("preparation belongs to a stale service"));
                    }
                    state.preparation = Some(p);
                    state.command = None;
                    state.phase = Prepared;
                }
            }
            Approving => {
                if let Some(result) = poll(state.command.as_ref().expect("original approval"))? {
                    if !matches!(result, CommandResult::Applied { .. }) {
                        return Err(error("original approval returned an unexpected result"));
                    }
                    state.command = None;
                    state.phase = Approved;
                }
            }
            Validating => {
                if let Some(request) = &state.validate {
                    let Some(result) = poll(request)? else {
                        return Ok(());
                    };
                    let QueryResult::ReleaseValidated(p) = result else {
                        return Err(error("original validation returned an unexpected result"));
                    };
                    if state.preparation.as_ref().is_none_or(|original| {
                        p.token != original.token || p.leases != original.leases
                    }) {
                        return Err(error("validated capture changed"));
                    }
                    state.validate = None;
                }
                if state.validation.is_none() {
                    self.start_validation(state, true)?;
                    return Ok(());
                }
                if !Self::validation_result(state)? {
                    return Ok(());
                }
                if let Some(p) = &state.preparation {
                    state.command = Some(
                        self.handle()
                            .expect("outgoing backend")
                            .command(Command::CommitWorkspaceRelease {
                                token: p.token.clone(),
                            })
                            .map_err(backend_error)?,
                    );
                    state
                        .original_commands
                        .push(state.command.as_ref().expect("admitted commitment").clone());
                    state.committed = true;
                    state.phase = Releasing;
                } else {
                    state.committed = true;
                    state.released = true;
                    state.phase = Retiring;
                }
            }
            Releasing => {
                // Query actual progress while preserving the original commit.
                if let Some(request) = &state.progress_query
                    && let Some(result) = poll(request)?
                {
                    let QueryResult::ReleaseProgress(progress) = result else {
                        return Err(error("progress query returned an unexpected result"));
                    };
                    state.progress = Some(progress);
                    state.progress_query = None;
                }
                let original = state.command.as_ref().expect("original commit");
                let commit = poll(original);
                if state.progress_query.is_none()
                    && (matches!(commit, Ok(None))
                        || state.progress.is_none()
                        || (matches!(commit, Ok(Some(CommandResult::Applied { .. })))
                            && state
                                .progress
                                .as_ref()
                                .is_some_and(|p| !p.pending.is_empty())))
                {
                    state.progress_query = Some(
                        self.handle()
                            .expect("outgoing backend")
                            .query(Query::WorkspaceReleaseProgress {
                                token: state
                                    .preparation
                                    .as_ref()
                                    .expect("original preparation")
                                    .token
                                    .clone(),
                            })
                            .map_err(backend_error)?,
                    );
                }
                match commit {
                    Ok(Some(CommandResult::Applied { .. })) => {
                        // Retain the final actual progress, including its exact
                        // released lease vector, before fencing its owner.
                        if state.progress.as_ref().is_some_and(|p| {
                            p.pending.is_empty()
                                && p.failures.is_empty()
                                && state.preparation.as_ref().is_some_and(|capture| {
                                    p.released.len() == capture.leases.len()
                                        && capture
                                            .leases
                                            .iter()
                                            .all(|lease| p.released.contains(lease))
                                })
                        }) {
                            state.released = true;
                            state.phase = Retiring;
                        }
                    }
                    Ok(Some(_)) => {
                        return Err(error("original commit returned an unexpected result"));
                    }
                    Ok(None) => {}
                    Err(error) => {
                        // Finish an already-owned progress query before
                        // exposing terminal partial teardown.
                        if state
                            .progress_query
                            .as_ref()
                            .is_some_and(|q| matches!(q.try_poll(), Ok(RequestPoll::Pending)))
                        {
                            return Ok(());
                        }
                        return Err(error);
                    }
                }
            }
            Retiring => {
                if !state.released {
                    return Err(error("release completion is not owned"));
                }
                let deadline = *state
                    .deadline
                    .get_or_insert_with(|| self.clock.now() + state.retirement_timeout);
                self.start_retirement(deadline)?;
                if !self.poll_retirement()? {
                    return Ok(());
                }
                self.start_validation(state, false)?;
                state.phase = Publishing;
            }
            Publishing => {
                if !Self::validation_result(state)? {
                    return Ok(());
                }
                let revision = self
                    .revision
                    .checked_add(1)
                    .ok_or_else(|| error("binding revision exhausted"))?;
                let mut candidate = state.candidate.take().expect("validated candidate");
                self.backend = candidate.backend.take();
                self.worker = candidate.worker.take();
                self.stop = Arc::clone(&candidate.stop);
                self.finished_at = Arc::clone(&candidate.finished_at);
                self.workspace = candidate.workspace.take();
                self.session_root_override = candidate.session_root_override.take();
                self.shared_registry = candidate.shared_registry.take();
                self.file_drafts = candidate.file_drafts.take();
                self.revision = revision;
                self.retirement_deadline = None;
                self.retirement_error = None;
                // Candidate Drop must not fence the newly published worker.
                candidate.stop = Arc::new(std::sync::atomic::AtomicBool::new(true));
                state.rebound = Some(self.binding());
                state.phase = Rebound;
            }
            Cancelling => {
                if let Some(request) = &state.command {
                    let Some(result) = poll(request)? else {
                        return Ok(());
                    };
                    if !matches!(result, CommandResult::Applied { .. }) {
                        return Err(error("original cancellation returned an unexpected result"));
                    }
                    state.command = None;
                }
                let deadline = *state
                    .deadline
                    .get_or_insert_with(|| self.clock.now() + Duration::from_secs(2));
                if state.validation.is_some() || state.validation_retirement_error.is_some() {
                    match Self::validation_result(state) {
                        Ok(false) => return Ok(()),
                        Err(error) if state.validation_retirement_error.is_some() => {
                            return Err(error);
                        }
                        Ok(true) | Err(_) => {}
                    }
                }
                if let Some(candidate) = state.candidate.as_mut() {
                    candidate.start_retirement(deadline)?;
                    if !candidate.poll_retirement()? {
                        return Ok(());
                    }
                }
                state.candidate = None;
                state.phase = Cancelled;
            }
            Failed => {
                self.observe_cancellation_proof(state);
                if let Some(candidate) = state.candidate.as_mut() {
                    if let Some(deadline) = candidate.retirement_deadline {
                        let _ = candidate.start_retirement(deadline);
                    }
                    let _ = candidate.poll_retirement();
                }
                if state.validation.is_some() {
                    let _ = Self::validation_result(state);
                }
            }
            Prepared | Approved | Cancelled | Rebound => {}
        }
        Ok(())
    }
    fn observe_cancellation_proof(&self, state: &mut TransitionState) {
        if !state.committed || state.released {
            return;
        }
        if matches!(state.cancellation_proof, CancellationProof::Unattempted) {
            let Some(original) = &state.command else {
                return;
            };
            let Ok(RequestPoll::Ready(Err(refusal))) = original.try_poll() else {
                return;
            };
            if refusal.code == octarium_api::ErrorCode::PartialTeardown {
                return;
            }
            let admitted = (|| {
                let preparation = state
                    .preparation
                    .as_ref()
                    .ok_or_else(|| error("missing original preparation"))?;
                if self.binding() != state.token.source
                    || self.service_id().as_ref() != Some(&preparation.token.service)
                    || original.id().service != preparation.token.service
                {
                    return Err(error("failed commitment source identity changed"));
                }
                self.handle()
                    .ok_or_else(|| error("failed commitment source is unavailable"))?
                    .query(Query::ValidateWorkspaceRelease {
                        token: preparation.token.clone(),
                    })
                    .map_err(backend_error)
            })();
            state.cancellation_proof = match admitted {
                Ok(request) => {
                    state.original_queries.push(request.clone());
                    CancellationProof::Pending(request)
                }
                Err(error) => CancellationProof::Finished(Err(error.to_string())),
            };
        }
        let CancellationProof::Pending(request) = &state.cancellation_proof else {
            return;
        };
        let result = match request.try_poll() {
            Ok(RequestPoll::Pending) => return,
            Err(error) if error.code == octarium_api::ErrorCode::Busy => return,
            Ok(RequestPoll::Ready(Ok(QueryResult::ReleaseValidated(proof)))) => {
                if self.cancellation_proof_matches(state, request, &proof) {
                    state.committed = false;
                    Ok(())
                } else {
                    Err("failed commitment validation identity or capture changed".into())
                }
            }
            Ok(RequestPoll::Ready(Ok(_))) => {
                Err("failed commitment validation returned an unexpected result".into())
            }
            Ok(RequestPoll::Ready(Err(error))) | Err(error) => Err(error.to_string()),
        };
        state.cancellation_proof = CancellationProof::Finished(result);
    }
    fn cancellation_proof_matches(
        &self,
        state: &TransitionState,
        request: &RequestHandle<QueryResult>,
        proof: &ReleasePreparation,
    ) -> bool {
        self.binding() == state.token.source
            && state.preparation.as_ref().is_some_and(|original| {
                proof.token == original.token
                    && proof.leases == original.leases
                    && self.service_id().as_ref() == Some(&original.token.service)
                    && request.id().service == original.token.service
            })
    }
}

#[cfg(test)]
mod tests;
