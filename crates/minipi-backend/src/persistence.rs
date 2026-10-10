mod activation;
mod backend_state;
mod client_drafts;
mod client_state;
mod client_store;
mod coordinator;
mod drafts;
mod migration;
mod schema;
mod store;
mod validation;

pub use activation::{
    ACTIVATION_FILE_NAME, ACTIVATION_VERSION, ActivationError, ActivationV1,
    BACKEND_STATE_FILE_NAME, CLIENT_DRAFTS_DIR_NAME, CLIENT_STATE_FILE_NAME, GENERATIONS_DIR_NAME,
    SplitStorePaths, hex_digest, valid_generation_name,
};
pub use backend_state::{BACKEND_STATE_VERSION, BackendStateError, BackendStateV1};
pub use client_drafts::{
    DraftAdapterError, DraftScope, FilesClientPersistence, GenerationDraftStore,
    MemorySessionDrafts, SessionClientPersistence, copy_workspace_drafts, prepare_client_draft_dir,
};
pub use client_state::{
    CLIENT_STATE_VERSION, ClientBackendState, ClientStateError, ClientStateV4,
    valid_workspace_reference,
};
pub use client_store::{ClientPreferenceError, ClientPreferenceStore, ClientPreferences};
pub use coordinator::{
    ClientPreferenceCoordinator, ClientPreferenceFinalizeOutcome, DEFAULT_PERSISTENCE_DEBOUNCE,
    DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT, PersistenceCoordinator, PersistenceEvent,
    PersistenceFinalizeOutcome,
};
pub use drafts::{DraftSourceState, DraftStore, FileDraft};
pub use migration::{
    MigrationError, MigrationOutcome, MigrationRequest, PublishedGeneration,
    client_view_from_published, load_activation, migrate, paths_for_metadata_store,
    plan_generation, read_generation, write_backend_state_atomic, write_client_state_atomic,
};
pub use schema::{METADATA_VERSION, UiStateV3};
pub use store::{
    MAX_METADATA_BYTES, RecoveryDiagnostic, RecoveryKind, SelectedWorkspaceRestore,
    UiMetadataStore, WorkspaceMetadataLoad, WorkspaceRestoreLoad,
};
pub use validation::{MetadataLoadError, MetadataValidationError};

#[cfg(test)]
mod tests;
