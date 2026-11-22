//! Named operation dispatch.
//!
//! The daemon answers the operations it serves and refuses the rest by name, so
//! a client learns what is missing instead of waiting for a frame that never
//! arrives. Operation payloads stay schema-owned: this module only routes.
use std::time::{Duration, Instant};

use octarium_api::{BackendError, ErrorCode, RequestHandle, RequestPoll};
use octarium_protocol::{ErrorBody, OPERATION_BACKEND_INFO, OperationRequest, Outcome};
use octarium_wire::{
    MIN_WIRE_SCHEMA_VERSION, WIRE_SCHEMA_VERSION,
    catalog::{
        OPERATION_BOOTSTRAP, OPERATION_COMMAND, OPERATION_QUERY,
        OPERATION_REGISTRY_REGISTER_PROJECT, OPERATION_REGISTRY_REGISTER_WORKSPACE,
        OPERATION_WORKSPACE_ACQUIRE, OPERATION_WORKSPACE_POLL, OPERATION_WORKSPACE_RESOLVE,
        OPERATION_WORKSPACE_RETIRE, WireCommandRequest, WireQueryRequest,
        WireRegisterProjectRequest, WireRegisterWorkspaceRequest, WireWorkspaceAcquireRequest,
        WireWorkspacePollRequest, WireWorkspaceResolveRequest, WireWorkspaceRetireRequest,
    },
    error::{WireBackendError, WireErrorCode},
    lifecycle::{
        OPERATION_PERMISSION_ACQUIRE, OPERATION_PERMISSION_RELEASE, OPERATION_PROJECT_SELECT_AGENT,
        OPERATION_PROJECT_SETTINGS, OPERATION_REGISTRY_SNAPSHOT, OPERATION_REQUEST_CANCEL,
        OPERATION_REQUEST_OUTCOME, WireCancelReply, WireCancellation, WireCommandOutcome,
        WireOutcomeKind, WirePermissionAcquireRequest, WirePermissionReleaseRequest,
        WireProjectAgentSelected, WireProjectAgentSelectionRequest, WireProjectSettingsRequest,
        WireQueryOutcome, WireRegistrySnapshotRequest, WireRequestCancelRequest,
        WireRequestOutcomeRequest, WireRetainedOutcome,
    },
};

use super::ledger::{Retained, WorkKind};
use crate::backend::{git, pty, state::DaemonState};

mod receipts;

/// Longest a single client operation may run before the daemon reports a
/// deadline. The operation stays retained by the backend; only the observation
/// gives up, so a later duplicate can still replay the outcome.
const OPERATION_TIMEOUT: Duration = Duration::from_secs(120);
/// How often a blocked observation rechecks the backend's request handle.
const POLL_INTERVAL: Duration = Duration::from_millis(2);
/// Admission locks are short-lived. Waiting here absorbs unrelated request
/// churn without turning a definite pre-admission rejection into a failed
/// client operation.
const ADMISSION_BUSY_TIMEOUT: Duration = Duration::from_secs(10);

