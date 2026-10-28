use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

use serde_json::Value;

use super::message::NormalizedMessage;

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryBatch {
    pub entries: Vec<SessionEntry>,
    pub leaf_id: Option<String>,
}

/// Shared original entry bytes and identity; snapshots never duplicate its JSON tree.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryMeta(Arc<EntryMetadata>);

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct EntryMetadata {
    pub id: Option<String>,
    pub parent_id: Option<String>,
    pub timestamp: Option<String>,
    pub raw: Value,
}

impl EntryMeta {
    pub fn new(
        id: Option<String>,
        parent_id: Option<String>,
        timestamp: Option<String>,
        raw: Value,
    ) -> Self {
        Self(Arc::new(EntryMetadata {
            id,
            parent_id,
            timestamp,
            raw,
        }))
    }
}

impl Deref for EntryMeta {
    type Target = EntryMetadata;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for EntryMeta {
    fn deref_mut(&mut self) -> &mut Self::Target {
        Arc::make_mut(&mut self.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionEntry {
    pub meta: EntryMeta,
    pub kind: SessionEntryKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionEntryKind {
    Message(NormalizedMessage),
    ModelChange {
        provider: Option<String>,
        model_id: Option<String>,
    },
    ThinkingLevelChange {
        level: Option<String>,
    },
    Usage,
    /// Source-owned model-context metadata; does not alter transcript history.
    ContextMetadata,
    CustomState {
        custom_type: Option<String>,
    },
    CustomMessage(NormalizedMessage),
    Label,
    SessionInfo {
        name: Option<String>,
    },
    BranchSummary(NormalizedMessage),
    Compaction(NormalizedMessage),
    SessionHeader,
    Unknown {
        entry_type: Option<String>,
    },
}
