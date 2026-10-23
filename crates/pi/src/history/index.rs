use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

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
    let mut lines = BufReader::new(file).lines();
    let Some(header_line) = lines.next() else {
        return Ok(None);
    };
    let Some((id, cwd)) = parse_session_header(&header_line?) else {
        return Ok(None);
    };
    if cwd.canonicalize().ok().as_deref() != Some(workspace) {
        return Ok(None);
    }

    let mut name = None;
    let mut first_message = None;
    for line in lines.map_while(Result::ok) {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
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
        if first_message.is_none() && value.get("type").and_then(Value::as_str) == Some("message") {
            let message = crate::pi::protocol::normalize_message(
                value.get("message").cloned().unwrap_or(Value::Null),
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
mod tests {
    use super::{discover_sessions, session_file_identity};
    use crate::domain::SessionId;
    use serde_json::json;

    #[test]
    fn generated_skill_discovery_title_preserves_history_bytes() {
        for suffix in ["", "\n\nActual request"] {
            let workspace = tempfile::tempdir().unwrap();
            let sessions = tempfile::tempdir().unwrap();
            let text = format!(
                "<skill name=\"design\" location=\"/tmp/design.md\">\nReferences are relative to /tmp.\n\nSECRET\n</skill>{suffix}"
            );
            let raw = json!({"role":"user", "content":text});
            let bytes = format!(
                "{}\n{}\n",
                json!({"type":"session","id":"skill","cwd":workspace.path()}),
                json!({"type":"message","message":raw})
            );
            let path = sessions.path().join("skill.jsonl");
            std::fs::write(&path, &bytes).unwrap();
            let summaries = discover_sessions(workspace.path(), sessions.path()).unwrap();
            assert_eq!(
                summaries[0].display_name_or("empty"),
                if suffix.is_empty() {
                    "/skill:design"
                } else {
                    "Actual request"
                }
            );
            assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
        }
    }

    #[test]
    fn shared_sdk_title_fixtures_match_discovery_without_writes() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/pi-session-titles.json"))
                .unwrap();
        for fixture in fixtures.as_array().unwrap() {
            let workspace = tempfile::tempdir().unwrap();
            let sessions = tempfile::tempdir().unwrap();
            let mut entries =
                vec![json!({"type":"session","id":fixture["id"],"cwd":workspace.path()})];
            for message in fixture["messages"].as_array().unwrap() {
                entries.push(json!({"type":"message","message":message}));
            }
            for name in fixture["names"].as_array().into_iter().flatten() {
                entries.push(if name.is_null() {
                    json!({"type":"session_info"})
                } else {
                    json!({"type":"session_info","name":name})
                });
            }
            let bytes = entries.iter().map(|e| format!("{e}\n")).collect::<String>();
            let path = sessions.path().join("session.jsonl");
            std::fs::write(&path, &bytes).unwrap();
            let summaries = discover_sessions(workspace.path(), sessions.path()).unwrap();
            let summary = &summaries[0];
            assert_eq!(
                summary.display_name_or("(no messages)"),
                fixture["display"].as_str().unwrap_or("(no messages)"),
                "{}",
                fixture["id"]
            );
            let expected_name =
                crate::domain::session::catalog::explicit_name(fixture["name"].as_str());
            assert_eq!(summary.name, expected_name);
            let raw_first = fixture["messages"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|m| {
                    crate::domain::session::catalog::first_user_text(
                        &crate::pi::protocol::normalize_message(m.clone()),
                    )
                });
            assert_eq!(
                raw_first.as_deref().unwrap_or("(no messages)"),
                fixture["firstMessage"].as_str().unwrap()
            );
            assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
        }
    }

    #[test]
    fn discovery_uses_the_file_header_identity_not_the_filename() {
        let workspace = tempfile::tempdir().unwrap();
        let sessions = tempfile::tempdir().unwrap();
        let path = sessions.path().join("different-name.jsonl");
        std::fs::write(
            &path,
            format!(
                "{}\n{}\n",
                json!({"type":"session","id":"canonical","cwd":workspace.path()}),
                json!({"type":"session_info","name":"A name"})
            ),
        )
        .unwrap();
        let discovered = discover_sessions(workspace.path(), sessions.path()).unwrap();
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].id, SessionId::new("canonical"));
        assert_eq!(discovered[0].session_file.as_deref(), Some(path.as_path()));
        assert_eq!(discovered[0].name.as_deref(), Some("A name"));
        assert_eq!(
            session_file_identity(&path).unwrap(),
            Some(discovered[0].id.clone())
        );
    }

    #[test]
    fn invalid_header_is_not_a_session_identity() {
        let workspace = tempfile::tempdir().unwrap();
        let sessions = tempfile::tempdir().unwrap();
        for (index, header) in [
            json!({"type":"message","id":"wrong","cwd":workspace.path()}),
            json!({"type":"session","id":"","cwd":workspace.path()}),
            json!({"type":"session","id":"missing-cwd"}),
            json!({"type":"session","id":42,"cwd":workspace.path()}),
            json!({"type":"session","id":"wrong-cwd","cwd":42}),
            json!(["session", "sequence", workspace.path(), 3]),
        ]
        .into_iter()
        .enumerate()
        {
            let path = sessions.path().join(format!("{index}.jsonl"));
            std::fs::write(&path, format!("{header}\n")).unwrap();
            assert_eq!(session_file_identity(&path).unwrap(), None);
        }
        assert!(
            discover_sessions(workspace.path(), sessions.path())
                .unwrap()
                .is_empty()
        );
    }
}