/// Answer one request against the backend this process owns.
pub fn answer(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    match request.name.as_str() {
        OPERATION_BACKEND_INFO => completed(&state.info()),
        OPERATION_BOOTSTRAP => completed(&state.bootstrap()),
        OPERATION_QUERY => match dispatch_query(state, origin, request, &mut "decode", &mut None) {
            Ok(result) => completed(&result),
            Err(outcome) => outcome,
        },
        OPERATION_COMMAND => command(state, origin, request),
        octarium_wire::workspace::provisioning::OPERATION_WORKSPACE_PROVISIONING => {
            crate::backend::provisioning::answer(state, request)
        }
        octarium_wire::workspace::provisioning::OPERATION_WORKSPACE_EXECUTION
        | octarium_wire::workspace::provisioning::OPERATION_WORKSPACE_IMAGE_EXECUTION => {
            crate::backend::provisioning::answer_execution(state, request)
        }
        #[cfg(unix)]
        octarium_wire::files::create::OPERATION_FILE_CREATE => {
            crate::backend::files::answer_create(state, origin, request)
        }
        octarium_wire::files::OPERATION_FILE_ACCESS => {
            crate::backend::files::answer(state, origin, request)
        }
        octarium_wire::git::OPERATION_GIT_BEGIN
        | octarium_wire::git::OPERATION_GIT_RUN
        | octarium_wire::git::OPERATION_GIT_CANCEL => git::answer(state, origin, request),
        octarium_wire::pty::OPERATION_PTY_OPEN
        | octarium_wire::pty::OPERATION_PTY_MAPPING
        | octarium_wire::pty::OPERATION_PTY_LOOKUP
        | octarium_wire::pty::OPERATION_PTY_READ
        | octarium_wire::pty::OPERATION_PTY_WRITE
        | octarium_wire::pty::OPERATION_PTY_RESIZE
        | octarium_wire::pty::OPERATION_PTY_CLOSE => pty::answer(state, origin, request),
        OPERATION_REGISTRY_REGISTER_PROJECT => register_project(state, request),
        OPERATION_REGISTRY_REGISTER_WORKSPACE => register_workspace(state, request),
        OPERATION_REGISTRY_SNAPSHOT => registry_snapshot(state, request),
        octarium_wire::registry::OPERATION_REGISTRY_AUTHORITY => registry_authority(state, request),
        octarium_wire::registry::OPERATION_WORKSPACE_ARCHIVES => {
            match serde_json::from_value::<WireRegistrySnapshotRequest>(request.arguments.clone()) {
                Ok(payload) if octarium_wire::schema_is_supported(payload.schema) => {
                    completed(&state.workspace_archives())
                }
                _ => failed(WireBackendError::invalid("invalid archive list request")),
            }
        }
        octarium_wire::registry::OPERATION_SET_WORKSPACE_ARCHIVED => {
            match serde_json::from_value(request.arguments.clone()) {
                Ok(payload) => match state.set_workspace_archived(origin, payload) {
                    Ok(()) => completed(&()),
                    Err(error) => failed(error),
                },
                Err(error) => failed(WireBackendError::invalid(error.to_string())),
            }
        }
        octarium_wire::registry::OPERATION_REGISTRY_REMOVE => {
            match serde_json::from_value::<octarium_wire::registry::WireRegistryRemoval>(
                request.arguments.clone(),
            ) {
                Ok(payload) => match state.remove_registry(payload) {
                    Ok(receipt) => completed(&receipt),
                    Err(error) => failed(error),
                },
                Err(error) => failed(WireBackendError::invalid(format!(
                    "registry removal: {error}"
                ))),
            }
        }
        octarium_wire::registry::OPERATION_CLIENT_IMPORT => client_import(state, request),
        octarium_wire::catalog::OPERATION_REGISTRY_COMMAND => registry_command(state, request),
        octarium_wire::registry::OPERATION_PROJECT_VALIDATE => validate_project(request),
        OPERATION_PROJECT_SETTINGS => project_settings(state, request),
        OPERATION_PROJECT_SELECT_AGENT => select_project_agent(state, request),
        OPERATION_REQUEST_OUTCOME => request_outcome(state, origin, request),
        OPERATION_REQUEST_CANCEL => request_cancel(state, origin, request),
        OPERATION_PERMISSION_ACQUIRE => permission_acquire(state, origin, request),
        OPERATION_PERMISSION_RELEASE => permission_release(state, origin, request),
        octarium_wire::lifecycle::OPERATION_RECOVERY_ACQUIRE => {
            recovery_acquire(state, origin, request)
        }
        octarium_wire::lifecycle::OPERATION_RECOVERY_RELEASE => {
            recovery_release(state, origin, request)
        }
        OPERATION_WORKSPACE_RESOLVE => resolve(state, request),
        OPERATION_WORKSPACE_ACQUIRE => acquire(state, origin, request),
        OPERATION_WORKSPACE_POLL => poll(state, origin, request),
        OPERATION_WORKSPACE_RETIRE | octarium_wire::catalog::OPERATION_WORKSPACE_RELEASE => {
            retire(state, origin, request)
        }
        name => Outcome::failed(ErrorBody::new(
            "unsupported_operation",
            format!("this daemon does not serve {name}"),
        )),
    }
}

pub(super) fn is_history_query(request: &OperationRequest) -> bool {
    // Inspect only the query kind; malformed history requests are still logged.
    request.name.as_str() == OPERATION_QUERY
        && request.arguments["query"]["kind"].as_str() == Some("session_history_page")
}

