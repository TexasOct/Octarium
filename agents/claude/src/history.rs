//! Native transcript decoding. One JSONL line is one source record; this module
//! never writes, migrates or re-encodes the agent's own store.
use std::{io::Read as _, path::Path};

use crate::protocol::MODEL_PROVIDER;
use octarium_agent_protocol::{AgentCatalogError, ModelIdentity, RecordedSelection};
use octarium_domain::session::{
    activity::ActivityState,
    history::{EntryMeta, HistoryBatch, SessionEntry, SessionEntryKind},
    message::{ContentBlock, MessageRole, NormalizedMessage},
    usage::{TokenUsage, UsageSnapshot},
};
use serde_json::Value;

/// Largest transcript this adapter materializes as a complete batch.
pub(crate) const MAX_TRANSCRIPT: usize = 32 * 1024 * 1024;

pub(crate) fn io(error: impl ToString) -> AgentCatalogError {
    AgentCatalogError::Io {
        detail: error.to_string(),
    }
}

pub(crate) fn corrupt(error: impl ToString) -> AgentCatalogError {
    AgentCatalogError::Corrupt {
        detail: error.to_string(),
    }
}

fn token(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| {
        !text.is_empty() && text.len() <= 4096 && !text.chars().any(char::is_control)
    })
}

fn blocks(content: &Value) -> Vec<ContentBlock> {
    match content {
        Value::Array(items) => items
            .iter()
            .map(|item| match item["type"].as_str() {
                Some("text") => {
                    ContentBlock::Text(item["text"].as_str().unwrap_or_default().to_owned())
                }
                Some("thinking") => {
                    ContentBlock::Thinking(item["thinking"].as_str().unwrap_or_default().to_owned())
                }
                Some("tool_use") => ContentBlock::ToolCall {
                    id: item["id"].as_str().unwrap_or_default().to_owned(),
                    name: item["name"].as_str().unwrap_or_default().to_owned(),
                    arguments: item["input"].clone(),
                    argument_buffer: String::new(),
                },
                Some("tool_result") => {
                    ContentBlock::Text(crate::tools::result_text(&item["content"]))
                }
                Some("image") => ContentBlock::Image {
                    mime_type: item["source"]["media_type"].as_str().map(str::to_owned),
                    data: item["source"]["data"].as_str().map(str::to_owned),
                },
                _ => ContentBlock::Unknown(item.clone()),
            })
            .collect(),
        Value::String(text) => vec![ContentBlock::Text(text.clone())],
        Value::Null => Vec::new(),
        other => vec![ContentBlock::Unknown(other.clone())],
    }
}

fn context_tokens(usage: &Value) -> Option<u64> {
    let sum = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .filter_map(|key| usage[key].as_u64())
    .fold(0u64, u64::saturating_add);
    (sum > 0).then_some(sum)
}

fn is_tool_result(content: &Value) -> bool {
    content.as_array().is_some_and(|items| {
        !items.is_empty()
            && items
                .iter()
                .all(|item| item["type"].as_str() == Some("tool_result"))
    })
}

fn tool_owner(content: &Value) -> Option<String> {
    let items = content.as_array()?;
    let item = items.first()?;
    item["tool_use_id"].as_str().map(str::to_owned)
}

