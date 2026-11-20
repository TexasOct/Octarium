//! Consuming Execute and original-only Inspect for one complete reservation.
//! Native acceptance is historical evidence, not a lease or draft settlement.
use std::sync::Arc;

use octarium_api::{
    BackendError, BackendId, ErrorCode, ServiceId, workspace::drafts::WorkspaceDraftExecution,
};
use octarium_protocol::RequestId;
use octarium_wire::{
    WIRE_SCHEMA_VERSION,
    catalog::{OPERATION_BOOTSTRAP, WireBootstrap},
    workspace::provisioning::{
        FEATURE_WORKSPACE_EXECUTION, FEATURE_WORKSPACE_IMAGE_EXECUTION,
        OPERATION_WORKSPACE_EXECUTION, OPERATION_WORKSPACE_IMAGE_EXECUTION,
        WireWorkspaceExecutionAction, WireWorkspaceExecutionReply, WireWorkspaceExecutionRequest,
        WireWorkspaceExecutionState, WireWorkspaceReservationOriginal,
        WireWorkspaceReservationRecord,
    },
};

use super::{OMITTED_CLIENT, WorkspaceReservation};
use crate::{ClientControl, RemoteClient, RemoteError};

#[cfg(test)]
mod tests;

/// Historical native acceptance returned only after full original correlation.
/// These identities must never be adopted as a current runtime lease. This is
/// neither task completion nor authority to clear, import or resend a draft.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceNativeAcceptance {
    pub service: ServiceId,
    pub generation: u64,
    pub opening_incarnation: u64,
    pub request_id: String,
    pub dispatch_revision: u64,
}

#[derive(Debug)]
pub enum WorkspaceExecutionOutcome {
    Missing,
    /// No marker was observed. Never permission to retry an uncertain Execute.
    Reserved,
    Pending,
    Accepted(WorkspaceNativeAcceptance),
    Refused(BackendError),
    Busy(String),
    Unknown(String),
}

/// Immutable observation custody for the entire durable reservation, including
/// membership/revision/settings. It contains no connection or execution permit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceExecutionOriginal {
    reservation: WorkspaceReservation,
}
impl WorkspaceExecutionOriginal {
    pub fn new(reservation: WorkspaceReservation) -> Result<Self, BackendError> {
        let original = Self { reservation };
        original
            .wire_record()
            .validate()
            .map_err(|error| error.to_api())?;
        Ok(original)
    }

    pub fn reservation(&self) -> &WorkspaceReservation {
        &self.reservation
    }

    fn wire_record(&self) -> WireWorkspaceReservationRecord {
        let record = &self.reservation;
        WireWorkspaceReservationRecord {
            original: WireWorkspaceReservationOriginal {
                intent: (&record.intent).into(),
                workspace: record.workspace.as_str().to_owned(),
                session: record.session.0.clone(),
            },
            state: record.state.into(),
            revision: record.revision,
            destination: (&record.destination).into(),
            membership_epoch: record.membership_epoch,
            effective_agent: record.effective_agent.clone(),
            effective_settings: (&record.effective_settings).into(),
        }
    }

    /// Worker-only read on the explicitly expected same-backend control lane.
    /// A new daemon epoch may return old accepted identities without granting a
    /// current lease. Missing/Busy/Unknown never select or replay an Execute.
    pub fn inspect(
        &self,
        control: &ClientControl,
        expected: &ServiceId,
    ) -> WorkspaceExecutionOutcome {
        let result = (|| {
            self.check_backend(expected)?;
            let request = WireWorkspaceExecutionRequest {
                schema: WIRE_SCHEMA_VERSION,
                action: WireWorkspaceExecutionAction::Inspect {
                    expected_service: expected.into(),
                    operation: self.reservation.intent.operation.as_str().to_owned(),
                },
            };
            request.validate()?;
            let lane = control.control_client()?;
            check_lane(&lane, expected)?;
            lane.call::<WireWorkspaceExecutionReply>(
                OPERATION_WORKSPACE_EXECUTION,
                serde_json::to_value(request)?,
            )
        })();
        self.observe_reply(result, false)
    }

    fn check_backend(&self, expected: &ServiceId) -> Result<(), RemoteError> {
        if expected.backend != self.reservation.intent.target.backend {
            return Err(RemoteError::Closed(
                "the execution original belongs to another backend".into(),
            ));
        }
        Ok(())
    }

    fn observe_reply(
        &self,
        result: Result<WireWorkspaceExecutionReply, RemoteError>,
        executed: bool,
    ) -> WorkspaceExecutionOutcome {
        let reply = match result {
            Ok(reply) => reply,
            Err(RemoteError::Operation(error)) if error.code == ErrorCode::Busy => {
                return WorkspaceExecutionOutcome::Busy(error.detail);
            }
            Err(error) => return WorkspaceExecutionOutcome::Unknown(error.to_string()),
        };
        if let Err(error) = reply.validate() {
            return WorkspaceExecutionOutcome::Unknown(error.to_string());
        }
        if reply.operation != self.reservation.intent.operation.as_str() {
            return WorkspaceExecutionOutcome::Unknown(
                "execution reply names another operation".into(),
            );
        }
        if let Some(record) = reply.record {
            // Decode once at this boundary, dropping the omitted daemon-owned
            // namespace. Equality includes every durable reservation field.
            let client = octarium_api::workspace::provisioning::WorkspaceProvisioningClient::parse(
                OMITTED_CLIENT,
            )
            .expect("literal omitted client");
            match record.to_api(client).map(WorkspaceReservation::from) {
                Ok(record) if record == self.reservation => {}
                _ => {
                    return WorkspaceExecutionOutcome::Unknown(
                        "execution receipt differs from the captured complete reservation".into(),
                    );
                }
            }
        }
        match reply.execution {
            WireWorkspaceExecutionState::Missing if !executed => WorkspaceExecutionOutcome::Missing,
            WireWorkspaceExecutionState::Missing => WorkspaceExecutionOutcome::Unknown(
                "execute returned no durable reservation; inspect without replay".into(),
            ),
            WireWorkspaceExecutionState::Reserved => WorkspaceExecutionOutcome::Reserved,
            WireWorkspaceExecutionState::Pending => WorkspaceExecutionOutcome::Pending,
            WireWorkspaceExecutionState::AcceptedInProcess {
                service,
                generation,
                opening_incarnation,
                request_id,
                dispatch_revision,
            } => match service.to_api() {
                Ok(service) => WorkspaceExecutionOutcome::Accepted(WorkspaceNativeAcceptance {
                    service,
                    generation,
                    opening_incarnation,
                    request_id,
                    dispatch_revision,
                }),
                Err(error) => WorkspaceExecutionOutcome::Unknown(error.to_string()),
            },
            WireWorkspaceExecutionState::Unknown { error } => {
                WorkspaceExecutionOutcome::Unknown(error.detail)
            }
            WireWorkspaceExecutionState::Refused { error } => {
                WorkspaceExecutionOutcome::Refused(error.to_api())
            }
        }
    }
}