pub(super) fn history_query(
    state: &DaemonState,
    origin: u64,
    request: &OperationRequest,
) -> Result<octarium_wire::catalog::WireQueryResult, Outcome> {
    let started = Instant::now();
    let mut stage = "decode";
    let mut backend_sequence = None;
    let result = dispatch_query(state, origin, request, &mut stage, &mut backend_sequence);
    crate::logging::history_query(
        request.id.sequence,
        backend_sequence,
        stage,
        result.as_ref().err(),
        started.elapsed(),
    );
    result
}

fn dispatch_query(
    state: &DaemonState,
    origin: u64,
    request: &OperationRequest,
    stage: &mut &'static str,
    backend_sequence: &mut Option<u64>,
) -> Result<octarium_wire::catalog::WireQueryResult, Outcome> {
    let payload: WireQueryRequest = match serde_json::from_value(request.arguments.clone()) {
        Ok(payload) => payload,
        Err(error) => {
            return Err(failed(WireBackendError::invalid(format!(
                "query request: {error}"
            ))));
        }
    };
    *stage = "schema";
    if !octarium_wire::schema_is_supported(payload.schema) {
        return Err(failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!(
                "wire schema {} is not served; this daemon speaks {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}",
                payload.schema
            ),
        )));
    }
    *stage = "workspace";
    let workspace = payload.workspace.to_api().map_err(failed)?;
    *stage = "decode";
    let mut query: octarium_api::Query = payload.query.try_into().map_err(failed)?;
    let admission = state.workspace_operation().map_err(failed)?;
    *stage = "workspace";
    let handle = state.handle(origin, &workspace).map_err(failed)?;
    let retained = if let octarium_api::Query::RequestOutcome { request: external } = &query {
        let Some(internal) = state.ledger().resolve_api(origin, external, &workspace) else {
            return octarium_wire::catalog::WireQueryResult::try_from(
                &octarium_api::QueryResult::RequestOutcome(
                    octarium_api::requests::RetainedOutcome::Expired,
                ),
            )
            .map_err(failed);
        };
        Some((external.clone(), internal))
    } else {
        None
    };
    if let Some((_, internal)) = &retained {
        query = octarium_api::Query::RequestOutcome {
            request: internal.clone(),
        };
    }
    *stage = "admit";
    let pending = admit_before_handle(|| handle.query(query.clone()))
        .map_err(|error| failed(WireBackendError::from(&error)))?;
    drop(admission);
    *backend_sequence = Some(pending.id().sequence);
    let early = state.begin_inflight(
        origin,
        request.id.sequence,
        &workspace,
        pending.id().clone(),
    );
    let _inflight = InflightGuard::new(state, origin, request.id.sequence);
    if early {
        let _ = state.cancel(origin, request.id.sequence);
    }
    state.ledger().bind_api(
        origin,
        &request.id,
        octarium_api::RequestId {
            service: handle.identity(),
            sequence: request.id.sequence,
        },
        workspace.clone(),
        pending.id().clone(),
    );
    *stage = "await";
    match await_result(pending) {
        Ok(mut result) => {
            *stage = "encode";
            if retained.is_some()
                && let Err(error) = receipts::project_retained(&mut result, &|internal| {
                    state.ledger().external_api(origin, internal, &workspace)
                })
            {
                return Err(failed(error));
            }
            octarium_wire::catalog::WireQueryResult::try_from(&result).map_err(failed)
        }
        Err(error) if error.code == WireErrorCode::Cancelled => Err(Outcome::Cancelled),
        Err(error) => Err(failed(error)),
    }
}

