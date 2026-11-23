use std::{
    borrow::Cow,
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

/// Original JSON value, shared by the metadata and hidden-history projection.
#[derive(Clone, Debug)]
pub struct HistoryRaw(Option<Arc<RawStorage>>);

#[derive(Debug)]
enum RawStorage {
    Value(Value),
    Json(Box<str>),
}

impl HistoryRaw {
    /// Pack large opaque records without changing the parsed JSON value. Fall
    /// back if the configured JSON parser cannot round-trip an exact number.
    pub fn compact(value: Value) -> Self {
        fn exact(a: &Value, b: &Value) -> bool {
            match (a, b) {
                (Value::Number(a), Value::Number(b)) if a.is_f64() && b.is_f64() => {
                    a.as_f64().map(f64::to_bits) == b.as_f64().map(f64::to_bits)
                }
                (Value::Object(a), Value::Object(b)) => {
                    a.len() == b.len()
                        && a.iter()
                            .all(|(k, v)| b.get(k).is_some_and(|other| exact(v, other)))
                }
                (Value::Array(a), Value::Array(b)) => {
                    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| exact(a, b))
                }
                _ => a == b,
            }
        }
        if let Ok(encoded) = serde_json::to_string(&value)
            && encoded.len() >= 4096
            && serde_json::from_str(&encoded).is_ok_and(|decoded| exact(&decoded, &value))
        {
            return Self(Some(Arc::new(RawStorage::Json(encoded.into_boxed_str()))));
        }
        value.into()
    }

    pub fn value(&self) -> Cow<'_, Value> {
        match self.0.as_deref() {
            None => Cow::Borrowed(&Value::Null),
            Some(RawStorage::Value(value)) => Cow::Borrowed(value),
            Some(RawStorage::Json(json)) => {
                Cow::Owned(serde_json::from_str(json).expect("verified history JSON"))
            }
        }
    }

    pub fn value_mut(&mut self) -> &mut Value {
        if !matches!(
            self.0.as_mut().and_then(Arc::get_mut),
            Some(RawStorage::Value(_))
        ) {
            self.0 = Some(Arc::new(RawStorage::Value(self.value().into_owned())));
        }
        let Some(RawStorage::Value(value)) = self.0.as_mut().and_then(Arc::get_mut) else {
            unreachable!("exclusive history JSON")
        };
        value
    }

    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl From<Value> for HistoryRaw {
    fn from(value: Value) -> Self {
        Self((!value.is_null()).then(|| Arc::new(RawStorage::Value(value))))
    }
}

impl PartialEq for HistoryRaw {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
            || matches!((self.0.as_deref(), other.0.as_deref()),
                (Some(RawStorage::Json(a)), Some(RawStorage::Json(b))) if a == b)
            || self.value() == other.value()
    }
}

impl PartialEq<Value> for HistoryRaw {
    fn eq(&self, other: &Value) -> bool {
        self.value().as_ref() == other
    }
}

impl serde::Serialize for HistoryRaw {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.value().as_ref().serialize(serializer)
    }
}

/// Shared original entry bytes and identity; snapshots never duplicate its JSON tree.
#[derive(Clone, Debug)]
pub struct EntryMeta(Arc<EntryMetadata>);

impl PartialEq for EntryMeta {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

/// Proven classification of a native entry relative to the chat transcript.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CanonicalEntryKind {
    /// The producer type was not recognized, so branch completeness is unproven.
    #[default]
    Unknown,
    /// A native transcript message that belongs on the canonical branch.
    Message,
    /// A known non-message entry that cannot contribute a message ID.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct EntryMetadata {
    pub id: Option<String>,
    pub parent_id: Option<String>,
    pub timestamp: Option<String>,
    pub raw: HistoryRaw,
    /// Confirmed only when a typed entry kind was applied; appended observations
    /// remain [`CanonicalEntryKind::Unknown`] until reconciled.
    pub canonical_kind: CanonicalEntryKind,
}

impl EntryMeta {
    pub fn new(
        id: Option<String>,
        parent_id: Option<String>,
        timestamp: Option<String>,
        raw: impl Into<HistoryRaw>,
    ) -> Self {
        Self(Arc::new(EntryMetadata {
            id,
            parent_id,
            timestamp,
            raw: raw.into(),
            canonical_kind: CanonicalEntryKind::Unknown,
        }))
    }

    /// Metadata-only row for an observer window that deliberately drops raw content.
    pub fn without_raw(
        id: Option<String>,
        parent_id: Option<String>,
        timestamp: Option<String>,
    ) -> Self {
        Self::new(id, parent_id, timestamp, Value::Null)
    }
}

impl EntryMeta {
    /// Compare source-owned metadata, ignoring the derived canonical class.
    ///
    /// Unconfirmed observations are retained before classification; a later
    /// confirmed row with the same source metadata is the same observation.
    pub(crate) fn same_source(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.id == other.id
                && self.parent_id == other.parent_id
                && self.timestamp == other.timestamp
                && self.raw == other.raw)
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

impl SessionEntry {
    /// Compare a pending observation with confirmation evidence without
    /// treating the derived canonical class as a source conflict.
    pub(crate) fn same_unclassified(&self, other: &Self) -> bool {
        self.meta.same_source(&other.meta) && self.kind == other.kind
    }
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

impl SessionEntryKind {
    pub(crate) fn canonical_kind(&self) -> CanonicalEntryKind {
        match self {
            Self::Message(_) | Self::CustomMessage(_) | Self::BranchSummary(_) => {
                CanonicalEntryKind::Message
            }
            Self::ModelChange { .. }
            | Self::ThinkingLevelChange { .. }
            | Self::Usage
            | Self::ContextMetadata
            | Self::CustomState { .. }
            | Self::Label
            | Self::SessionInfo { .. }
            | Self::Compaction(_)
            | Self::CompactionMarker
            | Self::SessionHeader => CanonicalEntryKind::Other,
            Self::Unknown { .. } => CanonicalEntryKind::Unknown,
        }
    }
}
