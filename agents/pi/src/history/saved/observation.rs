//! Bounded owner-index hydration. Artifact paths are not opened here.
use std::{collections::HashSet, fs::OpenOptions, io::Read as _, path::Path};

use octarium_domain::session::subagents::observation::{
    OBSERVATION_KIND, ObservationCoverage, ObservationFreshness, ObservationIdentity,
    ObservationNode, ObservationOmitted, ObservationSavedDetail, ObservationSnapshot,
    RetainedObservation,
};
use serde::Deserialize;

use crate::domain::SessionId;
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    version: u32,
    owner_session_uuid: String,
    parent_session_file: String,
    epoch: String,
    revision: u64,
    roots: Vec<ObservationNode>,
    artifacts: Vec<Artifact>,
    omitted_history: u64,
    #[serde(default)]
    omitted_details: u64,
}
#[derive(Deserialize)]
struct Artifact {
    key: String,
    value: serde_json::Value,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InlineDetail {
    task: Option<String>,
    final_output: Option<String>,
    #[serde(default)]
    task_truncated: bool,
    #[serde(default)]
    output_truncated: bool,
}

pub(in crate::history) fn read(parent: &Path, owner: &SessionId) -> RetainedObservation {
    match load(parent, owner) {
        Ok(Some(history)) => history,
        Ok(None) => RetainedObservation::default(),
        Err(_) => {
            let mut history = RetainedObservation::default();
            history.history_error = Some("Observer history could not be restored.".into());
            history
        }
    }
}

fn load(parent: &Path, owner: &SessionId) -> Result<Option<RetainedObservation>, String> {
    if owner.0.is_empty()
        || owner.0.len() > 128
        || !owner
            .0
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err("invalid owner".into());
    }
    let root = parent
        .parent()
        .ok_or("missing parent")?
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let file = root
        .join("subagent-artifacts")
        .join("observer")
        .join(&owner.0)
        .join("index-v1.json");
    let metadata = match std::fs::symlink_metadata(&file) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file()
        || metadata.len() > MAX_BYTES
        || file.canonicalize().map_err(|e| e.to_string())? != file
    {
        return Err("untrusted index path or size".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let handle = options.open(&file).map_err(|e| e.to_string())?;
    let metadata = handle.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err("invalid file".into());
    }
    let mut bytes = Vec::new();
    handle
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("oversized index".into());
    }
    let index: Index = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if index.version != 1
        || index.owner_session_uuid != owner.0
        || index.parent_session_file != parent.to_str().ok_or("nonunicode parent")?
        || index.artifacts.len() > 1024
    {
        return Err("invalid index ownership".into());
    }
    let mut snapshot = ObservationSnapshot {
        inventory_mode: None,
        kind: OBSERVATION_KIND.into(),
        version: 1,
        owner_session_uuid: index.owner_session_uuid,
        epoch: index.epoch,
        revision: index.revision,
        roots: index.roots,
        active_executions: 0,
        history_error: None,
        coverage: ObservationCoverage {
            complete: false,
            modes: vec![],
            limitations: vec!["Saved bounded history; no live execution authority.".into()],
        },
        omitted: ObservationOmitted {
            roots: 0,
            nodes: index.omitted_details,
            history: index.omitted_history,
        },
    };
    crate::pi::protocol::subagents::observation::snapshot(&snapshot)?;
    let mut identities = HashSet::new();
    fn mark(nodes: &mut [ObservationNode], identities: &mut HashSet<ObservationIdentity>) {
        for node in nodes {
            identities.insert(node.identity.clone());
            node.freshness = Some(ObservationFreshness::LastKnown);
            mark(&mut node.children, identities);
        }
    }
    mark(&mut snapshot.roots, &mut identities);
    // A cache epoch is visibly distinct from a live producer epoch.
    snapshot.epoch = format!("history:{}", snapshot.epoch);
    let mut details = Vec::new();
    let mut seen = HashSet::new();
    for artifact in index.artifacts {
        let parts: [String; 4] = serde_json::from_str(&artifact.key).map_err(|e| e.to_string())?;
        let [owner_session_uuid, provider_id, run_id, node_id] = parts;
        let identity = ObservationIdentity {
            owner_session_uuid,
            provider_id,
            run_id,
            node_id,
        };
        if !identities.contains(&identity) || !seen.insert(identity.clone()) {
            return Err("foreign or duplicate detail".into());
        }
        let value: InlineDetail =
            serde_json::from_value(artifact.value.clone()).map_err(|e| e.to_string())?;
        if value
            .task
            .as_ref()
            .is_some_and(|text| text.chars().count() > 2000)
            || value
                .final_output
                .as_ref()
                .is_some_and(|text| text.len() > 8000)
        {
            return Err("oversized inline detail".into());
        }
        let source =
            serde_json::to_string(&serde_json::json!({"key":artifact.key,"value":artifact.value}))
                .map_err(|e| e.to_string())?;
        if source.len() > 60 * 1024 {
            return Err("oversized saved detail".into());
        }
        details.push(ObservationSavedDetail {
            identity,
            task: value.task,
            task_truncated: value.task_truncated,
            final_output: value.final_output,
            output_truncated: value.output_truncated,
            source,
        });
    }
    let mut history = RetainedObservation::default();
    history.snapshot = Some(snapshot);
    history.saved_details = details;
    Ok(Some(history))
}

#[cfg(test)]
mod tests;