fn command(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireCommandRequest = match serde_json::from_value(request.arguments.clone()) {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!(
                "command request: {error}"
            )));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!(
                "wire schema {} is not served; this daemon speaks {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}",
                payload.schema
            ),
        ));
    }
    let workspace = match payload.workspace.to_api() {
        Ok(workspace) => workspace,
        Err(error) => return failed(error),
    };
    let command: octarium_api::Command = match payload.command.try_into() {
        Ok(command) => command,
        Err(error) => return failed(error),
    };
    let _admission = match state.workspace_operation() {
        Ok(admission) => admission,
        Err(error) => return failed(error),
    };
    let handle = match state.handle(origin, &workspace) {
        Ok(handle) => handle,
        Err(error) => return failed(error),
    };
    let close_owner = if matches!(
        command,
        octarium_api::Command::PrepareSessionClose { .. }
            | octarium_api::Command::PrepareSessionCloseAt { .. }
            | octarium_api::Command::PrepareSessionCloseAtBy { .. }
            | octarium_api::Command::CommitSessionClose { .. }
            | octarium_api::Command::CancelSessionClose { .. }
    ) {
        match state.close_owner(origin) {
            Ok(owner) => Some(owner),
            Err(error) => return failed(error),
        }
    } else {
        None
    };
    let permission_owner = if matches!(&command, octarium_api::Command::DecidePermission { .. }) {
        match state.permission_owner(origin, &workspace, payload.permission_grant) {
            Ok(owner) => Some(owner),
            Err(error) => return failed(WireBackendError::from(&error)),
        }
    } else {
        None
    };
    let recovery_owner = if matches!(
        &command,
        octarium_api::Command::ClaimQueueRecovery { .. }
            | octarium_api::Command::AcknowledgeQueueRecovery { .. }
    ) {
        match state.recovery_owner(origin, &workspace, payload.recovery_grant) {
            Ok(owner) => Some(owner),
            Err(error) => return failed(WireBackendError::from(&error)),
        }
    } else {
        None
    };
    let (pending, release_revision) = match admit_before_handle(|| {
        state.admit_command(&workspace, &command, || {
            if let Some(owner) = &recovery_owner {
                handle.queue_recovery_command(command.clone(), owner.clone())
            } else if let Some(owner) = &permission_owner {
                handle.permission_decision_command(command.clone(), owner.clone())
            } else if let Some(owner) = &close_owner {
                handle.session_close_command(command.clone(), owner.clone())
            } else {
                handle.command(command.clone())
            }
        })
    }) {
        Ok(pending) => pending,
        Err(error) => return failed(WireBackendError::from(&error)),
    };
    let early = state.begin_inflight(
        origin,
        request.id.sequence,
        &workspace,
        pending.id().clone(),
    );
    let _inflight = InflightGuard::new(state, origin, request.id.sequence);
    if early {
        let _ = state.cancel(origin, request.id.sequence);
    }
    let internal = pending.id().clone();
    let external = octarium_api::RequestId {
        service: handle.identity(),
        sequence: request.id.sequence,
    };
    state.ledger().bind_api(
        origin,
        &request.id,
        external.clone(),
        workspace.clone(),
        internal.clone(),
    );
    match await_result(pending) {
        Ok(mut result) => {
            state.observe_release_command(&workspace, release_revision, &command, &result);
            if let Err(error) = receipts::project(&mut result, &internal, &external) {
                return failed(error);
            }
            match octarium_wire::catalog::WireCommandResult::try_from(&result) {
                Ok(result) => completed(&result),
                Err(error) => failed(error),
            }
        }
        Err(error) if error.code == WireErrorCode::Cancelled => Outcome::Cancelled,
        Err(error) => failed(error),
    }
}

fn register_project(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireRegisterProjectRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "register-project request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    match state.register_project(
        payload.root.as_path(),
        payload.display_name,
        payload.description,
    ) {
        Ok(registered) => completed(&registered),
        Err(error) => failed(error),
    }
}

fn register_workspace(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireRegisterWorkspaceRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "register-workspace request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    match state.register_workspace(&payload.definition) {
        Ok(registered) => completed(&registered),
        Err(error) => failed(error),
    }
}

fn resolve(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireWorkspaceResolveRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "resolve request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    match state.resolve(payload.root.as_path()) {
        Ok(definition) => completed(&definition),
        Err(error) => failed(error),
    }
}

fn acquire(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireWorkspaceAcquireRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "acquire request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    match payload.workspace.to_api() {
        Ok(workspace) => completed(&state.acquire(origin, &workspace)),
        Err(error) => failed(error),
    }
}

fn poll(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireWorkspacePollRequest = match serde_json::from_value(request.arguments.clone())
    {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!("poll request: {error}")));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    completed(&state.poll(origin, payload.ticket))
}

fn retire(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireWorkspaceRetireRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "retire request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::new(
            WireErrorCode::Unsupported,
            format!("wire schema {} is not served", payload.schema),
        ));
    }
    match payload.workspace.to_api() {
        Ok(workspace) => {
            match if request.name.as_str() == octarium_wire::catalog::OPERATION_WORKSPACE_RELEASE {
                state.release(origin, &workspace)
            } else {
                state.retire(origin, &workspace)
            } {
                Ok(retired) => completed(&retired),
                Err(error) => failed(error),
            }
        }
        Err(error) => failed(error),
    }
}

