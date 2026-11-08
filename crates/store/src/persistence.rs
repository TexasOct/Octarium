mod activation;
mod backend_state;
mod client_state;
mod client_store;
mod coordinator;
mod draft_scope;
mod drafts;
mod file_drafts;
mod finalization;
pub mod instrumentation;
mod migration;
mod schema;
mod session_drafts;
mod store;
mod validation;

pub use activation::{
    ACTIVATION_FILE_NAME, ACTIVATION_VERSION, ActivationError, ActivationV1,
    BACKEND_STATE_FILE_NAME, CLIENT_DRAFTS_DIR_NAME, CLIENT_STATE_FILE_NAME, GENERATIONS_DIR_NAME,
    SplitStorePaths, hex_digest, valid_generation_name,
};
pub use backend_state::{BACKEND_STATE_VERSION, BackendStateError, BackendStateV1, SessionBinding};
pub use client_state::{
    CLIENT_STATE_VERSION, ClientBackendState, ClientStateError, ClientStateV4,
    valid_workspace_reference,
};
pub use client_store::{
    CapturedClientWorkspaceRemoval, ClientNavigation, ClientPreferenceError, ClientPreferenceStore,
    ClientPreferences, ClientRemovalFailure, ClientWorkspaceRemoval, FileLanguagePatch,
};
pub use coordinator::{
    ClientFlushReceipt, ClientPreferenceCoordinator, ClientPreferenceFinalizeOutcome,
    ClientRemovalReceipt, DEFAULT_PERSISTENCE_DEBOUNCE, DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT,
    PersistenceCoordinator, PersistenceEvent, PersistenceFinalizeOutcome,
};
pub use draft_scope::{DraftAdapterError, DraftScope};
pub use drafts::{DraftSourceState, DraftStore, FileDraft};
pub use file_drafts::{
    FilesClientPersistence, GenerationDraftStore, copy_workspace_drafts, prepare_client_draft_dir,
};
pub use finalization::{ClientPreferenceFinalization, PersistenceFinalization};
pub use migration::{
    MigrationError, MigrationOutcome, MigrationRequest, PublishedGeneration,
    client_view_from_published, load_activation, migrate, paths_for_metadata_store,
    plan_generation, read_generation, write_backend_state_atomic, write_client_state_atomic,
};
pub use schema::{METADATA_VERSION, UiStateV3};
pub use session_drafts::SessionDraftStore;
pub use store::{
    MAX_METADATA_BYTES, RecoveryDiagnostic, RecoveryKind, SelectedWorkspaceRestore,
    UiMetadataStore, WorkspaceMetadataLoad, WorkspaceRestoreLoad,
};
pub use validation::{MetadataLoadError, MetadataValidationError};

// Registry commands and client snapshot membership share the activated pair.
// Serialize their read/validate/write sections so neither can overwrite a
// session admitted by the other writer in this process.
pub(crate) static SPLIT_STORE_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests;
