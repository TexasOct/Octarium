//! Captured workspace/session rename, original request custody and non-replaying probes.
use octarium_domain::workspace::WorkspaceNaming;
use octarium_sync::PoisonExt;

use super::*;
use crate::ipc::{RegistryCommandObservation, RegistryCommandOutcome};

#[cfg(test)]
pub(crate) mod tests;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Capture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) workspace: WorkspaceKey,
    pub(crate) naming: WorkspaceNaming,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectCapture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) project: octarium_domain::workspace::ProjectId,
    pub(crate) title: String,
    pub(crate) version: octarium_api::snapshots::RegistryVersion,
}

impl ProjectCapture {
    pub(crate) fn current(
        &self,
        matches_registry: bool,
        projects: &[snapshot::ProjectRow],
    ) -> bool {
        let mut matching = projects.iter().filter(|row| row.id == self.project);
        matches_registry
            && matching.next().is_some_and(|row| {
                row.title == self.title && row.version.as_ref() == Some(&self.version)
            })
            && matching.next().is_none()
    }
}

#[derive(Clone)]
enum RegistryCapture {
    Workspace(Capture),
    Project(ProjectCapture),
}

impl RegistryCapture {
    fn scope(&self) -> (u64, &ServiceId) {
        match self {
            Self::Workspace(capture) => (capture.request, &capture.service),
            Self::Project(capture) => (capture.request, &capture.service),
        }
    }

