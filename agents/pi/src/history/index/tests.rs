use serde_json::json;

use super::{discover_sessions, resolve_session_file, session_file_identity};
use crate::domain::SessionId;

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
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/pi-session-titles.json"
    ))
    .unwrap();
    for fixture in fixtures.as_array().unwrap() {
        let workspace = tempfile::tempdir().unwrap();
        let sessions = tempfile::tempdir().unwrap();
        let mut entries = vec![json!({"type":"session","id":fixture["id"],"cwd":workspace.path()})];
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
fn summary_preserves_escaped_types_late_titles_and_last_duplicate_key() {
    let workspace = tempfile::tempdir().unwrap();
    let sessions = tempfile::tempdir().unwrap();
    let path = sessions.path().join("escaped.jsonl");
    let header = json!({"type":"session","id":"escaped","cwd":workspace.path()});
    let prefix = [
        r#"{"type":"message","message":{"role":"assistant","content":"Not a title"}}"#,
        r#"{"type":"ignored","type":"m\u0065ssage","message":{"role":"user","content":"First request"}}"#,
        r#"{"type":"message","message":{"role":"user","content":"Later request"}}"#,
        r#"{"type":"session_info","name":"Wrong type","type":"custom"}"#,
        r#"{"type":"session_info","name":"Old name"}"#,
        r#"{"type":"session_info","name":"Malformed""#,
        r#"{"type":"session_info","name":123}"#,
        r#"{"type":"ignored","type":"session\u005finfo","name":"Late rename"}"#,
    ].join("\r\n");
    for (suffix, expected) in [
        ("", Some("Late rename")),
        ("\r\n{\"type\":\"session_info\",\"name\":null}", None),
    ] {
        let bytes = format!("{header}\r\n{prefix}{suffix}");
        std::fs::write(&path, bytes.as_bytes()).unwrap();
        let summaries = discover_sessions(workspace.path(), sessions.path()).unwrap();
        assert_eq!(summaries[0].name.as_deref(), expected);
        assert_eq!(summaries[0].first_message.as_deref(), Some("First request"));
        assert_eq!(std::fs::read(&path).unwrap(), bytes.as_bytes());
    }
}

#[test]
fn invalid_utf8_in_the_body_ends_discovery_before_later_title_edits() {
    let workspace = tempfile::tempdir().unwrap();
    let sessions = tempfile::tempdir().unwrap();
    let path = sessions.path().join("invalid-body.jsonl");
    let header = json!({"type":"session","id":"invalid-body","cwd":workspace.path()});
    let mut bytes =
        format!("{header}\n{{\"type\":\"session_info\",\"name\":\"Kept\"}}\n").into_bytes();
    bytes.extend_from_slice(
        b"{\"type\":\"custom\",\"payload\":\"\xff\"}\n{\"type\":\"session_info\"}\n",
    );
    std::fs::write(&path, bytes).unwrap();
    let summaries = discover_sessions(workspace.path(), sessions.path()).unwrap();
    assert_eq!(summaries[0].name.as_deref(), Some("Kept"));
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

#[test]
fn a_recorded_session_file_survives_the_session_root_moving() {
    let gone = tempfile::tempdir().unwrap();
    let moved = tempfile::tempdir().unwrap();
    let name = "2026-11-26T01-09-49-776Z_01a21566.jsonl";
    let recorded = gone.path().join(name);
    std::fs::write(gone.path().join("other.jsonl"), b"").unwrap();
    // The recorded root is gone: the same session is the same file name under
    // whichever root holds it now.
    assert_eq!(
        resolve_session_file(&recorded, &[moved.path()]),
        recorded,
        "nothing to fall back to keeps the recorded path, so the error names it"
    );
    std::fs::write(moved.path().join(name), b"").unwrap();
    assert_eq!(
        resolve_session_file(&recorded, &[moved.path()]),
        moved.path().join(name)
    );
    // A root that still holds the recorded path wins over any other candidate.
    std::fs::write(&recorded, b"").unwrap();
    assert_eq!(resolve_session_file(&recorded, &[moved.path()]), recorded);
}
