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
mod permission_consumer;
mod permission_decision;
pub mod queries;
mod queue_recovery;
pub mod requests;
mod session_close;
mod session_drafts;
mod session_input;
pub mod snapshots;
pub mod terminal_agents;

pub use backend::{Backend, BackendHandle};
pub use capabilities::{Capabilities, LocalLifetimePolicy};
pub use commands::{
    Command, CommandResult, QueueControlKind, QueueControlReceipt, QueueControlRecovery,
    QueueRecoveryKey, QueueRecoverySnapshot, QueuedText,
};
pub use error::{BackendError, ErrorCode};
pub use events::{Subscription, SubscriptionPoll, Wake};
pub use identity::{BackendId, FileKey, RequestId, ServiceId, SessionKey, WorkspaceKey};
pub use permission_consumer::PermissionConsumerRequest;
pub use permission_decision::PermissionDecisionOwner;
pub use queries::{Query, QueryResult};
pub use queue_recovery::{QueueRecoveryConsumer, QueueRecoveryOwner};
pub use requests::{Cancellation, RequestHandle, RequestPoll};
pub use session_close::SessionCloseOwner;
pub use session_drafts::{SessionDraft, SessionDraftPersistence};
pub use session_input::{SessionDelivery, session_delivery};
pub use snapshots::{BackendSnapshot, SnapshotSubscription};