    fn command(&self, model: &Snapshot, name: &str) -> Result<Command, String> {
        match self {
            Self::Workspace(capture) => {
                let mut rows = model
                    .workspaces
                    .iter()
                    .filter(|row| row.key == capture.workspace);
                let row = rows.next().ok_or("The captured workspace is unavailable")?;
                if rows.next().is_some() {
                    return Err("The captured workspace identity is ambiguous".into());
                }
                if row.naming.as_ref() != Some(&capture.naming) {
                    return Err("The workspace naming revision changed; reopen Rename".into());
                }
                validate_name(&model.workspaces, &capture.workspace, name)
                    .map_err(|e| e.to_string())?;
                Ok(Command::RenameWorkspace {
                    workspace: capture.workspace.clone(),
                    expected_revision: capture.naming.revision,
                    name: name.into(),
                })
            }
            Self::Project(capture) => {
                if !capture.current(
                    model.matches_registry(capture.request, &capture.service),
                    &model.projects,
                ) {
                    return Err("The captured project changed; reopen Rename".into());
                }
                validate_registry_name(name).map_err(|e| e.to_string())?;
                Ok(Command::RenameProject {
                    backend: capture.service.backend.clone(),
                    project: capture.project.clone(),
                    expected_generation: capture.version.generation.clone(),
                    expected_revision: capture.version.revision,
                    name: name.into(),
                })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Pending,
    Completed,
    Failed(String),
    Unknown(String),
}

#[derive(Clone)]
pub(crate) struct Ticket(Arc<Mutex<State>>);
struct State {
    phase: Phase,
    observation: Option<RegistryCommandObservation>,
    checking: bool,
    session_original: Option<SessionOriginal>,
    expected: Option<(RegistryCapture, String)>,
    results: Arc<Mutex<Option<RegistryCommandOutcome>>>,
}

impl Ticket {
    fn pending() -> Self {
        Self(Arc::new(Mutex::new(State {
            phase: Phase::Pending,
            observation: None,
            checking: false,
            session_original: None,
            expected: None,
            results: Arc::new(Mutex::new(None)),
        })))
    }
    pub(crate) fn phase(&self) -> Phase {
        self.0.lock_or_recover().phase.clone()
    }
    /// Completion belongs to the original ticket, not the currently connected
    /// backend or the runtime polling loop. Shutdown cannot strand its receipt.
    fn deliver(&self, result: RegistryCommandOutcome) {
        let mut state = self.0.lock_or_recover();
        if let Some((capture, name)) = &state.expected {
            state.phase = receipt_phase(capture, name, &result);
        }
        state.checking = false;
        *state.results.lock_or_recover() = Some(result);
    }
    /// Only observes the original lane; never submits the mutation again.
    pub(crate) fn check(&self) -> Result<(), String> {
        let mut state = self.0.lock_or_recover();
        if !matches!(state.phase, Phase::Unknown(_)) || state.checking {
            return Err("The original rename is not available for observation".into());
        }
        if let Some(original) = &state.session_original {
            state.phase = session_phase(original.handle.try_poll());
            return Ok(());
        }
        let observation = state
            .observation
            .clone()
            .ok_or("No original rename receipt is available")?;
        state.checking = true;
        let ticket = self.clone();
        thread::Builder::new()
            .name("octarium-rename-receipt".into())
            .spawn(move || {
                // The worker validates the exact receipt before publishing success.
                let result = observation.observe();
                ticket.deliver(result);
            })
            .map_err(|e| {
                state.checking = false;
                e.to_string()
            })?;
        Ok(())
    }
}

// Results live with the operation job, including after navigation. A ticket has
// no cancellation behavior; dropping the window cannot cancel an admitted RPC.
fn ticket_results(ticket: &Ticket) -> Arc<Mutex<Option<RegistryCommandOutcome>>> {
    ticket.0.lock_or_recover().results.clone()
}

/// A mailbox admission is not RPC admission. If the receiver disappears, the
/// queued owner must finish its unsent ticket without inventing an unknown RPC.
pub(super) struct Queued(Option<(RegistryCapture, String, Ticket)>);
impl Queued {
    pub(super) fn dispatch(mut self, worker: &mut Worker) {
        let (capture, name, ticket) = self.0.take().expect("queued rename consumed once");
        worker.begin_registry_rename(capture, name, ticket);
    }
}
impl Drop for Queued {
    fn drop(&mut self) {
        if let Some((_, _, ticket)) = self.0.take() {
            ticket.0.lock_or_recover().phase =
                Phase::Failed("The connection closed before the rename was sent".into());
        }
    }
}

pub(super) struct Job {
    capture: RegistryCapture,
    name: String,
    ticket: Ticket,
}

impl Connection {
    pub(crate) fn rename_workspace(
        &self,
        capture: Capture,
        name: String,
    ) -> Result<Ticket, String> {
        self.rename_registry(RegistryCapture::Workspace(capture), name)
    }

    pub(crate) fn rename_project(
        &self,
        capture: ProjectCapture,
        name: String,
    ) -> Result<Ticket, String> {
        self.rename_registry(RegistryCapture::Project(capture), name)
    }

    fn rename_registry(&self, capture: RegistryCapture, name: String) -> Result<Ticket, String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != capture.scope().0
        {
            return Err("The captured registry observation changed".into());
        }
        let ticket = Ticket::pending();
        self.panes
            .try_send(PaneIntent::RenameRegistry(Queued(Some((
                capture,
                name,
                ticket.clone(),
            )))))
            .map_err(|_| "The rename command mailbox is busy or unavailable".to_owned())?;
        Ok(ticket)
    }
}

const MAX_UNRESOLVED_RENAMES: usize = 8;

impl Worker {
    fn project_rename_already_projected(
        &self,
        capture: &ProjectCapture,
        result: &RegistryCommandOutcome,
    ) -> bool {
        let RegistryCommandOutcome::Completed(result) = result else {
            return false;
        };
        let CommandResult::ProjectRenamed {
            generation,
            revision,
            name,
            ..
        } = result.as_ref()
        else {
            return false;
        };
        let mut rows = self
            .model
            .projects
            .iter()
            .filter(|row| row.id == capture.project);
        self.current_registry(capture.request, &capture.service)
            && rows.next().is_some_and(|row| {
                row.version.as_ref().is_some_and(|version| {
                    version.generation == *generation
                        && (version.revision > *revision
                            || (version.revision == *revision && row.title == *name))
                })
            })
            && rows.next().is_none()
    }

    pub(super) fn poll_workspace_rename(&mut self) -> bool {
        let jobs = std::mem::take(&mut self.renames);
        let mut changed = false;
        for (backend, job) in jobs {
            let Some(result) = ticket_results(&job.ticket).lock_or_recover().take() else {
                self.renames.insert(backend, job);
                continue;
            };
            changed = true;
            let phase = receipt_phase(&job.capture, &job.name, &result);
            if let RegistryCapture::Project(capture) = &job.capture
                && ((phase == Phase::Completed
                    && !self.project_rename_already_projected(capture, &result))
                    || matches!(
                        &result, RegistryCommandOutcome::Failed(error)
                            if matches!(error.code, octarium_api::ErrorCode::StaleRevision | octarium_api::ErrorCode::StaleService | octarium_api::ErrorCode::NotFound)
                    ))
            {
                self.refresh_registry(capture.request, &capture.service);
            }
            if phase == Phase::Completed
                && let RegistryCapture::Workspace(capture) = &job.capture
                && let RegistryCommandOutcome::Completed(result) = result
                && let CommandResult::WorkspaceRenamed {
                    workspace,
                    name,
                    naming,
                    ..
                } = *result
                && self.model.registry_service.as_ref() == Some(&capture.service)
                && let Some(row) = self
                    .model
                    .workspaces
                    .iter_mut()
                    .find(|row| row.key == workspace)
                && row
                    .naming
                    .as_ref()
                    .is_some_and(|current| current.revision <= naming.revision)
            {
                // Publish only a proven original receipt, never through a replaced
                // backend owner or over a newer naming revision.
                row.title = name;
                row.naming = Some(naming);
            }
            let settled = matches!(phase, Phase::Completed | Phase::Failed(_));
            {
                let mut state = job.ticket.0.lock_or_recover();
                // Production tickets advance when their original executor delivers.
                // A later probe may already have delivered a stronger receipt while
                // this poll was publishing an earlier observation.
                if state.expected.is_none() {
                    state.phase = phase;
                    state.checking = false;
                }
            }
            if !settled {
                self.renames.insert(backend, job);
            }
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn begin_workspace_rename(
        &mut self,
        capture: Capture,
        name: String,
        ticket: Ticket,
    ) {
        self.begin_registry_rename(RegistryCapture::Workspace(capture), name, ticket);
    }

    fn begin_registry_rename(&mut self, capture: RegistryCapture, name: String, ticket: Ticket) {
        let (request, service) = capture.scope();
        let admitted = (|| {
            if self.stop.load(Ordering::Acquire) {
                return Err("The connection closed before the rename was sent".to_owned());
            }
            if self.renames.contains_key(&service.backend) {
                return Err("An original registry rename is still unresolved".to_owned());
            }
            if self.renames.len() >= MAX_UNRESOLVED_RENAMES {
                return Err("Original registry rename custody is at capacity".to_owned());
            }
            if !self.current_registry(request, service) {
                return Err("The captured registry authority changed".into());
            }
            let prepared = self
                .backend
                .control()?
                .prepare_registry_command(service, &capture.command(&self.model, &name)?)
                .map_err(|e| e.to_string())?;
            // Preparation can block on a new control-lane handshake. It has
            // reserved an identity, not sent a mutation. Fence shutdown and
            // navigation again before admitting the independent executor.
            if self.stop.load(Ordering::Acquire) {
                return Err("The connection closed before the rename was sent".to_owned());
            }
            if self.request.load(Ordering::Acquire) != request {
                return Err("The captured registry observation changed".to_owned());
            }
            {
                let mut state = ticket.0.lock_or_recover();
                state.observation = Some(prepared.observation());
                state.expected = Some((capture.clone(), name.clone()));
            }
            let original = ticket.clone();
            thread::Builder::new()
                .name("octarium-registry-rename".into())
                .spawn(move || {
                    let result = prepared.execute();
                    original.deliver(result);
                })
                .map_err(|e| e.to_string())?;
            Ok(())
        })();
        if let Err(error) = admitted {
            ticket.0.lock_or_recover().phase = Phase::Failed(error);
            return;
        }
        self.renames.insert(
            service.backend.clone(),
            Job {
                capture,
                name,
                ticket,
            },
        );
    }
}

fn receipt_phase(capture: &RegistryCapture, name: &str, result: &RegistryCommandOutcome) -> Phase {
    match result {
        RegistryCommandOutcome::Completed(result) => match (capture, result.as_ref()) {
            (
                RegistryCapture::Workspace(capture),
                CommandResult::WorkspaceRenamed {
                    workspace,
                    name: received,
                    naming,
                    revision,
                },
            ) if workspace == &capture.workspace
                && received == name
                && Some(naming.revision) == capture.naming.revision.checked_add(1)
                && naming.auto_name_settled
                && naming.provenance
                    == octarium_domain::workspace::WorkspaceNameProvenance::User
                && *revision >= naming.revision =>
            {
                Phase::Completed
            }
            (
                RegistryCapture::Project(capture),
                CommandResult::ProjectRenamed {
                    backend,
                    project,
                    generation,
                    revision,
                    name: received,
                },
            ) if backend == &capture.service.backend
                && project == &capture.project
                && generation == &capture.version.generation
                && Some(*revision) == capture.version.revision.checked_add(1)
                && received == name =>
            {
                Phase::Completed
            }
            _ => Phase::Unknown("The original reply does not prove this exact rename".into()),
        },
        RegistryCommandOutcome::Failed(error) => Phase::Failed(error.to_string()),
        RegistryCommandOutcome::Pending => Phase::Unknown(
            "The original rename is still pending; check its receipt without resending".into(),
        ),
        RegistryCommandOutcome::Unknown(reason) => Phase::Unknown(reason.clone()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameError {
    Invalid,
    Duplicate,
    Unavailable,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "Use a trimmed name of 1–256 bytes without control characters",
            Self::Duplicate => "A workspace in this project already has that name",
            Self::Unavailable => "Workspace unavailable",
        })
    }
}

pub(crate) fn validate_name(
    workspaces: &[snapshot::WorkspaceRow],
    workspace: &WorkspaceKey,
    name: &str,
) -> Result<(), NameError> {
    validate_registry_name(name)?;
    let row = workspaces
        .iter()
        .find(|row| &row.key == workspace)
        .ok_or(NameError::Unavailable)?;
    if workspaces.iter().any(|other| {
        other.key != row.key
            && other.project_id == row.project_id
            && other.title.to_lowercase() == name.to_lowercase()
    }) {
        return Err(NameError::Duplicate);
    }
    Ok(())
}

pub(crate) fn validate_registry_name(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty()
        || name.trim() != name
        || name.len() > 256
        || name.chars().any(char::is_control)
    {
        return Err(NameError::Invalid);
    }
    Ok(())
}

/// Captured from the current observed row, not the currently selected tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SessionCapture {
    pub(crate) request: u64,
    pub(crate) service: ServiceId,
    pub(crate) session: SessionKey,
    pub(crate) opening_incarnation: u64,
    pub(crate) agent: String,
}
impl SessionCapture {
    pub(crate) fn current(
        &self,
        request: u64,
        scope: Option<(&ServiceId, &WorkspaceKey)>,
        sessions: &[SessionRow],
        settings_agent: Option<&str>,
    ) -> bool {
        request == self.request
            && scope == Some((&self.service, &self.session.workspace))
            && self.service.backend == self.session.workspace.backend
            && sessions
                .iter()
                .filter(|row| row.key == self.session)
                .count()
                == 1
            && sessions.iter().any(|row| {
                row.key == self.session && row.incarnation == Some(self.opening_incarnation)
            })
            && matches!(self.agent.as_str(), "pi" | "codex")
            && settings_agent == Some(self.agent.as_str())
    }
}

fn session_current(capture: &SessionCapture, model: &Snapshot) -> bool {
    capture.current(
        model.request,
        model.observed_scope(),
        &model.sessions,
        model
            .session_tabs
            .get(&capture.session)
            .and_then(|tab| tab.settings_agent.as_deref()),
    )
}

struct SessionOriginal {
    handle: RequestHandle<CommandResult>,
    // Both survive navigation, reconnect and worker teardown. No replacement lane
    // or later public incarnation is consulted after original dispatch admission.
    _backend: BackendHandle,
    _workspace: Arc<RemoteWorkspace>,
}

pub(super) struct SessionQueued(Option<(SessionCapture, String, Ticket)>);
impl Drop for SessionQueued {
    fn drop(&mut self) {
        if let Some((_, _, ticket)) = self.0.take() {
            ticket.0.lock_or_recover().phase =
                Phase::Failed("The connection closed before the rename was sent".into());
        }
    }
}

impl SessionQueued {
    pub(super) fn dispatch(mut self, worker: &mut Worker) {
        let (capture, name, ticket) = self.0.take().expect("queued rename consumed once");
        let admitted = (|| {
            if worker.stop.load(Ordering::Acquire)
                || worker.request.load(Ordering::Acquire) != capture.request
                || !session_current(&capture, &worker.model)
            {
                return Err("The captured session observation changed".to_owned());
            }
            if worker
                .session_rename
                .as_ref()
                .is_some_and(|ticket| matches!(ticket.phase(), Phase::Pending | Phase::Unknown(_)))
            {
                return Err("An original session rename is still unresolved".into());
            }
            if name.trim().is_empty() || name.trim() != name {
                return Err("Use a nonempty session name".into());
            }
            let observation = worker
                .observation
                .as_ref()
                .filter(|observation| {
                    observation.service == capture.service
                        && observation.workspace.key() == &capture.session.workspace
                })
                .ok_or("The captured acquired workspace is unavailable")?;
            let backend = observation.backend.clone();
            let workspace = observation.workspace.clone();
            let command = Command::RenameSession {
                session: capture.session,
                name,
                expected_service: capture.service,
                expected_opening_incarnation: capture.opening_incarnation,
            };
            let original = ticket.clone();
            // The acquired Backend's bounded command mailbox is the only dispatch
            // path. No registry control, Open, Create, Ensure or reacquisition.
            thread::Builder::new()
                .name("octarium-session-rename".into())
                .spawn(move || {
                    let handle = match backend.command(command) {
                        Ok(handle) => handle,
                        Err(error) => {
                            original.0.lock_or_recover().phase = Phase::Failed(error.to_string());
                            return;
                        }
                    };
                    {
                        let mut state = original.0.lock_or_recover();
                        state.session_original = Some(SessionOriginal {
                            handle: handle.clone(),
                            _backend: backend,
                            _workspace: workspace,
                        });
                    }
                    loop {
                        let result = handle.wait_timeout(Duration::from_millis(100));
                        if matches!(result, Ok(RequestPoll::Pending)) {
                            continue;
                        }
                        let phase = session_phase(result);
                        original.0.lock_or_recover().phase = phase;
                        break;
                    }
                })
                .map_err(|error| error.to_string())?;
            Ok(())
        })();
        match admitted {
            Ok(()) => worker.session_rename = Some(ticket),
            Err(error) => ticket.0.lock_or_recover().phase = Phase::Failed(error),
        }
    }
}

impl Connection {
    pub(crate) fn rename_session(
        &self,
        capture: SessionCapture,
        name: String,
    ) -> Result<Ticket, String> {
        if self.stop.load(Ordering::Acquire)
            || self.request.load(Ordering::Acquire) != capture.request
        {
            return Err("The captured session observation changed".into());
        }
        let ticket = Ticket::pending();
        self.panes
            .try_send(PaneIntent::RenameSession(SessionQueued(Some((
                capture,
                name,
                ticket.clone(),
            )))))
            .map_err(|_| "The rename command mailbox is busy or unavailable".to_owned())?;
        Ok(ticket)
    }
}

fn session_phase(result: Result<RequestPoll<CommandResult>, octarium_api::BackendError>) -> Phase {
    match result {
        Ok(RequestPoll::Pending) => Phase::Pending,
        // Applied with zero is the native ACK contract; other receipts are not
        // proof that this original request changed the title.
        Ok(RequestPoll::Ready(Ok(CommandResult::Applied { revision: 0 }))) => Phase::Completed,
        Ok(RequestPoll::Ready(Ok(_))) => {
            Phase::Unknown("The original reply does not prove this session rename".into())
        }
        Ok(RequestPoll::Ready(Err(error)))
            if matches!(
                error.code,
                ErrorCode::InvalidInput
                    | ErrorCode::Unsupported
                    | ErrorCode::Denied
                    | ErrorCode::NotOpen
                    | ErrorCode::StaleGeneration
                    | ErrorCode::Busy
                    | ErrorCode::QueueFull
            ) =>
        {
            Phase::Failed(error.to_string())
        }
        Ok(RequestPoll::Ready(Err(error))) | Err(error) => Phase::Unknown(error.to_string()),
    }
}
