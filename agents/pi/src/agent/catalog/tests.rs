use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

fn fixture(workspace: &Path, id: &str) -> Vec<u8> {
    let records = [
        serde_json::json!({"type":"session","version":3,"id":id,"cwd":workspace}),
        serde_json::json!({"type":"model_change","id":"model","parentId":null,"provider":"router","modelId":"auto"}),
        serde_json::json!({"type":"message","id":"reply","parentId":"model","message":{"role":"assistant","api":"physical-api","provider":"physical","model":"answer","content":[]}}),
    ];
    records
        .into_iter()
        .map(|v| format!("{v}\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn catalog_discovers_and_hydrates_with_exact_recorded_provenance_without_sdk() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("project");
    let root = dir.path().join("explicit-storage");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("saved.jsonl");
    let id = SessionId::new("saved");
    let bytes = fixture(&workspace, &id.0);
    std::fs::write(&path, &bytes).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let catalog = PiCatalog::with_model_reader(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Ok(ModelCatalog::default())
    }));
    let sessions = catalog.saved_sessions(&workspace, &root).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].native, NativeSessionRef::file(&path));
    let saved = catalog
        .open_saved(&workspace, &id, &sessions[0].native)
        .unwrap();
    assert_eq!(
        saved.history.selection.model,
        Some(octarium_agent_protocol::ModelIdentity::new(
            "physical", "answer"
        ))
    );
    assert_eq!(
        saved.history.selection.preceding_model_change,
        Some(octarium_agent_protocol::ModelIdentity::new(
            "router", "auto"
        ))
    );
    assert!(saved.history.selection.has_messages);
    assert!(saved.history.selection.thinking.is_none());
    assert_eq!(saved.history.batch.leaf_id.as_deref(), Some("reply"));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    catalog.model_catalog(&workspace).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[test]
fn current_saved_open_keeps_exact_append_order_and_active_selection() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path();
    let path = workspace.join("saved.jsonl");
    let native = NativeSessionRef::file(&path);
    let id = SessionId::new("saved");
    let catalog = PiCatalog::default();
    let records = [
        serde_json::json!({"type":"session","version":3,"id":"saved","cwd":workspace}),
        serde_json::json!({"type":"model_change","id":"a","parentId":null,"provider":"p","modelId":"active"}),
        serde_json::json!({"type":"model_change","id":"b","parentId":"a","provider":"p","modelId":"abandoned"}),
        serde_json::json!({"type":"custom","id":"c","parentId":"a","customType":"opaque","data":{"value":"原始 🦀".repeat(8192)}}),
        serde_json::json!({"type":"future","id":42,"payload":["retained"]}),
    ];
    // Blank/CRLF lines and a final record without a terminator. Its numeric
    // ID is retained in raw JSON but cannot become the active leaf.
    let bytes = format!(
        "{}\r\n\r\n{}\r\n{}\r\n{}\r\n{}",
        records[0], records[1], records[2], records[3], records[4]
    );
    std::fs::write(&path, &bytes).unwrap();
    let saved = catalog.open_saved(workspace, &id, &native).unwrap();
    let captured = catalog
        .read_captured(workspace, &id, &native, bytes.as_bytes())
        .unwrap();
    assert_eq!(saved.history.batch, captured.history.batch);
    assert_eq!(saved.history.selection, captured.history.selection);
    assert_eq!(saved.history.batch.leaf_id.as_deref(), Some("c"));
    assert_eq!(saved.history.selection.model.unwrap().id, "active");
    assert_eq!(
        saved
            .history
            .batch
            .entries
            .iter()
            .map(|entry| entry.meta.raw.clone())
            .collect::<Vec<_>>(),
        records[1..]
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes.as_bytes());

    // A malformed last line must refuse the open rather than return the valid prefix.
    std::fs::write(&path, format!("{bytes}\r\n{{")).unwrap();
    assert!(matches!(catalog.open_saved(workspace, &id, &native),
        Err(AgentCatalogError::Corrupt { detail }) if detail == "Invalid Pi session record at line 7"));
}

