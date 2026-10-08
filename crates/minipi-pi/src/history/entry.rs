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
mod tests {
    use super::*;
    use crate::pi::protocol::{MessageRole, MessageVisibility};
    use serde_json::json;

    #[test]
    fn tolerant_history_fields_preserve_raw_and_session_info_policy() {
        let records = vec![
            json!({"type":"model_change","id":7,"parentId":false,"timestamp":[],"provider":{},"modelId":null}),
            json!({"type":"thinking_level_change","thinkingLevel":3}),
            json!({"type":"session_info","name":false}),
            json!({"type":"session_info","name":null}),
            json!({"type":4,"payload":[1]}),
            json!({"type":"future","payload":{"keep":true}}),
            json!(["nonobject"]),
            json!({"type":"message","message":false}),
        ];
        let batch = decode_history_batch(json!({"entries":records,"leafId":42}));
        assert_eq!(batch.leaf_id, None);
        assert_eq!(batch.entries.len(), records.len());
        for (entry, raw) in batch.entries.iter().zip(&records) {
            assert_eq!(&entry.meta.raw, raw);
            assert_eq!(entry.meta.id, None);
            assert_eq!(entry.meta.parent_id, None);
            assert_eq!(entry.meta.timestamp, None);
        }
        assert!(matches!(
            &batch.entries[0].kind,
            SessionEntryKind::ModelChange {
                provider: None,
                model_id: None
            }
        ));
        assert!(matches!(
            &batch.entries[1].kind,
            SessionEntryKind::ThinkingLevelChange { level: None }
        ));
        assert!(
            matches!(&batch.entries[2].kind, SessionEntryKind::CustomState { custom_type: Some(kind) } if kind == "session_info")
        );
        assert!(matches!(
            &batch.entries[3].kind,
            SessionEntryKind::SessionInfo { name: None }
        ));
        assert!(matches!(
            &batch.entries[4].kind,
            SessionEntryKind::Unknown { entry_type: None }
        ));
        assert!(
            matches!(&batch.entries[7].kind, SessionEntryKind::Message(message) if message.raw == json!(false))
        );
        for raw in [
            Value::Null,
            json!([]),
            json!([[{"type":"usage"}], "sequence-leaf"]),
            json!(false),
            json!({"entries":{},"leafId":false}),
        ] {
            let batch = decode_history_batch(raw);
            assert!(batch.entries.is_empty());
            assert_eq!(batch.leaf_id, None);
        }
        let raw = json!(["usage", "sequence-id", "sequence-parent", "sequence-time"]);
        let entry = decode_session_entry(raw.clone());
        assert_eq!(entry.meta.raw, raw);
        assert_eq!(entry.meta.id, None);
        assert_eq!(entry.meta.parent_id, None);
        assert_eq!(entry.meta.timestamp, None);
        assert!(matches!(
            entry.kind,
            SessionEntryKind::Unknown { entry_type: None }
        ));
    }

    #[test]
    fn realistic_history_batch_decodes_known_and_future_entries() {
        let batch = decode_history_batch(json!({
            "leafId":"future-1",
            "entries":[
                {"type":"message","id":"system-1","parentId":null,"timestamp":"2025-01-01T00:00:00Z","message":{"role":"system","content":"prompt"}},
                {"type":"message","id":"user-1","parentId":"system-1","timestamp":"2025-01-01T00:00:01Z","message":{"role":"user","content":"hello"}},
                {"type":"message","id":"assistant-1","message":{"role":"assistant","content":[{"type":"text","text":"hi"}]}},
                {"type":"model_change","id":"model-1","provider":"openai","modelId":"gpt-4o"},
                {"type":"thinking_level_change","id":"thinking-1","thinkingLevel":"high"},
                {"type":"usage","id":"usage-1","kind":"cache_warm"},
                {"type":"custom","id":"state-1","customType":"extension-state","data":{"value":1}},
                {"type":"custom_message","id":"hidden-1","customType":"hidden-context","content":"secret","display":false},
                {"type":"custom_message","id":"visible-1","customType":"notice","content":"visible","display":true},
                {"type":"label","id":"label-1","targetId":"user-1","label":"checkpoint"},
                {"type":"session_info","id":"info-1","name":"Named session"},
                {"type":"branch_summary","id":"branch-1","summary":"branch summary"},
                {"type":"compaction","id":"compact-1","summary":"compact summary"},
                {"type":"future_entry","id":"future-1","payload":{"answer":42}}
            ]
        }));

        assert_eq!(batch.leaf_id.as_deref(), Some("future-1"));
        assert_eq!(batch.entries.len(), 14);
        assert_eq!(batch.entries[0].meta.id.as_deref(), Some("system-1"));
        assert_eq!(batch.entries[0].meta.parent_id, None);
        assert!(matches!(
            &batch.entries[0].kind,
            SessionEntryKind::Message(message)
                if message.role == MessageRole::System
                    && message.visibility == MessageVisibility::Hidden
        ));
        assert!(matches!(
            &batch.entries[7].kind,
            SessionEntryKind::CustomMessage(message)
                if message.visibility == MessageVisibility::Hidden
        ));
        assert!(matches!(
            &batch.entries[8].kind,
            SessionEntryKind::CustomMessage(message)
                if message.visibility == MessageVisibility::Visible
                    && message.custom_type.as_deref() == Some("notice")
        ));
        assert!(matches!(
            &batch.entries[13].kind,
            SessionEntryKind::Unknown { entry_type: Some(kind) } if kind == "future_entry"
        ));
    }

    #[test]
    fn malformed_entry_does_not_block_later_entries() {
        let batch = decode_history_batch(json!({
            "leafId":"user-2",
            "entries":[null,{"type":"future","id":"future-1"},{"type":"message","id":"user-2","message":{"role":"user","content":"later"}}]
        }));

        assert!(matches!(
            batch.entries[0].kind,
            SessionEntryKind::Unknown { entry_type: None }
        ));
        assert!(matches!(
            batch.entries[2].kind,
            SessionEntryKind::Message(_)
        ));
    }
}
