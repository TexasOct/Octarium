use crate::events::Wake;
use crate::identity::ResourceKey;
use crate::*;
use std::sync::Arc;

pub type BackendHandle = Arc<dyn Backend>;
/// Commands and queries perform admission only; execution and waiting belong to workers.
/// Typed request factories construct validated values without admitting execution.
pub trait Backend: Send + Sync {
    fn identity(&self) -> ServiceId;
    fn capabilities(&self) -> Capabilities;
    /// Construct a validated typed request without admitting or executing it.
    /// The local producer owns protocol validation and identity allocation;
    /// clients never encode Pi commands. Remote adapters may refuse this seam.
    fn new_subagent_inspection(
        &self,
        _target: minipi_domain::session::subagents::SubagentInspectionTarget,
        _lines: usize,
    ) -> Result<minipi_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "inspection request producer unavailable",
        ))
    }
    fn new_subagent_steering(
        &self,
        _target: minipi_domain::session::subagents::observation::ObservationTarget,
        _text: String,
    ) -> Result<minipi_domain::session::subagents::observation::ObservationSteerRequest, BackendError>
    {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "steering request producer unavailable",
        ))
    }
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError>;
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError>;
    /// One revision barrier covers snapshot capture and listener registration.
    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError>;
    fn cancel(&self, request: &RequestId) -> Result<Cancellation, BackendError>;
}
