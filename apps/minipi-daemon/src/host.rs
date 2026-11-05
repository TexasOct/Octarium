//! Backend ownership inside the daemon process.
//!
//! The daemon is the process that owns Pi execution, retentions and host state.
//! A client connects to it; it does not open the backend itself. Construction
//! uses the same public composition the desktop used in-process, so no store
//! format changes when the owner moves.
use std::{
    num::NonZeroUsize,
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use minipi_api::Capabilities as ApiCapabilities;
use minipi_backend::app::{
    LocalBackendOwner, OwnerShutdownPoll, StartupConfig, desktop_capabilities,
};
use minipi_protocol::{BackendInfo, Capabilities, Epoch, LifetimePolicy};
use minipi_store::persistence::{DraftStore, UiMetadataStore};

/// Workspaces a daemon admits at once; the owner does the admission.
const WORKSPACE_CAPACITY: usize = 64;

/// How long a terminating daemon lets the backend drain.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(10);

/// The backend this process owns.
pub struct Host {
    /// Kept alive for the whole process: it owns storage, workers and reuse.
    owner: LocalBackendOwner,
    info: BackendInfo,
}

impl Host {
    /// Open the persisted store and the backend that owns it.
    pub fn open(config: StartupConfig, epoch: Epoch) -> Result<Self> {
        let metadata = UiMetadataStore::new(&config.metadata_path);
        let drafts = DraftStore::for_metadata_path(&config.metadata_path);
        let capacity = NonZeroUsize::new(WORKSPACE_CAPACITY).expect("non-zero workspace capacity");
        let owner = LocalBackendOwner::open(
            &metadata,
            &drafts,
            config.session_root_override,
            minipi_builtin_agents::dependencies(),
            capacity,
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
        let info = BackendInfo {
            backend_id: owner.backend_id().as_str().to_owned(),
            epoch,
            capabilities: wire_capabilities(&desktop_capabilities()),
        };
        Ok(Self { owner, info })
    }

    /// What a client is told about this backend.
    pub fn info(&self) -> &BackendInfo {
        &self.info
    }

    /// Stop owning the backend: drain accepted work, then release storage.
    ///
    /// Termination is the daemon's decision, so it never leaves sessions
    /// mid-write: the owner gets its full deadline before the process exits.
    pub fn shutdown(&mut self) -> Result<()> {
        self.owner
            .begin_shutdown(SHUTDOWN_TIMEOUT)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        loop {
            match self.owner.poll_shutdown() {
                Ok(OwnerShutdownPoll::Complete) => return Ok(()),
                Ok(OwnerShutdownPoll::Pending) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                Ok(OwnerShutdownPoll::Pending) => {
                    anyhow::bail!("the backend did not finish draining within its deadline");
                }
                Ok(OwnerShutdownPoll::Failed(error)) => {
                    anyhow::bail!("backend shutdown failed: {error}");
                }
                Err(error) => return Err(anyhow::anyhow!("{error}")),
            }
        }
    }
}

fn wire_capabilities(capabilities: &ApiCapabilities) -> Capabilities {
    let capacity = |value: NonZeroUsize| u32::try_from(value.get()).unwrap_or(u32::MAX);
    Capabilities {
        sessions: capabilities.sessions,
        settings: capabilities.settings,
        extensions: capabilities.extensions,
        files: capabilities.files,
        file_save: capabilities.file_save,
        workspace_registry: capabilities.workspace_registry,
        request_capacity: capacity(capabilities.request_capacity),
        subscription_capacity: capacity(capabilities.subscription_capacity),
        lifetime: LifetimePolicy {
            idle_grace_ms: millis(capabilities.lifetime.idle_grace),
            stop_timeout_ms: millis(capabilities.lifetime.stop_timeout),
            settings_deadline_ms: millis(capabilities.lifetime.settings_deadline),
            persistence_coalescing_ms: millis(capabilities.lifetime.persistence_coalescing),
            finalization_deadline_ms: millis(capabilities.lifetime.finalization_deadline),
        },
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}