fn check_lane(lane: &RemoteClient, expected: &ServiceId) -> Result<(), RemoteError> {
    if lane.server().backend_id != expected.backend.as_str()
        || lane.server().epoch.0 != expected.epoch
    {
        return Err(RemoteError::Closed(
            "the captured execution authority was replaced; inspect the original".into(),
        ));
    }
    Ok(())
}

impl ClientControl {
    /// Initial-lane display hint only. Preparation rechecks the admitted lane.
    pub fn supports_workspace_execution(&self) -> bool {
        self.supports_execution_feature(FEATURE_WORKSPACE_EXECUTION)
    }

    pub fn supports_workspace_image_execution(&self) -> bool {
        self.supports_execution_feature(FEATURE_WORKSPACE_IMAGE_EXECUTION)
    }

    fn supports_execution_feature(&self, required: &str) -> bool {
        self.bootstrap()
            .capabilities
            .features
            .iter()
            .any(|feature| feature == required)
    }

    /// Worker-only preparation validates the exact expected daemon and reads its
    /// current capabilities. It sends no Execute, Reserve or workspace acquire.
    /// The owner must durably retain may-have-sent custody before consuming it.
    pub fn prepare_workspace_execution(
        &self,
        expected: &ServiceId,
        original: WorkspaceExecutionOriginal,
    ) -> Result<PreparedWorkspaceExecution, RemoteError> {
        original.check_backend(expected)?;
        let (operation, required) = if original.reservation.intent.payload.attachments.is_empty() {
            (OPERATION_WORKSPACE_EXECUTION, FEATURE_WORKSPACE_EXECUTION)
        } else {
            (
                OPERATION_WORKSPACE_IMAGE_EXECUTION,
                FEATURE_WORKSPACE_IMAGE_EXECUTION,
            )
        };
        let request = WireWorkspaceExecutionRequest {
            schema: WIRE_SCHEMA_VERSION,
            action: WireWorkspaceExecutionAction::Execute {
                expected_service: expected.into(),
                record: Box::new(original.wire_record()),
            },
        };
        request.validate()?;
        let lane = self.control_client()?;
        check_lane(&lane, expected)?;
        let bootstrap: WireBootstrap = lane.call(OPERATION_BOOTSTRAP, serde_json::json!({}))?;
        bootstrap.check_schema()?;
        if bootstrap.service.to_api()? != *expected
            || bootstrap.capabilities.backend.value != expected.backend.as_str()
            || bootstrap.capabilities.epoch != expected.epoch
        {
            return Err(RemoteError::Closed(
                "the execution capability belongs to another service".into(),
            ));
        }
        if !bootstrap
            .capabilities
            .features
            .iter()
            .any(|feature| feature == required)
        {
            return Err(RemoteError::Unsupported(
                "this daemon does not advertise the required reserved Pi input route".into(),
            ));
        }
        let arguments = serde_json::to_value(request)?;
        let id = lane.reserve_request()?;
        Ok(PreparedWorkspaceExecution {
            operation,
            lane,
            id,
            original,
            arguments,
        })
    }
}

/// Not Clone. A consuming call uses only its captured lane and reserved request
/// ID; disconnect, replacement, dropping an observer or Unknown cannot replay it.
pub struct PreparedWorkspaceExecution {
    operation: &'static str,
    lane: Arc<RemoteClient>,
    id: RequestId,
    original: WorkspaceExecutionOriginal,
    arguments: serde_json::Value,
}
impl PreparedWorkspaceExecution {
    pub fn id(&self) -> &RequestId {
        &self.id
    }

    pub fn original(&self) -> WorkspaceExecutionOriginal {
        self.original.clone()
    }

    /// Persist this exact may-have-sent identity before consuming this request.
    /// The returned fact cannot recreate the live prepared request after reload.
    pub fn draft_execution(&self) -> Result<WorkspaceDraftExecution, BackendError> {
        let execution = WorkspaceDraftExecution {
            backend: BackendId::parse(&self.id.backend)
                .map_err(|error| BackendError::new(ErrorCode::InvalidInput, error))?,
            service_epoch: self.id.epoch.0,
            sequence: self.id.sequence,
        };
        execution.validate()?;
        Ok(execution)
    }

    pub fn execute(self) -> WorkspaceExecutionOutcome {
        let result = self.lane.call_at::<WireWorkspaceExecutionReply>(
            self.id.sequence,
            self.operation,
            self.arguments,
        );
        self.original.observe_reply(result, true)
    }
}
