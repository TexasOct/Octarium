//! Worker-owned original session close requests. Navigation cannot replace them.
use octarium_api::identity::{PreparationToken, RuntimeLease};
use octarium_sync::PoisonExt;

use crate::runtime::*;

pub(crate) type SessionCloseResult = Arc<Mutex<Option<Result<(), (String, bool)>>>>;

pub(in crate::runtime) struct Queued {
    workspace: WorkspaceKey,
    key: SessionKey,
    incarnation: u64,
    generation: Option<u64>,
    authority: (u64, ServiceId),
    result: SessionCloseResult,
}

impl Queued {
    pub(in crate::runtime) fn dispatch(self, worker: &mut Worker) {
        if let Err(error) = worker.begin_close_session(
            self.workspace,
            self.key,
            self.incarnation,
            self.generation,
            self.authority,
            self.result.clone(),
        ) {
            *self.result.lock_or_recover() = Some(Err((error, false)));
        }
    }

    pub(in crate::runtime) fn refuse(self) {
        *self.result.lock_or_recover() = Some(Err((
            "The connection closed before the close command was sent".into(),
            false,
        )));
    }
}

impl Connection {
    pub(crate) fn close_session(
        &self,
        workspace: WorkspaceKey,
        key: SessionKey,
        incarnation: u64,
        generation: Option<u64>,
        authority: (u64, ServiceId),
    ) -> Result<SessionCloseResult, String> {
        let result = Arc::new(Mutex::new(None));
        self.panes
            .try_send(PaneIntent::CloseSession(Queued {
                workspace,
                key,
                incarnation,
                generation,
                authority,
                result: result.clone(),
            }))
            .map_err(|e| format!("Session close not admitted: {e}"))?;
        Ok(result)
    }
}

pub(in crate::runtime) struct CloseAuthority {
    pub(in crate::runtime) workspace: WorkspaceKey,
    pub(in crate::runtime) service: ServiceId,
    pub(in crate::runtime) backend: BackendHandle,
    pub(in crate::runtime) owner: Option<Arc<RemoteWorkspace>>,
}
#[derive(PartialEq)]
enum Phase {
    Preparing,
    Committing,
    /// Proven nonexecution left a preparation owned by this original backend.
    /// Admission contention must not strand it behind a dismissible UI failure.
    Cleanup,
    Cancelling,
    /// A terminal transport receipt cannot become a later success. Keep its
    /// original handle/owner/capture, but never repoll or replay business work.
    Unknown,
}
pub(in crate::runtime) struct SessionClose {
    backend: BackendHandle,
    _workspace: Option<Arc<RemoteWorkspace>>,
    authority_request: u64,
    service: ServiceId,
    key: SessionKey,
    lease: Option<RuntimeLease>,
    token: Option<PreparationToken>,
    handle: RequestHandle<CommandResult>,
    phase: Phase,
    result: SessionCloseResult,
}

#[cfg(test)]
pub(crate) mod tests;

/// Execution ambiguity is explicit, not inferred merely from a commit phase.
fn ambiguous(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::UnknownOutcome
            | ErrorCode::PartialTeardown
            | ErrorCode::Closed
            | ErrorCode::WorkerFailed
            | ErrorCode::ReadFailed
            | ErrorCode::WriteFailed
            | ErrorCode::SynchronizationFailed
            | ErrorCode::DeadlineExceeded
    )
}
/// A terminal operation receipt is distinct from a failed observation. Preparing
/// cannot have executed teardown. Commit can, so only the service's specific
/// queued-admission deadline is a proven refusal there; generic execution
/// deadlines remain uncertain. The API does not expose pre-terminal phase on a
/// handle, and remote transport timeouts arrive as UnknownOutcome, not this error.
fn terminal_ambiguous(phase: &Phase, error: &octarium_api::BackendError) -> bool {
    if error.code == ErrorCode::DeadlineExceeded
        && (*phase == Phase::Preparing
            || (*phase == Phase::Committing
                && error.detail == "preparation admission deadline exceeded"
                && error.resource.is_none()))
    {
        return false;
    }
    ambiguous(error.code)
}
impl Worker {
    pub(in crate::runtime) fn retire_close_workspace(&mut self, workspace: &WorkspaceKey) {
        self.close_workspaces
            .retain(|_, owner| &owner.workspace != workspace);
    }
    fn begin_close_session(
        &mut self,
        workspace: WorkspaceKey,
        key: SessionKey,
        incarnation: u64,
        generation: Option<u64>,
        authority: (u64, ServiceId),
        result: SessionCloseResult,
    ) -> Result<(), String> {
        // A placement's immutable source request chooses the original authority,
        // never whichever service most recently opened the same workspace key.
        let (authority_request, captured_service) = authority;
        let owner = self
            .close_workspaces
            .get(&authority_request)
            .filter(|owner| {
                owner.workspace == workspace
                    && key.workspace == workspace
                    && owner.service == captured_service
            })
            .ok_or("Session workspace authority is no longer available")?;
        let service = owner.service.clone();
        let lease = generation.map(|generation| RuntimeLease {
            service: service.clone(),
            session: key.clone(),
            generation,
        });
        let backend = owner.backend.clone();
        let handle = backend
            .command(Command::PrepareSessionCloseAtBy {
                session: key.clone(),
                incarnation,
                lease: lease.clone(),
                admission_deadline: Instant::now()
                    + octarium_api::requests::PREPARATION_ADMISSION_BUDGET,
            })
            .map_err(|e| e.to_string())?;
        self.closing_sessions.push(SessionClose {
            backend,
            _workspace: owner.owner.clone(),
            authority_request,
            service,
            key,
            lease,
            token: None,
            handle,
            phase: Phase::Preparing,
            result,
        });
        Ok(())
    }

