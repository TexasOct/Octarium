//! Translate observer identity at the IPC boundary, never stable operation keys.
#[cfg(test)]
mod tests;

use octarium_api::{
    BackendError, CommandResult, ErrorCode, QueryResult, RequestId, requests::RetainedOutcome,
};
use octarium_wire::error::WireBackendError;

pub(super) fn project(
    result: &mut CommandResult,
    internal: &RequestId,
    external: &RequestId,
) -> Result<(), WireBackendError> {
    let observer = match result {
        CommandResult::Delivered(receipt) => &mut receipt.request,
        CommandResult::QueueControlled(receipt) => &mut receipt.request,
        CommandResult::QueueItemChanged(receipt) => {
            if &receipt.operation != internal {
                return Err(WireBackendError::invalid("queue item operation changed"));
            }
            &mut receipt.request
        }
        CommandResult::StopAfterQueueReconciliation { request, .. }
        | CommandResult::QueueRecoveryClaimed { request, .. }
        | CommandResult::QueueRecoveryAcknowledged { request, .. } => request,
        _ => return Ok(()),
    };
    if observer != internal {
        return Err(WireBackendError::invalid(
            "backend receipt changed its original request",
        ));
    }
    *observer = external.clone();
    Ok(())
}

/// Retained queries can contain earlier retained queries. Each enclosed
/// command belongs to its own observer, not to the outer query's request.
pub(super) fn project_retained(
    result: &mut QueryResult,
    lookup: &impl Fn(&RequestId) -> Option<RequestId>,
) -> Result<(), WireBackendError> {
    project_nested(result, lookup, 0)
}

fn project_nested(
    result: &mut QueryResult,
    lookup: &impl Fn(&RequestId) -> Option<RequestId>,
    depth: usize,
) -> Result<(), WireBackendError> {
    let QueryResult::RequestOutcome(retained) = result else {
        return Ok(());
    };
    match retained {
        RetainedOutcome::Command(Ok(command)) => {
            let internal = match command.as_ref() {
                CommandResult::Delivered(receipt) => &receipt.request,
                CommandResult::QueueControlled(receipt) => &receipt.request,
                CommandResult::QueueItemChanged(receipt) => &receipt.request,
                CommandResult::StopAfterQueueReconciliation { request, .. }
                | CommandResult::QueueRecoveryClaimed { request, .. }
                | CommandResult::QueueRecoveryAcknowledged { request, .. } => request,
                _ => return Ok(()),
            }
            .clone();
            if let Some(external) = lookup(&internal) {
                project(command, &internal, &external)?;
            } else {
                *retained = RetainedOutcome::Command(Err(BackendError::new(
                    ErrorCode::UnknownOutcome,
                    "the original request mapping is no longer retained",
                )));
            }
        }
        RetainedOutcome::Query(Ok(query)) if depth < 32 => {
            project_nested(query, lookup, depth + 1)?;
        }
        RetainedOutcome::Query(Ok(_)) => {
            *retained = RetainedOutcome::Query(Err(BackendError::new(
                ErrorCode::UnknownOutcome,
                "retained query nesting exceeds the observation limit",
            )));
        }
        _ => {}
    }
    Ok(())
}