fn registry_command(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: octarium_wire::catalog::WireRegistryCommandRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "registry.command request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    let command = match octarium_api::Command::try_from(payload.command) {
        Ok(command) => command,
        Err(error) => return failed(error),
    };
    match state.registry_command(command) {
        Ok(result) => match octarium_wire::catalog::WireCommandResult::try_from(&result) {
            Ok(result) => completed(&result),
            Err(error) => failed(error),
        },
        Err(error) => failed(error),
    }
}

fn client_import(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireRegistrySnapshotRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "client.import request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.client_import() {
        Ok(artifact) => completed(&artifact),
        Err(error) => failed(error),
    }
}
fn validate_project(request: &OperationRequest) -> Outcome {
    let payload = match serde_json::from_value::<octarium_wire::registry::WireProjectValidation>(
        request.arguments.clone(),
    ) {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!(
                "project validation: {error}"
            )));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return failed(WireBackendError::invalid(
            "unsupported project validation schema",
        ));
    }
    let path = payload.path.to_path_buf();
    match crate::backend::files::validate(&path) {
        Ok(project) => completed(&octarium_wire::catalog::WireProjectMetadata::from(&project)),
        Err(error) => failed(error),
    }
}
fn registry_authority(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireRegistrySnapshotRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "registry.authority request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.registry_authority() {
        Ok(authority) => completed(&authority),
        Err(error) => failed(error),
    }
}

fn registry_snapshot(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireRegistrySnapshotRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "registry.snapshot request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.registry_snapshot() {
        Ok(snapshot) => completed(&snapshot),
        Err(error) => failed(error),
    }
}

fn project_settings(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireProjectSettingsRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "project.settings request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.project_settings(payload.project.as_path(), payload.agent) {
        Ok(settings) => completed(&settings),
        Err(error) => failed(error),
    }
}

fn select_project_agent(state: &DaemonState, request: &OperationRequest) -> Outcome {
    let payload: WireProjectAgentSelectionRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "project.select_agent request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.select_project_agent(payload.project.as_path(), payload.agent.clone()) {
        Ok(()) => completed(&WireProjectAgentSelected {
            project: payload.project,
            agent: payload.agent,
        }),
        Err(error) => failed(error),
    }
}

fn request_outcome(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireRequestOutcomeRequest = match serde_json::from_value(request.arguments.clone())
    {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!(
                "request.outcome request: {error}"
            )));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    let probe = octarium_protocol::RequestId::new(
        request.id.backend.clone(),
        request.id.epoch,
        payload.sequence,
    );
    let retained = match state.ledger().outcome(origin, &probe) {
        Some(Retained::TransientCompleted) => WireRetainedOutcome::TransientCompleted,
        Some(Retained::Pending(phase)) => WireRetainedOutcome::Pending {
            phase: phase.into(),
        },
        Some(Retained::Completed(value, kind)) => retained_outcome(kind, value),
        None => WireRetainedOutcome::Expired,
    };
    completed(&retained)
}