/// One transcript record, normalized. `None` means the record owns no
/// transcript entry at all (queue bookkeeping, attachments, cost state).
pub(crate) fn entry(raw: &Value) -> Option<SessionEntry> {
    let kind_name = raw["type"].as_str()?;
    let id = token(&raw["uuid"]).map(str::to_owned);
    let parent = token(&raw["parentUuid"]).map(str::to_owned);
    let timestamp = token(&raw["timestamp"]).map(str::to_owned);
    let sidechain = raw["isSidechain"].as_bool().unwrap_or(false);
    let (role, content) = match kind_name {
        "user" | "assistant" => {
            let content = &raw["message"]["content"];
            let role = if kind_name == "assistant" {
                MessageRole::Assistant
            } else if is_tool_result(content) {
                MessageRole::ToolResult
            } else {
                MessageRole::User
            };
            (role, content)
        }
        "system" => (MessageRole::System, &raw["message"]["content"]),
        _ => (MessageRole::System, &Value::Null),
    };
    let entry_kind = match kind_name {
        "user" | "assistant" | "system" => {
            let tool_result = role == MessageRole::ToolResult;
            let mut message = NormalizedMessage::new(role, blocks(content), raw.clone());
            message.source_entry_id = id.clone();
            message.producer_message_id = token(&raw["message"]["id"]).map(str::to_owned);
            message.model_identity = token(&raw["message"]["model"])
                .map(|model| (MODEL_PROVIDER.to_owned(), Some(model.to_owned())));
            message.context_tokens = context_tokens(&raw["message"]["usage"]);
            message.stop_reason = token(&raw["message"]["stop_reason"]).map(str::to_owned);
            message.state = Some(ActivityState::Succeeded);
            message.annotation = sidechain;
            if tool_result {
                if let Some(tool_call_id) = tool_owner(content) {
                    message.tool_call_id = Some(tool_call_id);
                }
                message.is_error = content
                    .as_array()
                    .and_then(|items| items.first())
                    .and_then(|item| item["is_error"].as_bool())
                    .unwrap_or(false);
            }
            SessionEntryKind::Message(message)
        }
        "summary" => {
            let text = raw["summary"].as_str().unwrap_or_default();
            let mut message = NormalizedMessage::new(
                MessageRole::CompactionSummary,
                vec![ContentBlock::Text(text.to_owned())],
                raw.clone(),
            );
            message.annotation = true;
            message.title_eligible = false;
            SessionEntryKind::Compaction(message)
        }
        other => SessionEntryKind::Unknown {
            entry_type: Some(other.to_owned()),
        },
    };
    let leaf_only = id.is_none() && !matches!(entry_kind, SessionEntryKind::Compaction(_));
    if leaf_only {
        return None;
    }
    let id = id.or_else(|| {
        raw["leafUuid"]
            .as_str()
            .map(|leaf| format!("summary:{leaf}"))
    })?;
    Some(SessionEntry {
        meta: EntryMeta::new(Some(id), parent, timestamp, raw.clone()),
        kind: entry_kind,
    })
}

/// Complete materialized history from exactly these source bytes.
pub(crate) fn decode(bytes: &[u8], leaf: Option<&str>) -> Result<HistoryBatch, AgentCatalogError> {
    let text = std::str::from_utf8(bytes).map_err(corrupt)?;
    let mut entries = Vec::new();
    let mut usage: Option<TokenUsage> = None;
    let mut context = None;
    let mut model = None;
    let mut leaf_id = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let raw: Value = serde_json::from_str(line).map_err(corrupt)?;
        let sidechain = raw["isSidechain"].as_bool().unwrap_or(false);
        if raw["type"].as_str() == Some("assistant")
            && !sidechain
            && let Some(usage_value) = raw["message"]["usage"].as_object()
        {
            let counter = |key: &str| usage_value.get(key).and_then(Value::as_u64).unwrap_or(0);
            let mut last = TokenUsage::default();
            last.input = counter("input_tokens");
            last.cached_input = counter("cache_read_input_tokens");
            last.cache_write_input = counter("cache_creation_input_tokens");
            last.output = counter("output_tokens");
            usage = Some(last);
            context = context_tokens(&raw["message"]["usage"]);
            model = token(&raw["message"]["model"]).map(str::to_owned);
        }
        let Some(entry) = entry(&raw) else {
            continue;
        };
        // Only a non-sidechain transcript message can be the selected leaf; a
        // compaction summary references its own boundary and is not a message.
        if !sidechain
            && matches!(entry.kind, SessionEntryKind::Message(_))
            && entry.meta.id.is_some()
        {
            leaf_id = entry.meta.id.clone();
        }
        entries.push(entry);
    }
    if let Some(leaf) = leaf {
        if !entries
            .iter()
            .any(|entry| entry.meta.id.as_deref() == Some(leaf))
        {
            return Err(AgentCatalogError::Corrupt {
                detail: "requested Claude Code leaf is absent from the transcript".into(),
            });
        }
        leaf_id = Some(leaf.to_owned());
    }
    Ok(HistoryBatch {
        entries,
        leaf_id,
        usage: usage.map(|last| {
            let mut snapshot = UsageSnapshot::default();
            snapshot.counters_available = Some(true);
            snapshot.context_tokens = context;
            snapshot.provider = Some(MODEL_PROVIDER.into());
            snapshot.model = model.clone();
            snapshot.last = last.clone();
            snapshot.total = last;
            snapshot
        }),
        hooks: Vec::new(),
        hook_retention: None,
    })
}

pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>, AgentCatalogError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AgentCatalogError::SourceMissing {
                detail: path.display().to_string(),
            }
        } else {
            io(error)
        }
    })?;
    if metadata.len() > MAX_TRANSCRIPT as u64 {
        return Err(AgentCatalogError::Corrupt {
            detail: "Claude Code transcript exceeds the adapter read bound".into(),
        });
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    std::fs::File::open(path)
        .and_then(|mut file| file.read_to_end(&mut bytes))
        .map_err(io)?;
    Ok(bytes)
}

pub(crate) fn read_batch(
    path: &Path,
    leaf: Option<&str>,
) -> Result<HistoryBatch, AgentCatalogError> {
    let bytes = read_file(path)?;
    decode(&bytes, leaf)
}

/// Selection recovered from a transcript rather than chosen now.
pub(crate) fn recorded_selection(batch: &HistoryBatch) -> RecordedSelection {
    let mut selection = RecordedSelection {
        has_messages: !batch.entries.is_empty(),
        ..RecordedSelection::default()
    };
    for entry in &batch.entries {
        if let SessionEntryKind::Message(message) = &entry.kind
            && message.role == MessageRole::Assistant
            && let Some((provider, Some(model))) = &message.model_identity
        {
            selection.model = Some(ModelIdentity::new(provider.clone(), model.clone()));
        }
    }
    selection
}

/// Bounded discovery facts used by a saved-session listing. Reads at most
/// `cap` bytes and never activates the agent.
pub(crate) struct Facts {
    pub(crate) first_message: Option<String>,
    pub(crate) last_activity: u64,
    pub(crate) recorded_workspace: Option<std::path::PathBuf>,
}

pub(crate) fn facts(path: &Path, cap: usize) -> Result<Facts, AgentCatalogError> {
    let metadata = std::fs::metadata(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            AgentCatalogError::SourceMissing {
                detail: path.display().to_string(),
            }
        } else {
            io(error)
        }
    })?;
    let last_activity = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(cap as u64).read_to_end(&mut bytes))
        .map_err(io)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut first_message = None;
    let mut recorded_workspace = None;
    for line in text.lines().take(512) {
        let Ok(raw) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if recorded_workspace.is_none()
            && let Some(cwd) = raw["cwd"].as_str().filter(|cwd| cwd.starts_with('/'))
        {
            recorded_workspace = Some(std::path::PathBuf::from(cwd));
        }
        if first_message.is_some() {
            continue;
        }
        if raw["type"] != "user" || raw["isSidechain"].as_bool() == Some(true) {
            continue;
        }
        let content = &raw["message"]["content"];
        if is_tool_result(content) {
            continue;
        }
        let text = blocks(content)
            .iter()
            .filter_map(|block| match block {
                ContentBlock::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        let text = text.trim();
        if !text.is_empty() {
            first_message = Some(text.chars().take(200).collect());
        }
    }
    Ok(Facts {
        first_message,
        last_activity,
        recorded_workspace,
    })
}

/// Recorded working directory of a captured transcript's own rows. An adapter
/// compares this with the opening request; it is never a routing authority.
pub(crate) fn recorded_workspace(bytes: &[u8]) -> Option<std::path::PathBuf> {
    let text = std::str::from_utf8(bytes).ok()?;
    for line in text.lines().take(64) {
        let Ok(raw) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(cwd) = raw["cwd"].as_str().filter(|cwd| cwd.starts_with('/')) {
            return Some(std::path::PathBuf::from(cwd));
        }
    }
    None
}

/// Source identity proven by the transcript's own first records.
pub(crate) struct SourceIdentity {
    pub(crate) session: String,
    pub(crate) workspace: std::path::PathBuf,
}

pub(crate) fn source_identity(bytes: &[u8]) -> Option<SourceIdentity> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut session = None;
    let mut workspace = None;
    for line in text.lines().take(64) {
        let Ok(raw) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if session.is_none() {
            session = raw["sessionId"]
                .as_str()
                .filter(|value| crate::storage::valid_session_id(value))
                .map(str::to_owned);
        }
        if workspace.is_none() {
            workspace = raw["cwd"]
                .as_str()
                .filter(|value| value.starts_with('/'))
                .map(std::path::PathBuf::from);
        }
        if session.is_some() && workspace.is_some() {
            break;
        }
    }
    Some(SourceIdentity {
        session: session?,
        workspace: workspace?,
    })
}

#[cfg(test)]
mod tests;
