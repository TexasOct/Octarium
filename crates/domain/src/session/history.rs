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
    /// Absolute non-transcript metadata; absence is not a usage-clear observation.
    pub usage: Option<super::usage::UsageSnapshot>,
    /// Read-only lifecycle observations, not native transcript entries/cursors.
    /// An empty set does not erase newer live observations.
    pub hooks: Vec<super::hook::HookObservation>,
    pub hook_retention: Option<super::hook::HookRetention>,
}

impl HistoryBatch {
    /// Select exact active ancestry, rejecting duplicate IDs and cycles. An
    /// omitted ancestor ends a bounded prefix; an unknown leaf selects no rows.
    pub fn child_ancestry(&self) -> Result<Self, String> {
        let mut entries = std::collections::HashMap::new();
        for entry in &self.entries {
            if matches!(entry.kind, SessionEntryKind::SessionHeader) {
                continue;
            }
            let id = entry
                .meta
                .id
                .as_ref()
                .filter(|id| !id.is_empty())
                .ok_or("missing child entry ID")?;
            if entries.insert(id, entry).is_some() {
                return Err("duplicate child entry ID".into());
            }
        }
        let mut selected = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut current = self.leaf_id.as_ref();
        while let Some(id) = current {
            if !visited.insert(id) {
                return Err("child ancestry cycle".into());
            }
            let Some(entry) = entries.get(id) else {
                break;
            };
            selected.push((*entry).clone());
            current = entry.meta.parent_id.as_ref();
        }
        selected.reverse();
        Ok(Self {
            entries: selected,
            leaf_id: self.leaf_id.clone(),
            usage: self.usage.clone(),
            hooks: self.hooks.clone(),
            hook_retention: self.hook_retention.clone(),
        })
    }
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
    /// Completed native compaction with no exposed summary. Not a chat message.
    CompactionMarker,
    SessionHeader,
    Unknown {
        entry_type: Option<String>,
    },
}