fn retained_outcome(kind: WorkKind, value: serde_json::Value) -> WireRetainedOutcome {
    let decoded = match serde_json::from_value::<Outcome>(value) {
        Ok(decoded) => decoded,
        Err(error) => {
            return WireRetainedOutcome::Unknown {
                reason: format!("the retained outcome could not be decoded: {error}"),
            };
        }
    };
    match decoded {
        Outcome::Completed { body } => match kind {
            WorkKind::Query | WorkKind::HistoryPage => {
                match serde_json::from_value::<octarium_wire::catalog::WireQueryResult>(body) {
                    Ok(body) => WireRetainedOutcome::Query {
                        result: WireQueryOutcome::Completed {
                            body: Box::new(body),
                        },
                    },
                    Err(error) => WireRetainedOutcome::Unknown {
                        reason: format!("the retained query result could not be decoded: {error}"),
                    },
                }
            }
            WorkKind::Command => {
                match serde_json::from_value::<octarium_wire::catalog::WireCommandResult>(body) {
                    Ok(body) => WireRetainedOutcome::Command {
                        result: WireCommandOutcome::Completed {
                            body: Box::new(body),
                        },
                    },
                    Err(error) => WireRetainedOutcome::Unknown {
                        reason: format!(
                            "the retained command result could not be decoded: {error}"
                        ),
                    },
                }
            }
            WorkKind::Control | WorkKind::ViewportVerification => WireRetainedOutcome::Unknown {
                reason: "control operations retain only their direct reply".to_owned(),
            },
        },
        Outcome::Failed { error } => {
            let code = WireErrorCode::from_name(&error.code).unwrap_or(WireErrorCode::Rejected);
            let error = WireBackendError::new(code, error.message);
            match kind {
                WorkKind::HistoryPage | WorkKind::ViewportVerification
                    if code == WireErrorCode::ResultNotRetained =>
                {
                    WireRetainedOutcome::TransientCompleted
                }
                WorkKind::Query | WorkKind::HistoryPage => WireRetainedOutcome::Query {
                    result: WireQueryOutcome::Failed { error },
                },
                WorkKind::Command => WireRetainedOutcome::Command {
                    result: WireCommandOutcome::Failed { error },
                },
                WorkKind::Control | WorkKind::ViewportVerification => {
                    WireRetainedOutcome::Unknown {
                        reason: error.detail,
                    }
                }
            }
        }
        Outcome::Cancelled => WireRetainedOutcome::Cancelled {
            work: match kind {
                WorkKind::Query | WorkKind::HistoryPage => WireOutcomeKind::Query,
                WorkKind::Command => WireOutcomeKind::Command,
                WorkKind::Control | WorkKind::ViewportVerification => WireOutcomeKind::Control,
            },
        },
        Outcome::Unknown { reason } => WireRetainedOutcome::Unknown { reason },
    }
}

fn request_cancel(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireRequestCancelRequest = match serde_json::from_value(request.arguments.clone())
    {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!(
                "request.cancel request: {error}"
            )));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    let probe = octarium_protocol::RequestId::new(
        request.id.backend.clone(),
        request.id.epoch,
        payload.sequence,
    );
    let cancellation = match state.ledger().outcome(origin, &probe) {
        Some(Retained::Completed(..)) => WireCancellation::AlreadyCompleted,
        _ => state.cancel(origin, payload.sequence),
    };
    completed(&WireCancelReply {
        sequence: payload.sequence,
        cancellation,
    })
}

fn permission_acquire(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WirePermissionAcquireRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "permission.acquire request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match payload.workspace.to_api() {
        Ok(workspace) => match state.acquire_permission(origin, &workspace) {
            Ok(grant) => completed(&grant),
            Err(error) => failed(error),
        },
        Err(error) => failed(error),
    }
}

fn permission_release(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WirePermissionReleaseRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "permission.release request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.release_permission(origin, payload.grant) {
        Ok(released) => completed(&released),
        Err(error) => failed(error),
    }
}

fn recovery_acquire(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: octarium_wire::lifecycle::WireRecoveryAcquireRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "recovery.acquire request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match payload.workspace.to_api() {
        Ok(workspace) => match state.acquire_recovery(origin, &workspace) {
            Ok(grant) => completed(&grant),
            Err(error) => failed(error),
        },
        Err(error) => failed(error),
    }
}

fn recovery_release(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: octarium_wire::lifecycle::WireRecoveryReleaseRequest =
        match serde_json::from_value(request.arguments.clone()) {
            Ok(payload) => payload,
            Err(error) => {
                return failed(WireBackendError::invalid(format!(
                    "recovery.release request: {error}"
                )));
            }
        };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
    }
    match state.release_recovery(origin, payload.grant) {
        Ok(released) => completed(&released),
        Err(error) => failed(error),
    }
}

fn schema_mismatch(schema: u32) -> Outcome {
    failed(WireBackendError::new(
        WireErrorCode::Unsupported,
        format!(
            "wire schema {schema} is not served; this daemon speaks {MIN_WIRE_SCHEMA_VERSION}..={WIRE_SCHEMA_VERSION}"
        ),
    ))
}

struct InflightGuard<'a> {
    state: &'a DaemonState,
    origin: u64,
    sequence: u64,
}

