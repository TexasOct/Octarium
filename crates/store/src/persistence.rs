//! Client-local persistence domains and the split-store lifecycle.
pub mod base;
pub mod client_store;
mod draft_io;
mod drafts;
mod file_operations;
pub mod instrumentation;
mod metadata;
mod preferences;
mod private_blob;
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
pub use private_blob::PrivateBlobStore;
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
    AcceptedWorkspaceUserText, BACKEND_STATE_VERSION, BackendStateError, BackendStateV2,
    BackendStateV3, BackendStateV4, BackendStateV5, BackendStateV6, CLIENT_STATE_VERSION,
    ClientBackendState, ClientStateError, ClientStateV4, SessionBinding, WorkspaceAutoNameOutcome,
    WorkspaceUserTextCandidate, decode_backend_state, valid_workspace_reference,
    workspace_user_text_candidate,
};
pub(crate) static SPLIT_STORE_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub(super) fn standalone_runtime()
-> Result<&'static tokio::runtime::Handle, octarium_api::BackendError> {
    static RUNTIME: std::sync::OnceLock<Result<tokio::runtime::Runtime, String>> =
        std::sync::OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_time()
                .thread_name("octarium-store-tasks")
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map(tokio::runtime::Runtime::handle)
        .map_err(|error| {
            octarium_api::BackendError::new(octarium_api::ErrorCode::WorkerFailed, error.as_str())
        })
}

#[cfg(test)]
mod tests;
