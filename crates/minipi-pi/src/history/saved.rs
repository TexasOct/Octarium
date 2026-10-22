//! Read-only saved-session hydration. Append order and active ancestry are distinct.
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use serde_json::Value;

use super::entry::{HistoryBatch, SessionEntryKind, decode_history_wire};
use super::{HistoryBatchWire, SessionHeaderWire};
use crate::domain::SessionId;
use crate::pi::protocol::{ModelIdentity, ThinkingLevel};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordedSelection {
    pub model: Option<ModelIdentity>,
    pub thinking: Option<ThinkingLevel>,
    /// Last model marker preceding the latest physical answer, if that answer
    /// remains the newest model candidate. Catalog facts decide whether it holds.
    pub preceding_model_change: Option<ModelIdentity>,
    pub has_messages: bool,
}

pub struct SavedHistory {
    pub batch: HistoryBatch,
    pub selection: RecordedSelection,
    pub observation: Box<minipi_domain::session::subagents::observation::RetainedObservation>,
}

pub fn read_saved_history(path: &Path, expected: &SessionId) -> Result<SavedHistory> {
    let file = File::open(path).with_context(|| format!("Could not read {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let (header, mut entries) = read_records(&mut reader, expected)?;
    if header.version.unwrap_or(1) < 3 {
        entries =
            crate::pi::offline::normalize_saved(path, &expected.0).map_err(anyhow::Error::msg)?;
    }
    hydrate_records(path, expected, entries)
}

/// Decodes a captured current-format session file. The bounded saved-observer
/// index is read separately using its existing ownership and revision rules.
/// Legacy migration remains available through `read_saved_history`.
pub fn read_saved_history_snapshot(
    path: &Path,
    expected: &SessionId,
    bytes: &[u8],
) -> Result<SavedHistory> {
    let (header, entries) = read_records(BufReader::new(bytes), expected)?;
    if header.version.unwrap_or(1) < 3 {
        bail!("Read-only saved-history snapshots require version 3 or later");
    }
    hydrate_records(path, expected, entries)
}

fn read_records(
    reader: impl BufRead,
    expected: &SessionId,
) -> Result<(SessionHeaderWire, Vec<Value>)> {
    let mut lines = reader.lines();
    let header: Value = serde_json::from_str(&lines.next().context("Empty Pi session file")??)
        .context("Invalid Pi session header")?;
    let header: SessionHeaderWire = if header.is_object() {
        serde_json::from_value(header).unwrap_or_default()
    } else {
        SessionHeaderWire::default()
    };
    if header.record_type.as_deref() != Some("session")
        || header.id.as_deref() != Some(&expected.0)
        || header.cwd.is_none()
    {
        bail!("Pi session header does not match {expected}");
    }
    let mut entries = Vec::new();
    for (index, line) in lines.enumerate() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        entries.push(
            serde_json::from_str::<Value>(&line)
                .with_context(|| format!("Invalid Pi session record at line {}", index + 2))?,
        );
    }
    Ok((header, entries))
}

fn hydrate_records(path: &Path, expected: &SessionId, entries: Vec<Value>) -> Result<SavedHistory> {
    let leaf = entries
        .iter()
        .rev()
        .find_map(|e| e["id"].as_str())
        .map(str::to_owned);
    let batch = decode_history_wire(HistoryBatchWire {
        entries,
        leaf_id: leaf,
    });
    let by_id: HashMap<_, _> = batch
        .entries
        .iter()
        .filter_map(|e| e.meta.id.as_deref().map(|id| (id, e)))
        .collect();
    let mut branch = Vec::new();
    let mut cursor = batch.leaf_id.as_deref();
    let mut visited = HashSet::new();
    while let Some(id) = cursor {
        if !visited.insert(id) {
            bail!("Cyclic Pi session ancestry");
        }
        let entry = by_id.get(id).context("Missing Pi session ancestor")?;
        branch.push(*entry);
        cursor = entry.meta.parent_id.as_deref();
    }
    let mut selection = RecordedSelection::default();
    let mut last_model_change = None;
    for entry in branch.into_iter().rev() {
        if matches!(
            entry.kind,
            SessionEntryKind::Message(_)
                | SessionEntryKind::CustomMessage(_)
                | SessionEntryKind::BranchSummary(_)
                | SessionEntryKind::Compaction(_)
        ) {
            selection.has_messages = true;
        }
        match &entry.kind {
            SessionEntryKind::ModelChange {
                provider: Some(provider),
                model_id: Some(id),
            } => {
                selection.model = Some(ModelIdentity {
                    provider: provider.clone(),
                    id: id.clone(),
                });
                last_model_change = selection.model.clone();
                selection.preceding_model_change = None;
            }
            SessionEntryKind::ThinkingLevelChange { level: Some(level) } => {
                selection.thinking = Some(ThinkingLevel::from(level.clone()));
            }
            SessionEntryKind::Message(message)
                if message.role == crate::pi::protocol::MessageRole::Assistant
                    && message.raw["api"].as_str() != Some("pi-virtual") =>
            {
                if let (Some(provider), Some(id)) = (
                    message.raw["provider"].as_str(),
                    message.raw["model"].as_str(),
                ) {
                    selection.model = Some(ModelIdentity {
                        provider: provider.to_owned(),
                        id: id.to_owned(),
                    });
                    selection.preceding_model_change = last_model_change.clone();
                }
            }
            _ => {}
        }
    }
    Ok(SavedHistory {
        batch,
        selection,
        observation: Box::new(observation::read(path, expected)),
    })
}
mod observation;

#[cfg(test)]
mod tests {
    use super::read_saved_history;
    use crate::domain::{ConversationState, HistoryApplyMode, SessionId};
    use serde_json::json;

    #[test]
    fn saved_history_retains_all_entries_but_settings_follow_active_ancestry() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.jsonl");
        let records = [
            json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
            json!({"type":"model_change","id":"a","parentId":null,"provider":"p","modelId":"old"}),
            json!({"type":"thinking_level_change","id":"b","parentId":"a","thinkingLevel":"high"}),
            json!({"type":"message","id":"c","parentId":"b","message":{"role":"user","content":"latest"}}),
            json!({"type":"model_change","id":"discarded","parentId":"c","provider":"p","modelId":"other"}),
            json!({"type":"custom","id":"hidden","parentId":"c","data":{"retained":true}}),
            json!({"type":"future","id":"tail","parentId":"hidden"}),
        ];
        std::fs::write(
            &file,
            records.iter().map(|v| format!("{v}\n")).collect::<String>(),
        )
        .unwrap();
        let saved = read_saved_history(&file, &SessionId::new("s")).unwrap();
        assert_eq!(saved.selection.model.unwrap().id, "old");
        assert_eq!(saved.selection.thinking.unwrap().as_str(), "high");
        let mut state = ConversationState::default();
        state.apply_history_batch(saved.batch, HistoryApplyMode::Full);
        assert_eq!(state.last_entry_id.as_deref(), Some("tail"));
        assert_eq!(state.leaf_id.as_deref(), Some("tail"));
        assert_eq!(state.history_entries.len(), 6);
        assert_eq!(state.hidden_history_entries.len(), 1);
        assert!(read_saved_history(&file, &SessionId::new("wrong")).is_err());
        assert!(read_saved_history(&dir.path().join("missing"), &SessionId::new("s")).is_err());
    }

    #[test]
    fn saved_header_sequences_are_rejected_before_hydration() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.jsonl");
        std::fs::write(&file, "[\"session\",\"s\",\"/workspace\",3]\n").unwrap();
        let error = read_saved_history(&file, &SessionId::new("s"))
            .err()
            .expect("sequence header must fail");
        assert!(
            error
                .to_string()
                .contains("Pi session header does not match")
        );
    }

    #[test]
    fn saved_candidates_keep_the_physical_answer_and_preceding_marker_until_catalog_resolution() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.jsonl");
        let mut records = vec![
            json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
            json!({"type":"model_change","id":"marker","parentId":null,"provider":"router","modelId":"auto"}),
        ];
        let read = |records: &[serde_json::Value]| {
            std::fs::write(
                &file,
                records.iter().map(|v| format!("{v}\n")).collect::<String>(),
            )
            .unwrap();
            read_saved_history(&file, &SessionId::new("s"))
                .unwrap()
                .selection
        };
        assert!(!read(&records).has_messages);
        records.push(json!({"type":"message","id":"answer","parentId":"marker","message":{"role":"assistant","api":"physical","provider":"p","model":"a","content":[]}}));
        let selection = read(&records);
        assert!(selection.has_messages);
        assert_eq!(selection.model.unwrap().id, "a");
        assert_eq!(selection.preceding_model_change.unwrap().id, "auto");
        records.push(json!({"type":"message","id":"virtual","parentId":"answer","message":{"role":"assistant","api":"pi-virtual","provider":"router","model":"ignored","content":[]}}));
        assert_eq!(read(&records).model.unwrap().id, "a");
        records.push(json!({"type":"model_change","id":"new","parentId":"virtual","provider":"p","modelId":"b"}));
        let selection = read(&records);
        assert_eq!(selection.model.unwrap().id, "b");
        assert!(selection.preceding_model_change.is_none());
    }

    #[test]
    fn saved_snapshot_uses_captured_records_after_the_source_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.jsonl");
        let records = [
            json!({"type":"session","version":3,"id":"s","cwd":"/workspace"}),
            json!({"type":"model_change","id":"marker","parentId":null,"provider":"router","modelId":"auto"}),
            json!({"type":"thinking_level_change","id":"thinking","parentId":"marker","thinkingLevel":"high"}),
            json!({"type":"message","id":"question","parentId":"thinking","message":{"role":"user","content":"First exact message\nnext line 🦀"}}),
            json!({"type":"model_change","id":"discarded","parentId":"question","provider":"p","modelId":"discarded"}),
            json!({"type":"message","id":"answer","parentId":"question","message":{"role":"assistant","api":"physical","provider":"p","model":"a","content":[]}}),
            json!({"type":"future-kind","id":"tail","parentId":"answer","unknown":{"nested":[true,"原始"]}}),
        ];
        let bytes = records
            .iter()
            .map(|record| format!("{record}\n"))
            .collect::<String>()
            .into_bytes();
        std::fs::write(&file, &bytes).unwrap();
        let saved = read_saved_history(&file, &SessionId::new("s")).unwrap();
        let replacement = b"source replaced after capture\n";
        std::fs::write(&file, replacement).unwrap();
        let names_before = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        let snapshot =
            super::read_saved_history_snapshot(&file, &SessionId::new("s"), &bytes).unwrap();
        assert_eq!(snapshot.batch, saved.batch);
        assert_eq!(snapshot.selection, saved.selection);
        assert_eq!(snapshot.batch.leaf_id.as_deref(), Some("tail"));
        assert_eq!(
            snapshot
                .batch
                .entries
                .iter()
                .map(|entry| entry.meta.raw.clone())
                .collect::<Vec<_>>(),
            records[1..]
        );
        assert_eq!(snapshot.selection.model.unwrap().id, "a");
        assert_eq!(
            snapshot.selection.preceding_model_change.unwrap().id,
            "auto"
        );
        assert_eq!(snapshot.selection.thinking.unwrap().as_str(), "high");
        assert!(snapshot.selection.has_messages);
        assert!(snapshot.observation.snapshot.is_none());
        assert!(!snapshot.observation.connected);
        assert_eq!(std::fs::read(&file).unwrap(), replacement);
        assert_eq!(
            std::fs::read_dir(dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect::<Vec<_>>(),
            names_before
        );
    }

    #[test]
    fn saved_snapshot_rejects_legacy_without_opening_the_history_source() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("missing-session.jsonl");
        for version in [None, Some(2)] {
            let mut header = json!({"type":"session","id":"s","cwd":"/workspace"});
            if let Some(version) = version {
                header["version"] = json!(version);
            }
            let bytes = format!("{header}\n");
            let error =
                super::read_saved_history_snapshot(&file, &SessionId::new("s"), bytes.as_bytes())
                    .err()
                    .expect("legacy snapshots require a read-only normalizer");
            assert_eq!(
                error.to_string(),
                "Read-only saved-history snapshots require version 3 or later"
            );
            assert!(!file.exists());
            assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }
}
