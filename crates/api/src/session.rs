//! Session-scoped contracts: close custody, drafts, input policy and history reads.

mod close;
mod drafts;
pub mod history_page;
pub mod history_preview;
pub mod history_retention;
mod input;
mod queue_recovery;
mod reading;

pub use close::SessionCloseOwner;
pub use drafts::{SessionDraft, SessionDraftPersistence};
pub use history_page::SessionHistoryPage;
pub use history_preview::{
    RecordedHistorySelection, SessionHistoryPreview, SessionHistoryPreviewSource,
};
pub use history_retention::{HISTORY_RETENTION, HistoryRetention};
pub use input::{SessionDelivery, session_delivery};
pub use queue_recovery::{QueueRecoveryConsumer, QueueRecoveryOwner};
pub use reading::{
    MAX_ENTRY_ID_UTF16, MessageKey, SessionReadState, UnreadCount, is_valid_entry_id,
};
