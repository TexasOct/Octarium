//! Desktop implements these boundaries with its original owner and writer.
//! Associated types keep acquisition/admission and pending operations intact.

use std::time::Instant;

use octarium_api::{BackendError, BackendHandle, WorkspaceKey};

pub enum Poll<T> {
    Pending,
    Ready(T),
    Failed(BackendError),
}

/// Application-lifetime workspace authority. Selection never retires a scope.
pub trait WorkspacePort {
    type AcquireToken: Clone;
    type AdmissionToken;
    type Binding;

    fn acquire_workspace(
        &mut self,
        workspace: WorkspaceKey,
    ) -> Result<Self::AcquireToken, BackendError>;
    fn poll_workspace(
        &mut self,
        token: &Self::AcquireToken,
    ) -> Result<Poll<(Self::Binding, BackendHandle)>, BackendError>;
    fn workspace_tokens(&self) -> Vec<Self::AcquireToken>;
    fn hold_shutdown_admission(
        &mut self,
        deadline: Instant,
    ) -> Result<Self::AdmissionToken, BackendError>;
    fn cancel_shutdown_admission(&mut self, token: &Self::AdmissionToken) -> bool;
    fn begin_workspace_retirement(
        &mut self,
        token: &Self::AcquireToken,
        deadline: Instant,
    ) -> Result<(), BackendError>;
    fn poll_workspace_retirement(
        &mut self,
        token: &Self::AcquireToken,
    ) -> Result<Poll<()>, BackendError>;
    fn begin_shutdown_until(&mut self, deadline: Instant) -> Result<(), BackendError>;
    fn poll_shutdown(&mut self) -> Result<Poll<()>, BackendError>;
    fn shutdown_workers_pending(&self) -> bool;
}

/// Startup executes outside the foreground and returns the original resources.
pub trait StartupPort: Send + 'static {
    type Resources: Send + 'static;
    fn resolve(self, request_id: u64) -> Self::Resources;
    fn into_future(
        self,
        request_id: u64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Self::Resources> + Send>>
    where
        Self: Sized,
    {
        Box::pin(async move { self.resolve(request_id) })
    }
}

/// Consuming one-shot recovery input retained by Desktop after an owner-open
/// failure. Desktop checks the actual repaired adopted pair and reruns its
/// original resolver off the foreground thread. Every outcome returns the
/// supplied original resources, with repaired owner data adopted when valid.
/// The application retains its original request-identity publication checks.
pub trait StartupRecovery: Send + 'static {
    type Resources: Send + 'static;
    fn resolve_repaired(self, resources: Self::Resources) -> Self::Resources;
}

/// Startup publication preserves request identity and original owner resources.
/// `metadata` is the validated UI projection, never a second metadata authority.
pub struct StartupResources<M, P: WorkspacePort, W, D> {
    pub request_id: u64,
    pub metadata: M,
    /// Activation or owner construction can fail while legacy UI restore succeeds.
    /// In that case writer/drafts/metadata remain usable and selected is None.
    pub owner: Option<P>,
    pub writer: W,
    pub drafts: D,
    pub selected: Option<StartupScope<P::AcquireToken, P::Binding>>,
    pub workspace_error: Option<String>,
    pub backend_error: Option<String>,
}

pub struct StartupScope<T, B> {
    pub workspace: WorkspaceKey,
    pub token: T,
    pub binding: B,
    pub handle: BackendHandle,
    pub workspace_root: std::path::PathBuf,
    /// Local legacy adapters may expose their storage root. Daemon clients
    /// deliberately have no filesystem authority over backend session storage.
    pub session_root: Option<std::path::PathBuf>,
}

/// Consuming finalization transfers the sole writer; deadlines are absolute.
pub trait ClientWriterPort {
    type Snapshot;
    type Event;
    type Finalization;
    fn schedule(&mut self, state: Self::Snapshot) -> Result<u64, String>;
    fn drain_events(&mut self) -> Vec<Self::Event>;
    fn begin_finalization(self, deadline: Instant) -> Self::Finalization;
}