#[test]
fn native_source_absence_requires_an_available_complete_parent() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("project");
    let root = dir.path().join("sessions");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    let id = SessionId::new("saved");
    let path = root.join("exact.jsonl");
    let native = NativeSessionRef::file(&path);
    let catalog = PiCatalog::default();
    let original = fixture(&workspace, &id.0);
    std::fs::write(&path, &original).unwrap();
    assert!(catalog.open_saved(&workspace, &id, &native).is_ok());
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(
        catalog.open_saved(&workspace, &id, &native),
        Err(AgentCatalogError::SourceMissing { .. })
    ));
    let offline = NativeSessionRef::file(root.join("unavailable").join("saved.jsonl"));
    assert!(matches!(
        catalog.open_saved(&workspace, &id, &offline),
        Err(AgentCatalogError::Io { .. })
    ));
    std::fs::write(&path, b"corrupt").unwrap();
    assert!(!matches!(
        catalog.open_saved(&workspace, &id, &native),
        Err(AgentCatalogError::SourceMissing { .. })
    ));
    std::fs::remove_file(&path).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("offline-source"), &path).unwrap();
        assert!(matches!(
            catalog.open_saved(&workspace, &id, &native),
            Err(AgentCatalogError::Io { .. })
        ));
    }
}

#[test]
fn captured_catalog_uses_supplied_bytes_and_rejects_foreign_identity_workspace_and_legacy() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = dir.path().join("project");
    let foreign = dir.path().join("foreign");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&foreign).unwrap();
    let path = dir.path().join("captured.jsonl");
    let native = NativeSessionRef::file(&path);
    let id = SessionId::new("captured");
    let bytes = fixture(&workspace, &id.0);
    std::fs::write(&path, b"replaced after capture").unwrap();
    let catalog = PiCatalog::default();
    let captured = catalog
        .read_captured(&workspace, &id, &native, &bytes)
        .unwrap();
    assert_eq!(captured.recorded_workspace, workspace);
    assert_eq!(captured.format_version, 3);
    assert_eq!(captured.history.batch.leaf_id.as_deref(), Some("reply"));
    assert_eq!(std::fs::read(&path).unwrap(), b"replaced after capture");
    assert!(matches!(
        catalog.read_captured(&foreign, &id, &native, &bytes),
        Err(AgentCatalogError::Denied { .. })
    ));
    assert!(matches!(
        catalog.read_captured(&workspace, &SessionId::new("another"), &native, &bytes),
        Err(AgentCatalogError::Corrupt { .. })
    ));
    let legacy =
        serde_json::json!({"type":"session","id":id.0,"version":2,"cwd":workspace}).to_string();
    assert_eq!(
        catalog
            .read_captured(&workspace, &id, &native, legacy.as_bytes())
            .unwrap_err(),
        AgentCatalogError::UnsupportedFormat {
            detail: "read-only history requires version 3 or later".into()
        }
    );
    assert_eq!(
        catalog
            .open_saved(&workspace, &id, &NativeSessionRef::opaque("foreign", "x"))
            .unwrap_err(),
        AgentCatalogError::Unsupported
    );
}

#[test]
fn native_identity_requires_pi_file_and_no_external_authority_without_touching_disk() {
    use octarium_agent_protocol::NativeSessionIdentity;
    let dir = tempfile::tempdir().unwrap();
    let future = dir.path().join("not-yet-created.jsonl");
    let catalog = PiCatalog::default();
    let valid =
        NativeSessionIdentity::new(SessionId::new("pi-native"), NativeSessionRef::file(&future));
    catalog.validate_identity(&valid).unwrap();
    for invalid in [
        NativeSessionIdentity::new(
            SessionId::new("pi-native"),
            NativeSessionRef::opaque("foreign", "native"),
        ),
        valid.clone().with_authority(dir.path().to_path_buf()),
        NativeSessionIdentity::new(SessionId::new(""), NativeSessionRef::file(&future)),
        NativeSessionIdentity::new(
            SessionId::new("bad\nidentity"),
            NativeSessionRef::file(&future),
        ),
        NativeSessionIdentity::new(
            SessionId::new("pi-native"),
            NativeSessionRef::file("relative.jsonl"),
        ),
        NativeSessionIdentity::new(
            SessionId::new("pi-native"),
            NativeSessionRef::file(dir.path().join("../escape.jsonl")),
        ),
    ] {
        assert!(catalog.validate_identity(&invalid).is_err());
    }
    assert!(!future.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

mod child_history;
