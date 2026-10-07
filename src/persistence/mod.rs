mod coordinator;
mod drafts;
mod schema;
mod store;
mod validation;

pub use coordinator::{
    DEFAULT_PERSISTENCE_DEBOUNCE, DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT, PersistenceCoordinator,
    PersistenceEvent, PersistenceFinalizeOutcome,
};
pub use drafts::{DraftSourceState, DraftStore, FileDraft};
pub use schema::{METADATA_VERSION, UiStateV3};
pub use store::{
    MAX_METADATA_BYTES, RecoveryDiagnostic, RecoveryKind, SelectedWorkspaceRestore,
    UiMetadataStore, WorkspaceMetadataLoad, WorkspaceRestoreLoad,
};
pub use validation::{MetadataLoadError, MetadataValidationError};

#[cfg(test)]
mod tests;
