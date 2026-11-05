//! Composition of one local host process.
//!
//! The host owns what the process owns: [`LocalBackendOwner`], workspace
//! acquisition and admission, execution reservations, rebind and shutdown. It
//! composes the state machine in `minipi-service` and the session cluster in
//! `minipi-sessions` without owning either.

// Temporary internal aliases: none of these has a public facade on the host.
// Moved call sites keep their module spelling (`crate::agents`,
// `crate::persistence`, `crate::sessions`, `crate::runtime`) until the aliases
// disappear with the crate.
pub(crate) use minipi_agents as agents;
use minipi_domain as domain;
#[cfg(test)]
use minipi_pi as pi;
pub(crate) use minipi_service as backend;
pub(crate) use minipi_sessions as sessions;
pub(crate) use minipi_store::{files, persistence, workspaces};
pub(crate) use minipi_telemetry as instrumentation;

/// Agent-neutral session names the moved code spells as `crate::runtime::…`;
/// the vocabulary lives in `minipi-agent-protocol`.
mod runtime {
    #[cfg(test)]
    pub(crate) use minipi_agent_protocol::AgentEvent as RuntimeEventKind;
    pub(crate) use minipi_agent_protocol::{
        AgentCommandError as RuntimeCommandError, AgentEnvelope as RuntimeEvent,
        AgentStatus as RuntimeStatus, AgentStopOutcome as RuntimeStopOutcome,
        AgentWake as EventReadyWake,
    };
}

mod backend_host;
mod config;
pub mod execution_reservations;
mod services;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;

pub use backend_host::{
    AdoptedSplit, HostBinding, HostError, HostRebindPhase, HostRebindPoll, HostTransition,
    LocalBackendHost, LocalBackendOwner, OwnerAdmissionToken, OwnerShutdownPoll,
    RuntimeDependencies, WorkspaceAcquirePoll, WorkspaceAcquireToken, activate,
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
