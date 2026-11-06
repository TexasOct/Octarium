use octarium_domain::session::history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind};
use serde_json::Value;

use super::wire::{EntryFieldsWire, HistoryBatchWire, HistoryEntryWire, KnownHistoryEntryWire};
use crate::pi::protocol::normalize_message;

/// Child identity must survive the compatibility decoder unchanged. Validate
/// original native records before optional-string coercion can erase a corrupt
/// type, ID or parent. Full captured files share these rules, not wire-tail caps.
pub(crate) fn validate_child_history_records(
    entries: &[Value],
    leaf_id: Option<&str>,
) -> Result<(), String> {
    if leaf_id.is_some_and(|id| id.encode_utf16().count() > 256) {
        return Err("string exceeds protocol bound".into());
    }
    let mut ids = std::collections::HashSet::new();
    for entry in entries {
        let kind = entry
            .get("type")
            .and_then(Value::as_str)
            .filter(|kind| !kind.is_empty() && kind.len() <= 256)
            .ok_or("invalid child history entry type")?;
        if kind == "session" {
            continue;
        }
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .ok_or("missing original child entry ID")?;
        match entry.get("parentId") {
            Some(Value::Null) => {}
            Some(Value::String(id)) if !id.is_empty() && id.len() <= 256 => {}
            _ => return Err("invalid child parent ID".into()),
        }
        if !ids.insert(id) {
            return Err("duplicate child entry ID".into());
        }
    }
    Ok(())
}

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
        usage: None,
        hooks: vec![],
        hook_retention: None,
    }
}

pub(crate) fn decode_session_entry(raw: Value) -> SessionEntry {
    let fields: EntryFieldsWire = if raw.is_object() {
        serde_json::from_value(raw.clone()).unwrap_or_default()
    } else {
        EntryFieldsWire::default()
    };
    let wire: HistoryEntryWire = serde_json::from_value(raw.clone()).expect("raw fallback");
    let meta = EntryMeta::new(fields.id, fields.parent_id, fields.timestamp, raw.clone());

    use KnownHistoryEntryWire as Known;
    let mut kind = match wire {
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
        HistoryEntryWire::Known(Known::ContextEdit {
            target_id,
            replacement,
        }) if !target_id.trim().is_empty() && replacement.is_null() => {
            // Pi context edits affect future model input, never the raw transcript.
            SessionEntryKind::ContextMetadata
        }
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
        HistoryEntryWire::Known(Known::ContextEdit { .. }) | HistoryEntryWire::Unknown(_) => {
            SessionEntryKind::Unknown {
                entry_type: fields.entry_type,
            }
        }
    };

    // Only these native saved wrappers may reconcile semantically with their
    // differently enveloped live message. Ordinary `message` entries remain
    // exact-source-only even if their payload has a convincing native type tag.
    if let SessionEntryKind::CustomMessage(message)
    | SessionEntryKind::BranchSummary(message)
    | SessionEntryKind::Compaction(message) = &mut kind
    {
        message.history_reconciliation =
            crate::domain::session::message::HistoryReconciliation::NormalizedContent;
    }

    // Assign stable correspondence before sharing this immutable message into
    // snapshots/provisional entries; projection should not clone its JSON tree.
    if let SessionEntryKind::Message(message)
    | SessionEntryKind::CustomMessage(message)
    | SessionEntryKind::BranchSummary(message)
    | SessionEntryKind::Compaction(message) = &mut kind
    {
        message.source_entry_id = meta.id.clone();
    }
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
