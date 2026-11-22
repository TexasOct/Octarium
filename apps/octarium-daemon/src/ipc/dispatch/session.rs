//! Session query, command and history-page execution with inflight tracking.
use std::time::Instant;

use octarium_protocol::{OperationRequest, Outcome};
use octarium_wire::{
    catalog::{OPERATION_QUERY, WireCommandRequest, WireQueryRequest},
    error::{WireBackendError, WireErrorCode},
};

use super::{InflightGuard, admit_before_handle, await_result, receipts, schema_mismatch};
use crate::{
    backend::state::DaemonState,
    ipc::outcome::{completed, failed},
};

pub(crate) fn is_history_query(request: &OperationRequest) -> bool {
    // Inspect only the query kind; malformed history requests are still logged.
    request.name.as_str() == OPERATION_QUERY
        && request.arguments["query"]["kind"].as_str() == Some("session_history_page")
}

pub(crate) fn history_query(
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

pub(super) fn query(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    match dispatch_query(state, origin, request, &mut "decode", &mut None) {
        Ok(result) => completed(&result),
        Err(outcome) => outcome,
    }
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
        return Err(schema_mismatch(payload.schema));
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

pub(super) fn command(state: &DaemonState, origin: u64, request: &OperationRequest) -> Outcome {
    let payload: WireCommandRequest = match serde_json::from_value(request.arguments.clone()) {
        Ok(payload) => payload,
        Err(error) => {
            return failed(WireBackendError::invalid(format!(
                "command request: {error}"
            )));
        }
    };
    if !octarium_wire::schema_is_supported(payload.schema) {
        return schema_mismatch(payload.schema);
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
