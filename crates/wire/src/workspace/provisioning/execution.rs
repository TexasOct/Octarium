//! One-attempt execution observation. Accepted carries historical native evidence,
//! never a current lease, durable draft handoff or permission to repeat an operation.
use super::*;

#[cfg(test)]
mod tests;

pub const OPERATION_WORKSPACE_EXECUTION: &str = "workspace.provisioning.execute.v1";
pub const FEATURE_WORKSPACE_EXECUTION: &str = "workspace.provisioning.execute_pi_text.v1";
pub const OPERATION_WORKSPACE_IMAGE_EXECUTION: &str = "workspace.provisioning.execute_images.v1";
pub const FEATURE_WORKSPACE_IMAGE_EXECUTION: &str = "workspace.provisioning.execute_pi_images.v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireWorkspaceExecutionAction {
    Execute {
        expected_service: WireServiceId,
        record: Box<WireWorkspaceReservationRecord>,
    },
    Inspect {
        expected_service: WireServiceId,
        operation: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireWorkspaceExecutionRequest {
    pub schema: u32,
    pub action: WireWorkspaceExecutionAction,
}
impl WireWorkspaceExecutionRequest {
    pub fn validate(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)?;
        let service = match &self.action {
            WireWorkspaceExecutionAction::Execute {
                expected_service,
                record,
            } => {
                record.validate()?;
                let service = expected_service.to_api()?;
                if record.original.intent.target.backend != service.backend.as_str() {
                    return Err(WireBackendError::invalid("execution backend differs"));
                }
                service
            }
            WireWorkspaceExecutionAction::Inspect {
                expected_service,
                operation,
            } => {
                drafts::WorkspaceProvisioningId::parse(operation.clone())
                    .map_err(WireBackendError::invalid)?;
                expected_service.to_api()?
            }
        };
        if service.epoch == 0 {
            return Err(WireBackendError::invalid("execution service epoch is zero"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WireWorkspaceExecutionState {
    Missing,
    /// A reservation exists but this observer sees no dispatch marker. This is
    /// observation only, not proof that an uncertain previous write had no effect.
    Reserved,
    Pending,
    /// Legacy v1 tag for historical native acceptance. The daemon persists it
    /// before success and may recover it after restart; identities are not a
    /// current runtime lease, task completion or draft-settlement proof.
    AcceptedInProcess {
        service: WireServiceId,
        generation: u64,
        opening_incarnation: u64,
        request_id: String,
        dispatch_revision: u64,
    },
    Unknown {
        error: crate::error::WireBackendError,
    },
    Refused {
        error: crate::error::WireBackendError,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireWorkspaceExecutionReply {
    pub schema: u32,
    pub operation: String,
    pub record: Option<WireWorkspaceReservationRecord>,
    pub execution: WireWorkspaceExecutionState,
}
impl WireWorkspaceExecutionReply {
    pub fn validate(&self) -> Result<(), WireBackendError> {
        check_schema(self.schema)?;
        drafts::WorkspaceProvisioningId::parse(self.operation.clone())
            .map_err(WireBackendError::invalid)?;
        if let Some(record) = &self.record {
            record.validate()?;
            if record.original.intent.operation != self.operation {
                return Err(WireBackendError::invalid(
                    "execution reply names a different operation",
                ));
            }
        }
        if matches!(self.execution, WireWorkspaceExecutionState::Missing) != self.record.is_none() {
            return Err(WireBackendError::invalid(
                "execution record coverage differs",
            ));
        }
        if let WireWorkspaceExecutionState::AcceptedInProcess {
            service,
            generation,
            opening_incarnation,
            request_id,
            dispatch_revision,
        } = &self.execution
        {
            let record = self
                .record
                .as_ref()
                .ok_or_else(|| WireBackendError::invalid("missing execution original"))?;
            let service = service.to_api()?;
            if service.backend.as_str() != record.original.intent.target.backend
                || service.epoch == 0
                || *generation == 0
                || *opening_incarnation == 0
                || request_id.is_empty()
                || request_id.len() > 4096
                || request_id.chars().any(char::is_control)
                || *dispatch_revision <= record.revision
            {
                return Err(WireBackendError::invalid(
                    "invalid native acceptance correlation",
                ));
            }
        }
        Ok(())
    }
}