impl<'a> InflightGuard<'a> {
    fn new(state: &'a DaemonState, origin: u64, sequence: u64) -> Self {
        Self {
            state,
            origin,
            sequence,
        }
    }
}

impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        self.state.finish_inflight(self.origin, self.sequence);
    }
}

/// Retry only a `Busy` returned before any request handle exists. Such an
/// error is a definite pre-admission rejection: the backend allocated no
/// operation, so a fresh call cannot replay an admitted or unknown mutation.
/// Once a handle exists, all later outcomes belong to that operation.
fn admit_before_handle<T>(
    mut attempt: impl FnMut() -> Result<T, BackendError>,
) -> Result<T, BackendError> {
    let deadline = Instant::now() + ADMISSION_BUSY_TIMEOUT;
    loop {
        match attempt() {
            Err(error) if error.code == ErrorCode::Busy && Instant::now() < deadline => {
                std::thread::sleep(POLL_INTERVAL);
            }
            result => return result,
        }
    }
}

fn await_result<T: Clone>(handle: RequestHandle<T>) -> Result<T, WireBackendError> {
    let deadline = Instant::now() + OPERATION_TIMEOUT;
    loop {
        match handle.try_poll() {
            Ok(RequestPoll::Ready(result)) => {
                return result.map_err(|error| WireBackendError::from(&error));
            }
            Ok(RequestPoll::Pending) => {}
            Err(error) if error.code == octarium_api::ErrorCode::Busy => {}
            Err(error) => return Err(WireBackendError::from(&error)),
        }
        if Instant::now() >= deadline {
            return Err(WireBackendError::new(
                WireErrorCode::DeadlineExceeded,
                "the backend did not answer this observation before its deadline",
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

pub(crate) fn completed<T: serde::Serialize>(value: &T) -> Outcome {
    match serde_json::to_value(value) {
        Ok(body) => Outcome::completed(body),
        Err(error) => Outcome::failed(ErrorBody::new(
            "encode_failed",
            format!("the daemon could not encode its answer: {error}"),
        )),
    }
}

pub(crate) fn failed(error: WireBackendError) -> Outcome {
    let code = serde_json::to_value(error.code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned());
    Outcome::failed(ErrorBody::new(code, error.detail))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn original_registry_command_success_and_failure_stay_observable() {
        let receipt = octarium_wire::catalog::WireCommandResult::Applied { revision: 9 };
        let success = completed(&receipt);
        assert!(matches!(
            retained_outcome(WorkKind::Command, serde_json::to_value(success).unwrap()),
            WireRetainedOutcome::Command { result: WireCommandOutcome::Completed { body } } if *body == receipt
        ));
        let failure = failed(WireBackendError::new(
            WireErrorCode::StaleRevision,
            "original fence changed",
        ));
        assert!(matches!(
            retained_outcome(WorkKind::Command, serde_json::to_value(failure).unwrap()),
            WireRetainedOutcome::Command { result: WireCommandOutcome::Failed { error } }
                if error.code == WireErrorCode::StaleRevision && error.detail == "original fence changed"
        ));
    }

    #[test]
    fn failure_payload_keeps_detail_separate_from_the_error_code() {
        let detail = "the backend did not answer this observation before its deadline";
        let Outcome::Failed { error } = failed(WireBackendError::new(
            WireErrorCode::DeadlineExceeded,
            detail,
        )) else {
            panic!("expected failure");
        };
        assert_eq!(error.message, detail);
    }

    #[test]
    fn a_pre_admission_busy_is_retried_before_a_handle_exists() {
        let attempts = Cell::new(0);
        let admitted = admit_before_handle(|| {
            attempts.set(attempts.get() + 1);
            if attempts.get() < 3 {
                Err(BackendError::new(ErrorCode::Busy, "admission is busy"))
            } else {
                Ok(7)
            }
        })
        .expect("a later admission succeeds");
        assert_eq!(admitted, 7);
        assert_eq!(attempts.get(), 3);
    }

    #[test]
    fn a_non_busy_pre_admission_error_is_not_retried() {
        let attempts = Cell::new(0);
        let error = admit_before_handle::<()>(|| {
            attempts.set(attempts.get() + 1);
            Err(BackendError::new(
                ErrorCode::InvalidInput,
                "invalid request",
            ))
        })
        .expect_err("the request stays refused");
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(attempts.get(), 1);
    }
}
