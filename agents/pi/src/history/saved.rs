//! Read-only saved-session hydration. Append order and active ancestry are distinct.
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader},
    path::Path,
};

use anyhow::{Context as _, Result, bail};
use octarium_domain::session::history::{HistoryBatch, SessionEntryKind};
use serde_json::Value;

use super::{
    HistoryBatchWire, SessionHeaderWire,
    entry::{decode_history_wire, decode_session_entry},
};
use crate::{
    domain::SessionId,
    pi::protocol::{ModelIdentity, ThinkingLevel},
};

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
    pub observation: Box<octarium_domain::session::subagents::observation::RetainedObservation>,
}

pub fn read_saved_history(path: &Path, expected: &SessionId) -> Result<SavedHistory> {
    let file = File::open(path).with_context(|| format!("Could not read {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let (header, mut entries) = read_records(&mut reader, expected)?;
    if header.version.unwrap_or(1) < 3 {
        entries =
            crate::pi::offline::normalize_saved(path, &expected.0).map_err(anyhow::Error::msg)?;
    }
    hydrate_records(path, expected, entries, None)
}

/// Decodes a captured current-format session file. The bounded saved-observer
/// index is read separately using its existing ownership and revision rules.
/// Legacy migration remains available through `read_saved_history`.
pub fn read_saved_history_snapshot(
    path: &Path,
    expected: &SessionId,
    bytes: &[u8],
) -> Result<SavedHistory> {
    hydrate_records(
        path,
        expected,
        read_saved_snapshot_records(expected, bytes)?,
        None,
    )
}

/// Decode a validated current-format source positioned just after its header.
/// Only a single unconverted JSONL record is held alongside the final entries.
pub(crate) fn read_current_body(
    path: &Path,
    expected: &SessionId,
    reader: impl BufRead,
) -> Result<SavedHistory> {
    let mut batch = HistoryBatch {
        entries: Vec::new(),
        leaf_id: None,
        usage: None,
        hooks: Vec::new(),
        hook_retention: None,
    };
    for_each_record(reader, |raw| {
        // Match the compatibility decoder: only a native string ID can select
        // the final leaf, even when the record is otherwise opaque.
        if let Some(id) = raw["id"].as_str() {
            batch.leaf_id = Some(id.to_owned());
        }
        batch.entries.push(decode_session_entry(raw));
    })?;
    finish_history(path, expected, batch)
}

/// Header/current-format validation and raw JSONL parsing only. Child adapters
/// must validate native identity fields before invoking the lossy hydrator.
pub(crate) fn read_saved_snapshot_records(
    expected: &SessionId,
    bytes: &[u8],
) -> Result<Vec<Value>> {
    let (header, entries) = read_records(BufReader::new(bytes), expected)?;
    if header.version.unwrap_or(1) < 3 {
        bail!("Read-only saved-history snapshots require version 3 or later");
    }
    Ok(entries)
}

fn read_records(
    mut reader: impl BufRead,
    expected: &SessionId,
) -> Result<(SessionHeaderWire, Vec<Value>)> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        bail!("Empty Pi session file");
    }
    let header: Value = serde_json::from_str(&line).context("Invalid Pi session header")?;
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
    for_each_record(reader, |raw| entries.push(raw))?;
    Ok((header, entries))
}

fn for_each_record(mut reader: impl BufRead, mut accept: impl FnMut(Value)) -> Result<()> {
    let mut line = String::new();
    for number in 2.. {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if !line.trim().is_empty() {
            accept(
                serde_json::from_str(&line)
                    .with_context(|| format!("Invalid Pi session record at line {number}"))?,
            );
        }
    }
    Ok(())
}

pub(crate) fn hydrate_records(
    path: &Path,
    expected: &SessionId,
    entries: Vec<Value>,
    leaf: Option<&str>,
) -> Result<SavedHistory> {
    let leaf = leaf
        .or_else(|| entries.iter().rev().find_map(|e| e["id"].as_str()))
        .map(str::to_owned);
    let batch = decode_history_wire(HistoryBatchWire {
        entries,
        leaf_id: leaf,
    });
    finish_history(path, expected, batch)
}

fn finish_history(path: &Path, expected: &SessionId, batch: HistoryBatch) -> Result<SavedHistory> {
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
                if message.role == octarium_domain::session::message::MessageRole::Assistant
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
mod tests;
