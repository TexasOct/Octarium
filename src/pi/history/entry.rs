use serde_json::Value;

use crate::pi::protocol::normalize_message;

pub use crate::domain::session::history::{
    EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind,
};

pub fn decode_history_batch(data: Value) -> HistoryBatch {
    let leaf_id = string_field(&data, "leafId");
    let entries = data
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .cloned()
        .map(decode_session_entry)
        .collect();

    HistoryBatch { entries, leaf_id }
}

fn decode_session_entry(raw: Value) -> SessionEntry {
    let entry_type = string_field(&raw, "type");
    let meta = EntryMeta {
        id: string_field(&raw, "id"),
        parent_id: string_field(&raw, "parentId"),
        timestamp: string_field(&raw, "timestamp"),
        raw: raw.clone(),
    };

    let kind = match entry_type.as_deref() {
        Some("message") => SessionEntryKind::Message(normalize_message(
            raw.get("message").cloned().unwrap_or(Value::Null),
        )),
        Some("model_change") => SessionEntryKind::ModelChange {
            provider: string_field(&raw, "provider"),
            model_id: string_field(&raw, "modelId"),
        },
        Some("thinking_level_change") => SessionEntryKind::ThinkingLevelChange {
            level: string_field(&raw, "thinkingLevel"),
        },
        Some("usage") => SessionEntryKind::Usage,
        Some("custom") => SessionEntryKind::CustomState {
            custom_type: string_field(&raw, "customType"),
        },
        Some("custom_message") => {
            SessionEntryKind::CustomMessage(normalize_message(with_role(raw.clone(), "custom")))
        }
        Some("label") => SessionEntryKind::Label,
        Some("session_info") if raw.get("name").is_none_or(|v| v.is_null() || v.is_string()) => {
            SessionEntryKind::SessionInfo {
                name: string_field(&raw, "name"),
            }
        }
        Some("session_info") => SessionEntryKind::CustomState {
            custom_type: Some("session_info".into()),
        },
        Some("branch_summary") => SessionEntryKind::BranchSummary(normalize_message(with_role(
            raw.clone(),
            "branchSummary",
        ))),
        Some("compaction") => SessionEntryKind::Compaction(normalize_message(with_role(
            raw.clone(),
            "compactionSummary",
        ))),
        Some("session") => SessionEntryKind::SessionHeader,
        _ => SessionEntryKind::Unknown { entry_type },
    };

    SessionEntry { meta, kind }
}

fn with_role(mut value: Value, role: &str) -> Value {
    if let Value::Object(fields) = &mut value {
        fields.insert("role".into(), Value::String(role.into()));
    }
    value
}

fn string_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pi::protocol::{MessageRole, MessageVisibility};
    use serde_json::json;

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
