use crate::events::Wake;
use crate::identity::ResourceKey;
use crate::*;
use std::sync::Arc;

pub type BackendHandle = Arc<dyn Backend>;
/// Methods perform admission only; I/O, supervisor access and waiting belong to workers.
pub trait Backend: Send + Sync {
    fn identity(&self) -> ServiceId;
    fn capabilities(&self) -> Capabilities;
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
