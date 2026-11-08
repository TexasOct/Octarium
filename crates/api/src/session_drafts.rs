//! Client-local composer persistence. Never sent to Backend or a wire peer.
use octarium_domain::ConversationDrafts;

use crate::{BackendError, QueueRecoveryKey, RequestHandle, SessionKey};

/// One atomic draft document. Import receipts survive clearing/sending payloads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionDraft {
    revision: u64,
    drafts: ConversationDrafts,
    imported: Vec<QueueRecoveryKey>,
}

impl SessionDraft {
    pub fn new(revision: u64, drafts: ConversationDrafts, imported: Vec<QueueRecoveryKey>) -> Self {
        Self {
            revision,
            drafts,
            imported,
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn drafts(&self) -> &ConversationDrafts {
        &self.drafts
    }
    pub fn imported(&self) -> &[QueueRecoveryKey] {
        &self.imported
    }
}

/// Injected by the client shell, not obtained from the execution Backend.
/// Admission, polling and observer drop must not perform or wait for disk IO.
/// Accepted writes outlive observers. Implementations serialize revision-fenced
/// payload+receipt replacement and retain receipts when payloads are cleared.
pub trait SessionDraftPersistence: Send + Sync {
    fn load(&self, key: SessionKey) -> Result<RequestHandle<SessionDraft>, BackendError>;
    fn commit(
        &self,
        key: SessionKey,
        expected_revision: u64,
        drafts: ConversationDrafts,
        imported: Vec<QueueRecoveryKey>,
    ) -> Result<RequestHandle<SessionDraft>, BackendError>;
}
