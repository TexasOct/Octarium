//! First-send provisioning: one in-memory attempt from the new-workspace page.
//!
//! Nothing here is persisted. The daemon records the reserved operation; the
//! client keeps only the current attempt's observer. A failed attempt leaves the
//! page's own form state untouched so the user can simply send again.
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use octarium_api::{
    BackendError, ErrorCode, ServiceId,
    workspace::drafts::{
        WorkspaceDraftAcceptance, WorkspaceDraftId, WorkspaceDraftIntent, WorkspaceDraftPayload,
        WorkspaceDraftTarget, WorkspaceProvisioningId,
    },
};
use octarium_domain::{SessionId, workspace::WorkspaceId};

use crate::{
    ClientControl, WorkspaceExecutionOriginal, WorkspaceExecutionOutcome,
    WorkspaceProvisioningOutcome,
};

pub(crate) fn session_drafts_root(directory: &Path) -> PathBuf {
    directory.join("session-drafts-v1")
}

pub(crate) struct ProvisioningAuthority {
    pub control: ClientControl,
    pub service: ServiceId,
}

#[derive(Debug)]
pub(crate) enum ProvisioningFailure {
    Local(BackendError),
    InvalidPrompt(BackendError),
    Reservation(WorkspaceProvisioningOutcome),
}

#[derive(Debug)]
pub(crate) struct ProvisioningReport {
    pub operation: WorkspaceProvisioningId,
    pub project: octarium_domain::workspace::ProjectId,
    pub outcome: Result<WorkspaceExecutionOutcome, ProvisioningFailure>,
    /// Present only after the daemon natively accepted the first prompt.
    pub acceptance: Option<WorkspaceDraftAcceptance>,
}

/// Dropping the observer never cancels an admitted attempt.
pub(crate) struct ProvisioningObserver(Arc<Mutex<Option<ProvisioningReport>>>);
impl ProvisioningObserver {
    pub(crate) fn try_poll(&self) -> Option<ProvisioningReport> {
        self.0.try_lock().ok()?.take()
    }
}

/// Reserve, then execute, on a worker thread: both calls block on the daemon.
pub(crate) fn provision(
    target: WorkspaceDraftTarget,
    payload: WorkspaceDraftPayload,
    operation: WorkspaceProvisioningId,
    authority: ProvisioningAuthority,
) -> Result<ProvisioningObserver, BackendError> {
    if authority.service.epoch == 0 || target.backend != authority.service.backend {
        return Err(BackendError::new(
            ErrorCode::InvalidInput,
            "provisioning requires the selected backend and a nonzero captured service",
        ));
    }
    let intent = WorkspaceDraftIntent {
        operation: operation.clone(),
        draft: WorkspaceDraftId::generate()?,
        source_revision: 1,
        target,
        payload,
    };
    let slot = Arc::new(Mutex::new(None));
    let published = slot.clone();
    std::thread::Builder::new()
        .name("client-first-send".into())
        .spawn(move || {
            let project = intent.target.project.clone();
            let (outcome, acceptance) = run(&authority, intent, &operation);
            *published.lock().unwrap() = Some(ProvisioningReport {
                operation,
                project,
                outcome,
                acceptance,
            });
        })
        .map_err(|error| BackendError::new(ErrorCode::WorkerFailed, error.to_string()))?;
    Ok(ProvisioningObserver(slot))
}

fn run(
    authority: &ProvisioningAuthority,
    intent: WorkspaceDraftIntent,
    operation: &WorkspaceProvisioningId,
) -> (
    Result<WorkspaceExecutionOutcome, ProvisioningFailure>,
    Option<WorkspaceDraftAcceptance>,
) {
    let mut acceptance = None;
    let outcome = (|| {
        if !intent.payload.attachments.is_empty()
            && !authority.control.supports_workspace_image_execution()
        {
            return Err(ProvisioningFailure::Local(BackendError::new(
                ErrorCode::Unsupported,
                "this daemon does not advertise reserved Pi image execution",
            )));
        }
        intent
            .payload
            .first_prompt_images()
            .map_err(ProvisioningFailure::InvalidPrompt)?;
        let prepared = authority
            .control
            .prepare_workspace_reservation(
                &authority.service,
                intent,
                WorkspaceId::new(),
                SessionId::new_provisional(),
            )
            .map_err(|error| ProvisioningFailure::Local(remote_failure(error)))?;
        let reservation = match prepared.execute() {
            WorkspaceProvisioningOutcome::Reserved(reservation) => reservation,
            other => return Err(ProvisioningFailure::Reservation(other)),
        };
        let destination = reservation.destination.clone();
        let original =
            WorkspaceExecutionOriginal::new(*reservation).map_err(ProvisioningFailure::Local)?;
        let prepared = authority
            .control
            .prepare_workspace_execution(&authority.service, original)
            .map_err(|error| ProvisioningFailure::Local(remote_failure(error)))?;
        let outcome = prepared.execute();
        if let WorkspaceExecutionOutcome::Accepted(accepted) = &outcome
            && accepted.service.backend == destination.workspace.backend
        {
            acceptance = Some(WorkspaceDraftAcceptance {
                operation: operation.clone(),
                destination,
                service_epoch: accepted.service.epoch,
                generation: accepted.generation,
                opening_incarnation: accepted.opening_incarnation,
                request_id: accepted.request_id.clone(),
                dispatch_revision: accepted.dispatch_revision,
            });
        }
        Ok(outcome)
    })();
    (outcome, acceptance)
}

fn remote_failure(error: crate::RemoteError) -> BackendError {
    match error {
        crate::RemoteError::Operation(error) => error,
        other => BackendError::new(ErrorCode::WorkerFailed, other.to_string()),
    }
}
