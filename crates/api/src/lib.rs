//! Transport-independent local service contracts. No Pi envelopes or UI entities.
pub mod backend;
pub mod capabilities;
pub mod commands;
pub mod error;
pub mod events;
pub mod files;
pub mod git;
pub mod history_preview;
pub mod identity;
pub mod queries;
pub mod requests;
mod session_close;
pub mod snapshots;
pub mod terminal_agents;

pub use backend::{Backend, BackendHandle};
pub use capabilities::{Capabilities, LocalLifetimePolicy};
pub use commands::{
    Command, CommandResult, QueueControlKind, QueueControlReceipt, QueueRecoveryKey,
    QueueRecoverySnapshot, QueuedText,
};
pub use error::{BackendError, ErrorCode};
pub use events::{Subscription, SubscriptionPoll, Wake};
pub use identity::{BackendId, FileKey, RequestId, ServiceId, SessionKey, WorkspaceKey};
pub use queries::{Query, QueryResult};
pub use requests::{Cancellation, RequestHandle, RequestPoll};
pub use session_close::SessionCloseOwner;
pub use snapshots::{BackendSnapshot, SnapshotSubscription};
