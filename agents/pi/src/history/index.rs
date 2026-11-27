use std::{
    cmp::Reverse,
    fs::{self, File},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use anyhow::{Context as _, Result};
use serde_json::Value;

use crate::domain::{RuntimeState, SessionId, SessionSummary};

pub fn default_session_root(workspace: &Path) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let encoded = workspace
        .to_string_lossy()
        .trim_start_matches(['/', '\\'])
        .replace(['/', '\\', ':'], "-");
    Some(
        home.join(".pi/agent/sessions")
            .join(format!("--{encoded}--")),
    )
}

/// Resolve a recorded session locator against the roots a session file can live
/// in today.
///
/// Stores recorded absolute paths, so moving the session root — another host, a
/// copied data directory, a renamed deployment — left the history behind a path
/// that no longer exists. The file name is the stable part of a Pi session, so
/// the same session is found under whichever root holds it now.
pub(crate) fn resolve_session_file(recorded: &Path, roots: &[&Path]) -> PathBuf {
    if recorded.is_file() {
        return recorded.to_path_buf();
    }
    let Some(name) = recorded.file_name() else {
        return recorded.to_path_buf();
    };
    roots
        .iter()
        .map(|root| root.join(name))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| recorded.to_path_buf())
}

pub fn discover_sessions(workspace: &Path, session_root: &Path) -> Result<Vec<SessionSummary>> {
    let canonical_workspace = workspace
        .canonicalize()
        .with_context(|| format!("workspace {} is unavailable", workspace.display()))?;
    let entries = match fs::read_dir(session_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("failed to read Pi session directory"),
    };

    let mut sessions = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        if let Some(session) = read_session_summary(&path, &canonical_workspace)? {
            sessions.push(session);
        }
    }
    sessions.sort_by_key(|session| Reverse(session.last_activity));
    Ok(sessions)
}

/// Read the identity Pi will load with `--session`, without scanning history.
/// Invalid or incomplete headers have no trustworthy identity.
pub(crate) fn session_file_identity(path: &Path) -> Result<Option<SessionId>> {
    let file = File::open(path)
        .with_context(|| format!("failed to read Pi session {}", path.display()))?;
    let mut lines = BufReader::new(file).lines();
    let Some(line) = lines.next() else {
        return Ok(None);
    };
    Ok(parse_session_header(&line?).map(|(id, _)| id))
}

fn parse_session_header(line: &str) -> Option<(SessionId, PathBuf)> {
    let raw: Value = serde_json::from_str(line).ok()?;
    raw.as_object()?;
    let header: super::SessionHeaderWire = serde_json::from_value(raw).ok()?;
    if header.record_type.as_deref() != Some("session") {
        return None;
    }
    let id = header.id?;
    if id.is_empty() {
        return None;
    }
    let cwd = header.cwd?;
    Some((SessionId::new(id), PathBuf::from(cwd)))
}

fn read_session_summary(path: &Path, workspace: &Path) -> Result<Option<SessionSummary>> {
    let file = File::open(path)
        .with_context(|| format!("failed to read Pi session {}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let Some((id, cwd)) = parse_session_header(&line) else {
        return Ok(None);
    };
    if cwd.canonicalize().ok().as_deref() != Some(workspace) {
        return Ok(None);
    }

    let mut name = None;
    let mut first_message = None;
    loop {
        line.clear();
        // As with BufRead::lines, a body read error ends the scan, while a
        // malformed JSON record can be skipped.
        if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
            break;
        }
        let needs_title = first_message.is_none();
        // Any spelling of these ASCII type values other than the literal
        // quoted value must contain a Unicode escape. Keep those lines on
        // the full parser so escaped strings and duplicate keys still work.
        if !line.contains("\"session_info\"")
            && !(needs_title && line.contains("\"message\""))
            && !line.contains("\\u")
        {
            continue;
        }
        let Ok(mut value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if value.get("type").and_then(Value::as_str) == Some("session_info") {
            match value.get("name") {
                None | Some(Value::Null) => name = None,
                Some(Value::String(next)) => {
                    name = crate::domain::session::catalog::explicit_name(Some(next))
                }
                _ => {}
            }
        }
        if needs_title && value.get("type").and_then(Value::as_str) == Some("message") {
            let message = crate::pi::protocol::normalize_message(
                value
                    .get_mut("message")
                    .map(Value::take)
                    .unwrap_or(Value::Null),
            );
            first_message = crate::domain::session::catalog::first_user_display_title(&message)
                .map(std::sync::Arc::from);
        }
    }

    let last_activity = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let name_display = name
        .as_deref()
        .map(|s| std::sync::Arc::from(crate::domain::session::catalog::display_title(s)));
    Ok(Some(SessionSummary {
        id,
        session_file: Some(path.to_path_buf()),
        workspace_root: workspace.to_path_buf(),
        name,
        name_display,
        first_message,
        last_activity,
        runtime_state: RuntimeState::Dormant,
        unread_activity: false,
    }))
}

#[cfg(test)]
mod tests;
