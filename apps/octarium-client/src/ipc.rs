//! UI-independent daemon connection and typed backend adapters.
//!
//! Blocking calls belong on the caller's background executor; workspace tokens
//! and cancellation admission remain memory-only. This module never opens a
//! backend store or constructs an agent runtime.
pub(crate) mod backend;
mod connection;
mod control;
mod daemon_discovery;
mod files;
mod git;
mod managed;
#[cfg(feature = "nsh")]
pub(crate) mod preferences;
mod pty;
mod remote;
mod workspace_client;

pub use backend::{RemoteBackend, RemoteWorkspace};
pub use connection::{Connection, ConnectionError};
pub use control::{ClientControl, LocalDaemon, PermissionLease};
pub use daemon_discovery::default_socket_path;
pub use files::RemoteFiles;
pub use git::{GitCancellation, RemoteGit, RemoteGitOperation, RemoteGitResult};
pub use managed::managed_profile_from_environment;
pub use pty::{PtyOpener, PtyOutput, PtySize, PtyStatus, RemotePty};
pub use remote::{
    CALL_TIMEOUT, Invalidation, InvalidationReason, MAX_SUBSCRIPTION_EVENTS, RemoteClient,
    RemoteError, RemoteSubscription, SubscriptionFrame, hello, hello_for_socket,
};
pub use workspace_client::{
    OwnerAdmissionToken, OwnerShutdownPoll, WorkspaceAcquirePoll, WorkspaceAcquireToken,
    WorkspaceBinding, WorkspaceClient,
};
