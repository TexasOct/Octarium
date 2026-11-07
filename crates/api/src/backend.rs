use std::sync::Arc;

use crate::{events::Wake, identity::ResourceKey, *};

pub type BackendHandle = Arc<dyn Backend>;
/// Commands and queries perform admission only; execution and waiting belong to workers.
/// Typed request factories construct validated values without admitting execution.
pub trait Backend: Send + Sync {
    fn identity(&self) -> ServiceId;
    fn capabilities(&self) -> Capabilities;
    /// Explicit response ownership, independent of event subscription or focus.
    /// Keep this guard on the retained client which can present and answer
    /// permission requests. Unsupported backends expose no responding interest.
    fn permission_consumer(
        &self,
        _workspace: &WorkspaceKey,
    ) -> Result<octarium_domain::session::permission::PermissionConsumerGuard, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "permission response consumer unavailable",
        ))
    }
    /// Construct a validated typed request without admitting or executing it.
    /// The local producer owns protocol validation and identity allocation;
    /// clients never encode Pi commands. Remote adapters may refuse this seam.
    fn new_subagent_inspection(
        &self,
        _target: octarium_domain::session::subagents::SubagentInspectionTarget,
        _lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "inspection request producer unavailable",
        ))
    }
    fn new_subagent_steering(
        &self,
        _target: octarium_domain::session::subagents::observation::ObservationTarget,
        _text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "steering request producer unavailable",
        ))
    }
    /// Resolve encoding through the immutable agent of the owning session.
    fn new_subagent_inspection_for(
        &self,
        _owner: &SessionKey,
        target: octarium_domain::session::subagents::SubagentInspectionTarget,
        lines: usize,
    ) -> Result<octarium_domain::session::subagents::SubagentInspectionRequest, BackendError> {
        self.new_subagent_inspection(target, lines)
    }
    fn new_subagent_steering_for(
        &self,
        _owner: &SessionKey,
        target: octarium_domain::session::subagents::observation::ObservationTarget,
        text: String,
    ) -> Result<
        octarium_domain::session::subagents::observation::ObservationSteerRequest,
        BackendError,
    > {
        self.new_subagent_steering(target, text)
    }
    /// Admit one command before observing it.
    ///
    /// `Err(Busy)` returned here is definite pre-admission backpressure: no
    /// operation was admitted, so a fresh call is safe after the transient
    /// contention clears. Once `Ok` returns a handle, retain it: a later
    /// terminal `Busy` belongs to that operation and must not be replayed as a
    /// new mutation.
    fn command(&self, command: Command) -> Result<RequestHandle<CommandResult>, BackendError>;
    /// Host-local admission for a connection's prepare/commit/cancel session close.
    /// This custody is not serialized or supplied by an untrusted client. Other
    /// commands must be rejected; ordinary mutations never acquire EOF cancellation.
    fn session_close_command(
        &self,
        _command: Command,
        _owner: SessionCloseOwner,
    ) -> Result<RequestHandle<CommandResult>, BackendError> {
        Err(BackendError::new(
            ErrorCode::Unsupported,
            "connection-owned session close unavailable",
        ))
    }
    /// Admit one query before observing it. The pre-admission `Busy` contract
    /// is the same as [`Backend::command`].
    fn query(&self, query: Query) -> Result<RequestHandle<QueryResult>, BackendError>;
    /// One revision barrier covers snapshot capture and listener registration.
    fn snapshot_subscribe(
        &self,
        resources: Vec<ResourceKey>,
        wake: Option<Wake>,
    ) -> Result<SnapshotSubscription, BackendError>;
    fn cancel(&self, request: &RequestId) -> Result<Cancellation, BackendError>;
}
