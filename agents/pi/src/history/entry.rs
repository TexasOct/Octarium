use octarium_domain::session::history::{
    EntryMeta, HistoryBatch, HistoryRaw, SessionEntry, SessionEntryKind,
};
use serde::Deserialize as _;
use serde_json::Value;

use super::wire::{EntryFieldsWire, HistoryBatchWire, KnownHistoryEntryWire};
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
        if let Some(identity) = saved_record_identity(entry)?
            && !ids.insert(identity.id)
        {
            return Err("duplicate child entry ID".into());
        }
    }
    Ok(())
}

pub(crate) struct SavedRecordIdentity<'a> {
    pub id: &'a str,
    pub parent: Option<&'a str>,
}

/// Exact source ID and parent before decoding can coerce either field. A
/// session header has no entry identity; callers decide where it is allowed.
pub(crate) fn saved_record_identity(
    entry: &Value,
) -> Result<Option<SavedRecordIdentity<'_>>, &'static str> {
    let bounded = |s: &str| !s.is_empty() && s.len() <= 256;
    let kind = entry
        .get("type")
        .and_then(Value::as_str)
        .filter(|s| bounded(s))
        .ok_or("invalid child history entry type")?;
    if kind == "session" {
        return Ok(None);
    }
    let id = entry
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| bounded(s))
        .ok_or("missing original child entry ID")?;
    let parent = match entry.get("parentId") {
        Some(Value::Null) => None,
        Some(Value::String(id)) if bounded(id) => Some(id.as_str()),
        _ => return Err("invalid child parent ID"),
    };
    Ok(Some(SavedRecordIdentity { id, parent }))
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
    if raw.get("type").and_then(Value::as_str) == Some("custom") {
        let field = |name| raw.get(name).and_then(Value::as_str).map(str::to_owned);
        let (id, parent, timestamp, custom_type) = (
            field("id"),
            field("parentId"),
            field("timestamp"),
            field("customType"),
        );
        return SessionEntry {
            meta: EntryMeta::new(id, parent, timestamp, HistoryRaw::compact(raw)),
            kind: SessionEntryKind::CustomState { custom_type },
        };
    }
    let fields = if raw.is_object() {
        EntryFieldsWire::deserialize(&raw).unwrap_or_default()
    } else {
        EntryFieldsWire::default()
    };
    // Require a native string tag; the typed decoder may accept numeric enum
    // discriminants. Borrow for decoding so metadata can own the original tree.
    let known = fields
        .entry_type
        .as_ref()
        .and_then(|_| KnownHistoryEntryWire::deserialize(&raw).ok());

    use KnownHistoryEntryWire as Known;
    let mut kind = match known {
        Some(Known::Message { message }) => SessionEntryKind::Message(normalize_message(message)),
        Some(Known::ModelChange { provider, model_id }) => {
            SessionEntryKind::ModelChange { provider, model_id }
        }
        Some(Known::ThinkingLevelChange { level }) => {
            SessionEntryKind::ThinkingLevelChange { level }
        }
        Some(Known::Usage) => SessionEntryKind::Usage,
        Some(Known::ContextEdit {
            target_id,
            replacement,
        }) if !target_id.trim().is_empty() && replacement.is_null() => {
            // Pi context edits affect future model input, never the raw transcript.
            SessionEntryKind::ContextMetadata
        }
        Some(Known::Custom { custom_type }) => SessionEntryKind::CustomState { custom_type },
        Some(Known::CustomMessage) => {
            SessionEntryKind::CustomMessage(normalize_message(with_role(raw.clone(), "custom")))
        }
        Some(Known::Label) => SessionEntryKind::Label,
        Some(Known::SessionInfo { name }) if name.is_null() || name.is_string() => {
            SessionEntryKind::SessionInfo {
                name: name.as_str().map(str::to_owned),
            }
        }
        Some(Known::SessionInfo { .. }) => SessionEntryKind::CustomState {
            custom_type: Some("session_info".into()),
        },
        Some(Known::BranchSummary) => SessionEntryKind::BranchSummary(normalize_message(
            with_role(raw.clone(), "branchSummary"),
        )),
        Some(Known::Compaction) => SessionEntryKind::Compaction(normalize_message(with_role(
            raw.clone(),
            "compactionSummary",
        ))),
        Some(Known::Session) => SessionEntryKind::SessionHeader,
        Some(Known::ContextEdit { .. }) | None => SessionEntryKind::Unknown {
            entry_type: fields.entry_type,
        },
    };
    let meta = EntryMeta::new(
        fields.id,
        fields.parent_id,
        fields.timestamp,
        HistoryRaw::compact(raw),
    );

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
