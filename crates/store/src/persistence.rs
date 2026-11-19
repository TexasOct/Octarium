//! Client-local persistence domains and the split-store lifecycle.

mod draft_io;
mod drafts;
mod file_operations;
pub mod instrumentation;
mod metadata;
mod preferences;
mod private_directory;
mod split_store;
mod state;

pub use drafts::{
    DraftAdapterError, DraftScope, DraftSourceState, DraftStore, FileDraft, FilesClientPersistence,
    GenerationDraftStore, SessionDraftStore, copy_workspace_drafts, prepare_client_draft_dir,
};
pub use file_operations::{FileOperationJournal, FileOperationLease};
pub use metadata::{
    MAX_METADATA_BYTES, METADATA_VERSION, MetadataLoadError, MetadataValidationError,
    RecoveryDiagnostic, RecoveryKind, SelectedWorkspaceRestore, UiMetadataStore, UiStateV3,
    WorkspaceMetadataLoad, WorkspaceRestoreLoad,
};
pub use preferences::{
    CapturedClientWorkspaceRemoval, ClientNavigation, ClientPreferenceError, ClientPreferenceStore,
    ClientPreferences, ClientRemovalFailure, ClientWorkspaceRemoval, FileLanguagePatch,
};
pub use split_store::{
    activation::{
        ACTIVATION_FILE_NAME, ACTIVATION_VERSION, ActivationError, ActivationV1,
        BACKEND_STATE_FILE_NAME, CLIENT_DRAFTS_DIR_NAME, CLIENT_STATE_FILE_NAME,
        GENERATIONS_DIR_NAME, SplitStorePaths, hex_digest, valid_generation_name,
    },
    coordinator::{
        ClientFlushReceipt, ClientPreferenceCoordinator, ClientPreferenceFinalizeOutcome,
        ClientRemovalReceipt, DEFAULT_PERSISTENCE_DEBOUNCE, DEFAULT_PERSISTENCE_SHUTDOWN_TIMEOUT,
        PersistenceCoordinator, PersistenceEvent, PersistenceFinalizeOutcome,
    },
    finalization::{ClientPreferenceFinalization, PersistenceFinalization},
    migration::{
        MigrationError, MigrationOutcome, MigrationRequest, PublishedGeneration,
        client_view_from_published, load_activation, migrate, paths_for_metadata_store,
        plan_generation, read_generation, write_backend_state_atomic, write_client_state_atomic,
    },
};
pub use state::{
    BACKEND_STATE_VERSION, BackendStateError, BackendStateV1, CLIENT_STATE_VERSION,
    ClientBackendState, ClientStateError, ClientStateV4, SessionBinding, valid_workspace_reference,
};

// Registry commands and client snapshot membership share the activated pair.
// Serialize their read/validate/write sections so neither can overwrite a
// session admitted by the other writer in this process.
pub(crate) static SPLIT_STORE_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests;
