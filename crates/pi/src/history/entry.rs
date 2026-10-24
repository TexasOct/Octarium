use serde_json::Value;

use super::wire::{EntryFieldsWire, HistoryBatchWire, HistoryEntryWire, KnownHistoryEntryWire};
use crate::pi::protocol::normalize_message;

pub use crate::domain::session::history::{
    EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind,
};

pub fn decode_history_batch(data: Value) -> HistoryBatch {
    let batch = if data.is_object() {
        serde_json::from_value(data).unwrap_or_default()
    } else {
        HistoryBatchWire::default()
    };
    decode_history_wire(batch)
}

pub fn decode_history_wire(batch: HistoryBatchWire) -> HistoryBatch {
    HistoryBatch {
        entries: batch
            .entries
            .into_iter()
            .map(decode_session_entry)
            .collect(),
        leaf_id: batch.leaf_id,
    }
}

fn decode_session_entry(raw: Value) -> SessionEntry {
    let fields: EntryFieldsWire = if raw.is_object() {
        serde_json::from_value(raw.clone()).unwrap_or_default()
    } else {
        EntryFieldsWire::default()
    };
    let wire: HistoryEntryWire = serde_json::from_value(raw.clone()).expect("raw fallback");
    let meta = EntryMeta {
        id: fields.id,
        parent_id: fields.parent_id,
        timestamp: fields.timestamp,
        raw: raw.clone(),
    };

    use KnownHistoryEntryWire as Known;
    let kind = match wire {
        HistoryEntryWire::Known(Known::Message { message }) => {
            SessionEntryKind::Message(normalize_message(message))
        }
        HistoryEntryWire::Known(Known::ModelChange { provider, model_id }) => {
            SessionEntryKind::ModelChange { provider, model_id }
        }
        HistoryEntryWire::Known(Known::ThinkingLevelChange { level }) => {
            SessionEntryKind::ThinkingLevelChange { level }
        }
        HistoryEntryWire::Known(Known::Usage) => SessionEntryKind::Usage,
        HistoryEntryWire::Known(Known::Custom { custom_type }) => {
            SessionEntryKind::CustomState { custom_type }
        }
        HistoryEntryWire::Known(Known::CustomMessage) => {
            SessionEntryKind::CustomMessage(normalize_message(with_role(raw.clone(), "custom")))
        }
        HistoryEntryWire::Known(Known::Label) => SessionEntryKind::Label,
        HistoryEntryWire::Known(Known::SessionInfo { name })
            if name.is_null() || name.is_string() =>
        {
            SessionEntryKind::SessionInfo {
                name: name.as_str().map(str::to_owned),
            }
        }
        HistoryEntryWire::Known(Known::SessionInfo { .. }) => SessionEntryKind::CustomState {
            custom_type: Some("session_info".into()),
        },
        HistoryEntryWire::Known(Known::BranchSummary) => SessionEntryKind::BranchSummary(
            normalize_message(with_role(raw.clone(), "branchSummary")),
        ),
        HistoryEntryWire::Known(Known::Compaction) => SessionEntryKind::Compaction(
            normalize_message(with_role(raw.clone(), "compactionSummary")),
        ),
        HistoryEntryWire::Known(Known::Session) => SessionEntryKind::SessionHeader,
        HistoryEntryWire::Unknown(_) => SessionEntryKind::Unknown {
            entry_type: fields.entry_type,
        },
    };

    SessionEntry { meta, kind }
}

fn with_role(mut value: Value, role: &str) -> Value {
    if let Value::Object(fields) = &mut value {
        fields.insert("role".into(), Value::String(role.into()));
    }
    value
}

#[cfg(test)]
mod tests;
