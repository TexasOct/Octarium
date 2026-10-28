//! Construction of local services and process configuration.

mod backend_host;
mod config;
pub mod execution_reservations;
mod services;

pub use backend_host::{
    AdoptedSplit, HostBinding, HostError, HostRebindPhase, HostRebindPoll, HostTransition,
    LocalBackendHost, LocalBackendOwner, OwnerAdmissionToken, OwnerShutdownPoll,
    RuntimeDependencies, WorkspaceAcquirePoll, WorkspaceAcquireToken, activate,
    desktop_capabilities,
};
pub use config::StartupConfig;
pub use services::{AppServices, BACKEND_SHUTDOWN_TIMEOUT};

/// Desktop startup activation helper.
///
/// Reads the legacy document beside `metadata_store` as the migration input,
/// activates the reversible split store if it is not yet published, validates
/// the `(backend-state-v1, client-state-v4)` pair, and returns the adopted pair
/// plus the stable local [`minipi_api::BackendId`]. The legacy document and
/// `drafts-v1` are only read; they remain the older-binary rollback snapshot.
pub fn activate_for_desktop(
    metadata_store: &crate::persistence::UiMetadataStore,
    draft_store: &crate::persistence::DraftStore,
) -> Result<AdoptedSplit, HostError> {
    let paths = crate::persistence::paths_for_metadata_store(metadata_store);
    activate(&paths, metadata_store, draft_store)
}

/// Read an already-activated split store without writing anything.
///
/// This is the read-only counterpart to [`activate_for_desktop`]: it validates
/// and adopts an existing `(backend-state-v1, client-state-v4)` pair and returns
/// [`HostError`] when no manifest is published or the pair does not validate.
/// A unit test uses it so resolving startup never writes into the environment's
/// real metadata directory.
pub fn read_adopted_split(
    metadata_store: &crate::persistence::UiMetadataStore,
    _draft_store: &crate::persistence::DraftStore,
) -> Result<AdoptedSplit, HostError> {
    let paths = crate::persistence::paths_for_metadata_store(metadata_store);
    let activation = crate::persistence::load_activation(&paths)?.ok_or(HostError::NotActivated)?;
    let published = crate::persistence::read_generation(&paths, &activation)?;
    Ok(AdoptedSplit {
        generation: activation.generation.clone(),
        backend_id: activation.backend_id.clone(),
        published,
    })
}

/// Desktop explicitly supplies its shared logger; no global writer is installed.
pub fn activate_for_desktop_with_logger(
    metadata_store: &crate::persistence::UiMetadataStore,
    draft_store: &crate::persistence::DraftStore,
    logger: Option<&minipi_logging::Logger>,
) -> Result<AdoptedSplit, HostError> {
    backend_host::activate_with_logger(
        &crate::persistence::paths_for_metadata_store(metadata_store),
        metadata_store,
        draft_store,
        logger,
    )
}
