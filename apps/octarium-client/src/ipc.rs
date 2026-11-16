//! UI-independent daemon connection and typed backend adapters.
//!
//! Blocking calls belong on the caller's background executor; workspace tokens
//! and cancellation admission remain memory-only. This module never opens a
//! backend store or constructs an agent runtime.
pub(crate) mod backend;
mod control;
mod dial;
mod files;
#[cfg(test)]
pub(crate) mod fixtures;
mod git;
mod pty;
mod remote;
mod workspace;

pub use backend::{RemoteBackend, RemoteWorkspace};
pub use control::{ClientControl, LocalDaemon, PermissionLease};
pub use dial::{
    connection::{Connection, ConnectionError},
    connector::{default_socket_path, managed_profile_from_environment},
};
pub use files::RemoteFiles;
pub use git::{GitCancellation, RemoteGit, RemoteGitOperation, RemoteGitResult};
pub use pty::{PtyOpener, PtyOutput, PtySize, PtyStatus, RemotePty};
pub use remote::{
    CALL_TIMEOUT, Invalidation, InvalidationReason, LinkHealth, LinkHealthSnapshot,
    MAX_SUBSCRIPTION_EVENTS, RemoteClient, RemoteError, RemoteSubscription, SubscriptionFrame,
    hello, hello_for_socket,
};
pub use workspace::{
    OwnerAdmissionToken, OwnerShutdownPoll, WorkspaceAcquirePoll, WorkspaceAcquireToken,
    WorkspaceBinding, WorkspaceClient,
};
