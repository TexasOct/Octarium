use serde_json::Value;

use super::message::NormalizedMessage;

#[derive(Clone, Debug, PartialEq)]
pub struct HistoryBatch {
    pub entries: Vec<SessionEntry>,
    pub leaf_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntryMeta {
    pub id: Option<String>,
    pub parent_id: Option<String>,
    pub timestamp: Option<String>,
    pub raw: Value,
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