    pub(in crate::runtime) fn poll_closes(&mut self) {
        self.poll_closes_with(|close| close.handle.try_poll());
    }
    fn poll_closes_with(
        &mut self,
        mut poll: impl FnMut(
            &SessionClose,
        ) -> Result<RequestPoll<CommandResult>, octarium_api::BackendError>,
    ) {
        let authorities = &self.close_workspaces;
        self.closing_sessions.retain_mut(|close| {
            if close.phase == Phase::Unknown {
                return true;
            }
            if close.phase == Phase::Cleanup {
                let token = close.token.as_ref().expect("owned close preparation");
                match close.backend.command(Command::CancelSessionClose {
                    token: token.clone(),
                }) {
                    Ok(handle) => {
                        close.handle = handle;
                        close.phase = Phase::Cancelling;
                    }
                    // Synchronous non-admission never surrenders token custody.
                    Err(error) if !ambiguous(error.code) => {}
                    // Do not retry an ambiguously admitted cancellation either.
                    Err(_) => close.phase = Phase::Unknown,
                }
                return true;
            }
            let outcome = match poll(close) {
                Ok(RequestPoll::Pending) => return true,
                // Observer contention is not an operation result.
                Err(error) if error.code == ErrorCode::Busy => return true,
                Err(error) => Err((error.to_string(), true)),
                Ok(RequestPoll::Ready(Err(error))) => {
                    Err((error.to_string(), terminal_ambiguous(&close.phase, &error)))
                }
                Ok(RequestPoll::Ready(Ok(CommandResult::SessionClosePrepared {
                    token,
                    session,
                    lease,
                }))) if close.phase == Phase::Preparing
                    && session == close.key
                    && lease == close.lease
                    && token.service == close.service =>
                {
                    let valid = authorities
                        .get(&close.authority_request)
                        .is_some_and(|owner| {
                            owner.workspace == close.key.workspace
                                && owner.service == close.service
                                && Arc::ptr_eq(&owner.backend, &close.backend)
                        });
                    // Keep custody independent of both commit's moved command
                    // and its receipt. Only a definite nonexecution refusal may
                    // enter cleanup; uncertain destructive work is never cancelled.
                    close.token = Some(token.clone());
                    if !valid {
                        close.phase = Phase::Cleanup;
                        *close.result.lock_or_recover() = Some(Err((
                            "Session close authority was retired before commit".into(),
                            false,
                        )));
                        return true;
                    }
                    close.phase = Phase::Committing;
                    match close.backend.command(Command::CommitSessionClose { token }) {
                        Ok(handle) => {
                            close.handle = handle;
                            return true;
                        }
                        Err(error) => Err((error.to_string(), ambiguous(error.code))),
                    }
                }
                Ok(RequestPoll::Ready(Ok(CommandResult::Applied { revision: 0 })))
                    if close.phase == Phase::Cancelling =>
                {
                    // UI failure may already have been dismissed or retried; it
                    // never owned this worker cleanup or authorizes settlement.
                    return false;
                }
                Ok(RequestPoll::Ready(Ok(CommandResult::Released { lease })))
                    if close.phase == Phase::Committing && close.lease.as_ref() == Some(&lease) =>
                {
                    Ok(())
                }
                Ok(RequestPoll::Ready(Ok(CommandResult::Applied { revision: 0 })))
                    if close.phase == Phase::Committing && close.lease.is_none() =>
                {
                    Ok(())
                }
                Ok(RequestPoll::Ready(Ok(_))) => {
                    Err(("Unexpected session close receipt".into(), true))
                }
            };
            if outcome.is_ok()
                && let Some(observation) = self.observation.as_mut()
            {
                let state = observation.sessions.workspace_observation();
                if state.workspace == &close.key.workspace && state.service == &close.service {
                    // Preserve current-main authoritative membership refresh.
                    observation.sessions.refresh_workspace_observation();
                    observation.published_cursor = None;
                }
            }
            let unknown = matches!(&outcome, Err((_, true)));
            let cleanup = !unknown && outcome.is_err() && close.token.is_some();
            // Cleanup observation cannot rewrite the already-published close
            // failure into success or a new UI lifecycle.
            if close.phase != Phase::Cancelling {
                *close.result.lock_or_recover() = Some(outcome);
            }
            if unknown {
                close.phase = Phase::Unknown;
            } else if cleanup {
                close.phase = Phase::Cleanup;
            }
            unknown || cleanup
        });
    }
}
